//! Translate what the deck sends (keyboard / consumer / mouse reports) into physical controls.
//!
//! The deck only emits the codes it was programmed with. A [`Mapping`] links each emitted
//! "signature" to a [`Control`]. The [`Mapping::debug_preset`] matches the codes written by
//! [`debug_program`]; other mappings can be learned at runtime.
//!
//! Traduit ce qu'envoie le deck (rapports clavier / multimédia / souris) en commandes physiques.
//!
//! Le deck n'émet que les codes avec lesquels il a été programmé. Un [`Mapping`] associe chaque
//! « signature » émise à un [`Control`]. [`Mapping::debug_preset`] correspond aux codes écrits par
//! [`debug_program`] ; d'autres associations peuvent être apprises à l'exécution.

use std::collections::HashMap;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::model::{Control, KnobAction, KEY_COUNT};
use crate::protocol::{self, modifiers, Chord, Packet};
use crate::rawinput::{RawEvent, RawPayload};

/// Windows virtual-key codes we care about.
///
/// Codes de touches virtuelles Windows (VK) utilisés ici.
pub mod vk {
    pub const SHIFT: u16 = 0x10;
    pub const CONTROL: u16 = 0x11;
    pub const MENU: u16 = 0x12;
    pub const LSHIFT: u16 = 0xA0;
    pub const RSHIFT: u16 = 0xA1;
    pub const LCONTROL: u16 = 0xA2;
    pub const RCONTROL: u16 = 0xA3;
    pub const LMENU: u16 = 0xA4;
    pub const RMENU: u16 = 0xA5;
    pub const LWIN: u16 = 0x5B;
    pub const RWIN: u16 = 0x5C;
    pub const F1: u16 = 0x70;
    pub const F13: u16 = 0x7C;

    pub fn name(v: u16) -> String {
        match v {
            0x08 => "Backspace".into(),
            0x09 => "Tab".into(),
            0x0D => "Entrée".into(),
            0x10 => "Shift".into(),
            0x11 if cfg!(target_os = "macos") => "Control".into(),
            0x11 => "Ctrl".into(),
            0x12 if cfg!(target_os = "macos") => "Option".into(),
            0x12 => "Alt".into(),
            0x1B => "Échap".into(),
            0x20 => "Espace".into(),
            0x25 => "←".into(),
            0x26 => "↑".into(),
            0x27 => "→".into(),
            0x28 => "↓".into(),
            0x2E => crate::tr!("Suppr", "Del").into(),
            0x30..=0x39 | 0x41..=0x5A => (v as u8 as char).to_string(),
            0x5B if cfg!(target_os = "macos") => crate::tr!("Cmd gauche", "Left Cmd").into(),
            0x5C if cfg!(target_os = "macos") => crate::tr!("Cmd droite", "Right Cmd").into(),
            0x5B => "LWin".into(),
            0x5C => "RWin".into(),
            0x60..=0x69 => format!("Num{}", v - 0x60),
            0x70..=0x87 => format!("F{}", v - 0x70 + 1),
            0xA0 => "LShift".into(),
            0xA1 => "RShift".into(),
            0xA2 if cfg!(target_os = "macos") => crate::tr!("Control gauche", "Left Control").into(),
            0xA3 if cfg!(target_os = "macos") => crate::tr!("Control droite", "Right Control").into(),
            0xA4 if cfg!(target_os = "macos") => crate::tr!("Option gauche", "Left Option").into(),
            0xA5 if cfg!(target_os = "macos") => crate::tr!("Option droite", "Right Option").into(),
            0xA2 => "LCtrl".into(),
            0xA3 => "RCtrl".into(),
            0xA4 => "LAlt".into(),
            0xA5 => "RAlt".into(),
            0xAD => crate::tr!("Muet", "Mute").into(),
            0xAE => "Vol-".into(),
            0xAF => "Vol+".into(),
            0xB0 => crate::tr!("Piste suiv.", "Next track").into(),
            0xB1 => crate::tr!("Piste préc.", "Prev. track").into(),
            0xB3 => crate::tr!("Lecture/Pause", "Play/Pause").into(),
            _ => format!("VK 0x{v:02X}"),
        }
    }
}

