//! Packet builders for the CH57x "884x" programming protocol (VID 0x1189, PID 0x8840/0x8842).
//!
//! Layout taken from the MIT-licensed `kriomant/ch57x-keyboard-tool` (src/keyboard/k884x.rs).
//! Every packet is 64 bytes on the wire and starts with 0x03.
//!
//! Construction des paquets du protocole de programmation CH57x « 884x » (VID 0x1189, PID 0x8840/0x8842).
//!
//! Format issu de `kriomant/ch57x-keyboard-tool` sous licence MIT (src/keyboard/k884x.rs).
//! Chaque paquet fait 64 octets sur le câble et commence par 0x03.

use anyhow::{ensure, Result};

use crate::model::Control;

pub const PACKET_LEN: usize = 64;
pub type Packet = [u8; PACKET_LEN];

/// Keyboard modifier bits as understood by the device.
///
/// Bits de modificateurs clavier tels qu'attendus par le périphérique.
pub mod modifiers {
    pub const CTRL: u8 = 0x01;
    pub const SHIFT: u8 = 0x02;
    pub const ALT: u8 = 0x04;
    pub const WIN: u8 = 0x08;
    pub const RCTRL: u8 = 0x10;
    pub const RSHIFT: u8 = 0x20;
    pub const RALT: u8 = 0x40;
    pub const RWIN: u8 = 0x80;

    /// Modifier names, as the platform's keyboards print them: Ctrl, Shift, Alt, Win on Windows and
    /// Linux; Control, Option, Shift, Cmd on macOS, in Apple's order (⌃⌥⇧⌘), where Alt is Option and
    /// Win is Command.
    ///
    /// Noms des modificateurs, tels qu'ils figurent sur les claviers de la plateforme : Ctrl, Shift, Alt,
    /// Win sous Windows et Linux ; Control, Option, Shift, Cmd sous macOS, dans l'ordre d'Apple (⌃⌥⇧⌘),
    /// où Alt est Option et Win est Commande.
    pub fn describe(m: u8) -> String {
        let ctrl = (m & (CTRL | RCTRL) != 0, if cfg!(target_os = "macos") { "Control" } else { "Ctrl" });
        let shift = (m & (SHIFT | RSHIFT) != 0, "Shift");
        let alt = (m & (ALT | RALT) != 0, if cfg!(target_os = "macos") { "Option" } else { "Alt" });
        let win = (m & (WIN | RWIN) != 0, if cfg!(target_os = "macos") { "Cmd" } else { "Win" });
        let order = if cfg!(target_os = "macos") { [ctrl, alt, shift, win] } else { [ctrl, shift, alt, win] };
        order.iter().filter(|(on, _)| *on).map(|(_, name)| *name).collect::<Vec<_>>().join("+")
    }
}

/// HID keyboard usage IDs (page 0x07) used here.
///
/// Identifiants d'usage clavier HID (page 0x07) utilisés ici.
pub mod hid_key {
    pub const A: u8 = 0x04;
    /// F13..=F24 are 0x68..=0x73.
    ///
    /// F13..=F24 correspondent à 0x68..=0x73.
    pub const F13: u8 = 0x68;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedMode {
    Off,
    Backlight,
    Shock,
    Shock2,
    Press,
    BacklightWhite,
}

impl LedMode {
    /// Modes offered to the user (white is a colour, see [`LedColor::White`]).
    ///
    /// Modes proposés à l'utilisateur (le blanc est une couleur, voir [`LedColor::White`]).
    pub const ALL: [LedMode; 5] = [LedMode::Off, LedMode::Backlight, LedMode::Shock, LedMode::Shock2, LedMode::Press];

    pub fn label(self) -> &'static str {
        match self {
            LedMode::Off => crate::tr!("Éteint", "Off"),
            LedMode::Backlight => crate::tr!("Rétroéclairage", "Backlight"),
            LedMode::Shock => crate::tr!("Vague à l'appui", "Wave on press"),
            LedMode::Shock2 => crate::tr!("Vague 2 à l'appui", "Wave 2 on press"),
            LedMode::Press => crate::tr!("À l'appui", "On press"),
            LedMode::BacklightWhite => crate::tr!("Rétroéclairage blanc", "White backlight"),
        }
    }

