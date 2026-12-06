//! macOS audio through CoreAudio:
//! - volume and mute of the default output ([`ca`]);
//! - the apps that play sound ([`apps`]), each process tied to the app responsible for it (the browser
//!   for its audio helper, Safari for WebKit…);
//! - per-app volume ([`set_app_volume`]): macOS has no per-app volume API, so a Core Audio process tap
//!   (macOS 14.2+) mutes the app's own output and an IOProc plays the tapped sound again at the chosen
//!   gain on the default output. The tap only exists while the app is below 100 % or muted; it needs the
//!   "System Audio Recording" permission.
//!
//! Audio macOS via CoreAudio :
//! - volume et muet de la sortie par défaut ([`ca`]) ;
//! - les applis qui jouent du son ([`apps`]), chaque processus étant rattaché à l'appli qui en est
//!   responsable (le navigateur pour son processus audio, Safari pour WebKit…) ;
//! - volume par appli ([`set_app_volume`]) : macOS n'a pas d'API de volume par appli, donc une prise
//!   audio Core Audio (« process tap », macOS 14.2+) coupe la sortie propre de l'appli et un IOProc rejoue
//!   le son capté au gain choisi sur la sortie par défaut. La prise n'existe que tant que l'appli est sous
//!   100 % ou coupée ; elle demande l'autorisation « Enregistrement audio du système ».

use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Result};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, Message};
use objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication};
use objc2_core_audio::{
    AudioDeviceCreateIOProcID, AudioDeviceDestroyIOProcID, AudioDeviceIOProcID, AudioDeviceStart, AudioDeviceStop,
    AudioHardwareCreateAggregateDevice, AudioHardwareCreateProcessTap, AudioHardwareDestroyAggregateDevice,
    AudioHardwareDestroyProcessTap, CATapDescription, CATapMuteBehavior,
};
use objc2_core_audio_types::{AudioBuffer, AudioBufferList, AudioTimeStamp};
use objc2_core_foundation::CFDictionary;
use objc2_foundation::{NSArray, NSMutableArray, NSMutableDictionary, NSNumber, NSString};

use crate::audio::{AppSession, VolumeState};

/// Low-level CoreAudio property access.
///
/// Accès de bas niveau aux propriétés CoreAudio.
pub mod ca {
    use core_foundation_sys::base::CFRelease;
    use core_foundation_sys::string::{kCFStringEncodingUTF8, CFStringGetCString, CFStringRef};
    use std::ffi::c_void;

    pub type AudioObjectID = u32;
    type OSStatus = i32;

    #[repr(C)]
    pub struct Address {
        pub selector: u32,
        pub scope: u32,
        pub element: u32,
    }

    #[link(name = "CoreAudio", kind = "framework")]
    extern "C" {
        fn AudioObjectHasProperty(id: AudioObjectID, addr: *const Address) -> u8;
        fn AudioObjectIsPropertySettable(id: AudioObjectID, addr: *const Address, settable: *mut u8) -> OSStatus;
        fn AudioObjectGetPropertyDataSize(
            id: AudioObjectID,
            addr: *const Address,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: *mut u32,
        ) -> OSStatus;
        fn AudioObjectGetPropertyData(
            id: AudioObjectID,
            addr: *const Address,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: *mut u32,
            data: *mut c_void,
        ) -> OSStatus;
        fn AudioObjectSetPropertyData(
            id: AudioObjectID,
            addr: *const Address,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: u32,
            data: *const c_void,
        ) -> OSStatus;
    }

