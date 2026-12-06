//! Cross-platform audio session & output volume controller:
//! - **Windows**: Core Audio COM (`IMMDeviceEnumerator`, `ISimpleAudioVolume`, `IPolicyConfig`).
//! - **Linux**: PulseAudio / PipeWire (`pactl` sinks & sink-inputs, including default sink switching).
//! - **macOS**: native CoreAudio volume/mute (AppleScript as a fallback), per-app volume through process taps
//!   (`mac_audio`), `SwitchAudioSource` when installed.
//!
//! Contrôleur multiplateforme du volume des sessions et des sorties audio :
//! - **Windows** : COM Core Audio (`IMMDeviceEnumerator`, `ISimpleAudioVolume`, `IPolicyConfig`).
//! - **Linux** : PulseAudio / PipeWire (`pactl` sinks et sink-inputs, y compris le changement de sortie par défaut).
//! - **macOS** : volume/muet CoreAudio natif (AppleScript en secours), volume par appli via les prises audio
//!   (`mac_audio`), `SwitchAudioSource` lorsqu'il est installé.

use anyhow::Result;

use crate::config::TargetKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppSession {
    /// Lower-case executable / binary name.
    ///
    /// Nom de l'exécutable / du binaire en minuscules.
    pub exe: String,
    /// Display name (capitalised).
    ///
    /// Nom d'affichage (avec majuscule initiale).
    pub name: String,
}

/// Current volume state of a target.
///
/// État de volume actuel d'une cible.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VolumeState {
    pub level: f32,
    pub muted: bool,
}

pub fn pretty_exe(exe: &str) -> String {
    let stem = exe.strip_suffix(".exe").unwrap_or(exe);
    let mut c = stem.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => exe.to_string(),
    }
}

/// Read the volume of a target. `None` if it is not available (app not running, device unplugged).
///
/// Lit le volume d'une cible. `None` si elle n'est pas disponible (application fermée, périphérique débranché).
pub fn get_volume(kind: &TargetKind) -> Result<Option<VolumeState>> {
    imp::change_volume(kind, |s| s)
}

/// Add `delta` (−1..1) to a target's volume and return the new state.
///
/// Ajoute `delta` (−1..1) au volume d'une cible et renvoie le nouvel état.
pub fn adjust_volume(kind: &TargetKind, delta: f32) -> Result<Option<VolumeState>> {
    imp::change_volume(kind, |s| VolumeState { level: (s.level + delta).clamp(0.0, 1.0), ..s })
}

/// Toggle mute of a target.
///
/// Bascule l'état muet d'une cible.
#[allow(dead_code)]
pub fn toggle_mute(kind: &TargetKind) -> Result<Option<VolumeState>> {
    imp::change_volume(kind, |s| VolumeState { muted: !s.muted, ..s })
}

pub use imp::{apps_with_volumes, com_init, default_output_id, list_apps, list_outputs, set_default_output};

