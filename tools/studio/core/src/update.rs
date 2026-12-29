//! Bring a converted project back to this tool's runtime: replace an older Lunetile DLL and
//! restore the Game.ini Library key that RPG Maker resets when it saves.
use crate::engine::Engine;
use crate::error::{Code, Error, Result};
use crate::ini::{read_project_ini, TextEncoding};
use crate::migrate::{detect_engine, is_converted};
use crate::pe;
use crate::project::{atomic_write, json_dump_indent, resolve, sha256_file};
use crate::resources::{self, sha256};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// What `update` would change in a converted project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    /// Game.ini no longer selects the Lunetile DLL.
    pub library_reset: bool,
    /// The Lunetile DLL is missing or is not the given build.
    pub outdated: bool,
}

#[derive(Debug)]
pub struct Updated {
    pub engine: Engine,
    pub from: Option<String>,
    pub to: String,
    pub library_restored: bool,
    /// Copy of the replaced DLL.
    pub backup: Option<PathBuf>,
}

fn library_selected(project: &Path, engine: Engine, ini_encoding: Option<TextEncoding>) -> Result<bool> {
    let path = project.join("Game.ini");
    if !path.is_file() {
        return Ok(false);
    }
    let (ini, _) = read_project_ini(&std::fs::read(path)?, ini_encoding)?;
    Ok(ini.get_ci("Game", "Library").is_some_and(|library| library.eq_ignore_ascii_case(engine.traits().dll)))
}

/// None when the folder is not a converted project.
pub fn state(project: &Path, engine: Engine, dll: &[u8], ini_encoding: Option<TextEncoding>) -> Result<Option<State>> {
    let selected = library_selected(project, engine, ini_encoding)?;
    if !selected && !is_converted(project) {
        return Ok(None);
    }
    let current = project.join(engine.traits().dll);
    let outdated = !current.is_file() || sha256_file(&current)? != sha256(dll);
    Ok(Some(State { library_reset: !selected, outdated }))
}

