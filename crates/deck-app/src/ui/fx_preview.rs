//! Simulation of the custom firmware's lighting for the deck drawing: same formulas as
//! hardware/firmware/deck_app.c (20 ms ticks, hue on 1536 steps, breathing on 512, random
//! twinkles and fire made deterministic here), plus the press effects.
//!
//! Simulation de l'éclairage du firmware personnalisé pour le dessin du deck : mêmes formules que
//! hardware/firmware/deck_app.c (pas de 20 ms, teinte sur 1536 paliers, respiration sur 512,
//! scintillements et feu rendus déterministes ici), ainsi que les effets à l'appui.

use crate::config::{FxConfig, FxEffect, FxPress, Orientation, Rgb};

/// The deck's effect clock as last read (firmware ≥ 1.5): `ticks` at UI time `at` (seconds), and
/// the measured ticks per second (50 in theory). Keeps the drawing in phase with the keys.
///
/// Horloge des effets du deck à la dernière lecture (firmware ≥ 1.5) : `ticks` au temps d'interface
/// `at` (secondes), et le nombre de pas par seconde mesuré (50 en théorie). Garde le dessin en phase
/// avec les touches.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeckClock {
    ticks: u32,
    at: f64,
    rate: f64,
    measured: bool,
}

impl DeckClock {
    pub fn update(prev: Option<DeckClock>, ticks: u32, now: f64) -> DeckClock {
        // The deck's timer is not exactly 20 ms (about 18 ms measured): its real pace is measured between reads.
        // Le minuteur du deck ne fait pas exactement 20 ms (environ 18 ms mesurés) : sa vraie cadence est mesurée entre deux lectures.
        let (mut rate, mut measured) = prev.map_or((50.0, false), |c| (c.rate, c.measured));
        if let Some(c) = prev {
            let dt = now - c.at;
            let pace = ticks.wrapping_sub(c.ticks) as f64 / dt.max(1e-3);
            // Ignore restarts and pauses (PC asleep: the deck's clock stops) / Ignore les redémarrages et les pauses (PC en veille : l'horloge du deck s'arrête).
            if dt > 2.0 && (25.0..=100.0).contains(&pace) {
                rate = if measured { rate * 0.5 + pace * 0.5 } else { pace };
                measured = true;
            }
        }
        DeckClock { ticks, at: now, rate, measured }
    }

    /// How much faster than 20 ms ticks the deck runs (1.0 = exact), for press-effect durations.
    ///
    /// De combien le deck va plus vite que des pas de 20 ms (1.0 = exact), pour la durée des effets à l'appui.
    pub fn pace(&self) -> f64 {
        self.rate / 50.0
    }

    /// Effect time in seconds at UI time `now`, for [`frame`].
    ///
    /// Temps de l'effet en secondes au temps d'interface `now`, pour [`frame`].
    pub fn seconds(&self, now: f64) -> f64 {
        (self.ticks as f64 + (now - self.at).max(0.0) * self.rate) / 50.0
    }
}

/// A key press to show: physical key (0..12) and seconds since the press.
///
/// Un appui de touche à afficher : touche physique (0..12) et secondes écoulées depuis l'appui.
#[derive(Debug, Clone, Copy)]
pub struct Press {
    pub key: usize,
    pub age: f32,
}

const KEYS: usize = 12;

/// Pseudo-random number in 0..1 for (key, step), stable from frame to frame.
///
/// Nombre pseudo-aléatoire dans 0..1 pour (touche, étape), stable d'une image à l'autre.
fn rnd(k: usize, i: i64) -> f64 {
    let mut x = (k as u64).wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (i as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 31;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 29;
    (x >> 11) as f64 / (1u64 << 53) as f64
}

/// Firmware hue (0..1536) to RGB.
///
/// Teinte firmware (0..1536) vers RVB.
fn hue(h: f64) -> Rgb {
    let c = eframe::egui::ecolor::Hsva::new((h.rem_euclid(1536.0) / 1536.0) as f32, 1.0, 1.0, 1.0).to_srgb();
    [c[0], c[1], c[2]]
}

fn scale(c: Rgb, f: f64) -> Rgb {
    std::array::from_fn(|i| (c[i] as f64 * f.clamp(0.0, 1.0)).round() as u8)
}

fn lerp(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| (a[i] as f64 + (b[i] as f64 - a[i] as f64) * t).round() as u8)
}

/// Screen brightness for a firmware brightness (0..255): the LEDs apply a gamma curve, so a low
/// setting still looks brighter than a linear scale would show.
///
/// Luminosité à l'écran pour une luminosité firmware (0..255) : les LED appliquent une courbe
/// gamma, donc un réglage bas paraît plus lumineux qu'avec une échelle linéaire.
fn brightness(b: u8) -> f64 {
    (b as f64 / 255.0).sqrt()
}

