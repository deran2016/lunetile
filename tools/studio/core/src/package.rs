//! Package a converted project into a ZIP for players, with license notices and an asset
//! report. Read-only for the project; the same input gives a
//! byte-identical ZIP.
use crate::engine::Engine;
use crate::error::{Code, Error, Result};
use crate::ini::{read_project_ini, TextEncoding};
use crate::marshal;
use crate::migrate::{detect_engine, pipe_text, rpg_declarations, vxa_declarations, write_text};
use crate::project::{absolute, is_relative_to, json_dump, path_text, posix, resolve, sha256_file, sort_key, splitlines, suffix, walk, TempDir};
use crate::resources::{self, Toolkit};
use crate::rgssad::{self, Archive};
use crate::zipfile::{self, Source};
use crate::{pe, ruby, transform};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

const GRAPHICS: &[&str] = &[".png", ".jpg", ".jpeg", ".bmp"];
const AUDIO: &[&str] = &[".ogg", ".wav", ".mp3", ".wma", ".mid", ".midi"];
const FONTS: &[&str] = &[".ttf", ".otf", ".ttc"];
const MOVIES: &[&str] = &[".ogv"];
/// RPG::Cache methods of XP and the folder each one reads.
const CACHE_FOLDERS: &[(&str, &str)] = &[
    ("animation", "Animations"),
    ("autotile", "Autotiles"),
    ("battleback", "Battlebacks"),
    ("battler", "Battlers"),
    ("character", "Characters"),
    ("fog", "Fogs"),
    ("gameover", "Gameovers"),
    ("icon", "Icons"),
    ("panorama", "Panoramas"),
    ("picture", "Pictures"),
    ("tileset", "Tilesets"),
    ("title", "Titles"),
    ("transition", "Transitions"),
    ("windowskin", "Windowskins"),
];
/// Cache methods of the stock VX Ace scripts.
const VXA_CACHE_FOLDERS: &[(&str, &str)] = &[
    ("animation", "Animations"),
    ("battleback1", "Battlebacks1"),
    ("battleback2", "Battlebacks2"),
    ("battler", "Battlers"),
    ("character", "Characters"),
    ("face", "Faces"),
    ("parallax", "Parallaxes"),
    ("picture", "Pictures"),
    ("system", "System"),
    ("tileset", "Tilesets"),
    ("title1", "Titles1"),
    ("title2", "Titles2"),
];

fn package_error(code: Code, message: impl Into<String>) -> Error {
    Error::new(code, message)
}

/// Folder -> extensions packed from it (any depth). Matches the runtime's lookup lists in graphics.rb/audio.rb.
fn folder_extensions(engine: Engine, folder: &str) -> Option<&'static [&'static str]> {
    match folder {
        "data" if engine == Engine::Vxa => Some(&[".rvdata2"]),
        "data" => Some(&[".rxdata"]),
        "movies" if engine == Engine::Vxa => Some(MOVIES),
        "graphics" => Some(GRAPHICS),
        "audio" => Some(AUDIO),
        "fonts" => Some(FONTS),
        _ => None,
    }
}

fn lower_parts(relative: &Path) -> Vec<String> {
    sort_key(relative)
}

pub fn exclusion_reason(relative: &Path) -> &'static str {
    let parts = lower_parts(relative);
    let name = parts.last().unwrap();
    let backup = Regex::new(r"\.bak\d*$").unwrap();
    match parts[0].as_str() {
        "saves" => return "player saves and settings",
        "migration" => return "migration record",
        ".git" => return "version control",
        _ => {}
    }
    if name == "rgssxp.log" {
        "runtime log"
    } else if backup.is_match(name) {
        "backup"
    } else if name.contains(".tmp-") {
        "temporary save file"
    } else if name == "game.rxproj" || name == "game.rvproj2" {
        "editor project file"
    } else if ["rgss104e.dll", "rgss103j.dll", "rgss102e.dll", "rgss100j.dll", "rgss301.dll", "rgss300.dll"].contains(&name.as_str()) {
        "original engine DLL"
    } else {
        "not a game file (add it with --include)"
    }
}

