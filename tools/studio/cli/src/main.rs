//! `lunetile`: command-line front end of the Lunetile tools (migrate, check, sync, package, update).
//! Messages and exit codes follow the Python tools it replaces.
use lunetile_core::error::Error;
use lunetile_core::ini::TextEncoding;
use lunetile_core::transform::Features;
use lunetile_core::{check, migrate, package, project, resources, sync, update};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: lunetile <command> [options]

commands:
  migrate SOURCE [OUTPUT] [--dll P] [--ruby P] [--data-encoding E] [--ini-encoding E]
          [--widescreen] [--high-refresh] [--custom-scripts] [--event-scripts]
      Copy an RPG Maker XP or VX Ace project to Lunetile; OUTPUT defaults to
      \"SOURCE (Lunetile)\". --custom-scripts keeps user scripts, --event-scripts keeps
      Ruby code inside events; both are checked, never run.
  check PROJECT [--ruby P] [--no-ruby] [--ini-encoding E] [--json]
      Report script problems before migration.
  sync export PROJECT FOLDER [--encoding E] [--force] [--ini-encoding E]
  sync import FOLDER PROJECT [--no-backup] [--force] [--ini-encoding E]
      Edit scripts as .rb files.
  package PROJECT OUTPUT.zip [--include P]... [--name N] [--ruby P] [--no-assets]
          [--ini-encoding E] [--strict]
      Build a ZIP for players from a converted project.
  update PROJECT [--dll P] [--ini-encoding E]
      Replace an older Lunetile runtime in a converted project (the old file is kept in
      migration/runtime-backup) and restore Game.ini after an RPG Maker save.
  toolkit
      Print the folder holding the extracted runtime and helpers.

Encodings: UTF-8, CP949, CP932.";

struct Args {
    positional: Vec<String>,
    options: Vec<(String, Option<String>)>,
}

const VALUE_OPTIONS: &[&str] = &["--dll", "--ruby", "--data-encoding", "--ini-encoding", "--encoding", "--include", "--name"];

impl Args {
    fn parse(mut raw: VecDeque<String>) -> Result<Args, String> {
        let mut args = Args { positional: Vec::new(), options: Vec::new() };
        while let Some(item) = raw.pop_front() {
            if let Some((name, value)) = item.split_once('=').filter(|(name, _)| name.starts_with("--")) {
                args.options.push((name.to_string(), Some(value.to_string())));
            } else if VALUE_OPTIONS.contains(&item.as_str()) {
                let value = raw.pop_front().ok_or_else(|| format!("{item} needs a value"))?;
                args.options.push((item, Some(value)));
            } else if item.starts_with("--") {
                args.options.push((item, None));
            } else {
                args.positional.push(item);
            }
        }
        Ok(args)
    }

    fn allow(&self, flags: &[&str], values: &[&str]) -> Result<(), String> {
        for (name, value) in &self.options {
            let known = if value.is_some() { values.contains(&name.as_str()) } else { flags.contains(&name.as_str()) };
            if !known {
                return Err(format!("unrecognized option: {name}"));
            }
        }
        Ok(())
    }

    fn flag(&self, name: &str) -> bool {
        self.options.iter().any(|(option, value)| option == name && value.is_none())
    }

    fn value(&self, name: &str) -> Option<&str> {
        self.options.iter().rev().find(|(option, _)| option == name).and_then(|(_, value)| value.as_deref())
    }

    fn values(&self, name: &str) -> Vec<&str> {
        self.options.iter().filter(|(option, _)| option == name).filter_map(|(_, value)| value.as_deref()).collect()
    }

    fn encoding(&self, name: &str) -> Result<Option<TextEncoding>, String> {
        match self.value(name) {
            None => Ok(None),
            Some(value) => TextEncoding::parse(value).map(Some).ok_or_else(|| format!("{name}: invalid choice: {value} (choose from UTF-8, CP949, CP932)")),
        }
    }

    fn positional(&self, count: std::ops::RangeInclusive<usize>) -> Result<&[String], String> {
        if count.contains(&self.positional.len()) {
            Ok(&self.positional)
        } else {
            Err(format!("expected {} to {} arguments, got {}", count.start(), count.end(), self.positional.len()))
        }
    }
}

fn stop(prefix: &str, error: Error, code: u8) -> ExitCode {
    eprintln!("{prefix}: {error}");
    ExitCode::from(code)
}

