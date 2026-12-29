#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod engine;
mod fonts;
mod i18n;
mod keys;
mod osd;
mod single_instance;
mod theme;
mod tray;

use app::YumeKeyApp;

fn load_window_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/icon.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result<()> {
    let Some(_instance_guard) = single_instance::acquire_or_activate() else {
        return Ok(());
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("YumeKey")
        .with_decorations(false)
        .with_inner_size([1180.0, 790.0])
        .with_min_inner_size([780.0, 520.0]);

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "YumeKey",
        options,
        Box::new(|cc| Ok(Box::new(YumeKeyApp::new(cc)))),
    )
}
