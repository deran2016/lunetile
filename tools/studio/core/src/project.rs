//! Project paths and small shared helpers.
use crate::engine::Engine;
use crate::error::{Code, Error, Result};
use crate::ini::{read_project_ini, TextEncoding};
use crate::rgssad::{self, Archive};
use std::path::{Component, Path, PathBuf};

/// Path::resolve without the \\?\ prefix, so recorded paths match the Python tools.
pub fn resolve(path: &Path) -> Result<PathBuf> {
    let full = std::fs::canonicalize(path)?;
    let text = full.to_string_lossy();
    Ok(match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        Some(rest) => PathBuf::from(format!(r"\\{}", &rest[4..])),
        None => full,
    })
}

/// str(Path) on Windows: forward slashes shown as backslashes.
pub fn path_text(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\")
}

/// Lexical absolute path for paths that may not exist yet.
pub fn absolute(path: &Path) -> Result<PathBuf> {
    let base = if path.is_absolute() { PathBuf::new() } else { std::env::current_dir()? };
    let mut out = PathBuf::new();
    for component in base.join(path).components() {
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    Ok(out)
}

pub fn is_relative_to(path: &Path, base: &Path) -> bool {
    let lower = |p: &Path| p.to_string_lossy().to_lowercase().replace('/', "\\").trim_end_matches('\\').to_string();
    let (path, base) = (lower(path), lower(base));
    path == base || path.starts_with(&(base + "\\"))
}

/// Accept the script archive itself or a project folder (Game.ini Scripts= key).
pub fn scripts_path(target: &Path, ini_encoding: Option<TextEncoding>) -> Result<PathBuf> {
    if target.is_file() {
        return Ok(target.to_path_buf());
    }
    if !target.is_dir() {
        return Err(Error::new(Code::Usage, format!("Not a project folder or script file: {}", target.display())));
    }
    if target.join("Game.ini").is_file() {
        let (ini, _) = read_project_ini(&std::fs::read(target.join("Game.ini"))?, ini_encoding)?;
        if let Some(value) = ini.get_ci("Game", "Scripts") {
            if !value.is_empty() {
                let joined = target.join(value.replace('\\', "/"));
                let base = resolve(target)?;
                let path = match resolve(&joined) {
                    Ok(path) => path,
                    Err(_) => absolute(&joined)?,
                };
                if !is_relative_to(&path, &base) {
                    return Err(Error::new(Code::Usage, "Game.ini Scripts path leaves the project folder"));
                }
                if path.is_file() {
                    return Ok(path);
                }
                return Err(Error::new(Code::InvalidData, format!("Game.ini Scripts file is missing: {value}")));
            }
        }
    }
    let found = Engine::ALL.iter().map(|engine| target.join(engine.traits().scripts)).find(|path| path.is_file());
    found.ok_or_else(|| Error::new(Code::UnsupportedProject, format!("No Data/Scripts.rxdata or Data/Scripts.rvdata2 in {}", target.display())))
}

/// Script archive bytes and where they came from. Like the runtime, an encrypted archive is read before loose files.
pub fn read_scripts(target: &Path, ini_encoding: Option<TextEncoding>) -> Result<(String, Vec<u8>)> {
    if let Some(engine) = Engine::of_archive(target) {
        let archive_path = target.join(engine.traits().archive);
        let mut name = None;
        if target.join("Game.ini").is_file() {
            let (ini, _) = read_project_ini(&std::fs::read(target.join("Game.ini"))?, ini_encoding)?;
            name = ini.get_ci("Game", "Scripts").filter(|value| !value.is_empty()).map(|value| value.replace('\\', "/"));
        }
        let name = name.unwrap_or_else(|| engine.traits().scripts.into());
        let archive = Archive::open(&archive_path)?;
        if archive.contains(&rgssad::normalize(name.as_bytes())) {
            return Ok((format!("{}:{name}", path_text(&archive_path)), archive.read(name.as_bytes())?));
        }
    }
    let path = scripts_path(target, ini_encoding)?;
    let raw = std::fs::read(&path)?;
    Ok((path_text(&path), raw))
}

/// json.dumps(value, ensure_ascii=False, indent=1) + "\n".
pub fn json_dump(value: &serde_json::Value) -> String {
    json_dump_indent(value, 1)
}

/// json.dumps(value, ensure_ascii=False, indent=width) + "\n".
pub fn json_dump_indent(value: &serde_json::Value, width: usize) -> String {
    let indent = vec![b' '; width];
    let mut out = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(&indent);
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, formatter);
    serde::Serialize::serialize(value, &mut serializer).expect("JSON value");
    let mut text = String::from_utf8(out).expect("UTF-8 JSON");
    text.push('\n');
    text
}

