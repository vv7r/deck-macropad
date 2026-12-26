//! Finding the deck and writing programming packets to its vendor HID interface (MI_00).
//!
//! Détection du deck et écriture des paquets de programmation sur son interface HID constructeur (MI_00).

use std::ffi::c_void;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use hidapi::{DeviceInfo, HidApi};
#[cfg(windows)]
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HidD_FreePreparsedData, HidD_GetPreparsedData, HidP_GetButtonCaps, HidP_GetCaps,
    HidP_GetValueCaps, HidP_Output, HIDP_BUTTON_CAPS, HIDP_CAPS, HIDP_STATUS_SUCCESS,
    HIDP_VALUE_CAPS, PHIDP_PREPARSED_DATA,
};
#[cfg(windows)]
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_SHARING_VIOLATION, INVALID_HANDLE_VALUE};
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};

use crate::protocol::{Packet, PACKET_LEN};

pub const DECK_VID: u16 = 0x1189;
pub const DECK_PID: u16 = 0x8840;
/// Interface used for programming.
///
/// Interface utilisée pour la programmation.
pub const PROGRAM_INTERFACE: i32 = 0;

/// Report lengths and IDs of one HID collection.
///
/// Longueurs et identifiants des rapports d'une collection HID.
#[derive(Debug, Clone, Default)]
pub struct HidCaps {
    pub usage_page: u16,
    pub usage: u16,
    pub input_len: u16,
    pub output_len: u16,
    pub feature_len: u16,
    /// Report IDs declared for output reports (empty = no IDs).
    ///
    /// Identifiants de rapport déclarés en sortie (vide = pas d'identifiants).
    pub output_report_ids: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct Collection {
    pub path: String,
    pub interface: i32,
    pub usage_page: u16,
    pub usage: u16,
    pub product: String,
    pub manufacturer: String,
    pub serial: String,
    pub release: u16,
    pub caps: Result<HidCaps, String>,
}

impl Collection {
    pub fn is_program_interface(&self) -> bool {
        self.interface == PROGRAM_INTERFACE
    }

    pub fn describe_usage(&self) -> &'static str {
        match (self.usage_page, self.usage) {
            (0x01, 0x06) => crate::tr!("Clavier", "Keyboard"),
            (0x01, 0x02) => crate::tr!("Souris", "Mouse"),
            (0x01, 0x80) => crate::tr!("Contrôle système", "System control"),
            (0x0C, 0x01) => crate::tr!("Multimédia (consumer)", "Media (consumer)"),
            (p, _) if p >= 0xFF00 => crate::tr!("Fournisseur (programmation)", "Vendor (programming)"),
            _ => crate::tr!("Autre", "Other"),
        }
    }
}

/// How programming packets are framed for `hid_write`.
///
/// Encapsulation des paquets de programmation pour `hid_write`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteMode {
    /// Pick from the output caps (report ID 3 declared -> as-is, else 0x00 prefix).
    ///
    /// Choix automatique selon les capacités de sortie (report ID 3 déclaré -> tel quel, sinon préfixe 0x00).
    Auto,
    /// The leading 0x03 is used as the report ID; send the 64 bytes as-is.
    ///
    /// L'octet initial 0x03 sert de report ID ; les 64 octets sont envoyés tels quels.
    ReportId3,
    /// No report IDs: prefix with 0x00, then the 64 bytes.
    ///
    /// Sans report ID : préfixe 0x00 suivi des 64 octets.
    PrefixZero,
}

impl WriteMode {
    pub const ALL: [WriteMode; 3] = [WriteMode::Auto, WriteMode::ReportId3, WriteMode::PrefixZero];
    pub fn label(self) -> &'static str {
        match self {
            WriteMode::Auto => crate::tr!("Auto (selon les caps)", "Auto (from caps)"),
            WriteMode::ReportId3 => "0x03 = report ID",
            WriteMode::PrefixZero => crate::tr!("Préfixe 0x00", "0x00 prefix"),
        }
    }
}

pub fn new_api() -> Result<HidApi> {
    HidApi::new().map_err(|e| anyhow!("hidapi: {e}"))
}

