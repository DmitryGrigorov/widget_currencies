//! Windows-специфика: трей, автозапуск, единственный экземпляр, курсор над окном, стекло.
use crate::i18n::t;
use std::sync::mpsc::{channel, Receiver};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/* ───────────────────────────── трей ───────────────────────────── */

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Settings,
    Refresh,
    Lock,
    Reset,
    Toggle,
    Autostart,
    Quit,
}

pub struct Tray {
    _icon: TrayIcon,
    settings: MenuItem,
    refresh: MenuItem,
    lock: CheckMenuItem,
    reset: MenuItem,
    toggle: MenuItem,
    autostart: CheckMenuItem,
    quit: MenuItem,
    pub rx: Receiver<TrayAction>,
    lang_en: Option<bool>,
}

pub fn icon_rgba(bytes: &[u8]) -> (Vec<u8>, u32, u32) {
    let img = image::load_from_memory(bytes).expect("icon").into_rgba8();
    let (w, h) = img.dimensions();
    (img.into_raw(), w, h)
}

impl Tray {
    /// Создаётся после старта цикла событий (в окне на главном потоке).
    pub fn new(ctx: egui::Context, locked: bool) -> Option<Self> {
        let settings = MenuItem::with_id("settings", t("Настройки…"), true, None);
        let refresh = MenuItem::with_id("refresh", t("Обновить котировки сейчас"), true, None);
        let lock = CheckMenuItem::with_id("lock", t("Заблокировать позицию"), true, locked, None);
        let reset = MenuItem::with_id("reset", t("Сбросить позицию"), true, None);
        let toggle = MenuItem::with_id("toggle", t("Показать / скрыть виджет"), true, None);
        let autostart = CheckMenuItem::with_id("autostart", t("Автозапуск с Windows"), true, autostart_enabled(), None);
        let quit = MenuItem::with_id("quit", t("Выход"), true, None);
        let menu = Menu::new();
        menu.append_items(&[
            &settings,
            &refresh,
            &PredefinedMenuItem::separator(),
            &lock,
            &reset,
            &toggle,
            &PredefinedMenuItem::separator(),
            &autostart,
            &PredefinedMenuItem::separator(),
            &quit,
        ])
        .ok()?;
        let (rgba, w, h) = icon_rgba(include_bytes!("../assets/tray.png"));
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip(t("Котировки — виджет"))
            .with_icon(tray_icon::Icon::from_rgba(rgba, w, h).ok()?)
            .build()
            .ok()?;

        // События трея приходят в обработчики на главном потоке — пересылаем в канал и будим UI.
        let (tx, rx) = channel();
        let tx_menu = std::sync::Mutex::new(tx.clone());
        let c1 = ctx.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            let a = match e.id().as_ref() {
                "settings" => TrayAction::Settings,
                "refresh" => TrayAction::Refresh,
                "lock" => TrayAction::Lock,
                "reset" => TrayAction::Reset,
                "toggle" => TrayAction::Toggle,
                "autostart" => TrayAction::Autostart,
                "quit" => TrayAction::Quit,
                _ => return,
            };
            let _ = tx_menu.lock().unwrap().send(a);
            c1.request_repaint();
        })));
        let tx_icon = std::sync::Mutex::new(tx);
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                let _ = tx_icon.lock().unwrap().send(TrayAction::Settings);
                ctx.request_repaint();
            }
        }));
        Some(Self { _icon: icon, settings, refresh, lock, reset, toggle, autostart, quit, rx, lang_en: None })
    }

    pub fn set_locked(&self, v: bool) {
        if self.lock.is_checked() != v {
            self.lock.set_checked(v);
        }
    }

    pub fn set_autostart(&self, v: bool) {
        self.autostart.set_checked(v);
    }

    /// Переводит подписи, если язык поменялся.
    pub fn set_lang(&mut self, en: bool) {
        if self.lang_en == Some(en) {
            return;
        }
        self.lang_en = Some(en);
        self.settings.set_text(t("Настройки…"));
        self.refresh.set_text(t("Обновить котировки сейчас"));
        self.lock.set_text(t("Заблокировать позицию"));
        self.reset.set_text(t("Сбросить позицию"));
        self.toggle.set_text(t("Показать / скрыть виджет"));
        self.autostart.set_text(t("Автозапуск с Windows"));
        self.quit.set_text(t("Выход"));
        let _ = self._icon.set_tooltip(Some(t("Котировки — виджет")));
    }
}