// =============================================================================================
// Windows implementation (Core Audio COM + IPolicyConfig) / Implémentation Windows (COM Core Audio + IPolicyConfig)
// =============================================================================================
#[cfg(windows)]
mod imp {
    use super::*;
    use anyhow::Context;
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use windows::core::{Interface, PWSTR};
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eMultimedia, eRender, AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2,
        IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    pub fn com_init() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
    }

    thread_local! {
        static ENUMERATOR: RefCell<Option<IMMDeviceEnumerator>> = const { RefCell::new(None) };
    }

    fn enumerator() -> Result<IMMDeviceEnumerator> {
        ENUMERATOR.with(|cell| {
            if let Some(e) = cell.borrow().as_ref() {
                return Ok(e.clone());
            }
            let e: IMMDeviceEnumerator =
                unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).context("MMDeviceEnumerator") }?;
            *cell.borrow_mut() = Some(e.clone());
            Ok(e)
        })
    }

    unsafe fn take_pwstr(p: PWSTR) -> String {
        unsafe {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as *const _));
            s
        }
    }

    fn device_id(d: &IMMDevice) -> Result<String> {
        unsafe { Ok(take_pwstr(d.GetId()?)) }
    }

    fn device_name(d: &IMMDevice) -> String {
        unsafe {
            let Ok(store) = d.OpenPropertyStore(STGM_READ) else { return "?".into() };
            let Ok(v) = store.GetValue(&PKEY_Device_FriendlyName) else { return "?".into() };
            match PropVariantToStringAlloc(&v) {
                Ok(p) => take_pwstr(p),
                Err(_) => "?".into(),
            }
        }
    }

    fn active_devices(e: &IMMDeviceEnumerator) -> Result<Vec<IMMDevice>> {
        unsafe {
            let col = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let n = col.GetCount()?;
            (0..n).map(|i| col.Item(i).map_err(Into::into)).collect()
        }
    }

    fn default_device(e: &IMMDeviceEnumerator) -> Result<IMMDevice> {
        unsafe { Ok(e.GetDefaultAudioEndpoint(eRender, eMultimedia)?) }
    }

    pub fn list_outputs() -> Result<Vec<OutputDevice>> {
        let e = enumerator()?;
        let def = default_device(&e).ok().and_then(|d| device_id(&d).ok());
        let mut v: Vec<OutputDevice> = active_devices(&e)?
            .iter()
            .filter_map(|d| {
                let id = device_id(d).ok()?;
                Some(OutputDevice { is_default: Some(&id) == def.as_ref(), name: device_name(d), id })
            })
            .collect();
        v.sort_by(|a, b| b.is_default.cmp(&a.is_default).then(a.name.cmp(&b.name)));
        Ok(v)
    }

    fn process_exe(pid: u32) -> Option<String> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
            let _ = CloseHandle(h);
            r.ok()?;
            let path = String::from_utf16_lossy(&buf[..len as usize]);
            Some(path.rsplit(['\\', '/']).next()?.to_ascii_lowercase())
        }
    }

    pub(super) fn exe_from_identifier(id: &str) -> Option<String> {
        let path = id.split('|').nth(1)?;
        let path = path.split("%b").next()?;
        let exe = path.rsplit(['\\', '/']).next()?.to_ascii_lowercase();
        exe.ends_with(".exe").then_some(exe)
    }

    fn sessions(e: &IMMDeviceEnumerator) -> Result<Vec<(String, ISimpleAudioVolume)>> {
        let mut out = Vec::new();
        for dev in active_devices(e)? {
            unsafe {
                let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                let Ok(list) = mgr.GetSessionEnumerator() else { continue };
                let n = list.GetCount().unwrap_or(0);
                for i in 0..n {
                    let Ok(ctl) = list.GetSession(i) else { continue };
                    if ctl.GetState().map(|s| s == AudioSessionStateExpired).unwrap_or(true) {
                        continue;
                    }
                    let Ok(ctl2) = ctl.cast::<IAudioSessionControl2>() else { continue };
                    if ctl2.IsSystemSoundsSession().0 == 0 {
                        continue;
                    }
                    let exe = ctl2
                        .GetProcessId()
                        .ok()
                        .filter(|&pid| pid != 0)
                        .and_then(process_exe)
                        .or_else(|| ctl2.GetSessionIdentifier().ok().and_then(|p| exe_from_identifier(&take_pwstr(p))));
                    let Some(exe) = exe else { continue };
                    let Ok(vol) = ctl.cast::<ISimpleAudioVolume>() else { continue };
                    out.push((exe, vol));
                }
            }
        }
        Ok(out)
    }

    pub fn list_apps() -> Result<Vec<AppSession>> {
        let e = enumerator()?;
        let mut m = BTreeMap::new();
        for (exe, _) in sessions(&e)? {
            m.entry(exe.clone()).or_insert_with(|| AppSession { name: pretty_exe(&exe), exe });
        }
        Ok(m.into_values().collect())
    }

    pub fn apps_with_volumes(exclude_exe: Option<&str>) -> Result<(Vec<AppSession>, Vec<(String, VolumeState)>)> {
        let e = enumerator()?;
        let mut apps = BTreeMap::new();
        let mut vols = BTreeMap::new();
        for (exe, vol) in sessions(&e)? {
            if exclude_exe == Some(exe.as_str()) {
                continue;
            }
            apps.entry(exe.clone())
                .or_insert_with(|| AppSession { name: pretty_exe(&exe), exe: exe.clone() });
            if !vols.contains_key(&exe) {
                if let (Ok(level), Ok(muted)) = unsafe { (vol.GetMasterVolume(), vol.GetMute()) } {
                    vols.insert(exe, VolumeState { level, muted: muted.as_bool() });
                }
            }
        }
        Ok((apps.into_values().collect(), vols.into_iter().collect()))
    }

    fn endpoint_for(e: &IMMDeviceEnumerator, kind: &TargetKind) -> Result<Option<IAudioEndpointVolume>> {
        let dev = match kind {
            TargetKind::DefaultOutput => Some(default_device(e)?),
            TargetKind::Output { id, .. } => {
                let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
                unsafe { e.GetDevice(windows::core::PCWSTR(wide.as_ptr())).ok() }
            }
            TargetKind::App { .. } => return Ok(None),
        };
        let Some(dev) = dev else { return Ok(None) };
        unsafe { Ok(Some(dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)?)) }
    }

    pub fn change_volume(kind: &TargetKind, f: impl Fn(VolumeState) -> VolumeState) -> Result<Option<VolumeState>> {
        let e = enumerator()?;
        unsafe {
            if let TargetKind::App { exe, .. } = kind {
                let vols: Vec<ISimpleAudioVolume> =
                    sessions(&e)?.into_iter().filter(|(x, _)| x == exe).map(|(_, v)| v).collect();
                let Some(first) = vols.first() else { return Ok(None) };
                let cur = VolumeState { level: first.GetMasterVolume()?, muted: first.GetMute()?.as_bool() };
                let new = f(cur);
                if new != cur {
                    for v in &vols {
                        v.SetMasterVolume(new.level, std::ptr::null())?;
                        v.SetMute(new.muted, std::ptr::null())?;
                    }
                }
                return Ok(Some(new));
            }
            let Some(ep) = endpoint_for(&e, kind)? else { return Ok(None) };
            let cur = VolumeState { level: ep.GetMasterVolumeLevelScalar()?, muted: ep.GetMute()?.as_bool() };
            let new = f(cur);
            if new.level != cur.level {
                ep.SetMasterVolumeLevelScalar(new.level, std::ptr::null())?;
            }
            if new.muted != cur.muted {
                ep.SetMute(new.muted, std::ptr::null())?;
            }
            Ok(Some(new))
        }
    }

    #[allow(non_snake_case, clippy::upper_case_acronyms)]
    mod policy {
        use std::ffi::c_void;
        use windows::core::{interface, IUnknown, IUnknown_Vtbl, GUID, HRESULT, PCWSTR};
        use windows::Win32::Media::Audio::ERole;

        pub const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

        #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
        pub unsafe trait IPolicyConfig: IUnknown {
            fn GetMixFormat(&self, id: PCWSTR, fmt: *mut *mut c_void) -> HRESULT;
            fn GetDeviceFormat(&self, id: PCWSTR, default: i32, fmt: *mut *mut c_void) -> HRESULT;
            fn ResetDeviceFormat(&self, id: PCWSTR) -> HRESULT;
            fn SetDeviceFormat(&self, id: PCWSTR, a: *mut c_void, b: *mut c_void) -> HRESULT;
            fn GetProcessingPeriod(&self, id: PCWSTR, default: i32, a: *mut i64, b: *mut i64) -> HRESULT;
            fn SetProcessingPeriod(&self, id: PCWSTR, a: *mut i64) -> HRESULT;
            fn GetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
            fn SetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
            fn GetPropertyValue(&self, id: PCWSTR, key: *const c_void, value: *mut c_void) -> HRESULT;
            fn SetPropertyValue(&self, id: PCWSTR, key: *const c_void, value: *mut c_void) -> HRESULT;
            fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
            fn SetEndpointVisibility(&self, id: PCWSTR, visible: i32) -> HRESULT;
        }

        pub unsafe fn set_default(pc: &IPolicyConfig, id: PCWSTR, role: ERole) -> windows::core::Result<()> {
            unsafe { pc.SetDefaultEndpoint(id, role).ok() }
        }
    }

    pub fn set_default_output(id: &str) -> Result<()> {
        use windows::Win32::Media::Audio::{eCommunications, eConsole};
        let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let pc: policy::IPolicyConfig =
                CoCreateInstance(&policy::CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL).context("PolicyConfig")?;
            for role in [eConsole, eMultimedia, eCommunications] {
                policy::set_default(&pc, windows::core::PCWSTR(wide.as_ptr()), role)?;
            }
        }
        Ok(())
    }

    pub fn default_output_id() -> Result<String> {
        let e = enumerator()?;
        device_id(&default_device(&e)?)
    }
}