/// All HID collections of the deck currently plugged in.
///
/// Toutes les collections HID du deck actuellement branché.
pub fn enumerate(api: &mut HidApi) -> Result<Vec<Collection>> {
    api.refresh_devices().map_err(|e| anyhow!("hidapi refresh: {e}"))?;
    let mut v: Vec<Collection> = api
        .device_list()
        .filter(|d| d.vendor_id() == DECK_VID && d.product_id() == DECK_PID)
        .map(collection_from)
        .collect();
    v.sort_by(|a, b| (a.interface, &a.path).cmp(&(b.interface, &b.path)));
    Ok(v)
}

fn collection_from(d: &DeviceInfo) -> Collection {
    let path = d.path().to_string_lossy().into_owned();
    Collection {
        caps: read_caps(&path),
        path,
        interface: d.interface_number(),
        usage_page: d.usage_page(),
        usage: d.usage(),
        product: d.product_string().unwrap_or("").to_string(),
        manufacturer: d.manufacturer_string().unwrap_or("").to_string(),
        serial: d.serial_number().unwrap_or("").to_string(),
        release: d.release_number(),
    }
}

/// Read the report lengths and output report IDs of a HID path (opened without access rights,
/// which works even for keyboards and mice on Windows).
///
/// Lit les longueurs de rapports et les report IDs de sortie d'un chemin HID (ouvert sans droits
/// d'accès, ce qui fonctionne même pour les claviers et souris sous Windows).
#[cfg(windows)]
pub fn read_caps(path: &str) -> Result<HidCaps, String> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let h = CreateFileW(
            wide.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if h == INVALID_HANDLE_VALUE {
            return Err(crate::trf!("ouverture : {}", "open: {}", std::io::Error::last_os_error()));
        }
        let mut pp: PHIDP_PREPARSED_DATA = std::mem::zeroed();
        if !HidD_GetPreparsedData(h, &mut pp) {
            CloseHandle(h);
            return Err(crate::tr!("HidD_GetPreparsedData a échoué", "HidD_GetPreparsedData failed").into());
        }
        let mut caps: HIDP_CAPS = std::mem::zeroed();
        let st = HidP_GetCaps(pp, &mut caps);
        let mut out = HidCaps::default();
        if st == HIDP_STATUS_SUCCESS {
            out.usage_page = caps.UsagePage;
            out.usage = caps.Usage;
            out.input_len = caps.InputReportByteLength;
            out.output_len = caps.OutputReportByteLength;
            out.feature_len = caps.FeatureReportByteLength;
            let mut ids = Vec::new();
            if caps.NumberOutputValueCaps > 0 {
                let mut n = caps.NumberOutputValueCaps;
                let mut vc: Vec<HIDP_VALUE_CAPS> = vec![std::mem::zeroed(); n as usize];
                if HidP_GetValueCaps(HidP_Output, vc.as_mut_ptr(), &mut n, pp) == HIDP_STATUS_SUCCESS {
                    ids.extend(vc[..n as usize].iter().map(|c| c.ReportID));
                }
            }
            if caps.NumberOutputButtonCaps > 0 {
                let mut n = caps.NumberOutputButtonCaps;
                let mut bc: Vec<HIDP_BUTTON_CAPS> = vec![std::mem::zeroed(); n as usize];
                if HidP_GetButtonCaps(HidP_Output, bc.as_mut_ptr(), &mut n, pp) == HIDP_STATUS_SUCCESS {
                    ids.extend(bc[..n as usize].iter().map(|c| c.ReportID));
                }
            }
            ids.sort_unstable();
            ids.dedup();
            ids.retain(|&i| i != 0);
            out.output_report_ids = ids;
        }
        HidD_FreePreparsedData(pp);
        CloseHandle(h);
        if st != HIDP_STATUS_SUCCESS {
            return Err(format!("HidP_GetCaps: 0x{st:08X}"));
        }
        Ok(out)
    }
}

#[cfg(not(windows))]
pub fn read_caps(_path: &str) -> Result<HidCaps, String> {
    // On Linux (hidraw) and macOS (IOHIDDevice), report ID 0x03 is sent directly as byte 0 of the
    // 64-byte programming packet.
    //
    // Sous Linux (hidraw) et macOS (IOHIDDevice), le report ID 0x03 est envoyé directement comme
    // octet 0 du paquet de programmation de 64 octets.
    Ok(HidCaps {
        output_len: PACKET_LEN as u16,
        output_report_ids: vec![0x03],
        ..Default::default()
    })
}

