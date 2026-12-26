//! Commands of the custom deck firmware (hardware/firmware/deck_app.c), sent on the vendor
//! interface (MI_00, report 3) as `03 FA ...`. The original firmware ignores them.
//!
//! Live frames and effect changes stay in the deck's RAM; only [`save`] writes to its flash.
//!
//! Commandes du firmware personnalisé du deck (hardware/firmware/deck_app.c), envoyées sur
//! l'interface constructeur (MI_00, rapport 3) sous la forme `03 FA ...`. Le firmware d'origine les ignore.
//!
//! Les images en direct et les changements d'effet restent en RAM dans le deck ; seul [`cmd_save`] écrit en flash.

use std::time::Duration;

use anyhow::{Context, Result};
use hidapi::{HidApi, HidDevice};

/// LEDs driven by the firmware (12 keys + spare). LED `i` is the key whose protocol id is `i + 1`.
///
/// LEDs pilotées par le firmware (12 touches + réserve). La LED `i` correspond à la touche d'identifiant protocole `i + 1`.
pub const LED_COUNT: usize = 16;
/// Keys with an LED.
///
/// Nombre de touches équipées d'une LED.
pub const KEY_LEDS: usize = 12;

/// Built-in effects (same numbering as the firmware).
///
/// Effets intégrés (même numérotation que dans le firmware).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Effect {
    Off = 0,
    Static = 1,
    PerKey = 2,
    Rainbow = 3,
    Breath = 4,
    Reactive = 5,
    Cycle = 6,
    Ripple = 7,
    Gradient = 8,
    Twinkle = 9,
    Fire = 10,
}

/// Effects drawn over the base effect when a key is pressed (same numbering as the firmware).
///
/// Effets superposés à l'effet de base lors de l'appui sur une touche (même numérotation que dans le firmware).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Press {
    None = 0,
    Flash = 1,
    Ripple = 2,
    Cross = 3,
    Rainbow = 4,
}

/// Everything [`cmd_effect`] sends.
///
/// Ensemble des paramètres envoyés par [`cmd_effect`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectParams {
    pub effect: Effect,
    pub speed: u8,
    pub brightness: u8,
    pub rgb: [u8; 3],
    /// Second colour (gradient).
    ///
    /// Seconde couleur (dégradé).
    pub rgb2: [u8; 3],
    pub press: Press,
    pub press_rgb: [u8; 3],
    /// Duration of the press effect, in tenths of a second (1..=100).
    ///
    /// Durée de l'effet d'appui, en dixièmes de seconde (1..=100).
    pub press_tenths: u8,
    /// Brightness of the press effect (firmware ≥ 1.2; `brightness` applies to the base only).
    ///
    /// Luminosité de l'effet d'appui (firmware ≥ 1.2 ; `brightness` ne s'applique qu'à l'effet de base).
    pub press_brightness: u8,
    /// Firmware ≥ 1.3: stay fully lit for the whole duration, then off at once (else fade out).
    ///
    /// Firmware ≥ 1.3 : reste pleinement allumé sur toute la durée puis s'éteint net (sinon fondu).
    pub press_immediate: bool,
}

/// What the firmware answers to [`info`].
///
/// Réponse du firmware à la commande [`Link::info`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FwInfo {
    pub major: u8,
    pub minor: u8,
    pub effect: u8,
    pub speed: u8,
    pub brightness: u8,
    pub rgb: [u8; 3],
    pub layer: u8,
    pub leds: u8,
}

fn frame(payload: &[u8]) -> [u8; 65] {
    let mut buf = [0u8; 65];
    buf[0] = 0x03;
    let n = payload.len().min(64);
    buf[1..1 + n].copy_from_slice(&payload[..n]);
    buf
}

pub fn cmd_info() -> Vec<u8> {
    vec![0xFA, 0x20]
}

