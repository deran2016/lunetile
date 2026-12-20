//! Copy a reviewed stock XP project to the Lunetile runtime; never overwrite
//! (port of the XP path of scripts/migrate_project.py).
use crate::error::{Code, Error, Result};
use crate::ini::{read_project_ini, Ini, TextEncoding};
use crate::marshal::{self, Entry};
use crate::project::{is_relative_to, path_text, posix, resolve, sha256_file, walk, Item, TempDir};
use crate::resources::{self, sha256, Toolkit};
use crate::rgssad::{self, Archive};
use crate::{pe, ruby, transform};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const ORIGINAL_EXE: &str = "0ed9b5139edb0ad0f0f4b5b88dd0265ddbf56d36d6f173d6a22f3b23e8212e22";
pub const ORIGINAL_DLL: &str = "7b6acb5e2c245b8cfda77fced2cc0e94108384cd1b9ffc8510e7304fcb9feb6c";

const CHECKER: &str = r##"load ARGV.shift
# A folder stands for every .rb file in it: hundreds of paths do not fit on a Windows command line.
paths = ARGV.flat_map { |path| File.directory?(path) ? Dir.children(path).grep(/\.rb\z/).sort.map { |name| File.join(path, name) } : [path] }
repaired = []
paths.each do |path|
  source = File.binread(path).force_encoding(Encoding::UTF_8)
  next unless (error = RGSSXP::LegacySyntax.compile(source, path))
  result = RGSSXP::LegacySyntax.repair(source, path, error)
  raise error unless result
  repaired << "#{File.basename(path)}: runtime repairs Ruby 1.8 call syntax on lines #{result[1].map { |edit| edit[:line] }.join(', ')}"
end
puts repaired
puts "#{paths.size} scripts compile"
"##;

fn unsupported(message: impl Into<String>) -> Error {
    Error::new(Code::UnsupportedProject, message)
}

/// Text as Python's text-mode pipes see it: UTF-8 with replacement, universal newlines.
pub fn pipe_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n").replace('\r', "\n")
}

/// Path.write_text on Windows: '\n' becomes "\r\n".
pub fn write_text(path: &Path, text: &str) -> Result<()> {
    std::fs::write(path, text.replace('\n', "\r\n"))?;
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    Xp,
    Vxa,
}

/// detect_engine: launcher, project file, script archive and Game.ini Library must agree.
pub fn detect_engine(source: &Path, requested: Option<Engine>, ini_encoding: Option<TextEncoding>) -> Result<Engine> {
    let mut signals = Vec::new();
    let add = |engine: Engine, signals: &mut Vec<Engine>| {
        if !signals.contains(&engine) {
            signals.push(engine);
        }
    };
    for (file, engine) in [("Game.rxproj", Engine::Xp), ("Game.rvproj2", Engine::Vxa), ("Data/Scripts.rxdata", Engine::Xp), ("Data/Scripts.rvdata2", Engine::Vxa), ("Game.rgssad", Engine::Xp), ("Game.rgss3a", Engine::Vxa)] {
        if source.join(file).exists() {
            add(engine, &mut signals);
        }
    }
    if source.join("Game.ini").is_file() {
        let (ini, _) = read_project_ini(&std::fs::read(source.join("Game.ini"))?, ini_encoding)?;
        for (section, _) in &ini.sections {
            if section.to_lowercase() == "game" {
                let library = ini.get(section, "Library").unwrap_or("").to_lowercase();
                if library.contains("rgss301") || library.contains("lunetilevxa") {
                    add(Engine::Vxa, &mut signals);
                } else if library.contains("rgss104") || library == "lunetile.dll" {
                    add(Engine::Xp, &mut signals);
                }
            }
        }
    }
    if source.join("Game.exe").is_file() {
        let launcher = sha256_file(&source.join("Game.exe"))?;
        if launcher == ORIGINAL_EXE {
            add(Engine::Xp, &mut signals);
        }
        let vxa: Value = serde_json::from_str(resources::text("src/runtime/vxa_stock_scripts.json")).expect("embedded JSON");
        if vxa["launcher_sha256"].as_str() == Some(launcher.as_str()) {
            add(Engine::Vxa, &mut signals);
        }
    }
    if signals.len() > 1 {
        return Err(unsupported("Conflicting project engine identifiers"));
    }
    match requested {
        Some(engine) if !signals.is_empty() && !signals.contains(&engine) => Err(unsupported("Requested engine conflicts with project identifiers")),
        Some(engine) => Ok(engine),
        None => signals.first().copied().ok_or_else(|| unsupported("Unable to identify project engine")),
    }
}