    /// Whether the mode takes a colour.
    ///
    /// Indique si le mode accepte une couleur.
    pub fn has_color(self) -> bool {
        !matches!(self, LedMode::Off | LedMode::BacklightWhite)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedColor {
    /// Colour nibble 0: white in every mode except "off".
    ///
    /// Quartet de couleur 0 : donne du blanc dans tous les modes sauf « éteint ».
    White = 0,
    Red = 1,
    Orange = 2,
    Yellow = 3,
    Green = 4,
    Cyan = 5,
    Blue = 6,
    Purple = 7,
}

impl LedColor {
    pub const ALL: [LedColor; 8] = [
        LedColor::White,
        LedColor::Red,
        LedColor::Orange,
        LedColor::Yellow,
        LedColor::Green,
        LedColor::Cyan,
        LedColor::Blue,
        LedColor::Purple,
    ];

    pub fn label(self) -> &'static str {
        match self {
            LedColor::White => crate::tr!("Blanc", "White"),
            LedColor::Red => crate::tr!("Rouge", "Red"),
            LedColor::Orange => "Orange",
            LedColor::Yellow => crate::tr!("Jaune", "Yellow"),
            LedColor::Green => crate::tr!("Vert", "Green"),
            LedColor::Cyan => "Cyan",
            LedColor::Blue => crate::tr!("Bleu", "Blue"),
            LedColor::Purple => crate::tr!("Violet", "Purple"),
        }
    }

    pub fn rgb(self) -> [u8; 3] {
        match self {
            LedColor::White => [235, 238, 245],
            LedColor::Red => [230, 60, 60],
            LedColor::Orange => [240, 140, 40],
            LedColor::Yellow => [235, 210, 50],
            LedColor::Green => [60, 200, 90],
            LedColor::Cyan => [50, 200, 220],
            LedColor::Blue => [60, 110, 240],
            LedColor::Purple => [170, 80, 230],
        }
    }
}

/// LED code byte: `(color << 4) | mode`.
///
/// Measured on a 1189:8840 (2026-11-29): with colour nibble 0, mode 0 keeps the previous effect
/// and modes 1 and 5–15 give white. Mode 0 with a non-zero colour (0x10) really switches the LEDs
/// off. No brightness byte was found (byte 11 has no effect).
///
/// Octet de code LED : `(color << 4) | mode`.
///
/// Mesuré sur un 1189:8840 (2026-11-29) : avec le quartet de couleur à 0, le mode 0 conserve
/// l'effet précédent et les modes 1 et 5–15 donnent du blanc. Le mode 0 avec une couleur non nulle
/// (0x10) éteint réellement les LEDs. Aucun octet de luminosité n'a été trouvé (l'octet 11 est sans effet).
pub fn led_code(mode: LedMode, color: LedColor) -> u8 {
    match mode {
        LedMode::Off => 0x10,
        LedMode::BacklightWhite => 0x01,
        LedMode::Backlight => ((color as u8) << 4) | 1,
        LedMode::Shock => ((color as u8) << 4) | 2,
        LedMode::Shock2 => ((color as u8) << 4) | 3,
        LedMode::Press => ((color as u8) << 4) | 4,
    }
}

fn packet(bytes: &[u8]) -> Packet {
    let mut p = [0u8; PACKET_LEN];
    p[..bytes.len()].copy_from_slice(bytes);
    p
}

fn trailer() -> [Packet; 3] {
    [
        packet(&[0x03, 0xaa, 0xaa]),
        packet(&[0x03, 0xfd, 0xfe, 0xff]),
        packet(&[0x03, 0xaa, 0xaa]),
    ]
}

/// One keyboard chord: modifier bits + HID usage (0 = modifiers only).
///
/// Un accord clavier : bits de modificateurs + usage HID (0 = modificateurs seuls).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chord {
    pub modifiers: u8,
    pub key: u8,
}

/// Packets binding `control` on `layer` (0-based) to a sequence of keyboard chords.
///
/// Paquets associant `control` sur la couche `layer` (base 0) à une séquence d'accords clavier.
pub fn bind_keyboard(control: Control, layer: u8, chords: &[Chord]) -> Result<Vec<Packet>> {
    ensure!(layer <= 15, "invalid layer index {layer}");
    ensure!(!chords.is_empty(), "empty key sequence");
    ensure!(chords.len() <= 18, "macro sequence is too long (max 18)");
    let mut msg = vec![0x03, 0xfe, control.protocol_id(), layer + 1, 1, 0, 0, 0, 0, 0];
    msg.push(chords.len() as u8);
    for c in chords {
        msg.push(c.modifiers);
        msg.push(c.key);
    }
    let mut out = vec![packet(&msg)];
    out.extend(trailer());
    Ok(out)
}

/// Packets binding `control` on `layer` to a consumer (media) usage.
///
/// Paquets associant `control` sur la couche `layer` à un usage multimédia (consumer).
pub fn bind_media(control: Control, layer: u8, usage: u16) -> Result<Vec<Packet>> {
    ensure!(layer <= 15, "invalid layer index {layer}");
    let [lo, hi] = usage.to_le_bytes();
    let msg = [0x03, 0xfe, control.protocol_id(), layer + 1, 2, 0, 0, 0, 0, 0, 0, lo, hi];
    let mut out = vec![packet(&msg)];
    out.extend(trailer());
    Ok(out)
}

