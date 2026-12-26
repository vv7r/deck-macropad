//! User configuration, stored as TOML in %APPDATA%\deck\config.toml.

use std::path::PathBuf;

use anyhow::{Context, Result};
use deck_core::mapping::{control_of, signatures_of, Mapping, Signature};
use deck_core::model::{Control, KEY_COUNT, KNOB_COUNT};
use deck_core::protocol::{LedColor, LedMode};
use serde::{Deserialize, Serialize};

use crate::shortcut::Shortcut;

pub type Rgb = [u8; 3];

/// What a key does. New kinds of action are added here (the app is meant to grow).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum KeyAction {
    #[default]
    None,
    Sound {
        path: PathBuf,
        /// 0.0 ..= 1.0, multiplied by the global sound volume.
        volume: f32,
        /// Repeat until the key is pressed again.
        #[serde(default)]
        looping: bool,
        /// Stop every other sound before playing this one.
        #[serde(default)]
        stop_others: bool,
    },
    Shortcut {
        shortcut: Shortcut,
    },
    StopSounds,
    /// Start an application, open a file / shortcut / URL (ShellExecute "open").
    Launch {
        path: PathBuf,
        #[serde(default)]
        args: String,
    },
    /// Switch profile: `None` = next profile, `Some(i)` = profile `i`.
    SwitchProfile {
        #[serde(default)]
        target: Option<usize>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct KeyConfig {
    /// Optional custom name shown on the key.
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub action: KeyAction,
}

impl KeyConfig {
    /// Short text drawn on the key.
    pub fn caption(&self) -> String {
        if !self.label.is_empty() {
            return self.label.clone();
        }
        match &self.action {
            KeyAction::None => String::new(),
            KeyAction::Sound { path, .. } => path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            KeyAction::Shortcut { shortcut } if shortcut.is_set() => shortcut.to_string(),
            KeyAction::Shortcut { .. } => "—".into(),
            KeyAction::StopSounds => tr!("Stop", "Stop").into(),
            KeyAction::Launch { path, .. } => path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned()),
            KeyAction::SwitchProfile { target: None } => tr!("Profil suivant", "Next profile").into(),
            KeyAction::SwitchProfile { target: Some(i) } => trf!("Profil {}", "Profile {}", i + 1),
        }
    }

    pub fn icon(&self) -> &'static str {
        match self.action {
            KeyAction::None => "",
            KeyAction::Sound { .. } => crate::ui::theme::icon::VOLUME,
            KeyAction::Shortcut { .. } => crate::ui::theme::icon::KEYBOARD,
            KeyAction::StopSounds => crate::ui::theme::icon::STOP,
            KeyAction::Launch { .. } => crate::ui::theme::icon::LAUNCH,
            KeyAction::SwitchProfile { .. } => crate::ui::theme::icon::PROFILE,
        }
    }
}

/// Something whose volume a knob controls.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TargetKind {
    /// Whatever Windows currently uses as default output.
    DefaultOutput,
    /// A specific output device (IMMDevice id).
    Output { id: String, name: String },
    /// All audio sessions of an executable (lower-case file name, e.g. "discord.exe").
    App { exe: String, name: String },
}

