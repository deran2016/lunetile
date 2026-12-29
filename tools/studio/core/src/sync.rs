//! Export the project's scripts to editable .rb files and import them back (port of scripts/sync_scripts.py).
use crate::engine::Engine;
use crate::error::{Code, Error, Result};
use crate::ini::TextEncoding;
use crate::marshal::{self, Entry};
use crate::project::{atomic_write, json_dump, random_below, resolve, scripts_path};
use crate::resources::sha256;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const INDEX: &str = "_scripts.json";
pub const FORMAT: &str = "Lunetile scripts 1";

fn sync_error(code: Code, message: impl Into<String>) -> Error {
    Error::new(code, message)
}

/// Windows-reserved characters and trailing dots/spaces are replaced; the order prefix keeps names unique.
pub fn file_name(position: usize, name: &str) -> String {
    let replaced: String = name.chars().map(|ch| if "<>:\"/\\|?*".contains(ch) || (ch as u32) < 0x20 { '_' } else { ch }).collect();
    let trimmed = replaced.trim_end_matches([' ', '.']);
    let safe = if trimmed.is_empty() { "untitled" } else { trimmed };
    let short: String = safe.chars().take(80).collect();
    format!("{position:03}_{short}.rb")
}

fn decode(data: &[u8], encoding: TextEncoding, what: &str) -> Result<String> {
    encoding.decode(data).map_err(|offset| sync_error(Code::Encoding, format!("{what}: invalid {} bytes at offset {offset}; pass --encoding", encoding.name())))
}

fn encode(text: &str, encoding: TextEncoding, what: &str) -> Result<Vec<u8>> {
    encoding.encode(text).map_err(|character| sync_error(Code::Encoding, format!("{what}: character {} is not representable in {}", python_char(character), encoding.name())))
}

fn python_char(character: char) -> String {
    if character.is_ascii_graphic() || character == ' ' {
        return format!("'{character}'");
    }
    format!("'{character}'")
}

fn load_index(folder: &Path) -> Result<Map<String, Value>> {
    let path = folder.join(INDEX);
    let text = match std::fs::read(&path) {
        Ok(bytes) => String::from_utf8(bytes).map_err(|_| sync_error(Code::InvalidData, format!("{}: invalid UTF-8", path.display())))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(sync_error(Code::Usage, format!("{} not found; run export first", path.display())));
        }
        Err(error) => return Err(error.into()),
    };
    let value: Value = serde_json::from_str(&text).map_err(|error| sync_error(Code::InvalidData, format!("{}: {error}", path.display())))?;
    let Value::Object(index) = value else { return Err(sync_error(Code::InvalidData, format!("{}: unsupported format", path.display()))) };
    if index.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(sync_error(Code::InvalidData, format!("{}: unsupported format {}", path.display(), index.get("format").map(Value::to_string).unwrap_or_else(|| "None".into()))));
    }
    if index.get("encoding").and_then(Value::as_str).and_then(TextEncoding::parse).is_none() {
        return Err(sync_error(Code::InvalidData, format!("{}: unsupported encoding", path.display())));
    }
    if !index.get("scripts").is_some_and(Value::is_array) {
        return Err(sync_error(Code::InvalidData, format!("{}: scripts must be a list", path.display())));
    }
    Ok(index)
}

fn save_index(folder: &Path, index: &Map<String, Value>) -> Result<()> {
    // Path.write_text on Windows: CRLF lines, as the Python tool wrote them.
    std::fs::write(folder.join(INDEX), json_dump(&Value::Object(index.clone())).replace('\n', "\r\n"))?;
    Ok(())
}

fn item_file(item: &Value) -> Option<&str> {
    item.get("file").and_then(Value::as_str)
}

/// Script files whose bytes differ from the hash recorded at the last sync.
pub fn edited_files(folder: &Path, index: &Map<String, Value>) -> Vec<String> {
    let mut changed = Vec::new();
    for item in index["scripts"].as_array().into_iter().flatten() {
        let Some(file) = item_file(item) else { continue };
        let path = folder.join(file);
        let same = std::fs::read(&path).ok().map(|data| sha256(&data)) == item.get("sha256").and_then(Value::as_str).map(str::to_string);
        if !path.is_file() || !same {
            changed.push(file.to_string());
        }
    }
    changed
}

/// Index entries may only name files directly inside the export folder.
fn contained(folder: &Path, file: &str) -> Result<bool> {
    let base = resolve(folder)?;
    Ok(folder.join(file).parent().and_then(|parent| resolve(parent).ok()).is_some_and(|parent| parent == base))
}