/// `FA 10 <effect> <speed> <brightness> <rgb> <press> <press_rgb> <duration> <rgb2> <press_brightness> <immediate>`
/// (1.0 reads the first 8 bytes, 1.1 the first 17).
///
/// `FA 10 <effet> <vitesse> <luminosité> <rgb> <appui> <rgb appui> <durée> <rgb2> <luminosité appui> <immédiat>`
/// (1.0 lit les 8 premiers octets, 1.1 les 17 premiers).
pub fn cmd_effect(p: &EffectParams) -> Vec<u8> {
    let mut v = vec![0xFA, 0x10, p.effect as u8, p.speed.max(1), p.brightness];
    v.extend_from_slice(&p.rgb);
    v.push(p.press as u8);
    v.extend_from_slice(&p.press_rgb);
    v.push(p.press_tenths.clamp(1, 100));
    v.extend_from_slice(&p.rgb2);
    v.push(p.press_brightness.max(1));
    v.push(p.press_immediate as u8);
    v
}

/// Gradient colours (effect [`Effect::Gradient`], firmware ≥ 1.2), indexed by LED.
///
/// Couleurs du dégradé (effet [`Effect::Gradient`], firmware ≥ 1.2), indexées par LED.
pub fn cmd_gradient(colors: &[[u8; 3]]) -> Vec<Vec<u8>> {
    cmd_key_colors(colors)
        .into_iter()
        .map(|mut p| {
            p[1] = 0x13;
            p
        })
        .collect()
}

/// Per-key colours (effect [`Effect::PerKey`]), indexed by LED.
///
/// Couleurs touche par touche (effet [`Effect::PerKey`]), indexées par LED.
pub fn cmd_key_colors(colors: &[[u8; 3]]) -> Vec<Vec<u8>> {
    colors
        .chunks(16)
        .enumerate()
        .map(|(c, chunk)| {
            let mut p = vec![0xFA, 0x12, (c * 16) as u8, chunk.len() as u8];
            chunk.iter().for_each(|rgb| p.extend_from_slice(rgb));
            p
        })
        .collect()
}

/// One live frame (all LEDs from 0). The firmware falls back to its effect 3 s after the last frame.
/// No colours at all: the frame the deck still holds is shown again.
///
/// Une image en direct (toutes les LEDs à partir de 0). Le firmware reprend son effet 3 s après la dernière image.
/// Sans aucune couleur : l'image que le deck a encore en mémoire est réaffichée.
pub fn cmd_live(colors: &[[u8; 3]]) -> Vec<u8> {
    let n = colors.len().min(LED_COUNT);
    let mut p = vec![0xFA, 0x01, 0, n as u8];
    colors[..n].iter().for_each(|rgb| p.extend_from_slice(rgb));
    p
}

/// Live frame shown for `hold_ms` after it is received, then the effect comes back (firmware ≥ 1.4;
/// older ones keep it 3 s).
///
/// Image en direct affichée pendant `hold_ms` après réception avant le retour de l'effet (firmware ≥ 1.4 ;
/// les versions précédentes la gardent 3 s).
pub fn cmd_live_for(colors: &[[u8; 3]], hold_ms: u16) -> Vec<u8> {
    let mut p = cmd_live(colors);
    p.resize(62, 0);
    p[60..62].copy_from_slice(&hold_ms.to_le_bytes());
    p
}

pub fn cmd_live_stop() -> Vec<u8> {
    vec![0xFA, 0x02]
}

/// Write the current lighting to the deck's flash (keep it rare).
///
/// Enregistre l'éclairage actuel dans la mémoire flash du deck (à utiliser avec parcimonie).
pub fn cmd_save() -> Vec<u8> {
    vec![0xFA, 0x11]
}

/// Reboot the deck into its USB update mode (UBOOT), for flashing a new firmware.
///
/// Redémarre le deck dans son mode de mise à jour USB (UBOOT), pour flasher un nouveau firmware.
pub fn cmd_reboot_to_update() -> Vec<u8> {
    vec![0xFA, 0xF0, 0x55, 0xAA]
}

