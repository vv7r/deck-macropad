//! Lightweight local Named Pipe IPC between the background tray daemon (`Deck.exe`)
//! and the on-demand settings window (`Deck.exe --ui`).
//!
//! IPC local léger (tubes nommés / sockets Unix) entre le démon en zone de notification (`Deck.exe`)
//! et la fenêtre de réglages à la demande (`Deck.exe --ui`).

use std::io::{self, Read, Write};
use std::path::PathBuf;

use deck_core::firmware::FwInfo;
use deck_core::mapping::Signature;
use deck_core::model::{Control, KnobAction};
#[cfg(windows)]
use windows::core::w;
#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE};
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FlushFileBuffers, ReadFile, WriteFile, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
    FILE_SHARE_NONE, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
};
#[cfg(windows)]
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, WaitNamedPipeW, PIPE_READMODE_BYTE,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};

use crate::audio::{AppSession, OutputDevice, VolumeState};
use crate::config::{Anchor, OverlayConfig, Rgb};
use crate::overlay::OverlayContent;
use crate::shortcut::Shortcut;

#[cfg(windows)]
const PIPE_NAME: windows::core::PCWSTR = w!(r"\\.\pipe\DeckControllerIpc_v1");

pub const ROLE_PING_OPEN: u8 = 1;
pub const ROLE_UI_CMD: u8 = 2;
pub const ROLE_UI_EVT: u8 = 3;