// =============================================================================================
// Linux implementation (PulseAudio / PipeWire via `pactl`) / Implémentation Linux (PulseAudio / PipeWire via `pactl`)
// =============================================================================================
#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use anyhow::Context;
    use std::collections::BTreeMap;
    use std::process::Command;

    pub fn com_init() {}

    fn pactl(args: &[&str]) -> Result<String> {
        let out = Command::new("pactl")
            .env("LC_ALL", "C")
            .args(args)
            .output()
            .context("pactl introuvable (installe pulseaudio-utils / pipewire-pulse)")?;
        anyhow::ensure!(out.status.success(), "pactl {:?} a échoué", args);
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn parse_pct(line: &str) -> Option<f32> {
        let idx = line.find('%')?;
        let before = line[..idx].trim_end();
        let num_str: String = before
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        let pct: f32 = num_str.parse().ok()?;
        Some((pct / 100.0).clamp(0.0, 1.0))
    }

    pub fn default_output_id() -> Result<String> {
        Ok(pactl(&["get-default-sink"])?.trim().to_string())
    }

    struct SinkInfo {
        name: String,
        desc: String,
        vol: VolumeState,
    }

    fn list_sinks() -> Result<Vec<SinkInfo>> {
        let txt = pactl(&["list", "sinks"])?;
        let mut out = Vec::new();
        for block in txt.split("\nSink #") {
            let mut name = String::new();
            let mut desc = String::new();
            let mut muted = false;
            let mut level = 1.0f32;
            for line in block.lines() {
                let l = line.trim();
                if let Some(v) = l.strip_prefix("Name:") {
                    name = v.trim().to_string();
                } else if let Some(v) = l.strip_prefix("Description:") {
                    desc = v.trim().to_string();
                } else if let Some(v) = l.strip_prefix("Mute:") {
                    muted = v.trim().eq_ignore_ascii_case("yes");
                } else if l.starts_with("Volume:") {
                    if let Some(p) = parse_pct(l) {
                        level = p;
                    }
                }
            }
            if !name.is_empty() {
                if desc.is_empty() {
                    desc = name.clone();
                }
                out.push(SinkInfo { name, desc, vol: VolumeState { level, muted } });
            }
        }
        Ok(out)
    }

    struct SinkInput {
        idx: String,
        exe: String,
        name: String,
        vol: VolumeState,
    }

    fn list_sink_inputs() -> Result<Vec<SinkInput>> {
        let txt = pactl(&["list", "sink-inputs"])?;
        let mut out = Vec::new();
        for (bi, block) in txt.split("Sink Input #").enumerate() {
            if bi == 0 && !txt.starts_with("Sink Input #") {
                continue;
            }
            let mut lines = block.lines();
            let Some(first) = lines.next() else { continue };
            let idx = first.trim().to_string();
            let mut exe = String::new();
            let mut app_name = String::new();
            let mut muted = false;
            let mut level = 1.0f32;
            for line in lines {
                let l = line.trim();
                if let Some(v) = l.strip_prefix("Mute:") {
                    muted = v.trim().eq_ignore_ascii_case("yes");
                } else if l.starts_with("Volume:") {
                    if let Some(p) = parse_pct(l) {
                        level = p;
                    }
                } else if let Some(v) = l.strip_prefix("application.process.binary =") {
                    exe = v.trim().trim_matches('"').to_ascii_lowercase();
                } else if let Some(v) = l.strip_prefix("application.name =") {
                    app_name = v.trim().trim_matches('"').to_string();
                }
            }
            if exe.is_empty() && !app_name.is_empty() {
                exe = app_name.to_ascii_lowercase();
            }
            if !idx.is_empty() && !exe.is_empty() {
                let disp = if app_name.is_empty() { pretty_exe(&exe) } else { app_name };
                out.push(SinkInput { idx, exe, name: disp, vol: VolumeState { level, muted } });
            }
        }
        Ok(out)
    }

    pub fn list_outputs() -> Result<Vec<OutputDevice>> {
        let def = default_output_id().ok();
        let mut v: Vec<OutputDevice> = list_sinks()?
            .into_iter()
            .map(|s| OutputDevice {
                is_default: Some(&s.name) == def.as_ref(),
                id: s.name,
                name: s.desc,
            })
            .collect();
        v.sort_by(|a, b| b.is_default.cmp(&a.is_default).then(a.name.cmp(&b.name)));
        Ok(v)
    }

    pub fn list_apps() -> Result<Vec<AppSession>> {
        let mut m = BTreeMap::new();
        for si in list_sink_inputs()? {
            m.entry(si.exe.clone()).or_insert(AppSession { exe: si.exe, name: si.name });
        }
        Ok(m.into_values().collect())
    }

    pub fn apps_with_volumes(exclude_exe: Option<&str>) -> Result<(Vec<AppSession>, Vec<(String, VolumeState)>)> {
        let mut apps = BTreeMap::new();
        let mut vols = BTreeMap::new();
        for si in list_sink_inputs()? {
            if exclude_exe == Some(si.exe.as_str()) {
                continue;
            }
            apps.entry(si.exe.clone())
                .or_insert_with(|| AppSession { exe: si.exe.clone(), name: si.name });
            vols.entry(si.exe).or_insert(si.vol);
        }
        Ok((apps.into_values().collect(), vols.into_iter().collect()))
    }

    pub fn change_volume(kind: &TargetKind, f: impl Fn(VolumeState) -> VolumeState) -> Result<Option<VolumeState>> {
        match kind {
            TargetKind::App { exe, .. } => {
                let matches: Vec<SinkInput> =
                    list_sink_inputs()?.into_iter().filter(|s| &s.exe == exe).collect();
                let Some(first) = matches.first() else { return Ok(None) };
                let cur = first.vol;
                let new = f(cur);
                if new != cur {
                    let pct = format!("{}%", (new.level.clamp(0.0, 1.0) * 100.0).round() as i32);
                    let mute = if new.muted { "1" } else { "0" };
                    for m in &matches {
                        let _ = pactl(&["set-sink-input-volume", &m.idx, &pct]);
                        let _ = pactl(&["set-sink-input-mute", &m.idx, mute]);
                    }
                }
                Ok(Some(new))
            }
            TargetKind::DefaultOutput | TargetKind::Output { .. } => {
                let target_id = match kind {
                    TargetKind::DefaultOutput => "@DEFAULT_SINK@".to_string(),
                    TargetKind::Output { id, .. } => id.clone(),
                    TargetKind::App { .. } => unreachable!(),
                };
                let sinks = list_sinks()?;
                let resolved_name = if target_id == "@DEFAULT_SINK@" {
                    default_output_id().unwrap_or_default()
                } else {
                    target_id.clone()
                };
                let Some(sink) = sinks.iter().find(|s| s.name == resolved_name) else { return Ok(None) };
                let cur = sink.vol;
                let new = f(cur);
                if (new.level - cur.level).abs() > 0.001 {
                    let pct = format!("{}%", (new.level.clamp(0.0, 1.0) * 100.0).round() as i32);
                    pactl(&["set-sink-volume", &target_id, &pct])?;
                }
                if new.muted != cur.muted {
                    pactl(&["set-sink-mute", &target_id, if new.muted { "1" } else { "0" }])?;
                }
                Ok(Some(new))
            }
        }
    }

    pub fn set_default_output(id: &str) -> Result<()> {
        pactl(&["set-default-sink", id])?;
        Ok(())
    }
}

