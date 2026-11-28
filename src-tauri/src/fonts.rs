//! Список установленных шрифтов Windows из реестра (системные + пользовательские).
use std::collections::BTreeSet;

#[tauri::command]
pub fn list_system_fonts() -> Vec<String> {
    let mut set = BTreeSet::new();
    #[cfg(windows)]
    {
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
        use winreg::RegKey;
        const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts";
        for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
            if let Ok(key) = RegKey::predef(root).open_subkey(KEY) {
                for (name, _) in key.enum_values().flatten() {
                    for family in clean(&name) {
                        set.insert(family);
                    }
                }
            }
        }
    }
    set.into_iter().collect()
}

/// "Segoe UI Bold Italic (TrueType)" -> "Segoe UI"; "Cambria & Cambria Math (TrueType)" -> 2 семейства.
#[cfg_attr(not(windows), allow(dead_code))]
fn clean(raw: &str) -> Vec<String> {
    let base = raw.split(" (").next().unwrap_or(raw);
    const STYLES: &[&str] = &[
        " Bold", " Italic", " Oblique", " Light", " Semibold", " SemiBold", " Black",
        " Regular", " Medium", " Thin", " ExtraLight", " ExtraBold", " Semilight",
        " Condensed", " Demibold", " Heavy",
    ];
    base.split(" & ")
        .map(|part| {
            let mut s = part.trim().to_string();
            loop {
                let before = s.len();
                for st in STYLES {
                    if let Some(stripped) = s.strip_suffix(st) {
                        s = stripped.to_string();
                    }
                }
                if s.len() == before {
                    break;
                }
            }
            s
        })
        .filter(|s| !s.is_empty() && !s.starts_with('@'))
        .collect()
}