    pub const fn fourcc(s: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*s)
    }
    pub const SYSTEM_OBJECT: AudioObjectID = 1;
    const DEFAULT_OUTPUT: u32 = fourcc(b"dOut");
    pub const SCOPE_GLOBAL: u32 = fourcc(b"glob");
    pub const SCOPE_INPUT: u32 = fourcc(b"inpt");
    pub const SCOPE_OUTPUT: u32 = fourcc(b"outp");
    pub const ELEMENT_MAIN: u32 = 0;
    /// The volume the menu bar slider shows, covering every channel.
    ///
    /// Le volume affiché par le curseur de la barre des menus, sur tous les canaux.
    const VIRTUAL_MAIN_VOLUME: u32 = fourcc(b"vmvc");
    /// Per-channel fallback for devices without the virtual main volume.
    ///
    /// Repli par canal pour les périphériques sans volume principal virtuel.
    const VOLUME_SCALAR: u32 = fourcc(b"volm");
    const MUTE: u32 = fourcc(b"mute");
    const DEVICE_NAME: u32 = fourcc(b"name");
    const DEVICE_UID: u32 = fourcc(b"uid ");
    const STREAMS: u32 = fourcc(b"stm#");
    const PROCESS_LIST: u32 = fourcc(b"prs#");
    pub const PROCESS_PID: u32 = fourcc(b"ppid");
    pub const PROCESS_RUNNING_OUTPUT: u32 = fourcc(b"piro");

    pub const fn global(selector: u32) -> Address {
        Address { selector, scope: SCOPE_GLOBAL, element: ELEMENT_MAIN }
    }

    pub fn get<T: Copy + Default>(id: AudioObjectID, addr: &Address) -> Option<T> {
        let mut v = T::default();
        let mut size = std::mem::size_of::<T>() as u32;
        let st = unsafe {
            AudioObjectGetPropertyData(id, addr, 0, std::ptr::null(), &mut size, &mut v as *mut T as *mut c_void)
        };
        (st == 0).then_some(v)
    }

    fn set<T: Copy>(id: AudioObjectID, addr: &Address, v: T) -> bool {
        let mut settable = 0u8;
        let ok = unsafe { AudioObjectIsPropertySettable(id, addr, &mut settable) } == 0 && settable != 0;
        ok && unsafe {
            AudioObjectSetPropertyData(id, addr, 0, std::ptr::null(), std::mem::size_of::<T>() as u32, &v as *const T as *const c_void)
        } == 0
    }

    pub fn has(id: AudioObjectID, addr: &Address) -> bool {
        unsafe { AudioObjectHasProperty(id, addr) != 0 }
    }

    /// A CFString property (released here).
    ///
    /// Une propriété CFString (libérée ici).
    pub fn get_string(id: AudioObjectID, addr: &Address) -> Option<String> {
        let s: usize = get::<usize>(id, addr)?;
        if s == 0 {
            return None;
        }
        let s = s as CFStringRef;
        let mut buf = [0i8; 512];
        let ok = unsafe { CFStringGetCString(s, buf.as_mut_ptr(), buf.len() as _, kCFStringEncodingUTF8) } != 0;
        unsafe { CFRelease(s as *const c_void) };
        ok.then(|| unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().into_owned())
    }

    /// An array of object IDs (`prs#`, `stm#`…).
    ///
    /// Un tableau d'identifiants d'objets (`prs#`, `stm#`…).
    pub fn get_ids(id: AudioObjectID, addr: &Address) -> Vec<AudioObjectID> {
        let mut size = 0u32;
        if unsafe { AudioObjectGetPropertyDataSize(id, addr, 0, std::ptr::null(), &mut size) } != 0 || size == 0 {
            return Vec::new();
        }
        let mut v = vec![0 as AudioObjectID; size as usize / 4];
        let st = unsafe {
            AudioObjectGetPropertyData(id, addr, 0, std::ptr::null(), &mut size, v.as_mut_ptr() as *mut c_void)
        };
        if st != 0 {
            return Vec::new();
        }
        v.truncate(size as usize / 4);
        v
    }

    pub fn default_device() -> Option<AudioObjectID> {
        get::<AudioObjectID>(SYSTEM_OBJECT, &global(DEFAULT_OUTPUT)).filter(|&d| d != 0)
    }

    pub fn device_uid(dev: AudioObjectID) -> Option<String> {
        get_string(dev, &global(DEVICE_UID))
    }

    /// Number of input streams of a device (they come first in an aggregate's input buffers).
    ///
    /// Nombre de flux d'entrée d'un périphérique (ils viennent en premier dans les tampons d'entrée d'un
    /// agrégat).
    pub fn input_streams(dev: AudioObjectID) -> usize {
        get_ids(dev, &Address { selector: STREAMS, scope: SCOPE_INPUT, element: ELEMENT_MAIN }).len()
    }

    /// CoreAudio process objects (macOS 14+): every process that opened audio.
    ///
    /// Objets processus CoreAudio (macOS 14+) : chaque processus qui a ouvert l'audio.
    pub fn processes() -> Vec<AudioObjectID> {
        get_ids(SYSTEM_OBJECT, &global(PROCESS_LIST))
    }

    /// Volume addresses of a device: the virtual main volume, else main element, else channels 1 and 2.
    ///
    /// Adresses de volume d'un périphérique : volume principal virtuel, sinon élément principal, sinon
    /// canaux 1 et 2.
    fn volume_addrs(dev: AudioObjectID) -> Vec<Address> {
        let main = Address { selector: VIRTUAL_MAIN_VOLUME, scope: SCOPE_OUTPUT, element: ELEMENT_MAIN };
        if has(dev, &main) {
            return vec![main];
        }
        let main = Address { selector: VOLUME_SCALAR, scope: SCOPE_OUTPUT, element: ELEMENT_MAIN };
        if has(dev, &main) {
            return vec![main];
        }
        (1..=2)
            .map(|ch| Address { selector: VOLUME_SCALAR, scope: SCOPE_OUTPUT, element: ch })
            .filter(|a| has(dev, a))
            .collect()
    }

    /// Default output volume (0..1) and mute; `None` if CoreAudio cannot read it (then use AppleScript).
    ///
    /// Volume (0..1) et muet de la sortie par défaut ; `None` si CoreAudio ne peut pas le lire (on passe
    /// alors par AppleScript).
    pub fn read() -> Option<(AudioObjectID, f32, bool)> {
        let dev = default_device()?;
        let addrs = volume_addrs(dev);
        let first = addrs.first()?;
        let level = get::<f32>(dev, first)?;
        let mute = Address { selector: MUTE, scope: SCOPE_OUTPUT, element: ELEMENT_MAIN };
        let muted = has(dev, &mute) && get::<u32>(dev, &mute).is_some_and(|m| m != 0);
        Some((dev, level.clamp(0.0, 1.0), muted))
    }

    pub fn set_level(dev: AudioObjectID, level: f32) -> bool {
        let addrs = volume_addrs(dev);
        !addrs.is_empty() && addrs.iter().all(|a| set(dev, a, level.clamp(0.0, 1.0)))
    }

    pub fn set_muted(dev: AudioObjectID, muted: bool) -> bool {
        let mute = Address { selector: MUTE, scope: SCOPE_OUTPUT, element: ELEMENT_MAIN };
        has(dev, &mute) && set(dev, &mute, u32::from(muted))
    }

    /// Name of the default output (`kAudioDevicePropertyDeviceName`, as SwitchAudioSource lists it).
    ///
    /// Nom de la sortie par défaut (`kAudioDevicePropertyDeviceName`, tel que SwitchAudioSource l'affiche).
    pub fn default_name() -> Option<String> {
        let dev = default_device()?;
        let addr = global(DEVICE_NAME);
        let mut buf = [0u8; 256];
        let mut size = buf.len() as u32;
        let st = unsafe {
            AudioObjectGetPropertyData(dev, &addr, 0, std::ptr::null(), &mut size, buf.as_mut_ptr() as *mut c_void)
        };
        if st != 0 {
            return None;
        }
        let end = buf.iter().position(|&b| b == 0).unwrap_or(size as usize).min(buf.len());
        let name = String::from_utf8_lossy(&buf[..end]).trim().to_string();
        (!name.is_empty()).then_some(name)
    }
}