/* ───────────────────────────── автозапуск ───────────────────────────── */

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "QuotesWidget";

pub fn autostart_enabled() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    winreg::RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN_KEY)
        .and_then(|k| k.get_value::<String, _>(RUN_NAME))
        .is_ok()
}

/// Запись в HKCU\…\Run: старт тихо, сразу в трей (`--autostart`).
pub fn set_autostart(on: bool) -> Result<(), String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
    let key = winreg::RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE)
        .map_err(|e| e.to_string())?;
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        key.set_value(RUN_NAME, &format!("\"{}\" --autostart", exe.display())).map_err(|e| e.to_string())
    } else {
        match key.delete_value(RUN_NAME) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/* ───────────────────────────── единственный экземпляр ───────────────────────────── */

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

const MUTEX_NAME: &str = "Local\\QuotesWidget.SingleInstance";
const EVENT_NAME: &str = "Local\\QuotesWidget.ShowSettings";

/// true — мы первый экземпляр. Иначе просим первый открыть настройки и выходим.
pub fn claim_single_instance() -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::{CreateMutexW, OpenEventW, SetEvent, EVENT_MODIFY_STATE};
    unsafe {
        let name = wide(MUTEX_NAME);
        let _m = CreateMutexW(std::ptr::null(), 0, name.as_ptr()); // живёт до конца процесса
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return true;
        }
        let ev = OpenEventW(EVENT_MODIFY_STATE, 0, wide(EVENT_NAME).as_ptr());
        if !ev.is_null() {
            SetEvent(ev);
        }
        false
    }
}

/// Поток ждёт сигнала от повторного запуска и вызывает `on_signal`.
pub fn listen_second_instance(on_signal: impl Fn() + Send + 'static) {
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};
    let ev = unsafe { CreateEventW(std::ptr::null(), 0, 0, wide(EVENT_NAME).as_ptr()) } as usize;
    if ev == 0 {
        return;
    }
    std::thread::spawn(move || loop {
        unsafe { WaitForSingleObject(ev as _, INFINITE) };
        on_signal();
    });
}

/* ───────────────────────────── окно ───────────────────────────── */

/// Курсор над прямоугольником окна (для режима «Призрак», когда окно не получает мышь).
pub fn cursor_over(hwnd: isize) -> bool {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect};
    if hwnd == 0 {
        return false;
    }
    unsafe {
        let mut p = POINT { x: 0, y: 0 };
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetCursorPos(&mut p) != 0
            && GetWindowRect(hwnd as _, &mut r) != 0
            && p.x >= r.left
            && p.x < r.right
            && p.y >= r.top
            && p.y < r.bottom
    }
}

pub fn hwnd_of(h: &impl raw_window_handle::HasWindowHandle) -> isize {
    match h.window_handle().map(|w| w.as_raw()) {
        Ok(raw_window_handle::RawWindowHandle::Win32(w)) => w.hwnd.get(),
        _ => 0,
    }
}

/// Нативное стекло Windows под окном виджета.
pub fn set_glass(h: &impl raw_window_handle::HasWindowHandle, kind: &str, tint: [u8; 4], dark: bool) {
    let _ = window_vibrancy::clear_acrylic(h);
    let _ = window_vibrancy::clear_blur(h);
    let _ = window_vibrancy::clear_mica(h);
    let _ = match kind {
        "acrylic" => window_vibrancy::apply_acrylic(h, Some((tint[0], tint[1], tint[2], tint[3]))),
        "blur" => window_vibrancy::apply_blur(h, Some((tint[0], tint[1], tint[2], tint[3]))),
        "mica" => window_vibrancy::apply_mica(h, Some(dark)),
        _ => Ok(()),
    };
}

/// Открыть папку в Проводнике.
pub fn open_folder(path: &std::path::Path) {
    let _ = std::process::Command::new("explorer").arg(path).spawn();
}
