//! Stock-script transformation for migration (port of migrate_project.transform,
//! migrate_vxa.transform, widescreen.adapt and high_refresh.adapt). Rule tables come from
//! src/runtime/migration_rules.json, shared with the Python tools.
use crate::engine::Engine;
use crate::error::{Code, Error, Result};
use crate::marshal::Entry;
use crate::resources::{self, sha256};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

pub type Rules = Vec<(String, String)>;

fn unreviewed(message: impl Into<String>) -> Error {
    Error::new(Code::Unreviewed, message)
}

/// Text resource as Python's read_text() sees it (universal newlines).
pub fn resource_text(name: &str) -> String {
    resources::text(name).replace("\r\n", "\n").replace('\r', "\n")
}

fn json_resource(name: &str) -> Value {
    serde_json::from_str(resources::text(name)).expect("embedded JSON")
}

pub fn rules(profile: &str, name: &str) -> Rules {
    let table = json_resource("src/runtime/migration_rules.json");
    table[profile][name]
        .as_array()
        .map(|rules| rules.iter().map(|rule| (rule[0].as_str().unwrap().to_string(), rule[1].as_str().unwrap().to_string())).collect())
        .unwrap_or_default()
}

pub struct Baseline {
    pub scripts: Vec<(String, String)>,
}

pub fn baseline() -> Baseline {
    let value = json_resource("src/runtime/stock_scripts.json");
    let scripts = value["scripts"].as_array().unwrap().iter().map(|row| (row["name"].as_str().unwrap().to_string(), row["source_sha256"].as_str().unwrap().to_string())).collect();
    Baseline { scripts }
}

pub struct Legacy {
    pub bootstrap_sources: Vec<String>,
    pub start_line: String,
    pub detach_block: String,
    pub disabled_source: String,
}

pub fn legacy() -> Legacy {
    let value = json_resource("src/runtime/legacy_pacing.json");
    Legacy {
        bootstrap_sources: value["bootstrap_sources"].as_array().unwrap().iter().map(|item| item.as_str().unwrap().to_string()).collect(),
        start_line: value["start_line"].as_str().unwrap().to_string(),
        detach_block: value["detach_block"].as_str().unwrap().to_string(),
        disabled_source: value["disabled_source"].as_str().unwrap().to_string(),
    }
}

pub fn strip_legacy_pacing(text: &str, main_hash: &str, legacy: &Legacy, separate_bootstrap: bool) -> Option<String> {
    let mut text = text.replace("\r\n", "\n");
    let inline: Vec<&String> = legacy.bootstrap_sources.iter().filter(|body| text.starts_with(body.as_str())).collect();
    if inline.len() > 1 || (!inline.is_empty() && separate_bootstrap) || (inline.is_empty() && !separate_bootstrap) {
        return None;
    }
    if let Some(body) = inline.first() {
        text = text[body.len()..].to_string();
    }
    for hook in [&legacy.start_line, &legacy.detach_block] {
        if text.matches(hook.as_str()).count() != 1 {
            return None;
        }
        text = text.replacen(hook.as_str(), "", 1);
    }
    // Line-ending changes are allowed only after restoring the exact reviewed Main body.
    if main_hash != sha256(text.as_bytes()) && main_hash != sha256(text.replace('\n', "\r\n").as_bytes()) {
        return None;
    }
    Some(text)
}

/// Indexes of user scripts kept verbatim between the last stock script and Main.
pub fn custom_block(entries: &[Entry], stock_count: usize) -> Result<std::ops::Range<usize>> {
    if entries.len() < stock_count {
        return Err(unreviewed(format!("Custom scripts require all {stock_count} stock entries in order")));
    }
    if entries.last().map(|entry| entry.name.as_slice()) != Some(b"Main") {
        return Err(unreviewed(format!("Script {}: custom scripts must stay above Main", entries.len() as i64 - 1)));
    }
    Ok(stock_count - 1..entries.len() - 1)
}

fn line_of(text: &str, before: &str) -> usize {
    text[..text.find(before).unwrap()].matches('\n').count() + 1
}

fn change(line: usize, before: &str, after: &str, reason: &str) -> Value {
    json!({"line": line, "before": before, "after": after, "reason": reason})
}

