//! On-demand settings window (`Deck.exe --ui`).
//!
//! Communicates with the lightweight background daemon over Named Pipe IPC so zero USB HID,
//! Windows Core Audio COM, or disk I/O ever blocks the UI render thread, and 100 % of OpenGL /
//! GPU / font memory is released when the window closes.
//!
//! Fenêtre de réglages à la demande (`Deck.exe --ui`).
//!
//! Communique avec le démon léger en arrière-plan par IPC (tube nommé / socket Unix) afin
//! qu'aucun accès USB HID, COM Core Audio ou disque ne bloque le fil de rendu de l'interface,
//! et que 100 % de la mémoire OpenGL / GPU / polices soit libérée à la fermeture de la fenêtre.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender};
use deck_core::model::Control;
use eframe::egui;

use crate::audio::{AppSession, OutputDevice};
use crate::config::Config;
use crate::engine::Live;
use crate::ipc::{self, AudioSnap, DaemonEvent, HwSnap, LiveSnap, UiCmd, ROLE_UI_CMD, ROLE_UI_EVT};
use crate::overlay::OverlayContent;
use crate::shortcut::Shortcut;
use crate::ui::deck_visual::Selected;

/// Pages of the navigation.
///
/// Pages de la navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Dashboard,
    Keys,
    Knobs,
    Lighting,
    Overlay,
    Profiles,
    Sounds,
    Device,
    Settings,
    About,
}

/// Key number used by the sound library to preview a file (not a real key).
///
/// Numéro de touche utilisé par la bibliothèque de sons pour préécouter un fichier (pas une vraie touche).
pub const PREVIEW_KEY: u8 = 255;

pub struct DeckApp {
    pub config: Config,
    sent_config: Config,
    last_config_push: Instant,
    cmd_tx: Sender<UiCmd>,
    evt_rx: Receiver<DaemonEvent>,
    pub live: Live,
    pub playing: HashSet<u8>,
    pub save_error: Option<String>,
    pub listener_error: Option<String>,
    pub page: Page,
    pub selected_knob: u8,
    applied_lang: Option<crate::i18n::Lang>,
    pub app_levels: HashMap<String, f32>,
    pub preview_path: Option<PathBuf>,
    applied_theme: Option<crate::ui::theme::ThemeId>,
    pub selected: Selected,
    pub outputs: Vec<OutputDevice>,
    pub lists_error: Option<String>,
    pub running_apps: Vec<AppSession>,
    pub led_status: Option<Result<(), String>>,
    pub preview_hit: Option<(u8, Instant)>,
    /// Deck effect clock, to draw the animation in phase with the keys / Horloge des effets du deck, pour dessiner l'animation en phase avec les touches.
    pub fx_clock: Option<crate::ui::fx_preview::DeckClock>,
    /// App icon as a texture (same image as the Windows icon) / Icône de l'appli en texture (même image que l'icône Windows).
    pub logo: Option<egui::TextureHandle>,
    /// "DECK" wordmark texture / Texture du logotype « DECK ».
    pub wordmark: Option<egui::TextureHandle>,
    pub wizard: Option<crate::ui::wizard::Wizard>,
    pub programming_deck: bool,
    /// Outcome of the last update of the deck's codes, outside the wizard / Issue de la dernière mise à jour des codes du deck, hors assistant.
    pub codes_written: Option<(bool, Instant)>,
    pub add_combo_open: bool,
    pub device_connected: bool,
    pub device_log: Vec<String>,
    pub capture_for: Option<u8>,
    pending_capture: Option<Shortcut>,
    pub autostart: bool,
    pub fw: Option<deck_core::firmware::FwInfo>,
    pub fx_key: u8,
    /// Cached `(sound_path, exists_on_disk)` list so the Sounds tab and sidebar never hit disk per frame.
    ///
    /// Liste `(sound_path, exists_on_disk)` en cache pour que l'onglet Sons et la barre latérale n'accèdent jamais au disque à chaque image.
    sounds_cache: Vec<(PathBuf, bool)>,
    sounds_cache_key: Option<(Vec<PathBuf>, usize)>,
}

