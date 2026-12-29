//! The wizard: drop a game folder, check it, convert it, play it, share it.
use crate::messages::{friendly, Lang};
use crate::shell;
use crate::work::{self, Checked, Convert, Done, Inspection, Verdict};
use eframe::egui::{self, Color32, RichText};
use lunetile_core::engine::Engine;
use lunetile_core::error::{Code, Error};
use lunetile_core::ini::TextEncoding;
use lunetile_core::transform::Features;
use lunetile_core::update;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

const GREEN: Color32 = Color32::from_rgb(46, 160, 67);
const YELLOW: Color32 = Color32::from_rgb(210, 153, 34);
const RED: Color32 = Color32::from_rgb(207, 34, 46);

/// Nothing to update.
const CURRENT: update::State = update::State { library_reset: false, outdated: false };

enum Screen {
    Start,
    Busy(&'static str, &'static str),
    NeedIni(PathBuf, Vec<(TextEncoding, String)>),
    Checked(PathBuf, Box<Checked>),
    /// `state` tells what [update] would change in a project converted earlier.
    Done { engine: Engine, project: PathBuf, ini: Option<TextEncoding>, fresh: bool, state: update::State },
    Failed(Error),
}

pub struct App {
    lang: Lang,
    screen: Screen,
    pending: Option<Receiver<Done>>,
    /// Advanced options and their notes.
    advanced: bool,
    widescreen: bool,
    high_refresh: bool,
    /// The user looked at the Ruby code inside events and wants to keep it.
    keep_events: bool,
    data_choice: Option<TextEncoding>,
    /// Result line under the buttons on the finished screen.
    note: Option<(Color32, String)>,
    package: Option<(PathBuf, Value)>,
    /// Left-out files the user picked for the next ZIP.
    include: BTreeSet<String>,
    details_open: bool,
}

impl App {
    /// `initial`: a folder dropped on the exe icon starts checking right away.
    pub fn new(context: &egui::Context, initial: Option<PathBuf>) -> App {
        setup_style(context);
        let mut app = App { lang: Lang::Ko, screen: Screen::Start, pending: None, advanced: false, widescreen: false, high_refresh: false, keep_events: false, data_choice: None, note: None, package: None, include: BTreeSet::new(), details_open: false };
        if let Some(folder) = initial {
            let folder = if folder.is_file() { folder.parent().map(Path::to_path_buf).unwrap_or(folder) } else { folder };
            app.start_inspect(folder, None);
        }
        app
    }

    fn t(&self, ko: &'static str, en: &'static str) -> &'static str {
        self.lang.pick(ko, en)
    }

    fn start_inspect(&mut self, source: PathBuf, ini: Option<TextEncoding>) {
        self.reset_choices();
        self.screen = Screen::Busy("게임을 살펴보는 중이에요…", "Looking at the game…");
        self.pending = Some(work::spawn(move || Done::Inspected(work::inspect(&source, ini).map(|inspection| (source, inspection)))));
    }

    fn reset_choices(&mut self) {
        self.widescreen = false;
        self.high_refresh = false;
        self.keep_events = false;
        self.data_choice = None;
        self.note = None;
        self.package = None;
        self.include.clear();
        self.details_open = false;
    }

    fn poll(&mut self) {
        let Some(receiver) = &self.pending else { return };
        let done = match receiver.try_recv() {
            Ok(done) => done,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Done::Crashed(Error::new(Code::Internal, "The worker stopped without a result")),
        };
        self.pending = None;
        match done {
            Done::Inspected(result) => match result {
                Ok((source, Inspection::NeedIni(choices))) => self.screen = Screen::NeedIni(source, choices),
                Ok((source, Inspection::Converted { engine, ini, state })) => self.screen = Screen::Done { engine, project: source, ini, fresh: false, state },
                Ok((source, Inspection::Checked(checked))) => {
                    if checked.data.len() == 1 {
                        self.data_choice = Some(checked.data[0].0);
                    }
                    self.screen = Screen::Checked(source, checked);
                }
                Err(error) => self.screen = Screen::Failed(error),
            },
            Done::Converted(result) => match result {
                Ok((output, engine, manifest)) => {
                    let warnings = work::script_warnings(&manifest);
                    if warnings > 0 {
                        self.note = Some((YELLOW, format!("{warnings}{}", self.t("곳은 게임을 해 보며 확인해 주세요. 목록은 migration 폴더의 script-report.txt에 있어요.", " places in your own code need a look while playing. They are listed in migration/script-report.txt."))));
                    }
                    self.screen = Screen::Done { engine, project: output, ini: None, fresh: true, state: CURRENT };
                }
                Err(error) => self.screen = Screen::Failed(error),
            },
            Done::Packaged(result) => {
                let Screen::Done { .. } = self.screen else { return };
                match result {
                    Ok(package) => {
                        self.note = None;
                        self.package = Some(package);
                    }
                    Err(error) => self.note = Some((RED, format!("{}\n{}", friendly(&error, self.lang), error.message))),
                }
            }
            Done::Updated(result) => match result {
                Ok(updated) => {
                    let backup = updated.backup.map(|path| format!("\n{} {}", self.t("이전 파일 보관:", "Previous file:"), lunetile_core::project::path_text(&path))).unwrap_or_default();
                    self.note = Some((GREEN, format!("{}{backup}", self.t("최신 상태로 맞췄어요.", "The game is up to date."))));
                    if let Screen::Done { state, .. } = &mut self.screen {
                        *state = CURRENT;
                    }
                }
                Err(error) => self.note = Some((RED, format!("{}\n{}", friendly(&error, self.lang), error.message))),
            },
            Done::Crashed(error) => self.screen = Screen::Failed(error),
            Done::Synced(result) => match result {
                Ok(text) => self.note = Some((GREEN, text)),
                Err(error) => self.note = Some((RED, format!("{}\n{}", friendly(&error, self.lang), error.message))),
            },
        }
    }

    fn busy(&self) -> bool {
        self.pending.is_some()
    }
}

