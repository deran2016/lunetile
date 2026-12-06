// Shared by the cli and studio build scripts: version information and the application
// manifest. Unsigned executables without them look more like droppers to antivirus
// heuristics, and Windows shows no publisher, product or description for them.
use std::path::Path;

pub fn embed(description: &str, original_name: &str) {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let resources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../resources");
    let manifest = resources.join("lunetile.manifest");
    println!("cargo:rerun-if-changed={}", manifest.display());
    println!("cargo:rerun-if-changed={}", resources.join("windows_resources.rs").display());
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let mut parts: Vec<u16> = version.split(['.', '-', '+']).take(3).map(|part| part.parse().unwrap_or(0)).collect();
    parts.resize(4, 0);
    let numbers = parts.iter().map(u16::to_string).collect::<Vec<_>>().join(",");
    let manifest_path = manifest.to_string_lossy().replace('\\', "\\\\");
    let script = format!(
        r#"#pragma code_page(65001)
#include <winver.h>
1 24 "{manifest_path}"
VS_VERSION_INFO VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS VOS_NT_WINDOWS32
FILETYPE VFT_APP
FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "Lunetile project"
      VALUE "FileDescription", "{description}"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "{original_name}"
      VALUE "LegalCopyright", "MIT License"
      VALUE "OriginalFilename", "{original_name}"
      VALUE "ProductName", "Lunetile"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("lunetile.rc");
    std::fs::write(&out, script).unwrap();
    embed_resource::compile(&out, embed_resource::NONE).manifest_required().unwrap();
}
