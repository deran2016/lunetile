//! Report Ruby 4 and Lunetile profile problems in a project's scripts before migration.
//! Read-only: the project is never changed.
use crate::engine::Engine;
use crate::error::{Code, Error, Result};
use crate::marshal::{self, Entry};
use crate::project::{path_text, read_scripts, TempDir};
use crate::resources::{self, sha256};
use crate::ini::TextEncoding;
use crate::transform::{self, strip_legacy_pacing, Features};
use crate::{ruby, sync};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const EDITOR_FIX: &[u8] = b"# Lunetile XP editor fix:";
pub const LEVELS: [&str; 3] = ["error", "warning", "info"];
const ANALYZER: &str = "scripts/check_scripts.rb";
const COMPAT: &str = "src/runtime/script_compat.rb";

/// Which Ruby helper analyzes custom scripts: none, the embedded one, or an explicit path.
pub enum RubyChoice<'a> {
    Skip,
    Embedded,
    Path(&'a Path),
}

/// Accepted source hashes per stock name: reviewed originals plus this project's own migration output.
pub fn stock_hashes(engine: Engine, project: &Path) -> Result<(BTreeMap<String, BTreeSet<String>>, bool)> {
    let mut accepted: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let baseline = match engine {
        Engine::Xp => transform::baseline(),
        Engine::Vxa => transform::vxa_baseline().0,
    };
    for (name, hash) in baseline.scripts {
        accepted.entry(name).or_default().insert(hash);
    }
    let manifest = project.join("migration/manifest.json");
    if manifest.is_file() {
        let value: Value = serde_json::from_slice(&std::fs::read(&manifest)?).map_err(|error| Error::new(Code::InvalidData, format!("migration/manifest.json: {error}")))?;
        for row in value.get("scripts").and_then(Value::as_array).into_iter().flatten() {
            let Some(name) = row.get("name").and_then(Value::as_str) else { continue };
            if row.get("kind").and_then(Value::as_str) == Some("custom") {
                continue;
            }
            if let (Some(set), Some(hash)) = (accepted.get_mut(name), row.get("source_sha256_after").and_then(Value::as_str)) {
                set.insert(hash.to_string());
            }
        }
    }
    Ok((accepted, manifest.is_file()))
}

/// stock, edited-stock, custom or editor-fix per entry. VX Ace headings and separators count as stock.
pub fn classify(engine: Engine, entries: &[Entry], accepted: &BTreeMap<String, BTreeSet<String>>) -> Result<Vec<&'static str>> {
    let legacy = transform::legacy();
    let inert = match engine {
        Engine::Xp => BTreeSet::new(),
        Engine::Vxa => transform::vxa_baseline().1,
    };
    let mut kinds = Vec::new();
    for entry in entries {
        let source = entry.source()?;
        let name = String::from_utf8_lossy(&entry.name).to_string();
        let kind = if source.starts_with(EDITOR_FIX) {
            "editor-fix"
        } else if inert.contains(&sha256(&source)) {
            "stock"
        } else if let Some(known) = accepted.get(&name) {
            if known.contains(&sha256(&source))
                || name == "Main" && known.iter().any(|hash| [false, true].iter().any(|separate| strip_legacy_pacing(&String::from_utf8_lossy(&source), hash, &legacy, *separate).is_some_and(|text| !text.is_empty())))
            {
                "stock"
            } else {
                "edited-stock"
            }
        } else {
            "custom"
        };
        kinds.push(kind);
    }
    // A VX Ace user script may share the name of a stock script that is still there.
    if engine == Engine::Vxa {
        let intact: BTreeSet<&[u8]> = entries.iter().zip(&kinds).filter(|(_, kind)| **kind == "stock").map(|(entry, _)| entry.name.as_slice()).collect();
        for (entry, kind) in entries.iter().zip(kinds.iter_mut()) {
            if *kind == "edited-stock" && intact.contains(entry.name.as_slice()) {
                *kind = "custom";
            }
        }
    }
    Ok(kinds)
}

pub fn migration_verdict(engine: Engine, entries: &[Entry]) -> String {
    match transform::transform(engine, entries, Features::default()) {
        Ok(_) => "accepted by lunetile migrate as is".into(),
        Err(_) => match transform::transform(engine, entries, Features { custom_scripts: true, ..Features::default() }) {
            Ok(_) => "accepted by lunetile migrate only with --custom-scripts".into(),
            Err(error) => format!("rejected by lunetile migrate: {}", error.message),
        },
    }
}

fn finding(index: usize, line: usize, level: &str, code: &str, message: &str) -> Map<String, Value> {
    let mut row = Map::new();
    row.insert("index".into(), json!(index));
    row.insert("line".into(), json!(line));
    row.insert("level".into(), json!(level));
    row.insert("code".into(), json!(code));
    row.insert("message".into(), json!(message));
    row
}

/// One row of scripts/check_scripts.rb.
pub struct Found {
    pub file: String,
    pub line: usize,
    pub level: String,
    pub code: String,
    pub message: String,
}