fn setup_style(context: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    // Malgun Gothic ships with every Korean-capable Windows; it is read, not redistributed.
    if let Ok(data) = std::fs::read(r"C:\Windows\Fonts\malgun.ttf") {
        fonts.font_data.insert("malgun".into(), std::sync::Arc::new(egui::FontData::from_owned(data)));
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts.families.entry(family).or_default().insert(0, "malgun".into());
        }
    }
    context.set_fonts(fonts);
    context.global_style_mut(|style| {
        use egui::{FontFamily, FontId, TextStyle};
        style.text_styles = [
            (TextStyle::Heading, FontId::new(30.0, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(19.0, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(20.0, FontFamily::Proportional)),
            (TextStyle::Small, FontId::new(15.0, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(15.0, FontFamily::Monospace)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(10.0, 12.0);
        style.spacing.button_padding = egui::vec2(18.0, 10.0);
    });
}

fn big_button(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    ui.add_sized([360.0, 56.0], egui::Button::new(RichText::new(text).size(23.0).color(Color32::WHITE).strong()).fill(color))
}

fn light(ui: &mut egui::Ui, color: Color32, text: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), 16.0, color);
        ui.label(RichText::new(text).size(24.0).strong());
    });
}

fn encoding_label(encoding: TextEncoding, lang: Lang) -> &'static str {
    match encoding {
        TextEncoding::Cp949 => lang.pick("한국어 (CP949)", "Korean (CP949)"),
        TextEncoding::Cp932 => lang.pick("일본어 (CP932)", "Japanese (CP932)"),
        TextEncoding::Utf8 => lang.pick("유니코드 (UTF-8)", "Unicode (UTF-8)"),
    }
}

enum Action {
    None,
    Pick,
    Inspect(PathBuf, Option<TextEncoding>),
    Convert(Convert),
    Home,
    Package(PathBuf, Option<TextEncoding>),
    Update(PathBuf, Option<TextEncoding>),
    Export(PathBuf, Option<TextEncoding>),
    Import(PathBuf, Option<TextEncoding>),
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}