// =============================================================================================
// macOS implementation (AppleScript CoreAudio + optional SwitchAudioSource) / Implémentation macOS (AppleScript CoreAudio + SwitchAudioSource optionnel)
// =============================================================================================
#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use anyhow::Context;
    use std::process::Command;

    pub fn com_init() {}

    fn osascript(script: &str) -> Result<String> {
        let out = Command::new("osascript").args(["-e", script]).output().context("osascript")?;
        anyhow::ensure!(out.status.success(), "osascript a échoué");
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    pub fn default_output_id() -> Result<String> {
        // Same name as SwitchAudioSource prints, without starting a process (called on every knob notch).
        // Même nom que celui affiché par SwitchAudioSource, sans lancer de processus (appelé à chaque cran).
        if let Some(name) = ca::default_name() {
            return Ok(name);
        }
        if let Ok(out) = Command::new("SwitchAudioSource").args(["-c", "-t", "output"]).output() {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return Ok(s);
                }
            }
        }
        Ok("default".into())
    }

    pub fn list_outputs() -> Result<Vec<OutputDevice>> {
        let cur = default_output_id().unwrap_or_else(|_| "default".into());
        if let Ok(out) = Command::new("SwitchAudioSource").args(["-a", "-t", "output"]).output() {
            if out.status.success() {
                let txt = String::from_utf8_lossy(&out.stdout);
                let mut list: Vec<OutputDevice> = txt
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(|name| OutputDevice {
                        is_default: name == cur,
                        id: name.to_string(),
                        name: name.to_string(),
                    })
                    .collect();
                if !list.is_empty() {
                    list.sort_by(|a, b| b.is_default.cmp(&a.is_default).then(a.name.cmp(&b.name)));
                    return Ok(list);
                }
            }
        }
        Ok(vec![OutputDevice { id: "default".into(), name: "macOS Output".into(), is_default: true }])
    }

    pub fn list_apps() -> Result<Vec<AppSession>> {
        Ok(mac_audio::apps())
    }

    pub fn apps_with_volumes(_exclude_exe: Option<&str>) -> Result<(Vec<AppSession>, Vec<(String, VolumeState)>)> {
        let apps = mac_audio::apps();
        let vols = apps.iter().filter_map(|a| Some((a.exe.clone(), mac_audio::app_volume(&a.exe)?))).collect();
        Ok((apps, vols))
    }

    use crate::mac_audio::{self, ca};

    pub fn change_volume(kind: &TargetKind, f: impl Fn(VolumeState) -> VolumeState) -> Result<Option<VolumeState>> {
        match kind {
            TargetKind::App { exe, .. } => {
                let Some(cur) = mac_audio::app_volume(exe) else { return Ok(None) };
                if f(cur) == cur {
                    return Ok(Some(cur)); // just reading / simple lecture
                }
                mac_audio::set_app_volume(exe, f)
            }
            TargetKind::DefaultOutput | TargetKind::Output { .. } => {
                if let TargetKind::Output { id, .. } = kind {
                    if id != "default" {
                        let cur_id = default_output_id().unwrap_or_default();
                        if cur_id != *id {
                            return Ok(None);
                        }
                    }
                }
                if let Some((dev, level, muted)) = ca::read() {
                    let cur = VolumeState { level, muted };
                    let new = f(cur);
                    if (new.level - cur.level).abs() > 0.0005 && !ca::set_level(dev, new.level) {
                        // Device refused (e.g. no software volume): ask AppleScript for the same value.
                        // Le périphérique a refusé (par ex. pas de volume logiciel) : même valeur via AppleScript.
                        let v = (new.level.clamp(0.0, 1.0) * 100.0).round() as i32;
                        let _ = osascript(&format!("set volume output volume {v}"));
                    }
                    if new.muted != cur.muted && !ca::set_muted(dev, new.muted) {
                        let _ = osascript(&format!("set volume output muted {}", new.muted));
                    }
                    return Ok(Some(new));
                }
                let raw = osascript("set s to get volume settings\nreturn (output volume of s as string) & \",\" & (output muted of s as string)")?;
                let mut parts = raw.split(',');
                let vol_pct: f32 = parts.next().and_then(|s| s.trim().parse().ok()).unwrap_or(50.0);
                let muted = parts.next().is_some_and(|s| s.trim().eq_ignore_ascii_case("true"));
                let cur = VolumeState { level: (vol_pct / 100.0).clamp(0.0, 1.0), muted };
                let new = f(cur);
                if (new.level - cur.level).abs() > 0.005 {
                    let v = (new.level.clamp(0.0, 1.0) * 100.0).round() as i32;
                    let _ = osascript(&format!("set volume output volume {v}"));
                }
                if new.muted != cur.muted {
                    let m = if new.muted { "true" } else { "false" };
                    let _ = osascript(&format!("set volume output muted {m}"));
                }
                Ok(Some(new))
            }
        }
    }

    pub fn set_default_output(id: &str) -> Result<()> {
        if id == "default" {
            return Ok(());
        }
        let st = Command::new("SwitchAudioSource")
            .args(["-s", id, "-t", "output"])
            .status()
            .context("installe `brew install switchaudio-osx` pour changer de sortie audio sur macOS")?;
        anyhow::ensure!(st.success(), "SwitchAudioSource a refusé « {id} »");
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn identifier_parsing() {
        let id = r"{0.0.0.00000000}.{bf4d}|\Device\HarddiskVolume3\Program Files\Google\Chrome\Application\chrome.exe%b{00000000-0000-0000-0000-000000000000}";
        assert_eq!(super::imp::exe_from_identifier(id).as_deref(), Some("chrome.exe"));
        assert_eq!(super::imp::exe_from_identifier("{x}|#%b{y}"), None);
    }
}
