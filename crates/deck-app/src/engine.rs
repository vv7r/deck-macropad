//! The engine thread: turns deck input into actions. Runs independently of the settings window.
//!
//! Fil d'exécution du moteur : transforme les entrées du deck en actions. Tourne indépendamment de la fenêtre de réglages.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError};
use deck_core::mapping::{control_of, current_signature, modifier_bit, ControlEvent, Decoded, Decoder, Signature};
use deck_core::model::{Control, KnobAction};
use deck_core::rawinput::{InputMessage, RawEvent, RawPayload};

use crate::audio::{self, AppSession, VolumeState};
use crate::config::{app_color, Config, KeyAction, KnobConfig, KnobMode, OverlayConfig, Rgb, TargetKind};
use crate::overlay::{Overlay, OverlayContent};
use crate::shortcut::Shortcut;
use crate::sound::{SoundCmd, SoundPlayer};

/// Live state shown by the UI.
///
/// État en direct affiché par l'interface.
#[derive(Default)]
pub struct Live {
    pub held: HashSet<Control>,
    pub last_hit: HashMap<Control, Instant>,
    /// Index of the selected target, per knob (mode `Outputs`).
    ///
    /// Indice de la cible sélectionnée, par potentiomètre (mode `Outputs`).
    pub current_target: [usize; 2],
    /// Executable of the selected application, per knob (mode `Apps`).
    ///
    /// Exécutable de l'application sélectionnée, par potentiomètre (mode `Apps`).
    pub current_app: [Option<String>; 2],
    /// Last known volume of the selected target, per knob.
    ///
    /// Dernier volume connu de la cible sélectionnée, par potentiomètre.
    pub knob_level: [Option<VolumeState>; 2],
    pub last_unknown: Option<(Signature, Instant)>,
    /// The last code received is one of an earlier version, which presses Ctrl, Shift or Alt: a game sees them.
    ///
    /// Le dernier code reçu vient d'une version précédente, et appuie sur Ctrl, Maj ou Alt : un jeu les voit.
    pub former_codes: bool,
    pub errors: VecDeque<(Instant, String)>,
    pub device_changed: bool,
    /// Signatures received while calibrating (the wizard consumes them).
    ///
    /// Signatures reçues pendant le calibrage (consommées par l'assistant).
    pub calib_sigs: Vec<Signature>,
    /// Profile switched from the deck; the settings window applies it to its copy.
    ///
    /// Profil changé depuis le deck ; la fenêtre de réglages l'applique à sa copie.
    pub profile_switched: Option<usize>,
}

impl Live {
    pub fn error(&mut self, e: impl Into<String>) {
        let e = e.into();
        log::warn!("{e}");
        self.errors.push_back((Instant::now(), e));
        while self.errors.len() > 20 {
            self.errors.pop_front();
        }
    }
}

/// Shortcut recording from the regular keyboard.
///
/// Enregistrement d'un raccourci depuis le clavier ordinaire.
#[derive(Default)]
pub struct Capture {
    pub active: bool,
    pub mods: u8,
    pub result: Option<Shortcut>,
}

pub struct Shared {
    /// While true, deck input is collected for the setup wizard instead of running actions.
    ///
    /// Tant que vrai, les entrées du deck sont collectées pour l'assistant de configuration au lieu d'exécuter des actions.
    pub calibrating: std::sync::atomic::AtomicBool,
    pub config: RwLock<Config>,
    pub live: Mutex<Live>,
    pub capture: Mutex<Capture>,
    /// Link to the custom deck firmware, kept open to show the volume on the keys.
    ///
    /// Lien vers le firmware personnalisé du deck, gardé ouvert pour afficher le volume sur les touches.
    pub volume_link: Mutex<Option<deck_core::firmware::Link>>,
}

pub struct Engine {
    shared: Arc<Shared>,
    overlay: Overlay,
    sound: SoundPlayer,
    wake: Box<dyn Fn() + Send>,
    decoder: Decoder,
    /// Volume change not yet applied, per knob (notches are grouped to spare the device).
    ///
    /// Variation de volume pas encore appliquée, par potentiomètre (les crans sont regroupés pour ménager le périphérique).
    pending: [f32; 2],
    last_flush: Instant,
    /// Last time the custom deck firmware was looked for, to show the volume on the keys.
    ///
    /// Dernière recherche du firmware personnalisé du deck, pour afficher le volume sur les touches.
    fx_checked: Option<Instant>,
}

