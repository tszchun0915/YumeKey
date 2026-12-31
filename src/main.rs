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

    let loaded_settings = std::fs::read_to_string(config::settings_path())
        .ok()
        .and_then(|s| serde_json::from_str::<config::AppSettings>(&s).ok());
    let saved_zoom = loaded_settings.as_ref().map(|s| s.ui_zoom).unwrap_or(1.10);
    let saved_text_scale = loaded_settings
        .as_ref()
        .map(|s| s.text_scale)
        .unwrap_or(1.0);
    let init_sz = app::optimal_inner_size(saved_zoom, saved_text_scale);
    let init_w = init_sz.x;
    let init_h = init_sz.y;

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("YumeKey")
        .with_decorations(false)
        .with_inner_size([init_w, init_h])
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