/// Position of physical key `k` in key units (portrait: 3 columns, 4 rows).
///
/// Position de la touche physique `k` en unités de touche (portrait : 3 colonnes, 4 lignes).
fn pos(k: usize) -> (f64, f64) {
    ((k % 3) as f64, (k / 3) as f64)
}

/// Background colour of key `k` at `ticks` (20 ms each), before brightness.
///
/// Couleur de fond de la touche `k` à `ticks` (pas de 20 ms), avant application de la luminosité.
fn base(fx: &FxConfig, gradient: &[Rgb], k: usize, ticks: f64) -> Rgb {
    let sp = fx.speed.max(1) as f64;
    let (x, y) = pos(k);
    match fx.effect {
        FxEffect::Off | FxEffect::Reactive | FxEffect::Ripple => [0, 0, 0],
        FxEffect::Static => fx.color,
        FxEffect::PerKey => fx.key_colors.get(k).copied().unwrap_or([0, 0, 0]),
        FxEffect::Gradient => gradient.get(k).copied().unwrap_or([0, 0, 0]),
        FxEffect::Rainbow => hue(ticks * sp / 8.0 + (x + y) * 10.0 * 24.0),
        FxEffect::Cycle => hue(ticks * sp / 8.0),
        FxEffect::Breath => {
            let ph = (ticks * sp / 16.0).rem_euclid(512.0);
            let v = if ph < 256.0 { ph } else { 511.0 - ph } / 255.0;
            scale(fx.breath_color, v * v)
        }
        FxEffect::Twinkle => {
            // A key sparkles about every 12×256/(sp/3+4) ticks and fades by 2+sp/40 per tick.
            // Une touche scintille environ tous les 12×256/(sp/3+4) pas et décline de 2+sp/40 par pas.
            let every = 12.0 * 256.0 / (sp / 3.0 + 4.0) * (0.7 + 0.6 * rnd(k, 7));
            let decay = 2.0 + sp / 40.0;
            let since = (ticks + rnd(k, 3) * every).rem_euclid(every);
            scale(fx.twinkle_color, (255.0 - decay * since).max(0.0) / 255.0)
        }
        FxEffect::Fire => {
            // Each key aims at a random level (90..255) and moves towards it / Chaque touche vise un niveau aléatoire (90..255) et s'en approche.
            let rate = (30.0 + sp / 4.0) / 256.0;
            let s = ticks * rate + rnd(k, 11) * 100.0;
            let i = s.floor();
            let f = s - i;
            let f = f * f * (3.0 - 2.0 * f);
            let r = rnd(k, i as i64) + (rnd(k, i as i64 + 1) - rnd(k, i as i64)) * f;
            let v = (90.0 + 165.0 * r) / 255.0;
            scale(lerp(fx.fire_ember, fx.fire_flame, v), v)
        }
    }
}

/// Strength (0..1) and colour of the press effect on key `k`.
///
/// Intensité (0..1) et couleur de l'effet à l'appui sur la touche `k`.
fn press_on(fx: &FxConfig, k: usize, p: Press) -> Option<(f64, Rgb)> {
    let life = fx.press_tenths.max(1) as f64 / 10.0;
    let age = p.age as f64;
    let fade = |age: f64| -> f64 {
        if age >= life {
            0.0
        } else if fx.press_fade {
            1.0 - age / life
        } else {
            1.0
        }
    };
    let color = scale(fx.press_color, brightness(fx.press_brightness));
    let same_key = k == p.key;
    let (a, c) = match fx.press {
        FxPress::None => return None,
        FxPress::Flash => (if same_key { fade(age) } else { 0.0 }, color),
        FxPress::Cross => {
            let ((x, y), (px, py)) = (pos(k), pos(p.key));
            (if x == px || y == py { fade(age) } else { 0.0 }, color)
        }
        FxPress::Ripple => {
            // A ring leaves the key and crosses the deck during the effect's life / Un anneau part de la touche et traverse le deck pendant la durée de l'effet.
            let ((x, y), (px, py)) = (pos(k), pos(p.key));
            let d = ((x - px).powi(2) + (y - py).powi(2)).sqrt();
            let r = age / life * 2.8;
            ((-(d - r).powi(2) / 0.35).exp() * fade(age), color)
        }
        FxPress::Rainbow => (
            if same_key { fade(age) } else { 0.0 },
            scale(hue(age * 1536.0 / 1.5), brightness(fx.press_brightness)),
        ),
    };
    (a > 0.01).then_some((a, c))
}