/// Run the Ruby analyzer for `files`, relative to `directory` (a "stock:" prefix marks edited stock
/// scripts). `profiles` limits the reported adaptations to the chosen ones.
pub fn run_analyzer(toolkit: &resources::Toolkit, ruby_exe: &Path, engine: Engine, profiles: Option<&[&str]>, directory: &Path, files: &[String]) -> Result<Vec<Found>> {
    if files.is_empty() {
        return Ok(Vec::new());
    }
    ruby::check(ruby_exe)?;
    let list = directory.join("analyze.txt");
    std::fs::write(&list, files.iter().map(|file| format!("{file}\n")).collect::<String>())?;
    let mut arguments = vec![path_text(&toolkit.path(ANALYZER)), path_text(&toolkit.path(COMPAT)), engine.traits().analyzer.to_string()];
    arguments.extend(profiles.map(|profiles| format!("profiles:{}", profiles.join("+"))));
    arguments.push(format!("@{}", path_text(&list)));
    let output = ruby::run(ruby_exe, arguments)?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        return Err(Error::new(Code::Helper, format!("Ruby script analyzer failed: {}", if stderr.is_empty() { stdout.trim() } else { stderr.trim() })));
    }
    let mut found = Vec::new();
    for row in stdout.lines() {
        let unexpected = || Error::new(Code::Helper, format!("Unexpected analyzer output: {row}"));
        let [file, line, level, code, message] = row.split('\t').collect::<Vec<_>>()[..] else { return Err(unexpected()) };
        if !LEVELS.contains(&level) {
            return Err(unexpected());
        }
        found.push(Found { file: file.into(), line: line.parse().map_err(|_| unexpected())?, level: level.into(), code: code.into(), message: message.into() });
    }
    Ok(found)
}

/// Findings from the Ruby 4 analyzer for custom and edited stock scripts.
pub fn analyze(engine: Engine, entries: &[Entry], kinds: &[&str], ruby_path: Option<&Path>) -> Result<Vec<Map<String, Value>>> {
    let mut findings = Vec::new();
    let directory = TempDir::new("lunetile-check-")?;
    let mut files = Vec::new();
    for (index, (entry, kind)) in entries.iter().zip(kinds).enumerate() {
        if *kind != "custom" && *kind != "edited-stock" {
            continue;
        }
        let source = entry.source()?;
        if let Err(error) = std::str::from_utf8(&source) {
            let line = source[..error.valid_up_to()].iter().filter(|byte| **byte == b'\n').count() + 1;
            findings.push(finding(index, line, "error", "encoding", "Script text is not UTF-8; the runtime refuses to load it (re-save the text as UTF-8)"));
            continue;
        }
        let name = format!("{index:03}.rb");
        std::fs::write(directory.path.join(&name), &source)?;
        files.push(format!("{}{name}", if *kind == "edited-stock" { "stock:" } else { "" }));
    }
    if files.is_empty() {
        return Ok(findings);
    }
    // An explicit helper still runs the embedded analyzer scripts.
    let toolkit = resources::Toolkit::open()?;
    let ruby_exe = match ruby_path {
        Some(path) => path.to_path_buf(),
        None => toolkit.ruby()?,
    };
    for row in run_analyzer(&toolkit, &ruby_exe, engine, None, &directory.path, &files)? {
        let index = row.file.trim_end_matches(".rb").parse().map_err(|_| Error::new(Code::Helper, format!("Unexpected analyzer output: {}", row.file)))?;
        findings.push(finding(index, row.line, &row.level, &row.code, &row.message));
    }
    Ok(findings)
}

pub fn check(target: &Path, ruby_choice: RubyChoice, ini_encoding: Option<TextEncoding>) -> Result<Value> {
    let (path, raw) = read_scripts(target, ini_encoding)?;
    let project = if target.is_dir() { target.to_path_buf() } else { target.parent().and_then(Path::parent).unwrap_or(Path::new("")).to_path_buf() };
    let engine = Engine::of_scripts(&path);
    let entries = marshal::read(&raw)?;
    let (accepted, converted) = stock_hashes(engine, &project)?;
    let kinds = classify(engine, &entries, &accepted)?;
    let names: Vec<String> = entries.iter().map(|entry| String::from_utf8_lossy(&entry.name).to_string()).collect();
    let mut findings = Vec::new();
    for (index, kind) in kinds.iter().enumerate() {
        if *kind == "edited-stock" {
            findings.push(finding(index, 1, "warning", "edited-stock", "Stock script differs from the reviewed source; migration refuses edited stock scripts (move changes into a custom script above Main)"));
        }
    }
    let ruby_checked = !matches!(ruby_choice, RubyChoice::Skip);
    match ruby_choice {
        RubyChoice::Skip => {}
        RubyChoice::Embedded => findings.extend(analyze(engine, &entries, &kinds, None)?),
        RubyChoice::Path(path) => findings.extend(analyze(engine, &entries, &kinds, Some(path))?),
    }
    for row in &mut findings {
        let index = row["index"].as_u64().unwrap() as usize;
        row.insert("script".into(), json!(names[index]));
        row.insert("file".into(), json!(sync::file_name(index, &names[index])));
    }
    let level = |row: &Map<String, Value>| LEVELS.iter().position(|level| row["level"] == *level).unwrap();
    findings.sort_by_key(|row| (row["index"].as_u64().unwrap(), row["line"].as_u64().unwrap(), level(row)));
    let mut counts = Map::new();
    for kind in ["stock", "custom", "edited-stock", "editor-fix"] {
        counts.insert(kind.into(), json!(kinds.iter().filter(|item| **item == kind).count()));
    }
    let mut report = Map::new();
    report.insert("scripts_path".into(), json!(path));
    report.insert("converted".into(), json!(converted));
    report.insert("counts".into(), Value::Object(counts));
    report.insert("migration".into(), if converted { Value::Null } else { json!(migration_verdict(engine, &entries)) });
    report.insert("ruby_checked".into(), json!(ruby_checked));
    report.insert("findings".into(), Value::Array(findings.into_iter().map(Value::Object).collect()));
    Ok(Value::Object(report))
}

pub fn totals(report: &Value) -> Map<String, Value> {
    let mut totals = Map::new();
    for level in LEVELS {
        let count = report["findings"].as_array().map(|rows| rows.iter().filter(|row| row["level"] == level).count()).unwrap_or(0);
        totals.insert(level.into(), json!(count));
    }
    totals
}
