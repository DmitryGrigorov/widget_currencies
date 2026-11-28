use serde_json::{json, Value};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_autostart::ManagerExt;

use crate::{config, window, AppState};

pub struct TrayHandles {
    pub settings: MenuItem<Wry>,
    pub refresh: MenuItem<Wry>,
    pub lock: CheckMenuItem<Wry>,
    pub reset: MenuItem<Wry>,
    pub toggle: MenuItem<Wry>,
    pub autostart: CheckMenuItem<Wry>,
    pub quit: MenuItem<Wry>,
    pub lang: String,
}

/// Подписи меню трея: [настройки, обновить, блокировка, сброс, показать, автозапуск, выход, подсказка].
pub fn labels(lang: &str) -> [&'static str; 8] {
    if lang == "en" {
        [
            "Settings…",
            "Refresh quotes now",
            "Lock position",
            "Reset position",
            "Show / hide widget",
            "Start with Windows",
            "Exit",
            "Quotes widget",
        ]
    } else {
        [
            "Настройки…",
            "Обновить котировки сейчас",
            "Заблокировать позицию",
            "Сбросить позицию",
            "Показать / скрыть виджет",
            "Автозапуск с Windows",
            "Выход",
            "Котировки — виджет",
        ]
    }
}

impl TrayHandles {
    /// Меняет язык подписей, если он изменился.
    pub fn set_lang(&mut self, app: &AppHandle, lang: &str) {
        if self.lang == lang {
            return;
        }
        let l = labels(lang);
        let _ = self.settings.set_text(l[0]);
        let _ = self.refresh.set_text(l[1]);
        let _ = self.lock.set_text(l[2]);
        let _ = self.reset.set_text(l[3]);
        let _ = self.toggle.set_text(l[4]);
        let _ = self.autostart.set_text(l[5]);
        let _ = self.quit.set_text(l[6]);
        if let Some(t) = app.tray_by_id("main") {
            let _ = t.set_tooltip(Some(l[7]));
        }
        self.lang = lang.to_string();
    }
}

fn section<'a>(v: &'a mut Value, key: &str) -> &'a mut Value {
    if !v[key].is_object() {
        v[key] = json!({});
    }
    &mut v[key]
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let cfg = app.state::<AppState>().config.lock().unwrap().clone();
    let locked = config::get_bool(&cfg, "/window/locked").unwrap_or(false);
    let auto = app.autolaunch().is_enabled().unwrap_or(false);
    let lang = config::get_str(&cfg, "/display/language").unwrap_or("ru").to_string();
    let l = labels(&lang);

    let settings = MenuItem::with_id(app, "settings", l[0], true, None::<&str>)?;
    let refresh = MenuItem::with_id(app, "refresh", l[1], true, None::<&str>)?;
    let lock = CheckMenuItem::with_id(app, "lock", l[2], true, locked, None::<&str>)?;
    let reset = MenuItem::with_id(app, "reset", l[3], true, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle", l[4], true, None::<&str>)?;
    let autostart =
        CheckMenuItem::with_id(app, "autostart", l[5], true, auto, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", l[6], true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &settings,
            &refresh,
            &PredefinedMenuItem::separator(app)?,
            &lock,
            &reset,
            &toggle,
            &PredefinedMenuItem::separator(app)?,
            &autostart,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().cloned().expect("app icon"))
        .tooltip(l[7])
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "settings" => {
                let _ = window::show_settings(app);
            }
            "refresh" => {
                let _ = app.emit("refresh-quotes", ());
            }
            "lock" => {
                let _ = config::update(app, |c| {
                    let cur = config::get_bool(c, "/window/locked").unwrap_or(false);
                    section(c, "window")["locked"] = json!(!cur);
                });
            }
            "reset" => {
                let _ = window::reset_position(app.clone());
            }
            "toggle" => window::toggle_widget(app),
            "autostart" => {
                let enabled = app.autolaunch().is_enabled().unwrap_or(false);
                let _ = window::set_autostart(app.clone(), !enabled);
                let _ = app.emit("autostart-changed", !enabled);
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = window::show_settings(tray.app_handle());
            }
        })
        .build(app)?;

    *app.state::<AppState>().tray.lock().unwrap() = Some(TrayHandles { settings, refresh, lock, reset, toggle, autostart, quit, lang });
    Ok(())
}
