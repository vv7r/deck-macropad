//! Cross-platform background input listener for the 1189:8840 macropad:
//! - **Windows**: Win32 Raw Input (`RIDEV_INPUTSINK`) on a dedicated message-only window.
//! - **Linux**: `evdev` (`/dev/input/event*`) matched via `EVIOCGID` (`1189:8840`), polled with `poll()`.
//! - **macOS**: `IOKit` (`IOHIDManager`) matched on `VendorID=0x1189, ProductID=0x8840` on a `CFRunLoop`.
//!
//! Écoute multi-plateforme en arrière-plan des entrées du macropad 1189:8840 :
//! - **Windows** : Win32 Raw Input (`RIDEV_INPUTSINK`) sur une fenêtre dédiée aux messages.
//! - **Linux** : `evdev` (`/dev/input/event*`) filtré via `EVIOCGID` (`1189:8840`), scruté avec `poll()`.
//! - **macOS** : `IOKit` (`IOHIDManager`) filtré sur `VendorID=0x1189, ProductID=0x8840` via une `CFRunLoop`.

use std::time::Instant;

use anyhow::Result;
use crossbeam_channel::Receiver;

use crate::device::{DECK_PID, DECK_VID};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawKind {
    Keyboard,
    Mouse,
    Hid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawPayload {
    Keyboard {
        vkey: u16,
        make_code: u16,
        /// RI_KEY_* flags (bit 0 = break/up, bit 1 = E0, bit 2 = E1).
        ///
        /// Drapeaux RI_KEY_* (bit 0 = relâchement, bit 1 = E0, bit 2 = E1).
        flags: u16,
        down: bool,
    },
    Mouse {
        /// RI_MOUSE_* button flags.
        ///
        /// Drapeaux de boutons RI_MOUSE_*.
        button_flags: u16,
        wheel: i16,
        hwheel: i16,
        dx: i32,
        dy: i32,
    },
    Hid {
        usage_page: u16,
        usage: u16,
        /// One raw report (byte 0 is the report ID when the collection uses IDs).
        ///
        /// Un rapport brut (l'octet 0 est le report ID lorsque la collection en utilise).
        data: Vec<u8>,
    },
}

#[derive(Debug, Clone)]
pub struct RawEvent {
    pub at: Instant,
    pub device: isize,
    pub device_path: String,
    pub is_deck: bool,
    pub kind: RawKind,
    pub payload: RawPayload,
}

#[derive(Debug, Clone)]
pub enum InputMessage {
    Event(RawEvent),
    /// A HID device arrived (true) or left (false).
    ///
    /// Un périphérique HID a été branché (true) ou débranché (false).
    DeviceChanged { arrived: bool },
    Error(String),
}

/// True if a device interface path belongs to the deck.
///
/// Vrai si le chemin d'interface du périphérique appartient au deck.
pub fn is_deck_path(path: &str) -> bool {
    let p = path.to_ascii_uppercase();
    (p.contains(&format!("VID_{DECK_VID:04X}")) && p.contains(&format!("PID_{DECK_PID:04X}")))
        || p.contains(&format!("{DECK_VID:04X}:{DECK_PID:04X}"))
}

/// Extract the `&ColNN` / `MI_NN` (or `/dev/input/eventN`) part of a path, for display.
///
/// Extrait la partie `&ColNN` / `MI_NN` (ou `/dev/input/eventN`) d'un chemin pour l'affichage.
pub fn short_path(path: &str) -> String {
    let up = path.to_ascii_uppercase();
    let mut parts = Vec::new();
    if let Some(i) = up.find("MI_") {
        parts.push(up[i..(i + 5).min(up.len())].to_string());
    }
    if let Some(i) = up.find("COL") {
        parts.push(up[i..(i + 5).min(up.len())].to_string());
    }
    if parts.is_empty() {
        path.rsplit(['/', '\\']).next().filter(|s| !s.is_empty()).unwrap_or("-").to_string()
    } else {
        parts.join(" ")
    }
}

pub use imp::RawInputListener;

// =============================================================================================
// Windows implementation (Win32 Raw Input) / Implémentation Windows (Win32 Raw Input)
// =============================================================================================
#[cfg(windows)]
mod imp {
    use super::*;
    use anyhow::bail;
    use crossbeam_channel::Sender;
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::Arc;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::{
        GetRawInputData, GetRawInputDeviceInfoW, RegisterRawInputDevices, HRAWINPUT, RAWINPUT,
        RAWINPUTDEVICE, RAWINPUTHEADER, RIDEV_DEVNOTIFY, RIDEV_INPUTSINK, RIDEV_REMOVE,
        RIDI_DEVICENAME, RID_INPUT, RIM_TYPEHID, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
        PostMessageW, RegisterClassW, TranslateMessage, HWND_MESSAGE, MSG, WM_CLOSE,
        WM_INPUT, WM_INPUT_DEVICE_CHANGE, WNDCLASSW,
    };

    pub struct RawInputListener {
        hwnd: Arc<AtomicIsize>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl RawInputListener {
        pub fn start(wake: impl Fn() + Send + 'static) -> Result<(Self, Receiver<InputMessage>)> {
            Self::start_internal(false, true, wake)
        }

        pub fn start_deck(
            include_mouse: bool,
            wake: impl Fn() + Send + 'static,
        ) -> Result<(Self, Receiver<InputMessage>)> {
            Self::start_internal(true, include_mouse, wake)
        }

        fn start_internal(
            deck_filter: bool,
            include_mouse: bool,
            wake: impl Fn() + Send + 'static,
        ) -> Result<(Self, Receiver<InputMessage>)> {
            let (tx, rx) = crossbeam_channel::unbounded();
            let hwnd = Arc::new(AtomicIsize::new(0));
            let hwnd2 = hwnd.clone();
            let (ready_tx, ready_rx) = crossbeam_channel::bounded::<Result<(), String>>(1);
            let thread = std::thread::Builder::new()
                .name("deck-rawinput".into())
                .spawn(move || run_thread(tx, Box::new(wake), hwnd2, ready_tx, deck_filter, include_mouse))?;
            match ready_rx.recv() {
                Ok(Ok(())) => Ok((Self { hwnd, thread: Some(thread) }, rx)),
                Ok(Err(e)) => bail!(e),
                Err(_) => bail!("raw input thread died"),
            }
        }

        pub fn reregister(&self) {
            let h = self.hwnd.load(Ordering::SeqCst);
            if h != 0 {
                unsafe { PostMessageW(h as HWND, WM_APP_REREGISTER, 0, 0) };
            }
        }

        pub fn set_mouse(&self, enabled: bool) {
            let h = self.hwnd.load(Ordering::SeqCst);
            if h != 0 {
                unsafe { PostMessageW(h as HWND, WM_APP_SET_MOUSE, usize::from(enabled), 0) };
            }
        }
    }

    impl Drop for RawInputListener {
        fn drop(&mut self) {
            let h = self.hwnd.load(Ordering::SeqCst);
            if h != 0 {
                unsafe { PostMessageW(h as HWND, WM_CLOSE, 0, 0) };
            }
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    const WM_APP_REREGISTER: u32 = 0x8000 + 1;
    const WM_APP_SET_MOUSE: u32 = 0x8000 + 2;

    struct State {
        tx: Sender<InputMessage>,
        wake: Box<dyn Fn() + Send>,
        paths: HashMap<isize, (String, bool)>,
        deck_filter: bool,
        mouse_enabled: bool,
    }

    thread_local! {
        static STATE: std::cell::RefCell<Option<State>> = const { std::cell::RefCell::new(None) };
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn register(hwnd: HWND, include_mouse: bool) -> Result<(), String> {
        let flags = RIDEV_INPUTSINK | RIDEV_DEVNOTIFY;
        let mut devs = vec![
            RAWINPUTDEVICE { usUsagePage: 0x01, usUsage: 0x06, dwFlags: flags, hwndTarget: hwnd },
            RAWINPUTDEVICE { usUsagePage: 0x0C, usUsage: 0x01, dwFlags: flags, hwndTarget: hwnd },
            RAWINPUTDEVICE { usUsagePage: 0x01, usUsage: 0x80, dwFlags: flags, hwndTarget: hwnd },
        ];
        if include_mouse {
            devs.push(RAWINPUTDEVICE { usUsagePage: 0x01, usUsage: 0x02, dwFlags: flags, hwndTarget: hwnd });
        } else {
            devs.push(RAWINPUTDEVICE {
                usUsagePage: 0x01,
                usUsage: 0x02,
                dwFlags: RIDEV_REMOVE,
                hwndTarget: std::ptr::null_mut(),
            });
        }
        let ok = unsafe {
            RegisterRawInputDevices(
                devs.as_ptr(),
                if include_mouse { 4 } else { 3 },
                std::mem::size_of::<RAWINPUTDEVICE>() as u32,
            )
        };
        if !include_mouse {
            unsafe {
                let _ = RegisterRawInputDevices(
                    devs[3..].as_ptr(),
                    1,
                    std::mem::size_of::<RAWINPUTDEVICE>() as u32,
                );
            }
        }
        if ok == 0 {
            return Err(crate::trf!(
                "RegisterRawInputDevices a échoué : {}",
                "RegisterRawInputDevices failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(())
    }

    fn run_thread(
        tx: Sender<InputMessage>,
        wake: Box<dyn Fn() + Send>,
        hwnd_out: Arc<AtomicIsize>,
        ready: Sender<Result<(), String>>,
        deck_filter: bool,
        include_mouse: bool,
    ) {
        unsafe {
            let hinstance = GetModuleHandleW(std::ptr::null());
            let class = wide("DeckRawInputSink");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: hinstance,
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                std::ptr::null_mut(),
                hinstance,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                let _ = ready.send(Err(crate::trf!(
                    "CreateWindowExW a échoué : {}",
                    "CreateWindowExW failed: {}",
                    std::io::Error::last_os_error()
                )));
                return;
            }
            STATE.with(|s| {
                *s.borrow_mut() = Some(State {
                    tx,
                    wake,
                    paths: HashMap::new(),
                    deck_filter,
                    mouse_enabled: include_mouse,
                })
            });
            if let Err(e) = register(hwnd, include_mouse) {
                let _ = ready.send(Err(e));
                DestroyWindow(hwnd);
                return;
            }
            hwnd_out.store(hwnd as isize, Ordering::SeqCst);
            let _ = ready.send(Ok(()));

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            hwnd_out.store(0, Ordering::SeqCst);
            STATE.with(|s| *s.borrow_mut() = None);
        }
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            WM_INPUT => {
                for ev in read_input(lparam as HRAWINPUT) {
                    send(InputMessage::Event(ev));
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_INPUT_DEVICE_CHANGE => {
                let handle = lparam;
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        st.paths.remove(&handle);
                    }
                });
                send(InputMessage::DeviceChanged { arrived: wparam == 1 });
                0
            }
            WM_APP_REREGISTER => {
                let mouse = STATE.with(|s| s.borrow().as_ref().is_some_and(|st| st.mouse_enabled));
                if let Err(e) = register(hwnd, mouse) {
                    send(InputMessage::Error(e));
                }
                0
            }
            WM_APP_SET_MOUSE => {
                let want = wparam != 0;
                let changed = STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        if st.mouse_enabled != want {
                            st.mouse_enabled = want;
                            return true;
                        }
                    }
                    false
                });
                if changed {
                    if let Err(e) = register(hwnd, want) {
                        send(InputMessage::Error(e));
                    }
                }
                0
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
                windows_sys::Win32::UI::WindowsAndMessaging::PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    fn send(m: InputMessage) {
        STATE.with(|s| {
            if let Some(st) = s.borrow().as_ref() {
                let _ = st.tx.send(m);
                (st.wake)();
            }
        });
    }

    fn lookup_device(handle: isize, need_path: bool) -> (String, bool, bool) {
        let cached = STATE.with(|s| {
            s.borrow().as_ref().and_then(|st| {
                let deck_filter = st.deck_filter;
                st.paths.get(&handle).map(|(p, is_deck)| {
                    let path = if need_path || !deck_filter || *is_deck { p.clone() } else { String::new() };
                    (path, *is_deck, deck_filter)
                })
            })
        });
        if let Some(hit) = cached {
            return hit;
        }
        let mut len: u32 = 0;
        let path = unsafe {
            GetRawInputDeviceInfoW(handle as *mut c_void, RIDI_DEVICENAME, std::ptr::null_mut(), &mut len);
            if len == 0 {
                String::new()
            } else {
                let mut buf = vec![0u16; len as usize];
                let n = GetRawInputDeviceInfoW(
                    handle as *mut c_void,
                    RIDI_DEVICENAME,
                    buf.as_mut_ptr() as *mut c_void,
                    &mut len,
                );
                if n == u32::MAX {
                    String::new()
                } else {
                    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                    String::from_utf16_lossy(&buf[..end])
                }
            }
        };
        let is_deck = is_deck_path(&path);
        let mut deck_filter = false;
        STATE.with(|s| {
            if let Some(st) = s.borrow_mut().as_mut() {
                deck_filter = st.deck_filter;
                st.paths.insert(handle, (path.clone(), is_deck));
            }
        });
        (path, is_deck, deck_filter)
    }

    /// The events of one message: several when reports of a HID device came close together (each knob notch
    /// sends two).
    ///
    /// Les événements d'un message : plusieurs quand des rapports d'un périphérique HID se sont suivis de près
    /// (chaque cran de potentiomètre en envoie deux).
    unsafe fn read_input(h: HRAWINPUT) -> Vec<RawEvent> {
        let header_size = std::mem::size_of::<RAWINPUTHEADER>() as u32;
        let mut size: u32 = 0;
        GetRawInputData(h, RID_INPUT, std::ptr::null_mut(), &mut size, header_size);
        if size == 0 {
            return Vec::new();
        }
        let mut stack_buf = [0u64; 16];
        let mut heap_buf: Vec<u64>;
        let ptr: *mut c_void = if (size as usize) <= std::mem::size_of_val(&stack_buf) {
            stack_buf.as_mut_ptr() as *mut c_void
        } else {
            heap_buf = vec![0u64; (size as usize).div_ceil(8)];
            heap_buf.as_mut_ptr() as *mut c_void
        };
        let got = GetRawInputData(h, RID_INPUT, ptr, &mut size, header_size);
        if got == u32::MAX || got == 0 {
            return Vec::new();
        }
        let raw = &*(ptr as *const RAWINPUT);
        let device = raw.header.hDevice as isize;
        let dw_type = raw.header.dwType;

        if dw_type == RIM_TYPEMOUSE {
            let m = raw.data.mouse;
            let bf = m.Anonymous.Anonymous.usButtonFlags;
            if bf & 0x0FFF == 0 {
                let (_, _, deck_filter) = lookup_device(device, false);
                if deck_filter {
                    return Vec::new();
                }
            }
        }

        let (path, is_deck, deck_filter) = lookup_device(device, false);
        if deck_filter && !is_deck && dw_type != RIM_TYPEKEYBOARD {
            return Vec::new();
        }

        let (kind, payloads) = match dw_type {
            t if t == RIM_TYPEKEYBOARD => {
                let k = raw.data.keyboard;
                (
                    RawKind::Keyboard,
                    vec![RawPayload::Keyboard {
                        vkey: k.VKey,
                        make_code: k.MakeCode,
                        flags: k.Flags,
                        down: k.Flags & 1 == 0,
                    }],
                )
            }
            t if t == RIM_TYPEMOUSE => {
                let m = raw.data.mouse;
                let bf = m.Anonymous.Anonymous.usButtonFlags;
                let bd = m.Anonymous.Anonymous.usButtonData as i16;
                let wheel = if bf & 0x400 != 0 { bd } else { 0 };
                let hwheel = if bf & 0x800 != 0 { bd } else { 0 };
                (
                    RawKind::Mouse,
                    vec![RawPayload::Mouse {
                        button_flags: bf & 0x3FF,
                        wheel,
                        hwheel,
                        dx: m.lLastX,
                        dy: m.lLastY,
                    }],
                )
            }
            t if t == RIM_TYPEHID => {
                let hid = &raw.data.hid;
                let each = hid.dwSizeHid as usize;
                let count = hid.dwCount as usize;
                let start = hid.bRawData.as_ptr();
                let all = std::slice::from_raw_parts(start, each * count);
                let (usage_page, usage) = hid_usage(device);
                let report = |data: &[u8]| RawPayload::Hid { usage_page, usage, data: data.to_vec() };
                (RawKind::Hid, all.chunks_exact(each.max(1)).map(report).collect())
            }
            _ => return Vec::new(),
        };
        let at = Instant::now();
        let event = |payload| RawEvent { at, device, device_path: path.clone(), is_deck, kind, payload };
        payloads.into_iter().map(event).collect()
    }

    fn hid_usage(device: isize) -> (u16, u16) {
        use windows_sys::Win32::UI::Input::{RIDI_DEVICEINFO, RID_DEVICE_INFO};
        unsafe {
            let mut info: RID_DEVICE_INFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<RID_DEVICE_INFO>() as u32;
            let mut len = info.cbSize;
            let r = GetRawInputDeviceInfoW(
                device as *mut c_void,
                RIDI_DEVICEINFO,
                &mut info as *mut _ as *mut c_void,
                &mut len,
            );
            if r == u32::MAX || info.dwType != RIM_TYPEHID {
                return (0, 0);
            }
            let h = info.Anonymous.hid;
            (h.usUsagePage, h.usUsage)
        }
    }
}

// =============================================================================================
// Linux implementation (evdev /dev/input/event*) / Implémentation Linux (evdev /dev/input/event*)
// =============================================================================================
#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use crossbeam_channel::Sender;
    use std::collections::HashMap;
    use std::ffi::CString;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    // ioctl to read input_id: _IOR('E', 0x02, struct input_id) = 0x80084502 / ioctl de lecture d'input_id
    const EVIOCGID: libc::c_ulong = 0x8008_4502;
    const EV_SYN: u16 = 0x00;
    const EV_KEY: u16 = 0x01;
    const EV_REL: u16 = 0x02;
    const EV_MSC: u16 = 0x04;
    const SYN_REPORT: u16 = 0;
    const MSC_SCAN: u16 = 4;

    #[repr(C)]
    #[derive(Default)]
    struct InputId {
        bustype: u16,
        vendor: u16,
        product: u16,
        version: u16,
    }

    #[repr(C)]
    struct InputEvent {
        tv_sec: libc::time_t,
        tv_usec: libc::suseconds_t,
        type_: u16,
        code: u16,
        value: i32,
    }

    /// What one report of the deck said, gathered until the kernel closes it (SYN_REPORT).
    ///
    /// Ce qu'un rapport du deck a dit, réuni jusqu'à ce que le noyau le termine (SYN_REPORT).
    #[derive(Default)]
    struct Report {
        /// HID usage of the next key event, page in the high half / Usage HID du prochain événement de touche, page en poids fort.
        scan: u32,
        /// Media code held after this report (0 = none) / Code multimédia maintenu après ce rapport (0 = aucun).
        media: Option<u16>,
    }

    pub struct RawInputListener {
        stop: Arc<AtomicBool>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl RawInputListener {
        pub fn start(wake: impl Fn() + Send + 'static) -> Result<(Self, Receiver<InputMessage>)> {
            Self::start_deck(true, wake)
        }

        pub fn start_deck(
            _include_mouse: bool,
            wake: impl Fn() + Send + 'static,
        ) -> Result<(Self, Receiver<InputMessage>)> {
            let (tx, rx) = crossbeam_channel::unbounded();
            let stop = Arc::new(AtomicBool::new(false));
            let stop2 = stop.clone();
            let thread = std::thread::Builder::new()
                .name("deck-evdev".into())
                .spawn(move || run_evdev(tx, Box::new(wake), stop2))?;
            Ok((Self { stop, thread: Some(thread) }, rx))
        }

        pub fn reregister(&self) {}
        pub fn set_mouse(&self, _enabled: bool) {}
    }

    impl Drop for RawInputListener {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    fn run_evdev(tx: Sender<InputMessage>, wake: Box<dyn Fn() + Send>, stop: Arc<AtomicBool>) {
        let mut open_fds: HashMap<String, libc::c_int> = HashMap::new();
        let mut reports: HashMap<String, Report> = HashMap::new();
        let mut last_scan = Instant::now() - Duration::from_secs(10);
        let mut warned_perm = false;

        while !stop.load(Ordering::Relaxed) {
            if last_scan.elapsed() >= Duration::from_secs(2) {
                last_scan = Instant::now();
                let prev_empty = open_fds.is_empty();
                if let Ok(rd) = std::fs::read_dir("/dev/input") {
                    for entry in rd.flatten() {
                        let name = entry.file_name();
                        let s = name.to_string_lossy();
                        if !s.starts_with("event") {
                            continue;
                        }
                        let path = format!("/dev/input/{s}");
                        if open_fds.contains_key(&path) {
                            continue;
                        }
                        let Ok(cpath) = CString::new(path.as_str()) else { continue };
                        let fd = unsafe { libc::open(cpath.as_ptr(), libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC) };
                        if fd < 0 {
                            if std::io::Error::last_os_error().raw_os_error() == Some(libc::EACCES) && !warned_perm {
                                // Check sysfs vendor/product to only warn if the deck itself is permission-denied.
                                // Vérifie vendor/product dans sysfs pour n'avertir que si c'est le deck lui-même dont l'accès est refusé.
                                let vpath = format!("/sys/class/input/{s}/device/id/vendor");
                                let ppath = format!("/sys/class/input/{s}/device/id/product");
                                let is_deck_sys = std::fs::read_to_string(vpath).ok().is_some_and(|v| v.trim().eq_ignore_ascii_case("1189"))
                                    && std::fs::read_to_string(ppath).ok().is_some_and(|p| p.trim().eq_ignore_ascii_case("8840"));
                                if is_deck_sys {
                                    warned_perm = true;
                                    let _ = tx.send(InputMessage::Error(
                                        crate::tr!(
                                            "Accès refusé à /dev/input (ajoute la règle udev 99-deck-1189-8840.rules, voir README)",
                                            "Access to /dev/input denied (install the udev rule 99-deck-1189-8840.rules, see README)"
                                        )
                                        .into(),
                                    ));
                                    wake();
                                }
                            }
                            continue;
                        }
                        let mut id = InputId::default();
                        let ok = unsafe { libc::ioctl(fd, EVIOCGID as _, &mut id) } >= 0;
                        if ok && id.vendor == DECK_VID && id.product == DECK_PID {
                            open_fds.insert(path, fd);
                        } else {
                            unsafe { libc::close(fd) };
                        }
                    }
                }
                if prev_empty != open_fds.is_empty() {
                    let _ = tx.send(InputMessage::DeviceChanged { arrived: !open_fds.is_empty() });
                    wake();
                }
            }

            if open_fds.is_empty() {
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }

            let keys: Vec<String> = open_fds.keys().cloned().collect();
            let mut pollfds: Vec<libc::pollfd> = keys
                .iter()
                .map(|k| libc::pollfd { fd: open_fds[k], events: libc::POLLIN, revents: 0 })
                .collect();

            let n = unsafe { libc::poll(pollfds.as_mut_ptr(), pollfds.len() as _, 250) };
            if n <= 0 {
                continue;
            }

            let mut dead = Vec::new();
            for (idx, pfd) in pollfds.iter().enumerate() {
                let path = &keys[idx];
                if pfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
                    dead.push(path.clone());
                    continue;
                }
                if pfd.revents & libc::POLLIN == 0 {
                    continue;
                }
                let report = reports.entry(path.clone()).or_default();
                let mut ev: InputEvent = unsafe { std::mem::zeroed() };
                let ev_sz = std::mem::size_of::<InputEvent>();
                loop {
                    let got = unsafe { libc::read(pfd.fd, &mut ev as *mut _ as *mut libc::c_void, ev_sz) };
                    if got < ev_sz as isize {
                        if got < 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ENODEV) {
                            dead.push(path.clone());
                        }
                        break;
                    }
                    if let Some(raw_ev) = translate_evdev(&ev, pfd.fd as isize, path, report) {
                        let _ = tx.send(InputMessage::Event(raw_ev));
                        wake();
                    }
                }
            }
            if !dead.is_empty() {
                for p in dead {
                    reports.remove(&p);
                    if let Some(fd) = open_fds.remove(&p) {
                        unsafe { libc::close(fd) };
                    }
                }
                let _ = tx.send(InputMessage::DeviceChanged { arrived: false });
                wake();
            }
        }

        for (_, fd) in open_fds {
            unsafe { libc::close(fd) };
        }
    }

    fn translate_evdev(ev: &InputEvent, dev: isize, path: &str, report: &mut Report) -> Option<RawEvent> {
        let tag = format!("{path} ({DECK_VID:04X}:{DECK_PID:04X})");
        match ev.type_ {
            EV_MSC if ev.code == MSC_SCAN => {
                report.scan = ev.value as u32;
                None
            }
            EV_SYN if ev.code == SYN_REPORT => {
                let held = report.media.take()?;
                Some(RawEvent {
                    at: Instant::now(),
                    device: dev,
                    device_path: tag,
                    is_deck: true,
                    kind: RawKind::Hid,
                    payload: RawPayload::Hid {
                        usage_page: 0x0C,
                        usage: 0x01,
                        data: vec![0x01, (held & 0xFF) as u8, (held >> 8) as u8],
                    },
                })
            }
            EV_KEY => {
                // value: 0 = release, 1 = press, 2 = autorepeat (ignore repeat) /
                // value : 0 = relâchement, 1 = appui, 2 = répétition auto (ignorée)
                if ev.value == 2 {
                    return None;
                }
                let down = ev.value != 0;
                // The kernel gives the HID usage first: the app's codes have no key of their own (KEY_UNKNOWN).
                // Le noyau donne d'abord l'usage HID : les codes de l'appli n'ont pas de touche à eux (KEY_UNKNOWN).
                let scan = std::mem::take(&mut report.scan);
                let media = if scan >> 16 == 0x0C { Some(scan as u16) } else { evdev_to_consumer(ev.code) };
                if let Some(usage) = media {
                    // One code replacing another gives a release and a press in the same report: keep the press.
                    // Un code qui en remplace un autre donne un relâchement et un appui dans le même rapport :
                    // on garde l'appui.
                    if down {
                        report.media = Some(usage);
                    } else {
                        report.media.get_or_insert(0);
                    }
                    return None;
                }
                let vkey = evdev_to_vk(ev.code)?;
                Some(RawEvent {
                    at: Instant::now(),
                    device: dev,
                    device_path: tag,
                    is_deck: true,
                    kind: RawKind::Keyboard,
                    payload: RawPayload::Keyboard {
                        vkey,
                        make_code: ev.code,
                        flags: u16::from(!down),
                        down,
                    },
                })
            }
            EV_REL if (ev.code == 8 || ev.code == 6) && ev.value != 0 => {
                let wheel = if ev.code == 8 { (ev.value * 120) as i16 } else { 0 };
                let hwheel = if ev.code == 6 { (ev.value * 120) as i16 } else { 0 };
                let bf = if ev.code == 8 { 0x400 } else { 0x800 };
                Some(RawEvent {
                    at: Instant::now(),
                    device: dev,
                    device_path: tag,
                    is_deck: true,
                    kind: RawKind::Mouse,
                    payload: RawPayload::Mouse { button_flags: bf, wheel, hwheel, dx: 0, dy: 0 },
                })
            }
            _ => None,
        }
    }

    fn evdev_to_consumer(code: u16) -> Option<u16> {
        Some(match code {
            113 => 0x00E2, // KEY_MUTE / muet
            114 => 0x00EA, // KEY_VOLUMEDOWN / volume -
            115 => 0x00E9, // KEY_VOLUMEUP / volume +
            163 => 0x00B5, // KEY_NEXTSONG / piste suivante
            164 => 0x00CD, // KEY_PLAYPAUSE / lecture-pause
            165 => 0x00B6, // KEY_PREVIOUSSONG / piste précédente
            166 => 0x00B7, // KEY_STOPCD / arrêt
            _ => return None,
        })
    }

    fn evdev_to_vk(code: u16) -> Option<u16> {
        Some(match code {
            1 => 0x1B,   // ESC / Échap
            2..=10 => 0x31 + (code - 2), // 1..9 / touches 1..9
            11 => 0x30,  // 0 / touche 0
            14 => 0x08,  // BACKSPACE / Retour arrière
            15 => 0x09,  // TAB / Tabulation
            28 => 0x0D,  // ENTER / Entrée
            29 => 0xA2,  // LEFTCTRL / Ctrl gauche
            97 => 0xA3,  // RIGHTCTRL / Ctrl droit
            42 => 0xA0,  // LEFTSHIFT / Maj gauche
            54 => 0xA1,  // RIGHTSHIFT / Maj droite
            56 => 0xA4,  // LEFTALT / Alt gauche
            100 => 0xA5, // RIGHTALT / Alt droit
            125 => 0x5B, // LEFTMETA / Super gauche
            126 => 0x5C, // RIGHTMETA / Super droite
            57 => 0x20,  // SPACE / Espace
            59..=68 => 0x70 + (code - 59), // F1..F10 / touches F1..F10
            87 => 0x7A,  // F11 / touche F11
            88 => 0x7B,  // F12 / touche F12
            183..=194 => 0x7C + (code - 183), // F13..F24 / touches F13..F24
            103 => 0x26, // UP / Haut
            108 => 0x28, // DOWN / Bas
            105 => 0x25, // LEFT / Gauche
            106 => 0x27, // RIGHT / Droite
            111 => 0x2E, // DELETE / Suppr
            16 => b'Q' as u16, 17 => b'W' as u16, 18 => b'E' as u16, 19 => b'R' as u16,
            20 => b'T' as u16, 21 => b'Y' as u16, 22 => b'U' as u16, 23 => b'I' as u16,
            24 => b'O' as u16, 25 => b'P' as u16, 30 => b'A' as u16, 31 => b'S' as u16,
            32 => b'D' as u16, 33 => b'F' as u16, 34 => b'G' as u16, 35 => b'H' as u16,
            36 => b'J' as u16, 37 => b'K' as u16, 38 => b'L' as u16, 44 => b'Z' as u16,
            45 => b'X' as u16, 46 => b'C' as u16, 47 => b'V' as u16, 48 => b'B' as u16,
            49 => b'N' as u16, 50 => b'M' as u16,
            _ => return None,
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::mapping::{code_of, Decoded, Decoder, Mapping};
        use crate::model::{Control, KnobAction};

        /// Events of the kernel's hid-input when the deck's media code goes from `from` to `to` (0 = none):
        /// it has no key for the app's codes, and only tells them apart by their HID usage.
        ///
        /// Événements de hid-input, dans le noyau, quand le code multimédia du deck passe de `from` à `to`
        /// (0 = aucun) : il n'a pas de touche pour les codes de l'appli, et ne les distingue que par leur usage HID.
        fn report(from: u16, to: u16) -> Vec<InputEvent> {
            const KEY_UNKNOWN: u16 = 240;
            let ev = |type_, code, value| InputEvent { tv_sec: 0, tv_usec: 0, type_, code, value };
            let key = |usage: u16, down| [ev(EV_MSC, MSC_SCAN, 0x0C_0000 | usage as i32), ev(EV_KEY, KEY_UNKNOWN, down)];
            let released = [(from, 0), (to, 1)].into_iter().filter(|(usage, _)| *usage != 0);
            released.flat_map(|(usage, down)| key(usage, down)).chain([ev(EV_SYN, SYN_REPORT, 0)]).collect()
        }

        #[test]
        fn the_apps_codes_are_read_without_a_key_of_their_own() {
            let (key, turn) = (Control::Key(4), Control::Knob(1, KnobAction::Cw));
            let (k, t) = (code_of(key), code_of(turn));
            let (mapping, mut decoder, mut state) = (Mapping::debug_preset(), Decoder::default(), Report::default());
            let mut got = Vec::new();
            // Key down, a notch while it is held, key up, volume up / Touche enfoncée, un cran pendant ce temps,
            // touche relâchée, volume +.
            for (from, to) in [(0, k), (k, t), (t, k), (k, 0), (0, 0xE9), (0xE9, 0)] {
                for ev in report(from, to) {
                    if let Some(ev) = translate_evdev(&ev, 0, "", &mut state) {
                        got.extend(decoder.feed(&ev, &mapping));
                    }
                }
            }
            let got: Vec<_> = got
                .into_iter()
                .map(|d| match d {
                    Decoded::Control(e) => (Some(e.control), e.pressed),
                    Decoded::Unknown(_) => (None, true),
                })
                .collect();
            assert_eq!(got, [(Some(key), true), (Some(turn), true), (Some(turn), false), (Some(key), false), (None, true)]);
        }
    }
}

// =============================================================================================
// macOS implementation (IOKit IOHIDManager) / Implémentation macOS (IOKit IOHIDManager)
// =============================================================================================
#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use core_foundation_sys::base::{kCFAllocatorDefault, CFIndex, CFRelease, CFTypeRef};
    use core_foundation_sys::dictionary::{
        kCFTypeDictionaryKeyCallBacks, kCFTypeDictionaryValueCallBacks, CFDictionaryCreate,
        CFDictionaryRef,
    };
    use core_foundation_sys::number::{kCFNumberSInt32Type, CFNumberCreate};
    use core_foundation_sys::runloop::{
        kCFRunLoopBeforeWaiting, kCFRunLoopDefaultMode, CFRunLoopActivity, CFRunLoopAddObserver,
        CFRunLoopGetCurrent, CFRunLoopObserverContext, CFRunLoopObserverCreate, CFRunLoopObserverInvalidate,
        CFRunLoopObserverRef, CFRunLoopRef, CFRunLoopRun, CFRunLoopStop,
    };
    use core_foundation_sys::string::CFStringCreateWithCString;
    use crossbeam_channel::Sender;
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    type IOHIDManagerRef = *mut c_void;
    type IOHIDDeviceRef = *mut c_void;
    type IOHIDValueRef = *mut c_void;
    type IOHIDElementRef = *mut c_void;
    type IOReturn = i32;

    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOHIDManagerCreate(allocator: CFTypeRef, options: u32) -> IOHIDManagerRef;
        fn IOHIDManagerSetDeviceMatching(manager: IOHIDManagerRef, matching: CFDictionaryRef);
        fn IOHIDManagerRegisterInputValueCallback(
            manager: IOHIDManagerRef,
            callback: extern "C" fn(*mut c_void, IOReturn, *mut c_void, IOHIDValueRef),
            context: *mut c_void,
        );
        fn IOHIDManagerRegisterDeviceMatchingCallback(
            manager: IOHIDManagerRef,
            callback: extern "C" fn(*mut c_void, IOReturn, *mut c_void, IOHIDDeviceRef),
            context: *mut c_void,
        );
        fn IOHIDManagerRegisterDeviceRemovalCallback(
            manager: IOHIDManagerRef,
            callback: extern "C" fn(*mut c_void, IOReturn, *mut c_void, IOHIDDeviceRef),
            context: *mut c_void,
        );
        fn IOHIDManagerScheduleWithRunLoop(
            manager: IOHIDManagerRef,
            run_loop: CFRunLoopRef,
            run_loop_mode: CFTypeRef,
        );
        fn IOHIDManagerOpen(manager: IOHIDManagerRef, options: u32) -> IOReturn;
        fn IOHIDManagerClose(manager: IOHIDManagerRef, options: u32) -> IOReturn;
        fn IOHIDValueGetElement(value: IOHIDValueRef) -> IOHIDElementRef;
        fn IOHIDValueGetIntegerValue(value: IOHIDValueRef) -> CFIndex;
        fn IOHIDValueGetTimeStamp(value: IOHIDValueRef) -> u64;
        fn IOHIDElementGetUsagePage(element: IOHIDElementRef) -> u32;
        fn IOHIDElementGetUsage(element: IOHIDElementRef) -> u32;
        fn IOHIDElementGetDevice(element: IOHIDElementRef) -> IOHIDDeviceRef;
        fn IOHIDCheckAccess(request: u32) -> u32;
        fn IOHIDRequestAccess(request: u32) -> bool;
    }

    /// `kIOHIDRequestTypeListenEvent` (Input Monitoring) / `kIOHIDAccessTypeGranted`.
    const LISTEN_EVENT: u32 = 1;
    const ACCESS_GRANTED: u32 = 0;

    struct Ctx {
        tx: Sender<InputMessage>,
        wake: Box<dyn Fn() + Send>,
        /// Values of the report being delivered, sent in [`on_run_loop_idle`] once the whole report is in.
        /// Only touched on the listener's run loop thread.
        ///
        /// Valeurs du rapport en cours de livraison, envoyées dans [`on_run_loop_idle`] une fois le rapport
        /// complet. Utilisé uniquement sur le thread de la boucle d'événements de l'écouteur.
        pending: RefCell<Vec<(u64, RawEvent)>>,
    }

    pub struct RawInputListener {
        rl: Arc<AtomicUsize>,
        stop: Arc<AtomicBool>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl RawInputListener {
        pub fn start(wake: impl Fn() + Send + 'static) -> Result<(Self, Receiver<InputMessage>)> {
            Self::start_deck(true, wake)
        }

        pub fn start_deck(
            _include_mouse: bool,
            wake: impl Fn() + Send + 'static,
        ) -> Result<(Self, Receiver<InputMessage>)> {
            let (tx, rx) = crossbeam_channel::unbounded();
            let rl = Arc::new(AtomicUsize::new(0));
            let rl2 = rl.clone();
            let stop = Arc::new(AtomicBool::new(false));
            let stop2 = stop.clone();
            let thread = std::thread::Builder::new()
                .name("deck-iohid".into())
                .spawn(move || run_macos(tx, Box::new(wake), rl2, stop2))?;
            Ok((Self { rl, stop, thread: Some(thread) }, rx))
        }

        pub fn reregister(&self) {}
        pub fn set_mouse(&self, _enabled: bool) {}
    }

    impl Drop for RawInputListener {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            let p = self.rl.load(Ordering::SeqCst);
            if p != 0 {
                unsafe { CFRunLoopStop(p as CFRunLoopRef) };
            }
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    unsafe fn cf_str(s: &[u8]) -> CFTypeRef {
        CFStringCreateWithCString(kCFAllocatorDefault, s.as_ptr() as *const _, 0x0800_0100) as CFTypeRef
    }

    unsafe fn cf_i32(v: i32) -> CFTypeRef {
        CFNumberCreate(kCFAllocatorDefault, kCFNumberSInt32Type, &v as *const _ as *const c_void) as CFTypeRef
    }

    /// Input Monitoring: ask macOS once (shows its prompt and adds Deck to the list), then wait until the
    /// user allows it, so the app works without being restarted. `false` = stopped while waiting.
    ///
    /// Surveillance de l'entrée : demande une fois à macOS (affiche sa fenêtre et ajoute Deck à la liste), puis
    /// attend que l'utilisateur l'autorise, pour que l'appli fonctionne sans redémarrer. `false` = arrêt pendant l'attente.
    fn wait_for_input_monitoring(tx: &Sender<InputMessage>, wake: &dyn Fn(), stop: &AtomicBool) -> bool {
        unsafe {
            if IOHIDCheckAccess(LISTEN_EVENT) == ACCESS_GRANTED || IOHIDRequestAccess(LISTEN_EVENT) {
                return true;
            }
        }
        let _ = tx.send(InputMessage::Error(crate::tr!(
            "Autorise Deck dans Réglages Système → Confidentialité et sécurité → Surveillance de l'entrée (Deck reprend tout seul ensuite).",
            "Allow Deck in System Settings → Privacy & Security → Input Monitoring (Deck resumes by itself afterwards)."
        ).into()));
        wake();
        while !stop.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_secs(1));
            if unsafe { IOHIDCheckAccess(LISTEN_EVENT) } == ACCESS_GRANTED {
                // The deck can now be opened: let the app look at it again (firmware, keys).
                // Le deck peut maintenant être ouvert : l'appli le réexamine (firmware, touches).
                let _ = tx.send(InputMessage::DeviceChanged { arrived: true });
                wake();
                return true;
            }
        }
        false
    }

    fn run_macos(tx: Sender<InputMessage>, wake: Box<dyn Fn() + Send>, rl_out: Arc<AtomicUsize>, stop: Arc<AtomicBool>) {
        if !wait_for_input_monitoring(&tx, &*wake, &stop) {
            return;
        }
        unsafe {
            let mgr = IOHIDManagerCreate(kCFAllocatorDefault, 0);
            if mgr.is_null() {
                let _ = tx.send(InputMessage::Error("IOHIDManagerCreate failed".into()));
                wake();
                return;
            }
            let k_vid = cf_str(b"VendorID\0");
            let k_pid = cf_str(b"ProductID\0");
            let v_vid = cf_i32(DECK_VID as i32);
            let v_pid = cf_i32(DECK_PID as i32);
            let keys = [k_vid, k_pid];
            let vals = [v_vid, v_pid];
            let dict = CFDictionaryCreate(
                kCFAllocatorDefault,
                keys.as_ptr(),
                vals.as_ptr(),
                2,
                &kCFTypeDictionaryKeyCallBacks,
                &kCFTypeDictionaryValueCallBacks,
            );
            IOHIDManagerSetDeviceMatching(mgr, dict);
            CFRelease(dict as CFTypeRef);
            CFRelease(k_vid);
            CFRelease(k_pid);
            CFRelease(v_vid);
            CFRelease(v_pid);

            let ctx = Box::into_raw(Box::new(Ctx { tx, wake, pending: RefCell::new(Vec::new()) }));
            IOHIDManagerRegisterInputValueCallback(mgr, on_value, ctx as *mut c_void);
            IOHIDManagerRegisterDeviceMatchingCallback(mgr, on_attach, ctx as *mut c_void);
            IOHIDManagerRegisterDeviceRemovalCallback(mgr, on_remove, ctx as *mut c_void);

            let rl = CFRunLoopGetCurrent();
            rl_out.store(rl as usize, Ordering::SeqCst);
            IOHIDManagerScheduleWithRunLoop(mgr, rl, kCFRunLoopDefaultMode as CFTypeRef);
            let mut obs_ctx = CFRunLoopObserverContext {
                version: 0,
                info: ctx as *mut c_void,
                retain: None,
                release: None,
                copyDescription: None,
            };
            let observer = CFRunLoopObserverCreate(
                kCFAllocatorDefault,
                kCFRunLoopBeforeWaiting,
                1,
                0,
                on_run_loop_idle,
                &mut obs_ctx,
            );
            if !observer.is_null() {
                CFRunLoopAddObserver(rl, observer, kCFRunLoopDefaultMode);
            }
            let rc = IOHIDManagerOpen(mgr, 0);
            if rc != 0 {
                let c = &*ctx;
                let _ = c.tx.send(InputMessage::Error(crate::trf!(
                    "IOHIDManagerOpen a refusé l'accès (0x{rc:08X}) : autorise Surveillance de l'entrée dans Réglages Système",
                    "IOHIDManagerOpen denied access (0x{rc:08X}): allow Input Monitoring in System Settings"
                )));
                (c.wake)();
            } else {
                CFRunLoopRun();
            }
            rl_out.store(0, Ordering::SeqCst);
            if !observer.is_null() {
                CFRunLoopObserverInvalidate(observer);
                CFRelease(observer as CFTypeRef);
            }
            IOHIDManagerClose(mgr, 0);
            CFRelease(mgr as CFTypeRef);
            drop(Box::from_raw(ctx));
        }
    }

    extern "C" fn on_attach(ctx: *mut c_void, _res: IOReturn, _sender: *mut c_void, _dev: IOHIDDeviceRef) {
        let c = unsafe { &*(ctx as *const Ctx) };
        let _ = c.tx.send(InputMessage::DeviceChanged { arrived: true });
        (c.wake)();
    }

    extern "C" fn on_remove(ctx: *mut c_void, _res: IOReturn, _sender: *mut c_void, _dev: IOHIDDeviceRef) {
        let c = unsafe { &*(ctx as *const Ctx) };
        let _ = c.tx.send(InputMessage::DeviceChanged { arrived: false });
        (c.wake)();
    }

    extern "C" fn on_value(ctx: *mut c_void, _res: IOReturn, _sender: *mut c_void, val: IOHIDValueRef) {
        unsafe {
            let elem = IOHIDValueGetElement(val);
            if elem.is_null() {
                return;
            }
            let page = IOHIDElementGetUsagePage(elem) as u16;
            let usage = IOHIDElementGetUsage(elem) as u16;
            let iv = IOHIDValueGetIntegerValue(val);
            let dev = IOHIDElementGetDevice(elem) as isize;
            let tag = format!("IOHID ({DECK_VID:04X}:{DECK_PID:04X})");

            let ev = match page {
                0x07 => {
                    if usage < 0x04 || usage > 0xE7 {
                        return;
                    }
                    let Some(vkey) = hid_usage_to_vk(usage) else { return };
                    let down = iv != 0;
                    RawEvent {
                        at: Instant::now(),
                        device: dev,
                        device_path: tag,
                        is_deck: true,
                        kind: RawKind::Keyboard,
                        payload: RawPayload::Keyboard {
                            vkey,
                            make_code: usage,
                            flags: u16::from(!down),
                            down,
                        },
                    }
                }
                0x0C => {
                    // 0x2FF: last code the deck can send / dernier code que le deck peut envoyer.
                    if usage <= 1 || usage > 0x2FF {
                        return;
                    }
                    let u = if iv != 0 { usage } else { 0 };
                    RawEvent {
                        at: Instant::now(),
                        device: dev,
                        device_path: tag,
                        is_deck: true,
                        kind: RawKind::Hid,
                        payload: RawPayload::Hid {
                            usage_page: 0x0C,
                            usage: 0x01,
                            data: vec![0x01, (u & 0xFF) as u8, (u >> 8) as u8],
                        },
                    }
                }
                _ => return,
            };
            let c = &*(ctx as *const Ctx);
            // Values of one report share its timestamp / Les valeurs d'un même rapport partagent son horodatage.
            c.pending.borrow_mut().push((IOHIDValueGetTimeStamp(val), ev));
        }
    }

    /// Where an event goes within one report: modifier presses first, modifier releases last.
    ///
    /// Place d'un événement dans un rapport : appuis de modificateurs d'abord, relâchements en dernier.
    fn report_rank(ev: &RawEvent) -> u8 {
        match ev.payload {
            RawPayload::Keyboard { make_code: 0xE0..=0xE7, down: true, .. } => 0,
            RawPayload::Keyboard { make_code: 0xE0..=0xE7, down: false, .. } => 2,
            _ => 1,
        }
    }

    /// Runs once the run loop has delivered everything pending (so each report is complete) and before it
    /// sleeps. IOHIDManager hands out a report's values in its own order, often the key before its
    /// modifiers (`01 07 00 68`: F13, then Alt, Shift, Ctrl): the decoder would then see a bare F13 and
    /// mistake a knob (Ctrl+Alt+Shift+F13) for a key. Windows sends the modifiers first; do the same here.
    ///
    /// S'exécute une fois que la boucle d'événements a livré tout ce qui était en attente (chaque rapport est
    /// donc complet) et avant qu'elle s'endorme. IOHIDManager livre les valeurs d'un rapport dans son propre
    /// ordre, souvent la touche avant ses modificateurs (`01 07 00 68` : F13, puis Alt, Maj, Ctrl) : le
    /// décodeur verrait alors F13 seul et confondrait un potentiomètre (Ctrl+Alt+Maj+F13) avec une touche.
    /// Windows envoie les modificateurs d'abord ; on fait de même ici.
    extern "C" fn on_run_loop_idle(_observer: CFRunLoopObserverRef, _activity: CFRunLoopActivity, info: *mut c_void) {
        let c = unsafe { &*(info as *const Ctx) };
        let pending = std::mem::take(&mut *c.pending.borrow_mut());
        if pending.is_empty() {
            return;
        }
        // Number the reports in arrival order, then reorder within each one only (stable sort: the rest
        // keeps its order). / Numérote les rapports dans l'ordre d'arrivée, puis ne réordonne qu'à
        // l'intérieur de chacun (tri stable : le reste garde son ordre).
        let mut report = 0usize;
        let mut prev = None;
        let mut events: Vec<(usize, u8, RawEvent)> = pending
            .into_iter()
            .map(|(ts, ev)| {
                if prev.is_some_and(|p| p != ts) {
                    report += 1;
                }
                prev = Some(ts);
                (report, report_rank(&ev), ev)
            })
            .collect();
        events.sort_by_key(|&(r, rank, _)| (r, rank));
        // One media code replacing another gives a release and a press in the same report: keep the press, as
        // the report holds a single code. / Un code multimédia qui en remplace un autre donne un relâchement et
        // un appui dans le même rapport : on garde l'appui, puisque le rapport ne contient qu'un code.
        let media = |ev: &RawEvent| match &ev.payload {
            RawPayload::Hid { data, .. } => Some(crate::mapping::consumer_usage(data)),
            _ => None,
        };
        let replaced: Vec<usize> =
            events.iter().filter(|(_, _, ev)| media(ev).is_some_and(|u| u != 0)).map(|&(r, _, _)| r).collect();
        events.retain(|(r, _, ev)| media(ev) != Some(0) || !replaced.contains(r));
        for (_, _, ev) in events {
            let _ = c.tx.send(InputMessage::Event(ev));
        }
        (c.wake)();
    }

    fn hid_usage_to_vk(u: u16) -> Option<u16> {
        Some(match u {
            0x04..=0x1D => b'A' as u16 + (u - 0x04),
            0x1E..=0x26 => b'1' as u16 + (u - 0x1E),
            0x27 => b'0' as u16,
            0x28 => 0x0D, // Enter / Entrée
            0x29 => 0x1B, // Escape / Échap
            0x2A => 0x08, // Backspace / Retour arrière
            0x2B => 0x09, // Tab / Tabulation
            0x2C => 0x20, // Space / Espace
            0x3A..=0x45 => 0x70 + (u - 0x3A), // F1..F12 / touches F1..F12
            0x4C => 0x2E, // Delete / Suppr
            0x4F => 0x27, // Right / Droite
            0x50 => 0x25, // Left / Gauche
            0x51 => 0x28, // Down / Bas
            0x52 => 0x26, // Up / Haut
            0x68..=0x73 => 0x7C + (u - 0x68), // F13..F24 / touches F13..F24
            0xE0 => 0xA2, // LCtrl / Ctrl gauche
            0xE1 => 0xA0, // LShift / Maj gauche
            0xE2 => 0xA4, // LAlt / Alt gauche
            0xE3 => 0x5B, // LGui / Cmd gauche
            0xE4 => 0xA3, // RCtrl / Ctrl droit
            0xE5 => 0xA1, // RShift / Maj droite
            0xE6 => 0xA5, // RAlt / Alt droit
            0xE7 => 0x5C, // RGui / Cmd droite
            _ => return None,
        })
    }
}
