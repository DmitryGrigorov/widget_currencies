use serde_json::Value;
use tauri::{AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt;

use crate::{config, AppState};

fn settings_title(cfg: &Value) -> &'static str {
    match config::get_str(cfg, "/display/language") {
        Some("en") => "Quotes widget settings",
        _ => "Настройки виджета котировок",
    }
}

/// Применяет к окну виджета параметры из конфига: click-through, уровень окна, чекбоксы трея.
pub fn apply(app: &AppHandle, cfg: &Value) {
    let locked = config::get_bool(cfg, "/window/locked").unwrap_or(false);
    let level = config::get_str(cfg, "/window/level").unwrap_or("top");

    if let Some(w) = app.get_webview_window("widget") {
        // Заблокирован => клики проходят сквозь окно на рабочий стол.
        let _ = w.set_ignore_cursor_events(locked);
        match level {
            "desktop" => {
                let _ = w.set_always_on_top(false);
                let _ = w.set_always_on_bottom(true);
            }
            "normal" => {
                let _ = w.set_always_on_bottom(false);
                let _ = w.set_always_on_top(false);
            }
            _ => {
                let _ = w.set_always_on_bottom(false);
                let _ = w.set_always_on_top(true);
            }
        }
    }

    let lang = config::get_str(cfg, "/display/language").unwrap_or("ru");
    if let Some(s) = app.get_webview_window("settings") {
        let _ = s.set_title(settings_title(cfg));
    }
    if let Some(t) = app.state::<AppState>().tray.lock().unwrap().as_mut() {
        let _ = t.lock.set_checked(locked);
        t.set_lang(app, lang);
    }
}

pub fn show_settings(app: &AppHandle) -> Result<(), String> {
    if let Some(w) = app.get_webview_window("settings") {
        let _ = w.unminimize();
        w.show().map_err(|e| e.to_string())?;
        return w.set_focus().map_err(|e| e.to_string());
    }
    WebviewWindowBuilder::new(app, "settings", WebviewUrl::App("index.html".into()))
        .title(settings_title(&app.state::<AppState>().config.lock().unwrap()))
        .inner_size(1180.0, 780.0)
        .min_inner_size(760.0, 540.0)
        .center()
        // Встроенный в Tauri drag&drop файлов мешает HTML-перетаскиванию в списке тикеров.
        .disable_drag_drop_handler()
        .build()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// async: создание окна из синхронной команды на Windows может привести к дедлоку.
#[tauri::command]
pub async fn open_settings(app: AppHandle) -> Result<(), String> {
    show_settings(&app)
}

pub fn toggle_widget(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("widget") {
        if w.is_visible().unwrap_or(true) {
            let _ = w.hide();
        } else {
            let _ = w.show();
        }
    }
}

/// Возвращает виджет в правый верхний угол основного монитора.
#[tauri::command]
pub fn reset_position(app: AppHandle) -> Result<(), String> {
    let w = app
        .get_webview_window("widget")
        .ok_or("widget window not found")?;
    let monitor = w
        .primary_monitor()
        .map_err(|e| e.to_string())?
        .or(w.current_monitor().map_err(|e| e.to_string())?)
        .ok_or("no monitor")?;
    let scale = monitor.scale_factor();
    let margin = (24.0 * scale) as i32;
    let size = w.outer_size().map_err(|e| e.to_string())?;
    let x = monitor.position().x + monitor.size().width as i32 - size.width as i32 - margin;
    let y = monitor.position().y + margin;
    w.set_position(PhysicalPosition::new(x, y))
        .map_err(|e| e.to_string())?;
    w.show().map_err(|e| e.to_string())
}

/// Системное «стекло» Windows под прозрачным окном (DWM): none | acrylic | blur | mica.
/// CSS backdrop-filter в прозрачном окне не видит обои, поэтому размытие рабочего стола
/// делается нативно через window-vibrancy.
#[tauri::command]
pub fn set_glass(
    app: AppHandle,
    kind: String,
    r: u8,
    g: u8,
    b: u8,
    a: u8,
    dark: bool,
) -> Result<(), String> {
    let w = app
        .get_webview_window("widget")
        .ok_or("widget window not found")?;
    let key = format!("{kind}:{r}:{g}:{b}:{a}:{dark}");
    let state = app.state::<AppState>();
    let mut applied = state.applied_glass.lock().unwrap();
    if *applied == key {
        return Ok(());
    }

    #[cfg(windows)]
    {
        use window_vibrancy::*;
        let _ = clear_acrylic(&w);
        let _ = clear_blur(&w);
        let _ = clear_mica(&w);
        let res = match kind.as_str() {
            "acrylic" => apply_acrylic(&w, Some((r, g, b, a))),
            "blur" => apply_blur(&w, Some((r, g, b, a))),
            "mica" => apply_mica(&w, Some(dark)),
            _ => Ok(()),
        };
        *applied = key;
        res.map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = (w, r, g, b, a, dark);
        *applied = key;
        Ok(())
    }
}

/// Для «режима призрака»: находится ли курсор над виджетом. Работает и при click-through,
/// когда webview вообще не получает событий мыши.
#[tauri::command]
pub fn cursor_over_widget(app: AppHandle) -> Result<bool, String> {
    let w = app
        .get_webview_window("widget")
        .ok_or("widget window not found")?;
    let c = w.cursor_position().map_err(|e| e.to_string())?;
    let p = w.outer_position().map_err(|e| e.to_string())?;
    let s = w.outer_size().map_err(|e| e.to_string())?;
    Ok(c.x >= p.x as f64
        && c.x < (p.x + s.width as i32) as f64
        && c.y >= p.y as f64
        && c.y < (p.y + s.height as i32) as f64)
}

#[tauri::command]
pub fn get_autostart(app: AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

/// Автозапуск через tauri-plugin-autostart: на Windows это запись в
/// HKCU\Software\Microsoft\Windows\CurrentVersion\Run с аргументом --autostart.
#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let al = app.autolaunch();
    let res = if enabled { al.enable() } else { al.disable() };
    res.map_err(|e| e.to_string())?;
    let now = al.is_enabled().unwrap_or(enabled);
    if let Some(t) = app.state::<AppState>().tray.lock().unwrap().as_ref() {
        let _ = t.autostart.set_checked(now);
    }
    Ok(now)
}
