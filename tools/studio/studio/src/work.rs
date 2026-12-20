//! Long tasks run on a worker thread; the window polls for the result.
use lunetile_core::error::{Code, Error, Result};
use lunetile_core::ini::{read_project_ini, TextEncoding};
use lunetile_core::migrate::{self, Engine};
use lunetile_core::{check, package, resources, sync, update};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

pub const ENCODINGS: [TextEncoding; 3] = [TextEncoding::Cp949, TextEncoding::Cp932, TextEncoding::Utf8];

#[derive(Clone, PartialEq, Eq)]
pub enum Verdict {
    Ready,
    CustomScripts,
    /// This many places in the user's own scripts stop Ruby 4 from loading them.
    BrokenScripts(usize),
    Rejected(String),
}

pub enum Inspection {
    /// Game.ini text could be read more than one way; the samples are its Title.
    NeedIni(Vec<(TextEncoding, String)>),
    NotXp,
    Converted { ini: Option<TextEncoding>, state: update::State },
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
    /// Why the data cannot be converted: no encoding worked, or events contain Ruby code.
    pub data_error: Option<Error>,
}

pub enum Done {
    Inspected(Result<(PathBuf, Inspection)>),
    Converted(Result<(PathBuf, Value)>),
    Packaged(Result<(PathBuf, Value)>),
    Synced(Result<String>),
    Updated(Result<update::Updated>),
    /// The task itself failed unexpectedly.
    Crashed(Error),
}

