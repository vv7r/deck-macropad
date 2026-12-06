//! Application state and event handling (no drawing here).
//!
//! État de l'application de diagnostic et traitement des événements (aucun dessin ici).

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
use deck_core::device::{self, Collection, WriteMode};
use deck_core::mapping::{self, Decoded, Decoder, Mapping, Signature};
use deck_core::model::Control;
use deck_core::protocol::{self, LedColor, LedMode};
use deck_core::rawinput::{self, InputMessage, RawEvent, RawInputListener, RawPayload};
use deck_core::hidapi::HidApi;
use eframe::egui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Live,
    Journal,
    Device,
    Program,
}

pub struct LogEntry {
    pub t: Duration,
    pub is_deck: bool,
    pub source: String,
    pub text: String,
    pub decoded: Option<String>,
}

#[derive(Default)]
pub struct LiveState {
    pub held: HashSet<Control>,
    pub last_hit: HashMap<Control, Instant>,
    pub counts: HashMap<Control, u32>,
    pub tested: HashSet<Control>,
    pub last_unknown: Option<(Signature, Instant)>,
}

pub struct Learn {
    pub queue: Vec<Control>,
    pub idx: usize,
}

impl Learn {
    pub fn current(&self) -> Option<Control> {
        self.queue.get(self.idx).copied()
    }
}

pub struct LedCycle {
    pub steps: Vec<(LedMode, LedColor)>,
    pub idx: usize,
    pub next_at: Instant,
}

pub struct ProgramState {
    pub mode: WriteMode,
    pub layer: u8,
    pub confirm_open: bool,
    pub log: Vec<String>,
    pub led_layer: u8,
    pub led_mode: LedMode,
    pub led_color: LedColor,
    pub cycle: Option<LedCycle>,
    /// Raw LED packet head for experiments (bytes 0..16).
    ///
    /// Début de paquet LED brut pour expérimentations (octets 0..16).
    pub exp: [u8; 16],
    /// Byte swept by the ◀ / ▶ buttons / Octet balayé par les boutons ◀ / ▶.
    pub exp_sweep: usize,
    /// Send the LED packet alone, without the `03 FD FE FF` commit (to test volatile changes).
    ///
    /// Envoie le paquet LED seul, sans validation `03 FD FE FF` (pour tester des changements volatils).
    pub exp_no_commit: bool,
}

pub struct DebugApp {
    pub api: Option<HidApi>,
    pub api_error: Option<String>,
    pub collections: Vec<Collection>,
    pub scan_error: Option<String>,
    pub rescan_at: Option<Instant>,
    pub listener: Option<RawInputListener>,
    pub rx: Option<Receiver<InputMessage>>,
    pub listener_error: Option<String>,
    pub mapping: Mapping,
    pub decoder: Decoder,
    pub log: VecDeque<LogEntry>,
    pub show_all_devices: bool,
    pub paused: bool,
    pub live: LiveState,
    pub learn: Option<Learn>,
    pub tab: Tab,
    pub program: ProgramState,
    pub start: Instant,
}

const LOG_CAP: usize = 3000;