// ---------------------------------------------------------------------------------------------
// Apps that play sound / Applis qui jouent du son
// ---------------------------------------------------------------------------------------------

extern "C" {
    /// The process macOS holds responsible for `pid` (the app for its helpers), from libsystem.
    ///
    /// Le processus que macOS tient pour responsable de `pid` (l'appli pour ses processus d'aide), de
    /// libsystem.
    fn responsibility_get_pid_responsible_for_pid(pid: i32) -> i32;
}

/// An app and the CoreAudio process objects that belong to it.
///
/// Une appli et les objets processus CoreAudio qui lui appartiennent.
struct AppAudio {
    session: AppSession,
    objects: Vec<ca::AudioObjectID>,
    playing: bool,
}

/// How long an app stays listed after its sound stopped (a paused video keeps its place on the knob).
///
/// Durée pendant laquelle une appli reste listée après l'arrêt de son son (une vidéo en pause garde sa
/// place sur le potentiomètre).
const KEEP_LISTED: Duration = Duration::from_secs(10 * 60);

static LAST_PLAYED: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);

/// Every user-facing app that has audio processes, keyed by lower-case bundle ID.
///
/// Toutes les applis visibles qui ont des processus audio, indexées par identifiant de bundle en minuscules.
fn app_audio() -> Vec<AppAudio> {
    let me = std::process::id() as i32;
    let mut by_app: Vec<AppAudio> = Vec::new();
    for obj in ca::processes() {
        let Some(pid) = ca::get::<i32>(obj, &ca::global(ca::PROCESS_PID)).filter(|&p| p > 0) else { continue };
        let owner = match unsafe { responsibility_get_pid_responsible_for_pid(pid) } {
            p if p > 0 => p,
            _ => pid,
        };
        if pid == me || owner == me {
            continue;
        }
        let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(owner) else { continue };
        // Only apps with a Dock icon: daemons and system sounds are not "apps playing sound".
        // Seulement les applis avec une icône dans le Dock : démons et sons système ne sont pas des
        // « applis qui jouent du son ».
        if app.activationPolicy() != NSApplicationActivationPolicy::Regular {
            continue;
        }
        let Some(bundle) = app.bundleIdentifier() else { continue };
        let key = bundle.to_string().to_lowercase();
        let playing = ca::get::<u32>(obj, &ca::global(ca::PROCESS_RUNNING_OUTPUT)).is_some_and(|v| v != 0);
        match by_app.iter_mut().find(|a| a.session.exe == key) {
            Some(a) => {
                a.objects.push(obj);
                a.playing |= playing;
            }
            None => {
                let name = app.localizedName().map(|n| n.to_string()).unwrap_or_else(|| bundle.to_string());
                by_app.push(AppAudio { session: AppSession { exe: key, name }, objects: vec![obj], playing });
            }
        }
    }
    by_app
}