/// Modifier bit (device convention) for a modifier VK, if it is one.
///
/// Bit de modificateur (convention du périphérique) pour un VK modificateur, le cas échéant.
pub fn modifier_bit(v: u16) -> Option<u8> {
    match v {
        vk::CONTROL | vk::LCONTROL | vk::RCONTROL => Some(modifiers::CTRL),
        vk::SHIFT | vk::LSHIFT | vk::RSHIFT => Some(modifiers::SHIFT),
        vk::MENU | vk::LMENU | vk::RMENU => Some(modifiers::ALT),
        vk::LWIN | vk::RWIN => Some(modifiers::WIN),
        _ => None,
    }
}

/// What a control "looks like" on the wire.
///
/// « Signature » d'une commande telle qu'elle apparaît sur le câble.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Signature {
    /// A non-modifier key with the modifiers held at that moment.
    ///
    /// Une touche non modificatrice accompagnée des modificateurs maintenus à cet instant.
    Key { mods: u8, vk: u16 },
    /// A consumer-page usage (media keys).
    ///
    /// Un usage de la page multimédia (touches consumer).
    Consumer(u16),
    /// Mouse button-down flags (RI_MOUSE_*_DOWN bits).
    ///
    /// Drapeaux d'appui des boutons souris (bits RI_MOUSE_*_DOWN).
    MouseButton(u16),
    /// Mouse wheel direction (+1 / -1), vertical or horizontal.
    ///
    /// Sens de la molette souris (+1 / -1), verticale ou horizontale.
    Wheel { horizontal: bool, dir: i8 },
}

impl std::fmt::Display for Signature {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Signature::Key { mods, vk: v } => {
                if mods == 0 {
                    write!(f, "{}", vk::name(v))
                } else {
                    write!(f, "{}+{}", modifiers::describe(mods), vk::name(v))
                }
            }
            Signature::Consumer(u) => write!(f, "{} 0x{u:03X}", crate::tr!("Média", "Media")),
            Signature::MouseButton(b) => write!(f, "{} 0x{b:03X}", crate::tr!("Souris boutons", "Mouse buttons")),
            Signature::Wheel { horizontal, dir } => write!(
                f,
                "{} {} {}",
                crate::tr!("Molette", "Wheel"),
                if horizontal { "H" } else { "V" },
                if dir > 0 { "+" } else { "-" }
            ),
        }
    }
}

/// Decoded control transition.
///
/// Transition décodée d'une commande physique.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlEvent {
    pub control: Control,
    pub pressed: bool,
    pub signature: Signature,
}

/// Output of [`Decoder::feed`].
///
/// Sortie de [`Decoder::feed`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decoded {
    /// A trigger matched a known control (press or release).
    ///
    /// Un événement correspond à une commande connue (appui ou relâchement).
    Control(ControlEvent),
    /// A trigger (key down, media, click, wheel) that no mapping knows.
    ///
    /// Un événement (appui touche, média, clic, molette) inconnu du mapping actuel.
    Unknown(Signature),
}

#[derive(Debug, Clone, Default)]
pub struct Mapping {
    pub map: HashMap<Signature, Control>,
}

impl Mapping {
    /// Signatures produced by [`debug_program`] ([`code_of`]), plus the bare F13..F24 that earlier versions
    /// wrote for the keys, so a deck written back then keeps working until its codes are written again.
    ///
    /// Signatures produites par [`debug_program`] ([`code_of`]), plus les F13..F24 seuls que les versions
    /// précédentes écrivaient pour les touches, pour qu'un deck écrit à l'époque fonctionne encore tant que
    /// ses codes ne sont pas réécrits.
    pub fn debug_preset() -> Self {
        let mut map = HashMap::new();
        for c in Control::all() {
            let (mods, f) = code_of(c);
            map.insert(Signature::Key { mods, vk: vk::F13 + f as u16 }, c);
        }
        for k in 0..KEY_COUNT {
            map.insert(Signature::Key { mods: 0, vk: vk::F13 + k as u16 }, Control::Key(k));
        }
        Self { map }
    }

    /// Bind `sig` to `control`, replacing any previous signature of that control.
    ///
    /// Associe `sig` à `control`, en remplaçant toute signature précédente de cette commande.
    pub fn learn(&mut self, sig: Signature, control: Control) {
        self.map.retain(|_, c| *c != control);
        self.map.insert(sig, control);
    }