/// Commands sent by `--ui` to the background daemon.
///
/// Commandes envoyées par `--ui` au démon d'arrière-plan.
#[derive(Debug, Clone, PartialEq)]
pub enum UiCmd {
    UpdateConfig(String),
    PlaySound {
        key: u8,
        path: PathBuf,
        volume: f32,
        restart: bool,
        looping: bool,
        stop_others: bool,
        output_id: Option<String>,
    },
    StopSounds,
    ShowOverlay {
        content: OverlayContent,
        cfg: OverlayConfig,
    },
    SetCalibrating(bool),
    SetCapture(bool),
    SelectKnobApp {
        knob: u8,
        exe: String,
    },
    SelectKnobOutput {
        knob: u8,
        target: usize,
        switch_default_id: Option<String>,
    },
    RefreshLists,
    ProgramDeck,
    RebootDeckToUpdate,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LiveSnap {
    pub held: Vec<Control>,
    pub last_hit_ms: Vec<(Control, u32)>,
    pub current_target: [usize; 2],
    pub current_app: [Option<String>; 2],
    pub knob_level: [Option<VolumeState>; 2],
    pub playing: Vec<u8>,
    pub last_unknown: Option<(Signature, u32)>,
    pub former_codes: bool,
    pub errors: Vec<(u32, String)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AudioSnap {
    pub outputs: Vec<OutputDevice>,
    pub running_apps: Vec<AppSession>,
    pub app_levels: Vec<(String, f32)>,
    pub knob_level: [Option<VolumeState>; 2],
    pub current_app: [Option<String>; 2],
    pub lists_error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct HwSnap {
    pub device_connected: bool,
    pub fw: Option<FwInfo>,
    pub led_status: Option<Result<(), String>>,
    pub device_log: Vec<String>,
    pub save_error: Option<String>,
    pub listener_error: Option<String>,
}

/// Events pushed by the daemon to `--ui`.
///
/// Événements poussés par le démon vers `--ui`.
#[derive(Debug, Clone, PartialEq)]
pub enum DaemonEvent {
    Welcome {
        config_toml: String,
        live: LiveSnap,
        audio: AudioSnap,
        hw: HwSnap,
    },
    Live(LiveSnap),
    ProfileSwitched(usize),
    Audio(AudioSnap),
    Hw(HwSnap),
    CalibSigs(Vec<Signature>),
    CaptureResult(Shortcut),
    ProgramDone(bool),
    Focus,
    Quit,
    /// The deck's effect clock (20 ms ticks), read just before sending / Horloge des effets du deck (pas de 20 ms), lue juste avant l'envoi.
    FxClock(u32),
}

// ---------------------------------------------------------------------------------------------
// Transport: Named Pipes on Windows, Unix Domain Sockets on Linux & macOS
// Transport : tubes nommés sous Windows, sockets de domaine Unix sous Linux et macOS

#[cfg(windows)]
pub struct Pipe {
    handle: HANDLE,
    server: bool,
}

#[cfg(windows)]
unsafe impl Send for Pipe {}

#[cfg(windows)]
impl Drop for Pipe {
    fn drop(&mut self) {
        unsafe {
            if self.server {
                let _ = FlushFileBuffers(self.handle);
                let _ = DisconnectNamedPipe(self.handle);
            }
            let _ = CloseHandle(self.handle);
        }
    }
}

#[cfg(windows)]
impl Read for Pipe {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut n = 0u32;
        let res = unsafe { ReadFile(self.handle, Some(buf), Some(&mut n), None) };
        match res {
            Ok(()) => Ok(n as usize),
            Err(e) => Err(io::Error::from_raw_os_error(e.code().0)),
        }
    }
}

#[cfg(windows)]
impl Write for Pipe {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut n = 0u32;
        let res = unsafe { WriteFile(self.handle, Some(buf), Some(&mut n), None) };
        match res {
            Ok(()) => Ok(n as usize),
            Err(e) => Err(io::Error::from_raw_os_error(e.code().0)),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(windows)]
pub fn accept() -> io::Result<(Pipe, u8)> {
    unsafe {
        let h = CreateNamedPipeW(
            PIPE_NAME,
            PIPE_ACCESS_DUPLEX,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
            PIPE_UNLIMITED_INSTANCES,
            65536,
            65536,
            0,
            None,
        );
        if h == INVALID_HANDLE_VALUE || h.is_invalid() {
            return Err(io::Error::last_os_error());
        }
        let mut pipe = Pipe { handle: h, server: true };
        if let Err(e) = ConnectNamedPipe(h, None) {
            if GetLastError() != ERROR_PIPE_CONNECTED {
                return Err(io::Error::from_raw_os_error(e.code().0));
            }
        }
        let mut role = [0u8; 1];
        pipe.read_exact(&mut role)?;
        Ok((pipe, role[0]))
    }
}

#[cfg(windows)]
pub fn connect(role: u8) -> io::Result<Pipe> {
    for _ in 0..25 {
        unsafe {
            let h = CreateFileW(
                PIPE_NAME,
                (FILE_GENERIC_READ | FILE_GENERIC_WRITE).0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                Default::default(),
                None,
            );
            match h {
                Ok(handle) if handle != INVALID_HANDLE_VALUE && !handle.is_invalid() => {
                    let mut pipe = Pipe { handle, server: false };
                    pipe.write_all(&[role])?;
                    return Ok(pipe);
                }
                _ => {
                    if GetLastError() == ERROR_PIPE_BUSY {
                        let _ = WaitNamedPipeW(PIPE_NAME, 100);
                    } else {
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                }
            }
        }
    }
    Err(io::Error::new(io::ErrorKind::NotConnected, "daemon pipe unreachable"))
}

#[cfg(unix)]
pub type Pipe = std::os::unix::net::UnixStream;

#[cfg(unix)]
fn sock_path() -> PathBuf {
    if let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR") {
        return PathBuf::from(rt).join("deck-controller-v1.sock");
    }
    let uid = unsafe { libc::geteuid() };
    PathBuf::from(format!("/tmp/deck-controller-v1-{uid}.sock"))
}

#[cfg(unix)]
pub fn accept() -> io::Result<(Pipe, u8)> {
    use std::os::unix::net::UnixListener;
    use std::sync::{Mutex, OnceLock};

    static LISTENER: OnceLock<Mutex<Option<UnixListener>>> = OnceLock::new();
    let cell = LISTENER.get_or_init(|| Mutex::new(None));
    let mut guard = cell.lock().unwrap();
    if guard.is_none() {
        let p = sock_path();
        let _ = std::fs::remove_file(&p);
        let l = UnixListener::bind(&p)?;
        *guard = Some(l);
    }
    let listener = guard.as_ref().unwrap().try_clone()?;
    drop(guard);
    let (mut stream, _) = listener.accept()?;
    let mut role = [0u8; 1];
    stream.read_exact(&mut role)?;
    Ok((stream, role[0]))
}

#[cfg(unix)]
pub fn connect(role: u8) -> io::Result<Pipe> {
    let p = sock_path();
    for _ in 0..25 {
        if let Ok(mut s) = std::os::unix::net::UnixStream::connect(&p) {
            s.write_all(&[role])?;
            return Ok(s);
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    Err(io::Error::new(io::ErrorKind::NotConnected, "daemon socket unreachable"))
}

/// Tell an already-running daemon to open or focus its settings window.
///
/// Demande à un démon déjà actif d'ouvrir ou de mettre au premier plan sa fenêtre de réglages.
pub fn notify_open_ui() {
    let _ = connect(ROLE_PING_OPEN);
}

pub fn send_frame<T: Wire>(w: &mut impl Write, msg: &T) -> io::Result<()> {
    let mut payload = Vec::with_capacity(128);
    msg.enc(&mut payload);
    let len = payload.len() as u32;
    w.write_all(&len.to_le_bytes())?;
    w.write_all(&payload)?;
    Ok(())
}

pub fn recv_frame<T: Wire>(r: &mut impl Read) -> io::Result<T> {
    let mut len_buf = [0u8; 4];
    r.read_exact(&mut len_buf)?;
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > 16 * 1024 * 1024 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "IPC frame too large"));
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)?;
    let mut cur = &buf[..];
    T::dec(&mut cur).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "bad IPC frame"))
}