/// Resolve `Auto` against the caps of the programming collection.
///
/// Résout le mode `Auto` selon les capacités de la collection de programmation.
pub fn resolve_mode(mode: WriteMode, caps: Option<&HidCaps>) -> WriteMode {
    match mode {
        WriteMode::Auto => match caps {
            Some(c) if c.output_report_ids.contains(&0x03) => WriteMode::ReportId3,
            Some(c) if !c.output_report_ids.is_empty() => WriteMode::ReportId3,
            Some(c) if c.output_len as usize > PACKET_LEN => WriteMode::PrefixZero,
            _ => WriteMode::ReportId3,
        },
        m => m,
    }
}

/// Frame one packet for `hid_write`, padded to the output report length when known.
///
/// Formate un paquet pour `hid_write`, complété de zéros jusqu'à la longueur du rapport de sortie si connue.
pub fn frame(packet: &Packet, mode: WriteMode, output_len: Option<usize>) -> Vec<u8> {
    let mut buf = match mode {
        WriteMode::PrefixZero => {
            let mut b = Vec::with_capacity(PACKET_LEN + 1);
            b.push(0);
            b.extend_from_slice(packet);
            b
        }
        _ => packet.to_vec(),
    };
    if let Some(len) = output_len {
        if len > buf.len() {
            buf.resize(len, 0);
        }
    }
    buf
}

/// Result of a write session, for logging.
///
/// Résultat d'une session d'écriture, pour le journal.
#[derive(Debug, Clone)]
pub struct WriteLog {
    pub mode: WriteMode,
    pub lines: Vec<String>,
}

/// The deck's programming interface (MI_00). macOS does not always report USB interface numbers:
/// fall back on the vendor-defined collection (usage page 0xFF00 and up).
///
/// Interface de programmation du deck (MI_00). macOS ne fournit pas toujours le numéro d'interface USB :
/// repli sur la collection propre au constructeur (usage page 0xFF00 et au-delà).
pub fn find_program_interface(api: &HidApi) -> Result<&hidapi::DeviceInfo> {
    let deck = || api.device_list().filter(|d| d.vendor_id() == DECK_VID && d.product_id() == DECK_PID);
    deck()
        .find(|d| d.interface_number() == PROGRAM_INTERFACE)
        .or_else(|| deck().find(|d| d.usage_page() >= 0xFF00))
        .ok_or_else(|| {
            anyhow!(crate::tr!(
                "interface de programmation (MI_00) introuvable : deck débranché ?",
                "programming interface (MI_00) not found: is the deck unplugged?"
            ))
        })
}

/// Whether another program has the programming interface open: Windows then refuses to open it for this
/// program alone. Handles of this very program count too, so close them first. There is no such test on
/// the other systems, where the answer is always yes.
///
/// Dit si un autre programme a ouvert l'interface de programmation : Windows refuse alors de l'ouvrir pour
/// ce programme seul. Les accès de ce programme comptent aussi, il faut donc les fermer avant. Ce test
/// n'existe pas sur les autres systèmes, où la réponse est toujours oui.
#[cfg(windows)]
pub fn opened_elsewhere(api: &HidApi) -> bool {
    let Ok(info) = find_program_interface(api) else { return false };
    let wide: Vec<u16> = info.path().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let h = CreateFileW(wide.as_ptr(), 0, 0, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut());
        if h == INVALID_HANDLE_VALUE {
            return GetLastError() == ERROR_SHARING_VIOLATION;
        }
        CloseHandle(h);
    }
    false
}

#[cfg(not(windows))]
pub fn opened_elsewhere(_api: &HidApi) -> bool {
    true
}

#[cfg(target_os = "macos")]
extern "C" {
    fn deck_hid_set_idle(vid: u16, pid: u16, interface_number: u8) -> i32;
}

