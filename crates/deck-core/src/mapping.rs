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

use crate::model::{Control, KnobAction, KEY_COUNT, KNOB_COUNT};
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
            0x11 => "Ctrl".into(),
            0x12 => "Alt".into(),
            0x1B => "Échap".into(),
            0x20 => "Espace".into(),
            0x25 => "←".into(),
            0x26 => "↑".into(),
            0x27 => "→".into(),
            0x28 => "↓".into(),
            0x2E => crate::tr!("Suppr", "Del").into(),
            0x30..=0x39 | 0x41..=0x5A => (v as u8 as char).to_string(),
            0x5B => "LWin".into(),
            0x5C => "RWin".into(),
            0x60..=0x69 => format!("Num{}", v - 0x60),
            0x70..=0x87 => format!("F{}", v - 0x70 + 1),
            0xA0 => "LShift".into(),
            0xA1 => "RShift".into(),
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
    /// Signatures produced by [`debug_program`]: keys = F13..F24,
    /// knobs = Ctrl+Alt+Shift+F13..F18.
    ///
    /// Signatures produites par [`debug_program`] : touches = F13..F24,
    /// potentiomètres = Ctrl+Alt+Shift+F13..F18.
    pub fn debug_preset() -> Self {
        let mut map = HashMap::new();
        for k in 0..KEY_COUNT {
            map.insert(Signature::Key { mods: 0, vk: vk::F13 + k as u16 }, Control::Key(k));
        }
        let mods = modifiers::CTRL | modifiers::SHIFT | modifiers::ALT;
        let mut i = 0u16;
        for n in 0..KNOB_COUNT {
            for a in KnobAction::ALL {
                map.insert(Signature::Key { mods, vk: vk::F13 + i }, Control::Knob(n, a));
                i += 1;
            }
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

    pub fn signature_of(&self, control: Control) -> Option<Signature> {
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

/// Packets writing the debug mapping on `layer` (0-based).
///
/// Paquets écrivant le mapping de debug sur la couche `layer` (base 0).
pub fn debug_program(layer: u8) -> Result<Vec<(Control, Vec<Packet>)>> {
    let mut out = Vec::new();
    for k in 0..KEY_COUNT {
        let c = Control::Key(k);
        let chord = Chord { modifiers: 0, key: protocol::hid_key::F13 + k };
        out.push((c, protocol::bind_keyboard(c, layer, &[chord])?));
    }
    let mods = modifiers::CTRL | modifiers::SHIFT | modifiers::ALT;
    let mut i = 0u8;
    for n in 0..KNOB_COUNT {
        for a in KnobAction::ALL {
            let c = Control::Knob(n, a);
            let chord = Chord { modifiers: mods, key: protocol::hid_key::F13 + i };
            out.push((c, protocol::bind_keyboard(c, layer, &[chord])?));
            i += 1;
        }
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
        assert_eq!(m.map.len(), 18);
        let prog = debug_program(0).unwrap();
        assert_eq!(prog.len(), 18);
        for c in Control::all() {
            assert!(m.signature_of(c).is_some(), "{c} missing");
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
    }

    #[test]
    fn consumer_parse() {
        assert_eq!(consumer_usage(&[0x03, 0xe9, 0x00]), 0xe9);
        assert_eq!(consumer_usage(&[0x03, 0x00, 0x00]), 0);
        assert_eq!(consumer_usage(&[0x03, 0x23, 0x02]), 0x223);
    }
}
