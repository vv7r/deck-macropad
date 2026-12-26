//! Keyboard shortcuts: storage, display and injection:
//! - **Windows**: Win32 `SendInput`
//! - **Linux**: `xdotool` (X11/XWayland) or `wtype` (Wayland)
//! - **macOS**: CoreGraphics `CGEventCreateKeyboardEvent` / `CGEventPost`
//!
//! Raccourcis clavier : stockage, affichage et injection :
//! - **Windows** : Win32 `SendInput`
//! - **Linux** : `xdotool` (X11/XWayland) ou `wtype` (Wayland)
//! - **macOS** : CoreGraphics `CGEventCreateKeyboardEvent` / `CGEventPost`

use std::fmt;

use deck_core::mapping::vk;
use deck_core::protocol::modifiers;
use serde::{Deserialize, Serialize};

/// One chord: modifier bits (`deck_core::protocol::modifiers`) + a virtual-key code.
///
/// Une combinaison : bits de modificateurs (`deck_core::protocol::modifiers`) + code de touche virtuelle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Shortcut {
    pub mods: u8,
    pub vk: u16,
}

impl Shortcut {
    /// Not recorded yet.
    ///
    /// Pas encore enregistré.
    pub const NONE: Shortcut = Shortcut { mods: 0, vk: 0 };

    pub fn is_set(&self) -> bool {
        self.vk != 0
    }

    /// Build from an egui key event (used while the settings window has focus).
    ///
    /// Construit un raccourci à partir d'un événement clavier egui (utilisé quand la fenêtre de réglages a le focus).
    pub fn from_egui(key: eframe::egui::Key, m: eframe::egui::Modifiers) -> Option<Self> {
        let vk = egui_key_to_vk(key)?;
        let mut mods = 0;
        if m.ctrl {
            mods |= modifiers::CTRL;
        }
        if m.shift {
            mods |= modifiers::SHIFT;
        }
        if m.alt {
            mods |= modifiers::ALT;
        }
        #[cfg(target_os = "macos")]
        if m.mac_cmd {
            mods |= modifiers::WIN;
        }
        Some(Shortcut { mods, vk })
    }

    /// Press and release the chord in the active window. `deck_mods`: the modifiers the deck itself holds
    /// during this press (codes of Deck 1.3.1 and 1.3.2, none with the present ones).
    ///
    /// Enfonce puis relâche la combinaison de touches dans la fenêtre active. `deck_mods` : les modificateurs
    /// que le deck maintient lui-même pendant cet appui (codes de Deck 1.3.1 et 1.3.2, aucun avec les actuels).
    pub fn send(&self, deck_mods: u8) -> anyhow::Result<()> {
        if !self.is_set() {
            return Ok(());
        }
        imp::send(self, deck_mods)
    }
}