/// Ruby source declaring every RPG:: data class from rpg_schema.json, for Marshal.load in helper scripts.
pub fn rpg_declarations() -> String {
    let schema: Map<String, Value> = serde_json::from_str(resources::text("src/runtime/rpg_schema.json")).expect("embedded JSON");
    let mut declarations = vec!["module RPG; end".to_string()];
    for (name, fields) in &schema {
        declarations.push(format!("class {name}; end"));
        let fields: Vec<String> = fields.as_array().unwrap().iter().map(|field| format!(":{}", field.as_str().unwrap())).collect();
        declarations.push(format!("{name}.class_eval {{ attr_accessor {} }}", fields.join(",")));
    }
    declarations.join("\n") + "\n"
}

pub fn syntax_check(entries: &[Entry], replacements: &BTreeMap<usize, Vec<u8>>, ruby_exe: &Path, compat: &Path, directory: &Path) -> Result<()> {
    ruby::check(ruby_exe)?;
    let source_dir = directory.join("migration/sources");
    std::fs::create_dir_all(&source_dir)?;
    for (index, entry) in entries.iter().enumerate() {
        let path = source_dir.join(format!("{index:03}.rb"));
        match replacements.get(&index) {
            Some(data) => std::fs::write(&path, data)?,
            None => std::fs::write(&path, entry.source()?)?,
        }
    }
    let output = ruby::run(ruby_exe, ["-e".to_string(), CHECKER.to_string(), path_text(compat), path_text(&source_dir)])?;
    let (stdout, stderr) = (pipe_text(&output.stdout), pipe_text(&output.stderr));
    write_text(&directory.join("migration/syntax-check.txt"), &(stdout + &stderr))?;
    if !output.status.success() {
        return Err(Error::new(Code::Unreviewed, format!("Ruby 4 syntax check failed: {stderr}")));
    }
    Ok(())
}

/// Data/Scripts.rxdata and script backups such as Scripts_backup.rxdata hold no game data.
fn script_archive(name: &str) -> bool {
    let name = name.to_lowercase();
    name.starts_with("scripts") && name.ends_with(".rxdata")
}