pub fn packed(engine: Engine, relative: &Path) -> bool {
    let parts = lower_parts(relative);
    if parts.len() == 1 {
        let traits = engine.traits();
        return ["Game.exe", "Game.ini", traits.dll, traits.archive].iter().any(|name| name.to_lowercase() == parts[0]);
    }
    match folder_extensions(engine, &parts[0]) {
        Some(extensions) => extensions.contains(&suffix(relative).as_str()) && (parts[0] != "data" || parts.len() == 2),
        None => false,
    }
}

/// (included relative paths, excluded [{path, reason}]). Links are refused, as in migration.
pub fn collect(engine: Engine, project: &Path, includes: &[PathBuf]) -> Result<(Vec<PathBuf>, Vec<Value>)> {
    let mut extra = HashSet::new();
    for item in includes {
        let joined = project.join(item);
        let path = resolve(&joined).unwrap_or(absolute(&joined)?);
        if !is_relative_to(&path, project) || !path.exists() {
            return Err(package_error(Code::Usage, format!("--include {}: not a path inside the project", path_text(item))));
        }
        let relative = path.to_string_lossy().get(path_text(project).len()..).unwrap_or("").trim_start_matches(['\\', '/']).to_string();
        let relative = PathBuf::from(relative);
        if path.is_dir() {
            for found in walk(&path)? {
                extra.insert(sort_key(&relative.join(found.relative)));
            }
        } else {
            extra.insert(sort_key(&relative));
        }
    }
    let (mut included, mut excluded) = (Vec::new(), Vec::new());
    for item in walk(project)? {
        if item.is_link {
            return Err(package_error(Code::Links, format!("Project links require explicit review: {}", path_text(&item.relative))));
        }
        if !item.is_file {
            continue;
        }
        if packed(engine, &item.relative) || extra.contains(&sort_key(&item.relative)) {
            included.push(item.relative);
        } else {
            excluded.push(json!({"path": posix(&item.relative), "reason": exclusion_reason(&item.relative)}));
        }
    }
    Ok((included, excluded))
}

pub struct Settings {
    pub engine: Engine,
    pub encoding: String,
    pub scripts: String,
    pub rtp: Vec<String>,
}

pub fn check_project(project: &Path, ini_encoding: Option<TextEncoding>) -> Result<Settings> {
    let engine = detect_engine(project, None, ini_encoding)?;
    let traits = engine.traits();
    let (ini, _) = read_project_ini(&std::fs::read(project.join("Game.ini"))?, ini_encoding)?;
    let section = ini.sections.iter().map(|(name, _)| name.clone()).find(|name| name.to_lowercase() == "game");
    let Some(section) = section.filter(|section| ini.get(section, "Library").unwrap_or("").to_lowercase() == traits.dll.to_lowercase()) else {
        return Err(package_error(Code::NotConverted, format!("Game.ini does not select {}; convert the project with lunetile migrate first", traits.dll)));
    };
    if sha256_file(&project.join("Game.exe"))? != engine.launcher() {
        return Err(package_error(Code::Runtime, "Game.exe does not match the verified original launcher"));
    }
    let dll = project.join(traits.dll);
    if !dll.is_file() || sha256_file(&dll)? == engine.original_dll() {
        return Err(package_error(Code::Runtime, format!("{} is missing or is the original RGSS DLL", traits.dll)));
    }
    pe::inspect(&std::fs::read(&dll)?, resources::text(traits.abi))?;
    let encoding = ini.sections.iter().find(|(name, _)| name.to_lowercase() == "rgssxp").and_then(|(name, _)| ini.get(name, "DataEncoding")).filter(|value| !value.is_empty()).unwrap_or("UTF-8").to_string();
    let scripts = ini.get(&section, "Scripts").unwrap_or(traits.scripts).replace('\\', "/");
    let rtp = traits.rtp_keys.iter().map(|key| ini.get(&section, key).unwrap_or("").trim().to_string()).filter(|name| !name.is_empty()).collect();
    Ok(Settings { engine, encoding, scripts, rtp })
}

