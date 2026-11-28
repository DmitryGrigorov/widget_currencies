mod config;
mod fonts;
mod net;
mod tray;
mod window;

use std::sync::Mutex;
use tauri::{Manager, RunEvent, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_window_state::StateFlags;

/// Общее состояние приложения на стороне Rust.
pub struct AppState {
    /// Текущий config.json (источник истины для окна, трея и всех webview).
    pub config: Mutex<serde_json::Value>,
    pub config_path: std::path::PathBuf,
    /// Ссылки на пункты-чекбоксы трея, чтобы синхронизировать их состояние.
    pub tray: Mutex<Option<tray::TrayHandles>>,
    /// Последний применённый эффект стекла — чтобы не дёргать DWM без нужды.
    pub applied_glass: Mutex<String>,
}

pub fn run() {
    tauri::Builder::default()
        // single-instance должен регистрироваться первым: повторный запуск .exe
        // не создаёт второй виджет, а открывает окно настроек.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let _ = window::show_settings(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::POSITION)
                .with_denylist(&["settings"])
                .build(),
        )
        .setup(|app| {
            let dir = app.path().app_config_dir()?;
            std::fs::create_dir_all(&dir)?;
            let config_path = dir.join("config.json");
            let cfg = config::load(&config_path);

            app.manage(AppState {
                config: Mutex::new(cfg.clone()),
                config_path,
                tray: Mutex::new(None),
                applied_glass: Mutex::new(String::new()),
            });

            tray::create(app.handle())?;
            window::apply(app.handle(), &cfg);
            Ok(())
        })
        .on_window_event(|win, event| {
            // Alt+F4 на виджете не завершает приложение, а прячет его (вернуть — из трея).
            if win.label() == "widget" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = win.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            config::get_config,
            config::save_config,
            config::get_config_path,
            config::read_text_file,
            config::write_text_file,
            net::http_get,
            fonts::list_system_fonts,
            window::open_settings,
            window::reset_position,
            window::set_glass,
            window::cursor_over_widget,
            window::get_autostart,
            window::set_autostart,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app, event| {
            // Закрытие окна настроек не должно завершать приложение — живём в трее.
            if let RunEvent::ExitRequested { api, code, .. } = event {
                if code.is_none() {
                    api.prevent_exit();
                }
            }
        });
}