/// Change the effects while another program draws on the LEDs with live frames. The command ends the
/// current frame, and the deck's own effect would show until the next one, up to a few seconds later for
/// a still colour. The deck still holds that frame, so it is called back at once, for 3 s.
///
/// Change les effets pendant qu'un autre programme dessine sur les LED avec des images en direct. La
/// commande met fin à l'image en cours, et l'effet du deck se verrait jusqu'à la suivante, parfois
/// plusieurs secondes après pour une couleur fixe. Le deck a encore cette image en mémoire : on la
/// rappelle aussitôt, pour 3 s.
pub fn change_effect_under_live(api: &HidApi, params: &EffectParams) -> Result<()> {
    // With no other program there, the frame the deck holds is an old one (asked before opening it here).
    // Sans autre programme, l'image que le deck a en mémoire est ancienne (demandé avant de l'ouvrir ici).
    let shared = crate::device::opened_elsewhere(api);
    let link = Link::open(api)?;
    if shared {
        link.wait_redraw();
    }
    link.send(&cmd_effect(params))?;
    if shared {
        link.send(&cmd_live(&[]))?;
    }
    Ok(())
}

/// An open handle on the deck's vendor interface.
///
/// Connexion ouverte sur l'interface constructeur du deck.
pub struct Link {
    dev: HidDevice,
}

impl Link {
    pub fn open(api: &HidApi) -> Result<Link> {
        let info = crate::device::find_program_interface(api)?;
        crate::device::enable_program_replies(info);
        let dev = info.open_device(api).context(crate::tr!("ouverture de l'interface de programmation", "opening the programming interface"))?;
        Ok(Link { dev })
    }

    pub fn send(&self, payload: &[u8]) -> Result<()> {
        self.dev.write(&frame(payload)).context(crate::tr!("écriture vers le deck", "writing to the deck"))?;
        Ok(())
    }

    /// Ask for the firmware version. `None` = no answer (original firmware).
    ///
    /// Interroge la version du firmware. `None` = aucune réponse (firmware d'origine).
    pub fn info(&self) -> Result<Option<FwInfo>> {
        Ok(self.query_info()?.map(|r| parse_info(&r)))
    }

    /// The deck's effect clock (20 ms ticks, firmware ≥ 1.5), to draw the same animation phase as
    /// the keys. `None` = older firmware or no answer.
    ///
    /// Horloge des effets du deck (pas de 20 ms, firmware ≥ 1.5), pour dessiner la même phase
    /// d'animation que les touches. `None` = firmware plus ancien ou pas de réponse.
    pub fn effect_ticks(&self) -> Result<Option<u32>> {
        Ok(self.query_info()?.and_then(|r| {
            let i = parse_info(&r);
            ((i.major, i.minor) >= (1, 5)).then(|| u32::from_le_bytes([r[17], r[18], r[19], r[20]]))
        }))
    }

    /// Wait until the deck has just redrawn its LEDs (every 20 ms, firmware ≥ 1.5), so that the next
    /// two commands both arrive before it draws them again.
    ///
    /// Attend que le deck vienne de redessiner ses LED (toutes les 20 ms, firmware ≥ 1.5), pour que les
    /// deux commandes suivantes arrivent toutes les deux avant qu'il ne les redessine.
    fn wait_redraw(&self) {
        let tick = || self.effect_ticks().ok().flatten();
        let Some(now) = tick() else { return };
        for _ in 0..20 {
            if tick() != Some(now) {
                return;
            }
        }
    }

    fn query_info(&self) -> Result<Option<[u8; 65]>> {
        let mut junk = [0u8; 65];
        while self.dev.read_timeout(&mut junk, 0).unwrap_or(0) > 0 {} // drop stale reports / vide les anciens rapports
        self.send(&cmd_info())?;
        let deadline = std::time::Instant::now() + Duration::from_millis(400);
        let mut r = [0u8; 65];
        while std::time::Instant::now() < deadline {
            let n = self.dev.read_timeout(&mut r, 100)?;
            if n >= 17 && r[0] == 0x03 && r[1] == 0xFA && r[2] == 0x20 && &r[3..7] == b"DKFW" {
                return Ok(Some(r));
            }
        }
        Ok(None)
    }
}