fn run_migrate(args: Args) -> Result<ExitCode, String> {
    args.allow(&["--widescreen", "--high-refresh", "--custom-scripts", "--event-scripts"], &["--dll", "--ruby", "--data-encoding", "--ini-encoding"])?;
    let positional = args.positional(1..=2)?;
    let source = PathBuf::from(&positional[0]);
    let output = positional.get(1).map(PathBuf::from).unwrap_or_else(|| migrate::default_output(&source));
    let (dll, ruby) = (args.value("--dll").map(PathBuf::from), args.value("--ruby").map(PathBuf::from));
    let options = migrate::Options {
        dll: dll.as_deref(),
        ruby: ruby.as_deref(),
        data_encoding: args.encoding("--data-encoding")?,
        ini_encoding: args.encoding("--ini-encoding")?,
        features: Features {
            widescreen: args.flag("--widescreen"),
            high_refresh: args.flag("--high-refresh"),
            custom_scripts: args.flag("--custom-scripts"),
            event_scripts: args.flag("--event-scripts"),
        },
    };
    Ok(match migrate::migrate(&source, &output, &options) {
        Ok(manifest) => {
            let scripts = manifest["scripts"].as_array().unwrap();
            let changed = scripts.iter().filter(|row| row["changes"].as_array().is_some_and(|changes| !changes.is_empty())).count();
            println!("Project copy created: {}\n{} scripts validated; {changed} entries changed; original files preserved", output.display(), scripts.len());
            let warnings = ["custom_script_findings", "event_script_findings"].iter().filter_map(|key| manifest[*key].as_array()).flatten().filter(|row| row["level"] != "info").count();
            if warnings > 0 {
                println!("{warnings} warnings in kept custom and event scripts: see migration/script-report.txt");
            }
            ExitCode::SUCCESS
        }
        Err(error) => stop("Migration stopped", error, 1),
    })
}

fn run_check(args: Args) -> Result<ExitCode, String> {
    args.allow(&["--no-ruby", "--json"], &["--ruby", "--ini-encoding"])?;
    let positional = args.positional(1..=1)?;
    let ruby = args.value("--ruby").map(PathBuf::from);
    let choice = if args.flag("--no-ruby") {
        check::RubyChoice::Skip
    } else {
        match &ruby {
            Some(path) => check::RubyChoice::Path(path),
            None => check::RubyChoice::Embedded,
        }
    };
    let report = match check::check(Path::new(&positional[0]), choice, args.encoding("--ini-encoding")?) {
        Ok(report) => report,
        Err(error) => return Ok(stop("Script check stopped", error, 2)),
    };
    let totals = check::totals(&report);
    if args.flag("--json") {
        let mut full = report.as_object().unwrap().clone();
        full.insert("totals".into(), serde_json::Value::Object(totals.clone()));
        print!("{}", project::json_dump(&serde_json::Value::Object(full)));
    } else {
        let counts = &report["counts"];
        let total: u64 = counts.as_object().unwrap().values().map(|value| value.as_u64().unwrap()).sum();
        println!(
            "{}: {total} scripts ({} stock, {} custom, {} edited stock{})",
            report["scripts_path"].as_str().unwrap(),
            counts["stock"],
            counts["custom"],
            counts["edited-stock"],
            if report["converted"] == true { ", converted project" } else { "" }
        );
        for row in report["findings"].as_array().unwrap() {
            println!("{}:{}: {} [{}] {}", row["file"].as_str().unwrap(), row["line"], row["level"].as_str().unwrap(), row["code"].as_str().unwrap(), row["message"].as_str().unwrap());
        }
        if let Some(verdict) = report["migration"].as_str() {
            println!("Migration: {verdict}");
        }
        if report["ruby_checked"] == false {
            println!("Ruby 4 analysis skipped (--no-ruby)");
        }
        println!("{} errors, {} warnings, {} notes", totals["error"], totals["warning"], totals["info"]);
    }
    Ok(if totals["error"].as_u64().unwrap() > 0 { ExitCode::from(1) } else { ExitCode::SUCCESS })
}

fn run_sync(mut args: Args) -> Result<ExitCode, String> {
    if args.positional.is_empty() {
        return Err("sync needs export or import".into());
    }
    let command = args.positional.remove(0);
    let ini_encoding = args.encoding("--ini-encoding")?;
    let result = match command.as_str() {
        "export" => {
            args.allow(&["--force"], &["--encoding", "--ini-encoding"])?;
            let positional = args.positional(2..=2)?;
            let encoding = args.encoding("--encoding")?.unwrap_or(TextEncoding::Utf8);
            sync::export(Path::new(&positional[0]), Path::new(&positional[1]), encoding, args.flag("--force"), ini_encoding).map(|index| {
                println!("{} scripts exported to {}", index["scripts"].as_array().map_or(0, Vec::len), positional[1]);
            })
        }
        "import" => {
            args.allow(&["--force", "--no-backup"], &["--ini-encoding"])?;
            let positional = args.positional(2..=2)?;
            sync::import(Path::new(&positional[0]), Path::new(&positional[1]), args.flag("--force"), ini_encoding, !args.flag("--no-backup"), sync::editor_running).map(|result| {
                println!("{} scripts {} {}", result.count, if result.changed { "written to" } else { "unchanged in" }, result.path.display());
            })
        }
        other => return Err(format!("unknown sync command: {other}")),
    };
    Ok(match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => stop("Script sync stopped", error, 1),
    })
}