impl App {
    fn draw(&mut self, ui: &mut egui::Ui) {
        self.poll();
        let context = ui.ctx().clone();
        if self.busy() {
            context.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let dropped: Vec<PathBuf> = context.input(|input| input.raw.dropped_files.iter().filter_map(|file| file.path.clone()).collect());
        let hovering = context.input(|input| !input.raw.hovered_files.is_empty());
        let mut action = Action::None;
        if let Some(path) = dropped.into_iter().next() {
            if !self.busy() {
                // A dropped Game.exe or Game.ini means its folder.
                let folder = if path.is_file() { path.parent().map(Path::to_path_buf).unwrap_or(path) } else { path };
                action = Action::Inspect(folder, None);
            }
        }
        egui::Panel::top("top").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(self.t("Lunetile 도구", "Lunetile Tools")).size(22.0).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let other = if self.lang == Lang::Ko { "English" } else { "한국어" };
                    if ui.button(other).clicked() {
                        self.lang = if self.lang == Lang::Ko { Lang::En } else { Lang::Ko };
                    }
                    if !matches!(self.screen, Screen::Start) && !self.busy() && ui.button(self.t("처음으로", "Start over")).clicked() {
                        action = Action::Home;
                    }
                });
            });
        });
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space(12.0);
                // The screen is moved out while drawing so its data can be read next to &mut self.
                let screen = std::mem::replace(&mut self.screen, Screen::Start);
                let screen_action = self.screen_ui(ui, &screen, hovering);
                self.screen = screen;
                if !matches!(screen_action, Action::None) {
                    action = screen_action;
                }
            });
        });
        self.apply(action);
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::None => {}
            Action::Pick => {
                if let Some(folder) = rfd::FileDialog::new().set_title(self.t("게임 폴더 고르기", "Choose the game folder")).pick_folder() {
                    self.start_inspect(folder, None);
                }
            }
            Action::Inspect(folder, ini) => self.start_inspect(folder, ini),
            Action::Convert(job) => {
                self.screen = Screen::Busy("게임을 바꾸는 중이에요… 원래 게임은 그대로 둬요.", "Converting… the original game stays untouched.");
                self.pending = Some(work::spawn(move || Done::Converted(work::convert(job))));
            }
            Action::Home => {
                self.reset_choices();
                self.screen = Screen::Start;
            }
            Action::Package(project, ini) => {
                self.note = Some((YELLOW, self.t("친구에게 보낼 파일을 만드는 중이에요…", "Making the file to share…").into()));
                self.package = None;
                let desktop = shell::desktop();
                let includes: Vec<PathBuf> = self.include.iter().map(PathBuf::from).collect();
                self.pending = Some(work::spawn(move || Done::Packaged(work::package_to(&project, &desktop, ini, &includes))));
            }
            Action::Update(project, ini) => {
                self.note = None;
                self.pending = Some(work::spawn(move || Done::Updated(update::update(&project, None, ini))));
            }
            Action::Export(project, ini) => {
                let lang = self.lang;
                self.pending = Some(work::spawn(move || {
                    Done::Synced(work::export_scripts(&project, ini).map(|count| {
                        shell::open_folder(&work::scripts_folder(&project));
                        format!("{count}{}", lang.pick("개 스크립트를 Scripts 폴더에 꺼냈어요. 고친 뒤 [스크립트 넣기]를 누르세요.", " scripts exported to the Scripts folder. Edit them, then press [Import scripts]."))
                    }))
                }));
            }
            Action::Import(project, ini) => {
                let lang = self.lang;
                self.pending = Some(work::spawn(move || Done::Synced(work::import_scripts(&project, ini).map(|count| format!("{count}{}", lang.pick("개 스크립트를 게임에 넣었어요.", " scripts imported into the game."))))));
            }
        }
    }

    fn screen_ui(&mut self, ui: &mut egui::Ui, screen: &Screen, hovering: bool) -> Action {
        let lang = self.lang;
        match screen {
            Screen::Start => {
                ui.vertical_centered(|ui| {
                    ui.add_space(30.0);
                    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width().min(620.0), 260.0), egui::Sense::click());
                    let stroke = egui::Stroke::new(3.0, if hovering { GREEN } else { Color32::GRAY });
                    ui.painter().rect(rect, 18.0, if hovering { Color32::from_rgba_unmultiplied(46, 160, 67, 30) } else { Color32::TRANSPARENT }, stroke, egui::StrokeKind::Inside);
                    ui.painter().text(rect.center() - egui::vec2(0.0, 24.0), egui::Align2::CENTER_CENTER, "📂", egui::FontId::proportional(54.0), ui.visuals().text_color());
                    ui.painter().text(rect.center() + egui::vec2(0.0, 50.0), egui::Align2::CENTER_CENTER, lang.pick("게임 폴더를 여기로 끌어다 놓으세요", "Drag the game folder here"), egui::FontId::proportional(26.0), ui.visuals().text_color());
                    ui.add_space(20.0);
                    if big_button(ui, lang.pick("폴더 고르기", "Choose folder"), GREEN).clicked() || response.clicked() {
                        return Action::Pick;
                    }
                    ui.add_space(16.0);
                    ui.label(RichText::new(lang.pick("RPG Maker XP와 VX Ace 게임을 새 Lunetile 게임으로 바꿔요. 원래 게임은 절대 바꾸지 않아요.", "Turns an RPG Maker XP or VX Ace game into a new Lunetile game. The original game is never changed.")).weak());
                    Action::None
                })
                .inner
            }
            Screen::Busy(ko, en) => {
                ui.vertical_centered(|ui| {
                    ui.add_space(80.0);
                    ui.add(egui::Spinner::new().size(64.0));
                    ui.add_space(20.0);
                    ui.label(RichText::new(lang.pick(ko, en)).size(24.0));
                });
                Action::None
            }
            Screen::NeedIni(source, choices) => {
                ui.heading(lang.pick("게임 이름이 제대로 보이는 쪽을 눌러 주세요", "Press the one where the game name looks right"));
                ui.add_space(10.0);
                for (encoding, title) in choices {
                    let text = format!("{}\n{}", encoding_label(*encoding, lang), if title.is_empty() { "—" } else { title });
                    if ui.add_sized([520.0, 70.0], egui::Button::new(RichText::new(text).size(21.0))).clicked() {
                        return Action::Inspect(source.clone(), Some(*encoding));
                    }
                }
                Action::None
            }
            Screen::Checked(source, checked) => self.checked_ui(ui, source.clone(), checked),
            Screen::Done { engine, project, ini, fresh, state } => self.done_ui(ui, *engine, project.clone(), *ini, *fresh, state),
            Screen::Failed(error) => {
                light(ui, RED, lang.pick("멈췄어요", "Stopped"));
                ui.label(RichText::new(friendly(error, lang)).size(21.0));
                ui.add_space(8.0);
                details(ui, lang, &error.message);
                ui.add_space(12.0);
                if ui.button(lang.pick("돌아가기", "Go back")).clicked() {
                    return Action::Home;
                }
                Action::None
            }
        }
    }

    fn checked_ui(&mut self, ui: &mut egui::Ui, source: PathBuf, checked: &Checked) -> Action {
        let lang = self.lang;
        let name = source.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
        ui.label(RichText::new(&name).size(26.0).strong());
        let totals = checked.report["findings"].as_array().map(|rows| (rows.iter().filter(|row| row["level"] == "error").count(), rows.iter().filter(|row| row["level"] == "warning").count())).unwrap_or((0, 0));
        let custom = checked.report["counts"]["custom"].as_u64().unwrap_or(0);
        let ready = match &checked.verdict {
            Verdict::Rejected(reason) => {
                light(ui, RED, lang.pick("이대로는 바꿀 수 없어요", "This game cannot be converted as it is"));
                let error = Error::new(lunetile_core::error::Code::Unreviewed, reason.clone());
                ui.label(friendly(&error, lang));
                details(ui, lang, reason);
                false
            }
            Verdict::BrokenScripts(count) => {
                light(ui, RED, lang.pick("직접 넣은 스크립트를 먼저 고쳐야 해요", "Fix your own scripts first"));
                ui.label(format!("{count}{}", lang.pick("곳의 문법 때문에 새 엔진이 스크립트를 읽지 못해요. 아래 위치를 RPG Maker에서 고쳐 주세요.", " places keep the new engine from reading the scripts. Fix the places listed below in RPG Maker.")));
                false
            }
            _ if checked.data_error.is_some() => {
                let error = checked.data_error.clone().unwrap();
                light(ui, RED, match error.code {
                    Code::Encoding => lang.pick("게임 글자를 읽을 수 없어요", "The game's text could not be read"),
                    Code::EventSyntax => lang.pick("이벤트 안의 Ruby 코드를 고쳐야 해요", "Ruby code inside events needs fixes"),
                    _ => lang.pick("게임 데이터를 읽을 수 없어요", "The game's data could not be read"),
                });
                ui.label(friendly(&error, lang));
                details(ui, lang, &error.message);
                false
            }
            Verdict::CustomScripts if totals.0 > 0 => {
                light(ui, YELLOW, lang.pick("직접 넣은 스크립트에 고칠 곳이 있어요", "Your own scripts need fixes"));
                ui.label(format!("{} {}", totals.0, lang.pick("곳은 고쳐야 게임이 제대로 돌아가요. 그래도 바꿔 볼 수는 있어요.", "places must be fixed for the game to run correctly. You can still try converting.")));
                true
            }
            Verdict::CustomScripts => {
                light(ui, YELLOW, lang.pick("바꿀 수 있어요 (직접 넣은 스크립트 있음)", "Ready (with your own scripts)"));
                ui.label(format!("{custom}{}", lang.pick("개의 직접 넣은 스크립트는 그대로 옮겨요.", " scripts you added are copied unchanged.")));
                true
            }
            Verdict::Ready => {
                light(ui, GREEN, lang.pick("바꿀 준비가 됐어요!", "Ready to convert!"));
                true
            }
        };
        if totals.0 + totals.1 > 0 {
            egui::CollapsingHeader::new(lang.pick("검사 결과 자세히 보기", "Show check results")).show(ui, |ui| {
                let mut text = String::new();
                for row in checked.report["findings"].as_array().into_iter().flatten() {
                    text.push_str(&format!("{}:{}: {} [{}] {}\n", row["file"].as_str().unwrap_or(""), row["line"], row["level"].as_str().unwrap_or(""), row["code"].as_str().unwrap_or(""), row["message"].as_str().unwrap_or("")));
                }
                copyable(ui, lang, &text);
            });
        }
        if !ready {
            return Action::None;
        }
        if checked.data.len() > 1 {
            ui.add_space(8.0);
            ui.label(RichText::new(lang.pick("글자가 제대로 보이는 쪽을 눌러 주세요", "Press the one where the text looks right")).size(22.0).strong());
            for (encoding, samples) in &checked.data {
                let selected = self.data_choice == Some(*encoding);
                let text = format!("{}{}\n{}", if selected { "✔ " } else { "" }, encoding_label(*encoding, lang), samples.join("  ·  "));
                if ui.add_sized([ui.available_width().min(640.0), 70.0], egui::Button::new(RichText::new(text).size(19.0)).selected(selected)).clicked() {
                    self.data_choice = Some(*encoding);
                }
            }
        }
        if let Some(places) = &checked.events {
            ui.add_space(8.0);
            ui.label(RichText::new(lang.pick("이벤트 안에 Ruby 코드가 있어요", "Events contain Ruby code")).size(22.0).strong());
            ui.label(lang.pick("바꾸는 동안에는 실행하지 않지만, 게임을 하면 실행돼요. 직접 만들었거나 믿을 수 있는 게임일 때만 옮기세요.", "It is not run during the conversion, but it runs while playing. Keep it only if you made this game or trust it."));
            egui::CollapsingHeader::new(lang.pick("코드가 있는 곳 보기", "Show where the code is")).id_salt("event-places").show(ui, |ui| copyable(ui, lang, places));
            ui.checkbox(&mut self.keep_events, lang.pick("확인했어요. 이벤트 코드를 그대로 옮길게요", "I checked. Keep the event code"));
        }
        let custom_scripts = checked.verdict == Verdict::CustomScripts;
        ui.add_space(8.0);
        egui::CollapsingHeader::new(lang.pick("고급 설정", "Advanced")).default_open(self.advanced).show(ui, |ui| {
            ui.checkbox(&mut self.widescreen, lang.pick("와이드 화면 (1280×720)", "Widescreen (1280×720)"));
            ui.checkbox(&mut self.high_refresh, lang.pick("120Hz 부드러운 움직임 (저장 파일 형식이 바뀌어요)", "120 Hz smooth motion (changes the save format)"));
        });
        if (custom_scripts || checked.events.is_some()) && (self.widescreen || self.high_refresh) {
            ui.label(RichText::new(lang.pick("직접 넣은 코드의 화면 위치와 시간은 자동으로 맞출 수 없어요. 메뉴가 어긋나거나 움직임이 빨라지면 두 설정을 끄고 다시 바꿔 주세요.", "Screen positions and timing in your own code cannot be adapted. If menus look misplaced or things move too fast, convert again with both options off.")).color(YELLOW));
        }
        ui.add_space(12.0);
        let can_convert = (checked.data.len() <= 1 || self.data_choice.is_some()) && (checked.events.is_none() || self.keep_events);
        let mut action = Action::None;
        ui.vertical_centered(|ui| {
            ui.add_enabled_ui(can_convert, |ui| {
                if big_button(ui, lang.pick("바꾸기", "Convert"), GREEN).clicked() {
                    action = Action::Convert(Convert {
                        engine: checked.engine,
                        source: source.clone(),
                        ini: checked.ini,
                        data: if checked.data_ascii { None } else { self.data_choice.or(checked.data.first().map(|(encoding, _)| *encoding)) },
                        features: Features { widescreen: self.widescreen, high_refresh: self.high_refresh, custom_scripts, event_scripts: checked.events.is_some() },
                    });
                }
            });
            ui.label(RichText::new(format!("{} {}", lang.pick("결과:", "Result:"), lunetile_core::project::path_text(&lunetile_core::migrate::default_output(&source)))).weak().small());
        });
        action
    }

    fn done_ui(&mut self, ui: &mut egui::Ui, engine: Engine, project: PathBuf, ini: Option<TextEncoding>, fresh: bool, state: &update::State) -> Action {
        let lang = self.lang;
        if fresh {
            light(ui, GREEN, lang.pick("다 바꿨어요!", "All done!"));
        } else {
            light(ui, GREEN, lang.pick("Lunetile 게임이에요", "This is a Lunetile game"));
        }
        ui.label(RichText::new(lunetile_core::project::path_text(&project)).weak());
        ui.add_space(12.0);
        let mut action = Action::None;
        let busy = self.busy();
        if *state != CURRENT {
            light(ui, YELLOW, if state.library_reset { lang.pick("RPG Maker가 게임 설정을 되돌렸어요", "RPG Maker reset the game settings") } else { lang.pick("새 Lunetile로 바꿀 수 있어요", "A different Lunetile version is available") });
            ui.label(if state.library_reset {
                lang.pick("편집기에서 저장하면 생기는 일이에요. 버튼을 누르면 다시 Lunetile로 실행돼요. 맵과 데이터는 그대로예요.", "This happens when the editor saves. Press the button to run on Lunetile again. Maps and data stay as they are.")
            } else {
                lang.pick("게임 안의 Lunetile 파일이 이 도구에 들어 있는 것과 달라요. 이전 파일은 migration 폴더에 보관해요.", "The game's Lunetile file differs from the one in this tool. The old file is kept in the migration folder.")
            });
            ui.add_enabled_ui(!busy, |ui| {
                if ui.button(if state.library_reset { lang.pick("설정 다시 맞추기", "Restore the settings") } else { lang.pick("Lunetile 바꾸기", "Replace Lunetile") }).clicked() {
                    action = Action::Update(project.clone(), ini);
                }
            });
            ui.add_space(12.0);
        }
        ui.vertical_centered(|ui| {
            if big_button(ui, lang.pick("▶ 게임 해 보기", "▶ Play the game"), GREEN).clicked() {
                if let Err(error) = shell::run_game(&project) {
                    self.note = Some((RED, error.to_string()));
                }
            }
            if big_button(ui, lang.pick("📂 폴더 열기", "📂 Open folder"), Color32::from_rgb(9, 105, 218)).clicked() {
                shell::open_folder(&project);
            }
            ui.add_enabled_ui(!busy && !state.library_reset, |ui| {
                if big_button(ui, lang.pick("🎁 친구에게 보낼 파일 만들기", "🎁 Make a file to share"), Color32::from_rgb(130, 80, 223)).clicked() {
                    action = Action::Package(project.clone(), ini);
                }
            });
        });
        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(lang.pick("작업 중이에요…", "Working…"));
            });
        }
        if let Some((color, text)) = &self.note {
            ui.label(RichText::new(text).color(*color));
        }
        if let Some((zip, report)) = &self.package {
            ui.add_space(8.0);
            light(ui, GREEN, lang.pick("바탕화면에 파일을 만들었어요", "The file is on your desktop"));
            ui.label(lunetile_core::project::path_text(zip));
            let assets = &report["assets"];
            let missing = assets["missing"].as_array().map_or(0, Vec::len);
            if missing > 0 {
                ui.label(RichText::new(format!("{missing}{}", lang.pick("개 그림·소리 파일을 찾지 못했어요. 친구 PC에서 게임이 멈출 수 있어요.", " pictures or sounds were not found. The game may stop on a friend's PC."))).color(RED));
            }
            if assets["rtp_only"].as_array().is_some_and(|rows| !rows.is_empty()) {
                ui.label(RichText::new(match lang {
                    Lang::Ko => format!("친구 PC에도 {} RTP가 설치되어 있어야 해요.", engine.traits().title),
                    Lang::En => format!("Your friend's PC also needs the {} RTP installed.", engine.traits().title),
                }).color(YELLOW));
            }
            if ui.button(lang.pick("파일 있는 곳 열기", "Show the file")).clicked() {
                shell::show_file(zip);
            }
            if missing > 0 {
                egui::CollapsingHeader::new(lang.pick("찾지 못한 파일 보기", "Show missing files")).show(ui, |ui| {
                    let text: String = assets["missing"].as_array().into_iter().flatten().map(|row| format!("{}/{} ({})\n", row["folder"].as_str().unwrap_or(""), row["name"].as_str().unwrap_or(""), row["first_use"].as_str().unwrap_or(""))).collect();
                    copyable(ui, lang, &text);
                });
            }
            let addable = work::addable(report);
            if !addable.is_empty() {
                egui::CollapsingHeader::new(format!("{} ({})", lang.pick("넣지 않은 파일 보기", "Show files left out"), addable.len())).show(ui, |ui| {
                    ui.label(lang.pick("게임 파일이 아닌 것 같아서 뺐어요. 설명서처럼 꼭 필요한 파일이 있으면 골라서 다시 만드세요.", "These do not look like game files. Pick the ones players need, such as a manual, and make the file again."));
                    egui::ScrollArea::vertical().id_salt("left-out").max_height(180.0).show(ui, |ui| {
                        for path in addable {
                            let mut chosen = self.include.contains(&path);
                            if ui.checkbox(&mut chosen, &path).changed() {
                                if chosen {
                                    self.include.insert(path);
                                } else {
                                    self.include.remove(&path);
                                }
                            }
                        }
                    });
                    ui.add_enabled_ui(!busy && !self.include.is_empty(), |ui| {
                        if ui.button(lang.pick("고른 파일도 넣어서 다시 만들기", "Make it again with the picked files")).clicked() {
                            action = Action::Package(project.clone(), ini);
                        }
                    });
                });
            }
        }
        ui.add_space(12.0);
        egui::CollapsingHeader::new(lang.pick("고급: 스크립트를 메모장 등으로 고치기", "Advanced: edit scripts in a text editor")).show(ui, |ui| {
            ui.label(lang.pick("스크립트를 Scripts 폴더에 .rb 파일로 꺼내요. 고친 뒤 넣기를 누르면 게임에 들어가요. RPG Maker는 닫아 두세요.", "Exports scripts as .rb files into the Scripts folder. After editing, press Import. Keep RPG Maker closed."));
            ui.add_enabled_ui(!busy, |ui| {
                ui.horizontal(|ui| {
                    if ui.button(lang.pick("스크립트 꺼내기", "Export scripts")).clicked() {
                        action = Action::Export(project.clone(), ini);
                    }
                    if ui.button(lang.pick("스크립트 넣기", "Import scripts")).clicked() {
                        action = Action::Import(project.clone(), ini);
                    }
                });
            });
        });
        action
    }
}

