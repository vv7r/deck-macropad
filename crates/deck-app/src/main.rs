//! Deck controller: keys play sounds or send shortcuts, knobs drive per-app / per-output volume
//! with an on-screen overlay. Cross-platform (Windows, Linux, macOS).
//!
//! Architecture:
//! - `Deck` / `Deck --tray` runs the lightweight background daemon (~3–8 MB RAM, no OpenGL).
//! - `Deck --ui` runs the settings window on demand and exits completely when closed, releasing
//!   100 % of GPU, font, and GUI memory.
//!
//! Contrôleur Deck : les touches jouent des sons ou envoient des raccourcis, les potentiomètres
//! pilotent le volume par application ou par sortie avec un bandeau à l'écran. Multiplateforme
//! (Windows, Linux, macOS).
//!
//! Architecture :
//! - `Deck` / `Deck --tray` exécute le démon léger en arrière-plan (~3–8 Mo de RAM, sans OpenGL).
//! - `Deck --ui` lance la fenêtre de réglages à la demande et se termine complètement à la
//!   fermeture, libérant 100 % de la mémoire GPU, polices et interface.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[macro_use]
mod i18n;
mod app;
mod audio;
mod autostart;
mod config;
mod daemon;
mod engine;
mod ipc;
mod launch;
#[cfg(target_os = "macos")]
mod mac_audio;
mod overlay;
mod shortcut;
mod sound;
mod tray;
mod ui;

/// Append a line to `<config_dir>/crash.log`.
///
/// Ajoute une ligne dans `<config_dir>/crash.log`.
fn crash_log(msg: &str) {
    use std::io::Write;
    let path = config::Config::path().with_file_name("crash.log");
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "[{secs}] Deck {} : {msg}", env!("CARGO_PKG_VERSION"));
    }
}

struct InstanceLock {
    #[cfg(windows)]
    _handle: windows::Win32::Foundation::HANDLE,
    #[cfg(unix)]
    _file: std::fs::File,
}

fn try_lock_instance(name: &str) -> Option<InstanceLock> {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
        use windows::Win32::System::Threading::CreateMutexW;
        let full = format!("Local\\{name}");
        let wide: Vec<u16> = full.encode_utf16().chain(std::iter::once(0)).collect();
        let h = CreateMutexW(None, false, windows::core::PCWSTR(wide.as_ptr())).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return None;
        }
        Some(InstanceLock { _handle: h })
    }
    #[cfg(unix)]
    {
        use std::os::unix::io::AsRawFd;
        let uid = unsafe { libc::geteuid() };
        let path = format!("/tmp/{name}-{uid}.lock");
        let file = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(path).ok()?;
        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if rc == 0 {
            Some(InstanceLock { _file: file })
        } else {
            None
        }
    }
}

fn main() -> eframe::Result {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        crash_log(&format!("panic dans le thread '{thread}' : {info}"));
        default_hook(info);
    }));

    #[cfg(not(windows))]
    {
        let args: Vec<String> = std::env::args().collect();
        if let Some(pos) = args.iter().position(|a| a == "--osd") {
            if let Some(hex) = args.get(pos + 1) {
                return overlay::run_osd_process(hex);
            }
            return Ok(());
        }
    }

    let is_ui = std::env::args().any(|a| a == "--ui");
    if is_ui {
        return run_ui();
    }

    let start_hidden = std::env::args().any(|a| a == "--tray");
    let Some(_guard) = try_lock_instance("DeckControllerSingleInstance") else {
        if !start_hidden {
            ipc::notify_open_ui();
        }
        return Ok(());
    };

    if let Err(e) = daemon::run(start_hidden) {
        crash_log(&format!("arrêt du démon : {e:#}"));
    }
    Ok(())
}

fn run_ui() -> eframe::Result {
    let Some(_ui_guard) = try_lock_instance("DeckControllerSingleUi") else {
        return Ok(());
    };
    let icon = eframe::egui::IconData { rgba: tray::ICON_64.to_vec(), width: 64, height: 64 };
    // Without the system's bar, its height goes to the interface: same size on screen.
    // Sans la barre du système, sa hauteur revient à l'interface : même taille à l'écran.
    let height = if ui::titlebar::OURS { 890.0 } else { 860.0 };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Deck")
            .with_inner_size([1160.0, height])
            .with_min_inner_size([760.0, 560.0])
            .with_decorations(!ui::titlebar::OURS)
            .with_icon(icon),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let result = eframe::run_native(
        "deck",
        options,
        Box::new(|cc| Ok(Box::new(app::DeckApp::new(cc)))),
    );
    if let Err(e) = &result {
        crash_log(&format!("arrêt de la fenêtre : {e}"));
    }
    result
}
