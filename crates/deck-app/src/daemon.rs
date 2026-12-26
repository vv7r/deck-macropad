//! Lightweight background daemon (`Deck.exe` / `Deck.exe --tray`).
//!
//! Runs with zero GUI/OpenGL libraries loaded (~4–7 MB RAM, 0 % idle CPU). Spawns `Deck.exe --ui`
//! on demand when the user opens Deck, and reclaims 100 % of GPU/UI memory as soon as the window
//! is closed.
//!
//! Démon léger en arrière-plan (`Deck.exe` / `Deck.exe --tray`).
//!
//! Tourne sans charger aucune bibliothèque graphique/OpenGL (~4–7 Mo de RAM, 0 % CPU au repos).
//! Lance `Deck.exe --ui` à la demande lorsque l'utilisateur ouvre Deck et récupère 100 % de la
//! mémoire GPU/UI dès la fermeture de la fenêtre.

use std::process::{Child, Command};
#[cfg(windows)]
use std::sync::atomic::AtomicIsize;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use deck_core::mapping::Signature;
use deck_core::model::Control;
use deck_core::rawinput::RawInputListener;
#[cfg(windows)]
use windows::core::w;
#[cfg(windows)]
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
#[cfg(windows)]
use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
#[cfg(windows)]
use windows::Win32::System::Threading::GetCurrentProcess;
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, PostMessageW,
    PostQuitMessage, RegisterClassW, TranslateMessage, HWND_MESSAGE, MSG, WM_APP, WNDCLASSW,
};

use crate::audio::{self, VolumeState};
use crate::config::{Config, KnobMode, LedConfig, Orientation, PressPart, Rgb, TargetKind};
use crate::engine::{me_exe, Capture, Engine, Live, Shared};
use crate::ipc::{
    self, AudioSnap, DaemonEvent, HwSnap, LiveSnap, UiCmd, ROLE_PING_OPEN, ROLE_UI_CMD, ROLE_UI_EVT,
};
use crate::overlay::Overlay;
use crate::sound::{Playing, SoundCmd, SoundPlayer};
use crate::tray::{self, TrayCmd};
use crate::ui::theme::icon;

#[cfg(windows)]
const WM_APP_OPEN_UI: u32 = WM_APP + 10;
#[cfg(windows)]
const WM_APP_RELABEL_TRAY: u32 = WM_APP + 11;
#[cfg(windows)]
const WM_APP_QUIT: u32 = WM_APP + 12;

#[derive(Clone, Copy)]
enum MainCmd {
    OpenUi,
    RelabelTray,
    Quit,
}

#[derive(Clone)]
struct MainWake {
    tx: Sender<MainCmd>,
    #[cfg(windows)]
    hwnd: Arc<AtomicIsize>,
    #[cfg(target_os = "macos")]
    rl: Arc<AtomicUsize>,
}

impl MainWake {
    fn send(&self, cmd: MainCmd) {
        let _ = self.tx.send(cmd);
        #[cfg(windows)]
        {
            let h = self.hwnd.load(Ordering::SeqCst);
            if h != 0 {
                let msg = match cmd {
                    MainCmd::OpenUi => WM_APP_OPEN_UI,
                    MainCmd::RelabelTray => WM_APP_RELABEL_TRAY,
                    MainCmd::Quit => WM_APP_QUIT,
                };
                unsafe {
                    let _ = PostMessageW(Some(HWND(h as *mut _)), msg, WPARAM(0), LPARAM(0));
                }
            }
        }
        #[cfg(target_os = "macos")]
        {
            let p = self.rl.load(Ordering::SeqCst);
            if p != 0 {
                unsafe {
                    core_foundation_sys::runloop::CFRunLoopWakeUp(p as _);
                }
            }
        }
    }
}

enum WorkerMsg {
    EngineWake,
    UiConnected,
    UiDisconnected,
    ConfigChanged,
    RefreshLists,
    SelectKnobOutput { knob: u8, target: usize, switch_default_id: Option<String> },
    ProgramDeck,
    RebootDeckToUpdate,
}

struct Subscribers {
    list: Mutex<Vec<(u64, Sender<DaemonEvent>)>>,
    next_id: AtomicUsize,
    count: AtomicUsize,
}

impl Subscribers {
    fn new() -> Self {
        Self {
            list: Mutex::new(Vec::new()),
            next_id: AtomicUsize::new(1),
            count: AtomicUsize::new(0),
        }
    }

    fn has_clients(&self) -> bool {
        self.count.load(Ordering::Relaxed) > 0
    }

    fn add(&self, tx: Sender<DaemonEvent>) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) as u64;
        let mut list = self.list.lock().unwrap();
        list.push((id, tx));
        self.count.store(list.len(), Ordering::Relaxed);
        id
    }

    fn remove(&self, id: u64) {
        let mut list = self.list.lock().unwrap();
        list.retain(|(x, _)| *x != id);
        self.count.store(list.len(), Ordering::Relaxed);
    }

    fn clear(&self) {
        let mut list = self.list.lock().unwrap();
        list.clear();
        self.count.store(0, Ordering::Relaxed);
    }

    fn broadcast(&self, ev: DaemonEvent) {
        let mut list = self.list.lock().unwrap();
        if list.is_empty() {
            return;
        }
        list.retain(|(_, tx)| tx.send(ev.clone()).is_ok());
        self.count.store(list.len(), Ordering::Relaxed);
    }
}

fn needs_mouse(cfg: &Config) -> bool {
    cfg.mapping.iter().any(|e| matches!(e.signature, Signature::MouseButton(_) | Signature::Wheel { .. }))
}

fn trim_working_set() {
    #[cfg(windows)]
    unsafe {
        let _ = EmptyWorkingSet(GetCurrentProcess());
    }
}

/// macOS: clicks on the menu bar icon only arrive through NSApplication's event queue, which a bare
/// CFRunLoop does not drain.
///
/// macOS : les clics sur l'icône de la barre des menus n'arrivent que par la file d'événements de
/// NSApplication, qu'une simple boucle CFRunLoop ne vide pas.
#[cfg(target_os = "macos")]
mod mac_app {
    use objc2::rc::Retained;
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSEventMask};
    use objc2_foundation::{NSDate, NSDefaultRunLoopMode};

    /// Menu bar app ("accessory": no Dock icon), ready to receive events. Main thread only.
    ///
    /// Appli de barre des menus (« accessoire » : pas d'icône dans le Dock), prête à recevoir les événements.
    pub fn init() -> Option<Retained<NSApplication>> {
        let app = NSApplication::sharedApplication(MainThreadMarker::new()?);
        let _ = app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        app.finishLaunching();
        Some(app)
    }

    /// Waits up to `secs` for an event, then handles every pending one.
    ///
    /// Attend un événement au plus `secs` secondes, puis traite tous ceux en attente.
    pub fn pump(app: &NSApplication, secs: f64) {
        let mode = unsafe { NSDefaultRunLoopMode };
        let mut until = NSDate::dateWithTimeIntervalSinceNow(secs);
        while let Some(ev) = app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&until), mode, true) {
            app.sendEvent(&ev);
            until = NSDate::distantPast();
        }
    }
}