// ---------------------------------------------------------------------------------------------
// Compact binary wire encoding (zero external dependencies, nanosecond overhead)
// Encodage binaire compact sur le fil (aucune dépendance externe, surcoût de quelques nanosecondes)

pub trait Wire: Sized {
    fn enc(&self, b: &mut Vec<u8>);
    fn dec(s: &mut &[u8]) -> Option<Self>;
}

impl Wire for u8 {
    fn enc(&self, b: &mut Vec<u8>) {
        b.push(*self);
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        let (&v, rest) = s.split_first()?;
        *s = rest;
        Some(v)
    }
}

impl Wire for i8 {
    fn enc(&self, b: &mut Vec<u8>) {
        b.push(*self as u8);
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        u8::dec(s).map(|v| v as i8)
    }
}

impl Wire for bool {
    fn enc(&self, b: &mut Vec<u8>) {
        b.push(u8::from(*self));
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        u8::dec(s).map(|v| v != 0)
    }
}

impl Wire for u16 {
    fn enc(&self, b: &mut Vec<u8>) {
        b.extend_from_slice(&self.to_le_bytes());
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        if s.len() < 2 {
            return None;
        }
        let (head, rest) = s.split_at(2);
        *s = rest;
        Some(u16::from_le_bytes([head[0], head[1]]))
    }
}

impl Wire for u32 {
    fn enc(&self, b: &mut Vec<u8>) {
        b.extend_from_slice(&self.to_le_bytes());
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        if s.len() < 4 {
            return None;
        }
        let (head, rest) = s.split_at(4);
        *s = rest;
        Some(u32::from_le_bytes([head[0], head[1], head[2], head[3]]))
    }
}

impl Wire for i32 {
    fn enc(&self, b: &mut Vec<u8>) {
        b.extend_from_slice(&self.to_le_bytes());
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        u32::dec(s).map(|v| v as i32)
    }
}

impl Wire for usize {
    fn enc(&self, b: &mut Vec<u8>) {
        (*self as u32).enc(b);
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        u32::dec(s).map(|v| v as usize)
    }
}

impl Wire for f32 {
    fn enc(&self, b: &mut Vec<u8>) {
        self.to_bits().enc(b);
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        u32::dec(s).map(f32::from_bits)
    }
}

impl<T: Wire, const N: usize> Wire for [T; N] {
    fn enc(&self, b: &mut Vec<u8>) {
        for item in self {
            item.enc(b);
        }
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        let mut v = Vec::with_capacity(N);
        for _ in 0..N {
            v.push(T::dec(s)?);
        }
        v.try_into().ok()
    }
}