/// Run a hidapi call that lists devices away from the UI thread on macOS. There hidapi runs the calling
/// thread's run loop while enumerating, which re-enters winit when done from the UI thread ("tried to
/// handle event while another event is currently being handled" at start-up). Elsewhere it runs in place.
///
/// Exécute un appel hidapi qui liste les périphériques hors du fil de l'interface sous macOS. Là, hidapi
/// fait tourner la boucle d'événements du fil appelant pendant l'énumération, ce qui rappelle winit en plein
/// traitement depuis le fil de l'interface (« tried to handle event while another event is currently being
/// handled » au démarrage). Ailleurs, l'appel se fait sur place.
fn off_ui_thread<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    #[cfg(target_os = "macos")]
    {
        std::thread::scope(|s| s.spawn(f).join().expect("hidapi thread / fil hidapi"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        f()
    }
}

impl DebugApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = cc.egui_ctx.clone();
        let (listener, rx, listener_error) = match RawInputListener::start(move || ctx.request_repaint()) {
            Ok((l, rx)) => (Some(l), Some(rx), None),
            Err(e) => (None, None, Some(e.to_string())),
        };
        let (api, api_error) = match off_ui_thread(device::new_api) {
            Ok(a) => (Some(a), None),
            Err(e) => (None, Some(e.to_string())),
        };
        let mut app = Self {
            api,
            api_error,
            collections: Vec::new(),
            scan_error: None,
            rescan_at: None,
            listener,
            rx,
            listener_error,
            mapping: Mapping::debug_preset(),
            decoder: Decoder::default(),
            log: VecDeque::new(),
            show_all_devices: false,
            paused: false,
            live: LiveState::default(),
            learn: None,
            tab: Tab::Live,
            program: ProgramState {
                mode: WriteMode::Auto,
                layer: 0,
                confirm_open: false,
                log: Vec::new(),
                led_layer: 0,
                led_mode: LedMode::Backlight,
                led_color: LedColor::Cyan,
                cycle: None,
                exp: [0x03, 0xfe, 0xb0, 0x01, 0x08, 0, 0, 0, 0, 0, 0x01, 0x00, 0x51, 0, 0, 0],
                exp_sweep: 11,
                exp_no_commit: false,
            },
            start: Instant::now(),
        };
        app.rescan();
        app
    }

    pub fn connected(&self) -> bool {
        !self.collections.is_empty()
    }

    pub fn rescan(&mut self) {
        self.rescan_at = None;
        let Some(api) = self.api.as_mut() else { return };
        match off_ui_thread(|| device::enumerate(api)) {
            Ok(c) => {
                self.collections = c;
                self.scan_error = None;
            }
            Err(e) => self.scan_error = Some(e.to_string()),
        }
    }

    /// Drain raw input, run timers. Called once per frame.
    ///
    /// Vide la file d'entrées brutes et met à jour les minuteurs. Appelé à chaque image.
    pub fn pump(&mut self, ctx: &egui::Context) {
        let msgs: Vec<InputMessage> = self.rx.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default();
        for m in msgs {
            match m {
                InputMessage::Event(ev) => self.on_event(ev),
                InputMessage::DeviceChanged { .. } => {
                    self.rescan_at = Some(Instant::now() + Duration::from_millis(400));
                }
                InputMessage::Error(e) => self.listener_error = Some(e),
            }
        }
        if let Some(at) = self.rescan_at {
            if Instant::now() >= at {
                self.rescan();
            } else {
                ctx.request_repaint_after(at - Instant::now());
            }
        }
        self.run_led_cycle(ctx);
    }

    fn on_event(&mut self, ev: RawEvent) {
        let decoded = if ev.is_deck { self.decoder.feed(&ev, &self.mapping) } else { Vec::new() };
        let mut decoded_text = Vec::new();
        for d in decoded {
            match d {
                Decoded::Control(ce) => {
                    if ce.pressed {
                        if self.try_learn(ce.signature) {
                            decoded_text.push(trf!("appris → {}", "learned → {}", ce.control));
                            continue;
                        }
                        self.live.held.insert(ce.control);
                        self.live.last_hit.insert(ce.control, Instant::now());
                        *self.live.counts.entry(ce.control).or_default() += 1;
                        self.live.tested.insert(ce.control);
                        decoded_text.push(format!("{} ↓", ce.control));
                    } else {
                        self.live.held.remove(&ce.control);
                        decoded_text.push(format!("{} ↑", ce.control));
                    }
                }
                Decoded::Unknown(sig) => {
                    if self.try_learn(sig) {
                        decoded_text.push(trf!("appris : {sig}", "learned: {sig}"));
                        continue;
                    }
                    self.live.last_unknown = Some((sig, Instant::now()));
                    decoded_text.push(trf!("inconnu : {sig}", "unknown: {sig}"));
                }
            }
        }
        if self.paused {
            return;
        }
        if !ev.is_deck && !self.show_all_devices {
            return;
        }
        if let RawPayload::Mouse { button_flags: 0, wheel: 0, hwheel: 0, .. } = ev.payload {
            if !ev.is_deck {
                return; // ignore plain movements of the regular mouse / ignore les simples déplacements de la souris
            }
        }
        let entry = LogEntry {
            t: ev.at.saturating_duration_since(self.start),
            is_deck: ev.is_deck,
            source: rawinput::short_path(&ev.device_path),
            text: describe(&ev.payload),
            decoded: if decoded_text.is_empty() { None } else { Some(decoded_text.join(", ")) },
        };
        self.log.push_back(entry);
        while self.log.len() > LOG_CAP {
            self.log.pop_front();
        }
    }

    fn try_learn(&mut self, sig: Signature) -> bool {
        let Some(learn) = self.learn.as_mut() else { return false };
        let Some(control) = learn.current() else { return false };
        self.mapping.learn(sig, control);
        learn.idx += 1;
        if learn.current().is_none() {
            self.learn = None;
        }
        // The key that was just learned will be released: forget held state.
        // La touche qui vient d'être apprise va être relâchée : on oublie l'état maintenu.
        self.decoder.reset();
        true
    }

    pub fn start_learn(&mut self, controls: Vec<Control>) {
        self.learn = Some(Learn { queue: controls, idx: 0 });
    }

    pub fn reset_live(&mut self) {
        self.live = LiveState::default();
    }

    pub fn write_debug_mapping(&mut self) {
        let Some(api) = self.api.as_ref() else { return };
        let layer = self.program.layer;
        let packets: Vec<protocol::Packet> = match mapping::debug_program(layer) {
            Ok(v) => v.into_iter().flat_map(|(_, p)| p).collect(),
            Err(e) => {
                self.program.log.push(format!("✗ {e}"));
                return;
            }
        };
        self.program.log.push(trf!(
            "Écriture du mapping debug sur la couche {} ({} paquets)…",
            "Writing the debug mapping to layer {} ({} packets)…",
            layer + 1,
            packets.len()
        ));
        match device::write_packets(api, &packets, self.program.mode) {
            Ok(log) => {
                self.program.log.push(trf!("✔ terminé (mode : {})", "✔ done (mode: {})", log.mode.label()));
                self.program.log.extend(log.lines);
                self.mapping = Mapping::debug_preset();
                self.decoder.reset();
                self.reset_live();
            }
            Err(e) => self.program.log.push(format!("✗ {e:#}")),
        }
    }

    pub fn send_led(&mut self, layer: u8, mode: LedMode, color: LedColor) -> bool {
        let Some(api) = self.api.as_ref() else { return false };
        let packets = match protocol::set_led(layer, mode, color) {
            Ok(p) => p,
            Err(e) => {
                self.program.log.push(format!("✗ {e}"));
                return false;
            }
        };
        let what = if mode.has_color() {
            format!("{} {}", mode.label(), color.label())
        } else {
            mode.label().to_string()
        };
        match device::write_packets(api, &packets, self.program.mode) {
            Ok(log) => {
                self.program.log.push(trf!("LED couche {} : {what} ✔", "LED layer {}: {what} ✔", layer + 1));
                self.program.log.extend(log.lines);
                true
            }
            Err(e) => {
                self.program.log.push(trf!("LED couche {} : {what} ✗ {e:#}", "LED layer {}: {what} ✗ {e:#}", layer + 1));
                false
            }
        }
    }

    /// Send the experimental LED packet followed by the commit packet.
    ///
    /// Envoie le paquet LED expérimental suivi (sauf option contraire) du paquet de validation.
    pub fn send_led_raw(&mut self) {
        let Some(api) = self.api.as_ref() else { return };
        let mut p = [0u8; protocol::PACKET_LEN];
        p[..16].copy_from_slice(&self.program.exp);
        let mut commit = [0u8; protocol::PACKET_LEN];
        commit[..4].copy_from_slice(&[0x03, 0xfd, 0xfe, 0xff]);
        let no_commit = self.program.exp_no_commit;
        let packets: &[protocol::Packet] = if no_commit { &[p] } else { &[p, commit] };
        let how = if no_commit { tr!("SANS validation", "WITHOUT commit") } else { tr!("avec validation", "with commit") };
        match device::write_packets(api, packets, self.program.mode) {
            Ok(_) => self.program.log.push(trf!("LED brut ({how}) → {} ✔", "Raw LED ({how}) → {} ✔", protocol::hex_trimmed(&p))),
            Err(e) => self.program.log.push(trf!("LED brut ✗ {e:#}", "Raw LED ✗ {e:#}")),
        }
    }

    pub fn start_led_cycle(&mut self) {
        let mut steps = Vec::new();
        for mode in [LedMode::Backlight, LedMode::Shock, LedMode::Shock2, LedMode::Press] {
            for c in LedColor::ALL {
                steps.push((mode, c));
            }
        }
        steps.push((LedMode::Off, LedColor::Red));
        self.program.cycle = Some(LedCycle { steps, idx: 0, next_at: Instant::now() });
    }

    fn run_led_cycle(&mut self, ctx: &egui::Context) {
        let Some(cycle) = self.program.cycle.as_mut() else { return };
        let now = Instant::now();
        if now < cycle.next_at {
            ctx.request_repaint_after(cycle.next_at - now);
            return;
        }
        let Some(&(mode, color)) = cycle.steps.get(cycle.idx) else {
            self.program.cycle = None;
            return;
        };
        cycle.idx += 1;
        cycle.next_at = now + Duration::from_millis(1500);
        let layer = self.program.led_layer;
        if !self.send_led(layer, mode, color) {
            self.program.cycle = None;
        }
        ctx.request_repaint_after(Duration::from_millis(1500));
    }

    pub fn clear_log(&mut self) {
        self.log.clear();
    }
}