fn parse_info(r: &[u8; 65]) -> FwInfo {
    FwInfo {
        major: r[7],
        minor: r[8],
        effect: r[9],
        speed: r[10],
        brightness: r[11],
        rgb: [r[12], r[13], r[14]],
        layer: r[15],
        leds: r[16],
    }
}

/// Volume bar on the key LEDs: keys 1..=12 fill in protocol order, the last one partially.
///
/// Barre de volume sur les LEDs des touches : les touches 1..=12 se remplissent dans l'ordre du protocole, la dernière partiellement.
pub fn volume_frame(level: f32, rgb: [u8; 3], muted: bool) -> Vec<[u8; 3]> {
    let lit = if muted { 0.0 } else { level.clamp(0.0, 1.0) * KEY_LEDS as f32 };
    (0..LED_COUNT)
        .map(|i| {
            let f = if i < KEY_LEDS { (lit - i as f32).clamp(0.0, 1.0) } else { 0.0 };
            // Unlit keys keep a faint glow so the bar's extent stays visible.
            // Les touches éteintes gardent une lueur faible pour que l'étendue de la barre reste visible.
            let k = if i < KEY_LEDS { f.max(0.06) } else { 0.0 };
            [(rgb[0] as f32 * k) as u8, (rgb[1] as f32 * k) as u8, (rgb[2] as f32 * k) as u8]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framing_and_commands() {
        let f = frame(&cmd_effect(&EffectParams {
            effect: Effect::Rainbow,
            speed: 0,
            brightness: 200,
            rgb: [1, 2, 3],
            rgb2: [7, 8, 9],
            press: Press::Cross,
            press_rgb: [4, 5, 6],
            press_tenths: 15,
            press_brightness: 90,
            press_immediate: true,
        }));
        assert_eq!(&f[..20], &[0x03, 0xFA, 0x10, 3, 1, 200, 1, 2, 3, 3, 4, 5, 6, 15, 7, 8, 9, 90, 1, 0]);
        assert_eq!(&cmd_gradient(&[[1, 2, 3]; 2])[0][..5], &[0xFA, 0x13, 0, 2, 1]);
        assert_eq!(f.len(), 65);
        let kc = cmd_key_colors(&[[9, 8, 7]; 12]);
        assert_eq!(kc.len(), 1);
        assert_eq!(&kc[0][..7], &[0xFA, 0x12, 0, 12, 9, 8, 7]);
        assert_eq!(cmd_live(&[[1, 1, 1]; 20]).len(), 4 + 3 * LED_COUNT);
        // Shows the last frame again: no LED to change, default duration.
        // Réaffiche la dernière image : aucune LED à changer, durée par défaut.
        assert_eq!(frame(&cmd_live(&[]))[..6], [0x03, 0xFA, 0x01, 0, 0, 0]);
        // The hold time lands on bytes 61-62 of the report (after the report ID) /
        // La durée de maintien tombe sur les octets 61-62 du rapport (après le report ID)
        let f = frame(&cmd_live_for(&[[1, 1, 1]; 16], 1500));
        assert_eq!((f[61], f[62]), (0xDC, 0x05));
        assert_eq!(cmd_reboot_to_update(), vec![0xFA, 0xF0, 0x55, 0xAA]);
    }

    #[test]
    fn volume_bar() {
        let f = volume_frame(0.5, [100, 0, 0], false);
        assert_eq!(f[0], [100, 0, 0]);
        assert_eq!(f[5], [100, 0, 0]);
        assert!(f[6][0] < 10);
        assert_eq!(f[13], [0, 0, 0]);
        assert!(volume_frame(1.0, [0, 0, 50], true).iter().all(|c| c[2] <= 3));
    }
}