impl<T: Wire> Wire for Option<T> {
    fn enc(&self, b: &mut Vec<u8>) {
        match self {
            None => 0u8.enc(b),
            Some(v) => {
                1u8.enc(b);
                v.enc(b);
            }
        }
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        match u8::dec(s)? {
            0 => Some(None),
            1 => Some(Some(T::dec(s)?)),
            _ => None,
        }
    }
}

impl<T: Wire, E: Wire> Wire for Result<T, E> {
    fn enc(&self, b: &mut Vec<u8>) {
        match self {
            Ok(v) => {
                0u8.enc(b);
                v.enc(b);
            }
            Err(e) => {
                1u8.enc(b);
                e.enc(b);
            }
        }
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        match u8::dec(s)? {
            0 => Some(Ok(T::dec(s)?)),
            1 => Some(Err(E::dec(s)?)),
            _ => None,
        }
    }
}

impl Wire for () {
    fn enc(&self, _b: &mut Vec<u8>) {}
    fn dec(_s: &mut &[u8]) -> Option<Self> {
        Some(())
    }
}

impl<A: Wire, B: Wire> Wire for (A, B) {
    fn enc(&self, b: &mut Vec<u8>) {
        self.0.enc(b);
        self.1.enc(b);
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        Some((A::dec(s)?, B::dec(s)?))
    }
}

impl<T: Wire> Wire for Vec<T> {
    fn enc(&self, b: &mut Vec<u8>) {
        (self.len() as u32).enc(b);
        for item in self {
            item.enc(b);
        }
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        let len = u32::dec(s)? as usize;
        let mut out = Vec::with_capacity(len.min(1024));
        for _ in 0..len {
            out.push(T::dec(s)?);
        }
        Some(out)
    }
}

impl Wire for String {
    fn enc(&self, b: &mut Vec<u8>) {
        (self.len() as u32).enc(b);
        b.extend_from_slice(self.as_bytes());
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        let len = u32::dec(s)? as usize;
        if s.len() < len {
            return None;
        }
        let (bytes, rest) = s.split_at(len);
        *s = rest;
        std::str::from_utf8(bytes).ok().map(str::to_owned)
    }
}

impl Wire for PathBuf {
    fn enc(&self, b: &mut Vec<u8>) {
        self.to_string_lossy().as_ref().to_owned().enc(b);
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        String::dec(s).map(PathBuf::from)
    }
}

impl Wire for Control {
    fn enc(&self, b: &mut Vec<u8>) {
        match *self {
            Control::Key(k) => {
                0u8.enc(b);
                k.enc(b);
            }
            Control::Knob(n, a) => {
                1u8.enc(b);
                n.enc(b);
                let code: u8 = match a {
                    KnobAction::Ccw => 0,
                    KnobAction::Cw => 1,
                    KnobAction::Press => 2,
                };
                code.enc(b);
            }
        }
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        match u8::dec(s)? {
            0 => Some(Control::Key(u8::dec(s)?)),
            1 => {
                let n = u8::dec(s)?;
                let a = match u8::dec(s)? {
                    0 => KnobAction::Ccw,
                    1 => KnobAction::Cw,
                    2 => KnobAction::Press,
                    _ => return None,
                };
                Some(Control::Knob(n, a))
            }
            _ => None,
        }
    }
}

impl Wire for Signature {
    fn enc(&self, b: &mut Vec<u8>) {
        match *self {
            Signature::Key { mods, vk } => {
                0u8.enc(b);
                mods.enc(b);
                vk.enc(b);
            }
            Signature::Consumer(u) => {
                1u8.enc(b);
                u.enc(b);
            }
            Signature::MouseButton(m) => {
                2u8.enc(b);
                m.enc(b);
            }
            Signature::Wheel { horizontal, dir } => {
                3u8.enc(b);
                horizontal.enc(b);
                dir.enc(b);
            }
        }
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        match u8::dec(s)? {
            0 => Some(Signature::Key { mods: u8::dec(s)?, vk: u16::dec(s)? }),
            1 => Some(Signature::Consumer(u16::dec(s)?)),
            2 => Some(Signature::MouseButton(u16::dec(s)?)),
            3 => Some(Signature::Wheel { horizontal: bool::dec(s)?, dir: i8::dec(s)? }),
            _ => None,
        }
    }
}