pub fn run(start_hidden: bool) -> anyhow::Result<()> {
    audio::com_init();
    #[cfg(target_os = "macos")]
    let ns_app = mac_app::init();
    let (config, load_error) = Config::load();
    let initial_lang = crate::i18n::resolve(config.ui.language);
    crate::i18n::set(initial_lang);

    let shared = Arc::new(Shared {
        calibrating: AtomicBool::new(false),
        config: RwLock::new(config.clone()),
        live: Mutex::new(Live::default()),
        capture: Mutex::new(Capture::default()),
        volume_link: Mutex::new(None),
    });
    if let Some(e) = load_error {
        shared.live.lock().unwrap().error(e);
    }

    let subs = Arc::new(Subscribers::new());
    let (worker_tx, worker_rx) = crossbeam_channel::unbounded::<WorkerMsg>();

    let overlay = Overlay::start();
    let (err_tx, sound_errors) = crossbeam_channel::unbounded::<String>();
    let playing: Playing = Default::default();
    let sound = {
        let wtx = worker_tx.clone();
        SoundPlayer::start(err_tx, playing.clone(), move || {
            let _ = wtx.send(WorkerMsg::EngineWake);
        })
    };

    let want_mouse = needs_mouse(&config);
    let (listener, listener_error) = match RawInputListener::start_deck(want_mouse, || {}) {
        Ok((l, rx)) => {
            let wtx = worker_tx.clone();
            Engine::spawn(shared.clone(), rx, overlay.clone(), sound.clone(), move || {
                let _ = wtx.send(WorkerMsg::EngineWake);
            });
            (Some(Arc::new(l)), None)
        }
        Err(e) => (None, Some(e.to_string())),
    };

    let save_status: Arc<Mutex<Option<String>>> = Default::default();
    let saver = spawn_saver(save_status.clone(), worker_tx.clone());

    #[cfg(target_os = "linux")]
    let _ = gtk::init();

    let (main_tx, main_rx) = crossbeam_channel::unbounded::<MainCmd>();
    #[cfg(windows)]
    let main_hwnd = Arc::new(AtomicIsize::new(0));
    #[cfg(windows)]
    let hwnd_ready = create_daemon_window(&main_hwnd)?;

    let main_wake = MainWake {
        tx: main_tx,
        #[cfg(windows)]
        hwnd: main_hwnd,
        #[cfg(target_os = "macos")]
        rl: Arc::new(AtomicUsize::new(unsafe { core_foundation_sys::runloop::CFRunLoopGetCurrent() as usize })),
    };

    let (_tray, tray_menu) = {
        let mw = main_wake.clone();
        match tray::create(move |cmd| {
            mw.send(match cmd {
                TrayCmd::Open => MainCmd::OpenUi,
                TrayCmd::Quit => MainCmd::Quit,
            });
        }) {
            Ok((t, m)) => (Some(t), Some(m)),
            Err(e) => {
                shared
                    .live
                    .lock()
                    .unwrap()
                    .error(trf!("icône de notification : {e}", "notification icon: {e}"));
                (None, None)
            }
        }
    };

    let latest_audio: Arc<Mutex<AudioSnap>> = Default::default();
    let latest_hw: Arc<Mutex<HwSnap>> = Arc::new(Mutex::new(HwSnap {
        listener_error,
        ..Default::default()
    }));

    spawn_worker(
        shared.clone(),
        subs.clone(),
        playing.clone(),
        sound_errors,
        save_status,
        latest_audio.clone(),
        latest_hw.clone(),
        worker_rx,
    );

    spawn_ipc_server(
        shared.clone(),
        subs.clone(),
        playing,
        latest_audio,
        latest_hw,
        overlay,
        sound,
        saver,
        listener.clone(),
        worker_tx,
        main_wake,
        initial_lang,
    );

    let mut ui_child: Option<Child> = None;
    if !start_hidden {
        spawn_or_focus_ui(&mut ui_child, &subs);
    } else {
        trim_working_set();
    }

    #[cfg(windows)]
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            while let Ok(cmd) = main_rx.try_recv() {
                match cmd {
                    MainCmd::OpenUi => spawn_or_focus_ui(&mut ui_child, &subs),
                    MainCmd::RelabelTray => {
                        if let Some(m) = &tray_menu {
                            m.relabel();
                        }
                    }
                    MainCmd::Quit => {
                        shutdown_ui_and_save(&shared, &subs, &mut ui_child);
                        let _ = DestroyWindow(HWND(hwnd_ready as *mut _));
                        PostQuitMessage(0);
                    }
                }
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    #[cfg(target_os = "linux")]
    loop {
        while gtk::events_pending() {
            gtk::main_iteration_do(false);
        }
        let mut quit = false;
        while let Ok(cmd) = main_rx.try_recv() {
            match cmd {
                MainCmd::OpenUi => spawn_or_focus_ui(&mut ui_child, &subs),
                MainCmd::RelabelTray => {
                    if let Some(m) = &tray_menu {
                        m.relabel();
                    }
                }
                MainCmd::Quit => {
                    shutdown_ui_and_save(&shared, &subs, &mut ui_child);
                    quit = true;
                }
            }
        }
        if quit {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    #[cfg(target_os = "macos")]
    unsafe {
        use core_foundation_sys::runloop::{kCFRunLoopDefaultMode, CFRunLoopRunInMode};
        loop {
            match &ns_app {
                Some(app) => mac_app::pump(app, 0.1),
                None => {
                    CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.1, 0);
                }
            }
            let mut quit = false;
            while let Ok(cmd) = main_rx.try_recv() {
                match cmd {
                    MainCmd::OpenUi => spawn_or_focus_ui(&mut ui_child, &subs),
                    MainCmd::RelabelTray => {
                        if let Some(m) = &tray_menu {
                            m.relabel();
                        }
                    }
                    MainCmd::Quit => {
                        shutdown_ui_and_save(&shared, &subs, &mut ui_child);
                        quit = true;
                    }
                }
            }
            if quit {
                break;
            }
        }
    }

    drop(_tray);
    drop(listener);
    Ok(())
}

fn shutdown_ui_and_save(shared: &Shared, subs: &Subscribers, ui_child: &mut Option<Child>) {
    subs.broadcast(DaemonEvent::Quit);
    let _ = shared.config.read().unwrap().save();
    if let Some(mut c) = ui_child.take() {
        for _ in 0..15 {
            if matches!(c.try_wait(), Ok(Some(_))) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = c.kill();
    }
}

fn spawn_or_focus_ui(ui_child: &mut Option<Child>, subs: &Subscribers) {
    if let Some(c) = ui_child.as_mut() {
        if matches!(c.try_wait(), Ok(None)) {
            subs.broadcast(DaemonEvent::Focus);
            return;
        }
        *ui_child = None;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Ok(child) = Command::new(exe).arg("--ui").spawn() {
            *ui_child = Some(child);
        }
    }
}

#[cfg(windows)]
fn create_daemon_window(out: &Arc<AtomicIsize>) -> anyhow::Result<isize> {
    unsafe {
        let hinst = GetModuleHandleW(None)?;
        let class = w!("DeckDaemonMsg");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(daemon_wndproc),
            hInstance: hinst.into(),
            lpszClassName: class,
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            Default::default(),
            class,
            w!("Deck daemon"),
            Default::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(hinst.into()),
            None,
        )?;
        let raw = hwnd.0 as isize;
        out.store(raw, Ordering::SeqCst);
        Ok(raw)
    }
}

#[cfg(windows)]
unsafe extern "system" fn daemon_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn snapshot_live(shared: &Shared, playing: &Playing) -> LiveSnap {
    let live = shared.live.lock().unwrap();
    let play_vec: Vec<u8> = playing.lock().unwrap().iter().copied().collect();
    let now = Instant::now();
    let last_hit_ms = live
        .last_hit
        .iter()
        .filter_map(|(&c, &t)| {
            let ms = now.saturating_duration_since(t).as_millis();
            (ms < 2000).then_some((c, ms as u32))
        })
        .collect();
    let last_unknown = live.last_unknown.and_then(|(sig, t)| {
        let ms = now.saturating_duration_since(t).as_millis();
        (ms < 60_000).then_some((sig, ms as u32))
    });
    let errors = live
        .errors
        .iter()
        .map(|(t, msg)| (now.saturating_duration_since(*t).as_millis().min(u32::MAX as u128) as u32, msg.clone()))
        .collect();
    LiveSnap {
        held: live.held.iter().copied().collect(),
        last_hit_ms,
        current_target: live.current_target,
        current_app: live.current_app.clone(),
        knob_level: live.knob_level,
        playing: play_vec,
        last_unknown,
        former_codes: live.former_codes,
        errors,
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_ipc_server(
    shared: Arc<Shared>,
    subs: Arc<Subscribers>,
    playing: Playing,
    latest_audio: Arc<Mutex<AudioSnap>>,
    latest_hw: Arc<Mutex<HwSnap>>,
    overlay: Overlay,
    sound: SoundPlayer,
    saver: Sender<Config>,
    listener: Option<Arc<RawInputListener>>,
    worker_tx: Sender<WorkerMsg>,
    main_wake: MainWake,
    initial_lang: crate::i18n::Lang,
) {
    let applied_lang = Arc::new(Mutex::new(initial_lang));
    std::thread::Builder::new()
        .name("deck-ipc".into())
        .spawn(move || loop {
            let Ok((mut pipe, role)) = ipc::accept() else {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            };
            match role {
                ROLE_PING_OPEN => {
                    main_wake.send(MainCmd::OpenUi);
                }
                ROLE_UI_EVT => {
                    let (tx, rx) = crossbeam_channel::unbounded::<DaemonEvent>();
                    let welcome = {
                        let cfg = shared.config.read().unwrap().clone();
                        let mut copy = cfg;
                        copy.store_active();
                        let config_toml = toml::to_string(&copy).unwrap_or_default();
                        DaemonEvent::Welcome {
                            config_toml,
                            live: snapshot_live(&shared, &playing),
                            audio: latest_audio.lock().unwrap().clone(),
                            hw: latest_hw.lock().unwrap().clone(),
                        }
                    };
                    let _ = tx.send(welcome);
                    let sub_id = subs.add(tx);
                    let _ = worker_tx.send(WorkerMsg::UiConnected);
                    let subs2 = subs.clone();
                    let wtx2 = worker_tx.clone();
                    let _ = std::thread::Builder::new().name("deck-ipc-evt".into()).spawn(move || {
                        while let Ok(ev) = rx.recv() {
                            if ipc::send_frame(&mut pipe, &ev).is_err() {
                                break;
                            }
                        }
                        subs2.remove(sub_id);
                        let _ = wtx2.send(WorkerMsg::UiDisconnected);
                    });
                }
                ROLE_UI_CMD => {
                    let shared = shared.clone();
                    let subs3 = subs.clone();
                    let overlay = overlay.clone();
                    let sound = sound.clone();
                    let saver = saver.clone();
                    let listener = listener.clone();
                    let worker_tx = worker_tx.clone();
                    let main_wake = main_wake.clone();
                    let applied_lang = applied_lang.clone();
                    let _ = std::thread::Builder::new().name("deck-ipc-cmd".into()).spawn(move || {
                        while let Ok(cmd) = ipc::recv_frame::<UiCmd>(&mut pipe) {
                            handle_ui_cmd(
                                cmd,
                                &shared,
                                &overlay,
                                &sound,
                                &saver,
                                listener.as_deref(),
                                &worker_tx,
                                &main_wake,
                                &applied_lang,
                            );
                        }
                        // Safety cleanup when the UI window closes: drop event streams, exit calibration & capture.
                        // Nettoyage de sécurité à la fermeture de la fenêtre UI : coupe les flux d'événements, quitte le calibrage et la capture.
                        subs3.clear();
                        shared.calibrating.store(false, Ordering::SeqCst);
                        shared.capture.lock().unwrap().active = false;
                        if let Some(l) = listener.as_deref() {
                            let mouse = needs_mouse(&shared.config.read().unwrap());
                            l.set_mouse(mouse);
                        }
                        let _ = worker_tx.send(WorkerMsg::UiDisconnected);
                    });
                }
                _ => {}
            }
        })
        .expect("ipc thread");
}

#[allow(clippy::too_many_arguments)]
fn handle_ui_cmd(
    cmd: UiCmd,
    shared: &Shared,
    overlay: &Overlay,
    sound: &SoundPlayer,
    saver: &Sender<Config>,
    listener: Option<&RawInputListener>,
    worker_tx: &Sender<WorkerMsg>,
    main_wake: &MainWake,
    applied_lang: &Mutex<crate::i18n::Lang>,
) {
    match cmd {
        UiCmd::UpdateConfig(text) => {
            if let Ok(mut cfg) = toml::from_str::<Config>(&text) {
                if let Some(p) = cfg.profiles.get(cfg.active_profile) {
                    if cfg.keys.is_empty() {
                        cfg.keys = p.keys.clone();
                    }
                    if cfg.knobs.is_empty() {
                        cfg.knobs = p.knobs.clone();
                    }
                }
                let lang = crate::i18n::resolve(cfg.ui.language);
                {
                    let mut prev = applied_lang.lock().unwrap();
                    if *prev != lang {
                        *prev = lang;
                        crate::i18n::set(lang);
                        main_wake.send(MainCmd::RelabelTray);
                    }
                }
                if let Some(l) = listener {
                    let cal = shared.calibrating.load(Ordering::SeqCst);
                    l.set_mouse(cal || needs_mouse(&cfg));
                }
                *shared.config.write().unwrap() = cfg.clone();
                let _ = saver.send(cfg);
                let _ = worker_tx.send(WorkerMsg::ConfigChanged);
            }
        }
        UiCmd::PlaySound { key, path, volume, restart, looping, stop_others, output_id } => {
            sound.send(SoundCmd::SetOutput(output_id));
            sound.send(SoundCmd::Play { key, path, volume, restart, looping, stop_others });
        }
        UiCmd::StopSounds => sound.send(SoundCmd::StopAll),
        UiCmd::ShowOverlay { content, cfg } => overlay.show(content, &cfg),
        UiCmd::SetCalibrating(on) => {
            // Calibrating maps the codes seen so far: forget the last unknown one (its warning stayed 60 s).
            // La calibration associe les codes vus jusque-là : on oublie le dernier inconnu (son avertissement restait 60 s).
            let mut live = shared.live.lock().unwrap();
            live.last_unknown = None;
            if on {
                live.calib_sigs.clear();
            }
            drop(live);
            shared.calibrating.store(on, Ordering::SeqCst);
            if let Some(l) = listener {
                let mouse = needs_mouse(&shared.config.read().unwrap());
                l.set_mouse(on || mouse);
            }
        }
        UiCmd::SetCapture(on) => {
            let mut cap = shared.capture.lock().unwrap();
            cap.active = on;
            cap.mods = 0;
            if on {
                cap.result = None;
            }
        }
        UiCmd::SelectKnobApp { knob, exe } => {
            if (knob as usize) < 2 {
                shared.live.lock().unwrap().current_app[knob as usize] = Some(exe);
                let _ = worker_tx.send(WorkerMsg::EngineWake);
            }
        }
        UiCmd::SelectKnobOutput { knob, target, switch_default_id } => {
            let _ = worker_tx.send(WorkerMsg::SelectKnobOutput { knob, target, switch_default_id });
        }
        UiCmd::RefreshLists => {
            let _ = worker_tx.send(WorkerMsg::RefreshLists);
        }
        UiCmd::ProgramDeck => {
            let _ = worker_tx.send(WorkerMsg::ProgramDeck);
        }
        UiCmd::RebootDeckToUpdate => {
            let _ = worker_tx.send(WorkerMsg::RebootDeckToUpdate);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_worker(
    shared: Arc<Shared>,
    subs: Arc<Subscribers>,
    playing: Playing,
    sound_errors: Receiver<String>,
    save_status: Arc<Mutex<Option<String>>>,
    latest_audio: Arc<Mutex<AudioSnap>>,
    latest_hw: Arc<Mutex<HwSnap>>,
    rx: Receiver<WorkerMsg>,
) {
    std::thread::Builder::new()
        .name("deck-worker".into())
        .spawn(move || {
            audio::com_init();
            sync_targets_with_default_output(&shared);

            let init_cfg = shared.config.read().unwrap().clone();
            let mut w = HwWorker::new(init_cfg.led, init_cfg.ui.orientation);
            w.outputs = audio::list_outputs().unwrap_or_default();

            w.check_device(&shared, true);
            w.publish_hw(&save_status, &latest_hw, &subs);

            loop {
                let ui_open = subs.has_clients();
                let next_led = w.led_changed_at.map(|t| Duration::from_millis(250).saturating_sub(t.elapsed()));
                let next_save = w.led_save_at.map(|t| t.saturating_duration_since(Instant::now()));
                let timeout = [
                    next_led,
                    next_save,
                    ui_open.then_some(Duration::from_millis(1000)),
                ]
                .into_iter()
                .flatten()
                .min();

                let msg = match timeout {
                    Some(d) => match rx.recv_timeout(d) {
                        Ok(m) => Some(m),
                        Err(RecvTimeoutError::Timeout) => None,
                        Err(RecvTimeoutError::Disconnected) => break,
                    },
                    None => match rx.recv() {
                        Ok(m) => Some(m),
                        Err(_) => break,
                    },
                };

                let mut force_lists = false;
                let mut force_volumes = false;
                let mut push_live = false;
                let mut hw_dirty = false;
                let mut trim_mem = false;
                let mut force_clock = false;

                let mut process_msg = |m: WorkerMsg| match m {
                    WorkerMsg::EngineWake => push_live = true,
                    WorkerMsg::UiConnected => {
                        force_clock = true;
                        force_lists = true;
                        force_volumes = true;
                        push_live = true;
                    }
                    WorkerMsg::UiDisconnected => {
                        if !subs.has_clients() {
                            trim_mem = true;
                        }
                    }
                    WorkerMsg::ConfigChanged => {
                        force_volumes = subs.has_clients();
                        hw_dirty = true;
                    }
                    WorkerMsg::RefreshLists => force_lists = true,
                    WorkerMsg::SelectKnobOutput { knob, target, switch_default_id } => {
                        if (knob as usize) < 2 {
                            shared.live.lock().unwrap().current_target[knob as usize] = target;
                        }
                        if let Some(id) = switch_default_id {
                            if let Err(e) = audio::set_default_output(&id) {
                                shared
                                    .live
                                    .lock()
                                    .unwrap()
                                    .error(trf!("Bascule de sortie : {e:#}", "Output switch: {e:#}"));
                            }
                        }
                        force_volumes = true;
                        push_live = true;
                    }
                    WorkerMsg::ProgramDeck => {
                        let ok = w.program_deck();
                        if ok {
                            shared.live.lock().unwrap().former_codes = false;
                            push_live = true;
                        }
                        w.publish_hw(&save_status, &latest_hw, &subs);
                        subs.broadcast(DaemonEvent::ProgramDone(ok));
                    }
                    WorkerMsg::RebootDeckToUpdate => {
                        w.reboot_deck_to_update();
                        w.publish_hw(&save_status, &latest_hw, &subs);
                    }
                };

                if let Some(first) = msg {
                    process_msg(first);
                    while let Ok(more) = rx.try_recv() {
                        process_msg(more);
                    }
                }

                for e in sound_errors.try_iter() {
                    shared.live.lock().unwrap().error(e);
                    push_live = true;
                }

                // Forward calibration & shortcut capture events immediately / Transmet immédiatement les événements de calibrage et de capture de raccourcis.
                let (switched, calib_sigs, cap_res) = {
                    let mut live = shared.live.lock().unwrap();
                    let sw = live.profile_switched.take();
                    let cs = std::mem::take(&mut live.calib_sigs);
                    drop(live);
                    let cr = shared.capture.lock().unwrap().result.take();
                    (sw, cs, cr)
                };
                if let Some(i) = switched {
                    // Save profile switch performed from a physical key / Enregistre le changement de profil effectué depuis une touche physique.
                    let cfg = shared.config.read().unwrap().clone();
                    let _ = cfg.save();
                    subs.broadcast(DaemonEvent::ProfileSwitched(i));
                    push_live = true;
                }
                if !calib_sigs.is_empty() {
                    subs.broadcast(DaemonEvent::CalibSigs(calib_sigs));
                }
                if let Some(sc) = cap_res {
                    subs.broadcast(DaemonEvent::CaptureResult(sc));
                }

                if w.check_device(&shared, subs.has_clients()) {
                    hw_dirty = true;
                }
                if w.auto_apply_leds(&shared) {
                    hw_dirty = true;
                }
                if w.save_leds_when_due() {
                    hw_dirty = true;
                }
                // Only serves the lighting drawn in the window: not needed while another program drives the LEDs.
                // Ne sert qu'à l'éclairage dessiné dans la fenêtre : inutile quand un autre programme gère les LED.
                if subs.has_clients() && !shared.config.read().unwrap().led.external {
                    if let Some(t) = w.fx_clock_when_due(force_clock) {
                        subs.broadcast(DaemonEvent::FxClock(t));
                    }
                }

                if force_lists {
                    match audio::list_outputs() {
                        Ok(outs) => {
                            w.outputs = outs;
                            w.lists_error = None;
                        }
                        Err(e) => w.lists_error = Some(format!("{e:#}")),
                    }
                    force_volumes = true;
                }

                if subs.has_clients()
                    && (force_volumes || w.volumes_checked.is_none_or(|t| t.elapsed() >= Duration::from_millis(950)))
                {
                    let snap = w.refresh_volumes(&shared);
                    *latest_audio.lock().unwrap() = snap.clone();
                    subs.broadcast(DaemonEvent::Audio(snap));
                }

                if hw_dirty {
                    w.publish_hw(&save_status, &latest_hw, &subs);
                }
                if push_live && subs.has_clients() {
                    subs.broadcast(DaemonEvent::Live(snapshot_live(&shared, &playing)));
                }
                if trim_mem {
                    trim_working_set();
                }
            }
        })
        .expect("worker thread");
}

fn sync_targets_with_default_output(shared: &Shared) {
    let Ok(default_id) = audio::default_output_id() else { return };
    let cfg = shared.config.read().unwrap();
    let mut live = shared.live.lock().unwrap();
    for (n, k) in cfg.knobs.iter().enumerate() {
        let hit = k
            .targets
            .iter()
            .position(|t| matches!(&t.kind, TargetKind::Output { id, .. } if *id == default_id));
        if let Some(i) = hit {
            live.current_target[n] = i;
        }
    }
}

struct HwWorker {
    device_connected: bool,
    device_checked: Option<Instant>,
    fw: Option<deck_core::firmware::FwInfo>,
    fw_checked: Option<bool>,
    /// Next firmware query after a failed open (macOS: Input Monitoring not granted yet).
    ///
    /// Prochaine interrogation du firmware après un échec d'ouverture (macOS : Surveillance de l'entrée pas encore autorisée).
    fw_retry_at: Option<Instant>,
    /// Lighting the deck has from us (`external`: only its press effect counts). None: send it all again.
    ///
    /// Éclairage que le deck a reçu de nous (`external` : seul son effet à l'appui compte). None : tout renvoyer.
    led_sent: Option<LedConfig>,
    /// Press effect waiting to be sent while another program drives the LEDs.
    ///
    /// Effet à l'appui en attente d'envoi pendant qu'un autre programme gère les LED.
    press_due: Option<PressPart>,
    led_orientation: Option<Orientation>,
    led_changed_at: Option<Instant>,
    led_save_at: Option<Instant>,
    led_status: Option<Result<(), String>>,
    device_log: Vec<String>,
    volumes_checked: Option<Instant>,
    outputs: Vec<audio::OutputDevice>,
    lists_error: Option<String>,
    fx_clock_at: Option<Instant>,
}

impl HwWorker {
    /// `led` and `orientation`: the settings at start-up, taken as what the deck already shows.
    ///
    /// `led` et `orientation` : les réglages au démarrage, considérés comme ce que le deck affiche déjà.
    fn new(led: LedConfig, orientation: Orientation) -> Self {
        Self {
            device_connected: false,
            device_checked: None,
            fw: None,
            fw_checked: None,
            fw_retry_at: None,
            led_sent: Some(led),
            press_due: None,
            led_orientation: Some(orientation),
            led_changed_at: None,
            led_save_at: None,
            led_status: None,
            device_log: Vec::new(),
            volumes_checked: None,
            outputs: Vec::new(),
            lists_error: None,
            fx_clock_at: None,
        }
    }

    /// Read the deck's effect clock every 5 s while a window is open (firmware ≥ 1.5), so the drawing
    /// shows the same animation phase as the keys.
    ///
    /// Lit l'horloge des effets du deck toutes les 5 s tant qu'une fenêtre est ouverte (firmware ≥ 1.5),
    /// pour que le dessin montre la même phase d'animation que les touches.
    fn fx_clock_when_due(&mut self, force: bool) -> Option<u32> {
        let fw = self.fw?;
        if !self.device_connected || (fw.major, fw.minor) < (1, 5) {
            return None;
        }
        if !force && self.fx_clock_at.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
            return None;
        }
        self.fx_clock_at = Some(Instant::now());
        deck_core::device::new_api()
            .and_then(|api| deck_core::firmware::Link::open(&api)?.effect_ticks())
            .ok()
            .flatten()
    }

    fn log(&mut self, msg: String) {
        self.device_log.push(msg);
        if self.device_log.len() > 24 {
            self.device_log.drain(0..self.device_log.len() - 24);
        }
    }

    fn publish_hw(&self, save_status: &Mutex<Option<String>>, latest_hw: &Mutex<HwSnap>, subs: &Subscribers) {
        let listener_error = latest_hw.lock().unwrap().listener_error.clone();
        let snap = HwSnap {
            device_connected: self.device_connected,
            fw: self.fw,
            led_status: self.led_status.clone(),
            device_log: self.device_log.clone(),
            save_error: save_status.lock().unwrap().clone(),
            listener_error,
        };
        *latest_hw.lock().unwrap() = snap.clone();
        subs.broadcast(DaemonEvent::Hw(snap));
    }

    fn check_device(&mut self, shared: &Shared, ui_open: bool) -> bool {
        let mut dirty = false;
        let changed = std::mem::take(&mut shared.live.lock().unwrap().device_changed);
        let period = Duration::from_secs(if ui_open { 4 } else { 60 });
        let due = self.device_checked.is_none_or(|t| t.elapsed() >= period);
        if changed || due {
            self.device_checked = Some(Instant::now());
            let conn = deck_core::device::new_api()
                .and_then(|mut api| deck_core::device::enumerate(&mut api))
                .map(|v| !v.is_empty())
                .unwrap_or(false);
            if conn != self.device_connected {
                self.device_connected = conn;
                dirty = true;
            }
        }
        if self.fw_retry_at.is_some_and(|t| Instant::now() >= t) {
            self.fw_checked = None;
        }
        if self.fw_checked != Some(self.device_connected) {
            self.fw_checked = Some(self.device_connected);
            let retrying = self.fw_retry_at.take().is_some();
            self.fw = None;
            dirty = true;
            if self.device_connected {
                let info = deck_core::device::new_api()
                    .and_then(|api| deck_core::firmware::Link::open(&api)?.info());
                match info {
                    Ok(Some(i)) => {
                        self.log(trf!(
                            "{} Firmware du deck v{}.{} détecté.",
                            "{} Deck firmware v{}.{} detected.",
                            icon::CHECK,
                            i.major,
                            i.minor
                        ));
                        self.fw = Some(i);
                        // Just plugged in: send all of Deck's lighting, unless another program drives the LEDs.
                        // Vient d'être branché : tout l'éclairage de Deck est à envoyer, sauf si un autre programme gère les LED.
                        self.led_sent = self.led_sent.take().filter(|l| l.external);
                        self.fx_clock_at = None;
                    }
                    Ok(None) => {}
                    // The deck could not be opened: try again in 5 s (logged once).
                    // Le deck n'a pas pu être ouvert : nouvel essai dans 5 s (journalisé une fois).
                    Err(e) => {
                        if !retrying {
                            self.log(trf!("{} Firmware : {e:#}", "{} Firmware: {e:#}", icon::NONE));
                        }
                        self.fw_retry_at = Some(Instant::now() + Duration::from_secs(5));
                    }
                }
            }
        }
        dirty
    }

    fn auto_apply_leds(&mut self, shared: &Shared) -> bool {
        let (led, orientation, mapping) = {
            let c = shared.config.read().unwrap();
            (c.led.clone(), c.ui.orientation, c.mapping.clone())
        };
        if led.external {
            // No more volume bar: close its link, or Deck would take itself for the other program.
            // Plus de barre de volume : on ferme son lien, sinon Deck se prendrait pour l'autre programme.
            *shared.volume_link.lock().unwrap() = None;
            let cleared = self.leave_leds(&led);
            if !self.press_is_due(&led) {
                return cleared;
            }
            let result = deck_core::device::new_api()
                .and_then(|api| deck_core::firmware::change_effect_under_live(&api, &led.fx.params()));
            self.fx_sent(result);
            self.led_sent = Some(led);
            return true;
        }
        if self.led_orientation != Some(orientation) {
            if self.led_orientation.is_some() && self.fw.is_some() {
                self.led_sent = None;
            }
            self.led_orientation = Some(orientation);
        }
        if self.led_sent.as_ref() == Some(&led) {
            self.led_changed_at = None;
            return false;
        }
        if !self.device_connected {
            self.led_changed_at = None;
            return false;
        }
        let since = *self.led_changed_at.get_or_insert_with(Instant::now);
        if since.elapsed() < Duration::from_millis(250) {
            return false;
        }
        self.apply_leds(&led, orientation, &mapping);
        self.led_sent = Some(led);
        self.led_changed_at = None;
        true
    }

    /// Another program drives the LEDs. The first time, `led_sent` is marked `external`, so Deck sends
    /// its whole lighting again once it takes them back, and a save still waiting (last change made
    /// within 2 s) is done at once, before the other program changes what the deck shows. Returns true
    /// when the status shown in the window changes.
    ///
    /// Un autre programme gère les LED. La première fois, `led_sent` est marqué `external`, pour que Deck
    /// renvoie tout son éclairage quand il reprend la main, et un enregistrement encore en attente
    /// (dernier réglage il y a moins de 2 s) est fait tout de suite, avant que l'autre programme ne change
    /// ce que le deck affiche. Renvoie `true` si l'état affiché dans la fenêtre change.
    fn leave_leds(&mut self, led: &LedConfig) -> bool {
        if self.led_sent.as_ref().is_some_and(|l| l.external) {
            return false;
        }
        let sent = self.led_sent.take().unwrap_or_else(|| led.clone());
        self.led_sent = Some(LedConfig { external: true, ..sent });
        self.press_due = None;
        self.led_changed_at = None;
        self.led_save_at = self.led_save_at.map(|_| Instant::now());
        self.led_status.take().is_some()
    }

    /// While another program drives the LEDs, the press effect is the only thing sent to the deck, once
    /// the user has stopped changing it for 250 ms. The original firmware has no separate press effect.
    ///
    /// Quand un autre programme gère les LED, seul l'effet à l'appui est envoyé au deck, une fois que
    /// l'utilisateur n'y touche plus depuis 250 ms. Le firmware d'origine n'a pas d'effet à l'appui à part.
    fn press_is_due(&mut self, led: &LedConfig) -> bool {
        let press = led.fx.press_part();
        let same = self.led_sent.as_ref().is_some_and(|l| l.fx.press_part() == press);
        if same || !self.device_connected || self.fw.is_none() {
            self.press_due = None;
            self.led_changed_at = None;
            return false;
        }
        if self.press_due != Some(press) {
            self.press_due = Some(press);
            self.led_changed_at = Some(Instant::now());
        }
        if self.led_changed_at.is_some_and(|t| t.elapsed() < Duration::from_millis(250)) {
            return false;
        }
        self.press_due = None;
        self.led_changed_at = None;
        true
    }

    /// Effects sent to the custom firmware: show the result, and have the deck save them in 2 s.
    ///
    /// Effets envoyés au firmware maison : on affiche le résultat, et le deck les enregistrera dans 2 s.
    fn fx_sent(&mut self, result: anyhow::Result<()>) {
        match result {
            Ok(()) => {
                self.led_status = Some(Ok(()));
                self.led_save_at = Some(Instant::now() + Duration::from_secs(2));
            }
            Err(e) => {
                self.log(trf!("{} Éclairage : {e:#}", "{} Lighting: {e:#}", icon::NONE));
                self.led_status = Some(Err(format!("{e:#}")));
            }
        }
    }

    fn apply_leds(&mut self, led: &LedConfig, orientation: Orientation, mapping: &[crate::config::MappingEntry]) {
        let led_index_of_key = |k: u8| -> Option<usize> {
            let codes = mapping.iter().filter(|e| e.control == Control::Key(k)).map(|e| e.signature);
            codes.filter_map(deck_core::mapping::key_of).next().map(usize::from)
        };
        if self.fw.is_some() {
            let fx = &led.fx;
            let to_leds = |src: &[Rgb]| {
                let mut out = vec![[0u8; 3]; deck_core::firmware::LED_COUNT];
                for k in 0..12u8 {
                    if let (Some(i), Some(c)) = (led_index_of_key(k), src.get(k as usize)) {
                        out[i] = *c;
                    }
                }
                out
            };
            let colors = to_leds(&fx.key_colors);
            let gradient = to_leds(&fx.gradient_colors(orientation));
            let result = (|| -> anyhow::Result<()> {
                let api = deck_core::device::new_api()?;
                let link = deck_core::firmware::Link::open(&api)?;
                for p in deck_core::firmware::cmd_gradient(&gradient) {
                    link.send(&p)?;
                }
                for p in deck_core::firmware::cmd_key_colors(&colors) {
                    link.send(&p)?;
                }
                link.send(&deck_core::firmware::cmd_effect(&fx.params()))?;
                Ok(())
            })();
            self.fx_sent(result);
            return;
        }
        let result = (|| -> anyhow::Result<()> {
            let api = deck_core::device::new_api()?;
            let packets = deck_core::protocol::set_led(0, led.mode.proto(), led.color.proto())?;
            deck_core::device::write_packets(&api, &packets, deck_core::device::WriteMode::Auto)?;
            Ok(())
        })();
        match result {
            Ok(()) => self.led_status = Some(Ok(())),
            Err(e) => {
                self.log(trf!("{} Éclairage : {e:#}", "{} Lighting: {e:#}", icon::NONE));
                self.led_status = Some(Err(format!("{e:#}")));
            }
        }
    }

    fn save_leds_when_due(&mut self) -> bool {
        if self.led_save_at.is_some_and(|t| Instant::now() >= t) {
            self.led_save_at = None;
            let r = deck_core::device::new_api()
                .and_then(|api| deck_core::firmware::Link::open(&api)?.send(&deck_core::firmware::cmd_save()));
            if let Err(e) = r {
                self.log(trf!(
                    "{} Enregistrement de l'éclairage : {e:#}",
                    "{} Saving the lighting: {e:#}",
                    icon::NONE
                ));
                return true;
            }
        }
        false
    }

    fn program_deck(&mut self) -> bool {
        let result = (|| -> anyhow::Result<deck_core::device::WriteLog> {
            let api = deck_core::device::new_api()?;
            let packets = if self.fw.is_some() {
                deck_core::mapping::debug_program_at_once(0)?
            } else {
                deck_core::mapping::debug_program(0)?.into_iter().flat_map(|(_, p)| p).collect()
            };
            deck_core::device::write_packets(&api, &packets, deck_core::device::WriteMode::Auto)
        })();
        match result {
            Ok(log) => {
                self.log(trf!(
                    "{} Codes écrits dans le deck ({} paquets).",
                    "{} Codes written to the deck ({} packets).",
                    icon::CHECK,
                    log.lines.len()
                ));
                true
            }
            Err(e) => {
                self.log(format!("{} {e:#}", icon::NONE));
                false
            }
        }
    }

    fn reboot_deck_to_update(&mut self) {
        let r = deck_core::device::new_api().and_then(|api| {
            deck_core::firmware::Link::open(&api)?.send(&deck_core::firmware::cmd_reboot_to_update())
        });
        match r {
            Ok(()) => self.log(
                trf!(
                    "{} Deck redémarré en mode mise à jour (UBOOT).",
                    "{} Deck restarted in update mode (UBOOT).",
                    icon::CHECK
                ),
            ),
            Err(e) => self.log(trf!(
                "{} Mode mise à jour : {e:#}",
                "{} Update mode: {e:#}",
                icon::NONE
            )),
        }
    }

    fn refresh_volumes(&mut self, shared: &Shared) -> AudioSnap {
        self.volumes_checked = Some(Instant::now());
        let knobs = shared.config.read().unwrap().knobs.clone();
        let (current, mut current_app) = {
            let live = shared.live.lock().unwrap();
            (live.current_target, live.current_app.clone())
        };
        // Single COM pass for all running apps and their volume states / Un seul passage COM pour toutes les applications actives et leur volume.
        let (running_apps, app_states) = audio::apps_with_volumes(me_exe()).unwrap_or_default();
        let mut knob_level: [Option<VolumeState>; 2] = [None, None];
        for (n, k) in knobs.iter().enumerate().take(2) {
            knob_level[n] = match k.mode() {
                KnobMode::Apps => {
                    let keep = current_app[n]
                        .as_ref()
                        .filter(|exe| running_apps.iter().any(|a| &a.exe == *exe))
                        .cloned();
                    current_app[n] = keep.or_else(|| running_apps.first().map(|a| a.exe.clone()));
                    current_app[n]
                        .as_ref()
                        .and_then(|exe| app_states.iter().find(|(x, _)| x == exe).map(|(_, s)| *s))
                }
                KnobMode::Outputs => {
                    if k.targets.is_empty() {
                        None
                    } else {
                        let kind = &k.targets[current[n] % k.targets.len()].kind;
                        audio::get_volume(kind).ok().flatten()
                    }
                }
            };
        }
        {
            let mut live = shared.live.lock().unwrap();
            live.current_app = current_app.clone();
            live.knob_level = knob_level;
        }
        let app_levels = app_states.into_iter().map(|(exe, s)| (exe, s.level)).collect();
        AudioSnap {
            outputs: self.outputs.clone(),
            running_apps,
            app_levels,
            knob_level,
            current_app,
            lists_error: self.lists_error.clone(),
        }
    }
}

fn spawn_saver(status: Arc<Mutex<Option<String>>>, worker_tx: Sender<WorkerMsg>) -> Sender<Config> {
    let (tx, rx) = crossbeam_channel::unbounded::<Config>();
    let _ = std::thread::Builder::new().name("deck-save".into()).spawn(move || {
        while let Ok(mut latest) = rx.recv() {
            while let Ok(newer) = rx.recv_timeout(Duration::from_millis(400)) {
                latest = newer;
            }
            let err = latest.save().err().map(|e| format!("{e:#}"));
            let mut st = status.lock().unwrap();
            if *st != err {
                *st = err;
                let _ = worker_tx.send(WorkerMsg::ConfigChanged);
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn shared(cfg: Config) -> Shared {
        Shared {
            calibrating: Default::default(),
            config: std::sync::RwLock::new(cfg),
            live: Default::default(),
            capture: Default::default(),
            volume_link: Default::default(),
        }
    }

    /// No deck is opened here: with the option on the worker stops before any write, and once it is
    /// off it first waits 250 ms.
    ///
    /// Aucun deck n'est ouvert ici : option activée, le worker s'arrête avant toute écriture ; désactivée,
    /// il attend d'abord 250 ms.
    #[test]
    fn leds_left_to_another_program_are_never_written() {
        let mut cfg = Config::default();
        cfg.led.external = true;
        let shared = shared(cfg);
        let mut w = HwWorker::new(LedConfig::default(), Orientation::default());
        w.device_connected = true;
        w.led_status = Some(Ok(()));
        w.led_changed_at = Some(Instant::now());
        assert!(w.auto_apply_leds(&shared), "the window drops its \"applied\" status");
        assert!(w.led_status.is_none() && w.led_changed_at.is_none());
        // Even for a deck just plugged in or turned around / Même pour un deck qu'on vient de brancher ou de tourner.
        w.led_sent = None;
        shared.config.write().unwrap().ui.orientation = Orientation::PaysageGauche;
        assert!(!w.auto_apply_leds(&shared));
        assert!(w.led_changed_at.is_none() && w.led_save_at.is_none(), "nothing is waiting to be written");
        // Taken back: Deck's lighting is due again, though it has not changed.
        // Main reprise : l'éclairage de Deck est à renvoyer, bien qu'il n'ait pas changé.
        shared.config.write().unwrap().led.external = false;
        assert!(!w.auto_apply_leds(&shared));
        assert!(w.led_changed_at.is_some());
    }

    /// The deck draws the press effect over whatever the LEDs show, so it stays set in Deck.
    ///
    /// Le deck dessine l'effet à l'appui par-dessus ce qu'affichent les LED : il reste réglé dans Deck.
    #[test]
    fn press_effect_stays_with_deck_when_the_leds_are_left() {
        use crate::config::{FxEffect, FxPress};
        let mut led = LedConfig { external: true, ..LedConfig::default() };
        let mut w = HwWorker::new(led.clone(), Orientation::default());
        w.device_connected = true;
        w.fw = Some(deck_core::firmware::FwInfo { major: 1, minor: 5, effect: 0, speed: 1, brightness: 1, rgb: [0; 3], layer: 0, leds: 16 });
        let wait = |w: &mut HwWorker| w.led_changed_at = w.led_changed_at.map(|t| t - Duration::from_millis(300));
        // At start-up, or when only the background changes, there is nothing to send.
        // Au démarrage, ou quand seul le fond change, il n'y a rien à envoyer.
        led.fx.effect = FxEffect::Fire;
        led.fx.brightness = 10;
        assert!(!w.leave_leds(&led) && !w.press_is_due(&led));
        assert!(w.led_changed_at.is_none());
        // A new press effect is sent once, when the user has stopped changing it.
        // Un nouvel effet à l'appui part une seule fois, quand l'utilisateur n'y touche plus.
        led.fx.press = FxPress::Flash;
        assert!(!w.press_is_due(&led));
        wait(&mut w);
        led.fx.press_tenths += 1;
        assert!(!w.press_is_due(&led), "still being changed");
        wait(&mut w);
        assert!(w.press_is_due(&led));
        w.led_sent = Some(led.clone());
        assert!(!w.press_is_due(&led) && w.led_changed_at.is_none());
        // Changed while unplugged: sent when the deck is back / Changé deck débranché : envoyé à son retour.
        led.fx.press = FxPress::Cross;
        w.device_connected = false;
        assert!(!w.press_is_due(&led) && w.led_changed_at.is_none());
        w.device_connected = true;
        assert!(!w.press_is_due(&led) && w.led_changed_at.is_some());
        // The original firmware has none / Le firmware d'origine n'en a pas.
        w.fw = None;
        assert!(!w.press_is_due(&led) && w.led_changed_at.is_none());
        // Just turned on: a save still waiting is done at once, and only then.
        // Tout juste activée : un enregistrement en attente est fait tout de suite, et seulement là.
        let later = Instant::now() + Duration::from_secs(2);
        w.led_sent = Some(LedConfig::default());
        w.led_save_at = Some(later);
        w.leave_leds(&led);
        assert!(w.led_save_at.is_some_and(|t| t < later));
        w.led_save_at = Some(later);
        w.leave_leds(&led);
        assert_eq!(w.led_save_at, Some(later));
    }
}