pub fn update(project: &Path, dll: Option<&Path>, ini_encoding: Option<TextEncoding>) -> Result<Updated> {
    let project = resolve(project).map_err(|_| Error::new(Code::UnsupportedProject, "Project folder does not exist"))?;
    let engine = detect_engine(&project, None, ini_encoding)?;
    let traits = engine.traits();
    let dll = match dll {
        Some(path) => std::fs::read(path)?,
        None => resources::bytes(traits.runtime)?.to_vec(),
    };
    let to = sha256(&dll);
    if to == engine.original_dll() {
        return Err(Error::new(Code::Runtime, "Independently built runtime DLL is required"));
    }
    pe::inspect(&dll, resources::text(traits.abi))?;
    let Some(state) = state(&project, engine, &dll, ini_encoding)? else {
        return Err(Error::new(Code::NotConverted, "This project is not converted; use lunetile migrate first"));
    };
    if sha256_file(&project.join("Game.exe"))? != engine.launcher() {
        return Err(Error::new(Code::Runtime, "Game.exe does not match the verified original launcher"));
    }
    let target = project.join(traits.dll);
    let manifest_path = project.join("migration/manifest.json");
    let old = if target.is_file() { Some(std::fs::read(&target)?) } else { None };
    let from = old.as_deref().map(sha256);
    // Everything that can be refused is prepared before the first file changes.
    let ini = if state.library_reset {
        let path = project.join("Game.ini");
        let (mut ini, _) = read_project_ini(&std::fs::read(&path)?, ini_encoding)?;
        let section = match ini.find_section("Game")[..] {
            [index] => ini.sections[index].0.clone(),
            _ => return Err(Error::new(Code::InvalidData, "Game.ini needs exactly one [Game] section")),
        };
        ini.set(&section, "Library", traits.dll);
        Some((path, ini.to_utf16()))
    } else {
        None
    };
    let manifest = if state.outdated && is_converted(&project) {
        let mut manifest: Value = serde_json::from_slice(&std::fs::read(&manifest_path)?).map_err(|error| Error::new(Code::InvalidData, format!("migration/manifest.json: {error}")))?;
        manifest["runtime_sha256"] = json!(to);
        let entry = json!({"from": from, "to": to});
        match manifest["runtime_updates"].as_array_mut() {
            Some(rows) => rows.push(entry),
            None => manifest["runtime_updates"] = json!([entry]),
        }
        Some(json_dump_indent(&manifest, 2).replace('\n', "\r\n"))
    } else {
        None
    };
    let mut backup = None;
    if state.outdated {
        if let (Some(old), Some(from)) = (&old, &from) {
            let path = project.join(format!("migration/runtime-backup/{}-{}.dll", traits.dll.trim_end_matches(".dll"), &from[..12]));
            std::fs::create_dir_all(path.parent().expect("nested path"))?;
            atomic_write(&path, old)?;
            backup = Some(path);
        }
        // Windows refuses this while the game runs.
        atomic_write(&target, &dll).map_err(|error| Error::new(Code::Io, format!("Cannot replace {}; close the game first: {}", traits.dll, error.message)))?;
        if let Some(manifest) = manifest {
            if let Err(error) = atomic_write(&manifest_path, manifest.as_bytes()) {
                match &old {
                    Some(old) => atomic_write(&target, old)?,
                    None => std::fs::remove_file(&target)?,
                }
                return Err(error);
            }
        }
    }
    if let Some((path, bytes)) = ini {
        atomic_write(&path, &bytes)?;
    }
    Ok(Updated { engine, from, to, library_restored: state.library_reset, backup })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::TempDir;

    /// A converted project with the real launcher, or None without template-xp and a built runtime.
    fn project(library: &str) -> Option<(TempDir, PathBuf)> {
        resources::get(resources::RUNTIME_DLL)?;
        let launcher = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../template-xp/Game.exe")).ok()?;
        let dir = TempDir::new("lunetile-update-").unwrap();
        let root = dir.path.join("Game");
        std::fs::create_dir_all(root.join("migration")).unwrap();
        std::fs::write(root.join("Game.exe"), launcher).unwrap();
        std::fs::write(root.join("Lunetile.dll"), b"older build").unwrap();
        std::fs::write(root.join("Game.ini"), format!("[Game]\r\nLibrary={library}\r\nTitle=T\r\n[RGSSXP]\r\nDataEncoding=CP949\r\n")).unwrap();
        std::fs::write(root.join("migration/manifest.json"), r#"{"format":"RGSSXP migration 1","runtime_sha256":"old","z":"한글"}"#).unwrap();
        Some((dir, root))
    }

    #[test]
    fn replaces_old_runtime_with_backup_and_manifest() {
        let Some((_dir, root)) = project("Lunetile.dll") else { return };
        let embedded = resources::bytes(resources::RUNTIME_DLL).unwrap();
        assert_eq!(state(&root, Engine::Xp, embedded, None).unwrap(), Some(State { library_reset: false, outdated: true }));
        let ini = std::fs::read(root.join("Game.ini")).unwrap();
        let result = update(&root, None, None).unwrap();
        assert_eq!(std::fs::read(root.join("Lunetile.dll")).unwrap(), embedded);
        assert_eq!(std::fs::read(result.backup.unwrap()).unwrap(), b"older build");
        assert_eq!(std::fs::read(root.join("Game.ini")).unwrap(), ini);
        let manifest: Value = serde_json::from_slice(&std::fs::read(root.join("migration/manifest.json")).unwrap()).unwrap();
        assert_eq!((manifest["runtime_sha256"].as_str(), manifest["z"].as_str()), (Some(result.to.as_str()), Some("한글")));
        assert_eq!(manifest["runtime_updates"][0]["from"], sha256(b"older build"));
        // Running it again changes nothing.
        let again = update(&root, None, None).unwrap();
        assert!(again.backup.is_none() && again.from.as_deref() == Some(result.to.as_str()) && !again.library_restored);
    }

    #[test]
    fn restores_game_ini_after_an_editor_save() {
        let Some((_dir, root)) = project("RGSS104E.dll") else { return };
        assert!(update(&root, None, None).unwrap().library_restored);
        let (ini, _) = read_project_ini(&std::fs::read(root.join("Game.ini")).unwrap(), None).unwrap();
        assert_eq!((ini.get_ci("Game", "Library"), ini.get_ci("RGSSXP", "DataEncoding")), (Some("Lunetile.dll"), Some("CP949")));
    }

    #[test]
    fn refuses_original_projects_and_bad_runtimes() {
        let Some((dir, root)) = project("RGSS104E.dll") else { return };
        let bad = dir.path.join("bad.dll");
        std::fs::write(&bad, b"MZ").unwrap();
        assert_eq!(update(&root, Some(&bad), None).unwrap_err().code, Code::Runtime);
        std::fs::remove_dir_all(root.join("migration")).unwrap();
        assert_eq!(update(&root, None, None).unwrap_err().code, Code::NotConverted);
        assert_eq!(std::fs::read(root.join("Lunetile.dll")).unwrap(), b"older build");
    }
}