/// Minimum time between two volume writes.
///
/// Délai minimal entre deux écritures de volume.
const FLUSH_EVERY: Duration = Duration::from_millis(15);

impl Engine {
    pub fn spawn(
        shared: Arc<Shared>,
        rx: Receiver<InputMessage>,
        overlay: Overlay,
        sound: SoundPlayer,
        wake: impl Fn() + Send + 'static,
    ) {
        let mut e = Engine {
            shared,
            overlay,
            sound,
            wake: Box::new(wake),
            decoder: Decoder::default(),
            pending: [0.0; 2],
            last_flush: Instant::now(),
            fx_checked: None,
        };
        std::thread::Builder::new()
            .name("deck-engine".into())
            .spawn(move || {
                audio::com_init();
                loop {
                    let has_pending = e.pending.iter().any(|d| *d != 0.0);
                    let timeout = if has_pending { FLUSH_EVERY } else { Duration::from_secs(3600) };
                    match rx.recv_timeout(timeout) {
                        Ok(msg) => e.on_message(msg),
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                    // Apply grouped notches once the burst is over (or at least every 15 ms).
                    // Applique les crans regroupés une fois la rafale terminée (ou au moins toutes les 15 ms).
                    if e.pending.iter().any(|d| *d != 0.0) && (rx.is_empty() || e.last_flush.elapsed() >= FLUSH_EVERY) {
                        e.flush_volume();
                    }
                }
            })
            .expect("engine thread");
    }

    fn on_message(&mut self, msg: InputMessage) {
        match msg {
            InputMessage::Event(ev) if ev.is_deck => self.on_deck(&ev),
            InputMessage::Event(ev) => self.on_other(&ev),
            InputMessage::DeviceChanged { .. } => {
                self.shared.live.lock().unwrap().device_changed = true;
                (self.wake)();
            }
            InputMessage::Error(e) => {
                self.shared.live.lock().unwrap().error(e);
                (self.wake)();
            }
        }
    }

    /// Regular keyboard: only used to record shortcuts.
    ///
    /// Clavier ordinaire : utilisé uniquement pour enregistrer les raccourcis.
    fn on_other(&mut self, ev: &RawEvent) {
        let RawPayload::Keyboard { vkey, down, .. } = ev.payload else { return };
        let mut cap = self.shared.capture.lock().unwrap();
        if !cap.active {
            return;
        }
        if let Some(bit) = modifier_bit(vkey) {
            if down {
                cap.mods |= bit;
            } else {
                cap.mods &= !bit;
            }
            return;
        }
        if down {
            cap.result = Some(Shortcut { mods: cap.mods, vk: vkey });
            cap.active = false;
            cap.mods = 0;
            drop(cap);
            (self.wake)();
        }
    }

    fn on_deck(&mut self, ev: &RawEvent) {
        let mapping = self.shared.config.read().unwrap().mapping();
        let calibrating = self.shared.calibrating.load(std::sync::atomic::Ordering::SeqCst);
        for d in self.decoder.feed(ev, &mapping) {
            let (Decoded::Control(ControlEvent { signature, .. }) | Decoded::Unknown(signature)) = d;
            if let Some(written_for) = control_of(signature) {
                self.shared.live.lock().unwrap().former_codes = signature != current_signature(written_for);
            }
            match d {
                Decoded::Control(ce) => {
                    {
                        let mut live = self.shared.live.lock().unwrap();
                        if ce.pressed {
                            live.held.insert(ce.control);
                            live.last_hit.insert(ce.control, Instant::now());
                            if calibrating {
                                live.calib_sigs.push(ce.signature);
                            }
                        } else {
                            live.held.remove(&ce.control);
                        }
                    }
                    if ce.pressed && !calibrating {
                        self.run(ce);
                    }
                }
                Decoded::Unknown(sig) => {
                    let mut live = self.shared.live.lock().unwrap();
                    if calibrating {
                        live.calib_sigs.push(sig);
                    } else {
                        live.last_unknown = Some((sig, Instant::now()));
                    }
                }
            }
        }
        (self.wake)();
    }

    fn run(&mut self, ce: ControlEvent) {
        match ce.control {
            Control::Key(k) => self.run_key(k, ce.signature),
            Control::Knob(n, KnobAction::Ccw) => self.turn(n, -1.0),
            Control::Knob(n, KnobAction::Cw) => self.turn(n, 1.0),
            Control::Knob(n, KnobAction::Press) => self.next_target(n),
        }
    }

    fn run_key(&mut self, k: u8, code: Signature) {
        let (action, sound_cfg) = {
            let c = self.shared.config.read().unwrap();
            (c.keys[k as usize].action.clone(), c.sound.clone())
        };
        match action {
            KeyAction::None => {}
            KeyAction::Sound { path, volume, looping, stop_others } => {
                self.sound.send(SoundCmd::SetOutput(sound_cfg.output_id));
                self.sound.send(SoundCmd::Play {
                    key: k,
                    path,
                    volume: volume * sound_cfg.volume,
                    restart: sound_cfg.restart_if_playing,
                    looping,
                    stop_others,
                });
            }
            KeyAction::Shortcut { shortcut } => {
                let deck_mods = if let Signature::Key { mods, .. } = code { mods } else { 0 };
                if let Err(e) = shortcut.send(deck_mods) {
                    self.shared.live.lock().unwrap().error(trf!("raccourci {shortcut} : {e}", "shortcut {shortcut}: {e}"));
                }
            }
            KeyAction::StopSounds => self.sound.send(SoundCmd::StopAll),
            KeyAction::Launch { path, args } => {
                if let Err(e) = crate::launch::open(&path, &args) {
                    self.shared.live.lock().unwrap().error(format!("{e:#}"));
                }
            }
            KeyAction::SwitchProfile { target } => self.switch_profile(target),
        }
    }

    /// Switch profile from the deck and announce it in the overlay.
    ///
    /// Change de profil depuis le deck et l'annonce dans le bandeau.
    fn switch_profile(&mut self, target: Option<usize>) {
        let (i, name, n, overlay_cfg) = {
            let mut c = self.shared.config.write().unwrap();
            let n = c.profiles.len();
            let i = match target {
                Some(t) if t < n => t,
                Some(_) => return,
                None if n < 2 => return,
                None => (c.active_profile + 1) % n,
            };
            c.switch_profile(i);
            (i, c.profile_name().to_string(), n, c.overlay.clone())
        };
        self.pending = [0.0; 2];
        self.shared.live.lock().unwrap().profile_switched = Some(i);
        self.overlay.show(
            OverlayContent {
                title: name,
                subtitle: tr!("profil", "profile").into(),
                level: None,
                muted: false,
                color: crate::config::PALETTE[i % crate::config::PALETTE.len()],
                dots: (0..n).map(|j| crate::config::PALETTE[j % crate::config::PALETTE.len()]).collect(),
                active_dot: i,
                info: true,
            },
            &overlay_cfg,
        );
        (self.wake)();
    }

    fn turn(&mut self, n: u8, dir: f32) {
        let step = self.shared.config.read().unwrap().knobs[n as usize].step_percent;
        self.pending[n as usize] += dir * step / 100.0;
    }

    /// What knob `n` drives right now (None: nothing to control).
    ///
    /// Ce que pilote actuellement le potentiomètre `n` (`None` : rien à contrôler).
    fn resolve(&self, n: u8, knob: &KnobConfig) -> Option<Resolved> {
        match knob.mode() {
            KnobMode::Apps => {
                let apps = running_apps();
                if apps.is_empty() {
                    return None;
                }
                let mut live = self.shared.live.lock().unwrap();
                let idx = live.current_app[n as usize]
                    .as_ref()
                    .and_then(|cur| apps.iter().position(|a| &a.exe == cur))
                    .unwrap_or(0);
                live.current_app[n as usize] = Some(apps[idx].exe.clone());
                Some(Resolved::from_apps(&apps, idx))
            }
            KnobMode::Outputs => {
                if knob.targets.is_empty() {
                    return None;
                }
                let idx = self.current(n, knob.targets.len());
                Some(Resolved::from_targets(knob, idx))
            }
        }
    }

    /// Apply the grouped volume changes, retrying once if the device refuses.
    ///
    /// Applique les variations de volume regroupées, avec un nouvel essai si le périphérique refuse.
    fn flush_volume(&mut self) {
        self.last_flush = Instant::now();
        for n in 0..2u8 {
            let delta = std::mem::take(&mut self.pending[n as usize]);
            if delta == 0.0 {
                continue;
            }
            let (knob, overlay_cfg) = {
                let c = self.shared.config.read().unwrap();
                (c.knobs[n as usize].clone(), c.overlay.clone())
            };
            let Some(r) = self.resolve(n, &knob) else {
                self.show_nothing(&knob, &overlay_cfg);
                continue;
            };
            let state = match audio::adjust_volume(&r.kind, delta) {
                Ok(s) => s,
                Err(_) => {
                    std::thread::sleep(Duration::from_millis(40));
                    match audio::adjust_volume(&r.kind, delta) {
                        Ok(s) => s,
                        Err(e) => {
                            self.shared.live.lock().unwrap().error(trf!(
                                "Volume de « {} » refusé par le périphérique, réessaie ({e:#})",
                                "Volume of “{}” refused by the device, try again ({e:#})",
                                r.kind.name()
                            ));
                            audio::get_volume(&r.kind).unwrap_or(None)
                        }
                    }
                }
            };
            self.shared.live.lock().unwrap().knob_level[n as usize] = state;
            self.show_overlay(&r, state, "", &overlay_cfg);
            self.volume_on_keys(r.color, state);
        }
        (self.wake)();
    }

    /// Custom deck firmware: show the volume as a bar on the key LEDs (RAM only, no flash wear).
    ///
    /// Firmware personnalisé du deck : affiche le volume sous forme de barre sur les LED des touches (en RAM uniquement, sans usure de la flash).
    fn volume_on_keys(&mut self, color: Rgb, state: Option<VolumeState>) {
        let led = self.shared.config.read().unwrap().led.clone();
        let fx = led.fx;
        if led.external || !fx.volume_on_keys {
            return;
        }
        let base = if fx.volume_target_color { color } else { fx.volume_color };
        let color: Rgb = std::array::from_fn(|i| (base[i] as u16 * fx.volume_brightness as u16 / 255) as u8);
        let Some(s) = state else { return };
        let mut volume_link = self.shared.volume_link.lock().unwrap();
        if volume_link.is_none() && self.fx_checked.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
            self.fx_checked = Some(Instant::now());
            *volume_link = deck_core::device::new_api()
                .ok()
                .and_then(|api| deck_core::firmware::Link::open(&api).ok())
                .filter(|l| matches!(l.info(), Ok(Some(_))));
        }
        let Some(link) = volume_link.as_ref() else { return };
        let frame = deck_core::firmware::volume_frame(s.level, color, s.muted);
        if link.send(&deck_core::firmware::cmd_live_for(&frame, fx.volume_hold_ms)).is_err() {
            *volume_link = None; // unplugged or replaced: detect again later / débranché ou remplacé : redétecter plus tard
        }
    }