/// Installed RTP folder. LUNETILE_RTP_PATHS ("Name=folder;...") replaces the registry for tests.
pub fn rtp_path(engine: Engine, name: &str) -> Option<PathBuf> {
    if let Ok(paths) = std::env::var("LUNETILE_RTP_PATHS") {
        let path = paths.split(';').filter_map(|pair| pair.split_once('=')).find(|(key, _)| *key == name).map(|(_, path)| PathBuf::from(path))?;
        return path.is_dir().then_some(path);
    }
    registry_rtp_path(engine.traits().rtp_registry, name)
}

/// RTP folder from the engine's HKLM key (32-bit view).
#[cfg(windows)]
fn registry_rtp_path(key: &str, name: &str) -> Option<PathBuf> {
    use windows_sys::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, REG_EXPAND_SZ, REG_SZ};
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (path, value_name) = (wide(key), wide(name));
    let mut key: HKEY = std::ptr::null_mut();
    // SAFETY: valid NUL-terminated strings and out-pointers; the key is closed below.
    unsafe {
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, path.as_ptr(), 0, KEY_READ | KEY_WOW64_32KEY, &mut key) != 0 {
            return None;
        }
        let mut kind = 0u32;
        let mut size = 0u32;
        let mut result = RegQueryValueExW(key, value_name.as_ptr(), std::ptr::null(), &mut kind, std::ptr::null_mut(), &mut size);
        let mut buffer = vec![0u16; (size as usize).div_ceil(2) + 1];
        if result == 0 {
            size = (buffer.len() * 2) as u32;
            result = RegQueryValueExW(key, value_name.as_ptr(), std::ptr::null(), &mut kind, buffer.as_mut_ptr().cast(), &mut size);
        }
        RegCloseKey(key);
        if result != 0 || (kind != REG_SZ && kind != REG_EXPAND_SZ) {
            return None;
        }
        let text = String::from_utf16_lossy(&buffer[..(size as usize / 2).min(buffer.len())]);
        let path = PathBuf::from(text.split('\0').next().unwrap_or(""));
        path.is_dir().then_some(path)
    }
}

#[cfg(not(windows))]
fn registry_rtp_path(_key: &str, _name: &str) -> Option<PathBuf> {
    None
}

pub type Reference = (String, String, String);

/// [(folder, name, where)] from the data files (or the archive's data) via list_game_assets.rb.
pub fn data_references(project: &Path, archive: Option<&Archive>, settings: &Settings, ruby_exe: &Path) -> Result<Vec<Reference>> {
    ruby::check(ruby_exe)?;
    let extension = settings.engine.traits().data_extension;
    let directory = TempDir::new("lunetile-assets-")?;
    let data = directory.path.join("data");
    std::fs::create_dir(&data)?;
    if let Ok(listing) = std::fs::read_dir(project.join("Data")) {
        for entry in listing {
            let entry = entry?;
            if entry.file_name().to_string_lossy().to_lowercase().ends_with(extension) && entry.file_type()?.is_file() {
                std::fs::write(data.join(entry.file_name()), std::fs::read(entry.path())?)?;
            }
        }
    }
    // The runtime reads the archive before loose files, so archive data wins.
    if let Some(archive) = archive {
        for name in archive.entries.keys() {
            if name.starts_with(b"data/") && name.ends_with(extension.as_bytes()) && name.iter().filter(|byte| **byte == b'/').count() == 1 {
                let file = String::from_utf8(name[5..].to_vec()).map_err(|_| package_error(Code::InvalidData, "Archive data name is not UTF-8"))?;
                std::fs::write(data.join(file), archive.read(name)?)?;
            }
        }
    }
    let helper = directory.path.join("list-assets.rb");
    let setup = format!("module RGSSXP; DATA_ENCODING = {}; end\n", serde_json::to_string(&settings.encoding).unwrap());
    let declarations = match settings.engine {
        Engine::Xp => rpg_declarations() + &setup + &transform::resource_text("src/runtime/text.rb"),
        Engine::Vxa => vxa_declarations(),
    };
    let script = declarations + "\n" + &transform::resource_text("scripts/list_game_assets.rb");
    write_text(&helper, &script)?;
    let output = ruby::run(ruby_exe, [path_text(&helper), path_text(&data)])?;
    if !output.status.success() {
        return Err(package_error(Code::InvalidData, format!("Project data could not be read: {}", pipe_text(&output.stderr).trim())));
    }
    let stdout = pipe_text(&output.stdout);
    let mut rows = Vec::new();
    for line in splitlines(&stdout) {
        let parts: Vec<&str> = line.split('\t').collect();
        let [folder, name, place] = parts[..] else { return Err(package_error(Code::Helper, "Unexpected asset list output")) };
        rows.push((folder.to_string(), name.to_string(), place.to_string()));
    }
    Ok(rows)
}