pub fn export(target: &Path, folder: &Path, encoding: TextEncoding, force: bool, ini_encoding: Option<TextEncoding>) -> Result<Map<String, Value>> {
    let source = scripts_path(target, ini_encoding)?;
    let raw = std::fs::read(&source)?;
    let entries = marshal::read(&raw)?;
    let mut old_files = Vec::new();
    if folder.exists() {
        if !folder.is_dir() {
            return Err(sync_error(Code::Usage, format!("{} is not a folder", folder.display())));
        }
        if folder.join(INDEX).exists() {
            let old = load_index(folder)?;
            for (position, item) in old["scripts"].as_array().into_iter().flatten().enumerate() {
                if let Some(file) = item_file(item) {
                    if !contained(folder, file)? {
                        return Err(sync_error(Code::InvalidData, format!("{INDEX} entry {position}: file must sit in the export folder")));
                    }
                    old_files.push(file.to_string());
                }
            }
            let changed = edited_files(folder, &old);
            if !changed.is_empty() && !force {
                return Err(sync_error(Code::SyncConflict, format!("{} exported file(s) were edited and not imported, e.g. {}; import first or pass --force", changed.len(), changed[0])));
            }
        } else if std::fs::read_dir(folder)?.next().is_some() {
            return Err(sync_error(Code::OutputExists, format!("{} is not empty and has no {INDEX}; refusing to mix files", folder.display())));
        }
    }
    // Every script is converted before the previous export is touched.
    let mut scripts = Vec::new();
    let mut files = Vec::new();
    for (position, entry) in entries.iter().enumerate() {
        let name = decode(&entry.name, encoding, &format!("Script {position} name"))?;
        let body = entry.source()?;
        let text = decode(&body, encoding, &format!("Script {position} ({name})"))?;
        // Bodies are written byte-for-byte when already UTF-8; other encodings are converted for editors.
        let data = if encoding == TextEncoding::Utf8 { body } else { text.into_bytes() };
        let file = file_name(position, &name);
        scripts.push(json!({"id": entry.id, "name": name, "file": file, "sha256": sha256(&data)}));
        files.push((file, data));
    }
    std::fs::create_dir_all(folder)?;
    for file in old_files {
        let _ = std::fs::remove_file(folder.join(file));
    }
    for (file, data) in files {
        std::fs::write(folder.join(file), data)?;
    }
    let mut index = Map::new();
    index.insert("format".into(), json!(FORMAT));
    index.insert("encoding".into(), json!(encoding.name()));
    index.insert("source".into(), json!(resolve(&source)?.to_string_lossy()));
    index.insert("source_sha256".into(), json!(sha256(&raw)));
    index.insert("scripts".into(), Value::Array(scripts));
    save_index(folder, &index)?;
    Ok(index)
}

/// Whether the engine's RPG Maker is open.
pub fn editor_running(engine: Engine) -> bool {
    // Tests pin the answer instead of depending on what runs on the machine.
    if let Some(value) = std::env::var_os("LUNETILE_EDITOR_RUNNING") {
        return value == "1";
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let editor = engine.traits().editor;
        let output = std::process::Command::new("tasklist").args(["/FI", &format!("IMAGENAME eq {editor}"), "/NH"]).creation_flags(0x0800_0000).output();
        if let Ok(output) = output {
            return String::from_utf8_lossy(&output.stdout).to_lowercase().contains(&editor.to_lowercase());
        }
    }
    #[cfg(not(windows))]
    let _ = engine;
    false
}

#[derive(Debug)]
pub struct ImportResult {
    pub changed: bool,
    pub count: usize,
    pub path: PathBuf,
}