    fn next_target(&mut self, n: u8) {
        self.pending[n as usize] = 0.0;
        let (knob, overlay_cfg) = {
            let c = self.shared.config.read().unwrap();
            (c.knobs[n as usize].clone(), c.overlay.clone())
        };
        let r = match knob.mode() {
            KnobMode::Apps => {
                let apps = running_apps();
                if apps.is_empty() {
                    self.shared.live.lock().unwrap().current_app[n as usize] = None;
                    self.show_nothing(&knob, &overlay_cfg);
                    return;
                }
                let mut live = self.shared.live.lock().unwrap();
                let idx = live.current_app[n as usize]
                    .as_ref()
                    .and_then(|cur| apps.iter().position(|a| &a.exe == cur))
                    .map_or(0, |i| (i + 1) % apps.len());
                live.current_app[n as usize] = Some(apps[idx].exe.clone());
                Resolved::from_apps(&apps, idx)
            }
            KnobMode::Outputs => {
                if knob.targets.is_empty() {
                    return;
                }
                let idx = (self.current(n, knob.targets.len()) + 1) % knob.targets.len();
                self.shared.live.lock().unwrap().current_target[n as usize] = idx;
                // The selected output becomes the Windows default output: the sound moves there.
                // La sortie sélectionnée devient la sortie par défaut du système : le son bascule dessus.
                if let TargetKind::Output { id, name } = &knob.targets[idx].kind {
                    if let Err(e) = audio::set_default_output(id) {
                        self.shared.live.lock().unwrap().error(trf!("Impossible de basculer sur « {name} » : {e:#}", "Could not switch to “{name}”: {e:#}"));
                    }
                }
                Resolved::from_targets(&knob, idx)
            }
        };
        let state = audio::get_volume(&r.kind).unwrap_or(None);
        self.shared.live.lock().unwrap().knob_level[n as usize] = state;
        self.show_overlay(&r, state, "", &overlay_cfg);
        self.volume_on_keys(r.color, state);
    }