fn inspect_data(source: &Path, archive: Option<&Archive>, ruby_exe: &Path, staging: &Path, project: &Path, data_encoding: Option<TextEncoding>) -> Result<Value> {
    let inspection = staging.join("inspection");
    std::fs::create_dir(&inspection)?;
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    match archive {
        Some(archive) => {
            for name in archive.entries.keys() {
                if name.starts_with(b"data/") && name.ends_with(b".rxdata") {
                    let file = name.rsplit(|byte| *byte == b'/').next().unwrap();
                    let file = String::from_utf8(file.to_vec()).map_err(|_| Error::new(Code::InvalidData, "Archive data name is not UTF-8"))?;
                    if !script_archive(&file) {
                        files.push((file, archive.read(name)?));
                    }
                }
            }
        }
        None => {
            if let Ok(listing) = std::fs::read_dir(source.join("Data")) {
                for entry in listing {
                    let entry = entry?;
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.to_lowercase().ends_with(".rxdata") && !script_archive(&name) && entry.file_type()?.is_file() {
                        files.push((name, std::fs::read(entry.path())?));
                    }
                }
            }
        }
    }
    for (name, raw) in &files {
        std::fs::write(inspection.join(name), raw)?;
    }
    let checker = staging.join("check-data.rb");
    let setup = "module RGSSXP; DATA_ENCODING = ARGV[1]=='ASCII' ? 'UTF-8' : ARGV[1]; end\n";
    let script = rpg_declarations() + setup + &transform::resource_text("src/runtime/text.rb") + "\n" + &transform::resource_text("scripts/check_project_data.rb");
    write_text(&checker, &script)?;
    let changes = staging.join("text-changes.rxdata");
    let encoding = data_encoding.map(TextEncoding::name).unwrap_or("ASCII");
    let output = ruby::run(ruby_exe, [path_text(&checker), path_text(&inspection), encoding.to_string(), path_text(&changes)])?;
    let (stdout, stderr) = (pipe_text(&output.stdout), pipe_text(&output.stderr));
    write_text(&project.join("migration/data-inspection.txt"), &(stdout + &stderr))?;
    if !output.status.success() {
        let code = if stderr.contains("unreviewed Ruby code") {
            Code::EventScripts
        } else if stderr.contains("EncodingError") || stderr.contains("Encoding::") {
            Code::Encoding
        } else {
            Code::InvalidData
        };
        return Err(Error::new(code, format!("Project data inspection failed: {stderr}")));
    }
    let mut records = Vec::new();
    for row in marshal::read_string_rows(&std::fs::read(&changes)?)? {
        let [location, encoding, before, after] = <[Vec<u8>; 4]>::try_from(row).map_err(|_| Error::new(Code::InvalidData, "Invalid text conversion report"))?;
        let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).map_err(|_| Error::new(Code::InvalidData, "Invalid text conversion report"));
        let hex = |text: &str| -> Result<Vec<u8>> {
            (0..text.len()).step_by(2).map(|at| text.get(at..at + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok()).ok_or_else(|| Error::new(Code::InvalidData, "Invalid text conversion report"))).collect()
        };
        let (before, after) = (text(&before)?, text(&after)?);
        records.push(json!({
            "location": text(&location)?,
            "encoding_before": text(&encoding)?,
            "encoding_after": "UTF-8",
            "source_bytes_hex": before,
            "utf8_bytes_hex": after,
            "source_sha256": sha256(&hex(&before)?),
            "utf8_sha256": sha256(&hex(&after)?),
        }));
    }
    Ok(Value::Array(records))
}

pub struct Options<'a> {
    pub dll: Option<&'a Path>,
    pub ruby: Option<&'a Path>,
    pub data_encoding: Option<TextEncoding>,
    pub ini_encoding: Option<TextEncoding>,
    pub widescreen: bool,
    pub high_refresh: bool,
    pub custom_scripts: bool,
}

/// Path.resolve() for a path that may not exist yet: resolve the parent, keep the name.
fn resolve_new(path: &Path) -> Result<PathBuf> {
    let absolute = crate::project::absolute(path)?;
    let (Some(parent), Some(name)) = (absolute.parent(), absolute.file_name()) else { return Ok(absolute) };
    Ok(match resolve(parent) {
        Ok(parent) => parent.join(name),
        Err(_) => absolute,
    })
}

/// Section names are matched case-insensitively and renamed to the canonical spelling.
fn canonical_sections(ini: &mut Ini, sections: &[&str]) -> Result<()> {
    for section in sections {
        let matching = ini.find_section(section);
        if matching.len() > 1 {
            return Err(Error::new(Code::InvalidData, format!("Ambiguous case-insensitive INI section: {section}")));
        }
        match matching.first() {
            Some(&index) if ini.sections[index].0 != *section => {
                let name = ini.sections[index].0.clone();
                // ConfigParser.items(raw=True) folds DEFAULT values into the section.
                let mut values = ini.defaults.clone();
                for (key, value) in ini.remove_section(&name) {
                    match values.iter_mut().find(|(existing, _)| *existing == key) {
                        Some(slot) => slot.1 = value,
                        None => values.push((key, value)),
                    }
                }
                ini.add_section(section);
                for (key, value) in values {
                    ini.set(section, &key, &value);
                }
            }
            Some(_) => {}
            None => ini.add_section(section),
        }
    }
    Ok(())
}

/// The launcher must be the verified original.
fn check_launcher(source: &Path) -> Result<()> {
    if sha256_file(&source.join("Game.exe"))? != ORIGINAL_EXE {
        return Err(Error::new(Code::Runtime, "Game.exe does not match the verified original launcher ABI"));
    }
    Ok(())
}

fn skipped(parts: &[String]) -> bool {
    parts.iter().any(|part| part == ".git" || part == "migration")
}