    /// The signature shown for `control`: the app's current code when it is bound ([`code_of`]), else the
    /// one learned or kept from an earlier version (a key can have both, see [`Mapping::debug_preset`]).
    ///
    /// Signature affichée pour `control` : le code actuel de l'appli s'il est associé ([`code_of`]), sinon
    /// celle apprise ou gardée d'une version précédente (une touche peut avoir les deux, voir
    /// [`Mapping::debug_preset`]).
    pub fn signature_of(&self, control: Control) -> Option<Signature> {
        let current = current_signature(control);
        if self.map.get(&current) == Some(&control) {
            return Some(current);
        }
        self.map.iter().find(|(_, c)| **c == control).map(|(s, _)| *s)
    }
}

/// Stateful decoder for the deck's raw event stream.
///
/// Décodeur à état du flux d'événements bruts du deck.
#[derive(Debug, Default)]
pub struct Decoder {
    mods: u8,
    /// Non-modifier keys currently down -> what they triggered.
    ///
    /// Touches non modificatrices actuellement maintenues -> ce qu'elles ont déclenché.
    held_keys: HashMap<u16, Option<ControlEvent>>,
    held_consumer: Option<(Signature, Option<Control>)>,
}

impl Decoder {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Feed one raw event coming from the deck.
    ///
    /// Traite un événement brut provenant du deck.
    pub fn feed(&mut self, ev: &RawEvent, mapping: &Mapping) -> Vec<Decoded> {
        let mut out = Vec::new();
        match &ev.payload {
            RawPayload::Keyboard { vkey, down, .. } => {
                let v = *vkey;
                if let Some(bit) = modifier_bit(v) {
                    if *down {
                        self.mods |= bit;
                    } else {
                        self.mods &= !bit;
                    }
                    return out;
                }
                if *down {
                    if self.held_keys.contains_key(&v) {
                        return out; // auto-repeat / répétition automatique
                    }
                    let sig = Signature::Key { mods: self.mods, vk: v };
                    let hit = mapping.map.get(&sig).map(|&control| ControlEvent {
                        control,
                        pressed: true,
                        signature: sig,
                    });
                    match hit {
                        Some(e) => out.push(Decoded::Control(e)),
                        None => out.push(Decoded::Unknown(sig)),
                    }
                    self.held_keys.insert(v, hit);
                } else if let Some(Some(e)) = self.held_keys.remove(&v) {
                    out.push(Decoded::Control(ControlEvent { pressed: false, ..e }));
                }
            }
            RawPayload::Hid { usage_page: 0x0C, data, .. } => {
                let usage = consumer_usage(data);
                if usage != 0 {
                    let sig = Signature::Consumer(usage);
                    let c = mapping.map.get(&sig).copied();
                    match c {
                        Some(control) => out.push(Decoded::Control(ControlEvent {
                            control,
                            pressed: true,
                            signature: sig,
                        })),
                        None => out.push(Decoded::Unknown(sig)),
                    }
                    self.held_consumer = Some((sig, c));
                } else if let Some((sig, Some(control))) = self.held_consumer.take() {
                    out.push(Decoded::Control(ControlEvent {
                        control,
                        pressed: false,
                        signature: sig,
                    }));
                }
            }
            RawPayload::Mouse { button_flags, wheel, hwheel, .. } => {
                // *_DOWN bits are 0x1, 0x4, 0x10, 0x40, 0x100 / Les bits *_DOWN valent 0x1, 0x4, 0x10, 0x40, 0x100.
                let downs = button_flags & 0x155;
                let ups = button_flags & 0x2AA;
                let mut sigs = Vec::new();
                if downs != 0 {
                    sigs.push((Signature::MouseButton(downs), true));
                }
                if ups != 0 {
                    sigs.push((Signature::MouseButton(ups >> 1), false));
                }
                if *wheel != 0 {
                    sigs.push((Signature::Wheel { horizontal: false, dir: wheel.signum() as i8 }, true));
                }
                if *hwheel != 0 {
                    sigs.push((Signature::Wheel { horizontal: true, dir: hwheel.signum() as i8 }, true));
                }
                for (sig, pressed) in sigs {
                    match mapping.map.get(&sig) {
                        Some(&control) => {
                            out.push(Decoded::Control(ControlEvent { control, pressed, signature: sig }));
                            if matches!(sig, Signature::Wheel { .. }) {
                                out.push(Decoded::Control(ControlEvent {
                                    control,
                                    pressed: false,
                                    signature: sig,
                                }));
                            }
                        }
                        None if pressed => out.push(Decoded::Unknown(sig)),
                        None => {}
                    }
                }
            }
            _ => {}
        }
        out
    }
}