impl Wire for Shortcut {
    fn enc(&self, b: &mut Vec<u8>) {
        self.mods.enc(b);
        self.vk.enc(b);
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        Some(Shortcut { mods: u8::dec(s)?, vk: u16::dec(s)? })
    }
}

impl Wire for VolumeState {
    fn enc(&self, b: &mut Vec<u8>) {
        self.level.enc(b);
        self.muted.enc(b);
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        Some(VolumeState { level: f32::dec(s)?, muted: bool::dec(s)? })
    }
}

impl Wire for OutputDevice {
    fn enc(&self, b: &mut Vec<u8>) {
        self.id.enc(b);
        self.name.enc(b);
        self.is_default.enc(b);
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        Some(OutputDevice { id: String::dec(s)?, name: String::dec(s)?, is_default: bool::dec(s)? })
    }
}

impl Wire for AppSession {
    fn enc(&self, b: &mut Vec<u8>) {
        self.exe.enc(b);
        self.name.enc(b);
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        Some(AppSession { exe: String::dec(s)?, name: String::dec(s)? })
    }
}

impl Wire for FwInfo {
    fn enc(&self, b: &mut Vec<u8>) {
        self.major.enc(b);
        self.minor.enc(b);
        self.effect.enc(b);
        self.speed.enc(b);
        self.brightness.enc(b);
        self.rgb.enc(b);
        self.layer.enc(b);
        self.leds.enc(b);
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        Some(FwInfo {
            major: u8::dec(s)?,
            minor: u8::dec(s)?,
            effect: u8::dec(s)?,
            speed: u8::dec(s)?,
            brightness: u8::dec(s)?,
            rgb: <[u8; 3]>::dec(s)?,
            layer: u8::dec(s)?,
            leds: u8::dec(s)?,
        })
    }
}

impl Wire for OverlayContent {
    fn enc(&self, b: &mut Vec<u8>) {
        self.title.enc(b);
        self.subtitle.enc(b);
        self.level.enc(b);
        self.muted.enc(b);
        self.color.enc(b);
        self.dots.enc(b);
        self.active_dot.enc(b);
        self.info.enc(b);
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        Some(OverlayContent {
            title: String::dec(s)?,
            subtitle: String::dec(s)?,
            level: Option::<f32>::dec(s)?,
            muted: bool::dec(s)?,
            color: Rgb::dec(s)?,
            dots: Vec::<Rgb>::dec(s)?,
            active_dot: usize::dec(s)?,
            info: bool::dec(s)?,
        })
    }
}

impl Wire for Anchor {
    fn enc(&self, b: &mut Vec<u8>) {
        let i = Anchor::ALL.iter().position(|x| x == self).unwrap_or(5) as u8;
        i.enc(b);
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        Anchor::ALL.get(u8::dec(s)? as usize).copied()
    }
}

impl Wire for OverlayConfig {
    fn enc(&self, b: &mut Vec<u8>) {
        self.enabled.enc(b);
        self.anchor.enc(b);
        self.margin_x.enc(b);
        self.margin_y.enc(b);
        self.opacity.enc(b);
        self.duration_ms.enc(b);
        self.scale.enc(b);
        self.follow_active_screen.enc(b);
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        Some(OverlayConfig {
            enabled: bool::dec(s)?,
            anchor: Anchor::dec(s)?,
            margin_x: i32::dec(s)?,
            margin_y: i32::dec(s)?,
            opacity: f32::dec(s)?,
            duration_ms: u32::dec(s)?,
            scale: f32::dec(s)?,
            follow_active_screen: bool::dec(s)?,
        })
    }
}

impl Wire for LiveSnap {
    fn enc(&self, b: &mut Vec<u8>) {
        self.held.enc(b);
        self.last_hit_ms.enc(b);
        self.current_target.enc(b);
        self.current_app.enc(b);
        self.knob_level.enc(b);
        self.playing.enc(b);
        self.last_unknown.enc(b);
        self.former_codes.enc(b);
        self.errors.enc(b);
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        Some(LiveSnap {
            held: Vec::dec(s)?,
            last_hit_ms: Vec::dec(s)?,
            current_target: <[usize; 2]>::dec(s)?,
            current_app: <[Option<String>; 2]>::dec(s)?,
            knob_level: <[Option<VolumeState>; 2]>::dec(s)?,
            playing: Vec::dec(s)?,
            last_unknown: Option::dec(s)?,
            former_codes: bool::dec(s)?,
            errors: Vec::dec(s)?,
        })
    }
}

