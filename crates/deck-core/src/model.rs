//! Physical controls of the deck (12 keys + 2 clickable knobs).
//!
//! Commandes physiques du deck (12 touches + 2 potentiomètres cliquables).

use std::fmt;

use serde::{Deserialize, Serialize};

pub const KEY_COUNT: u8 = 12;
pub const KNOB_COUNT: u8 = 2;
pub const COLUMNS: u8 = 3;
pub const ROWS: u8 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum KnobAction {
    Ccw = 0,
    Press = 1,
    Cw = 2,
}

impl KnobAction {
    pub const ALL: [KnobAction; 3] = [KnobAction::Ccw, KnobAction::Press, KnobAction::Cw];

    pub fn label(self) -> &'static str {
        match self {
            KnobAction::Ccw => crate::tr!("◀ gauche", "◀ left"),
            KnobAction::Press => crate::tr!("⏺ clic", "⏺ press"),
            KnobAction::Cw => crate::tr!("▶ droite", "▶ right"),
        }
    }
}

/// A physical input of the deck.
///
/// Une entrée physique du deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Control {
    /// Key index 0..12, row-major (top-left = 0, top-right = 2, bottom-right = 11).
    ///
    /// Indice de touche 0..12, ligne par ligne (haut-gauche = 0, haut-droite = 2, bas-droite = 11).
    Key(u8),
    /// Knob index 0..2 (0 = left, 1 = right) and the action.
    ///
    /// Indice de potentiomètre 0..2 (0 = gauche, 1 = droite) et action associée.
    Knob(u8, KnobAction),
}

impl Control {
    /// All 18 inputs: 12 keys then, per knob, CCW / press / CW.
    ///
    /// Les 18 entrées : 12 touches puis, par potentiomètre, anti-horaire / clic / horaire.
    pub fn all() -> Vec<Control> {
        let mut v: Vec<Control> = (0..KEY_COUNT).map(Control::Key).collect();
        for k in 0..KNOB_COUNT {
            for a in KnobAction::ALL {
                v.push(Control::Knob(k, a));
            }
        }
        v
    }

    /// Key identifier used by the CH57x 884x programming protocol.
    ///
    /// Identifiant de commande utilisé par le protocole de programmation CH57x 884x.
    pub fn protocol_id(self) -> u8 {
        match self {
            Control::Key(n) => n + 1,
            Control::Knob(n, a) => 16 + 3 * n + a as u8,
        }
    }

    /// True for inputs that have a held state (keys and knob clicks).
    ///
    /// Vrai pour les entrées ayant un état maintenu (touches et clics de potentiomètre).
    pub fn is_holdable(self) -> bool {
        !matches!(self, Control::Knob(_, KnobAction::Ccw | KnobAction::Cw))
    }
}

impl fmt::Display for Control {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Control::Key(n) => write!(f, "{} {}", crate::tr!("Touche", "Key"), n + 1),
            Control::Knob(n, a) => write!(f, "{} {} {}", crate::tr!("Pot.", "Knob"), n + 1, a.label()),
        }
    }
}
