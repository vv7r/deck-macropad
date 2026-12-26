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

use crate::model::{Control, KnobAction};
use crate::protocol::{self, modifiers, Packet};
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
    /// Codes written by [`debug_program`], plus those of earlier versions ([`signatures_of`]), so a deck
    /// written back then keeps working until its codes are written again.
    ///
    /// Codes écrits par [`debug_program`], plus ceux des versions précédentes ([`signatures_of`]), pour qu'un
    /// deck écrit à l'époque fonctionne encore tant que ses codes ne sont pas réécrits.
    pub fn debug_preset() -> Self {
        let map = Control::all().into_iter().flat_map(|c| signatures_of(c).into_iter().map(move |s| (s, c))).collect();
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
    /// one learned or kept from an earlier version (a control can have several, see [`Mapping::debug_preset`]).
    ///
    /// Signature affichée pour `control` : le code actuel de l'appli s'il est associé ([`code_of`]), sinon
    /// celle apprise ou gardée d'une version précédente (une commande peut en avoir plusieurs, voir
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
                let sig = Signature::Consumer(usage);
                let control = mapping.map.get(&sig).copied();
                // The report holds a single code: a knob turned while a key is down comes between two reports
                // of that key, which must not look released then pressed again.
                // Le rapport ne contient qu'un code : un potentiomètre tourné pendant qu'une touche est
                // enfoncée s'intercale entre deux rapports de cette touche, qui ne doit pas paraître relâchée
                // puis appuyée à nouveau.
                if let Some(control) = control.filter(|c| !c.is_holdable()) {
                    for pressed in [true, false] {
                        out.push(Decoded::Control(ControlEvent { control, pressed, signature: sig }));
                    }
                    return out;
                }
                if self.held_consumer.is_some_and(|(held, _)| held == sig) {
                    return out;
                }
                if let Some((signature, Some(control))) = self.held_consumer.take() {
                    out.push(Decoded::Control(ControlEvent { control, pressed: false, signature }));
                }
                if usage != 0 {
                    out.push(match control {
                        Some(control) => Decoded::Control(ControlEvent { control, pressed: true, signature: sig }),
                        None => Decoded::Unknown(sig),
                    });
                    self.held_consumer = Some((sig, control));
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

/// First media code written for the keys and for the knobs.
///
/// Codes 0x10E..0x14F of the consumer page are reserved in the USB HID tables: Windows, macOS and Linux do
/// nothing with them, and no key is pressed. Earlier versions wrote F13..F24 with Ctrl, Shift and Alt, which a
/// game took for the player's own keys (Ctrl = crouch).
///
/// Premier code multimédia écrit pour les touches et pour les potentiomètres.
///
/// Les codes 0x10E..0x14F de la page multimédia sont réservés dans les tables USB HID : Windows, macOS et
/// Linux n'en font rien, et aucune touche n'est enfoncée. Les versions précédentes écrivaient F13..F24 avec
/// Ctrl, Maj et Alt, qu'un jeu prenait pour les touches du joueur (Ctrl = s'accroupir).
pub const KEY_CODES: u16 = 0x120;
pub const KNOB_CODES: u16 = 0x130;

/// Position of a knob action among the 6 of the deck / Rang d'une action de potentiomètre parmi les 6 du deck.
fn knob_rank(n: u8, a: KnobAction) -> u8 {
    n * KnobAction::ALL.len() as u8 + a as u8
}

/// The media code the app writes for `control`: keys 1..12 → 0x120..0x12B; knob n, left / press / right →
/// 0x130 + 3n + action.
///
/// Code multimédia que l'appli écrit pour `control` : touches 1..12 → 0x120..0x12B ; potentiomètre n,
/// gauche / clic / droite → 0x130 + 3n + action.
pub fn code_of(control: Control) -> u16 {
    match control {
        Control::Key(k) => KEY_CODES + k as u16,
        Control::Knob(n, a) => KNOB_CODES + knob_rank(n, a) as u16,
    }
}

/// [`code_of`] as a decoded signature.
///
/// [`code_of`] sous forme de signature décodée.
pub fn current_signature(control: Control) -> Signature {
    Signature::Consumer(code_of(control))
}

/// Every code the app has written for `control`, the current one first, then those of earlier versions:
/// Ctrl+Shift+F13..F24 (1.3.1 and 1.3.2) and bare F13..F24 (before) for the keys, Ctrl+Alt+Shift+F13..F18 for
/// the knobs.
///
/// Tous les codes que l'appli a écrits pour `control`, l'actuel d'abord, puis ceux des versions précédentes :
/// Ctrl+Maj+F13..F24 (1.3.1 et 1.3.2) et F13..F24 seuls (avant) pour les touches, Ctrl+Alt+Maj+F13..F18 pour
/// les potentiomètres.
pub fn signatures_of(control: Control) -> Vec<Signature> {
    let f_key = |mods: u8, f: u8| Signature::Key { mods, vk: vk::F13 + f as u16 };
    let current = current_signature(control);
    match control {
        Control::Key(k) => vec![current, f_key(modifiers::CTRL | modifiers::SHIFT, k), f_key(0, k)],
        Control::Knob(n, a) => {
            vec![current, f_key(modifiers::CTRL | modifiers::SHIFT | modifiers::ALT, knob_rank(n, a))]
        }
    }
}

/// The control `sig` was written for, by this version or an earlier one, in the deck's own numbering
/// ([`Control::protocol_id`]). `None` for a code that does not come from the app.
///
/// Commande pour laquelle `sig` a été écrit, par cette version ou une précédente, dans la numérotation interne
/// du deck ([`Control::protocol_id`]). `None` pour un code qui ne vient pas de l'appli.
pub fn control_of(sig: Signature) -> Option<Control> {
    Control::all().into_iter().find(|&c| signatures_of(c).contains(&sig))
}

/// The deck's key id (= its LED index) that sends `sig`, `None` for knobs and other codes.
///
/// Identifiant de la touche du deck (= indice de sa LED) qui envoie `sig`, `None` pour les potentiomètres et
/// les autres codes.
pub fn key_of(sig: Signature) -> Option<u8> {
    match control_of(sig)? {
        Control::Key(k) => Some(k),
        Control::Knob(..) => None,
    }
}

/// Packets writing the app's codes ([`code_of`]) on `layer` (0-based).
///
/// Paquets écrivant les codes de l'appli ([`code_of`]) sur la couche `layer` (base 0).
pub fn debug_program(layer: u8) -> Result<Vec<(Control, Vec<Packet>)>> {
    Control::all().into_iter().map(|c| Ok((c, protocol::bind_media(c, layer, code_of(c))?))).collect()
}

/// [`debug_program`] for the custom firmware, which keeps the codes in RAM until it is told to save them: its
/// flash is written once instead of 18 times, and no packet is lost meanwhile (it queues 7 of them).
///
/// [`debug_program`] pour le firmware maison, qui garde les codes en RAM jusqu'à ce qu'on lui dise de les
/// enregistrer : sa flash est écrite une fois au lieu de 18, et aucun paquet ne se perd pendant ce temps (il en
/// garde 7 en attente).
pub fn debug_program_at_once(layer: u8) -> Result<Vec<Packet>> {
    let programs = debug_program(layer)?;
    let save = programs.last().map(|(_, p)| p[1..].to_vec()).unwrap_or_default();
    Ok(programs.into_iter().map(|(_, p)| p[0]).chain(save).collect())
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

    fn media(usage: u16) -> RawEvent {
        let [lo, hi] = usage.to_le_bytes();
        RawEvent {
            kind: RawKind::Hid,
            payload: RawPayload::Hid { usage_page: 0x0C, usage: 1, data: vec![0x05, lo, hi] },
            ..key(0, true)
        }
    }

    #[test]
    fn preset_and_program_agree() {
        let m = Mapping::debug_preset();
        // 18 codes + those of earlier versions (12 × 2 keys, 6 knob actions) / 18 codes + ceux des versions
        // précédentes (12 × 2 touches, 6 actions de potentiomètre) : aucun n'est partagé.
        assert_eq!(m.map.len(), 18 + 24 + 6);
        for (c, packets) in debug_program(0).unwrap() {
            // Reserved in the USB tables, and within what the deck can send / Réservé dans les tables USB, et
            // dans ce que le deck peut envoyer.
            let code = code_of(c);
            assert!((0x10E..=0x14F).contains(&code), "{c} sends a code that has a use");
            assert_eq!(packets[0][..13], [0x03, 0xFE, c.protocol_id(), 1, 2, 0, 0, 0, 0, 0, 0, code as u8, 1]);
            for sig in signatures_of(c) {
                assert_eq!(m.map.get(&sig), Some(&c));
                assert_eq!(control_of(sig), Some(c));
                assert_eq!(key_of(sig), matches!(c, Control::Key(_)).then(|| c.protocol_id() - 1));
            }
            // The current code is the one shown, not a former one / Le code actuel est celui affiché, pas un ancien.
            assert_eq!(m.signature_of(c), Some(Signature::Consumer(code)));
        }
        // Same codes, saved once, at the end / Mêmes codes, enregistrés une seule fois, à la fin.
        let at_once = debug_program_at_once(0).unwrap();
        assert_eq!(at_once.len(), 18 + 3);
        assert!(at_once[..18].iter().zip(debug_program(0).unwrap()).all(|(p, (_, one))| *p == one[0]));
        assert!(at_once[..18].iter().all(|p| p[1] == 0xFE) && at_once[19][..4] == [0x03, 0xFD, 0xFE, 0xFF]);
        for other in [
            Signature::Consumer(0xE9),
            Signature::Consumer(KEY_CODES + 12),
            Signature::Key { mods: modifiers::CTRL, vk: vk::F13 },
            Signature::Key { mods: 0, vk: vk::F13 + 12 },
        ] {
            assert_eq!(control_of(other), None);
        }
    }

    /// (control, pressed) for each event decoded / (commande, appuyée) pour chaque événement décodé.
    fn feed(d: &mut Decoder, m: &Mapping, usages: &[u16]) -> Vec<(Control, bool)> {
        let events = usages.iter().flat_map(|&u| d.feed(&media(u), m)).collect::<Vec<_>>();
        events
            .into_iter()
            .map(|e| match e {
                Decoded::Control(e) => (e.control, e.pressed),
                Decoded::Unknown(sig) => panic!("{sig} unknown"),
            })
            .collect()
    }

    #[test]
    fn decode_media_codes() {
        let m = Mapping::debug_preset();
        let mut d = Decoder::default();
        let (a, b) = (Control::Key(4), Control::Key(7));
        let (left, right) = (Control::Knob(1, KnobAction::Ccw), Control::Knob(1, KnobAction::Cw));
        let [ca, cb, cl, cr] = [a, b, left, right].map(code_of);
        assert_eq!(feed(&mut d, &m, &[ca, 0, ca, 0]), [(a, true), (a, false), (a, true), (a, false)]);
        // Each notch counts, even when the empty report in between got lost.
        // Chaque cran compte, même si le rapport vide entre deux s'est perdu.
        assert_eq!(feed(&mut d, &m, &[cr, 0, cr, cr, 0, cl, 0]).iter().filter(|e| e.1).count(), 4);
        // Turned while a key is down: the key stays down, and runs its action once.
        // Tourné pendant qu'une touche est enfoncée : elle le reste, et ne lance son action qu'une fois.
        let turned = [(right, true), (right, false)];
        assert_eq!(feed(&mut d, &m, &[ca, cr, ca, cr, ca]), [&[(a, true)][..], &turned, &turned].concat());
        assert_eq!(feed(&mut d, &m, &[0]), [(a, false)]);
        // A second key takes the place of the first / Une deuxième touche prend la place de la première.
        assert_eq!(feed(&mut d, &m, &[ca, cb, 0]), [(a, true), (a, false), (b, true), (b, false)]);
        // Codes the app did not write are reported once per press / Les codes étrangers à l'appli sont signalés une fois par appui.
        assert_eq!(d.feed(&media(0xE9), &m), [Decoded::Unknown(Signature::Consumer(0xE9))]);
        assert!(d.feed(&media(0), &m).is_empty());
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