/// Project files in copy order; links and an existing Saves folder are refused.
fn check_files(source: &Path) -> Result<Vec<Item>> {
    let items = walk(source)?;
    if let Some(link) = items.iter().find(|item| item.is_link) {
        return Err(Error::new(Code::Links, format!("Project links require explicit review: {}", path_text(&link.relative))));
    }
    if items.iter().any(|item| item.is_file && !skipped(&item.parts()) && item.relative.components().count() > 1 && item.parts()[0].to_lowercase() == "saves") {
        return Err(unsupported("Existing Saves/ directory requires explicit review; refusing to mix engine save formats"));
    }
    Ok(items)
}

/// Everything `migrate` would refuse before it looks at scripts and data, so a check can report it first.
pub fn preflight(source: &Path, output: &Path) -> Result<()> {
    check_launcher(source)?;
    check_files(source)?;
    let parent = output.parent().unwrap_or(Path::new("."));
    TempDir::new_in(parent, ".lunetile-write-test-").map_err(|error| Error::new(Code::Io, format!("Cannot write to {}: {}", path_text(parent), error.message)))?;
    Ok(())
}

/// Whether this folder is a `migrate` result, even after RPG Maker XP reset its Game.ini.
pub fn is_converted(project: &Path) -> bool {
    std::fs::read(project.join("migration/manifest.json")).ok().and_then(|raw| serde_json::from_slice::<Value>(&raw).ok()).is_some_and(|manifest| manifest["format"] == "RGSSXP migration 1")
}