fn run_package(args: Args) -> Result<ExitCode, String> {
    args.allow(&["--no-assets", "--strict"], &["--include", "--name", "--ruby", "--ini-encoding"])?;
    let positional = args.positional(2..=2)?;
    let includes: Vec<PathBuf> = args.values("--include").into_iter().map(PathBuf::from).collect();
    let ruby = args.value("--ruby").map(PathBuf::from);
    let options = package::Options {
        includes: &includes,
        name: args.value("--name"),
        ruby: if args.flag("--no-assets") { None } else { Some(ruby.as_deref()) },
        ini_encoding: args.encoding("--ini-encoding")?,
    };
    let report = match package::package(Path::new(&positional[0]), Path::new(&positional[1]), &options) {
        Ok(report) => report,
        Err(error) => return Ok(stop("Packaging stopped", error, 2)),
    };
    let zip = report["zip"].as_str().unwrap();
    let zip_name = Path::new(zip).file_name().unwrap().to_string_lossy();
    let excluded = report["excluded"].as_array().unwrap();
    println!("{zip}: {} files, {} left out (see {zip_name}.report.json)", report["included"].as_array().unwrap().len(), excluded.len());
    let mut reasons = std::collections::BTreeMap::new();
    for row in excluded {
        *reasons.entry(row["reason"].as_str().unwrap()).or_insert(0) += 1;
    }
    for (reason, count) in reasons {
        println!("  left out: {count} x {reason}");
    }
    let assets = &report["assets"];
    if assets.is_null() {
        println!("Asset check skipped (--no-assets)");
        return Ok(ExitCode::SUCCESS);
    }
    let missing = assets["missing"].as_array().unwrap();
    let rtp_only = assets["rtp_only"].as_array().unwrap();
    for row in missing {
        println!("error: {}/{} not found (first used by {}, {} uses)", row["folder"].as_str().unwrap(), row["name"].as_str().unwrap(), row["first_use"].as_str().unwrap(), row["count"]);
    }
    let rtp_names: Vec<&str> = assets["rtp"].as_array().unwrap().iter().map(|row| row["name"].as_str().unwrap()).collect();
    if !rtp_only.is_empty() {
        println!("warning: {} assets come only from the RTP; players need {} installed", rtp_only.len(), rtp_names.join(", "));
    }
    for row in assets["rtp"].as_array().unwrap() {
        if row["installed"].is_null() {
            println!("warning: RTP {} is not installed here; assets only it provides are reported missing", row["name"].as_str().unwrap());
        }
    }
    let unused = assets["unused"].as_array().unwrap();
    if !unused.is_empty() {
        println!("note: {} graphics/audio files are not named by data or script literals (scripts may still build their names)", unused.len());
    }
    println!("{} assets referenced: {} missing, {} RTP only", assets["referenced"], missing.len(), rtp_only.len());
    Ok(if args.flag("--strict") && !missing.is_empty() { ExitCode::from(1) } else { ExitCode::SUCCESS })
}

fn run_update(args: Args) -> Result<ExitCode, String> {
    args.allow(&[], &["--dll", "--ini-encoding"])?;
    let positional = args.positional(1..=1)?;
    let dll = args.value("--dll").map(PathBuf::from);
    Ok(match update::update(Path::new(&positional[0]), dll.as_deref(), args.encoding("--ini-encoding")?) {
        Ok(result) => {
            let dll = result.engine.traits().dll;
            if result.library_restored {
                println!("Game.ini selects {dll} again");
            }
            if result.from.as_deref() == Some(result.to.as_str()) {
                println!("{dll} is already current: {}", result.to);
            } else {
                println!("{dll} updated: {} -> {}", result.from.as_deref().unwrap_or("missing"), result.to);
            }
            if let Some(backup) = result.backup {
                println!("Previous file kept as {}", backup.display());
            }
            ExitCode::SUCCESS
        }
        Err(error) => stop("Update stopped", error, 1),
    })
}

fn main() -> ExitCode {
    let mut raw: VecDeque<String> = std::env::args().skip(1).collect();
    let Some(command) = raw.pop_front() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    if command == "-h" || command == "--help" || command == "help" {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let result = Args::parse(raw).and_then(|args| match command.as_str() {
        "migrate" => run_migrate(args),
        "check" => run_check(args),
        "sync" => run_sync(args),
        "package" => run_package(args),
        "update" => run_update(args),
        "toolkit" => resources::Toolkit::open().map(|toolkit| {
            println!("{}", toolkit.root.display());
            ExitCode::SUCCESS
        }).or_else(|error: Error| Ok(stop("Toolkit stopped", error, 1))),
        other => Err(format!("unknown command: {other}")),
    });
    match result {
        Ok(code) => code,
        Err(message) => {
            eprintln!("lunetile: error: {message}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}