    fn current(&self, n: u8, len: usize) -> usize {
        let mut live = self.shared.live.lock().unwrap();
        let i = live.current_target[n as usize] % len;
        live.current_target[n as usize] = i;
        i
    }

    fn show_overlay(&self, r: &Resolved, state: Option<VolumeState>, note: &str, cfg: &OverlayConfig) {
        let subtitle = match state {
            None => tr!("indisponible", "unavailable").to_string(),
            Some(_) => note.to_string(),
        };
        self.overlay.show(
            OverlayContent {
                title: r.name.clone(),
                subtitle,
                level: state.map(|s| s.level),
                muted: state.is_some_and(|s| s.muted),
                color: r.color,
                dots: r.dots.clone(),
                active_dot: r.idx,
                info: false,
            },
            cfg,
        );
    }

    fn show_nothing(&self, knob: &KnobConfig, cfg: &OverlayConfig) {
        let title = match knob.mode() {
            KnobMode::Apps => tr!("Aucune application avec du son", "No application with sound"),
            KnobMode::Outputs => tr!("Aucune sortie configurée", "No output set up"),
        };
        self.overlay.show(
            OverlayContent {
                title: title.into(),
                subtitle: String::new(),
                level: None,
                muted: false,
                color: [120, 120, 128],
                dots: Vec::new(),
                active_dot: 0,
                info: false,
            },
            cfg,
        );
    }
}