impl Wire for AudioSnap {
    fn enc(&self, b: &mut Vec<u8>) {
        self.outputs.enc(b);
        self.running_apps.enc(b);
        self.app_levels.enc(b);
        self.knob_level.enc(b);
        self.current_app.enc(b);
        self.lists_error.enc(b);
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        Some(AudioSnap {
            outputs: Vec::dec(s)?,
            running_apps: Vec::dec(s)?,
            app_levels: Vec::dec(s)?,
            knob_level: <[Option<VolumeState>; 2]>::dec(s)?,
            current_app: <[Option<String>; 2]>::dec(s)?,
            lists_error: Option::dec(s)?,
        })
    }
}

impl Wire for HwSnap {
    fn enc(&self, b: &mut Vec<u8>) {
        self.device_connected.enc(b);
        self.fw.enc(b);
        self.led_status.enc(b);
        self.device_log.enc(b);
        self.save_error.enc(b);
        self.listener_error.enc(b);
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        Some(HwSnap {
            device_connected: bool::dec(s)?,
            fw: Option::dec(s)?,
            led_status: Option::dec(s)?,
            device_log: Vec::dec(s)?,
            save_error: Option::dec(s)?,
            listener_error: Option::dec(s)?,
        })
    }
}

impl Wire for UiCmd {
    fn enc(&self, b: &mut Vec<u8>) {
        match self {
            UiCmd::UpdateConfig(s) => {
                0u8.enc(b);
                s.enc(b);
            }
            UiCmd::PlaySound { key, path, volume, restart, looping, stop_others, output_id } => {
                1u8.enc(b);
                key.enc(b);
                path.enc(b);
                volume.enc(b);
                restart.enc(b);
                looping.enc(b);
                stop_others.enc(b);
                output_id.enc(b);
            }
            UiCmd::StopSounds => 2u8.enc(b),
            UiCmd::ShowOverlay { content, cfg } => {
                3u8.enc(b);
                content.enc(b);
                cfg.enc(b);
            }
            UiCmd::SetCalibrating(v) => {
                4u8.enc(b);
                v.enc(b);
            }
            UiCmd::SetCapture(v) => {
                5u8.enc(b);
                v.enc(b);
            }
            UiCmd::SelectKnobApp { knob, exe } => {
                6u8.enc(b);
                knob.enc(b);
                exe.enc(b);
            }
            UiCmd::SelectKnobOutput { knob, target, switch_default_id } => {
                7u8.enc(b);
                knob.enc(b);
                target.enc(b);
                switch_default_id.enc(b);
            }
            UiCmd::RefreshLists => 8u8.enc(b),
            UiCmd::ProgramDeck => 9u8.enc(b),
            UiCmd::RebootDeckToUpdate => 10u8.enc(b),
        }
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        match u8::dec(s)? {
            0 => Some(UiCmd::UpdateConfig(String::dec(s)?)),
            1 => Some(UiCmd::PlaySound {
                key: u8::dec(s)?,
                path: PathBuf::dec(s)?,
                volume: f32::dec(s)?,
                restart: bool::dec(s)?,
                looping: bool::dec(s)?,
                stop_others: bool::dec(s)?,
                output_id: Option::dec(s)?,
            }),
            2 => Some(UiCmd::StopSounds),
            3 => Some(UiCmd::ShowOverlay { content: OverlayContent::dec(s)?, cfg: OverlayConfig::dec(s)? }),
            4 => Some(UiCmd::SetCalibrating(bool::dec(s)?)),
            5 => Some(UiCmd::SetCapture(bool::dec(s)?)),
            6 => Some(UiCmd::SelectKnobApp { knob: u8::dec(s)?, exe: String::dec(s)? }),
            7 => Some(UiCmd::SelectKnobOutput {
                knob: u8::dec(s)?,
                target: usize::dec(s)?,
                switch_default_id: Option::dec(s)?,
            }),
            8 => Some(UiCmd::RefreshLists),
            9 => Some(UiCmd::ProgramDeck),
            10 => Some(UiCmd::RebootDeckToUpdate),
            _ => None,
        }
    }
}

