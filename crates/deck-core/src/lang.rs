//! Interface language (French / English) shared by the app, the debug tool and this crate's labels.
//!
//! `tr!("Touches", "Keys")` gives a `&'static str`, `trf!("Touche {n}", "Key {n}")` a `String`.
//!
//! Langue de l'interface (français / anglais) partagée par l'appli, l'outil de diagnostic et les
//! libellés de cette bibliothèque.
//!
//! `tr!("Touches", "Keys")` renvoie un `&'static str`, `trf!("Touche {n}", "Key {n}")` une `String`.

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// Use English (`true`) or French (`false`) from now on, in every thread.
///
/// Utilise l'anglais (`true`) ou le français (`false`) désormais, dans tous les fils.
pub fn set_english(en: bool) {
    ENGLISH.store(en, Ordering::Relaxed);
}

pub fn is_en() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// Whether the OS interface is in French (any other language counts as English).
///
/// Indique si l'interface du système est en français (toute autre langue compte comme l'anglais).
pub fn system_is_french() -> bool {
    #[cfg(windows)]
    {
        // Primary language id 0x0C = French (any country) / Identifiant de langue primaire 0x0C = français (tous pays).
        let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        id & 0x3FF == 0x0C
    }
    #[cfg(not(windows))]
    {
        for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(val) = std::env::var(var) {
                let v = val.trim().to_ascii_lowercase();
                if !v.is_empty() && v != "c" && v != "posix" {
                    return v.starts_with("fr");
                }
            }
        }
        false
    }
}

/// `tr!("français", "english")` → the text in the current language.
///
/// `tr!("français", "english")` → le texte dans la langue actuelle.
#[macro_export]
macro_rules! tr {
    ($fr:expr, $en:expr $(,)?) => {
        if $crate::lang::is_en() { $en } else { $fr }
    };
}

/// `trf!("format fr {x}", "format en {x}", args…)` → a formatted `String` in the current language.
///
/// `trf!("format fr {x}", "format en {x}", args…)` → une `String` formatée dans la langue actuelle.
#[macro_export]
macro_rules! trf {
    ($fr:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::lang::is_en() { format!($en $(, $arg)*) } else { format!($fr $(, $arg)*) }
    };
}