pub fn adapt_widescreen(name: &str, text: &str) -> Result<(String, Vec<Value>)> {
    let mut text = text.to_string();
    let mut changes = Vec::new();
    let mut rules = rules("widescreen", name);
    if ["Window_Item", "Window_Skill", "Window_EquipItem", "Window_ShopSell"].contains(&name) {
        rules.push(("index % 2 * (288 + 32)".into(), "index % 2 * (width / 2)".into()));
    }
    for (before, after) in rules {
        if !text.contains(&before) {
            return Err(unreviewed(format!("{name}: missing reviewed widescreen patch: {before}")));
        }
        if before == after {
            continue;
        }
        changes.push(change(line_of(&text, &before), &before, &after, "widescreen-layout"));
        text = text.replace(&before, &after);
    }
    if name == "Main" {
        let helper = resource_text("src/runtime/widescreen.rb") + "\n";
        changes.push(change(1, "", &helper, "widescreen-geometry-helpers"));
        text = helper + &text;
    }
    Ok((text, changes))
}

pub fn adapt_high_refresh(name: &str, text: &str) -> Result<(String, Vec<Value>)> {
    let mut text = text.to_string();
    let mut rules = rules("stock120", name);
    if ["Game_Screen", "Game_Picture", "Game_Map"].contains(&name) {
        let duration = Regex::new(r"^\s+@\w*duration = duration$").unwrap();
        for line in crate::project::splitlines(&text) {
            if duration.is_match(line) {
                rules.push((line.to_string(), format!("{line} * 3")));
            }
        }
    }
    // An identical duration assignment can occur in two methods; apply it once globally.
    let mut seen = BTreeSet::new();
    rules.retain(|rule| seen.insert(rule.clone()));
    let mut changes = Vec::new();
    for (before, after) in rules {
        if !text.contains(&before) {
            return Err(unreviewed(format!("{name}: missing reviewed high-refresh patch: {before}")));
        }
        changes.push(change(line_of(&text, &before), &before, &after, "stock120-timing"));
        text = text.replace(&before, &after);
    }
    if name == "Main" {
        let helper = resource_text("src/runtime/stock_timing.rb") + "\n";
        changes.push(change(1, "", &helper, "stock120-settings-and-save-import"));
        text = helper + &text;
    }
    Ok((text, changes))
}

#[derive(Debug)]
pub struct Transformed {
    pub replacements: BTreeMap<usize, Vec<u8>>,
    pub mapping: Vec<Value>,
}

/// Conversion options that change scripts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Features {
    pub widescreen: bool,
    pub high_refresh: bool,
    pub custom_scripts: bool,
    pub event_scripts: bool,
}

impl Features {
    /// Names scripts/check_scripts.rb uses for the chosen adaptations.
    pub fn profiles(self) -> Vec<&'static str> {
        [("widescreen", self.widescreen), ("stock120", self.high_refresh)].into_iter().filter(|(_, used)| *used).map(|(name, _)| name).collect()
    }
}

pub fn transform(engine: Engine, entries: &[Entry], features: Features) -> Result<Transformed> {
    match engine {
        Engine::Xp => transform_xp(entries, features),
        Engine::Vxa => transform_vxa(entries, features),
    }
}

fn utf8(bytes: &[u8], index: usize) -> Result<&str> {
    std::str::from_utf8(bytes).map_err(|error| unreviewed(format!("Script {index}: encoding is ambiguous at byte {}; no automatic conversion", error.valid_up_to())))
}

/// Reviewed VX Ace scripts, and the hashes of entries that do nothing: headings, separators and the
/// "( Insert here )" comment. Those may be missing, moved or added.
pub fn vxa_baseline() -> (Baseline, BTreeSet<String>) {
    let value = json_resource("src/runtime/vxa_stock_scripts.json");
    let rows: Vec<(String, String)> = value["scripts"].as_array().unwrap().iter().map(|row| (row["name"].as_str().unwrap().to_string(), row["source_sha256"].as_str().unwrap().to_string())).collect();
    let mut inert = BTreeSet::from([sha256(b"")]);
    inert.extend(rows.iter().filter(|(name, _)| name == "( Insert here )").map(|(_, hash)| hash.clone()));
    let scripts = rows.into_iter().filter(|(_, hash)| !inert.contains(hash)).collect();
    (Baseline { scripts }, inert)
}