/// First non-zero 16-bit usage in a consumer report (byte 0 is the report ID).
///
/// Premier usage 16 bits non nul dans un rapport multimédia (l'octet 0 est le report ID).
pub fn consumer_usage(data: &[u8]) -> u16 {
    if data.len() < 3 {
        return data.get(1).copied().unwrap_or(0) as u16;
    }
    data[1..]
        .chunks(2)
        .map(|c| u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)]))
        .find(|&u| u != 0)
        .unwrap_or(0)
}

/// Modifiers of the codes written for the keys (Ctrl+Shift) and for the knobs (Ctrl+Alt+Shift).
///
/// Every code is an F13..F24 key *with* modifiers, never a bare F-key: systems and apps reserve bare
/// F-keys (macOS: F14/F15 = display brightness, applied before the app sees them; Linux: F13 and
/// F20..F23 are XF86Tools, mic mute and touchpad keys; many apps take F13..F19), while these chords are
/// bound to nothing by default on macOS, Windows or Linux. The two modifier sets keep keys and knobs
/// apart, and both stay apart from the bare F13..F24 of decks written by earlier versions.
///
/// Modificateurs des codes écrits pour les touches (Ctrl+Maj) et pour les potentiomètres (Ctrl+Alt+Maj).
///
/// Chaque code est une touche F13..F24 *avec* modificateurs, jamais une touche F seule : systèmes et
/// applis réservent les touches F seules (macOS : F14/F15 = luminosité de l'écran, appliquées avant que
/// l'appli ne les voie ; Linux : F13 et F20..F23 sont les touches XF86Tools, micro muet et pavé tactile ;
/// beaucoup d'applis prennent F13..F19), alors que ces combinaisons ne sont associées à rien par défaut
/// sous macOS, Windows ou Linux. Les deux jeux de modificateurs séparent touches et potentiomètres, et
/// restent distincts des F13..F24 seuls des decks écrits par les versions précédentes.
pub const KEY_CODE_MODS: u8 = modifiers::CTRL | modifiers::SHIFT;
pub const KNOB_CODE_MODS: u8 = modifiers::CTRL | modifiers::SHIFT | modifiers::ALT;

/// The code the app writes for `control`: modifiers and F-key as an offset from F13. Keys 1..12 →
/// Ctrl+Shift+F13..F24; knob n, left / press / right → Ctrl+Alt+Shift+F(13 + 3n + action).
///
/// Code que l'appli écrit pour `control` : modificateurs et touche F en décalage depuis F13. Touches
/// 1..12 → Ctrl+Maj+F13..F24 ; potentiomètre n, gauche / clic / droite → Ctrl+Alt+Maj+F(13 + 3n + action).
pub fn code_of(control: Control) -> (u8, u8) {
    match control {
        Control::Key(k) => (KEY_CODE_MODS, k),
        Control::Knob(n, a) => (KNOB_CODE_MODS, n * KnobAction::ALL.len() as u8 + a as u8),
    }
}

/// [`code_of`] as a decoded signature.
///
/// [`code_of`] sous forme de signature décodée.
pub fn current_signature(control: Control) -> Signature {
    let (mods, f) = code_of(control);
    Signature::Key { mods, vk: vk::F13 + f as u16 }
}

/// The control that sends `mods` + `vk`: a [`code_of`] code, or a bare F13..F24 written for a key by an
/// earlier version. `None` for any other code.
///
/// Commande qui envoie `mods` + `vk` : un code de [`code_of`], ou un F13..F24 seul écrit pour une touche
/// par une version précédente. `None` pour tout autre code.
pub fn control_of_code(mods: u8, vk: u16) -> Option<Control> {
    let f = vk.checked_sub(vk::F13).filter(|&f| f < 12)? as u8;
    Control::all()
        .into_iter()
        .find(|&c| code_of(c) == (mods, f))
        .or_else(|| (mods == 0 && f < KEY_COUNT).then_some(Control::Key(f)))
}

/// The deck's key id (= its LED index) that sends `mods` + `vk`, `None` for knobs and other codes.
///
/// Identifiant de la touche du deck (= indice de sa LED) qui envoie `mods` + `vk`, `None` pour les
/// potentiomètres et les autres codes.
pub fn key_of_code(mods: u8, vk: u16) -> Option<u8> {
    match control_of_code(mods, vk)? {
        Control::Key(k) => Some(k),
        Control::Knob(..) => None,
    }
}