/// What a knob drives, ready for the overlay.
///
/// Ce que pilote un potentiomètre, prêt pour l'affichage dans le bandeau.
struct Resolved {
    kind: TargetKind,
    name: String,
    color: Rgb,
    dots: Vec<Rgb>,
    idx: usize,
}

impl Resolved {
    fn from_apps(apps: &[AppSession], idx: usize) -> Self {
        let a = &apps[idx];
        Resolved {
            kind: TargetKind::App { exe: a.exe.clone(), name: a.name.clone() },
            name: a.name.clone(),
            color: app_color(&a.exe),
            dots: apps.iter().map(|a| app_color(&a.exe)).collect(),
            idx,
        }
    }

    fn from_targets(knob: &KnobConfig, idx: usize) -> Self {
        let t = &knob.targets[idx];
        Resolved {
            kind: t.kind.clone(),
            name: short_name(&t.kind.name()),
            color: t.color,
            dots: knob.targets.iter().map(|t| t.color).collect(),
            idx,
        }
    }
}

/// Applications with an open audio session, without this app itself.
///
/// Applications ayant une session audio ouverte, sans cette application elle-même.
pub fn me_exe() -> Option<&'static str> {
    static ME: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    ME.get_or_init(|| {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_ascii_lowercase()))
    })
    .as_deref()
}

pub fn running_apps() -> Vec<AppSession> {
    let me = me_exe();
    audio::list_apps()
        .unwrap_or_default()
        .into_iter()
        .filter(|a| Some(a.exe.as_str()) != me)
        .collect()
}

/// "Casque (Realtek USB Audio)" → "Casque" for the compact overlay.
///
/// « Casque (Realtek USB Audio) » → « Casque » pour le bandeau compact.
pub fn short_name(name: &str) -> String {
    match name.find(" (") {
        Some(i) if i > 0 => name[..i].to_string(),
        _ => name.to_string(),
    }
}