/// Write via a sibling temporary file and rename over the target.
pub fn atomic_write(path: &Path, data: &[u8]) -> Result<()> {
    let name = path.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
    let temporary = path.with_file_name(format!("{name}.{}.tmp", std::process::id()));
    std::fs::write(&temporary, data)?;
    if let Err(error) = std::fs::rename(&temporary, path) {
        let _ = std::fs::remove_file(&temporary);
        return Err(error.into());
    }
    Ok(())
}

pub fn sha256_file(path: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut digest = Sha256::new();
    let mut file = std::fs::File::open(path)?;
    let mut buffer = vec![0; 1 << 20];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    Ok(digest.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

/// str.splitlines(): every Python line boundary, with "\r\n" as one break.
pub fn splitlines(text: &str) -> Vec<&str> {
    const BREAKS: [char; 10] = ['\n', '\r', '\x0b', '\x0c', '\x1c', '\x1d', '\x1e', '\u{85}', '\u{2028}', '\u{2029}'];
    let mut lines = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
        if BREAKS.contains(&ch) {
            lines.push(&text[start..index]);
            start = index + ch.len_utf8();
            if ch == '\r' && chars.peek().map(|(_, next)| *next) == Some('\n') {
                chars.next();
                start += 1;
            }
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

/// One item of a project tree walk.
pub struct Item {
    pub relative: PathBuf,
    pub is_file: bool,
    pub is_link: bool,
}

impl Item {
    pub fn parts(&self) -> Vec<String> {
        self.relative.components().map(|part| part.as_os_str().to_string_lossy().to_string()).collect()
    }
}

/// Key Path objects sort by on Windows: case-folded parts.
pub fn sort_key(relative: &Path) -> Vec<String> {
    relative.components().map(|part| part.as_os_str().to_string_lossy().to_lowercase()).collect()
}

/// sorted(root.rglob('*')): every file, folder and link below root. Links (symlinks and
/// junctions) are reported but not entered.
pub fn walk(root: &Path) -> Result<Vec<Item>> {
    let mut items = Vec::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(root.join(&folder))? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let relative = folder.join(entry.file_name());
            if kind.is_dir() && !kind.is_symlink() {
                pending.push(relative.clone());
            }
            items.push(Item { relative, is_file: kind.is_file() && !kind.is_symlink(), is_link: kind.is_symlink() });
        }
    }
    items.sort_by_cached_key(|item| sort_key(&item.relative));
    Ok(items)
}

/// PurePath.suffix, lowercased.
pub fn suffix(relative: &Path) -> String {
    let name = relative.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
    match name.rfind('.') {
        Some(at) if at > 0 && at + 1 < name.len() => name[at..].to_lowercase(),
        _ => String::new(),
    }
}

/// Relative path with '/' separators (PurePath.as_posix()).
pub fn posix(relative: &Path) -> String {
    relative.components().map(|part| part.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/")
}

/// Directory removed on drop (tempfile.TemporaryDirectory).
pub struct TempDir {
    pub path: PathBuf,
}

impl TempDir {
    pub fn new_in(parent: &Path, prefix: &str) -> Result<TempDir> {
        loop {
            let path = parent.join(format!("{prefix}{:08x}", random_below(1 << 32)));
            match std::fs::create_dir(&path) {
                Ok(()) => return Ok(TempDir { path }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error.into()),
            }
        }
    }

    pub fn new(prefix: &str) -> Result<TempDir> {
        TempDir::new_in(&std::env::temp_dir(), prefix)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Small non-cryptographic generator for new script ids (Python used random.randrange).
pub fn random_below(limit: u64) -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    thread_local!(static STATE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) });
    STATE.with(|state| {
        let mut value = state.get();
        if value == 0 {
            value = SystemTime::now().duration_since(UNIX_EPOCH).map(|time| time.as_nanos() as u64).unwrap_or(1) ^ ((std::process::id() as u64) << 32) | 1;
        }
        value ^= value << 13;
        value ^= value >> 7;
        value ^= value << 17;
        state.set(value);
        value % limit
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitlines_matches_python() {
        assert_eq!(splitlines("a\r\nb\rc\n\nd\u{2028}e\n"), ["a", "b", "c", "", "d", "e"]);
        assert_eq!(splitlines(""), Vec::<&str>::new());
        assert_eq!(splitlines("x"), ["x"]);
    }

    #[test]
    fn json_matches_python_indent_one() {
        let value = serde_json::json!({"a": [], "b": {}, "c": [{"x": "\u{1}é/\u{2028}"}], "d": 1});
        assert_eq!(json_dump(&value), "{\n \"a\": [],\n \"b\": {},\n \"c\": [\n  {\n   \"x\": \"\\u0001é/\u{2028}\"\n  }\n ],\n \"d\": 1\n}\n");
    }

    #[test]
    fn relative_paths_are_case_insensitive() {
        assert!(is_relative_to(Path::new(r"C:\Game\Data\x"), Path::new(r"c:\game")));
        assert!(!is_relative_to(Path::new(r"C:\Gamer\x"), Path::new(r"C:\Game")));
    }
}
