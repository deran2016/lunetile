//! Long tasks run on a worker thread; the window polls for the result.
use lunetile_core::engine::Engine;
use lunetile_core::error::{Code, Error, Result};
use lunetile_core::ini::{read_project_ini, TextEncoding};
use lunetile_core::migrate;
use lunetile_core::transform::Features;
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
    Converted { engine: Engine, ini: Option<TextEncoding>, state: update::State },
    Checked(Box<Checked>),
}

pub struct Checked {
    pub engine: Engine,
    pub ini: Option<TextEncoding>,
    pub report: Value,
    pub verdict: Verdict,
    /// Data encodings that read without errors, with converted text samples. Empty
    /// when the data is plain ASCII.
    pub data: Vec<(TextEncoding, Vec<String>)>,
    /// The data needs no encoding choice (plain ASCII).
    pub data_ascii: bool,
    /// Events contain Ruby code, which is kept only when the user agrees: every place, one per line.
    pub events: Option<String>,
    /// Why the data cannot be converted: no encoding worked, or event code does not load on Ruby 4.
    pub data_error: Option<Error>,
}

pub enum Done {
    Inspected(Result<(PathBuf, Inspection)>),
    Converted(Result<(PathBuf, Engine, Value)>),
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
    let engine = migrate::detect_engine(source, None, ini)?;
    if let Some(state) = update::state(source, engine, resources::bytes(engine.traits().runtime)?, ini)? {
        return Ok(Inspection::Converted { engine, ini, state });
    }
    migrate::preflight(engine, source, &migrate::default_output(source))?;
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
    let mut checked = Checked { engine, ini, report, verdict, data: Vec::new(), data_ascii: false, events: None, data_error: None };
    if checked.verdict != Verdict::Ready && checked.verdict != Verdict::CustomScripts {
        return Ok(Inspection::Checked(Box::new(checked)));
    }
    let mut result = migrate::probe_data_encoding(engine, source, None, false, 3);
    if let Err(error) = &result {
        if error.code == Code::EventScripts {
            checked.events = Some(error.message.clone());
            result = migrate::probe_data_encoding(engine, source, None, true, 3);
        }
    }
    match result {
        Ok(_) => checked.data_ascii = true,
        Err(mut reason) => {
            // Only text problems can be solved by another encoding; VX Ace text already names its own.
            if reason.code == Code::Encoding && engine == Engine::Xp {
                for encoding in ENCODINGS {
                    match migrate::probe_data_encoding(engine, source, Some(encoding), checked.events.is_some(), 3) {
                        Ok(samples) => checked.data.push((encoding, samples)),
                        Err(error) if error.code != Code::Encoding => reason = error,
                        Err(_) => {}
                    }
                }
            }
            if checked.data.is_empty() {
                checked.data_error = Some(reason);
            }
        }
    }
    Ok(Inspection::Checked(Box::new(checked)))
}

pub struct Convert {
    pub engine: Engine,
    pub source: PathBuf,
    pub ini: Option<TextEncoding>,
    pub data: Option<TextEncoding>,
    pub features: Features,
}

pub fn convert(job: Convert) -> Result<(PathBuf, Engine, Value)> {
    let output = migrate::default_output(&job.source);
    let options = migrate::Options {
        dll: None,
        ruby: None,
        data_encoding: job.data,
        ini_encoding: job.ini,
        features: job.features,
    };
    let manifest = migrate::migrate(&job.source, &output, &options)?;
    Ok((output, job.engine, manifest))
}

