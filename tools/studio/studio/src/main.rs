//! Lunetile 도구: one window that converts, plays and packages RPG Maker XP and VX Ace games.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod messages;
mod shell;
mod work;

fn main() -> eframe::Result {
    let initial = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_title("Lunetile 도구").with_inner_size([760.0, 640.0]).with_min_inner_size([560.0, 480.0]).with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native("Lunetile 도구", options, Box::new(|creation| Ok(Box::new(app::App::new(&creation.egui_ctx, initial)))))
}