/// Packets setting the LED mode for `layer` (0..=2).
///
/// Paquets réglant le mode LED de la couche `layer` (0..=2).
pub fn set_led(layer: u8, mode: LedMode, color: LedColor) -> Result<Vec<Packet>> {
    ensure!(layer < 3, "LED layer must be 0-2");
    let msg = [
        0x03,
        0xfe,
        0xb0,
        layer + 1,
        0x08,
        0,
        0,
        0,
        0,
        0,
        0x01,
        0,
        led_code(mode, color),
    ];
    Ok(vec![packet(&msg), packet(&[0x03, 0xfd, 0xfe, 0xff])])
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

/// Hex of a packet without its trailing zeros (for logs).
///
/// Représentation hexadécimale d'un paquet sans ses zéros finaux (pour les journaux).
pub fn hex_trimmed(p: &[u8]) -> String {
    let end = p.iter().rposition(|&b| b != 0).map_or(1, |i| i + 1);
    hex(&p[..end])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::KnobAction;

    fn head(p: &Packet, n: usize) -> &[u8] {
        &p[..n]
    }

    #[test]
    fn modifier_names_follow_the_platform() {
        use modifiers::*;
        let all = CTRL | SHIFT | ALT | WIN;
        if cfg!(target_os = "macos") {
            assert_eq!(describe(all), "Control+Option+Shift+Cmd");
            assert_eq!(describe(WIN), "Cmd");
        } else {
            assert_eq!(describe(all), "Ctrl+Shift+Alt+Win");
            assert_eq!(describe(WIN), "Win");
        }
        assert_eq!(describe(0), "");
    }

    #[test]
    fn ctrl_a_on_first_key() {
        let p = bind_keyboard(
            Control::Key(0),
            0,
            &[Chord { modifiers: modifiers::CTRL, key: hid_key::A }],
        )
        .unwrap();
        assert_eq!(
            head(&p[0], 13),
            &[0x03, 0xfe, 0x01, 0x01, 0x01, 0, 0, 0, 0, 0, 0x01, 0x01, 0x04]
        );
        assert!(p[0][13..].iter().all(|&b| b == 0));
        assert_eq!(p.len(), 4);
        assert_eq!(head(&p[1], 3), &[0x03, 0xaa, 0xaa]);
        assert_eq!(head(&p[2], 4), &[0x03, 0xfd, 0xfe, 0xff]);
        assert_eq!(head(&p[3], 3), &[0x03, 0xaa, 0xaa]);
    }

    #[test]
    fn volume_up_media() {
        let p = bind_media(Control::Key(1), 0, 0xe9).unwrap();
        assert_eq!(
            head(&p[0], 13),
            &[0x03, 0xfe, 0x02, 0x01, 0x02, 0, 0, 0, 0, 0, 0x00, 0xe9, 0x00]
        );
    }

    #[test]
    fn knob_ids() {
        assert_eq!(Control::Knob(0, KnobAction::Ccw).protocol_id(), 16);
        assert_eq!(Control::Knob(0, KnobAction::Press).protocol_id(), 17);
        assert_eq!(Control::Knob(0, KnobAction::Cw).protocol_id(), 18);
        assert_eq!(Control::Knob(1, KnobAction::Ccw).protocol_id(), 19);
        assert_eq!(Control::Knob(1, KnobAction::Cw).protocol_id(), 21);
        assert_eq!(Control::Key(11).protocol_id(), 12);
    }

    #[test]
    fn led_codes() {
        assert_eq!(led_code(LedMode::Backlight, LedColor::Cyan), 0x51);
        assert_eq!(led_code(LedMode::BacklightWhite, LedColor::Red), 0x01);
        assert_eq!(led_code(LedMode::Backlight, LedColor::Red), 0x11);
        assert_eq!(led_code(LedMode::Backlight, LedColor::Blue), 0x61);
        assert_eq!(led_code(LedMode::Shock, LedColor::Red), 0x12);
        assert_eq!(led_code(LedMode::Shock2, LedColor::Green), 0x43);
        assert_eq!(led_code(LedMode::Press, LedColor::Purple), 0x74);
        assert_eq!(led_code(LedMode::Off, LedColor::Purple), 0x10);
        assert_eq!(led_code(LedMode::Off, LedColor::White), 0x10);
        assert_eq!(led_code(LedMode::Backlight, LedColor::White), 0x01);
        assert_eq!(led_code(LedMode::Shock, LedColor::White), 0x02);
    }

    #[test]
    fn led_packet() {
        let p = set_led(0, LedMode::Backlight, LedColor::Cyan).unwrap();
        assert_eq!(
            head(&p[0], 13),
            &[0x03, 0xfe, 0xb0, 0x01, 0x08, 0, 0, 0, 0, 0, 0x01, 0x00, 0x51]
        );
        assert_eq!(head(&p[1], 4), &[0x03, 0xfd, 0xfe, 0xff]);
        assert!(set_led(3, LedMode::Off, LedColor::Red).is_err());
    }
}
