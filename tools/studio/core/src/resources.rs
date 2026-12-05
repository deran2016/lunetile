//! Files embedded at build time (see build.rs) and their extraction for the Ruby helper.
use crate::error::{Code, Error, Result};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

include!(concat!(env!("OUT_DIR"), "/resources.rs"));

pub const RUNTIME_DLL: &str = "build/runtime-native/bin/Release/Lunetile.dll";
pub const RUBY_HELPER: &str = "build/runtime-native/bin/Release/rgssxp-ruby.exe";

pub fn sha256(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn get(name: &str) -> Option<&'static [u8]> {
    FILES.iter().find(|(path, _)| *path == name).map(|(_, data)| *data)
}

pub fn bytes(name: &str) -> Result<&'static [u8]> {
    get(name).ok_or_else(|| Error::new(Code::Helper, format!("This build does not include {name}; build the runtime first")))
}

pub fn text(name: &str) -> &'static str {
    std::str::from_utf8(get(name).unwrap_or_else(|| panic!("resource {name} is embedded by build.rs"))).expect("UTF-8 resource")
}

/// Every embedded notice under licenses/, plus LICENSE.
pub fn notices() -> Vec<(&'static str, &'static [u8])> {
    FILES.iter().filter(|(name, _)| *name == "LICENSE" || name.starts_with("licenses/")).copied().collect()
}

/// A folder holding verified copies of the embedded files, keyed by the build's content hash.
pub struct Toolkit {
    pub root: PathBuf,
}

fn build_id() -> String {
    let mut digest = Sha256::new();
    for (name, data) in FILES {
        digest.update(name.as_bytes());
        digest.update([0]);
        digest.update(Sha256::digest(data));
    }
    digest.finalize().iter().take(8).map(|byte| format!("{byte:02x}")).collect()
}

fn base_folder() -> PathBuf {
    if let Some(folder) = std::env::var_os("LUNETILE_TOOLKIT_DIR") {
        return PathBuf::from(folder);
    }
    match std::env::var_os("LOCALAPPDATA") {
        Some(folder) => PathBuf::from(folder).join("Lunetile").join("tools"),
        None => std::env::temp_dir().join("Lunetile").join("tools"),
    }
}

impl Toolkit {
    /// Extract (or reuse after hash verification) every embedded file.
    pub fn open() -> Result<Toolkit> {
        let root = base_folder().join(build_id());
        for (name, data) in FILES {
            let path = root.join(name);
            let current = std::fs::read(&path).ok();
            if current.as_deref() == Some(*data) {
                continue;
            }
            std::fs::create_dir_all(path.parent().expect("nested resource"))?;
            let temporary = path.with_extension(format!("partial-{}", std::process::id()));
            std::fs::write(&temporary, data)?;
            if std::fs::rename(&temporary, &path).is_err() {
                // Another process may hold the file open; accept it only if it is already correct.
                let _ = std::fs::remove_file(&temporary);
                if std::fs::read(&path).ok().as_deref() != Some(*data) {
                    return Err(Error::new(Code::Helper, format!("Cannot prepare {}", path.display())));
                }
            }
        }
        Ok(Toolkit { root })
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    pub fn ruby(&self) -> Result<PathBuf> {
        bytes(RUBY_HELPER)?;
        Ok(self.path(RUBY_HELPER))
    }

    pub fn has(&self, name: &str) -> bool {
        get(name).is_some() && Path::new(&self.path(name)).is_file()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolkit_extracts_verified_files() {
        assert!(get("src/runtime/abi.json").is_some());
        assert!(notices().iter().any(|(name, _)| *name == "licenses/zlib-LICENSE"));
        let toolkit = Toolkit::open().unwrap();
        for (name, data) in FILES {
            assert_eq!(std::fs::read(toolkit.path(name)).unwrap(), *data);
        }
        if let Ok(ruby) = toolkit.ruby() {
            crate::ruby::check(&ruby).unwrap();
        }
    }
}
