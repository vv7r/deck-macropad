//! Interface language (French / English), switchable at run time.
//!
//! Every visible text is written in both languages where it is used:
//! `tr!("Touches", "Keys")` gives a `&'static str`, `trf!("Touche {n}", "Key {n}")` a `String`.
//!
//! Langue de l'interface (français / anglais), modifiable à chaud.
//!
//! Chaque texte visible est écrit dans les deux langues là où il est utilisé :
//! `tr!("Touches", "Keys")` renvoie un `&'static str`, `trf!("Touche {n}", "Key {n}")` une `String`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    Fr,
    En,
}

/// Language used from now on (all threads: window, engine, overlay, tray), also for the labels
/// coming from `deck-core`.
///
/// Langue utilisée désormais (tous les fils : fenêtre, moteur, bandeau, icône de notification),
/// y compris pour les libellés fournis par `deck-core`.
pub fn set(lang: Lang) {
    deck_core::lang::set_english(lang == Lang::En);
}

pub fn is_en() -> bool {
    deck_core::lang::is_en()
}

/// Language of the OS interface: French gives French, anything else English.
///
/// Langue de l'interface du système : français si le système est en français, anglais sinon.
pub fn system() -> Lang {
    if deck_core::lang::system_is_french() { Lang::Fr } else { Lang::En }
}

/// `s` with its first letter in upper case ("top knob" → "Top knob").
///
/// `s` avec sa première lettre en majuscule (« du haut » → « Du haut »).
pub fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// Language to use for a setting (`None` = follow Windows).
///
/// Langue à utiliser pour un réglage (`None` = suivre celle du système).
pub fn resolve(choice: Option<Lang>) -> Lang {
    choice.unwrap_or_else(system)
}

/// `tr!("français", "english")` → the text in the current language.
///
/// `tr!("français", "english")` → le texte dans la langue actuelle.
#[macro_export]
macro_rules! tr {
    ($fr:expr, $en:expr $(,)?) => {
        if $crate::i18n::is_en() { $en } else { $fr }
    };
}

/// `trf!("format fr {x}", "format en {x}", args…)` → a formatted `String` in the current language.
///
/// `trf!("format fr {x}", "format en {x}", args…)` → une `String` formatée dans la langue actuelle.
#[macro_export]
macro_rules! trf {
    ($fr:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::is_en() { format!($en $(, $arg)*) } else { format!($fr $(, $arg)*) }
    };
}

#[cfg(test)]
mod tests {
    #[test]
    fn switches_language() {
        let n = 3;
        super::set(super::Lang::En);
        assert_eq!(tr!("Touches", "Keys"), "Keys");
        assert_eq!(trf!("Touche {n}", "Key {n}"), "Key 3");
        super::set(super::Lang::Fr);
        assert_eq!(tr!("Touches", "Keys"), "Touches");
        assert_eq!(trf!("Touche {}", "Key {}", n), "Touche 3");
    }
}