pub fn spawn(task: impl FnOnce() -> Done + Send + 'static) -> Receiver<Done> {
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(task)).unwrap_or_else(|panic| {
            let reason = panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|text| text.to_string())).unwrap_or_default();
            Done::Crashed(Error::new(Code::Internal, format!("Unexpected tool failure: {reason}")))
        });
        let _ = sender.send(done);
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
    if let Some(state) = update::state(source, resources::bytes(resources::RUNTIME_DLL)?, ini)? {
        return Ok(Inspection::Converted { ini, state });
    }
    migrate::preflight(source, &migrate::default_output(source))?;
    let report = check::check(source, check::RubyChoice::Embedded, ini)?;
    let migration = report["migration"].as_str().unwrap_or("");
    let blocking = |row: &&Value| row["level"] == "error" && (row["code"] == "syntax" || row["code"] == "encoding");
    let broken = report["findings"].as_array().map_or(0, |rows| rows.iter().filter(blocking).count());
    let verdict = if migration.ends_with("as is") {
        Verdict::Ready
    } else if migration.contains("only with --custom-scripts") && broken > 0 {
        Verdict::BrokenScripts(broken)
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
            // Only text problems can be solved by another encoding.
            if first.code == Code::Encoding {
                for encoding in ENCODINGS {
                    if let Ok(samples) = migrate::probe_data_encoding(source, Some(encoding), 3) {
                        checked.data.push((encoding, samples));
                    }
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

pub fn package_to(project: &Path, folder: &Path, ini: Option<TextEncoding>, includes: &[PathBuf]) -> Result<(PathBuf, Value)> {
    let name = game_name(project);
    let mut zip = folder.join(format!("{name}.zip"));
    let mut number = 2;
    while zip.exists() || PathBuf::from(format!("{}.partial", zip.display())).exists() {
        zip = folder.join(format!("{name} ({number}).zip"));
        number += 1;
    }
    let options = package::Options { includes, name: Some(&name), ruby: Some(None), ini_encoding: ini };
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

/// Files left out of the ZIP that the player may still need, such as a manual.
pub fn addable(report: &Value) -> Vec<String> {
    let rows = report["excluded"].as_array().into_iter().flatten();
    rows.filter(|row| row["reason"].as_str().is_some_and(|reason| reason.starts_with("not a game file"))).filter_map(|row| row["path"].as_str().map(str::to_string)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lunetile_core::marshal;
    use lunetile_core::project::TempDir;
    use lunetile_core::resources::sha256;

    fn template() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../template-xp")
    }

    /// Launcher, Game.ini and Data of template-xp; None without it or without a built runtime.
    fn game() -> Option<(TempDir, PathBuf)> {
        resources::get(resources::RUNTIME_DLL)?;
        let dir = TempDir::new("lunetile-work-").unwrap();
        let root = dir.path.join("Game");
        std::fs::create_dir_all(root.join("Data")).unwrap();
        for entry in std::fs::read_dir(template().join("Data")).ok()? {
            let path = entry.unwrap().path();
            std::fs::copy(&path, root.join("Data").join(path.file_name().unwrap())).unwrap();
        }
        for name in ["Game.exe", "Game.ini"] {
            std::fs::copy(template().join(name), root.join(name)).unwrap();
        }
        Some((dir, root))
    }

    /// Put a custom script above Main.
    fn add_script(root: &Path, body: &[u8]) {
        let path = root.join("Data/Scripts.rxdata");
        let entries = marshal::read(&std::fs::read(&path).unwrap()).unwrap();
        let mut items: Vec<_> = entries.iter().map(|entry| (entry.id, entry.name.clone(), entry.compressed.clone())).collect();
        items.insert(items.len() - 1, (4242, b"Mine".to_vec(), marshal::compress(body)));
        std::fs::write(&path, marshal::build(&items).unwrap()).unwrap();
    }

    fn checked(root: &Path) -> Box<Checked> {
        match inspect(root, None).unwrap() {
            Inspection::Checked(checked) => checked,
            _ => panic!("expected a checked project"),
        }
    }

    fn convert_job(root: &Path) -> Result<(PathBuf, Value)> {
        convert(Convert { source: root.to_path_buf(), ini: None, data: None, widescreen: false, high_refresh: false, custom_scripts: false })
    }

    #[test]
    fn verdicts_match_what_conversion_does() {
        let Some((_dir, root)) = game() else { return };
        let ready = checked(&root);
        assert!(ready.verdict == Verdict::Ready && ready.data_ascii && ready.data_error.is_none());
        add_script(&root, b"class Mine; end\n");
        assert!(checked(&root).verdict == Verdict::CustomScripts);
        add_script(&root, b"def broken(\n");
        assert!(checked(&root).verdict == Verdict::BrokenScripts(1));
    }

    #[test]
    fn problems_found_while_copying_are_reported_before_converting() {
        let Some((_dir, root)) = game() else { return };
        std::fs::create_dir(root.join("Saves")).unwrap();
        assert!(checked(&root).verdict == Verdict::Ready, "an empty Saves folder is harmless");
        std::fs::write(root.join("Saves/x.txt"), b"x").unwrap();
        let message = inspect(&root, None).err().unwrap().message;
        assert_eq!(message, convert_job(&root).unwrap_err().message);
        std::fs::remove_dir_all(root.join("Saves")).unwrap();
        std::fs::write(root.join("Game.exe"), b"MZ other launcher").unwrap();
        assert_eq!(inspect(&root, None).err().unwrap().code, Code::Runtime);
    }

    #[test]
    fn converted_projects_are_recognized_after_an_editor_save() {
        let Some((_dir, root)) = game() else { return };
        let (output, _) = convert_job(&root).unwrap();
        let state = |root: &Path| match inspect(root, None).unwrap() {
            Inspection::Converted { state, .. } => state,
            _ => panic!("expected a converted project"),
        };
        assert_eq!(state(&output), update::State { library_reset: false, outdated: false });
        // RPG Maker XP writes its own Library key back when it saves.
        std::fs::copy(root.join("Game.ini"), output.join("Game.ini")).unwrap();
        std::fs::write(output.join("Lunetile.dll"), b"older build").unwrap();
        assert_eq!(state(&output), update::State { library_reset: true, outdated: true });
        let updated = update::update(&output, None, None).unwrap();
        assert!(updated.library_restored && updated.from == Some(sha256(b"older build")));
        assert_eq!(state(&output), update::State { library_reset: false, outdated: false });
    }

    #[test]
    fn left_out_files_can_be_added_to_the_zip() {
        let Some((dir, root)) = game() else { return };
        std::fs::write(root.join("manual.txt"), b"read me").unwrap();
        let (output, _) = convert_job(&root).unwrap();
        let (_, report) = package_to(&output, &dir.path, None, &[]).unwrap();
        assert_eq!(addable(&report), ["manual.txt"]);
        let (zip, report) = package_to(&output, &dir.path, None, &[PathBuf::from("manual.txt")]).unwrap();
        assert!(addable(&report).is_empty() && zip.ends_with("Game (2).zip"));
        assert!(report["included"].as_array().unwrap().iter().any(|row| row["path"] == "manual.txt"));
    }

    #[test]
    fn a_crashing_task_still_reports_back() {
        let done = spawn(|| panic!("boom")).recv().unwrap();
        assert!(matches!(done, Done::Crashed(error) if error.code == Code::Internal && error.message.contains("boom")));
    }
}
