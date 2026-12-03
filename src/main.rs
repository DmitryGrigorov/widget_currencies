//! Quotes Widget — нативный виджет котировок для Windows на Rust + egui.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod chart;
mod config;
mod data;
mod expanded;
mod fonts;
mod format;
mod i18n;
mod platform;
mod settings;
mod theme;
mod view;

fn main() -> eframe::Result {
    // Повторный запуск открывает настройки уже работающего виджета.
    if !platform::claim_single_instance() {
        return Ok(());
    }
    let cfg = config::load();
    let (rgba, width, height) = platform::icon_rgba(include_bytes!("../assets/icon.png"));
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Widget Currencies")
        .with_app_id("QuotesWidget")
        .with_transparent(true)
        .with_decorations(false)
        .with_taskbar(false)
        .with_resizable(false)
        .with_inner_size([320.0, 200.0])
        .with_icon(egui::IconData { rgba, width, height });
    viewport = match cfg.window.level.as_str() {
        "desktop" => viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom),
        "normal" => viewport,
        _ => viewport.with_always_on_top(),
    };
    if let (Some(x), Some(y)) = (cfg.window.x, cfg.window.y) {
        viewport = viewport.with_position([x, y]);
    }
    // --settings [вкладка 0..3] — сразу открыть окно настроек
    let args: Vec<String> = std::env::args().collect();
    let settings_tab = args.iter().position(|a| a == "--settings").map(|i| args.get(i + 1).and_then(|n| n.parse().ok()).unwrap_or(0));
    let options = eframe::NativeOptions { viewport, renderer: eframe::Renderer::Glow, ..Default::default() };
    eframe::run_native("Widget Currencies", options, Box::new(|cc| Ok(Box::new(app::App::new(cc, settings_tab)))))
}