/// VX Ace adaptations are prepended at run time, so only Main changes.
fn transform_vxa(entries: &[Entry], features: Features) -> Result<Transformed> {
    let (baseline, inert) = vxa_baseline();
    let mut replacements = BTreeMap::new();
    let mut mapping = Vec::new();
    let mut stock = 0;
    for (index, entry) in entries.iter().enumerate() {
        let source = entry.source()?;
        let name = utf8(&entry.name, index)?;
        utf8(&source, index)?;
        let before = sha256(&source);
        let mut row = Map::new();
        row.insert("index".into(), json!(index));
        row.insert("id".into(), json!(entry.id));
        row.insert("name".into(), json!(name));
        let mut edits = Vec::new();
        if !inert.contains(&before) {
            let known = baseline.scripts.get(stock);
            let named = known.is_some_and(|(known, _)| known == name);
            if named && known.is_some_and(|(_, hash)| *hash == before) {
                stock += 1;
                if name == "Main" {
                    let helpers = [resources::bytes("src/runtime/vxa_entry.rb")?, resources::bytes("src/runtime/vxa_stock.rb")?];
                    replacements.insert(index, [helpers[0], b"\n", helpers[1], b"\nLunetile.install_stock\n", &source].concat());
                    edits.push(json!({"line": 1, "reason": "VX Ace stock compatibility bootstrap"}));
                }
            } else if !named && known.is_some_and(|(known, _)| known == "Main") {
                if !features.custom_scripts {
                    return Err(unreviewed(format!("Script {index} ({name}): user script in Materials; use --custom-scripts to keep it; run lunetile check to list problems")));
                }
                row.insert("kind".into(), json!("custom"));
            } else if named {
                return Err(unreviewed(format!("Script {index} ({name}): edited stock script; move the change into a script of its own in Materials")));
            } else {
                return Err(unreviewed(format!("Script {index} ({name}): unreviewed VX Ace source, identity or order; user scripts belong in Materials")));
            }
        }
        let after = replacements.get(&index).map_or_else(|| before.clone(), |source: &Vec<u8>| sha256(source));
        row.insert("source_sha256_before".into(), json!(before));
        row.insert("source_sha256_after".into(), json!(after));
        row.insert("changes".into(), Value::Array(edits));
        mapping.push(Value::Object(row));
    }
    if let Some((name, _)) = baseline.scripts.get(stock) {
        return Err(unreviewed(format!("Unreviewed VX Ace script collection: stock script {name} is missing or out of order")));
    }
    Ok(Transformed { replacements, mapping })
}

