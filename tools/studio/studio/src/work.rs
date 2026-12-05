//! Long tasks run on a worker thread; the window polls for the result.
use lunetile_core::error::{Code, Error, Result};
use lunetile_core::ini::{read_project_ini, TextEncoding};
use lunetile_core::migrate::{self, Engine};
use lunetile_core::{check, package, sync};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

pub const ENCODINGS: [TextEncoding; 3] = [TextEncoding::Cp949, TextEncoding::Cp932, TextEncoding::Utf8];

#[derive(Clone, PartialEq, Eq)]
pub enum Verdict {
    Ready,
    CustomScripts,
    Rejected(String),
}

pub enum Inspection {
    /// Game.ini text could be read more than one way; the samples are its Title.
    NeedIni(Vec<(TextEncoding, String)>),
    NotXp,
    Converted { ini: Option<TextEncoding> },
    Checked(Box<Checked>),
}

pub struct Checked {
    pub ini: Option<TextEncoding>,
    pub report: Value,
    pub verdict: Verdict,
    /// Data encodings that read without errors, with converted text samples. Empty
    /// when the data is plain ASCII.
    pub data: Vec<(TextEncoding, Vec<String>)>,
    /// The data needs no encoding choice (plain ASCII).
    pub data_ascii: bool,
    /// Why no encoding worked, when none did.
    pub data_error: Option<Error>,
}

pub enum Done {
    Inspected(Result<(PathBuf, Inspection)>),
    Converted(Result<(PathBuf, Value)>),
    Packaged(Result<(PathBuf, Value)>),
    Synced(Result<String>),
}

pub fn spawn(task: impl FnOnce() -> Done + Send + 'static) -> Receiver<Done> {
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        let _ = sender.send(task());
    });
    receiver
}

fn ini_choices(source: &Path) -> Result<Option<Vec<(TextEncoding, String)>>> {
    let path = source.join("Game.ini");
    if !path.is_file() {
        return Ok(None);
    }
    let raw = std::fs::read(&path)?;
    match read_project_ini(&raw, None) {
        Ok(_) => Ok(None),
        Err(error) if error.code == Code::Encoding => {
            let choices: Vec<(TextEncoding, String)> = ENCODINGS
                .iter()
                .filter_map(|encoding| read_project_ini(&raw, Some(*encoding)).ok().map(|(ini, _)| (*encoding, ini.get_ci("Game", "Title").unwrap_or("").to_string())))
                .collect();
            if choices.is_empty() {
                return Err(error);
            }
            Ok(Some(choices))
        }
        Err(error) => Err(error),
    }
}

pub fn inspect(source: &Path, ini: Option<TextEncoding>) -> Result<Inspection> {
    if !source.join("Game.exe").is_file() && !source.join("Data").is_dir() {
        return Err(Error::new(Code::UnsupportedProject, format!("No Game.exe or Data folder in {}", source.display())));
    }
    let mut ini = ini;
    if ini.is_none() {
        if let Some(choices) = ini_choices(source)? {
            if choices.len() > 1 {
                return Ok(Inspection::NeedIni(choices));
            }
            ini = Some(choices[0].0);
        }
    }
    if migrate::detect_engine(source, None, ini)? != Engine::Xp {
        return Ok(Inspection::NotXp);
    }
    if source.join("Game.ini").is_file() {
        let (parsed, _) = read_project_ini(&std::fs::read(source.join("Game.ini"))?, ini)?;
        if parsed.get_ci("Game", "Library").is_some_and(|library| library.eq_ignore_ascii_case("lunetile.dll")) {
            return Ok(Inspection::Converted { ini });
        }
    }
    let report = check::check(source, check::RubyChoice::Embedded, ini)?;
    let migration = report["migration"].as_str().unwrap_or("");
    let verdict = if migration.ends_with("as is") {
        Verdict::Ready
    } else if migration.contains("only with --custom-scripts") {
        Verdict::CustomScripts
    } else {
        Verdict::Rejected(migration.split_once(": ").map(|(_, reason)| reason).unwrap_or(migration).to_string())
    };
    let mut checked = Checked { ini, report, verdict, data: Vec::new(), data_ascii: false, data_error: None };
    if checked.verdict != Verdict::Ready && checked.verdict != Verdict::CustomScripts {
        return Ok(Inspection::Checked(Box::new(checked)));
    }
    match migrate::probe_data_encoding(source, None, 3) {
        Ok(_) => checked.data_ascii = true,
        Err(first) => {
            for encoding in ENCODINGS {
                if let Ok(samples) = migrate::probe_data_encoding(source, Some(encoding), 3) {
                    checked.data.push((encoding, samples));
                }
            }
            if checked.data.is_empty() {
                checked.data_error = Some(first);
            }
        }
    }
    Ok(Inspection::Checked(Box::new(checked)))
}

pub struct Convert {
    pub source: PathBuf,
    pub ini: Option<TextEncoding>,
    pub data: Option<TextEncoding>,
    pub widescreen: bool,
    pub high_refresh: bool,
    pub custom_scripts: bool,
}

pub fn convert(job: Convert) -> Result<(PathBuf, Value)> {
    let output = migrate::default_output(&job.source);
    let options = migrate::Options {
        dll: None,
        ruby: None,
        data_encoding: job.data,
        ini_encoding: job.ini,
        widescreen: job.widescreen,
        high_refresh: job.high_refresh,
        custom_scripts: job.custom_scripts,
    };
    let manifest = migrate::migrate(&job.source, &output, &options)?;
    Ok((output, manifest))
}

/// Game name without the " (Lunetile)" / " (Lunetile 2)" suffix the converter adds.
pub fn game_name(project: &Path) -> String {
    let name = project.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_else(|| "Game".into());
    match name.rfind(" (Lunetile") {
        Some(at) if name.ends_with(')') && at > 0 => name[..at].to_string(),
        _ => name,
    }
}

pub fn package_to(project: &Path, folder: &Path, ini: Option<TextEncoding>) -> Result<(PathBuf, Value)> {
    let name = game_name(project);
    let mut zip = folder.join(format!("{name}.zip"));
    let mut number = 2;
    while zip.exists() || PathBuf::from(format!("{}.partial", zip.display())).exists() {
        zip = folder.join(format!("{name} ({number}).zip"));
        number += 1;
    }
    let options = package::Options { includes: &[], name: Some(&name), ruby: Some(None), ini_encoding: ini };
    let report = package::package(project, &zip, &options)?;
    Ok((zip, report))
}

pub fn scripts_folder(project: &Path) -> PathBuf {
    project.join("Scripts")
}

pub fn export_scripts(project: &Path, ini: Option<TextEncoding>) -> Result<String> {
    let folder = scripts_folder(project);
    let index = sync::export(project, &folder, TextEncoding::Utf8, false, ini)?;
    Ok(format!("{}", index["scripts"].as_array().map_or(0, Vec::len)))
}

pub fn import_scripts(project: &Path, ini: Option<TextEncoding>) -> Result<String> {
    let result = sync::import(&scripts_folder(project), project, false, ini, true, sync::editor_running)?;
    Ok(format!("{}", result.count))
}
