//! Copy a reviewed stock project to the Lunetile runtime; never overwrite
//! (port of scripts/migrate_project.py and scripts/migrate_vxa.py).
pub use crate::engine::Engine;
use crate::error::{Code, Error, Result};
use crate::ini::{read_project_ini, Ini, TextEncoding};
use crate::marshal::{self, Entry};
use crate::project::{is_relative_to, path_text, posix, resolve, sha256_file, splitlines, suffix, walk, Item, TempDir};
use crate::resources::{self, sha256, Toolkit};
use crate::rgssad::{self, Archive};
use crate::transform::{self, Features};
use crate::{check, pe, ruby};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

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
        for engine in Engine::ALL {
            if launcher == engine.launcher() {
                add(engine, &mut signals);
            }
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

/// The same for the VX Ace classes in vxa_schema.json; enclosing classes come first.
pub fn vxa_declarations() -> String {
    let schema: Map<String, Value> = serde_json::from_str(resources::text("src/runtime/vxa_schema.json")).expect("embedded JSON");
    let mut classes: BTreeMap<(usize, String), Vec<String>> = BTreeMap::new();
    for (name, fields) in &schema {
        let parts: Vec<&str> = name.split("::").collect();
        for count in 2..parts.len() {
            classes.entry((count - 1, parts[..count].join("::"))).or_default();
        }
        let fields = fields.as_array().unwrap().iter().map(|field| format!(":{}", field.as_str().unwrap())).collect();
        classes.insert((parts.len() - 1, name.clone()), fields);
    }
    let mut declarations = vec!["module RPG; end".to_string()];
    declarations.extend(classes.into_iter().map(|((_, name), fields)| format!("class {name}; attr_accessor {}; end", fields.join(","))));
    declarations.join("\n")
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
    name.starts_with("scripts") && (name.ends_with(".rxdata") || name.ends_with(".rvdata2"))
}

/// Folder for the Ruby code found inside events, when it may be kept.
const EVENT_FOLDER: &str = "event-scripts";

/// Load every data file with the Ruby helper. XP returns its text conversions; VX Ace text is already encoded.
#[allow(clippy::too_many_arguments)]
fn inspect_data(engine: Engine, source: &Path, archive: Option<&Archive>, ruby_exe: &Path, staging: &Path, project: &Path, data_encoding: Option<TextEncoding>, event_scripts: bool) -> Result<Value> {
    let inspection = staging.join("inspection");
    std::fs::create_dir(&inspection)?;
    let extension = engine.traits().data_extension;
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    match archive {
        Some(archive) => {
            for name in archive.entries.keys() {
                let nested = engine == Engine::Vxa && name.iter().filter(|byte| **byte == b'/').count() != 1;
                if name.starts_with(b"data/") && name.ends_with(extension.as_bytes()) && !nested {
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
                    if name.to_lowercase().ends_with(extension) && !script_archive(&name) && entry.file_type()?.is_file() {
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
    let changes = staging.join("text-changes.rxdata");
    let mut arguments = vec![path_text(&checker), path_text(&inspection)];
    let events = transform::resource_text("scripts/event_scripts.rb") + "\n";
    let script = match engine {
        Engine::Xp => {
            arguments.push(data_encoding.map(TextEncoding::name).unwrap_or("ASCII").to_string());
            arguments.push(path_text(&changes));
            let setup = "module RGSSXP; DATA_ENCODING = ARGV[1]=='ASCII' ? 'UTF-8' : ARGV[1]; end\n";
            rpg_declarations() + setup + &transform::resource_text("src/runtime/text.rb") + "\n" + &events + &transform::resource_text("scripts/check_project_data.rb")
        }
        Engine::Vxa => vxa_declarations() + "\n" + &events + &transform::resource_text("scripts/check_vxa_data.rb"),
    };
    write_text(&checker, &script)?;
    if event_scripts {
        let folder = staging.join(EVENT_FOLDER);
        std::fs::create_dir(&folder)?;
        arguments.push(path_text(&folder));
    }
    let output = ruby::run(ruby_exe, arguments)?;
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
        let subject = if engine == Engine::Vxa { "VX Ace data" } else { "Project data" };
        return Err(Error::new(code, format!("{subject} inspection failed: {stderr}")));
    }
    if engine == Engine::Vxa {
        return Ok(Value::Null);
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
    pub features: Features,
}

type Findings = Vec<(Map<String, Value>, String)>;

/// Manifest row and report line for one analyzer finding.
fn finding_row(mut row: Map<String, Value>, place: &str, found: &check::Found) -> (Map<String, Value>, String) {
    row.insert("line".into(), json!(found.line));
    row.insert("level".into(), json!(found.level));
    row.insert("code".into(), json!(found.code));
    row.insert("message".into(), json!(found.message));
    (row, format!("{place}:{}: {} [{}] {}\n", found.line, found.level, found.code, found.message))
}

/// What the analyzer says about the kept user scripts, already written to migration/sources.
fn custom_findings(engine: Engine, mapping: &[Value], toolkit: &Toolkit, ruby_exe: &Path, profiles: &[&str], staging: &Path) -> Result<Findings> {
    let names: BTreeMap<String, (&Value, &str)> = mapping.iter().filter(|row| row["kind"] == "custom").map(|row| (format!("{:03}.rb", row["index"].as_u64().unwrap()), (&row["index"], row["name"].as_str().unwrap()))).collect();
    let mut files: Vec<(u64, String)> = names.iter().map(|(file, (index, _))| (index.as_u64().unwrap(), format!("project/migration/sources/{file}"))).collect();
    files.sort();
    let files: Vec<String> = files.into_iter().map(|(_, file)| file).collect();
    let found = check::run_analyzer(toolkit, ruby_exe, engine, Some(profiles), staging, &files)?;
    let rows = found.iter().map(|found| {
        let (index, name) = names.get(&found.file).ok_or_else(|| Error::new(Code::Helper, format!("Unexpected analyzer output: {}", found.file)))?;
        let row = Map::from_iter([("index".to_string(), (*index).clone()), ("name".to_string(), json!(name))]);
        Ok(finding_row(row, &format!("script {index} ({name})"), found))
    });
    rows.collect()
}

/// Number of kept event scripts and their findings; code that Ruby 4 cannot load stops the conversion.
fn event_findings(engine: Engine, toolkit: &Toolkit, ruby_exe: &Path, profiles: &[&str], staging: &Path) -> Result<(usize, Findings)> {
    let text = pipe_text(&std::fs::read(staging.join(EVENT_FOLDER).join("places.txt"))?);
    let places = splitlines(&text);
    let files: Vec<String> = (0..places.len()).map(|index| format!("{EVENT_FOLDER}/{index:03}.rb")).collect();
    let found = check::run_analyzer(toolkit, ruby_exe, engine, Some(profiles), staging, &files)?;
    let mut rows = Findings::new();
    let mut broken = Vec::new();
    for found in &found {
        let place = found.file.trim_end_matches(".rb").parse::<usize>().ok().and_then(|index| places.get(index)).ok_or_else(|| Error::new(Code::Helper, format!("Unexpected analyzer output: {}", found.file)))?;
        if found.code == "syntax" {
            broken.push(format!("{place}: line {}: {}", found.line, found.message));
        }
        rows.push(finding_row(Map::from_iter([("place".to_string(), json!(place))]), place, found));
    }
    if !broken.is_empty() {
        let mut lines = vec![format!("{} event scripts cannot run on Ruby 4:", broken.len())];
        lines.extend(broken.iter().take(100).cloned());
        if broken.len() > 100 {
            lines.push(format!("... and {} more", broken.len() - 100));
        }
        return Err(Error::new(Code::EventSyntax, lines.join("\n")));
    }
    Ok((places.len(), rows))
}

/// Record what the analyzer found in kept user code: manifest rows and migration/script-report.txt.
fn report_scripts(manifest: &mut Map<String, Value>, custom: Option<Findings>, events: Option<Findings>, project: &Path) -> Result<()> {
    let mut report = String::new();
    for (key, findings) in [("custom_script_findings", custom), ("event_script_findings", events)] {
        let Some(findings) = findings else { continue };
        let (rows, lines): (Vec<_>, Vec<_>) = findings.into_iter().unzip();
        manifest.insert(key.into(), Value::Array(rows.into_iter().map(Value::Object).collect()));
        report += &lines.concat();
    }
    std::fs::write(project.join("migration/script-report.txt"), if report.is_empty() { "No findings\n" } else { &report })?;
    Ok(())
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
fn check_launcher(engine: Engine, source: &Path) -> Result<()> {
    if sha256_file(&source.join("Game.exe"))? != engine.launcher() {
        return Err(Error::new(Code::Runtime, "Game.exe does not match the verified original launcher ABI"));
    }
    Ok(())
}

fn skipped(engine: Engine, parts: &[String]) -> bool {
    parts.iter().any(|part| match engine {
        Engine::Xp => part == ".git" || part == "migration",
        Engine::Vxa => [".git", "migration"].contains(&part.to_lowercase().as_str()),
    })
}

/// Project files in copy order; links and an existing Saves folder are refused.
fn check_files(engine: Engine, source: &Path) -> Result<Vec<Item>> {
    let items = walk(source)?;
    if let Some(link) = items.iter().find(|item| item.is_link) {
        return Err(Error::new(Code::Links, format!("Project links require explicit review: {}", path_text(&link.relative))));
    }
    if items.iter().any(|item| item.is_file && !skipped(engine, &item.parts()) && item.relative.components().count() > 1 && item.parts()[0].to_lowercase() == "saves") {
        return Err(unsupported("Existing Saves/ directory requires explicit review; refusing to mix engine save formats"));
    }
    Ok(items)
}

/// Engine DLLs, logs and crash dumps stay out of the converted copy.
fn removed(engine: Engine, relative: &Path, hash: &str) -> bool {
    let name = relative.file_name().unwrap().to_string_lossy().to_lowercase();
    match engine {
        Engine::Xp => ["rgss104e.dll", "lunetile.dll", "rgssframepacing.dll"].contains(&name.as_str()) || hash == engine.original_dll(),
        Engine::Vxa => [".dll", ".log"].contains(&suffix(relative).as_str()) || name.ends_with(".dmp"),
    }
}

/// Everything `migrate` would refuse before it looks at scripts and data, so a check can report it first.
pub fn preflight(engine: Engine, source: &Path, output: &Path) -> Result<()> {
    check_launcher(engine, source)?;
    check_files(engine, source)?;
    let parent = output.parent().unwrap_or(Path::new("."));
    TempDir::new_in(parent, ".lunetile-write-test-").map_err(|error| Error::new(Code::Io, format!("Cannot write to {}: {}", path_text(parent), error.message)))?;
    Ok(())
}

/// Whether this folder is a `migrate` result, even after RPG Maker reset its Game.ini.
pub fn is_converted(project: &Path) -> bool {
    std::fs::read(project.join("migration/manifest.json")).ok().and_then(|raw| serde_json::from_slice::<Value>(&raw).ok()).is_some_and(|manifest| manifest["format"] == "RGSSXP migration 1" || manifest["format"] == "Lunetile VXA migration 1")
}

fn open_archive(engine: Engine, project: &Path) -> Result<Option<Archive>> {
    let path = project.join(engine.traits().archive);
    if path.is_file() { Archive::open(&path).map(Some) } else { Ok(None) }
}

/// Hashes and paths the manifests of both engines record.
struct Facts {
    archive: bool,
    script_path: &'static str,
    raw: String,
    converted: String,
    runtime: String,
}

fn xp_manifest(facts: &Facts, mapping: &[Value], options: &Options) -> Map<String, Value> {
    let custom = options.features.custom_scripts;
    Map::from_iter(
        [
            ("format", json!("RGSSXP migration 1")),
            ("engine", json!("RGSSXP 0.1.0")),
            ("ruby", json!("4.0.7")),
            ("data_encoding", json!("UTF-8")),
            ("data_encoding_explicit", json!(false)),
            ("source_archive", json!(facts.archive)),
            ("result_scripts_path", json!(facts.script_path)),
            ("source_scripts_sha256", json!(facts.raw)),
            ("result_scripts_sha256", json!(facts.converted)),
            ("original_launcher_sha256", json!(Engine::Xp.launcher())),
            ("runtime_sha256", json!(facts.runtime)),
            ("scripts", json!(mapping)),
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
        ]
        .map(|(key, value)| (key.to_string(), value)),
    )
}

fn vxa_manifest(facts: &Facts, mapping: &[Value], features: Features) -> Map<String, Value> {
    let (width, height) = if features.widescreen { (1280, 720) } else { (544, 416) };
    let (profile, rate) = if features.high_refresh { ("stock120", 120) } else { ("legacy", 60) };
    Map::from_iter(
        [
            ("format", json!("Lunetile VXA migration 1")),
            ("engine", json!("vxa")),
            ("ruby", json!("4.0.7")),
            ("runtime_sha256", json!(facts.runtime)),
            ("source_scripts_sha256", json!(facts.raw)),
            ("result_scripts_sha256", json!(facts.converted)),
            ("result_scripts_path", json!(facts.script_path)),
            ("scripts", json!(mapping)),
            ("files", json!([])),
            ("imported_saves", json!([])),
            ("removed_engine_files", json!([])),
            ("display", json!({"width": width, "height": height})),
            ("timing", json!({"profile": profile, "logic_rate": rate, "render_rate": 60})),
        ]
        .map(|(key, value)| (key.to_string(), value)),
    )
}

/// Point Game.ini at the runtime; returns the encoding it had. The unchanged ANSI launcher and the wide
/// Windows APIs both understand BOM-marked UTF-16 INI files.
fn write_xp_ini(project: &Path, script_path: &str, options: &Options) -> Result<Option<&'static str>> {
    let Features { widescreen, high_refresh, .. } = options.features;
    let path = project.join("Game.ini");
    let (mut ini, before) = if path.exists() {
        let (ini, chosen) = read_project_ini(&std::fs::read(&path)?, options.ini_encoding)?;
        (ini, Some(chosen))
    } else {
        (Ini::default(), None)
    };
    let mut sections = vec!["Game", "RGSSXP"];
    if widescreen || high_refresh {
        sections.push("Lunetile");
    }
    canonical_sections(&mut ini, &sections)?;
    ini.set("Game", "Library", Engine::Xp.traits().dll);
    ini.set("Game", "Scripts", script_path);
    if !ini.has_option("Game", "Title") {
        ini.set("Game", "Title", "RGSSXP compatibility project");
    }
    if widescreen {
        ini.remove_section("Lunetile");
        ini.add_section("Lunetile");
        ini.set("Lunetile", "Width", "1280");
        ini.set("Lunetile", "Height", "720");
    }
    if high_refresh {
        ini.set("Lunetile", "TimingProfile", "stock120");
        ini.set("Lunetile", "RenderRate", "60");
    }
    ini.set("RGSSXP", "DataEncoding", options.data_encoding.map(TextEncoding::name).unwrap_or("UTF-8"));
    ini.set("RGSSXP", "SaveFormat", if high_refresh { "2" } else { "1" });
    std::fs::write(path, ini.to_utf16())?;
    Ok(before)
}

fn write_vxa_ini(project: &Path, script_path: &str, options: &Options) -> Result<Option<&'static str>> {
    let Features { widescreen, high_refresh, .. } = options.features;
    let path = project.join("Game.ini");
    let (mut ini, before) = read_project_ini(&std::fs::read(&path)?, options.ini_encoding)?;
    if ini.find_section("Game").len() != 1 {
        return Err(Error::new(Code::InvalidData, "Expected one Game INI section"));
    }
    canonical_sections(&mut ini, &["Game"])?;
    ini.set("Game", "Library", Engine::Vxa.traits().dll);
    ini.set("Game", "Scripts", script_path);
    for name in ini.sections.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>() {
        if ["lunetile", "rgssxp"].contains(&name.to_lowercase().as_str()) {
            ini.remove_section(&name);
        }
    }
    let (width, height) = if widescreen { ("1280", "720") } else { ("544", "416") };
    let settings: [(&str, &[(&str, &str)]); 2] = [
        ("RGSSXP", &[("DataEncoding", "UTF-8"), ("SaveFormat", "3"), ("Engine", "vxa")]),
        ("Lunetile", &[("Width", width), ("Height", height), ("TimingProfile", if high_refresh { "stock120" } else { "legacy" }), ("RenderRate", "60")]),
    ];
    for (section, values) in settings {
        ini.add_section(section);
        for (key, value) in values {
            ini.set(section, key, value);
        }
    }
    std::fs::write(path, ini.to_utf16())?;
    Ok(Some(before))
}

pub fn migrate(source: &Path, output: &Path, options: &Options) -> Result<Value> {
    let engine = detect_engine(source, None, options.ini_encoding)?;
    let traits = engine.traits();
    let features = options.features;
    if engine == Engine::Vxa && !matches!(options.data_encoding, None | Some(TextEncoding::Utf8)) {
        return Err(Error::new(Code::Usage, "VX Ace Marshal uses encoded strings; only UTF-8 is supported"));
    }
    let toolkit = Toolkit::open()?;
    let source = resolve(source).map_err(|_| unsupported("Original project directory does not exist"))?;
    let output = resolve_new(output)?;
    let dll = match options.dll {
        Some(path) => resolve(path).unwrap_or_else(|_| path.to_path_buf()),
        None => {
            resources::bytes(traits.runtime)?;
            toolkit.path(traits.runtime)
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
    check_launcher(engine, &source)?;
    let dll_bytes = if dll.is_file() { std::fs::read(&dll)? } else { Vec::new() };
    if dll_bytes.is_empty() || sha256(&dll_bytes) == engine.original_dll() {
        return Err(Error::new(Code::Runtime, "Independently built runtime DLL is required"));
    }
    pe::inspect(&dll_bytes, resources::text(traits.abi))?;
    let archive = open_archive(engine, &source)?;
    let script_path = if archive.is_some() { traits.archive_scripts } else { traits.scripts };
    if let Some(archive) = &archive {
        if source.join(script_path).exists() || archive.contains(&rgssad::normalize(script_path.as_bytes())) {
            return Err(unsupported("Reserved converted script path already exists"));
        }
    }
    let raw = match &archive {
        Some(archive) => archive.read(traits.scripts.as_bytes())?,
        None => std::fs::read(source.join(traits.scripts))?,
    };
    let entries = marshal::read(&raw)?;
    let transformed = transform::transform(engine, &entries, features)?;
    let converted = marshal::write(&entries, &transformed.replacements)?;
    let items = check_files(engine, &source)?;
    let facts = Facts { archive: archive.is_some(), script_path, raw: sha256(&raw), converted: sha256(&converted), runtime: sha256(&dll_bytes) };
    let mut manifest = match engine {
        Engine::Xp => xp_manifest(&facts, &transformed.mapping, options),
        Engine::Vxa => vxa_manifest(&facts, &transformed.mapping, features),
    };
    let output_name = output.file_name().unwrap().to_string_lossy().to_string();
    let staging = TempDir::new_in(output.parent().unwrap(), &format!("{output_name}.migrate-"))?;
    let project = staging.path.join("project");
    std::fs::create_dir(&project)?;
    let save = match engine {
        Engine::Xp => Regex::new(r"^Save[1-4]\.rxdata$"),
        Engine::Vxa => Regex::new(r"(?i)^Save\d+\.rvdata2$"),
    }
    .unwrap();
    let (mut files, mut left_out, mut saves) = (Vec::new(), Vec::new(), Vec::new());
    for item in &items {
        let parts = item.parts();
        if skipped(engine, &parts) || !item.is_file {
            continue;
        }
        let path = source.join(&item.relative);
        let record = json!({"path": posix(&item.relative), "sha256": sha256_file(&path)?});
        files.push(record.clone());
        let name = parts.last().unwrap();
        if removed(engine, &item.relative, record["sha256"].as_str().unwrap()) {
            left_out.push(record);
            continue;
        }
        let mut destination = project.join(&item.relative);
        if parts.len() == 1 && save.is_match(name) {
            destination = project.join("Saves/Import").join(name);
            saves.push(record);
        }
        std::fs::create_dir_all(destination.parent().unwrap())?;
        std::fs::copy(&path, &destination)?;
    }
    manifest.insert("files".into(), Value::Array(files));
    manifest.insert("removed_engine_files".into(), Value::Array(left_out));
    manifest.insert("imported_saves".into(), Value::Array(saves));
    std::fs::create_dir_all(project.join("Data"))?;
    std::fs::write(project.join(script_path), &converted)?;
    std::fs::write(project.join(traits.dll), &dll_bytes)?;
    let ini_before = match engine {
        Engine::Xp => write_xp_ini(&project, script_path, options)?,
        Engine::Vxa => write_vxa_ini(&project, script_path, options)?,
    };
    let data_encoding = options.data_encoding.map(TextEncoding::name).unwrap_or("UTF-8");
    if engine == Engine::Xp {
        manifest.insert("timing".into(), if features.high_refresh { json!({"profile": "stock120", "logic_rate": 120, "render_rate": 60}) } else { json!({"profile": "legacy"}) });
        manifest.insert("display".into(), if features.widescreen { json!({"width": 1280, "height": 720, "layout": "stock-wide"}) } else { json!({"layout": "original"}) });
        manifest.insert("ini_encoding_before".into(), json!(ini_before));
        manifest.insert("ini_encoding_after".into(), json!("UTF-16LE-BOM"));
        manifest.insert("data_encoding".into(), json!(data_encoding));
        manifest.insert("data_encoding_explicit".into(), json!(options.data_encoding.is_some()));
    }
    syntax_check(&entries, &transformed.replacements, &ruby_exe, &toolkit.path("src/runtime/script_compat.rb"), &project)?;
    let changes = inspect_data(engine, &source, archive.as_ref(), &ruby_exe, &staging.path, &project, options.data_encoding, features.event_scripts)?;
    if engine == Engine::Xp {
        manifest.insert("data_text_changes".into(), changes);
    }
    if features.custom_scripts || features.event_scripts {
        let profiles = features.profiles();
        let custom = if features.custom_scripts { Some(custom_findings(engine, &transformed.mapping, &toolkit, &ruby_exe, &profiles, &staging.path)?) } else { None };
        let mut events = None;
        if features.event_scripts {
            let (count, findings) = event_findings(engine, &toolkit, &ruby_exe, &profiles, &staging.path)?;
            manifest.insert("event_scripts".into(), json!(count));
            events = Some(findings);
        }
        report_scripts(&mut manifest, custom, events, &project)?;
    }
    if engine == Engine::Xp {
        manifest.insert("data_conversion".into(), json!("Explicit source encoding; UTF-8 conversion in memory at load; original data/archive bytes preserved"));
    } else {
        manifest.insert("ini_encoding_before".into(), json!(ini_before));
    }
    let manifest = Value::Object(manifest);
    write_text(&project.join("migration/manifest.json"), &crate::project::json_dump_indent(&manifest, 2))?;
    std::fs::rename(&project, &output)?;
    Ok(manifest)
}

/// Try reading the project's data as `encoding` (None: plain ASCII) without converting anything.
/// Returns up to `limit` converted text samples so a person can see which choice reads correctly.
/// With `event_scripts`, Ruby code inside events is accepted when Ruby 4 can load it.
pub fn probe_data_encoding(engine: Engine, source: &Path, encoding: Option<TextEncoding>, event_scripts: bool, limit: usize) -> Result<Vec<String>> {
    let toolkit = Toolkit::open()?;
    let ruby_exe = toolkit.ruby()?;
    ruby::check(&ruby_exe)?;
    let staging = TempDir::new("lunetile-probe-")?;
    let project = staging.path.join("project");
    std::fs::create_dir_all(project.join("migration"))?;
    let archive = open_archive(engine, source)?;
    let records = inspect_data(engine, source, archive.as_ref(), &ruby_exe, &staging.path, &project, encoding, event_scripts)?;
    if event_scripts {
        event_findings(engine, &toolkit, &ruby_exe, &[], &staging.path)?;
    }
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