/// Packets writing the app's codes ([`code_of`]) on `layer` (0-based).
///
/// Paquets écrivant les codes de l'appli ([`code_of`]) sur la couche `layer` (base 0).
pub fn debug_program(layer: u8) -> Result<Vec<(Control, Vec<Packet>)>> {
    let mut out = Vec::new();
    for c in Control::all() {
        let (modifiers, f) = code_of(c);
        let chord = Chord { modifiers, key: protocol::hid_key::F13 + f };
        out.push((c, protocol::bind_keyboard(c, layer, &[chord])?));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rawinput::RawKind;
    use std::time::Instant;

    fn key(vkey: u16, down: bool) -> RawEvent {
        RawEvent {
            at: Instant::now(),
            device: 0,
            device_path: String::new(),
            is_deck: true,
            kind: RawKind::Keyboard,
            payload: RawPayload::Keyboard { vkey, make_code: 0, flags: if down { 0 } else { 1 }, down },
        }
    }

    #[test]
    fn preset_and_program_agree() {
        let m = Mapping::debug_preset();
        // 18 codes + the bare F13..F24 of earlier versions / 18 codes + les F13..F24 seuls des versions précédentes
        assert_eq!(m.map.len(), 18 + KEY_COUNT as usize);
        assert_eq!(debug_program(0).unwrap().len(), 18);
        let mut seen = std::collections::HashSet::new();
        for c in Control::all() {
            let (mods, f) = code_of(c);
            // Never a bare F-key, always within F13..F24 / Jamais une touche F seule, toujours dans F13..F24
            assert_ne!(mods, 0, "{c} sends a bare F-key");
            assert!(f < 12, "{c} outside F13..F24");
            let sig = Signature::Key { mods, vk: vk::F13 + f as u16 };
            assert!(seen.insert(sig), "{c} shares its code");
            assert_eq!(m.map.get(&sig), Some(&c));
            assert_eq!(control_of_code(mods, vk::F13 + f as u16), Some(c));
            let key = match c {
                Control::Key(k) => Some(k),
                Control::Knob(..) => None,
            };
            assert_eq!(key_of_code(mods, vk::F13 + f as u16), key);
        }
        // Decks written by earlier versions / Decks écrits par les versions précédentes
        for k in 0..KEY_COUNT {
            assert_eq!(key_of_code(0, vk::F13 + k as u16), Some(k));
            assert!(!seen.contains(&Signature::Key { mods: 0, vk: vk::F13 + k as u16 }));
        }
        assert_eq!(control_of_code(KEY_CODE_MODS, vk::F13 + 12), None);
        // The current code is the one shown, not the former alias / Le code actuel est celui affiché, pas l'ancien alias
        for c in Control::all() {
            assert_eq!(m.signature_of(c), Some(current_signature(c)));
        }
    }

    #[test]
    fn decode_key_and_knob() {
        let m = Mapping::debug_preset();
        let mut d = Decoder::default();
        let r = d.feed(&key(vk::F13 + 4, true), &m);
        assert!(matches!(r[0], Decoded::Control(ControlEvent { control: Control::Key(4), pressed: true, .. })));
        assert!(d.feed(&key(vk::F13 + 4, true), &m).is_empty(), "auto-repeat ignored");
        let r = d.feed(&key(vk::F13 + 4, false), &m);
        assert!(matches!(r[0], Decoded::Control(ControlEvent { control: Control::Key(4), pressed: false, .. })));

        for v in [vk::CONTROL, vk::MENU, vk::SHIFT] {
            assert!(d.feed(&key(v, true), &m).is_empty());
        }
        let r = d.feed(&key(vk::F13 + 5, true), &m);
        assert!(matches!(
            r[0],
            Decoded::Control(ControlEvent { control: Control::Knob(1, KnobAction::Cw), pressed: true, .. })
        ));
        for v in [vk::MENU] {
            assert!(d.feed(&key(v, false), &m).is_empty());
        }
        // Ctrl+Shift+F17 = key 5 / Ctrl+Maj+F17 = touche 5
        let r = d.feed(&key(vk::F13 + 4, true), &m);
        assert!(matches!(r[0], Decoded::Control(ControlEvent { control: Control::Key(4), pressed: true, .. })));
    }

    #[test]
    fn consumer_parse() {
        assert_eq!(consumer_usage(&[0x03, 0xe9, 0x00]), 0xe9);
        assert_eq!(consumer_usage(&[0x03, 0x00, 0x00]), 0);
        assert_eq!(consumer_usage(&[0x03, 0x23, 0x02]), 0x223);
    }
}