pub fn migrate(source: &Path, output: &Path, options: &Options) -> Result<Value> {
    match detect_engine(source, None, options.ini_encoding)? {
        Engine::Vxa => return Err(unsupported("RPG Maker VX Ace projects are not supported by this tool yet")),
        Engine::Xp => {}
    }
    let toolkit = Toolkit::open()?;
    let source = resolve(source).map_err(|_| unsupported("Original project directory does not exist"))?;
    let output = resolve_new(output)?;
    let dll = match options.dll {
        Some(path) => resolve(path).unwrap_or_else(|_| path.to_path_buf()),
        None => {
            resources::bytes(resources::RUNTIME_DLL)?;
            toolkit.path(resources::RUNTIME_DLL)
        }
    };
    let ruby_exe = match options.ruby {
        Some(path) => path.to_path_buf(),
        None => toolkit.ruby()?,
    };
    if !source.is_dir() {
        return Err(unsupported("Original project directory does not exist"));
    }
    if output.exists() {
        return Err(Error::new(Code::OutputExists, "Output already exists; refusing to overwrite"));
    }
    if !output.parent().is_some_and(Path::is_dir) {
        return Err(Error::new(Code::Usage, "Output parent directory must exist"));
    }
    if is_relative_to(&output, &source) || is_relative_to(&source, &output) {
        return Err(Error::new(Code::Usage, "Source and output must be separate directory trees"));
    }
    check_launcher(&source)?;
    let dll_bytes = if dll.is_file() { std::fs::read(&dll)? } else { Vec::new() };
    if dll_bytes.is_empty() || sha256(&dll_bytes) == ORIGINAL_DLL {
        return Err(Error::new(Code::Runtime, "Independently built runtime DLL is required"));
    }
    pe::inspect(&dll_bytes, resources::text("src/runtime/abi.json"))?;
    let archive = if source.join("Game.rgssad").is_file() { Some(Archive::open(&source.join("Game.rgssad"))?) } else { None };
    let script_path = if archive.is_some() { "Data/Scripts-RGSSXP.rxdata" } else { "Data/Scripts.rxdata" };
    if let Some(archive) = &archive {
        if source.join(script_path).exists() || archive.contains(&rgssad::normalize(script_path.as_bytes())) {
            return Err(unsupported("Reserved converted script path already exists"));
        }
    }
    let raw = match &archive {
        Some(archive) => archive.read(b"Data/Scripts.rxdata")?,
        None => std::fs::read(source.join("Data/Scripts.rxdata"))?,
    };
    let entries = marshal::read(&raw)?;
    let transformed = transform::transform(&entries, options.widescreen, options.high_refresh, options.custom_scripts)?;
    let converted = marshal::write(&entries, &transformed.replacements)?;
    let items = check_files(&source)?;
    let custom = options.custom_scripts;
    let mut manifest = Map::new();
    let explicit_utf8 = options.data_encoding == Some(TextEncoding::Utf8);
    for (key, value) in [
        ("format", json!("RGSSXP migration 1")),
        ("engine", json!("RGSSXP 0.1.0")),
        ("ruby", json!("4.0.7")),
        ("data_encoding", json!("UTF-8")),
        ("data_encoding_explicit", json!(explicit_utf8)),
        ("source_archive", json!(archive.is_some())),
        ("result_scripts_path", json!(script_path)),
        ("source_scripts_sha256", json!(sha256(&raw))),
        ("result_scripts_sha256", json!(sha256(&converted))),
        ("original_launcher_sha256", json!(ORIGINAL_EXE)),
        ("runtime_sha256", json!(sha256(&dll_bytes))),
        ("scripts", Value::Array(transformed.mapping)),
        ("files", json!([])),
        ("removed_engine_files", json!([])),
        ("imported_saves", json!([])),
        ("custom_scripts", json!(custom)),
        (
            "limitations",
            json!([
                if custom { "Stock XP script sources are verified; custom scripts above Main are copied unchanged and unreviewed" } else { "Stock XP script sources only; unreviewed scripts are rejected" },
                "Reviewed stock-XP validation scope; arbitrary games/plugins and pixel-identical rendering/audio are not certified",
                "Original GPU execution time and GPU speedup remain unconfirmed"
            ]),
        ),
    ] {
        manifest.insert(key.into(), value);
    }
    let output_name = output.file_name().unwrap().to_string_lossy().to_string();
    let staging = TempDir::new_in(output.parent().unwrap(), &format!("{output_name}.migrate-"))?;
    let project = staging.path.join("project");
    std::fs::create_dir(&project)?;
    let (mut files, mut removed, mut saves) = (Vec::new(), Vec::new(), Vec::new());
    for item in &items {
        let parts = item.parts();
        if skipped(&parts) || !item.is_file {
            continue;
        }
        let path = source.join(&item.relative);
        let record = json!({"path": posix(&item.relative), "sha256": sha256_file(&path)?});
        files.push(record.clone());
        let name = parts.last().unwrap();
        if ["rgss104e.dll", "lunetile.dll", "rgssframepacing.dll"].contains(&name.to_lowercase().as_str()) || record["sha256"] == ORIGINAL_DLL {
            removed.push(record);
            continue;
        }
        let mut destination = project.join(&item.relative);
        if parts.len() == 1 && ["Save1.rxdata", "Save2.rxdata", "Save3.rxdata", "Save4.rxdata"].contains(&name.as_str()) {
            destination = project.join("Saves/Import").join(name);
            saves.push(record);
        }
        std::fs::create_dir_all(destination.parent().unwrap())?;
        std::fs::copy(&path, &destination)?;
    }
    manifest.insert("files".into(), Value::Array(files));
    manifest.insert("removed_engine_files".into(), Value::Array(removed));
    manifest.insert("imported_saves".into(), Value::Array(saves));
    std::fs::create_dir_all(project.join("Data"))?;
    std::fs::write(project.join(script_path), &converted)?;
    std::fs::write(project.join("Lunetile.dll"), &dll_bytes)?;
    let (mut ini, ini_before) = if project.join("Game.ini").exists() {
        let (ini, chosen) = read_project_ini(&std::fs::read(project.join("Game.ini"))?, options.ini_encoding)?;
        (ini, Some(chosen))
    } else {
        (Ini::default(), None)
    };
    let mut sections = vec!["Game", "RGSSXP"];
    if options.widescreen || options.high_refresh {
        sections.push("Lunetile");
    }
    canonical_sections(&mut ini, &sections)?;
    ini.set("Game", "Library", "Lunetile.dll");
    ini.set("Game", "Scripts", script_path);
    if !ini.has_option("Game", "Title") {
        ini.set("Game", "Title", "RGSSXP compatibility project");
    }
    if options.widescreen {
        ini.remove_section("Lunetile");
        ini.add_section("Lunetile");
        ini.set("Lunetile", "Width", "1280");
        ini.set("Lunetile", "Height", "720");
    }
    if options.high_refresh {
        ini.set("Lunetile", "TimingProfile", "stock120");
        ini.set("Lunetile", "RenderRate", "60");
    }
    manifest.insert("timing".into(), if options.high_refresh { json!({"profile": "stock120", "logic_rate": 120, "render_rate": 60}) } else { json!({"profile": "legacy"}) });
    manifest.insert("display".into(), if options.widescreen { json!({"width": 1280, "height": 720, "layout": "stock-wide"}) } else { json!({"layout": "original"}) });
    let data_encoding = options.data_encoding.map(TextEncoding::name).unwrap_or("UTF-8");
    ini.set("RGSSXP", "DataEncoding", data_encoding);
    ini.set("RGSSXP", "SaveFormat", if options.high_refresh { "2" } else { "1" });
    // The unchanged ANSI launcher and the new wide Windows APIs both understand BOM-marked UTF-16 INI files.
    std::fs::write(project.join("Game.ini"), ini.to_utf16())?;
    manifest.insert("ini_encoding_before".into(), json!(ini_before));
    manifest.insert("ini_encoding_after".into(), json!("UTF-16LE-BOM"));
    syntax_check(&entries, &transformed.replacements, &ruby_exe, &toolkit.path("src/runtime/script_compat.rb"), &project)?;
    manifest.insert("data_encoding".into(), json!(data_encoding));
    manifest.insert("data_encoding_explicit".into(), json!(options.data_encoding.is_some()));
    let changes = inspect_data(&source, archive.as_ref(), &ruby_exe, &staging.path, &project, options.data_encoding)?;
    manifest.insert("data_text_changes".into(), changes);
    manifest.insert("data_conversion".into(), json!("Explicit source encoding; UTF-8 conversion in memory at load; original data/archive bytes preserved"));
    let manifest = Value::Object(manifest);
    write_text(&project.join("migration/manifest.json"), &crate::project::json_dump_indent(&manifest, 2))?;
    std::fs::rename(&project, &output)?;
    Ok(manifest)
}