impl TargetKind {
    pub fn name(&self) -> String {
        match self {
            TargetKind::DefaultOutput => tr!("Sortie par défaut", "Default output").into(),
            TargetKind::Output { name, .. } => name.clone(),
            TargetKind::App { name, .. } => name.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub kind: TargetKind,
    /// Colour of the knob ring / overlay while this target is selected.
    pub color: Rgb,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KnobConfig {
    /// What the knob drives. Missing in old configs: chosen in `Config::normalize`.
    #[serde(default)]
    pub mode: Option<KnobMode>,
    /// Outputs cycled by a click (mode `Outputs`).
    pub targets: Vec<Target>,
    /// Volume change per notch, in percent.
    pub step_percent: f32,
}

/// How a knob behaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KnobMode {
    /// Volume of one application; a click moves to the next application currently playing sound.
    Apps,
    /// Volume of an output; a click switches Windows to the next output of the list.
    Outputs,
}

impl KnobMode {
    pub const ALL: [KnobMode; 2] = [KnobMode::Apps, KnobMode::Outputs];
}

impl KnobConfig {
    pub fn mode(&self) -> KnobMode {
        self.mode.unwrap_or(KnobMode::Outputs)
    }
}

impl Default for KnobConfig {
    fn default() -> Self {
        Self {
            mode: Some(KnobMode::Outputs),
            targets: vec![Target { kind: TargetKind::DefaultOutput, color: PALETTE[3] }],
            step_percent: 2.0,
        }
    }
}

/// Stable colour of an application (same app → same colour everywhere).
pub fn app_color(exe: &str) -> Rgb {
    let mut h: u32 = 0x811c_9dc5;
    for b in exe.bytes() {
        h = (h ^ b as u32).wrapping_mul(0x0100_0193);
    }
    PALETTE[h as usize % PALETTE.len()]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Anchor {
    TopLeft,
    TopCenter,
    TopRight,
    Center,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl Anchor {
    pub const ALL: [Anchor; 7] = [
        Anchor::TopLeft,
        Anchor::TopCenter,
        Anchor::TopRight,
        Anchor::Center,
        Anchor::BottomLeft,
        Anchor::BottomCenter,
        Anchor::BottomRight,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Anchor::TopLeft => tr!("En haut à gauche", "Top left"),
            Anchor::TopCenter => tr!("En haut au centre", "Top centre"),
            Anchor::TopRight => tr!("En haut à droite", "Top right"),
            Anchor::Center => tr!("Centre", "Centre"),
            Anchor::BottomLeft => tr!("En bas à gauche", "Bottom left"),
            Anchor::BottomCenter => tr!("En bas au centre", "Bottom centre"),
            Anchor::BottomRight => tr!("En bas à droite", "Bottom right"),
        }
    }
    /// (x, y) fractions of the free space.
    pub fn fractions(self) -> (f32, f32) {
        match self {
            Anchor::TopLeft => (0.0, 0.0),
            Anchor::TopCenter => (0.5, 0.0),
            Anchor::TopRight => (1.0, 0.0),
            Anchor::Center => (0.5, 0.5),
            Anchor::BottomLeft => (0.0, 1.0),
            Anchor::BottomCenter => (0.5, 1.0),
            Anchor::BottomRight => (1.0, 1.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverlayConfig {
    pub enabled: bool,
    pub anchor: Anchor,
    /// Offset from the anchor, in logical pixels (positive = towards the screen centre).
    pub margin_x: i32,
    pub margin_y: i32,
    /// 0.1 ..= 1.0
    pub opacity: f32,
    pub duration_ms: u32,
    /// 0.6 ..= 2.0
    pub scale: f32,
    /// Show on the screen of the active window (true) or the primary screen (false).
    pub follow_active_screen: bool,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            anchor: Anchor::BottomCenter,
            margin_x: 0,
            margin_y: 80,
            opacity: 0.9,
            duration_ms: 1500,
            scale: 1.0,
            follow_active_screen: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoundConfig {
    /// IMMDevice id of the output used for all sounds; None = Windows default output.
    pub output_id: Option<String>,
    pub output_name: Option<String>,
    /// Global sound volume, 0.0 ..= 1.0.
    pub volume: f32,
    /// Pressing a key whose sound is still playing restarts it instead of overlapping.
    pub restart_if_playing: bool,
    /// Sound library ("Sons" page): files added by the user, shared by all profiles.
    #[serde(default)]
    pub library: Vec<PathBuf>,
}

impl Default for SoundConfig {
    fn default() -> Self {
        Self { output_id: None, output_name: None, volume: 0.8, restart_if_playing: true, library: Vec::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LedConfig {
    /// Original-firmware modes (used when the deck runs the vendor firmware).
    pub mode: LedModeCfg,
    pub color: LedColorCfg,
    /// Another program drives the deck's LEDs: Deck sends them no effect and no volume bar. It only
    /// keeps the press effect, which the custom firmware draws over whatever the LEDs show. Other
    /// apps may read this key in config.toml.
    ///
    /// Un autre programme gère les LED du deck : Deck ne leur envoie ni effet ni barre de volume. Il ne
    /// garde que l'effet à l'appui, que le firmware maison dessine par-dessus ce qu'elles affichent.
    /// D'autres applis peuvent lire cette clé dans config.toml.
    #[serde(default)]
    pub external: bool,
    /// Effects of the custom deck firmware.
    #[serde(default)]
    pub fx: FxConfig,
}

impl Default for LedConfig {
    fn default() -> Self {
        Self { mode: LedModeCfg::Backlight, color: LedColorCfg::Green, external: false, fx: FxConfig::default() }
    }
}

/// Lighting of the custom deck firmware (hardware/firmware).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FxConfig {
    /// Base effect.
    pub effect: FxEffect,
    pub color: Rgb,
    /// Second colour (gradient).
    pub color2: Rgb,
    /// Third colour (gradient, when `gradient_three`).
    pub color3: Rgb,
    pub gradient_three: bool,
    /// Gradient direction in degrees, as seen on screen (0 = left to right, 90 = top to bottom).
    pub gradient_angle: u16,
    /// Own colours of the breathing and twinkle effects, and first gradient colour (`color` is
    /// the static effect's). Older settings had one colour shared by all of them.
    pub breath_color: Rgb,
    pub twinkle_color: Rgb,
    pub gradient_color1: Rgb,
    /// The colours above were filled from the old shared colour (false in older settings files).
    #[serde(default)]
    pub colors_split: bool,
    /// Fire: embers (dim) and flames (bright) colours.
    pub fire_ember: Rgb,
    pub fire_flame: Rgb,
    /// 1..=255.
    pub speed: u8,
    /// 0..=255.
    pub brightness: u8,
    /// Per-key colours (effect `PerKey`), indexed by physical key (portrait reading order).
    pub key_colors: Vec<Rgb>,
    /// Effect drawn over the base when a key is pressed.
    pub press: FxPress,
    pub press_color: Rgb,
    /// Duration of the press effect, in tenths of a second (2..=100).
    pub press_tenths: u8,
    /// Brightness of the press effect (the base effect has its own).
    pub press_brightness: u8,
    /// End of the press effect: fade out (true) or stay lit then switch off at once.
    pub press_fade: bool,
    /// Show the volume level on the keys while turning a knob.
    pub volume_on_keys: bool,
    /// Volume bar in the colour of the knob's target (else `volume_color`).
    pub volume_target_color: bool,
    pub volume_color: Rgb,
    /// Brightness of the volume bar (firmware ≥ 1.4 shows it as sent).
    pub volume_brightness: u8,
    /// How long the volume bar stays after the last notch, in ms (firmware ≥ 1.4).
    pub volume_hold_ms: u16,
}

/// Press effect, its colour, duration, brightness and end (see [`FxConfig::press_part`]).
///
/// Effet à l'appui, sa couleur, sa durée, sa luminosité et sa fin (voir [`FxConfig::press_part`]).
pub type PressPart = (FxPress, Rgb, u8, u8, bool);

impl Default for FxConfig {
    fn default() -> Self {
        Self {
            effect: FxEffect::Static,
            color: [255, 0, 0],
            color2: [0, 60, 255],
            color3: [0, 255, 40],
            gradient_three: false,
            gradient_angle: 0,
            breath_color: [255, 0, 0],
            twinkle_color: [255, 255, 255],
            gradient_color1: [255, 0, 0],
            colors_split: true,
            fire_ember: [255, 0, 0],
            fire_flame: [255, 200, 0],
            speed: 128,
            brightness: 200,
            key_colors: vec![[0, 60, 255]; 12],
            press: FxPress::None,
            press_color: [255, 255, 255],
            press_tenths: 10,
            press_brightness: 255,
            press_fade: true,
            volume_on_keys: true,
            volume_target_color: true,
            volume_color: [255, 255, 255],
            volume_brightness: 200,
            volume_hold_ms: 3000,
        }
    }
}

impl FxConfig {
    /// Old configs: "à l'appui" / "onde" were base effects, now they are press effects.
    pub fn migrate(&mut self) {
        // One colour per effect: each one starts from the old shared colour.
        if !self.colors_split {
            self.breath_color = self.color;
            self.twinkle_color = self.color;
            self.gradient_color1 = self.color;
            self.colors_split = true;
        }
        let press = match self.effect {
            FxEffect::Reactive => FxPress::Flash,
            FxEffect::Ripple => FxPress::Ripple,
            _ => return,
        };
        self.press = press;
        self.press_color = self.color;
        self.effect = FxEffect::Off;
    }

    /// Colour of the current background effect (static, breathing, twinkle; gradient: colour 1).
    pub fn effect_color(&self) -> Rgb {
        match self.effect {
            FxEffect::Breath => self.breath_color,
            FxEffect::Twinkle => self.twinkle_color,
            FxEffect::Gradient => self.gradient_color1,
            _ => self.color,
        }
    }

    /// Setting of [`Self::effect_color`].
    pub fn effect_color_mut(&mut self) -> &mut Rgb {
        match self.effect {
            FxEffect::Breath => &mut self.breath_color,
            FxEffect::Twinkle => &mut self.twinkle_color,
            FxEffect::Gradient => &mut self.gradient_color1,
            _ => &mut self.color,
        }
    }

    /// Settings of the press effect alone, the only ones used while another program drives the LEDs.
    ///
    /// Réglages du seul effet à l'appui, les seuls utilisés quand un autre programme gère les LED.
    pub fn press_part(&self) -> PressPart {
        (self.press, self.press_color, self.press_tenths, self.press_brightness, self.press_fade)
    }

    pub fn params(&self) -> deck_core::firmware::EffectParams {
        // The firmware's fire blends its two colours.
        let (rgb, rgb2) = match self.effect {
            FxEffect::Fire => (self.fire_ember, self.fire_flame),
            _ => (self.effect_color(), self.color2),
        };
        deck_core::firmware::EffectParams {
            effect: self.effect.proto(),
            speed: self.speed,
            brightness: self.brightness,
            rgb,
            rgb2,
            press: self.press.proto(),
            press_rgb: self.press_color,
            press_tenths: self.press_tenths,
            press_brightness: self.press_brightness,
            press_immediate: !self.press_fade,
        }
    }

    /// Gradient colour of each physical key (portrait reading order), for the given orientation:
    /// the angle is measured on screen, as the user sees the deck.
    pub fn gradient_colors(&self, o: Orientation) -> Vec<Rgb> {
        let (w, h) = (20.0f32, 30.0f32);
        let pos: Vec<(f32, f32)> = (0..12)
            .map(|k| {
                let (x, y) = ((k % 3) as f32 * 10.0, (k / 3) as f32 * 10.0);
                match o {
                    Orientation::Portrait => (x, y),
                    Orientation::PaysageGauche => (y, w - x),
                    Orientation::PaysageDroite => (h - y, x),
                    Orientation::PortraitInverse => (w - x, h - y),
                }
            })
            .collect();
        let a = (self.gradient_angle as f32).to_radians();
        let proj: Vec<f32> = pos.iter().map(|(x, y)| x * a.cos() + y * a.sin()).collect();
        let (lo, hi) = proj.iter().fold((f32::MAX, f32::MIN), |(l, h), &v| (l.min(v), h.max(v)));
        let mix = |c1: Rgb, c2: Rgb, t: f32| -> Rgb {
            std::array::from_fn(|i| (c1[i] as f32 + (c2[i] as f32 - c1[i] as f32) * t).round() as u8)
        };
        proj.iter()
            .map(|&v| {
                let t = if hi - lo > 1e-3 { (v - lo) / (hi - lo) } else { 0.0 };
                if !self.gradient_three {
                    mix(self.gradient_color1, self.color2, t)
                } else if t < 0.5 {
                    mix(self.gradient_color1, self.color2, t * 2.0)
                } else {
                    mix(self.color2, self.color3, t * 2.0 - 1.0)
                }
            })
            .collect()
    }
}

/// Colour presets tuned for the deck's LEDs (the firmware applies a gamma curve, so what the
/// screen shows is what the keys show): (French name, English name, colour).
pub const FX_PRESETS: [(&str, &str, Rgb); 9] = [
    ("Blanc", "White", [255, 255, 255]),
    ("Rouge", "Red", [255, 0, 0]),
    ("Orange", "Orange", [255, 90, 0]),
    ("Jaune", "Yellow", [255, 200, 0]),
    ("Vert", "Green", [0, 255, 40]),
    ("Cyan", "Cyan", [0, 220, 255]),
    ("Bleu", "Blue", [0, 60, 255]),
    ("Violet", "Purple", [150, 0, 255]),
    ("Rose", "Pink", [255, 0, 140]),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FxEffect {
    Off,
    Static,
    PerKey,
    Gradient,
    Rainbow,
    Cycle,
    Breath,
    Twinkle,
    Fire,
    /// Old configs only (see [`FxConfig::migrate`]).
    Reactive,
    /// Old configs only.
    Ripple,
}

impl FxEffect {
    pub const ALL: [FxEffect; 9] = [
        FxEffect::Off,
        FxEffect::Static,
        FxEffect::PerKey,
        FxEffect::Gradient,
        FxEffect::Rainbow,
        FxEffect::Cycle,
        FxEffect::Breath,
        FxEffect::Twinkle,
        FxEffect::Fire,
    ];

    pub fn proto(self) -> deck_core::firmware::Effect {
        use deck_core::firmware::Effect as E;
        match self {
            FxEffect::Off => E::Off,
            FxEffect::Static => E::Static,
            FxEffect::PerKey => E::PerKey,
            FxEffect::Gradient => E::Gradient,
            FxEffect::Rainbow => E::Rainbow,
            FxEffect::Cycle => E::Cycle,
            FxEffect::Breath => E::Breath,
            FxEffect::Twinkle => E::Twinkle,
            FxEffect::Fire => E::Fire,
            FxEffect::Reactive => E::Reactive,
            FxEffect::Ripple => E::Ripple,
        }
    }

    /// (title, subtitle) for the effect cards.
    pub fn labels(self) -> (&'static str, &'static str) {
        match self {
            FxEffect::Off => (tr!("Éteint", "Off"), tr!("Seulement l'appui", "Press effect only")),
            FxEffect::Static => (tr!("Fixe", "Static"), tr!("Une couleur", "One colour")),
            FxEffect::PerKey => (tr!("Par touche", "Per key"), tr!("Couleur de chaque touche", "A colour per key")),
            FxEffect::Gradient => (tr!("Dégradé", "Gradient"), tr!("De la couleur 1 à la 2", "From colour 1 to 2")),
            FxEffect::Rainbow => (tr!("Arc-en-ciel", "Rainbow"), tr!("Vague de couleurs", "Wave of colours")),
            FxEffect::Cycle => (tr!("Cycle", "Cycle"), tr!("Toutes ensemble", "All together")),
            FxEffect::Breath => (tr!("Respiration", "Breathing"), tr!("Pulsation douce", "Slow pulse")),
            FxEffect::Twinkle => (tr!("Étoiles", "Twinkle"), tr!("Scintillement", "Random sparks")),
            FxEffect::Fire => (tr!("Feu", "Fire"), tr!("Flammes", "Flames")),
            FxEffect::Reactive => (tr!("À l'appui", "On press"), tr!("", "")),
            FxEffect::Ripple => (tr!("Onde", "Ripple"), tr!("", "")),
        }
    }

    /// Takes the single "couleur du fond" setting.
    pub fn has_color(self) -> bool {
        matches!(self, FxEffect::Static | FxEffect::Breath | FxEffect::Twinkle)
    }

    pub fn has_speed(self) -> bool {
        matches!(self, FxEffect::Rainbow | FxEffect::Cycle | FxEffect::Breath | FxEffect::Twinkle | FxEffect::Fire)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FxPress {
    None,
    Flash,
    Ripple,
    Cross,
    Rainbow,
}

impl FxPress {
    pub const ALL: [FxPress; 5] = [FxPress::None, FxPress::Flash, FxPress::Ripple, FxPress::Cross, FxPress::Rainbow];

    pub fn proto(self) -> deck_core::firmware::Press {
        use deck_core::firmware::Press as P;
        match self {
            FxPress::None => P::None,
            FxPress::Flash => P::Flash,
            FxPress::Ripple => P::Ripple,
            FxPress::Cross => P::Cross,
            FxPress::Rainbow => P::Rainbow,
        }
    }

    pub fn labels(self) -> (&'static str, &'static str) {
        match self {
            FxPress::None => (tr!("Rien", "None"), tr!("Pas d'effet", "No effect")),
            FxPress::Flash => (tr!("Éclat", "Flash"), tr!("La touche s'allume", "The key lights up")),
            FxPress::Ripple => (tr!("Onde", "Ripple"), tr!("Un anneau part", "A ring spreads")),
            FxPress::Cross => (tr!("Croix", "Cross"), tr!("Ligne et colonne", "Row and column")),
            FxPress::Rainbow => (tr!("Arc-en-ciel", "Rainbow"), tr!("Toutes les couleurs", "Every colour")),
        }
    }

    pub fn has_color(self) -> bool {
        matches!(self, FxPress::Flash | FxPress::Ripple | FxPress::Cross)
    }
}

/// Serializable mirrors of the protocol LED enums.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LedModeCfg {
    Off,
    Backlight,
    Shock,
    Shock2,
    Press,
    BacklightWhite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LedColorCfg {
    White,
    Red,
    Orange,
    Yellow,
    Green,
    Cyan,
    Blue,
    Purple,
}

impl LedModeCfg {
    /// Modes offered in the UI (`BacklightWhite` only survives in old config files).
    pub const ALL: [LedModeCfg; 5] =
        [LedModeCfg::Off, LedModeCfg::Backlight, LedModeCfg::Shock, LedModeCfg::Shock2, LedModeCfg::Press];
    pub fn proto(self) -> LedMode {
        match self {
            LedModeCfg::Off => LedMode::Off,
            LedModeCfg::Backlight => LedMode::Backlight,
            LedModeCfg::Shock => LedMode::Shock,
            LedModeCfg::Shock2 => LedMode::Shock2,
            LedModeCfg::Press => LedMode::Press,
            LedModeCfg::BacklightWhite => LedMode::BacklightWhite,
        }
    }
}

impl LedColorCfg {
    pub const ALL: [LedColorCfg; 8] = [
        LedColorCfg::White,
        LedColorCfg::Red,
        LedColorCfg::Orange,
        LedColorCfg::Yellow,
        LedColorCfg::Green,
        LedColorCfg::Cyan,
        LedColorCfg::Blue,
        LedColorCfg::Purple,
    ];
    pub fn proto(self) -> LedColor {
        match self {
            LedColorCfg::White => LedColor::White,
            LedColorCfg::Red => LedColor::Red,
            LedColorCfg::Orange => LedColor::Orange,
            LedColorCfg::Yellow => LedColor::Yellow,
            LedColorCfg::Green => LedColor::Green,
            LedColorCfg::Cyan => LedColor::Cyan,
            LedColorCfg::Blue => LedColor::Blue,
            LedColorCfg::Purple => LedColor::Purple,
        }
    }
}

/// Appearance of the settings window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct UiConfig {
    #[serde(default)]
    pub theme: crate::ui::theme::ThemeId,
    #[serde(default)]
    pub orientation: Orientation,
    /// Interface language; None = the language of Windows.
    #[serde(default)]
    pub language: Option<crate::i18n::Lang>,
    /// Version of the interface design the settings were last migrated to.
    #[serde(default)]
    pub design: u8,
}

/// How the deck sits on the desk (display only: keys keep their physical identity).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Orientation {
    #[default]
    Portrait,
    /// Rotated a quarter turn to the left: knobs on the left.
    PaysageGauche,
    /// Rotated a quarter turn to the right: knobs on the right.
    PaysageDroite,
    /// Upside down: knobs at the bottom.
    PortraitInverse,
}

impl Orientation {
    pub const ALL: [Orientation; 4] =
        [Orientation::Portrait, Orientation::PortraitInverse, Orientation::PaysageGauche, Orientation::PaysageDroite];

    pub fn label(self) -> &'static str {
        match self {
            Orientation::Portrait => "Portrait",
            Orientation::PaysageGauche => tr!("Paysage", "Landscape"),
            Orientation::PaysageDroite => tr!("Paysage", "Landscape"),
            Orientation::PortraitInverse => tr!("Portrait inversé", "Upside down"),
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            Orientation::Portrait => tr!("Potentiomètres en haut", "Knobs on top"),
            Orientation::PaysageGauche => tr!("Potentiomètres à gauche", "Knobs on the left"),
            Orientation::PaysageDroite => tr!("Potentiomètres à droite", "Knobs on the right"),
            Orientation::PortraitInverse => tr!("Potentiomètres en bas", "Knobs at the bottom"),
        }
    }

    pub fn is_landscape(self) -> bool {
        matches!(self, Orientation::PaysageGauche | Orientation::PaysageDroite)
    }

    /// Number shown for physical key `k` (0..12, portrait row-major): reading order of the
    /// keys as they sit on the desk (left to right, then top to bottom).
    pub fn key_number(self, k: u8) -> u8 {
        let (r, c) = (k / 3, k % 3);
        match self {
            Orientation::Portrait => k + 1,
            // Landscape: 4 columns x 3 rows.
            Orientation::PaysageGauche => (2 - c) * 4 + r + 1,
            Orientation::PaysageDroite => c * 4 + (3 - r) + 1,
            // Upside down: 3 columns x 4 rows, both reversed.
            Orientation::PortraitInverse => (3 - r) * 3 + (2 - c) + 1,
        }
    }

    /// Where knob `n` (0 = left in portrait) sits.
    pub fn knob_place(self, n: u8) -> &'static str {
        match (self, n) {
            (Orientation::Portrait, 0) => tr!("de gauche", "left"),
            (Orientation::Portrait, _) => tr!("de droite", "right"),
            (Orientation::PaysageGauche, 0) => tr!("du bas", "bottom"),
            (Orientation::PaysageGauche, _) => tr!("du haut", "top"),
            (Orientation::PaysageDroite, 0) => tr!("du haut", "top"),
            (Orientation::PaysageDroite, _) => tr!("du bas", "bottom"),
            (Orientation::PortraitInverse, 0) => tr!("de droite", "right"),
            (Orientation::PortraitInverse, _) => tr!("de gauche", "left"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MappingEntry {
    pub control: Control,
    pub signature: Signature,
}

/// A named set of key actions and knob roles.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub keys: Vec<KeyConfig>,
    pub knobs: Vec<KnobConfig>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Config {
    /// Keys and knobs of the ACTIVE profile (the working copy everything reads).
    pub keys: Vec<KeyConfig>,
    pub knobs: Vec<KnobConfig>,
    /// All profiles; the active one is refreshed from `keys`/`knobs` when saving or switching.
    #[serde(default)]
    pub profiles: Vec<Profile>,
    #[serde(default)]
    pub active_profile: usize,
    #[serde(default)]
    pub overlay: OverlayConfig,
    #[serde(default)]
    pub sound: SoundConfig,
    #[serde(default)]
    pub led: LedConfig,
    #[serde(default)]
    pub ui: UiConfig,
    /// How deck reports map to controls. Default: the codes written by the app (`mapping::code_of`).
    #[serde(default = "default_mapping")]
    pub mapping: Vec<MappingEntry>,
}

fn default_mapping() -> Vec<MappingEntry> {
    let entries = |control| signatures_of(control).into_iter().map(move |signature| MappingEntry { control, signature });
    Control::all().into_iter().flat_map(entries).collect()
}

impl Default for Config {
    fn default() -> Self {
        let mut c = Self {
            keys: vec![KeyConfig::default(); KEY_COUNT as usize],
            // Left knob: applications. Right knob: outputs.
            knobs: vec![
                KnobConfig { mode: Some(KnobMode::Apps), targets: Vec::new(), ..KnobConfig::default() },
                KnobConfig {
                    mode: Some(KnobMode::Outputs),
                    targets: vec![Target { kind: TargetKind::DefaultOutput, color: PALETTE[1] }],
                    ..KnobConfig::default()
                },
            ],
            overlay: OverlayConfig::default(),
            sound: SoundConfig::default(),
            led: LedConfig::default(),
            ui: UiConfig::default(),
            mapping: default_mapping(),
            profiles: Vec::new(),
            active_profile: 0,
        };
        c.normalize();
        c
    }
}

/// Distinct colours offered for knob targets.
pub const PALETTE: [Rgb; 8] = [
    [80, 160, 255],
    [255, 120, 60],
    [170, 90, 240],
    [60, 210, 110],
    [240, 200, 60],
    [240, 80, 140],
    [60, 210, 220],
    [220, 220, 230],
];

impl Config {
    pub fn path() -> PathBuf {
        #[cfg(windows)]
        {
            let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
            base.join("deck").join("config.toml")
        }
        #[cfg(target_os = "macos")]
        {
            let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
            home.join("Library").join("Application Support").join("deck").join("config.toml")
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let base = std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
                .unwrap_or_else(|| PathBuf::from("."));
            base.join("deck").join("config.toml")
        }
    }

    pub fn load() -> (Self, Option<String>) {
        let path = Self::path();
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Self::default(), None),
            Err(e) => {
                // The file exists but cannot be read: keep a copy before it is replaced.
                // Le fichier existe mais ne se lit pas : on en garde une copie avant qu'il soit remplacé.
                let _ = std::fs::copy(&path, path.with_extension("toml.bak"));
                return (Self::default(), Some(format!("config illisible (copie en .bak) : {e}")));
            }
        };
        match toml::from_str::<Config>(&text) {
            Ok(mut c) => {
                c.normalize();
                // Last configuration that loaded fine, to recover from a bad change.
                // Dernière configuration chargée sans erreur, pour revenir en arrière après un mauvais changement.
                let prev = path.with_extension("prev.toml");
                if std::fs::read_to_string(&prev).ok().as_deref() != Some(text.as_str()) {
                    let _ = std::fs::write(&prev, &text);
                }
                (c, None)
            }
            Err(e) => {
                // Keep the broken file for the user, start from defaults.
                let _ = std::fs::copy(&path, path.with_extension("toml.bak"));
                (Self::default(), Some(format!("config illisible (copie en .bak) : {e}")))
            }
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut copy = self.clone();
        copy.store_active();
        let text = toml::to_string_pretty(&copy)?;
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text).context("écriture de la config")?;
        std::fs::rename(&tmp, &path).context("remplacement de la config")?;
        Ok(())
    }

    /// Give `color` to every target `kind` on every knob (one output = one colour everywhere).
    pub fn set_target_color(&mut self, kind: &TargetKind, color: Rgb) {
        for t in self.knobs.iter_mut().flat_map(|k| k.targets.iter_mut()) {
            if &t.kind == kind {
                t.color = color;
            }
        }
    }

    /// Same target on several knobs: all take the colour it has on the first knob.
    fn unify_target_colors(knobs: &mut [KnobConfig]) {
        let mut seen: Vec<(TargetKind, Rgb)> = Vec::new();
        for t in knobs.iter_mut().flat_map(|k| k.targets.iter_mut()) {
            match seen.iter().find(|(k, _)| *k == t.kind) {
                Some((_, c)) => t.color = *c,
                None => seen.push((t.kind.clone(), t.color)),
            }
        }
    }

    /// Swap two keys of the active profile (action, name and per-key LED colour).
    pub fn swap_keys(&mut self, a: usize, b: usize) {
        if a == b || a >= self.keys.len() || b >= self.keys.len() {
            return;
        }
        self.keys.swap(a, b);
        if a < self.led.fx.key_colors.len() && b < self.led.fx.key_colors.len() {
            self.led.fx.key_colors.swap(a, b);
        }
    }

    /// Every sound file known: the library plus the files used by keys in any profile.
    pub fn all_sounds(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = self.sound.library.clone();
        let keys = self.keys.iter().chain(self.profiles.iter().flat_map(|p| p.keys.iter()));
        for k in keys {
            if let KeyAction::Sound { path, .. } = &k.action {
                if !path.as_os_str().is_empty() && !out.contains(path) {
                    out.push(path.clone());
                }
            }
        }
        out
    }

    /// Copy the working keys/knobs into the active profile.
    pub fn store_active(&mut self) {
        if let Some(p) = self.profiles.get_mut(self.active_profile) {
            p.keys = self.keys.clone();
            p.knobs = self.knobs.clone();
        }
    }

    pub fn profile_name(&self) -> &str {
        self.profiles.get(self.active_profile).map_or(tr!("Principal", "Main"), |p| p.name.as_str())
    }

    /// Make profile `i` active (the current one is stored first).
    pub fn switch_profile(&mut self, i: usize) {
        if i >= self.profiles.len() || i == self.active_profile {
            return;
        }
        self.store_active();
        self.active_profile = i;
        self.keys = self.profiles[i].keys.clone();
        self.knobs = self.profiles[i].knobs.clone();
    }

    /// Add an empty profile and make it active.
    pub fn add_profile(&mut self) {
        self.store_active();
        let n = self.profiles.len() + 1;
        let (keys, knobs) = Config::blank_profile();
        self.profiles.push(Profile { name: trf!("Profil {n}", "Profile {n}"), keys, knobs });
        self.switch_profile(self.profiles.len() - 1);
    }

    /// Copy profile `i` under a new name and make the copy active.
    pub fn duplicate_profile(&mut self, i: usize) {
        self.store_active();
        let Some(src) = self.profiles.get(i).cloned() else { return };
        self.profiles.push(Profile { name: trf!("{} (copie)", "{} (copy)", src.name), ..src });
        self.switch_profile(self.profiles.len() - 1);
    }

    /// Number of keys with an action in profile `i`.
    pub fn profile_key_count(&self, i: usize) -> usize {
        let keys = if i == self.active_profile { &self.keys } else { &self.profiles[i].keys };
        keys.iter().filter(|k| k.action != KeyAction::None).count()
    }

    /// Delete profile `i` (never the last one) and fix "switch to profile" keys.
    pub fn delete_profile(&mut self, i: usize) {
        if self.profiles.len() <= 1 || i >= self.profiles.len() {
            return;
        }
        self.store_active();
        self.profiles.remove(i);
        for p in &mut self.profiles {
            for k in &mut p.keys {
                if let KeyAction::SwitchProfile { target } = &mut k.action {
                    *target = match *target {
                        Some(t) if t == i => None,
                        Some(t) if t > i => Some(t - 1),
                        t => t,
                    };
                }
            }
        }
        let active = if self.active_profile > i || self.active_profile >= self.profiles.len() {
            self.active_profile.saturating_sub(1)
        } else {
            self.active_profile
        };
        self.active_profile = active.min(self.profiles.len() - 1);
        self.keys = self.profiles[self.active_profile].keys.clone();
        self.knobs = self.profiles[self.active_profile].knobs.clone();
    }

    fn blank_profile() -> (Vec<KeyConfig>, Vec<KnobConfig>) {
        let knobs = vec![
            KnobConfig { mode: Some(KnobMode::Apps), targets: Vec::new(), ..KnobConfig::default() },
            KnobConfig {
                mode: Some(KnobMode::Outputs),
                targets: vec![Target { kind: TargetKind::DefaultOutput, color: PALETTE[1] }],
                ..KnobConfig::default()
            },
        ];
        (vec![KeyConfig::default(); KEY_COUNT as usize], knobs)
    }

    fn normalize(&mut self) {
        self.led.fx.migrate();
        self.led.fx.key_colors.resize(KEY_COUNT as usize, [0, 60, 255]);
        self.led.fx.press_tenths = self.led.fx.press_tenths.clamp(2, 100);
        self.led.fx.volume_hold_ms = self.led.fx.volume_hold_ms.clamp(200, 10_000);
        self.led.fx.gradient_angle %= 360;
        self.keys.resize(KEY_COUNT as usize, KeyConfig::default());
        self.knobs.resize(KNOB_COUNT as usize, KnobConfig::default());
        // Configs from before knob modes: left = applications, right = every output target found.
        if self.knobs.iter().any(|k| k.mode.is_none()) {
            let mut outputs: Vec<Target> = Vec::new();
            for k in &self.knobs {
                for t in &k.targets {
                    let is_output = !matches!(t.kind, TargetKind::App { .. });
                    if is_output && !outputs.iter().any(|o| o.kind == t.kind) {
                        outputs.push(t.clone());
                    }
                }
            }
            if outputs.is_empty() {
                outputs.push(Target { kind: TargetKind::DefaultOutput, color: PALETTE[1] });
            }
            self.knobs[0].mode = Some(KnobMode::Apps);
            self.knobs[0].targets.clear();
            self.knobs[1].mode = Some(KnobMode::Outputs);
            self.knobs[1].targets = outputs;
        }
        self.overlay.opacity = self.overlay.opacity.clamp(0.1, 1.0);
        self.overlay.scale = self.overlay.scale.clamp(0.6, 2.0);
        self.sound.volume = self.sound.volume.clamp(0.0, 1.0);
        Config::unify_target_colors(&mut self.knobs);
        for p in &mut self.profiles {
            Config::unify_target_colors(&mut p.knobs);
        }
        // Design 2 (night indigo): everyone starts from the new default colours once.
        if self.ui.design < 2 {
            self.ui.design = 2;
            self.ui.theme = crate::ui::theme::ThemeId::default();
        }
        // Profiles: older configs have none; the top-level keys/knobs are the active profile.
        if self.profiles.is_empty() {
            self.profiles.push(Profile { name: "Principal".into(), keys: self.keys.clone(), knobs: self.knobs.clone() });
            self.active_profile = 0;
        }
        self.active_profile = self.active_profile.min(self.profiles.len() - 1);
        for p in &mut self.profiles {
            p.keys.resize(KEY_COUNT as usize, KeyConfig::default());
            p.knobs.resize(KNOB_COUNT as usize, KnobConfig::default());
        }
        self.store_active();
        if self.led.mode == LedModeCfg::BacklightWhite {
            self.led.mode = LedModeCfg::Backlight;
            self.led.color = LedColorCfg::White;
        }
        self.complete_mapping();
    }

    /// Give each control every code the app has ever written for it. The setup wizard only learned the one the
    /// deck had that day: with the others, the deck stays known once its codes are written again, here or by
    /// another version of Deck on another computer.
    ///
    /// Donne à chaque commande tous les codes que l'appli a un jour écrits pour elle. L'assistant n'a appris que
    /// celui que le deck avait ce jour-là : avec les autres, le deck reste reconnu quand ses codes sont réécrits,
    /// ici ou par une autre version de Deck sur un autre ordinateur.
    pub fn complete_mapping(&mut self) {
        for i in 0..self.mapping.len() {
            let MappingEntry { control, signature } = self.mapping[i];
            for signature in control_of(signature).map(signatures_of).unwrap_or_default() {
                if !self.mapping.iter().any(|e| e.signature == signature) {
                    self.mapping.push(MappingEntry { control, signature });
                }
            }
        }
    }

    pub fn mapping(&self) -> Mapping {
        let mut m = Mapping::default();
        for e in &self.mapping {
            m.map.insert(e.signature, e.control);
        }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradient_follows_angle_and_orientation() {
        let mut fx = FxConfig { color: [255, 0, 0], color2: [0, 0, 255], ..FxConfig::default() };
        // Portrait, 0° = left to right: left column = colour 1, right column = colour 2.
        let g = fx.gradient_colors(Orientation::Portrait);
        assert_eq!(g[0], [255, 0, 0]);
        assert_eq!(g[2], [0, 0, 255]);
        assert_eq!(g[3], g[0]);
        // 90° = top to bottom.
        fx.gradient_angle = 90;
        let g = fx.gradient_colors(Orientation::Portrait);
        assert_eq!(g[0], [255, 0, 0]);
        assert_eq!(g[11], [0, 0, 255]);
        // Three colours: the middle of the range gets colour 2.
        fx.gradient_three = true;
        fx.color3 = [0, 255, 0];
        let g = fx.gradient_colors(Orientation::Portrait);
        assert_eq!(g[11], [0, 255, 0]);
        // Row 2 of 4 sits at 1/3 of the range: 2/3 of the way from colour 1 to colour 2.
        assert_eq!(g[4], [85, 0, 170]);
        // Landscape with knobs on the right: portrait bottom-left key is now top-left on screen.
        fx.gradient_three = false;
        fx.gradient_angle = 0;
        let g = fx.gradient_colors(Orientation::PaysageDroite);
        assert_eq!(g[9], [255, 0, 0]);
        assert_eq!(g[2], [0, 0, 255]);
    }

    #[test]
    fn old_press_effects_migrate() {
        let mut fx = FxConfig { effect: FxEffect::Reactive, color: [1, 2, 3], ..FxConfig::default() };
        fx.migrate();
        assert_eq!((fx.effect, fx.press, fx.press_color), (FxEffect::Off, FxPress::Flash, [1, 2, 3]));
    }

    #[test]
    fn roundtrip() {
        let mut c = Config::default();
        c.keys[0].action = KeyAction::Sound { path: "C:/a b/c.mp3".into(), volume: 0.5, looping: true, stop_others: false };
        c.ui.theme = crate::ui::theme::ThemeId::Nebuleuse;
        c.keys[1].action = KeyAction::Shortcut { shortcut: Shortcut { mods: 3, vk: 0x4D } };
        c.knobs[1].targets.push(Target {
            kind: TargetKind::Output { id: "{x}".into(), name: "Casque".into() },
            color: PALETTE[2],
        });
        let text = toml::to_string_pretty(&c).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(c, back);
        assert_eq!(back.mapping().map.len(), 48); // 18 codes + 30 of earlier versions / 18 codes + 30 de versions précédentes
    }

    #[test]
    fn a_calibration_survives_new_codes() {
        use deck_core::mapping::{code_of, vk};
        use deck_core::model::KnobAction;
        // Learned from a deck written by 1.3.0, on which the top left key is the deck's 4th.
        // Apprise sur un deck écrit par la 1.3.0, où la touche en haut à gauche est la 4e du deck.
        let entry = |control, mods, f: u16| MappingEntry { control, signature: Signature::Key { mods, vk: vk::F13 + f } };
        let turn = Control::Knob(1, KnobAction::Cw);
        let vendor = MappingEntry { control: Control::Key(9), signature: Signature::Consumer(0xE9) };
        let learned = vec![entry(Control::Key(0), 0, 3), entry(turn, 7, 5), vendor];
        let mut c = Config { mapping: learned.clone(), ..Config::default() };
        c.normalize();
        assert_eq!(c.mapping[..3], learned);
        let known = c.mapping().map;
        for (signature, control) in [
            (Signature::Consumer(code_of(Control::Key(3))), Control::Key(0)),
            (Signature::Key { mods: 3, vk: vk::F13 + 3 }, Control::Key(0)),
            (Signature::Consumer(code_of(turn)), turn),
        ] {
            assert_eq!(known.get(&signature), Some(&control), "{signature}");
        }
        assert_eq!(known.len(), 3 + 3);
        // Nothing more to add the next time / Plus rien à ajouter la fois suivante.
        let done = c.clone();
        c.normalize();
        assert_eq!(c, done);
    }

    #[test]
    fn profiles_switch_and_delete() {
        let mut c = Config::default();
        assert_eq!(c.profiles.len(), 1);
        c.keys[0].label = "A".into();
        c.add_profile();
        assert_eq!(c.active_profile, 1);
        assert_eq!(c.keys[0].label, "");
        c.keys[1].action = KeyAction::SwitchProfile { target: Some(0) };
        c.switch_profile(0);
        assert_eq!(c.keys[0].label, "A");
        c.duplicate_profile(0);
        assert_eq!(c.keys[0].label, "A");
        assert_eq!(c.profiles.len(), 3);
        c.delete_profile(0);
        assert_eq!(c.profiles.len(), 2);
        assert_eq!(c.profiles[0].keys[1].action, KeyAction::SwitchProfile { target: None });
        let text = toml::to_string_pretty(&c).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.profiles.len(), 2);
    }

    #[test]
    fn one_output_has_one_colour_on_both_knobs() {
        let tv = TargetKind::Output { id: "tv".into(), name: "TV".into() };
        let mut c = Config::default();
        c.knobs[0].mode = Some(KnobMode::Outputs);
        c.knobs[0].targets = vec![Target { kind: tv.clone(), color: PALETTE[6] }];
        c.knobs[1].targets = vec![Target { kind: tv.clone(), color: PALETTE[3] }];
        c.normalize();
        assert_eq!(c.knobs[1].targets[0].color, PALETTE[6], "the first knob's colour wins");
        c.set_target_color(&tv, [1, 2, 3]);
        assert!(c.knobs.iter().all(|k| k.targets.iter().all(|t| t.color == [1, 2, 3])));
    }

    #[test]
    fn old_settings_give_their_colour_to_every_effect() {
        let mut c = Config::default();
        c.led.fx.color = [7, 8, 9];
        let mut text = toml::to_string(&c).unwrap();
        // A settings file from before the split has none of the new fields.
        for f in ["breath_color", "twinkle_color", "gradient_color1", "colors_split"] {
            text = text.lines().filter(|l| !l.starts_with(f)).collect::<Vec<_>>().join("\n");
        }
        let mut old: Config = toml::from_str(&text).unwrap();
        old.normalize();
        assert_eq!(old.led.fx.breath_color, [7, 8, 9]);
        assert_eq!(old.led.fx.gradient_color1, [7, 8, 9]);
    }

    #[test]
    fn leds_stay_with_deck_unless_the_user_hands_them_over() {
        // A settings file from before the option: Deck keeps driving the LEDs.
        // Un fichier de réglages d'avant l'option : Deck continue de gérer les LED.
        let text = toml::to_string_pretty(&Config::default()).unwrap();
        let old = text.lines().filter(|l| !l.starts_with("external")).collect::<Vec<_>>().join("\n");
        assert_ne!(old, text, "the option is written in the file");
        assert!(!toml::from_str::<Config>(&old).unwrap().led.external);
        // Turned on, it survives a save, and the lighting settings are kept for later.
        // Activée, elle survit à un enregistrement, et les réglages d'éclairage sont gardés pour plus tard.
        let mut c = Config::default();
        c.led.external = true;
        c.led.fx.effect = FxEffect::Fire;
        let mut back: Config = toml::from_str(&toml::to_string_pretty(&c).unwrap()).unwrap();
        back.normalize();
        assert!(back.led.external);
        assert_eq!(back.led.fx.effect, FxEffect::Fire);
    }

    #[test]
    fn each_effect_keeps_its_own_colour() {
        let mut fx = FxConfig { colors_split: false, color: [9, 9, 9], ..FxConfig::default() };
        fx.migrate();
        assert_eq!((fx.breath_color, fx.twinkle_color, fx.gradient_color1), ([9, 9, 9], [9, 9, 9], [9, 9, 9]));
        fx.effect = FxEffect::Breath;
        *fx.effect_color_mut() = [1, 2, 3];
        fx.effect = FxEffect::Static;
        assert_eq!(fx.effect_color(), [9, 9, 9], "changing the breathing colour leaves the static one");
        fx.effect = FxEffect::Breath;
        assert_eq!(fx.params().rgb, [1, 2, 3], "the deck gets the colour of the chosen effect");
    }

    #[test]
    fn swap_keys_moves_action_name_and_colour() {
        let mut c = Config::default();
        c.keys[0].label = "A".into();
        c.keys[0].action = KeyAction::StopSounds;
        c.led.fx.key_colors[0] = [1, 2, 3];
        c.swap_keys(0, 5);
        assert_eq!(c.keys[5].label, "A");
        assert_eq!(c.keys[5].action, KeyAction::StopSounds);
        assert_eq!(c.keys[0].action, KeyAction::None);
        assert_eq!(c.led.fx.key_colors[5], [1, 2, 3]);
        // Out of range or same key: nothing happens.
        c.swap_keys(5, 5);
        c.swap_keys(5, 99);
        assert_eq!(c.keys[5].label, "A");
    }

    #[test]
    fn all_sounds_merges_library_and_keys_without_duplicates() {
        let mut c = Config::default();
        c.sound.library = vec!["C:/s/a.mp3".into()];
        c.keys[0].action = KeyAction::Sound { path: "C:/s/a.mp3".into(), volume: 1.0, looping: false, stop_others: false };
        c.keys[1].action = KeyAction::Sound { path: "C:/s/b.wav".into(), volume: 1.0, looping: false, stop_others: false };
        let all = c.all_sounds();
        assert_eq!(all, vec![PathBuf::from("C:/s/a.mp3"), PathBuf::from("C:/s/b.wav")]);
    }

    #[test]
    fn old_settings_move_to_the_new_design_once() {
        let mut c = Config::default();
        c.ui.design = 0;
        c.ui.theme = crate::ui::theme::ThemeId::Emeraude;
        c.normalize();
        assert_eq!(c.ui.theme, crate::ui::theme::ThemeId::Nebuleuse);
        c.ui.theme = crate::ui::theme::ThemeId::Glacier;
        c.normalize();
        assert_eq!(c.ui.theme, crate::ui::theme::ThemeId::Glacier, "a later choice is kept");
    }

    #[test]
    fn key_numbers_are_permutations() {
        for o in Orientation::ALL {
            let mut v: Vec<u8> = (0..12).map(|k| o.key_number(k)).collect();
            v.sort_unstable();
            assert_eq!(v, (1..=12).collect::<Vec<u8>>(), "{o:?}");
        }
        // Knobs on the left: the portrait top-left key ends up bottom-left (n° 9),
        // the portrait top-right key top-left (n° 1).
        assert_eq!(Orientation::PaysageGauche.key_number(0), 9);
        assert_eq!(Orientation::PaysageGauche.key_number(2), 1);
        assert_eq!(Orientation::PaysageGauche.key_number(11), 4);
        // Knobs on the right: portrait top-left key ends up top-right (n° 4).
        assert_eq!(Orientation::PaysageDroite.key_number(0), 4);
        assert_eq!(Orientation::PaysageDroite.key_number(9), 1);
        assert_eq!(Orientation::PaysageDroite.key_number(11), 9);
        // Upside down: the top-left key in portrait is the bottom-right one.
        assert_eq!(Orientation::PortraitInverse.key_number(0), 12);
        assert_eq!(Orientation::PortraitInverse.key_number(11), 1);
        assert_eq!(Orientation::PortraitInverse.knob_place(0), Orientation::Portrait.knob_place(1));
    }

    #[test]
    fn migrate_old_knobs() {
        let mut c = Config::default();
        for k in &mut c.knobs {
            k.mode = None;
        }
        c.knobs[0].targets = vec![Target { kind: TargetKind::Output { id: "a".into(), name: "Casque".into() }, color: PALETTE[0] }];
        c.knobs[1].targets = vec![Target { kind: TargetKind::Output { id: "b".into(), name: "HP".into() }, color: PALETTE[1] }];
        c.normalize();
        assert_eq!(c.knobs[0].mode, Some(KnobMode::Apps));
        assert_eq!(c.knobs[1].mode, Some(KnobMode::Outputs));
        assert_eq!(c.knobs[1].targets.len(), 2);
    }
}