/// Colour of every LED (physical key order) at `t` seconds, None for a dark key.
///
/// Couleur de chaque LED (ordre physique des touches) à `t` secondes, None pour une touche éteinte.
pub fn frame(fx: &FxConfig, o: Orientation, t: f64, press: Option<Press>) -> [Option<Rgb>; KEYS] {
    let ticks = t * 50.0;
    let gradient = if fx.effect == FxEffect::Gradient { fx.gradient_colors(o) } else { Vec::new() };
    let b = brightness(fx.brightness);
    std::array::from_fn(|k| {
        let mut c = scale(base(fx, &gradient, k, ticks), b);
        if let Some((a, pc)) = press.and_then(|p| press_on(fx, k, p)) {
            c = lerp(c, pc, a);
        }
        (c.iter().any(|&v| v > 4)).then_some(c)
    })
}

/// The drawing must be refreshed continuously (animated background or a press effect running).
///
/// Le dessin doit être rafraîchi en continu (fond animé ou effet à l'appui en cours).
pub fn animated(fx: &FxConfig, press: Option<Press>) -> bool {
    let moving = matches!(fx.effect, FxEffect::Rainbow | FxEffect::Cycle | FxEffect::Breath | FxEffect::Twinkle | FxEffect::Fire);
    let pressing = fx.press != FxPress::None && press.is_some_and(|p| (p.age as f64) < fx.press_tenths.max(1) as f64 / 10.0 + 0.5);
    moving || pressing
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fx(effect: FxEffect) -> FxConfig {
        FxConfig { effect, brightness: 255, speed: 128, ..FxConfig::default() }
    }

    #[test]
    fn cycle_and_rainbow_move_over_time() {
        for e in [FxEffect::Cycle, FxEffect::Rainbow, FxEffect::Breath] {
            let f = fx(e);
            let a = frame(&f, Orientation::Portrait, 0.0, None);
            let b = frame(&f, Orientation::Portrait, 0.7, None);
            assert_ne!(a, b, "{e:?} should change over time");
            assert!(animated(&f, None));
        }
        // Cycle: every key has the same colour; rainbow: neighbouring keys differ.
        // Cycle : chaque touche a la même couleur ; arc-en-ciel : deux touches voisines diffèrent.
        let c = frame(&fx(FxEffect::Cycle), Orientation::Portrait, 1.0, None);
        assert!(c.iter().all(|x| *x == c[0]));
        let r = frame(&fx(FxEffect::Rainbow), Orientation::Portrait, 1.0, None);
        assert_ne!(r[0], r[1]);
    }

    #[test]
    fn deck_clock_follows_the_deck() {
        let c = DeckClock::update(None, 1000, 10.0);
        assert_eq!(c.seconds(10.0), 20.0);
        assert!((c.seconds(11.0) - 21.0).abs() < 1e-9);
        // The deck runs 10 % slow: the next read takes its real pace / Le deck tourne 10 % moins vite : la lecture suivante prend sa vraie cadence.
        let c = DeckClock::update(Some(c), 1000 + 225, 15.0);
        assert!((c.rate - 45.0).abs() < 1e-9);
        // Later reads are averaged / Les lectures suivantes sont moyennées.
        let c = DeckClock::update(Some(c), 1225 + 250, 20.0);
        assert!((c.rate - 47.5).abs() < 1e-9);
        // A deck restart (smaller value) keeps the rate / Un redémarrage du deck (valeur plus petite) garde la cadence.
        let c = DeckClock::update(Some(c), 10, 20.0);
        assert!((c.rate - 47.5).abs() < 1e-9);
        assert_eq!(c.seconds(20.0), 0.2);
    }

    #[test]
    fn static_effect_is_still_and_off_is_dark() {
        let s = fx(FxEffect::Static);
        assert_eq!(frame(&s, Orientation::Portrait, 0.0, None), frame(&s, Orientation::Portrait, 3.0, None));
        assert!(!animated(&s, None));
        assert!(frame(&fx(FxEffect::Off), Orientation::Portrait, 1.0, None).iter().all(|c| c.is_none()));
    }

    #[test]
    fn press_effects_light_the_right_keys() {
        let mut f = fx(FxEffect::Off);
        f.press_color = [255, 255, 255];
        f.press_brightness = 255;
        f.press_tenths = 10;
        let p = Some(Press { key: 4, age: 0.1 });
        f.press = FxPress::Flash;
        let lit: Vec<usize> = (0..12).filter(|&k| frame(&f, Orientation::Portrait, 0.0, p)[k].is_some()).collect();
        assert_eq!(lit, vec![4]);
        f.press = FxPress::Cross; // key 4 = column 1, row 1 / touche 4 = colonne 1, ligne 1
        let lit: Vec<usize> = (0..12).filter(|&k| frame(&f, Orientation::Portrait, 0.0, p)[k].is_some()).collect();
        assert_eq!(lit, vec![1, 3, 4, 5, 7, 10]);
        // After the effect's life, nothing is left / Une fois la durée de l'effet écoulée, plus rien n'est allumé.
        assert!(frame(&f, Orientation::Portrait, 0.0, Some(Press { key: 4, age: 1.5 })).iter().all(|c| c.is_none()));
    }
}