/// Static asset paths in script string literals; computed paths cannot be seen.
pub fn script_references(project: &Path, archive: Option<&Archive>, settings: &Settings) -> Result<Vec<Reference>> {
    let path = project.join(&settings.scripts);
    let raw = if path.is_file() {
        std::fs::read(&path)?
    } else {
        match archive {
            Some(archive) if archive.contains(&rgssad::normalize(settings.scripts.as_bytes())) => archive.read(settings.scripts.as_bytes())?,
            _ => return Ok(Vec::new()),
        }
    };
    let (cache, folders) = match settings.engine {
        Engine::Xp => (r"RPG::Cache", CACHE_FOLDERS),
        Engine::Vxa => (r"\bCache", VXA_CACHE_FOLDERS),
    };
    let kinds: Vec<&str> = folders.iter().map(|(kind, _)| *kind).collect();
    let cache_call = Regex::new(&format!(r#"{cache}\.({})\(?\s*["']([^"'#{{}}]+)["']"#, kinds.join("|"))).unwrap();
    let path_literal = Regex::new(r#"(?i)["']((?:Graphics|Audio|Movies)/[^"'#{}]+)["']"#).unwrap();
    let mut rows = Vec::new();
    for entry in marshal::read(&raw)? {
        let text = String::from_utf8_lossy(&entry.source()?).to_string();
        let name = String::from_utf8_lossy(&entry.name).to_string();
        for (number, line) in splitlines(&text).into_iter().enumerate() {
            let place = format!("script {name} line {}", number + 1);
            for capture in cache_call.captures_iter(line) {
                let folder = folders.iter().find(|(kind, _)| *kind == &capture[1]).unwrap().1;
                rows.push((format!("Graphics/{folder}"), capture[2].to_string(), place.clone()));
            }
            for capture in path_literal.captures_iter(line) {
                let literal = &capture[1];
                let (folder, asset) = literal.rsplit_once('/').unwrap_or(("", literal));
                let depth = if folder.eq_ignore_ascii_case("movies") { 0 } else { 1 };
                if folder.matches('/').count() == depth && !asset.is_empty() {
                    rows.push((folder.to_string(), asset.to_string(), place.clone()));
                }
            }
        }
    }
    Ok(rows)
}

/// Resolve references like RGSSXP.resolve_file: project (and archive) first, then each RTP.
pub fn check_assets(files: &[PathBuf], archive: Option<&Archive>, settings: &Settings, references: &[Reference], rtp_lookup: impl Fn(&str) -> Option<PathBuf>) -> Value {
    let local: BTreeMap<String, String> = files.iter().map(|path| (posix(path).to_lowercase(), posix(path))).collect();
    let entries: HashSet<String> = archive.map(|archive| archive.entries.keys().map(|name| String::from_utf8_lossy(name).to_string()).collect()).unwrap_or_default();
    let rtps: Vec<(String, Option<PathBuf>)> = settings.rtp.iter().map(|name| (name.clone(), rtp_lookup(name))).collect();
    let mut used = HashSet::new();
    let mut found: Vec<Map<String, Value>> = Vec::new();
    let mut seen: BTreeMap<(String, String), usize> = BTreeMap::new();
    for (folder, name, place) in references {
        let key = (folder.clone(), name.clone());
        if let Some(&index) = seen.get(&key) {
            let count = found[index]["count"].as_u64().unwrap() + 1;
            found[index].insert("count".into(), json!(count));
            continue;
        }
        let extensions = match folder.to_lowercase() {
            folder if folder.starts_with("graphics") => GRAPHICS,
            folder if folder.starts_with("movies") => MOVIES,
            _ => AUDIO,
        };
        let first = format!("{folder}/{name}").replace('\\', "/");
        let mut candidates = vec![first.clone()];
        candidates.extend(extensions.iter().map(|extension| format!("{first}{extension}")));
        let (mut status, mut location) = ("missing", Value::Null);
        let mut hit_local = false;
        for candidate in &candidates {
            let lower = candidate.to_lowercase();
            if let Some(path) = local.get(&lower) {
                (status, location) = ("project", json!(path));
                used.insert(lower);
                hit_local = true;
                break;
            }
            if entries.contains(&lower) {
                (status, location) = ("project", json!(format!("{}:{candidate}", settings.engine.traits().archive)));
                hit_local = true;
                break;
            }
        }
        if !hit_local {
            for (rtp_name, base) in &rtps {
                let hit = candidates.iter().find(|candidate| base.as_ref().is_some_and(|base| base.join(candidate).is_file()));
                if let Some(hit) = hit {
                    (status, location) = ("rtp", json!(format!("RTP {rtp_name}:{hit}")));
                    break;
                }
            }
        }
        let mut row = Map::new();
        row.insert("folder".into(), json!(folder));
        row.insert("name".into(), json!(name));
        row.insert("status".into(), json!(status));
        row.insert("file".into(), location);
        row.insert("first_use".into(), json!(place));
        row.insert("count".into(), json!(1));
        seen.insert(key, found.len());
        found.push(row);
    }
    let unused: Vec<String> = files.iter().filter(|path| ["graphics", "audio", "movies"].contains(&lower_parts(path)[0].as_str()) && !used.contains(&posix(path).to_lowercase())).map(|path| posix(path)).collect();
    let pick = |status: &str| Value::Array(found.iter().filter(|row| row["status"] == status).cloned().map(Value::Object).collect());
    json!({
        "rtp": rtps.iter().map(|(name, base)| json!({"name": name, "installed": base.as_ref().map(|base| path_text(base))})).collect::<Vec<_>>(),
        "missing": pick("missing"),
        "rtp_only": pick("rtp"),
        "unused": unused,
        "referenced": found.len(),
    })
}

pub fn readme(engine: Engine, project: &Path, assets: Option<&Value>) -> Vec<u8> {
    let name = project.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
    let traits = engine.traits();
    let mut lines = vec![
        name,
        String::new(),
        "Run Game.exe to play.".into(),
        String::new(),
        format!("This game runs on Lunetile, an {} compatible runtime ({}).", traits.title, traits.dll),
        "Lunetile is MIT licensed (LICENSE). Bundled third-party components keep their own licenses; see licenses/.".into(),
        "The game's own data, graphics, audio and Game.exe are not covered by those licenses.".into(),
    ];
    if let Some(assets) = assets {
        if assets["rtp_only"].as_array().is_some_and(|rows| !rows.is_empty()) {
            let names: Vec<&str> = assets["rtp"].as_array().unwrap().iter().map(|row| row["name"].as_str().unwrap()).collect();
            lines.push(String::new());
            lines.push(format!("This game needs the {} RTP ({}) installed on this PC.", traits.title, names.join(", ")));
        }
    }
    (lines.join("\r\n") + "\r\n").into_bytes()
}

pub struct Options<'a> {
    pub includes: &'a [PathBuf],
    pub name: Option<&'a str>,
    /// None skips the asset check; Some(None) uses the embedded Ruby helper.
    pub ruby: Option<Option<&'a Path>>,
    pub ini_encoding: Option<TextEncoding>,
}

pub fn package(project: &Path, output: &Path, options: &Options) -> Result<Value> {
    let project = resolve(project).map_err(|_| package_error(Code::UnsupportedProject, "Project folder does not exist"))?;
    let output = {
        let absolute = absolute(output)?;
        match (absolute.parent().map(resolve), absolute.file_name()) {
            (Some(Ok(parent)), Some(name)) => parent.join(name),
            _ => absolute,
        }
    };
    if !project.is_dir() {
        return Err(package_error(Code::UnsupportedProject, "Project folder does not exist"));
    }
    if output.exists() {
        return Err(package_error(Code::OutputExists, "Output already exists; refusing to overwrite"));
    }
    if is_relative_to(&output, &project) {
        return Err(package_error(Code::Usage, "Write the ZIP outside the project folder"));
    }
    if suffix(&output) != ".zip" {
        return Err(package_error(Code::Usage, "Output must be a .zip file"));
    }
    let settings = check_project(&project, options.ini_encoding)?;
    let (files, excluded) = collect(settings.engine, &project, options.includes)?;
    let hash_all = || -> Result<Vec<String>> { files.iter().map(|path| sha256_file(&project.join(path))).collect() };
    let before = hash_all()?;
    let archive_path = project.join(settings.engine.traits().archive);
    let archive = if archive_path.is_file() { Some(Archive::open(&archive_path)?) } else { None };
    let assets = match options.ruby {
        None => None,
        Some(ruby_path) => {
            let toolkit;
            let ruby_exe = match ruby_path {
                Some(path) => path.to_path_buf(),
                None => {
                    toolkit = Toolkit::open()?;
                    toolkit.ruby()?
                }
            };
            let mut references = data_references(&project, archive.as_ref(), &settings, &ruby_exe)?;
            references.extend(script_references(&project, archive.as_ref(), &settings)?);
            Some(check_assets(&files, archive.as_ref(), &settings, &references, |name| rtp_path(settings.engine, name)))
        }
    };
    let mut notices: Vec<(String, &'static [u8])> = resources::notices().into_iter().map(|(name, data)| (name.to_string(), data)).collect();
    // LICENSE first, then licenses/* in Windows path order.
    notices.sort_by_key(|(name, _)| (name != "LICENSE", name.to_lowercase()));
    let taken: HashSet<String> = files.iter().map(|path| posix(path).to_lowercase()).collect();
    for target in notices.iter().map(|(name, _)| name.as_str()).chain(["README.txt"]) {
        if taken.contains(&target.to_lowercase()) {
            return Err(package_error(Code::Usage, format!("Project file {target} collides with a packaged notice")));
        }
    }
    let output_name = output.file_name().unwrap().to_string_lossy().to_string();
    let stem = match output_name.rfind('.') {
        Some(at) if at > 0 => output_name[..at].to_string(),
        _ => output_name.clone(),
    };
    let top = options.name.map(str::to_string).unwrap_or(stem);
    if top.is_empty() || top.contains(['/', '\\']) {
        return Err(package_error(Code::Usage, "Invalid top folder name"));
    }
    let mut items: Vec<(String, Source)> = files.iter().map(|path| (posix(path), Source::File(project.join(path)))).collect();
    items.extend(notices.into_iter().map(|(name, data)| (name, Source::Bytes(data.to_vec()))));
    items.push(("README.txt".into(), Source::Bytes(readme(settings.engine, &project, assets.as_ref()))));
    items.sort_by(|a, b| a.0.cmp(&b.0));
    let names: Vec<String> = items.iter().map(|(name, _)| name.clone()).collect();
    let entries: Vec<(String, Source)> = items.into_iter().map(|(name, source)| (format!("{top}/{name}"), source)).collect();
    let temporary = output.with_file_name(format!("{output_name}.partial"));
    if temporary.exists() {
        return Err(package_error(Code::OutputExists, format!("{} exists; remove it first", path_text(&temporary))));
    }
    let written = (|| -> Result<Vec<String>> {
        let hashes = zipfile::write(&temporary, &entries, zipfile::zip_time()?)?;
        let read = zipfile::verify(&temporary)?;
        for ((name, expected), (read_name, actual)) in names.iter().zip(&hashes).zip(&read) {
            if *read_name != format!("{top}/{name}") || actual != expected {
                return Err(package_error(Code::InvalidData, format!("ZIP content mismatch: {name}")));
            }
        }
        if read.len() != hashes.len() {
            return Err(package_error(Code::InvalidData, "ZIP checksum validation failed"));
        }
        std::fs::rename(&temporary, &output)?;
        Ok(hashes)
    })();
    let hashes = match written {
        Ok(hashes) => hashes,
        Err(error) => {
            let _ = std::fs::remove_file(&temporary);
            return Err(error);
        }
    };
    if hash_all()? != before {
        std::fs::remove_file(&output)?;
        return Err(package_error(Code::InvalidData, "Project files changed while packaging; ZIP removed"));
    }
    let mut included: Vec<(String, String)> = names.into_iter().zip(hashes).collect();
    included.sort();
    let mut report = Map::new();
    report.insert("format".into(), json!("Lunetile game package 1"));
    report.insert("zip".into(), json!(path_text(&output)));
    report.insert("zip_sha256".into(), json!(sha256_file(&output)?));
    report.insert("top_folder".into(), json!(top));
    report.insert("included".into(), Value::Array(included.into_iter().map(|(path, digest)| json!({"path": path, "sha256": digest})).collect()));
    report.insert("excluded".into(), Value::Array(excluded));
    report.insert("assets".into(), assets.unwrap_or(Value::Null));
    let report = Value::Object(report);
    write_text(&PathBuf::from(format!("{}.report.json", path_text(&output))), &json_dump(&report))?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_and_excluded_files() {
        for path in ["Game.exe", "GAME.INI", "Data/Map001.rxdata", "Graphics/Pictures/a/b.PNG", "Audio/SE/s.ogg", "Fonts/f.ttf"] {
            assert!(packed(Engine::Xp, Path::new(path)), "{path}");
        }
        for path in ["lunetilevxa.dll", "Game.rgss3a", "Data/Map001.rvdata2", "Movies/op.ogv", "Graphics/System/Window.png"] {
            assert!(packed(Engine::Vxa, Path::new(path)) && (path.starts_with("Graphics") || !packed(Engine::Xp, Path::new(path))), "{path}");
        }
        for path in ["Data/sub/x.rxdata", "notes.txt", "Graphics/Pictures/thumbs.db", "Saves/RGSSXP/Save1.rxdata"] {
            assert!(!packed(Engine::Xp, Path::new(path)), "{path}");
        }
        assert_eq!(exclusion_reason(Path::new("Saves/x")), "player saves and settings");
        assert_eq!(exclusion_reason(Path::new("Data/Scripts.rxdata.bak12")), "backup");
        assert_eq!(exclusion_reason(Path::new("Save1.rxdata.tmp-1-2")), "temporary save file");
        assert_eq!(exclusion_reason(Path::new("RGSS104E.dll")), "original engine DLL");
        assert_eq!(exclusion_reason(Path::new("System/RGSS301.dll")), "original engine DLL");
        assert_eq!(exclusion_reason(Path::new("notes.txt")), "not a game file (add it with --include)");
    }

    #[test]
    fn readme_mentions_rtp_only_when_needed() {
        let plain = String::from_utf8(readme(Engine::Xp, Path::new("My Game"), None)).unwrap();
        assert!(plain.starts_with("My Game\r\n\r\nRun Game.exe to play.\r\n") && !plain.contains("RTP"));
        let assets = json!({"rtp": [{"name": "Standard"}], "rtp_only": [{}]});
        for engine in Engine::ALL {
            let text = String::from_utf8(readme(engine, Path::new("x"), Some(&assets))).unwrap();
            assert!(text.contains(&format!("{} RTP (Standard) installed", engine.traits().title)) && text.contains(engine.traits().dll));
        }
    }
}