/// Apps that play sound now, played it in the last minutes, or have their volume changed by Deck.
///
/// Applis qui jouent du son, en ont joué ces dernières minutes, ou dont Deck a changé le volume.
pub fn apps() -> Vec<AppSession> {
    let now = Instant::now();
    let all = app_audio();
    let mut last = LAST_PLAYED.lock().unwrap_or_else(|e| e.into_inner());
    let last = last.get_or_insert_with(HashMap::new);
    for a in all.iter().filter(|a| a.playing) {
        last.insert(a.session.exe.clone(), now);
    }
    last.retain(|_, t| now.duration_since(*t) < KEEP_LISTED);
    let tapped: Vec<String> = taps().keys().cloned().collect();
    let mut out: Vec<AppSession> = all
        .into_iter()
        .filter(|a| last.contains_key(&a.session.exe) || tapped.contains(&a.session.exe))
        .map(|a| a.session)
        .collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

// ---------------------------------------------------------------------------------------------
// Per-app volume through process taps / Volume par appli via les prises audio
// ---------------------------------------------------------------------------------------------

/// State shared with the real-time IOProc (gain as f32 bits).
///
/// État partagé avec l'IOProc temps réel (gain en bits de f32).
struct Shared {
    target: AtomicU32,
    applied: AtomicU32,
    /// Input buffers of the aggregate that belong to the output device, before the tap's.
    ///
    /// Tampons d'entrée de l'agrégat appartenant au périphérique de sortie, avant ceux de la prise.
    skip_inputs: usize,
}

/// One running tap: the tap, the private aggregate device playing it back and its IOProc.
///
/// Une prise en cours : la prise, le périphérique agrégé privé qui la rejoue et son IOProc.
struct Tap {
    tap: ca::AudioObjectID,
    aggregate: ca::AudioObjectID,
    proc_id: AudioDeviceIOProcID,
    shared: Box<Shared>,
    objects: Vec<ca::AudioObjectID>,
    output_uid: String,
}

// SAFETY: the tap only holds plain IDs and a boxed state whose atomics are shared with CoreAudio's thread.
// SÉCURITÉ : la prise ne contient que des identifiants et un état en boîte dont les atomiques sont partagés
// avec le thread de CoreAudio.
unsafe impl Send for Tap {}

impl Drop for Tap {
    fn drop(&mut self) {
        unsafe {
            AudioDeviceStop(self.aggregate, self.proc_id);
            AudioDeviceDestroyIOProcID(self.aggregate, self.proc_id);
            AudioHardwareDestroyAggregateDevice(self.aggregate);
            AudioHardwareDestroyProcessTap(self.tap);
        }
    }
}

struct TapState {
    taps: HashMap<String, Tap>,
    /// Volume chosen per app (apps not listed are at 100 %).
    ///
    /// Volume choisi par appli (les applis absentes sont à 100 %).
    levels: HashMap<String, VolumeState>,
}

static TAPS: Mutex<Option<TapState>> = Mutex::new(None);

fn taps() -> HashMap<String, VolumeState> {
    let g = TAPS.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref().map(|s| s.levels.clone()).unwrap_or_default()
}

/// Perceived loudness → amplitude (a linear gain sounds too loud in the lower half).
///
/// Volume perçu → amplitude (un gain linéaire paraît trop fort dans la moitié basse).
fn gain_of(s: VolumeState) -> f32 {
    if s.muted {
        0.0
    } else {
        let l = s.level.clamp(0.0, 1.0);
        l * l
    }
}

/// The buffers of an AudioBufferList (`mBuffers` is declared with one element but holds `mNumberBuffers`).
///
/// Les tampons d'une AudioBufferList (`mBuffers` est déclaré avec un élément mais en contient
/// `mNumberBuffers`).
unsafe fn buffers<'a>(list: NonNull<AudioBufferList>) -> &'a mut [AudioBuffer] {
    let l = unsafe { &mut *list.as_ptr() };
    unsafe { std::slice::from_raw_parts_mut(l.mBuffers.as_mut_ptr(), l.mNumberBuffers as usize) }
}

/// Copy the tapped sound to the output, scaled by a gain ramped over the buffer (no clicks).
///
/// Copie le son capté vers la sortie, multiplié par un gain en rampe sur le tampon (sans clics).
unsafe extern "C-unwind" fn io_proc(
    _device: ca::AudioObjectID,
    _now: NonNull<AudioTimeStamp>,
    input: NonNull<AudioBufferList>,
    _input_time: NonNull<AudioTimeStamp>,
    output: NonNull<AudioBufferList>,
    _output_time: NonNull<AudioTimeStamp>,
    client: *mut c_void,
) -> i32 {
    let shared = unsafe { &*(client as *const Shared) };
    let target = f32::from_bits(shared.target.load(Ordering::Relaxed));
    let start = f32::from_bits(shared.applied.load(Ordering::Relaxed));
    let inputs = unsafe { buffers(input) };
    let tap_in = &inputs[shared.skip_inputs.min(inputs.len())..];
    // Tapped channels in order: (buffer, channel within it) / Canaux captés dans l'ordre : (tampon, canal).
    let tap_channels: u32 = tap_in.iter().map(|b| b.mNumberChannels).sum();
    let mut out_channel = 0u32;
    for ob in unsafe { buffers(output) } {
        let och = ob.mNumberChannels.max(1) as usize;
        if ob.mData.is_null() {
            out_channel += och as u32;
            continue;
        }
        let out = unsafe { std::slice::from_raw_parts_mut(ob.mData as *mut f32, ob.mDataByteSize as usize / 4) };
        let frames = out.len() / och;
        for c in 0..och {
            let src_channel = if tap_channels == 0 { None } else { Some((out_channel + c as u32) % tap_channels) };
            // Find the input buffer holding that channel / Tampon d'entrée qui contient ce canal.
            let src = src_channel.and_then(|mut sc| {
                for b in tap_in.iter() {
                    if sc < b.mNumberChannels {
                        if b.mData.is_null() {
                            return None;
                        }
                        let n = b.mDataByteSize as usize / 4;
                        let data = unsafe { std::slice::from_raw_parts(b.mData as *const f32, n) };
                        return Some((data, b.mNumberChannels as usize, sc as usize));
                    }
                    sc -= b.mNumberChannels;
                }
                None
            });
            for f in 0..frames {
                let g = start + (target - start) * (f + 1) as f32 / frames as f32;
                out[f * och + c] = match src {
                    Some((data, ich, ic)) => data.get(f * ich + ic).copied().unwrap_or(0.0) * g,
                    None => 0.0,
                };
            }
        }
        out_channel += och as u32;
    }
    shared.applied.store(target.to_bits(), Ordering::Relaxed);
    0
}

fn as_obj<T: Message>(o: &T) -> &AnyObject {
    // SAFETY: every Objective-C object is an AnyObject / tout objet Objective-C est un AnyObject.
    unsafe { &*(o as *const T as *const AnyObject) }
}

impl Tap {
    fn start(objects: &[ca::AudioObjectID], gain: f32) -> Result<Tap> {
        let output = ca::default_device().ok_or_else(|| anyhow!("pas de sortie audio par défaut"))?;
        let output_uid = ca::device_uid(output).ok_or_else(|| anyhow!("UID de la sortie audio introuvable"))?;
        let ids: Vec<Retained<NSNumber>> = objects.iter().map(|&o| NSNumber::new_u32(o)).collect();
        let ids = NSArray::from_retained_slice(&ids);
        let desc = unsafe { CATapDescription::initStereoMixdownOfProcesses(CATapDescription::alloc(), &ids) };
        unsafe {
            desc.setPrivate(true);
            desc.setMuteBehavior(CATapMuteBehavior::MutedWhenTapped);
            desc.setName(&NSString::from_str("Deck"));
        }
        let tap_uid = unsafe { desc.UUID() }.UUIDString().to_string();
        let mut tap: ca::AudioObjectID = 0;
        let st = unsafe { AudioHardwareCreateProcessTap(Some(&desc), &mut tap) };
        if st != 0 || tap == 0 {
            bail!("création de la prise audio refusée ({st})");
        }

        let key = |s: &std::ffi::CStr| NSString::from_str(&s.to_string_lossy());
        let sub = NSMutableDictionary::<NSString, AnyObject>::new();
        sub.insert(&*key(objc2_core_audio::kAudioSubDeviceUIDKey), as_obj(&*NSString::from_str(&output_uid)));
        let tap_entry = NSMutableDictionary::<NSString, AnyObject>::new();
        tap_entry.insert(&*key(objc2_core_audio::kAudioSubTapUIDKey), as_obj(&*NSString::from_str(&tap_uid)));
        tap_entry.insert(&*key(objc2_core_audio::kAudioSubTapDriftCompensationKey), as_obj(&*NSNumber::new_bool(true)));
        let subs = NSMutableArray::<AnyObject>::new();
        subs.addObject(as_obj(&*sub));
        let tap_list = NSMutableArray::<AnyObject>::new();
        tap_list.addObject(as_obj(&*tap_entry));
        let agg = NSMutableDictionary::<NSString, AnyObject>::new();
        let uid = format!("deck-tap-{tap_uid}");
        agg.insert(&*key(objc2_core_audio::kAudioAggregateDeviceUIDKey), as_obj(&*NSString::from_str(&uid)));
        agg.insert(&*key(objc2_core_audio::kAudioAggregateDeviceNameKey), as_obj(&*NSString::from_str("Deck")));
        agg.insert(&*key(objc2_core_audio::kAudioAggregateDeviceIsPrivateKey), as_obj(&*NSNumber::new_bool(true)));
        agg.insert(&*key(objc2_core_audio::kAudioAggregateDeviceIsStackedKey), as_obj(&*NSNumber::new_bool(false)));
        agg.insert(&*key(objc2_core_audio::kAudioAggregateDeviceTapAutoStartKey), as_obj(&*NSNumber::new_bool(true)));
        agg.insert(&*key(objc2_core_audio::kAudioAggregateDeviceMainSubDeviceKey), as_obj(&*NSString::from_str(&output_uid)));
        agg.insert(&*key(objc2_core_audio::kAudioAggregateDeviceSubDeviceListKey), as_obj(&*subs));
        agg.insert(&*key(objc2_core_audio::kAudioAggregateDeviceTapListKey), as_obj(&*tap_list));
        // SAFETY: NSDictionary and CFDictionary are toll-free bridged / NSDictionary et CFDictionary sont
        // interchangeables (« toll-free bridged »).
        let cf: &CFDictionary = unsafe { &*(Retained::as_ptr(&agg) as *const CFDictionary) };
        let mut aggregate: ca::AudioObjectID = 0;
        let st = unsafe { AudioHardwareCreateAggregateDevice(cf, NonNull::from(&mut aggregate)) };
        if st != 0 || aggregate == 0 {
            unsafe { AudioHardwareDestroyProcessTap(tap) };
            bail!("création du périphérique agrégé refusée ({st})");
        }

        let shared = Box::new(Shared {
            target: AtomicU32::new(gain.to_bits()),
            applied: AtomicU32::new(gain.to_bits()),
            skip_inputs: ca::input_streams(output),
        });
        let mut proc_id: AudioDeviceIOProcID = None;
        let st = unsafe {
            AudioDeviceCreateIOProcID(
                aggregate,
                Some(io_proc),
                &*shared as *const Shared as *mut c_void,
                NonNull::from(&mut proc_id),
            )
        };
        if st != 0 || proc_id.is_none() {
            unsafe {
                AudioHardwareDestroyAggregateDevice(aggregate);
                AudioHardwareDestroyProcessTap(tap);
            }
            bail!("IOProc refusé ({st})");
        }
        let tap = Tap { tap, aggregate, proc_id, shared, objects: objects.to_vec(), output_uid };
        let st = unsafe { AudioDeviceStart(aggregate, proc_id) };
        if st != 0 {
            bail!("démarrage de la prise audio refusé ({st})");
        }
        Ok(tap)
    }
}

/// Volume of an app (100 % unless Deck changed it); `None` if it has no audio process any more.
///
/// Volume d'une appli (100 % sauf si Deck l'a changé) ; `None` si elle n'a plus de processus audio.
pub fn app_volume(key: &str) -> Option<VolumeState> {
    app_audio().iter().any(|a| a.session.exe == key).then(|| {
        taps().get(key).copied().unwrap_or(VolumeState { level: 1.0, muted: false })
    })
}

/// Change an app's volume. Starts, updates or removes its tap (100 % and not muted = no tap at all).
///
/// Change le volume d'une appli. Démarre, met à jour ou retire sa prise (100 % et pas coupée = aucune
/// prise).
pub fn set_app_volume(key: &str, f: impl Fn(VolumeState) -> VolumeState) -> Result<Option<VolumeState>> {
    let Some(app) = app_audio().into_iter().find(|a| a.session.exe == key) else { return Ok(None) };
    let mut guard = TAPS.lock().unwrap_or_else(|e| e.into_inner());
    let st = guard.get_or_insert_with(|| TapState { taps: HashMap::new(), levels: HashMap::new() });
    let cur = st.levels.get(key).copied().unwrap_or(VolumeState { level: 1.0, muted: false });
    let new = f(cur);
    if new.level >= 0.999 && !new.muted {
        st.taps.remove(key);
        st.levels.remove(key);
        return Ok(Some(VolumeState { level: 1.0, muted: false }));
    }
    let gain = gain_of(new);
    let output_uid = ca::default_device().and_then(ca::device_uid).unwrap_or_default();
    let mut objects = app.objects.clone();
    objects.sort_unstable();
    let reuse = st.taps.get(key).is_some_and(|t| t.objects == objects && t.output_uid == output_uid);
    if reuse {
        st.taps[key].shared.target.store(gain.to_bits(), Ordering::Relaxed);
    } else {
        // New helper process or another output: build the tap again.
        // Nouveau processus d'aide ou autre sortie : on recrée la prise.
        st.taps.remove(key);
        if !permission::granted() {
            bail!(crate::tr!(
                "Autorise Deck dans Réglages Système → Confidentialité et sécurité → Enregistrement de l'écran et de l'audio du système (rubrique « Audio du système uniquement »), pour régler le volume de chaque appli.",
                "Allow Deck in System Settings → Privacy & Security → Screen & System Audio Recording (“System Audio Recording Only”) to set each app's volume."
            ));
        }
        st.taps.insert(key.to_string(), Tap::start(&objects, gain)?);
    }
    st.levels.insert(key.to_string(), new);
    Ok(Some(new))
}

/// "System Audio Recording" permission (TCC `kTCCServiceAudioCapture`). macOS has no public call to read
/// it; the private TCC framework is what Apple's own sample code uses. Without it a tap delivers silence,
/// so the app would go quiet: check first, and ask once.
///
/// Autorisation « Enregistrement audio du système » (TCC `kTCCServiceAudioCapture`). macOS n'a pas d'appel
/// public pour la lire ; le framework privé TCC est celui qu'utilise l'exemple d'Apple. Sans elle, une prise
/// ne livre que du silence et l'appli deviendrait muette : on vérifie d'abord, et on demande une fois.
mod permission {
    use block2::RcBlock;
    use core_foundation_sys::base::{kCFAllocatorDefault, CFRelease};
    use core_foundation_sys::string::{CFStringCreateWithCString, CFStringRef};
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};

    type Preflight = unsafe extern "C" fn(CFStringRef, *const c_void) -> i32;
    type Request = unsafe extern "C" fn(CFStringRef, *const c_void, *const block2::Block<dyn Fn(u8)>);

    static ASKED: AtomicBool = AtomicBool::new(false);

    fn symbol(name: &[u8]) -> *mut c_void {
        unsafe {
            let lib = libc::dlopen(c"/System/Library/PrivateFrameworks/TCC.framework/Versions/A/TCC".as_ptr(), libc::RTLD_NOW);
            if lib.is_null() {
                return std::ptr::null_mut();
            }
            libc::dlsym(lib, name.as_ptr() as *const _)
        }
    }

    pub fn granted() -> bool {
        let preflight = symbol(b"TCCAccessPreflight\0");
        if preflight.is_null() {
            return true; // cannot tell: let macOS decide / impossible à savoir : macOS décidera
        }
        let service = unsafe { CFStringCreateWithCString(kCFAllocatorDefault, c"kTCCServiceAudioCapture".as_ptr(), 0x0800_0100) };
        let status = unsafe { std::mem::transmute::<*mut c_void, Preflight>(preflight)(service, std::ptr::null()) };
        let ok = status == 0;
        if !ok && !ASKED.swap(true, Ordering::SeqCst) {
            let request = symbol(b"TCCAccessRequest\0");
            if !request.is_null() {
                let done = RcBlock::new(|_granted: u8| {});
                unsafe { std::mem::transmute::<*mut c_void, Request>(request)(service, std::ptr::null(), &*done) };
            }
        }
        unsafe { CFRelease(service as *const c_void) };
        ok
    }
}
