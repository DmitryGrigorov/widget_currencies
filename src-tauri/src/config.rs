use serde_json::Value;
use std::path::Path;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{window, AppState};

pub fn load(path: &Path) -> Value {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null)
}

fn persist(path: &Path, cfg: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    // Пишем во временный файл и переименовываем — config.json не побьётся при сбое.
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Сохраняет конфиг, рассылает его всем окнам (Live Preview) и применяет к окну/трею.
/// `source` — кто сохранил (метка окна или "tray"): окно-источник игнорирует своё же эхо,
/// иначе при быстром движении ползунка старое значение «откатывало» превью назад.
pub fn commit(app: &AppHandle, cfg: Value, source: &str) -> Result<(), String> {
    let state = app.state::<AppState>();
    persist(&state.config_path, &cfg)?;
    *state.config.lock().unwrap() = cfg.clone();
    window::apply(app, &cfg);
    app.emit("config-changed", serde_json::json!({ "source": source, "config": cfg }))
        .map_err(|e| e.to_string())
}

/// Точечное изменение конфига из Rust (например, переключатель блокировки в трее).
pub fn update(app: &AppHandle, f: impl FnOnce(&mut Value)) -> Result<(), String> {
    let mut cfg = app.state::<AppState>().config.lock().unwrap().clone();
    if !cfg.is_object() {
        cfg = serde_json::json!({});
    }
    f(&mut cfg);
    commit(app, cfg, "tray")
}

pub fn get_bool(cfg: &Value, ptr: &str) -> Option<bool> {
    cfg.pointer(ptr).and_then(Value::as_bool)
}

pub fn get_str<'a>(cfg: &'a Value, ptr: &str) -> Option<&'a str> {
    cfg.pointer(ptr).and_then(Value::as_str)
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> Value {
    state.config.lock().unwrap().clone()
}

#[tauri::command]
pub fn save_config(app: AppHandle, window: tauri::WebviewWindow, config: Value) -> Result<(), String> {
    commit(&app, config, window.label())
}

#[tauri::command]
pub fn get_config_path(state: State<'_, AppState>) -> String {
    state.config_path.display().to_string()
}

/// Для импорта/экспорта: путь выбирает пользователь в системном диалоге.
#[tauri::command]
pub fn read_text_file(path: String) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn write_text_file(path: String, contents: String) -> Result<(), String> {
    std::fs::write(path, contents).map_err(|e| e.to_string())
}