fn details(ui: &mut egui::Ui, lang: Lang, text: &str) {
    egui::CollapsingHeader::new(lang.pick("자세히 보기", "Details")).show(ui, |ui| copyable(ui, lang, text));
}

fn copyable(ui: &mut egui::Ui, lang: Lang, text: &str) {
    if ui.button(lang.pick("복사하기", "Copy")).clicked() {
        ui.ctx().copy_text(text.to_string());
    }
    ui.label(RichText::new(text).monospace().small());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::work::tests::{add_event_code, add_script_to, game_of};
    use egui::accesskit::{Role, Toggled};

    /// The window without a window: frames run in memory and clicks go where the accessibility tree says a widget is.
    struct Screenless {
        app: App,
        context: egui::Context,
    }

    struct Widget {
        label: String,
        role: Role,
        center: egui::Pos2,
        enabled: bool,
        checked: bool,
    }

    impl Screenless {
        fn open(folder: &Path) -> Screenless {
            let context = egui::Context::default();
            context.enable_accesskit();
            let app = App::new(&context, Some(folder.to_path_buf()));
            Screenless { app, context }
        }

        fn frame(&mut self, events: Vec<egui::Event>) -> Vec<Widget> {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(760.0, 2400.0))), events, ..Default::default() };
            let output = self.context.clone().run_ui(input, |ui| self.app.draw(ui));
            let nodes = output.platform_output.accesskit_update.expect("accessibility tree").nodes;
            nodes.iter().filter_map(|(_, node)| {
                let bounds = node.bounds()?;
                let label = node.label().or(node.value())?.to_string();
                let center = egui::pos2((bounds.x0 + bounds.x1) as f32 / 2.0, (bounds.y0 + bounds.y1) as f32 / 2.0);
                Some(Widget { label, role: node.role(), center, enabled: !node.is_disabled(), checked: node.toggled() == Some(Toggled::True) })
            }).collect()
        }

        /// Wait for the worker, then let the layout and opening animations settle.
        fn settle(&mut self) -> Vec<Widget> {
            let started = std::time::Instant::now();
            while self.app.busy() {
                assert!(started.elapsed().as_secs() < 120, "the worker did not finish");
                std::thread::sleep(std::time::Duration::from_millis(20));
                self.frame(vec![]);
            }
            for _ in 0..30 {
                self.frame(vec![]);
            }
            self.frame(vec![])
        }

        fn sees(&mut self, text: &str) -> bool {
            self.settle().iter().any(|widget| widget.label.contains(text))
        }

        fn widget(&mut self, role: Role, text: &str) -> Widget {
            let widgets = self.settle();
            let labels: Vec<_> = widgets.iter().map(|widget| widget.label.clone()).collect();
            widgets.into_iter().find(|widget| widget.role == role && widget.label.contains(text)).unwrap_or_else(|| panic!("no {role:?} {text} in {labels:#?}"))
        }

        fn click(&mut self, role: Role, text: &str) {
            let pos = self.widget(role, text).center;
            let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            self.frame(vec![egui::Event::PointerMoved(pos)]);
            self.frame(vec![button(true)]);
            self.frame(vec![button(false)]);
        }
    }

    #[test]
    fn both_engines_convert_and_recover_by_clicking() {
        for engine in Engine::ALL {
            let Some((_dir, root)) = game_of(engine) else { return };
            add_script_to(engine, &root, b"class Scene_Mine\n  def update\n    @blink = Graphics.frame_count / 40\n  end\nend\n");
            add_event_code(engine, &root, "$game_switches[1] = true");
            let mut window = Screenless::open(&root);
            assert!(window.sees("바꿀 수 있어요 (직접 넣은 스크립트 있음)"));

            // The place list opens on request, and nothing converts before the consent.
            assert!(!window.sees("common event 1 command 1 (Script)"));
            window.click(Role::Button, "코드가 있는 곳 보기");
            assert!(window.sees("common event 1 command 1 (Script)"));
            assert!(!window.widget(Role::Button, "바꾸기").enabled);
            window.click(Role::Button, "바꾸기");
            assert!(!window.app.busy());
            window.click(Role::CheckBox, "이벤트 코드를 그대로 옮길게요");
            assert!(window.widget(Role::CheckBox, "이벤트 코드를 그대로 옮길게요").checked && window.widget(Role::Button, "바꾸기").enabled);

            // Widescreen and 120 Hz are off at first and warn next to the user's own code.
            let warning = "직접 넣은 코드의 화면 위치와 시간은 자동으로 맞출 수 없어요";
            window.click(Role::Button, "고급 설정");
            assert!(!window.widget(Role::CheckBox, "와이드 화면").checked && !window.widget(Role::CheckBox, "120Hz").checked && !window.sees(warning));
            window.click(Role::CheckBox, "와이드 화면");
            window.click(Role::CheckBox, "120Hz");
            assert!(window.sees(warning));

            window.click(Role::Button, "바꾸기");
            assert!(window.sees("다 바꿨어요!") && window.sees("script-report.txt"));
            let Screen::Done { project: output, .. } = &window.app.screen else { panic!("expected a converted project") };
            let output = output.clone();
            let manifest: Value = serde_json::from_slice(&std::fs::read(output.join("migration/manifest.json")).unwrap()).unwrap();
            assert_eq!((&manifest["display"]["width"], &manifest["event_scripts"]), (&serde_json::json!(1280), &serde_json::json!(1)));

            // The editor resets the library when it saves; the tool offers to restore it.
            std::fs::copy(root.join("Game.ini"), output.join("Game.ini")).unwrap();
            let mut window = Screenless::open(&output);
            assert!(window.sees("RPG Maker가 게임 설정을 되돌렸어요") && !window.widget(Role::Button, "친구에게 보낼 파일 만들기").enabled);
            window.click(Role::Button, "설정 다시 맞추기");
            assert!(window.sees("최신 상태로 맞췄어요.") && !window.sees("RPG Maker가 게임 설정을 되돌렸어요"));
            assert!(window.widget(Role::Button, "친구에게 보낼 파일 만들기").enabled);

            window.click(Role::Button, "English");
            assert!(window.sees("This is a Lunetile game"));
            window.click(Role::Button, "Start over");
            assert!(matches!(window.app.screen, Screen::Start));
        }
    }
}