fn transform_xp(entries: &[Entry], features: Features) -> Result<Transformed> {
    let Features { widescreen, high_refresh, custom_scripts, event_scripts } = features;
    let baseline = baseline();
    let legacy = legacy();
    let stock_count = baseline.scripts.len();
    let mut custom = BTreeSet::new();
    // Custom overrides bypass the stock-only geometry and timing source patches; the script report lists them.
    if custom_scripts {
        custom.extend(custom_block(entries, stock_count)?);
    }
    let helper_index = if !custom_scripts && entries.len() == stock_count + 1 { Some(entries.len() - 2) } else { None };
    if entries.len() - custom.len() != stock_count && helper_index.is_none() {
        return Err(unreviewed("Unreviewed script collection: expected 90 stock entries or the exact legacy bootstrap above Main; use --custom-scripts to keep user scripts above Main; run lunetile check to list problems in them"));
    }
    if let Some(index) = helper_index {
        let body = crlf_to_lf(&entries[index].source()?);
        if !legacy.bootstrap_sources.iter().any(|known| known.as_bytes() == body.as_slice()) {
            return Err(unreviewed(format!("Script {index}: unreviewed extra script; expected exact legacy pacing bootstrap above Main")));
        }
    }
    let mut replacements = BTreeMap::new();
    let mut mapping = Vec::new();
    let mut stock_index = 0;
    for (index, entry) in entries.iter().enumerate() {
        let source = entry.source()?;
        let name = utf8(&entry.name, index)?.to_string();
        let mut text = utf8(&source, index)?.to_string();
        let mut edits: Vec<Value> = Vec::new();
        if custom.contains(&index) {
            mapping.push(row(index, entry, &name, Some("custom"), &source, &source, Vec::new()));
            continue;
        }
        if Some(index) == helper_index {
            let converted = legacy.disabled_source.clone();
            edits.push(change(1, &text, &converted, "remove-exact-legacy-pacing-bootstrap"));
            text = converted;
        } else {
            let (known_name, known_hash) = &baseline.scripts[stock_index];
            stock_index += 1;
            if &name != known_name {
                return Err(unreviewed(format!("Script {index} ({name}), line 1: unreviewed script identity/order")));
            }
            if &sha256(&source) != known_hash {
                let restored = if name == "Main" { strip_legacy_pacing(&text, known_hash, &legacy, helper_index.is_some()) } else { None };
                let Some(restored) = restored else {
                    return Err(unreviewed(format!("Script {index} ({name}), line 1: unreviewed source; no user Main or helper code will be guessed or removed")));
                };
                edits.push(change(1, &text, &restored, "remove-exact-legacy-pacing-main-hooks"));
                text = restored;
            }
        }
        if Some(index) != helper_index {
            for (before, after) in rules("base", &name) {
                // Only changed entries normalize their original CRLF line endings.
                text = text.replace("\r\n", "\n");
                if text.matches(before.as_str()).count() != 1 {
                    return Err(unreviewed(format!("Script {index} ({name}): expected exact migration rule once")));
                }
                let line = line_of(&text, &before);
                text = text.replace(&before, &after);
                edits.push(json!({"line": line, "before": before, "after": after}));
            }
        }
        if widescreen {
            let (adapted, changes) = adapt_widescreen(&name, &text.replace("\r\n", "\n"))?;
            text = adapted;
            edits.extend(changes);
        }
        if high_refresh {
            let (adapted, changes) = adapt_high_refresh(&name, &text.replace("\r\n", "\n"))?;
            text = adapted;
            edits.extend(changes);
        }
        if event_scripts {
            for (before, after) in rules("event_scripts", &name) {
                text = text.replace("\r\n", "\n");
                if text.matches(before.as_str()).count() != 1 {
                    return Err(unreviewed(format!("Script {index} ({name}): expected exact migration rule once")));
                }
                edits.push(change(line_of(&text, &before), &before, &after, "event-script-syntax"));
                text = text.replace(&before, &after);
            }
        }
        if name == "Game_Temp" {
            // The first entry runs before any converted script that original RGSS 1.8 might fail to parse.
            text = resource_text("src/runtime/xp_entry.rb") + &text.replace("\r\n", "\n");
            edits.push(json!({"line": 1, "reason": "restore Lunetile.dll after RPG Maker XP editor save"}));
        }
        if name == "Main" {
            text = format!("Lunetile.install_stock\n{text}");
            edits.push(json!({"line": 1, "reason": "stock controls autosave and recovery menus"}));
        }
        let converted = if edits.is_empty() { source.clone() } else { text.into_bytes() };
        if !edits.is_empty() {
            replacements.insert(index, converted.clone());
        }
        mapping.push(row(index, entry, &name, None, &source, &converted, edits));
    }
    Ok(Transformed { replacements, mapping })
}

fn crlf_to_lf(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut index = 0;
    while index < data.len() {
        if data[index] == b'\r' && data.get(index + 1) == Some(&b'\n') {
            index += 1;
            continue;
        }
        out.push(data[index]);
        index += 1;
    }
    out
}