/// The platform's command modifier as egui reports it: Command on macOS, Ctrl elsewhere.
///
/// Le modificateur de commande de la plateforme tel qu'egui le décrit : Commande sous macOS, Ctrl ailleurs.
fn command_modifier() -> egui::Modifiers {
    if cfg!(target_os = "macos") {
        egui::Modifiers { mac_cmd: true, command: true, ..Default::default() }
    } else {
        egui::Modifiers { ctrl: true, command: true, ..Default::default() }
    }
}

impl DeckApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = cc.egui_ctx.clone();
        crate::ui::theme::install_fonts(&ctx);
        let (mut config, _) = Config::load();
        crate::i18n::set(crate::i18n::resolve(config.ui.language));

        let (cmd_tx, cmd_rx) = crossbeam_channel::unbounded::<UiCmd>();
        let (evt_tx, evt_rx) = crossbeam_channel::unbounded::<DaemonEvent>();

        // Outgoing command writer thread (never blocks the UI thread) / Fil d'envoi des commandes (ne bloque jamais le fil UI).
        if let Ok(mut cmd_pipe) = ipc::connect(ROLE_UI_CMD) {
            let _ = std::thread::Builder::new().name("deck-ui-cmd".into()).spawn(move || {
                while let Ok(cmd) = cmd_rx.recv() {
                    if ipc::send_frame(&mut cmd_pipe, &cmd).is_err() {
                        break;
                    }
                }
            });
        }

        // Incoming event reader thread (wakes egui immediately on state updates) / Fil de réception des événements (réveille egui dès qu'un état change).
        let mut init_live = None;
        let mut init_audio = None;
        let mut init_hw = None;
        if let Ok(mut evt_pipe) = ipc::connect(ROLE_UI_EVT) {
            // Read initial Welcome frame right away (< 1 ms local pipe) so the very first frame
            // renders with live device, firmware, and audio state!
            //
            // Lit immédiatement la trame Welcome initiale (< 1 ms sur tube local) pour que la toute
            // première image s'affiche avec l'état en direct du périphérique, du firmware et de l'audio.
            if let Ok(DaemonEvent::Welcome { config_toml, live, audio, hw }) =
                ipc::recv_frame::<DaemonEvent>(&mut evt_pipe)
            {
                if let Ok(mut daemon_cfg) = toml::from_str::<Config>(&config_toml) {
                    if let Some(p) = daemon_cfg.profiles.get(daemon_cfg.active_profile) {
                        daemon_cfg.keys = p.keys.clone();
                        daemon_cfg.knobs = p.knobs.clone();
                    }
                    config = daemon_cfg;
                }
                init_live = Some(live);
                init_audio = Some(audio);
                init_hw = Some(hw);
            }
            let ctx2 = ctx.clone();
            let _ = std::thread::Builder::new().name("deck-ui-evt".into()).spawn(move || {
                while let Ok(ev) = ipc::recv_frame::<DaemonEvent>(&mut evt_pipe) {
                    if evt_tx.send(ev).is_err() {
                        break;
                    }
                    ctx2.request_repaint();
                }
            });
        }

        crate::i18n::set(crate::i18n::resolve(config.ui.language));
        crate::ui::theme::apply(&ctx, config.ui.theme);

        let mut app = Self {
            sent_config: config.clone(),
            applied_theme: Some(config.ui.theme),
            applied_lang: Some(crate::i18n::resolve(config.ui.language)),
            config,
            last_config_push: Instant::now() - Duration::from_secs(1),
            cmd_tx,
            evt_rx,
            live: Live::default(),
            playing: HashSet::new(),
            save_error: None,
            listener_error: None,
            page: Page::Dashboard,
            selected_knob: 0,
            app_levels: HashMap::new(),
            preview_path: None,
            selected: Selected::Key(0),
            outputs: Vec::new(),
            lists_error: None,
            running_apps: Vec::new(),
            led_status: None,
            preview_hit: None,
            fx_clock: None,
            logo: None,
            wordmark: None,
            wizard: None,
            programming_deck: false,
            codes_written: None,
            add_combo_open: false,
            device_connected: false,
            device_log: Vec::new(),
            capture_for: None,
            pending_capture: None,
            autostart: crate::autostart::is_enabled(),
            fw: None,
            fx_key: 0,
            sounds_cache: Vec::new(),
            sounds_cache_key: None,
        };
        if let Some(l) = init_live {
            app.apply_live_snap(l);
        }
        if let Some(a) = init_audio {
            app.apply_audio_snap(a);
        }
        if let Some(h) = init_hw {
            app.apply_hw_snap(h);
        }
        app.ensure_sounds_cache();
        app
    }

    fn send_cmd(&self, cmd: UiCmd) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn refresh_lists(&self) {
        self.send_cmd(UiCmd::RefreshLists);
    }

    pub fn play_sound(&self, key: u8, path: PathBuf, volume: f32, restart: bool, looping: bool, stop_others: bool) {
        self.send_cmd(UiCmd::PlaySound {
            key,
            path,
            volume,
            restart,
            looping,
            stop_others,
            output_id: self.config.sound.output_id.clone(),
        });
    }

    pub fn stop_sounds(&self) {
        self.send_cmd(UiCmd::StopSounds);
    }

    pub fn show_overlay(&self, content: OverlayContent) {
        self.send_cmd(UiCmd::ShowOverlay { content, cfg: self.config.overlay.clone() });
    }

    pub fn select_knob_app(&mut self, knob: usize, exe: String) {
        if knob < 2 {
            self.live.current_app[knob] = Some(exe.clone());
            self.send_cmd(UiCmd::SelectKnobApp { knob: knob as u8, exe });
        }
    }

    pub fn select_knob_output(&mut self, knob: usize, target: usize, switch_default_id: Option<String>) {
        if knob < 2 {
            self.live.current_target[knob] = target;
            self.send_cmd(UiCmd::SelectKnobOutput { knob: knob as u8, target, switch_default_id });
        }
    }

    pub fn set_calibrating(&mut self, on: bool) {
        if on {
            self.live.calib_sigs.clear();
        }
        self.send_cmd(UiCmd::SetCalibrating(on));
    }

    pub fn request_program_deck(&mut self) {
        self.programming_deck = true;
        self.send_cmd(UiCmd::ProgramDeck);
    }

    pub fn reboot_deck_to_update(&self) {
        self.send_cmd(UiCmd::RebootDeckToUpdate);
    }

    /// Cached `(sound_path, exists)` list, recomputed only when the sound set changes.
    ///
    /// Liste `(sound_path, exists)` en cache, recalculée uniquement quand l'ensemble des sons change.
    pub fn ensure_sounds_cache(&mut self) {
        let all = self.config.all_sounds();
        let active = self.config.active_profile;
        let same = self
            .sounds_cache_key
            .as_ref()
            .is_some_and(|(prev, prev_p)| *prev_p == active && *prev == all);
        if !same {
            self.sounds_cache = all.iter().map(|p| (p.clone(), p.exists())).collect();
            self.sounds_cache_key = Some((all, active));
        }
    }

    pub fn invalidate_sounds_cache(&mut self) {
        self.sounds_cache_key = None;
    }

    pub fn sounds_count(&self) -> usize {
        self.sounds_cache.len()
    }

    pub fn sounds_cached(&self) -> &[(PathBuf, bool)] {
        &self.sounds_cache
    }

    fn sync_config(&mut self, force: bool) {
        if self.config == self.sent_config {
            return;
        }
        // Throttle rapid slider drags to ~25 Hz over IPC; discrete clicks send immediately.
        // Limite les glissements rapides de curseur à ~25 Hz sur l'IPC ; les clics ponctuels partent immédiatement.
        if !force && self.last_config_push.elapsed() < Duration::from_millis(40) {
            return;
        }
        let mut copy = self.config.clone();
        copy.store_active();
        if let Ok(toml_str) = toml::to_string(&copy) {
            self.send_cmd(UiCmd::UpdateConfig(toml_str));
            self.sent_config = self.config.clone();
            self.last_config_push = Instant::now();
            self.ensure_sounds_cache();
        }
    }

    pub fn start_capture(&mut self, key: u8) {
        self.pending_capture = None;
        self.capture_for = Some(key);
        self.send_cmd(UiCmd::SetCapture(true));
    }

    pub fn cancel_capture(&mut self) {
        self.pending_capture = None;
        if self.capture_for.take().is_some() {
            self.send_cmd(UiCmd::SetCapture(false));
        }
    }

    fn poll_capture(&mut self, ctx: &egui::Context) {
        let Some(k) = self.capture_for else { return };
        let mut got = self.pending_capture.take();
        let mut cancel = false;
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } => {
                    if *key == egui::Key::Escape && !modifiers.any() {
                        cancel = true;
                    } else if got.is_none() {
                        got = Shortcut::from_egui(*key, *modifiers);
                    }
                    false
                }
                // egui turns Cmd+C / X / V (Ctrl on Windows and Linux) into clipboard events and sends no
                // key event for them: rebuild the shortcut, or ⌘C could never be recorded on a Mac.
                // egui transforme Cmd+C / X / V (Ctrl sous Windows et Linux) en événements de presse-papiers
                // sans événement de touche : on reconstruit le raccourci, sinon ⌘C ne pourrait jamais être
                // enregistré sur Mac.
                egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_) => {
                    if got.is_none() {
                        let key = match e {
                            egui::Event::Copy => egui::Key::C,
                            egui::Event::Cut => egui::Key::X,
                            _ => egui::Key::V,
                        };
                        got = Shortcut::from_egui(key, command_modifier());
                    }
                    false
                }
                egui::Event::Text(_) => false,
                _ => true,
            });
        });
        if cancel {
            self.cancel_capture();
            return;
        }
        if let Some(s) = got {
            self.cancel_capture();
            self.config.keys[k as usize].action = crate::config::KeyAction::Shortcut { shortcut: s };
            self.sync_config(true);
        }
    }

    pub fn flash(&self, live: &Live, c: Control) -> f32 {
        live.last_hit
            .get(&c)
            .map(|t| 1.0 - t.elapsed().as_secs_f32() / 0.35)
            .unwrap_or(0.0)
            .clamp(0.0, 1.0)
            .max(if live.held.contains(&c) { 1.0 } else { 0.0 })
    }

    fn apply_language(&mut self) {
        let lang = crate::i18n::resolve(self.config.ui.language);
        if self.applied_lang != Some(lang) {
            crate::i18n::set(lang);
            self.applied_lang = Some(lang);
        }
    }

    fn apply_live_snap(&mut self, s: LiveSnap) {
        let now = Instant::now();
        self.live.held = s.held.into_iter().collect();
        self.live.last_hit = s
            .last_hit_ms
            .into_iter()
            .filter_map(|(c, ms)| now.checked_sub(Duration::from_millis(ms as u64)).map(|t| (c, t)))
            .collect();
        self.live.current_target = s.current_target;
        self.live.current_app = s.current_app;
        self.live.knob_level = s.knob_level;
        self.playing = s.playing.into_iter().collect();
        self.live.former_codes = s.former_codes;
        self.live.last_unknown = s
            .last_unknown
            .and_then(|(sig, ms)| now.checked_sub(Duration::from_millis(ms as u64)).map(|t| (sig, t)));
        self.live.errors = s
            .errors
            .into_iter()
            .filter_map(|(ms, msg)| now.checked_sub(Duration::from_millis(ms as u64)).map(|t| (t, msg)))
            .collect();
    }

    fn apply_audio_snap(&mut self, a: AudioSnap) {
        self.outputs = a.outputs;
        self.running_apps = a.running_apps;
        self.app_levels = a.app_levels.into_iter().collect();
        self.live.knob_level = a.knob_level;
        self.live.current_app = a.current_app;
        self.lists_error = a.lists_error;
    }

    fn apply_hw_snap(&mut self, h: HwSnap) {
        self.device_connected = h.device_connected;
        self.fw = h.fw;
        self.led_status = h.led_status;
        self.device_log = h.device_log;
        self.save_error = h.save_error;
        self.listener_error = h.listener_error;
    }

    fn drain_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.evt_rx.try_recv() {
            match ev {
                DaemonEvent::Welcome { live, audio, hw, .. } => {
                    self.apply_live_snap(live);
                    self.apply_audio_snap(audio);
                    self.apply_hw_snap(hw);
                }
                DaemonEvent::Live(l) => self.apply_live_snap(l),
                DaemonEvent::ProfileSwitched(i) => {
                    self.config.switch_profile(i);
                    self.sent_config = self.config.clone();
                    self.ensure_sounds_cache();
                }
                DaemonEvent::Audio(a) => self.apply_audio_snap(a),
                DaemonEvent::Hw(h) => self.apply_hw_snap(h),
                DaemonEvent::CalibSigs(sigs) => self.live.calib_sigs.extend(sigs),
                DaemonEvent::CaptureResult(sc) => self.pending_capture = Some(sc),
                DaemonEvent::ProgramDone(ok) => {
                    self.programming_deck = false;
                    self.live.former_codes &= !ok;
                    if self.wizard.is_none() {
                        self.codes_written = Some((ok, Instant::now()));
                    }
                    crate::ui::wizard::on_program_done(self, ok);
                }
                DaemonEvent::Focus => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                DaemonEvent::Quit => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                DaemonEvent::FxClock(ticks) => {
                    let now = ctx.input(|i| i.time);
                    self.fx_clock = Some(crate::ui::fx_preview::DeckClock::update(self.fx_clock, ticks, now));
                }
            }
        }
    }
}