/// Virtual-key code of an egui key.
///
/// Code de touche virtuelle d'une touche egui.
pub fn egui_key_to_vk(key: eframe::egui::Key) -> Option<u16> {
    use eframe::egui::Key as K;
    let name = key.name();
    if name.len() == 1 {
        let c = name.chars().next()?.to_ascii_uppercase();
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            return Some(c as u16);
        }
    }
    if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<u16>().ok()) {
        if (1..=24).contains(&n) {
            return Some(0x70 + n - 1);
        }
    }
    Some(match key {
        K::ArrowDown => 0x28,
        K::ArrowLeft => 0x25,
        K::ArrowRight => 0x27,
        K::ArrowUp => 0x26,
        K::Escape => 0x1B,
        K::Tab => 0x09,
        K::Backspace => 0x08,
        K::Enter => 0x0D,
        K::Space => 0x20,
        K::Insert => 0x2D,
        K::Delete => 0x2E,
        K::Home => 0x24,
        K::End => 0x23,
        K::PageUp => 0x21,
        K::PageDown => 0x22,
        K::Minus => 0xBD,
        K::Plus | K::Equals => 0xBB,
        K::Comma => 0xBC,
        K::Period => 0xBE,
        K::Semicolon => 0xBA,
        K::Slash => 0xBF,
        K::Backslash => 0xDC,
        K::OpenBracket => 0xDB,
        K::CloseBracket => 0xDD,
        K::Quote => 0xDE,
        K::Backtick => 0xC0,
        _ => return None,
    })
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.is_set() {
            return write!(f, "{}", tr!("Non défini", "Not set"));
        }
        let m = modifiers::describe(self.mods);
        if m.is_empty() {
            write!(f, "{}", imp::key_label(self.vk))
        } else {
            write!(f, "{m}+{}", imp::key_label(self.vk))
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
        KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_CHAR, MAPVK_VK_TO_VSC,
        VIRTUAL_KEY,
    };

    pub fn key_label(v: u16) -> String {
        let is_printable_range = matches!(v, 0x30..=0x39 | 0x41..=0x5A | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2);
        if is_printable_range {
            let ch = unsafe { MapVirtualKeyW(v as u32, MAPVK_VK_TO_CHAR) } & 0x7FFF_FFFF;
            if let Some(c) = char::from_u32(ch).filter(|c| !c.is_control() && *c != ' ') {
                return c.to_uppercase().to_string();
            }
        }
        vk::name(v)
    }

    fn is_extended(v: u16) -> bool {
        matches!(
            v,
            0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0x5D | 0x6F | 0x90 | 0xA3 | 0xA5 | 0xA6..=0xB7
        )
    }

    fn key_input(v: u16, up: bool) -> INPUT {
        let scan = unsafe { MapVirtualKeyW(v as u32, MAPVK_VK_TO_VSC) } as u16;
        let mut flags = KEYBD_EVENT_FLAGS(0);
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        if is_extended(v) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT { wVk: VIRTUAL_KEY(v), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 },
            },
        }
    }

    /// Keys to send for `sc`, as (key, released); `down` tells which ones are held.
    ///
    /// A Ctrl or Shift already held would add to the shortcut (Ctrl+C would become Ctrl+Shift+C): the ones it
    /// does not ask for are released first. The user's own are pressed back at the end, or a game would see them
    /// let go of Ctrl; the deck's (`deck_mods`) are not, since it releases them itself. Alt is left alone (a lone
    /// Alt release opens the window's menu bar).
    ///
    /// Touches à envoyer pour `sc`, sous la forme (touche, relâchée) ; `down` dit lesquelles sont enfoncées.
    ///
    /// Un Ctrl ou un Maj déjà enfoncé s'ajouterait au raccourci (Ctrl+C deviendrait Ctrl+Maj+C) : on relâche
    /// d'abord ceux qu'il ne demande pas. Ceux de l'utilisateur sont réenfoncés à la fin, sinon un jeu le verrait
    /// lâcher Ctrl ; pas ceux du deck (`deck_mods`), qui les relâche lui-même. Alt n'est pas touché (un Alt relâché
    /// seul ouvre la barre de menus de la fenêtre).
    fn chord(sc: &Shortcut, deck_mods: u8, down: impl Fn(u16) -> bool) -> Vec<(u16, bool)> {
        let mut keys = Vec::new();
        let mut back = Vec::new();
        for (bit, v) in [
            (modifiers::CTRL, vk::LCONTROL),
            (modifiers::CTRL, vk::RCONTROL),
            (modifiers::SHIFT, vk::LSHIFT),
            (modifiers::SHIFT, vk::RSHIFT),
        ] {
            if !down(v) {
                continue;
            }
            if sc.mods & bit == 0 {
                keys.push((v, true));
            }
            if deck_mods & bit == 0 {
                back.push((v, false));
            }
        }
        let mods: Vec<u16> = [
            (modifiers::CTRL, vk::LCONTROL),
            (modifiers::SHIFT, vk::LSHIFT),
            (modifiers::ALT, vk::LMENU),
            (modifiers::WIN, vk::LWIN),
        ]
        .iter()
        .filter(|(bit, _)| sc.mods & bit != 0)
        .map(|(_, v)| *v)
        .collect();
        keys.extend(mods.iter().map(|&m| (m, false)));
        keys.extend([(sc.vk, false), (sc.vk, true)]);
        keys.extend(mods.iter().rev().map(|&m| (m, true)));
        keys.extend(back);
        keys
    }

    pub fn send(sc: &Shortcut, deck_mods: u8) -> anyhow::Result<()> {
        let keys = chord(sc, deck_mods, |v| unsafe { GetAsyncKeyState(v as i32) } < 0);
        let inputs: Vec<INPUT> = keys.into_iter().map(|(v, up)| key_input(v, up)).collect();
        let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
        anyhow::ensure!(sent as usize == inputs.len(), "SendInput n'a envoyé que {sent}/{} événements", inputs.len());
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn ctrl_held_by_the_user_is_given_back() {
            const M: u16 = b'M' as u16;
            let (down, up) = (false, true);
            let ctrl = |v| v == vk::LCONTROL;
            let plain = Shortcut { mods: 0, vk: M };
            let with_ctrl = Shortcut { mods: modifiers::CTRL, vk: M };
            let l = vk::LCONTROL;
            assert_eq!(chord(&with_ctrl, 0, |_| false), [(l, down), (M, down), (M, up), (l, up)]);
            // Held in a game (crouched), whether the shortcut uses it or not / Maintenu dans un jeu (accroupi),
            // que le raccourci l'utilise ou non.
            assert_eq!(chord(&plain, 0, ctrl), [(l, up), (M, down), (M, up), (l, down)]);
            assert_eq!(chord(&with_ctrl, 0, ctrl), [(l, down), (M, down), (M, up), (l, up), (l, down)]);
            // Held by the deck, with the codes of Deck 1.3.1 / Maintenu par le deck, avec les codes de Deck 1.3.1.
            let deck = modifiers::CTRL | modifiers::SHIFT;
            assert_eq!(chord(&plain, deck, ctrl), [(l, up), (M, down), (M, up)]);
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use std::process::Command;

    pub fn key_label(v: u16) -> String {
        vk::name(v)
    }

    fn xdotool_key(v: u16) -> Option<String> {
        Some(match v {
            0x30..=0x39 | 0x41..=0x5A => (v as u8 as char).to_ascii_lowercase().to_string(),
            0x70..=0x87 => format!("F{}", v - 0x70 + 1),
            0x08 => "BackSpace".into(),
            0x09 => "Tab".into(),
            0x0D => "Return".into(),
            0x1B => "Escape".into(),
            0x20 => "space".into(),
            0x21 => "Prior".into(),
            0x22 => "Next".into(),
            0x23 => "End".into(),
            0x24 => "Home".into(),
            0x25 => "Left".into(),
            0x26 => "Up".into(),
            0x27 => "Right".into(),
            0x28 => "Down".into(),
            0x2D => "Insert".into(),
            0x2E => "Delete".into(),
            0xAD => "XF86AudioMute".into(),
            0xAE => "XF86AudioLowerVolume".into(),
            0xAF => "XF86AudioRaiseVolume".into(),
            0xB0 => "XF86AudioNext".into(),
            0xB1 => "XF86AudioPrev".into(),
            0xB3 => "XF86AudioPlay".into(),
            _ => return None,
        })
    }

    pub fn send(sc: &Shortcut, _deck_mods: u8) -> anyhow::Result<()> {
        let key = xdotool_key(sc.vk).ok_or_else(|| anyhow::anyhow!("touche 0x{:02X} non supportée", sc.vk))?;
        let mut parts: Vec<&str> = Vec::new();
        if sc.mods & modifiers::CTRL != 0 {
            parts.push("ctrl");
        }
        if sc.mods & modifiers::SHIFT != 0 {
            parts.push("shift");
        }
        if sc.mods & modifiers::ALT != 0 {
            parts.push("alt");
        }
        if sc.mods & modifiers::WIN != 0 {
            parts.push("super");
        }
        let chord = if parts.is_empty() { key.clone() } else { format!("{}+{key}", parts.join("+")) };

        // Prefer wtype on native Wayland if available, otherwise xdotool / Préfère wtype sous Wayland natif si disponible, sinon xdotool.
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            let mut wargs: Vec<String> = Vec::new();
            for m in &parts {
                let wm = match *m {
                    "super" => "logo",
                    other => other,
                };
                wargs.push("-M".into());
                wargs.push(wm.into());
            }
            wargs.push("-k".into());
            wargs.push(key.clone());
            for m in parts.iter().rev() {
                let wm = match *m {
                    "super" => "logo",
                    other => other,
                };
                wargs.push("-m".into());
                wargs.push(wm.into());
            }
            if let Ok(st) = Command::new("wtype").args(&wargs).status() {
                if st.success() {
                    return Ok(());
                }
            }
        }

        let st = Command::new("xdotool")
            .args(["key", "--clearmodifiers", &chord])
            .status()
            .map_err(|_| anyhow::anyhow!("installe `xdotool` (X11) ou `wtype` (Wayland) pour envoyer des raccourcis"))?;
        anyhow::ensure!(st.success(), "xdotool a échoué (code {:?})", st.code());
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use core_foundation_sys::base::CFRelease;
    use std::ffi::c_void;

    type CGEventRef = *mut c_void;
    type CGEventSourceRef = *mut c_void;

    const K_CG_HID_EVENT_TAP: u32 = 0;
    const FLAG_SHIFT: u64 = 0x0002_0000;
    const FLAG_CTRL: u64 = 0x0004_0000;
    const FLAG_ALT: u64 = 0x0008_0000;
    const FLAG_CMD: u64 = 0x0010_0000;

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn CGEventCreateKeyboardEvent(source: CGEventSourceRef, virtual_key: u16, key_down: bool) -> CGEventRef;
        fn CGEventSetFlags(event: CGEventRef, flags: u64);
        fn CGEventPost(tap: u32, event: CGEventRef);
    }

    pub fn key_label(v: u16) -> String {
        vk::name(v)
    }

    fn vk_to_macos_keycode(v: u16) -> Option<u16> {
        let b = u8::try_from(v).ok()?;
        Some(match b {
            b'A' => 0x00, b'S' => 0x01, b'D' => 0x02, b'F' => 0x03, b'H' => 0x04, b'G' => 0x05,
            b'Z' => 0x06, b'X' => 0x07, b'C' => 0x08, b'V' => 0x09, b'B' => 0x0B, b'Q' => 0x0C,
            b'W' => 0x0D, b'E' => 0x0E, b'R' => 0x0F, b'Y' => 0x10, b'T' => 0x11, b'1' => 0x12,
            b'2' => 0x13, b'3' => 0x14, b'4' => 0x15, b'6' => 0x16, b'5' => 0x17, b'9' => 0x19,
            b'7' => 0x1A, b'8' => 0x1C, b'0' => 0x1D, b'O' => 0x1F, b'U' => 0x20, b'I' => 0x22,
            b'P' => 0x23, b'L' => 0x25, b'J' => 0x26, b'K' => 0x28, b'N' => 0x2D, b'M' => 0x2E,
            0x0D => 0x24, // Return / Entrée
            0x09 => 0x30, // Tab / Tabulation
            0x20 => 0x31, // Space / Espace
            0x08 => 0x33, // Backspace / Retour arrière
            0x1B => 0x35, // Escape / Échap
            0x70 => 0x7A, 0x71 => 0x78, 0x72 => 0x63, 0x73 => 0x76, 0x74 => 0x60, 0x75 => 0x61,
            0x76 => 0x62, 0x77 => 0x64, 0x78 => 0x65, 0x79 => 0x6D, 0x7A => 0x67, 0x7B => 0x6F,
            0x7C => 0x69, 0x7D => 0x6B, 0x7E => 0x71, 0x7F => 0x6A, 0x80 => 0x40, 0x81 => 0x4F,
            0x82 => 0x50, 0x83 => 0x5A,
            0x25 => 0x7B, // Left / Gauche
            0x27 => 0x7C, // Right / Droite
            0x28 => 0x7D, // Down / Bas
            0x26 => 0x7E, // Up / Haut
            0x2E => 0x75, // Forward Delete / Suppr
            _ => return None,
        })
    }

    pub fn send(sc: &Shortcut, _deck_mods: u8) -> anyhow::Result<()> {
        let kc = vk_to_macos_keycode(sc.vk).ok_or_else(|| anyhow::anyhow!("touche 0x{:02X} non supportée sur macOS", sc.vk))?;
        let mut flags = 0u64;
        if sc.mods & modifiers::CTRL != 0 {
            flags |= FLAG_CTRL;
        }
        if sc.mods & modifiers::SHIFT != 0 {
            flags |= FLAG_SHIFT;
        }
        if sc.mods & modifiers::ALT != 0 {
            flags |= FLAG_ALT;
        }
        if sc.mods & modifiers::WIN != 0 {
            flags |= FLAG_CMD;
        }
        unsafe {
            for down in [true, false] {
                let ev = CGEventCreateKeyboardEvent(std::ptr::null_mut(), kc, down);
                anyhow::ensure!(!ev.is_null(), "CGEventCreateKeyboardEvent a échoué (vérifie Accessibilité macOS)");
                CGEventSetFlags(ev, flags);
                CGEventPost(K_CG_HID_EVENT_TAP, ev);
                CFRelease(ev as _);
            }
        }
        Ok(())
    }
}
