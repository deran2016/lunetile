//! Embeds the runtime binaries, Ruby helpers, JSON tables and license notices the tool needs,
//! so the finished exe runs on its own. Paths are relative to the repository root.
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const FILES: &[&str] = &[
    "build/runtime-native/bin/Release/Lunetile.dll",
    "build/runtime-native/bin/Release/LunetileVXA.dll",
    "build/runtime-native/bin/Release/rgssxp-ruby.exe",
    "src/runtime/abi.json",
    "src/runtime/abi_vxa.json",
    "src/runtime/migration_rules.json",
    "src/runtime/legacy_pacing.json",
    "src/runtime/rpg_schema.json",
    "src/runtime/stock_scripts.json",
    "src/runtime/script_compat.rb",
    "src/runtime/stock_timing.rb",
    "src/runtime/text.rb",
    "src/runtime/vxa_entry.rb",
    "src/runtime/vxa_schema.json",
    "src/runtime/vxa_stock.rb",
    "src/runtime/vxa_stock_scripts.json",
    "src/runtime/widescreen.rb",
    "src/runtime/xp_entry.rb",
    "scripts/check_project_data.rb",
    "scripts/check_scripts.rb",
    "scripts/check_vxa_data.rb",
    "scripts/event_scripts.rb",
    "scripts/list_game_assets.rb",
    "LICENSE",
];

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../..").canonicalize().unwrap();
    let mut names: Vec<String> = FILES.iter().map(|name| name.to_string()).collect();
    let mut licenses: Vec<String> = std::fs::read_dir(root.join("licenses")).unwrap().map(|item| item.unwrap().path()).filter(|path| path.is_file()).map(|path| format!("licenses/{}", path.file_name().unwrap().to_string_lossy())).collect();
    licenses.sort();
    names.extend(licenses);
    println!("cargo:rerun-if-changed={}", root.join("licenses").display());
    let mut out = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    for name in &names {
        let path = root.join(name);
        println!("cargo:rerun-if-changed={}", path.display());
        if path.is_file() {
            writeln!(out, "    ({name:?}, include_bytes!({:?})),", path.display().to_string()).unwrap();
        } else if name.starts_with("build/") {
            // Runtime not built yet: the tool reports it instead of failing the Rust build.
            println!("cargo:warning=runtime binary missing, not embedded: {name}");
        } else {
            panic!("missing resource {}", path.display());
        }
    }
    out.push_str("];\n");
    std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("resources.rs"), out).unwrap();
}