impl eframe::App for DeckApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events(ctx);
        self.sync_config(false);
        if self.config != self.sent_config {
            ctx.request_repaint_after(Duration::from_millis(45));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.apply_language();
        if self.applied_theme != Some(self.config.ui.theme) {
            crate::ui::theme::apply(&ctx, self.config.ui.theme);
            self.applied_theme = Some(self.config.ui.theme);
        }
        self.poll_capture(&ctx);
        crate::ui::wizard::poll(self);
        let prev_page = self.page;
        crate::ui::draw(self, ui);
        if self.page != prev_page {
            if self.page == Page::Sounds {
                self.invalidate_sounds_cache();
            }
            self.ensure_sounds_cache();
            ctx.request_repaint();
        } else {
            self.ensure_sounds_cache();
        }
        self.sync_config(false);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Flush any unsaved edit synchronously before exiting the UI process / Envoie toute modification non enregistrée avant de quitter le processus UI.
        if self.config != self.sent_config {
            let mut copy = self.config.clone();
            copy.store_active();
            if let Ok(toml_str) = toml::to_string(&copy) {
                if let Ok(mut pipe) = ipc::connect(ROLE_UI_CMD) {
                    let _ = ipc::send_frame(&mut pipe, &UiCmd::UpdateConfig(toml_str));
                }
            }
        }
    }
}

#[cfg(test)]
mod capture_tests {
    use super::*;
    use deck_core::protocol::modifiers;

    #[test]
    fn clipboard_events_rebuild_the_command_shortcut() {
        // ⌘C on a Mac, Ctrl+C elsewhere / ⌘C sur Mac, Ctrl+C ailleurs
        let s = Shortcut::from_egui(egui::Key::C, command_modifier()).unwrap();
        let expected = if cfg!(target_os = "macos") { modifiers::WIN } else { modifiers::CTRL };
        assert_eq!(s.mods, expected);
        assert_eq!(s.vk, b'C' as u16);
    }
}