pub fn import(folder: &Path, target: &Path, force: bool, ini_encoding: Option<TextEncoding>, backup: bool, running: impl Fn(Engine) -> bool) -> Result<ImportResult> {
    let mut index = load_index(folder)?;
    let encoding = TextEncoding::parse(index["encoding"].as_str().unwrap()).unwrap();
    let destination = scripts_path(target, ini_encoding)?;
    let raw = std::fs::read(&destination)?;
    let entries = marshal::read(&raw)?;
    if !force {
        let traits = Engine::of_scripts(&destination.to_string_lossy()).traits();
        if running(Engine::of_scripts(&destination.to_string_lossy())) {
            return Err(sync_error(Code::EditorRunning, format!("{} is running; it overwrites Scripts{} on save. Close the editor first or pass --force", traits.editor, traits.data_extension)));
        }
        if Some(sha256(&raw).as_str()) != index.get("source_sha256").and_then(Value::as_str) {
            let name = destination.file_name().unwrap().to_string_lossy();
            return Err(sync_error(Code::SyncConflict, format!("{name} changed since export (edited in RPG Maker?); export again or pass --force")));
        }
    }
    let old: HashMap<i64, &Entry> = entries.iter().map(|entry| (entry.id, entry)).collect();
    let items = index["scripts"].as_array().cloned().unwrap_or_default();
    let mut used: HashSet<i64> = items.iter().filter_map(|item| item.get("id").and_then(Value::as_i64)).collect();
    let mut result: Vec<(i64, Vec<u8>, Vec<u8>)> = Vec::new();
    let mut files = HashSet::new();
    let mut scripts = Vec::new();
    for (position, item) in items.iter().enumerate() {
        let (Some(file), Some(name)) = (item_file(item), item.get("name").and_then(Value::as_str)) else {
            return Err(sync_error(Code::InvalidData, format!("{INDEX} entry {position}: needs \"file\" and \"name\"")));
        };
        let path = folder.join(file);
        if !contained(folder, file)? {
            return Err(sync_error(Code::InvalidData, format!("{INDEX} entry {position}: file must sit in the export folder")));
        }
        if !files.insert(file.to_lowercase()) {
            return Err(sync_error(Code::InvalidData, format!("{INDEX} entry {position}: {file} listed twice")));
        }
        if !path.is_file() {
            return Err(sync_error(Code::InvalidData, format!("{INDEX} entry {position}: {file} is missing")));
        }
        let file_bytes = std::fs::read(&path)?;
        let data = file_bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&file_bytes);
        let text = decode(data, TextEncoding::Utf8, file).map_err(|error| sync_error(Code::Encoding, error.message.replace("UTF-8", "utf-8")))?;
        let body = if encoding == TextEncoding::Utf8 { data.to_vec() } else { encode(&text, encoding, file)? };
        let ident = match item.get("id") {
            None | Some(Value::Null) => {
                let mut ident = random_below(100_000_000) as i64;
                while used.contains(&ident) {
                    ident = random_below(100_000_000) as i64;
                }
                used.insert(ident);
                ident
            }
            Some(Value::Number(number)) if number.as_i64().is_some_and(|value| (-0x8000_0000..=0x7fff_ffff).contains(&value)) => number.as_i64().unwrap(),
            Some(_) => return Err(sync_error(Code::InvalidData, format!("{INDEX} entry {position}: id must be an int32"))),
        };
        let encoded_name = encode(name, encoding, &format!("{INDEX} entry {position} name"))?;
        // Unchanged bodies keep their original zlib stream so a no-op import is byte-identical.
        let compressed = match old.get(&ident) {
            Some(previous) if previous.source()? == body => previous.compressed.clone(),
            _ => marshal::compress(&body),
        };
        result.push((ident, encoded_name, compressed));
        scripts.push(json!({"id": ident, "name": name, "file": file, "sha256": sha256(&file_bytes)}));
    }
    if result.iter().map(|(ident, _, _)| *ident).collect::<HashSet<_>>().len() != result.len() {
        return Err(sync_error(Code::InvalidData, format!("{INDEX}: duplicate script id")));
    }
    let wanted: Vec<(i64, Vec<u8>, Vec<u8>)> = result.iter().map(|(ident, name, compressed)| marshal::inflate(compressed, usize::MAX).map(|body| (*ident, name.clone(), body))).collect::<Result<_>>()?;
    let current: Vec<(i64, Vec<u8>, Vec<u8>)> = entries.iter().map(|entry| entry.source().map(|body| (entry.id, entry.name.clone(), body))).collect::<Result<_>>()?;
    let unchanged = current == wanted;
    let data = if unchanged { raw.clone() } else { marshal::build(&result, marshal::encoded_strings(&entries))? };
    let parsed: Vec<(i64, Vec<u8>, Vec<u8>)> = marshal::read(&data)?.iter().map(|entry| entry.source().map(|body| (entry.id, entry.name.clone(), body))).collect::<Result<_>>()?;
    if parsed != wanted {
        return Err(sync_error(Code::InvalidData, "Rebuilt script archive does not read back identically"));
    }
    if !unchanged {
        if backup {
            let name = destination.file_name().unwrap().to_string_lossy().to_string();
            std::fs::write(destination.with_file_name(format!("{name}.bak")), &raw)?;
        }
        atomic_write(&destination, &data)?;
    }
    index.insert("source".into(), json!(resolve(&destination)?.to_string_lossy()));
    index.insert("source_sha256".into(), json!(sha256(&data)));
    index.insert("scripts".into(), Value::Array(scripts));
    save_index(folder, &index)?;
    Ok(ImportResult { changed: !unchanged, count: result.len(), path: destination })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lunetile-sync-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("project/Data")).unwrap();
        dir
    }

    fn archive(scripts: &[(i64, &[u8], &[u8])]) -> Vec<u8> {
        marshal::build(&scripts.iter().map(|(id, name, body)| (*id, name.to_vec(), marshal::compress(body))).collect::<Vec<_>>(), false).unwrap()
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(file_name(3, "a:b/c. "), "003_a_b_c.rb");
        assert_eq!(file_name(0, ""), "000_untitled.rb");
        assert_eq!(file_name(12, &"가".repeat(90)).chars().count(), 4 + 80 + 3);
    }

    #[test]
    fn round_trip_edit_and_conflicts() {
        let dir = temp("round");
        let project = dir.join("project");
        let rx = project.join("Data/Scripts.rxdata");
        let original = archive(&[(11, b"Game_Temp", b"class Game_Temp\r\nend\r\n"), (22, b"Main", b"begin\r\nend\r\n")]);
        std::fs::write(&rx, &original).unwrap();
        let out = dir.join("scripts");
        export(&project, &out, TextEncoding::Utf8, false, None).unwrap();
        let result = import(&out, &project, false, None, true, |_| false).unwrap();
        assert!(!result.changed);
        assert_eq!(std::fs::read(&rx).unwrap(), original);
        std::fs::write(out.join("001_Main.rb"), b"edited").unwrap();
        assert_eq!(export(&project, &out, TextEncoding::Utf8, false, None).unwrap_err().code, Code::SyncConflict);
        assert_eq!(import(&out, &project, false, None, true, |_| true).unwrap_err().code, Code::EditorRunning);
        assert!(import(&out, &project, false, None, true, |_| false).unwrap().changed);
        assert_eq!(marshal::read(&std::fs::read(&rx).unwrap()).unwrap()[1].source().unwrap(), b"edited");
        assert_eq!(std::fs::read(rx.with_file_name("Scripts.rxdata.bak")).unwrap(), original);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn export_stays_inside_its_folder_and_keeps_files_on_failure() {
        let dir = temp("contained");
        let project = dir.join("project");
        let rx = project.join("Data/Scripts.rxdata");
        std::fs::write(&rx, archive(&[(22, b"Main", b"begin\r\nend\r\n")])).unwrap();
        let out = dir.join("scripts");
        export(&project, &out, TextEncoding::Utf8, false, None).unwrap();
        let victim = dir.join("victim.txt");
        std::fs::write(&victim, b"keep").unwrap();
        let good = std::fs::read(out.join(INDEX)).unwrap();
        for file in ["../victim.txt".to_string(), victim.to_string_lossy().to_string()] {
            let index = json!({"format": FORMAT, "encoding": "UTF-8", "scripts": [{"file": file, "sha256": sha256(b"keep")}]});
            std::fs::write(out.join(INDEX), index.to_string()).unwrap();
            for force in [false, true] {
                assert_eq!(export(&project, &out, TextEncoding::Utf8, force, None).unwrap_err().code, Code::InvalidData);
            }
            assert_eq!(std::fs::read(&victim).unwrap(), b"keep");
        }
        // A script that cannot be converted leaves the previous export complete.
        std::fs::write(out.join(INDEX), good).unwrap();
        std::fs::write(&rx, archive(&[(22, b"Main", b"\xff")])).unwrap();
        assert_eq!(export(&project, &out, TextEncoding::Utf8, false, None).unwrap_err().code, Code::Encoding);
        assert_eq!(std::fs::read(out.join("000_Main.rb")).unwrap(), b"begin\r\nend\r\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cp949_is_converted_both_ways() {
        let dir = temp("cp949");
        let project = dir.join("project");
        let name = TextEncoding::Cp949.encode("전투").unwrap();
        let body = TextEncoding::Cp949.encode("# 한글\n").unwrap();
        std::fs::write(project.join("Data/Scripts.rxdata"), archive(&[(5, &name, &body)])).unwrap();
        let out = dir.join("scripts");
        assert_eq!(export(&project, &out, TextEncoding::Utf8, false, None).unwrap_err().code, Code::Encoding);
        export(&project, &out, TextEncoding::Cp949, false, None).unwrap();
        assert_eq!(std::fs::read_to_string(out.join("000_전투.rb")).unwrap(), "# 한글\n");
        std::fs::write(out.join("000_전투.rb"), "# 수정\n").unwrap();
        import(&out, &project, false, None, true, |_| false).unwrap();
        let entry = &marshal::read(&std::fs::read(project.join("Data/Scripts.rxdata")).unwrap()).unwrap()[0];
        assert_eq!((entry.name.clone(), entry.source().unwrap()), (name, TextEncoding::Cp949.encode("# 수정\n").unwrap()));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