/// Places in kept user scripts and event code the user should look at.
pub fn script_warnings(manifest: &Value) -> usize {
    ["custom_script_findings", "event_script_findings"].iter().filter_map(|key| manifest[*key].as_array()).flatten().filter(|row| row["level"] != "info").count()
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
pub(crate) mod tests {
    use super::*;
    use lunetile_core::marshal;
    use lunetile_core::project::TempDir;
    use lunetile_core::resources::sha256;

    fn template(engine: Engine) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join(if engine == Engine::Xp { "../../../template-xp" } else { "../../../template-vxa" })
    }

    /// Launcher, Game.ini and Data of a template project; None without it or without a built runtime.
    pub(crate) fn game_of(engine: Engine) -> Option<(TempDir, PathBuf)> {
        resources::get(engine.traits().runtime)?;
        let dir = TempDir::new("lunetile-work-").unwrap();
        let root = dir.path.join("Game");
        std::fs::create_dir_all(root.join("Data")).unwrap();
        for entry in std::fs::read_dir(template(engine).join("Data")).ok()? {
            let path = entry.unwrap().path();
            std::fs::copy(&path, root.join("Data").join(path.file_name().unwrap())).unwrap();
        }
        for name in ["Game.exe", "Game.ini"] {
            std::fs::copy(template(engine).join(name), root.join(name)).unwrap();
        }
        Some((dir, root))
    }

    fn game() -> Option<(TempDir, PathBuf)> {
        game_of(Engine::Xp)
    }

    /// Put a custom script right above Main.
    pub(crate) fn add_script_to(engine: Engine, root: &Path, body: &[u8]) {
        let path = root.join(engine.traits().scripts);
        let entries = marshal::read(&std::fs::read(&path).unwrap()).unwrap();
        let mut items: Vec<_> = entries.iter().map(|entry| (entry.id, entry.name.clone(), entry.compressed.clone())).collect();
        let main = items.iter().position(|(_, name, _)| name == b"Main").unwrap();
        items.insert(main, (4242, b"Mine".to_vec(), marshal::compress(body)));
        std::fs::write(&path, marshal::build(&items, engine == Engine::Vxa).unwrap()).unwrap();
    }

    fn add_script(root: &Path, body: &[u8]) {
        add_script_to(Engine::Xp, root, body);
    }

    fn checked(root: &Path) -> Box<Checked> {
        match inspect(root, None).unwrap() {
            Inspection::Checked(checked) => checked,
            _ => panic!("expected a checked project"),
        }
    }

    fn convert_job(root: &Path) -> Result<(PathBuf, Engine, Value)> {
        convert(Convert { engine: Engine::Xp, source: root.to_path_buf(), ini: None, data: None, features: Features::default() })
    }

    #[test]
    fn vx_ace_games_take_the_same_steps() {
        let Some((dir, root)) = game_of(Engine::Vxa) else { return };
        let ready = checked(&root);
        assert!(ready.engine == Engine::Vxa && ready.verdict == Verdict::Ready && ready.data_ascii && ready.events.is_none());
        add_script_to(Engine::Vxa, &root, b"class Scene_Mine; end\n");
        assert!(checked(&root).verdict == Verdict::CustomScripts);
        let features = Features { custom_scripts: true, widescreen: true, high_refresh: true, event_scripts: false };
        let (output, _, manifest) = convert(Convert { engine: Engine::Vxa, source: root.clone(), ini: None, data: None, features }).unwrap();
        assert_eq!((script_warnings(&manifest), &manifest["display"]["width"]), (0, &serde_json::json!(1280)));
        assert!(output.join("LunetileVXA.dll").is_file());
        // The VX Ace editor writes its own Library key back when it saves.
        std::fs::copy(root.join("Game.ini"), output.join("Game.ini")).unwrap();
        assert!(matches!(inspect(&output, None).unwrap(), Inspection::Converted { engine: Engine::Vxa, state, .. } if state.library_reset && !state.outdated));
        assert!(update::update(&output, None, None).unwrap().library_restored);
        let (zip, report) = package_to(&output, &dir.path, None, &[]).unwrap();
        assert!(zip.is_file() && report["included"].as_array().unwrap().iter().any(|row| row["path"] == "LunetileVXA.dll"));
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

    /// Put a Script command holding `code` into the first common event.
    pub(crate) fn add_event_code(engine: Engine, root: &Path, code: &str) {
        let ruby = resources::Toolkit::open().unwrap().ruby().unwrap();
        let classes = match engine {
            Engine::Xp => migrate::rpg_declarations(),
            Engine::Vxa => migrate::vxa_declarations(),
        };
        let script = classes + "\npath = ARGV[0]; events = Marshal.load(File.binread(path)); command = RPG::EventCommand.new; command.code = 355; command.indent = 0; command.parameters = [ARGV[1]]
events[1] ||= RPG::CommonEvent.new.tap { |event| event.id = 1; event.name = ''; event.trigger = 0; event.switch_id = 1; event.list = [RPG::EventCommand.new.tap { |stop| stop.code = 0; stop.indent = 0; stop.parameters = [] }] }
events[1].list.unshift(command); File.binwrite(path, Marshal.dump(events))";
        let file = root.join("add-event.rb");
        std::fs::write(&file, script).unwrap();
        let data = root.join(format!("Data/CommonEvents{}", engine.traits().data_extension));
        let output = lunetile_core::ruby::run(&ruby, [file.as_os_str(), data.as_os_str(), code.as_ref()]).unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn event_code_is_shown_and_kept_only_on_request() {
        for engine in Engine::ALL {
            let Some((_dir, root)) = game_of(engine) else { return };
            add_event_code(engine, &root, "$game_switches[1] = true");
            let found = checked(&root);
            assert!(found.data_ascii && found.data_error.is_none());
            assert!(found.events.as_deref().is_some_and(|places| places.contains("common event 1 command 1 (Script)")));
            let job = |event_scripts| Convert { engine, source: root.clone(), ini: None, data: None, features: Features { event_scripts, ..Features::default() } };
            assert_eq!(convert(job(false)).unwrap_err().code, Code::EventScripts);
            assert_eq!(convert(job(true)).unwrap().2["event_scripts"], 1);
            add_event_code(engine, &root, "if true");
            assert_eq!(checked(&root).data_error.unwrap().code, Code::EventSyntax);
        }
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
        let (output, _, _) = convert_job(&root).unwrap();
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
        let (output, _, _) = convert_job(&root).unwrap();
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