fn row(index: usize, entry: &Entry, name: &str, kind: Option<&str>, before: &[u8], after: &[u8], changes: Vec<Value>) -> Value {
    let mut row = Map::new();
    row.insert("index".into(), json!(index));
    row.insert("id".into(), json!(entry.id));
    row.insert("name".into(), json!(name));
    if let Some(kind) = kind {
        row.insert("kind".into(), json!(kind));
    }
    row.insert("encoding_before".into(), json!("UTF-8"));
    row.insert("encoding_after".into(), json!("UTF-8"));
    row.insert("source_sha256_before".into(), json!(sha256(before)));
    row.insert("source_sha256_after".into(), json!(sha256(after)));
    row.insert("compressed_sha256_before".into(), json!(sha256(&entry.compressed)));
    row.insert("changes".into(), Value::Array(changes));
    Value::Object(row)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: Features = Features { widescreen: false, high_refresh: false, custom_scripts: false, event_scripts: false };
    const CUSTOM: Features = Features { custom_scripts: true, ..PLAIN };
    const WIDE_120: Features = Features { widescreen: true, high_refresh: true, ..PLAIN };

    fn template() -> Option<Vec<Entry>> {
        entries("template-xp/Data/Scripts.rxdata")
    }

    fn entries(name: &str) -> Option<Vec<Entry>> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join(name);
        std::fs::read(path).ok().map(|raw| crate::marshal::read(&raw).unwrap())
    }

    #[test]
    fn stock_template_changes_reviewed_entries_only() {
        let Some(entries) = template() else { return };
        let plain = transform(Engine::Xp, &entries, PLAIN).unwrap();
        assert_eq!(plain.replacements.len(), 10);
        assert_eq!(plain.mapping.len(), entries.len());
        let adapted = transform(Engine::Xp, &entries, WIDE_120).unwrap();
        assert!(adapted.replacements.len() > 10);
        // Kept user scripts do not change how the stock scripts are adapted.
        assert_eq!(transform(Engine::Xp, &entries, Features { custom_scripts: true, ..WIDE_120 }).unwrap().replacements, adapted.replacements);
        let events = transform(Engine::Xp, &entries, Features { event_scripts: true, ..PLAIN }).unwrap();
        let reasons = events.mapping.iter().flat_map(|row| row["changes"].as_array().unwrap()).filter(|change| change["reason"] == "event-script-syntax").count();
        assert_eq!(reasons, 3);
    }

    #[test]
    fn vxa_user_scripts_belong_between_the_stock_scripts_and_main() {
        let Some(stock) = entries("template-vxa/Data/Scripts.rvdata2") else { return };
        let mine = || Entry::new(9, b"Mine".to_vec(), crate::marshal::compress(b"class Mine; end\n"));
        let run = |entries: &[Entry], features| transform(Engine::Vxa, entries, features);
        assert_eq!(run(&stock, PLAIN).unwrap().replacements.len(), 1);
        let main = stock.iter().position(|entry| entry.name == b"Main").unwrap();
        let mut entries = stock.clone();
        entries.insert(main, mine());
        assert!(run(&entries, PLAIN).unwrap_err().message.contains("--custom-scripts"));
        let kept = run(&entries, Features { custom_scripts: true, ..WIDE_120 }).unwrap();
        assert_eq!((kept.replacements.len(), &kept.mapping[main]["kind"]), (1, &json!("custom")));
        let mut early = stock.clone();
        early.insert(5, mine());
        assert!(run(&early, CUSTOM).unwrap_err().message.contains("identity or order"));
        // Headings may be removed; a stock script may not.
        let mut bare: Vec<Entry> = stock.iter().filter(|entry| !entry.source().unwrap().is_empty()).cloned().collect();
        assert!(run(&bare, PLAIN).is_ok());
        bare.pop();
        assert!(run(&bare, PLAIN).unwrap_err().message.contains("Main is missing"));
        let mut edited = stock.clone();
        edited[2] = Entry::new(edited[2].id, edited[2].name.clone(), crate::marshal::compress(b"# edit\n"));
        assert!(run(&edited, CUSTOM).unwrap_err().message.contains("edited stock script"));
    }

    #[test]
    fn edited_stock_and_misplaced_custom_are_refused() {
        let Some(mut entries) = template() else { return };
        let edited = [entries[3].source().unwrap(), b"\n# edit\n".to_vec()].concat();
        let mut changed = entries.clone();
        changed[3] = Entry::new(changed[3].id, changed[3].name.clone(), crate::marshal::compress(&edited));
        assert!(transform(Engine::Xp, &changed, PLAIN).unwrap_err().message.contains("unreviewed source"));
        entries.push(Entry::new(9, b"Late".to_vec(), crate::marshal::compress(b"p 1\n")));
        assert!(transform(Engine::Xp, &entries, CUSTOM).unwrap_err().message.contains("stay above Main"));
    }
}