/// Try reading the project's data as `encoding` (None: plain ASCII) without converting anything.
/// Returns up to `limit` converted text samples so a person can see which choice reads correctly.
pub fn probe_data_encoding(source: &Path, encoding: Option<TextEncoding>, limit: usize) -> Result<Vec<String>> {
    let toolkit = Toolkit::open()?;
    let ruby_exe = toolkit.ruby()?;
    ruby::check(&ruby_exe)?;
    let staging = TempDir::new("lunetile-probe-")?;
    let project = staging.path.join("project");
    std::fs::create_dir_all(project.join("migration"))?;
    let archive = if source.join("Game.rgssad").is_file() { Some(Archive::open(&source.join("Game.rgssad"))?) } else { None };
    let records = inspect_data(source, archive.as_ref(), &ruby_exe, &staging.path, &project, encoding)?;
    let mut samples = Vec::new();
    for record in records.as_array().into_iter().flatten() {
        let hex = record["utf8_bytes_hex"].as_str().unwrap_or("");
        let bytes: Vec<u8> = (0..hex.len()).step_by(2).filter_map(|at| hex.get(at..at + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok())).collect();
        let text = String::from_utf8_lossy(&bytes).trim().to_string();
        if !text.is_empty() && !text.is_ascii() && !samples.contains(&text) {
            samples.push(text);
        }
        if samples.len() >= limit {
            break;
        }
    }
    Ok(samples)
}

/// "게임 (Lunetile)", then "(Lunetile 2)", ... next to the original folder.
pub fn default_output(source: &Path) -> PathBuf {
    let name = source.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_else(|| "Game".into());
    let parent = source.parent().unwrap_or(Path::new("."));
    let mut number = 1;
    loop {
        let suffix = if number == 1 { "Lunetile".to_string() } else { format!("Lunetile {number}") };
        let candidate = parent.join(format!("{name} ({suffix})"));
        if !candidate.exists() {
            return candidate;
        }
        number += 1;
    }
}