/// macOS: let the firmware answer on the programming interface. Its USB stack (JieLi custom_hid) only
/// sends input reports after the host's HID SET_IDLE request, which Windows sends at enumeration but macOS
/// does not for vendor interfaces: without it, commands arrive yet every answer (03 FA 20) is dropped and
/// the custom firmware looks absent. Sent once per plug-in (the hidapi path changes when the deck is
/// plugged again), since the firmware also resets the interface's endpoints on SET_IDLE. No-op elsewhere.
///
/// macOS : permet au firmware de répondre sur l'interface de programmation. Sa pile USB (JieLi custom_hid)
/// n'envoie de rapports d'entrée qu'après la requête HID SET_IDLE de l'hôte, que Windows envoie à
/// l'énumération mais que macOS n'envoie pas aux interfaces constructeur : sans elle, les commandes
/// arrivent mais chaque réponse (03 FA 20) est perdue et le firmware perso semble absent. Envoyée une fois
/// par branchement (le chemin hidapi change quand le deck est rebranché), car le firmware réinitialise
/// aussi les endpoints de l'interface sur SET_IDLE. Sans effet ailleurs.
#[cfg(target_os = "macos")]
pub fn enable_program_replies(info: &DeviceInfo) {
    use std::sync::Mutex;
    static DONE_FOR: Mutex<Option<std::ffi::CString>> = Mutex::new(None);
    let mut done = DONE_FOR.lock().unwrap_or_else(|e| e.into_inner());
    if done.as_deref() == Some(info.path()) {
        return;
    }
    let r = unsafe { deck_hid_set_idle(DECK_VID, DECK_PID, PROGRAM_INTERFACE as u8) };
    if r > 0 {
        log::info!("SET_IDLE envoyé à l'interface de programmation ({r} deck(s))");
        *done = Some(info.path().to_owned());
    } else {
        log::warn!("SET_IDLE vers l'interface de programmation refusé : 0x{:08X}", r as u32);
    }
}

#[cfg(not(target_os = "macos"))]
pub fn enable_program_replies(_info: &DeviceInfo) {}

/// Open the programming collection and write packets in order.
///
/// Ouvre la collection de programmation et écrit les paquets dans l'ordre.
pub fn write_packets(api: &HidApi, packets: &[Packet], mode: WriteMode) -> Result<WriteLog> {
    let target = find_program_interface(api)?;
    let path = target.path().to_string_lossy().into_owned();
    let caps = read_caps(&path).ok();
    let mode = resolve_mode(mode, caps.as_ref());
    let out_len = caps.as_ref().map(|c| c.output_len as usize).filter(|&l| l > 0);
    let dev = target.open_device(api).with_context(|| crate::trf!("ouverture de {path}", "opening {path}"))?;
    let mut lines = Vec::new();
    for p in packets {
        let buf = frame(p, mode, out_len);
        match dev.write(&buf) {
            Ok(n) => lines.push(crate::trf!("→ {} ({} o écrits)", "→ {} ({} bytes written)", crate::protocol::hex_trimmed(p), n)),
            Err(e) => {
                lines.push(format!("✗ {} : {e}", crate::protocol::hex_trimmed(p)));
                bail!(
                    "{}",
                    crate::trf!("écriture refusée ({}) : {e}\n{}", "write refused ({}): {e}\n{}", mode.label(), lines.join("\n"))
                );
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    Ok(WriteLog { mode, lines })
}

#[allow(dead_code)]
fn _assert_ptr_sizes(_: *mut c_void) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framing() {
        let mut p = [0u8; PACKET_LEN];
        p[0] = 3;
        p[1] = 0xfe;
        assert_eq!(frame(&p, WriteMode::ReportId3, Some(64)).len(), 64);
        let b = frame(&p, WriteMode::PrefixZero, Some(65));
        assert_eq!(b.len(), 65);
        assert_eq!(&b[..3], &[0, 3, 0xfe]);
        let caps = HidCaps { output_len: 65, ..Default::default() };
        assert_eq!(resolve_mode(WriteMode::Auto, Some(&caps)), WriteMode::PrefixZero);
        let caps = HidCaps { output_len: 64, output_report_ids: vec![3], ..Default::default() };
        assert_eq!(resolve_mode(WriteMode::Auto, Some(&caps)), WriteMode::ReportId3);
    }
}
