//! Everything that differs between the two RPG Maker versions the tools support.
use crate::resources;
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    Xp,
    Vxa,
}

pub struct Traits {
    /// Name of the RPG Maker version in messages.
    pub title: &'static str,
    /// `engine:` argument of scripts/check_scripts.rb.
    pub analyzer: &'static str,
    /// Runtime DLL beside Game.exe, the embedded copy and its launcher contract.
    pub dll: &'static str,
    pub runtime: &'static str,
    pub abi: &'static str,
    /// Encrypted archive.
    pub archive: &'static str,
    pub data_extension: &'static str,
    pub scripts: &'static str,
    /// Converted scripts of an encrypted project; the archive stays as it is.
    pub archive_scripts: &'static str,
    /// Editor process that overwrites the script file when it saves.
    pub editor: &'static str,
    pub rtp_keys: &'static [&'static str],
    pub rtp_registry: &'static str,
}

static XP: Traits = Traits {
    title: "RPG Maker XP",
    analyzer: "engine:xp",
    dll: "Lunetile.dll",
    runtime: "build/runtime-native/bin/Release/Lunetile.dll",
    abi: "src/runtime/abi.json",
    archive: "Game.rgssad",
    data_extension: ".rxdata",
    scripts: "Data/Scripts.rxdata",
    archive_scripts: "Data/Scripts-RGSSXP.rxdata",
    editor: "RPGXP.exe",
    rtp_keys: &["RTP1", "RTP2", "RTP3"],
    rtp_registry: r"SOFTWARE\Enterbrain\RGSS\RTP",
};

static VXA: Traits = Traits {
    title: "RPG Maker VX Ace",
    analyzer: "engine:vxa",
    dll: "LunetileVXA.dll",
    runtime: "build/runtime-native/bin/Release/LunetileVXA.dll",
    abi: "src/runtime/abi_vxa.json",
    archive: "Game.rgss3a",
    data_extension: ".rvdata2",
    scripts: "Data/Scripts.rvdata2",
    archive_scripts: "Data/Scripts-LunetileVXA.rvdata2",
    editor: "RPGVXAce.exe",
    rtp_keys: &["RTP"],
    rtp_registry: r"SOFTWARE\Enterbrain\RGSS3\RTP",
};

const ORIGINAL_EXE: &str = "0ed9b5139edb0ad0f0f4b5b88dd0265ddbf56d36d6f173d6a22f3b23e8212e22";
const ORIGINAL_DLL: &str = "7b6acb5e2c245b8cfda77fced2cc0e94108384cd1b9ffc8510e7304fcb9feb6c";

fn vxa_baseline(key: &str) -> String {
    let value: Value = serde_json::from_str(resources::text("src/runtime/vxa_stock_scripts.json")).expect("embedded JSON");
    value[key].as_str().expect("VX Ace baseline hash").to_string()
}

impl Engine {
    pub const ALL: [Engine; 2] = [Engine::Xp, Engine::Vxa];

    pub fn traits(self) -> &'static Traits {
        match self {
            Engine::Xp => &XP,
            Engine::Vxa => &VXA,
        }
    }

    /// SHA-256 of the verified original Game.exe.
    pub fn launcher(self) -> String {
        match self {
            Engine::Xp => ORIGINAL_EXE.into(),
            Engine::Vxa => vxa_baseline("launcher_sha256"),
        }
    }

    /// SHA-256 of the original RGSS DLL, which is never accepted as a Lunetile runtime.
    pub fn original_dll(self) -> String {
        match self {
            Engine::Xp => ORIGINAL_DLL.into(),
            Engine::Vxa => vxa_baseline("original_dll_sha256"),
        }
    }

    /// The engine a script archive belongs to, by its extension.
    pub fn of_scripts(path: &str) -> Engine {
        if path.to_lowercase().ends_with(VXA.data_extension) {
            Engine::Vxa
        } else {
            Engine::Xp
        }
    }

    /// The engine whose encrypted archive lies in the folder.
    pub fn of_archive(project: &Path) -> Option<Engine> {
        Engine::ALL.into_iter().find(|engine| project.join(engine.traits().archive).is_file())
    }
}