impl Wire for DaemonEvent {
    fn enc(&self, b: &mut Vec<u8>) {
        match self {
            DaemonEvent::Welcome { config_toml, live, audio, hw } => {
                0u8.enc(b);
                config_toml.enc(b);
                live.enc(b);
                audio.enc(b);
                hw.enc(b);
            }
            DaemonEvent::Live(l) => {
                1u8.enc(b);
                l.enc(b);
            }
            DaemonEvent::ProfileSwitched(i) => {
                2u8.enc(b);
                i.enc(b);
            }
            DaemonEvent::Audio(a) => {
                3u8.enc(b);
                a.enc(b);
            }
            DaemonEvent::Hw(h) => {
                4u8.enc(b);
                h.enc(b);
            }
            DaemonEvent::CalibSigs(v) => {
                5u8.enc(b);
                v.enc(b);
            }
            DaemonEvent::CaptureResult(sc) => {
                6u8.enc(b);
                sc.enc(b);
            }
            DaemonEvent::ProgramDone(ok) => {
                7u8.enc(b);
                ok.enc(b);
            }
            DaemonEvent::Focus => 8u8.enc(b),
            DaemonEvent::Quit => 9u8.enc(b),
            DaemonEvent::FxClock(t) => {
                10u8.enc(b);
                t.enc(b);
            }
        }
    }
    fn dec(s: &mut &[u8]) -> Option<Self> {
        match u8::dec(s)? {
            0 => Some(DaemonEvent::Welcome {
                config_toml: String::dec(s)?,
                live: LiveSnap::dec(s)?,
                audio: AudioSnap::dec(s)?,
                hw: HwSnap::dec(s)?,
            }),
            1 => Some(DaemonEvent::Live(LiveSnap::dec(s)?)),
            2 => Some(DaemonEvent::ProfileSwitched(usize::dec(s)?)),
            3 => Some(DaemonEvent::Audio(AudioSnap::dec(s)?)),
            4 => Some(DaemonEvent::Hw(HwSnap::dec(s)?)),
            5 => Some(DaemonEvent::CalibSigs(Vec::dec(s)?)),
            6 => Some(DaemonEvent::CaptureResult(Shortcut::dec(s)?)),
            7 => Some(DaemonEvent::ProgramDone(bool::dec(s)?)),
            8 => Some(DaemonEvent::Focus),
            9 => Some(DaemonEvent::Quit),
            10 => Some(DaemonEvent::FxClock(u32::dec(s)?)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_frames() {
        let mut buf = Vec::new();
        let cmd = UiCmd::PlaySound {
            key: 3,
            path: PathBuf::from("C:/sounds/horn.mp3"),
            volume: 0.75,
            restart: true,
            looping: false,
            stop_others: true,
            output_id: Some("{dev}".into()),
        };
        send_frame(&mut buf, &cmd).unwrap();
        let mut cur = io::Cursor::new(&buf);
        assert_eq!(recv_frame::<UiCmd>(&mut cur).unwrap(), cmd);

        buf.clear();
        let evt = DaemonEvent::Welcome {
            config_toml: "active_profile = 0".into(),
            live: LiveSnap {
                held: vec![Control::Key(1), Control::Knob(0, KnobAction::Cw)],
                last_hit_ms: vec![(Control::Key(4), 120)],
                current_target: [0, 1],
                current_app: [Some("discord.exe".into()), None],
                knob_level: [Some(VolumeState { level: 0.5, muted: false }), None],
                playing: vec![2, 255],
                last_unknown: Some((Signature::Consumer(0xE9), 500)),
                former_codes: true,
                errors: vec![(100, "err".into())],
            },
            audio: AudioSnap::default(),
            hw: HwSnap { device_connected: true, led_status: Some(Ok(())), ..Default::default() },
        };
        send_frame(&mut buf, &evt).unwrap();
        let mut cur = io::Cursor::new(&buf);
        assert_eq!(recv_frame::<DaemonEvent>(&mut cur).unwrap(), evt);
    }
}