impl eframe::App for DebugApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.pump(&ctx);
        crate::ui::draw(self, ui);
    }
}

pub fn describe(p: &RawPayload) -> String {
    match p {
        RawPayload::Keyboard { vkey, make_code, flags, down } => trf!(
            "Clavier {:<10} {}  vk=0x{vkey:02X} scan=0x{make_code:02X} flags=0x{flags:X}",
            "Keyboard {:<10} {}  vk=0x{vkey:02X} scan=0x{make_code:02X} flags=0x{flags:X}",
            mapping::vk::name(*vkey),
            if *down { "↓" } else { "↑" },
        ),
        RawPayload::Mouse { button_flags, wheel, hwheel, dx, dy } => {
            let mut s = String::from(tr!("Souris", "Mouse"));
            if *button_flags != 0 {
                s += &trf!(" boutons=0x{button_flags:03X}", " buttons=0x{button_flags:03X}");
            }
            if *wheel != 0 {
                s += &trf!(" molette={wheel}", " wheel={wheel}");
            }
            if *hwheel != 0 {
                s += &trf!(" molette H={hwheel}", " wheel H={hwheel}");
            }
            if *dx != 0 || *dy != 0 {
                s += &format!(" dx={dx} dy={dy}");
            }
            s
        }
        RawPayload::Hid { usage_page, usage, data } => {
            let extra = if *usage_page == 0x0C {
                format!("  usage=0x{:03X}", mapping::consumer_usage(data))
            } else {
                String::new()
            };
            format!("HID page 0x{usage_page:02X}/0x{usage:02X} [{}]{extra}", protocol::hex(data))
        }
    }
}
