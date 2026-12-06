//! On-screen overlay shown when a knob is used or a profile switches:
//! - **Windows**: native GDI layered window (`UpdateLayeredWindow`, per-pixel alpha, click-through).
//! - **Linux & macOS**: lightweight on-demand `--osd` borderless transparent topmost window fed via
//!   Unix datagram socket, exiting automatically after fade-out (`0 MB` idle RAM).
//!
//! Bandeau à l'écran affiché lorsqu'un potentiomètre est tourné ou qu'un profil change :
//! - **Windows** : fenêtre GDI native en couches (`UpdateLayeredWindow`, transparence par pixel, traversée des clics).
//! - **Linux et macOS** : fenêtre légère sans bordure, transparente et au premier plan lancée à la demande (`--osd`),
//!   alimentée par socket datagramme Unix et se fermant automatiquement après le fondu (`0 Mo` de RAM au repos).

use crate::config::{OverlayConfig, Rgb};

/// What the overlay shows.
///
/// Contenu affiché par le bandeau.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayContent {
    pub title: String,
    pub subtitle: String,
    /// Volume 0..1, None if the target is unavailable.
    ///
    /// Volume `0..1`, `None` si la cible est indisponible.
    pub level: Option<f32>,
    pub muted: bool,
    pub color: Rgb,
    /// Colours of all targets of the knob, and which one is active.
    ///
    /// Couleurs de toutes les cibles du potentiomètre, et indice de celle qui est active.
    pub dots: Vec<Rgb>,
    pub active_dot: usize,
    /// Information only (e.g. profile name): no volume bar nor percentage.
    ///
    /// Information seule (ex. nom de profil) : ni barre de volume ni pourcentage.
    pub info: bool,
}

pub use imp::Overlay;

#[cfg(not(windows))]
pub use imp::run_osd_process;

#[cfg(windows)]
mod imp {
    use super::*;
    use std::cell::RefCell;
    use std::time::{Duration, Instant};

    use crossbeam_channel::{Receiver, Sender};
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW,
        GetDC, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, ReleaseDC, SelectObject,
        SetBkMode, SetTextColor, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        BLENDFUNCTION, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DIB_RGB_COLORS, DRAW_TEXT_FORMAT,
        DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
        FF_DONTCARE, HBITMAP, HDC, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
        NONANTIALIASED_QUALITY, OUT_DEFAULT_PRECIS, TRANSPARENT,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow, GetMessageW,
        KillTimer, PostMessageW, RegisterClassW, SetTimer, SetWindowPos, ShowWindow,
        TranslateMessage, UpdateLayeredWindow, HWND_TOPMOST, MSG, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_APP, WM_TIMER, WNDCLASSW,
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
        WS_POPUP,
    };

enum Msg {
    Show(OverlayContent, OverlayConfig),
}

#[derive(Clone)]
pub struct Overlay {
    tx: Sender<Msg>,
    hwnd: std::sync::Arc<std::sync::atomic::AtomicIsize>,
}

const WM_APP_WAKE: u32 = WM_APP + 1;
const TIMER_ID: usize = 1;
const FADE: Duration = Duration::from_millis(250);

impl Overlay {
    pub fn start() -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        let hwnd = std::sync::Arc::new(std::sync::atomic::AtomicIsize::new(0));
        let h2 = hwnd.clone();
        let (ready_tx, ready_rx) = crossbeam_channel::bounded(1);
        std::thread::Builder::new()
            .name("deck-overlay".into())
            .spawn(move || run(rx, h2, ready_tx))
            .expect("overlay thread");
        let _ = ready_rx.recv_timeout(Duration::from_secs(2));
        Self { tx, hwnd }
    }

    pub fn show(&self, content: OverlayContent, cfg: &OverlayConfig) {
        if !cfg.enabled {
            return;
        }
        let _ = self.tx.send(Msg::Show(content, cfg.clone()));
        let h = self.hwnd.load(std::sync::atomic::Ordering::SeqCst);
        if h != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(h as *mut _)), WM_APP_WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

struct State {
    rx: Receiver<Msg>,
    hwnd: HWND,
    shown_at: Option<Instant>,
    hold: Duration,
    opacity: f32,
    surface: Option<Surface>,
    canvas: Canvas,
}

/// A memory DC holding the rendered premultiplied bitmap.
///
/// Contexte de périphérique mémoire contenant le bitmap prémultiplié rendu.
struct Surface {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    pos: POINT,
    size: SIZE,
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn run(rx: Receiver<Msg>, hwnd_out: std::sync::Arc<std::sync::atomic::AtomicIsize>, ready: Sender<()>) {
    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else { return };
        let class = w!("DeckOverlay");
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hinst.into(), lpszClassName: class, ..Default::default() };
        RegisterClassW(&wc);
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class,
            w!("Deck overlay"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(hinst.into()),
            None,
        ) else {
            let _ = ready.send(());
            return;
        };
        STATE.with(|s| {
            *s.borrow_mut() = Some(State {
                rx,
                hwnd,
                shown_at: None,
                hold: Duration::from_millis(1500),
                opacity: 0.9,
                surface: None,
                canvas: Canvas::new(0, 0),
            })
        });
        hwnd_out.store(hwnd.0 as isize, std::sync::atomic::Ordering::SeqCst);
        let _ = ready.send(());
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_APP_WAKE => {
            STATE.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    let mut last = None;
                    while let Ok(m) = st.rx.try_recv() {
                        last = Some(m);
                    }
                    if let Some(Msg::Show(content, cfg)) = last {
                        show(st, &content, &cfg);
                    }
                }
            });
            LRESULT(0)
        }
        WM_TIMER => {
            STATE.with(|s| {
                if let Some(st) = s.borrow_mut().as_mut() {
                    tick(st);
                }
            });
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn blend(alpha: f32) -> BLENDFUNCTION {
    BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
        AlphaFormat: AC_SRC_ALPHA as u8,
    }
}

fn present(st: &State, alpha: f32) {
    let Some(sf) = &st.surface else { return };
    unsafe {
        let screen = GetDC(None);
        let src = POINT { x: 0, y: 0 };
        let b = blend(alpha);
        let _ = UpdateLayeredWindow(
            st.hwnd,
            Some(screen),
            Some(&sf.pos),
            Some(&sf.size),
            Some(sf.dc),
            Some(&src),
            COLORREF(0),
            Some(&b),
            ULW_ALPHA,
        );
        ReleaseDC(None, screen);
    }
}

fn show(st: &mut State, content: &OverlayContent, cfg: &OverlayConfig) {
    unsafe {
        let hmon = if cfg.follow_active_screen {
            MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY)
        } else {
            MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY)
        };
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(hmon, &mut mi);
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let s = dx as f32 / 96.0 * cfg.scale;
        let w = (BASE_W * s).round() as i32;
        let h = (BASE_H * s).round() as i32;
        let work = mi.rcWork;
        let (fx, fy) = cfg.anchor.fractions();
        let mx = (cfg.margin_x as f32 * s) as i32;
        let my = (cfg.margin_y as f32 * s) as i32;
        let free_w = (work.right - work.left - w - 2 * mx).max(0);
        let free_h = (work.bottom - work.top - h - 2 * my).max(0);
        let pos = POINT {
            x: work.left + mx + (free_w as f32 * fx) as i32,
            y: work.top + my + (free_h as f32 * fy) as i32,
        };
        st.surface = None;
        st.surface = render(&mut st.canvas, content, s, w, h, pos);
        st.opacity = cfg.opacity;
        st.hold = Duration::from_millis(cfg.duration_ms as u64);
        st.shown_at = Some(Instant::now());
        present(st, st.opacity);
        let _ = ShowWindow(st.hwnd, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(st.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
        SetTimer(Some(st.hwnd), TIMER_ID, 16, None);
    }
}

fn tick(st: &mut State) {
    let Some(t0) = st.shown_at else { return };
    let el = t0.elapsed();
    if el < st.hold {
        return;
    }
    let f = (el - st.hold).as_secs_f32() / FADE.as_secs_f32();
    if f >= 1.0 {
        st.shown_at = None;
        st.surface = None; // free GDI DIB bitmap while hidden / libère le bitmap DIB GDI tant qu'il est masqué
        st.canvas.shrink_idle();
        unsafe {
            let _ = KillTimer(Some(st.hwnd), TIMER_ID);
            let _ = ShowWindow(st.hwnd, SW_HIDE);
        }
        return;
    }
    present(st, st.opacity * (1.0 - f));
}

// ---------------------------------------------------------------------------------------------
// Rendering / Rendu

const BASE_W: f32 = 300.0;
const BASE_H: f32 = 56.0;

/// Straight-alpha RGBA canvas.
///
/// Canevas RGBA à alpha droit (non prémultiplié).
struct Canvas {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Self {
        Self { w, h, px: vec![[0.0; 4]; w * h] }
    }

    fn reset(&mut self, w: usize, h: usize) {
        self.w = w;
        self.h = h;
        let len = w * h;
        self.px.resize(len, [0.0; 4]);
        self.px.fill([0.0; 4]);
    }

    fn shrink_idle(&mut self) {
        self.w = 0;
        self.h = 0;
        self.px = Vec::new();
    }

    /// Source-over blend of `color` with coverage `a` at (x, y).
    ///
    /// Fusion « source-over » de `color` avec la couverture `a` en `(x, y)`.
    fn blend(&mut self, x: usize, y: usize, color: [f32; 3], a: f32) {
        if a <= 0.0 {
            return;
        }
        let d = &mut self.px[y * self.w + x];
        let out_a = a + d[3] * (1.0 - a);
        if out_a <= 0.0 {
            return;
        }
        for i in 0..3 {
            d[i] = (color[i] * a + d[i] * d[3] * (1.0 - a)) / out_a;
        }
        d[3] = out_a;
    }

    /// Fill using a signed-distance function (negative inside), anti-aliased over one pixel.
    ///
    /// Remplissage par fonction de distance signée (négative à l'intérieur), anticrénelé sur un pixel.
    fn fill_sdf(&mut self, bbox: (f32, f32, f32, f32), color: [f32; 3], alpha: f32, sdf: impl Fn(f32, f32) -> f32) {
        let (x0, y0, x1, y1) = bbox;
        let xs = (x0.floor().max(0.0) as usize)..(x1.ceil().min(self.w as f32) as usize);
        let ys = (y0.floor().max(0.0) as usize)..(y1.ceil().min(self.h as f32) as usize);
        for y in ys {
            for x in xs.clone() {
                let d = sdf(x as f32 + 0.5, y as f32 + 0.5);
                let cov = (0.5 - d).clamp(0.0, 1.0);
                self.blend(x, y, color, cov * alpha);
            }
        }
    }
}

fn rgb(c: Rgb) -> [f32; 3] {
    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]
}

fn rounded_rect_sdf(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hw - r);
    let qy = (py - cy).abs() - (hh - r);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

struct TextMask {
    w: usize,
    h: usize,
    cov: Vec<f32>,
    /// Width actually used by the text, in pixels.
    ///
    /// Largeur effectivement occupée par le texte, en pixels.
    text_w: i32,
}

/// Supersampling factor for text: GDI draws at 3× size, then we average 3×3 blocks.
/// Gives smooth grayscale anti-aliasing even at small sizes (GDI's own is poor on alpha).
///
/// Facteur de suréchantillonnage du texte : GDI trace à l'échelle 3×, puis on moyenne des blocs 3×3.
/// Donne un anticrénelage lisse en niveaux de gris même aux petites tailles (celui de GDI est médiocre sur canal alpha).
const SS: i32 = 3;

/// Draw one line of text with GDI into a coverage mask.
///
/// Trace une ligne de texte avec GDI dans un masque de couverture.
unsafe fn text_mask(text: &str, face: PCWSTR, px: f32, bold: bool, w: i32, h: i32, align: DRAW_TEXT_FORMAT) -> Option<TextMask> {
    let (out_w, out_h) = (w, h);
    let (w, h) = (w * SS, h * SS);
    let px = px * SS as f32;
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        ReleaseDC(None, screen);
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let bmp = CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let old = SelectObject(dc, bmp.into());
        let font = CreateFontW(
            -(px.round() as i32),
            0,
            0,
            0,
            if bold { 600 } else { 400 },
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            NONANTIALIASED_QUALITY,
            FF_DONTCARE.0 as u32,
            face,
        );
        let old_font = SelectObject(dc, font.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0x00FF_FFFF));
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut calc = RECT { left: 0, top: 0, right: w, bottom: h };
        DrawTextW(dc, &mut wide, &mut calc, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
        let text_w = ((calc.right - calc.left).min(w) + SS - 1) / SS;
        let mut rc = RECT { left: 0, top: 0, right: w, bottom: h };
        DrawTextW(dc, &mut wide, &mut rc, align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
        let n = (w * h) as usize;
        let raw = std::slice::from_raw_parts(bits as *const u32, n);
        let mut cov = vec![0f32; (out_w * out_h) as usize];
        let norm = 1.0 / (255.0 * (SS * SS) as f32);
        for oy in 0..out_h {
            for ox in 0..out_w {
                let mut sum = 0u32;
                for dy in 0..SS {
                    let row = ((oy * SS + dy) * w) as usize;
                    for dx in 0..SS {
                        sum += (raw[row + (ox * SS + dx) as usize] >> 8) & 0xFF;
                    }
                }
                cov[(oy * out_w + ox) as usize] = sum as f32 * norm;
            }
        }
        SelectObject(dc, old_font);
        let _ = DeleteObject(font.into());
        SelectObject(dc, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
        Some(TextMask { w: out_w as usize, h: out_h as usize, cov, text_w })
    }
}

fn draw_text(c: &mut Canvas, m: &TextMask, x: i32, y: i32, color: [f32; 3], alpha: f32) {
    for ty in 0..m.h {
        for tx in 0..m.w {
            let (cx, cy) = (x + tx as i32, y + ty as i32);
            if cx < 0 || cy < 0 || cx as usize >= c.w || cy as usize >= c.h {
                continue;
            }
            c.blend(cx as usize, cy as usize, color, m.cov[ty * m.w + tx] * alpha);
        }
    }
}

/// Icon font: Segoe Fluent Icons (Windows 11), else Segoe MDL2 Assets (Windows 10).
///
/// Police d'icônes : Segoe Fluent Icons (Windows 11), sinon Segoe MDL2 Assets (Windows 10).
fn icon_face() -> PCWSTR {
    static FLUENT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let fluent = *FLUENT.get_or_init(|| {
        std::env::var_os("WINDIR")
            .map(|w| std::path::Path::new(&w).join("Fonts").join("SegoeIcons.ttf").exists())
            .unwrap_or(false)
    });
    if fluent {
        w!("Segoe Fluent Icons")
    } else {
        w!("Segoe MDL2 Assets")
    }
}

fn volume_glyph(level: Option<f32>, muted: bool) -> &'static str {
    if level.is_none() && !muted {
        return "\u{E74F}";
    }
    match level {
        None => "\u{E74F}",
        Some(_) if muted => "\u{E74F}",
        Some(l) if l <= 0.001 => "\u{E992}",
        Some(l) if l < 0.34 => "\u{E993}",
        Some(l) if l < 0.67 => "\u{E994}",
        Some(_) => "\u{E995}",
    }
}

/// Windows-style pill: icon · name (+ note, index) above a thin bar · percentage.
///
/// Pilule de style Windows : icône · nom (+ note, indice) au-dessus d'une barre fine · pourcentage.
fn render(c: &mut Canvas, content: &OverlayContent, s: f32, w: i32, h: i32, pos: POINT) -> Option<Surface> {
    c.reset(w as usize, h as usize);
    let (wf, hf) = (w as f32, h as f32);
    let accent = rgb(content.color);
    let white = [0.96, 0.96, 0.97];
    let dim = [0.66, 0.67, 0.70];

    // Card with a hairline border / Carte avec bordure fine.
    let r = 8.0 * s;
    c.fill_sdf((0.0, 0.0, wf, hf), [0.24, 0.24, 0.26], 0.96, |x, y| {
        rounded_rect_sdf(x, y, wf / 2.0, hf / 2.0, wf / 2.0 - 0.5, hf / 2.0 - 0.5, r)
    });
    c.fill_sdf((0.0, 0.0, wf, hf), [0.15, 0.15, 0.16], 1.0, |x, y| {
        rounded_rect_sdf(x, y, wf / 2.0, hf / 2.0, wf / 2.0 - 1.0 * s, hf / 2.0 - 1.0 * s, r - 1.0 * s)
    });

    let pad = 14.0 * s;
    let icon_w = 24.0 * s;
    let pct_w = 44.0 * s;
    let left = pad + icon_w + 10.0 * s;
    let right = wf - pad - pct_w - 6.0 * s;

    unsafe {
        // Icon / Icône
        let ih = (24.0 * s) as i32;
        let glyph = if content.info { "\u{E77B}" } else { volume_glyph(content.level, content.muted) };
        if let Some(m) = text_mask(glyph, icon_face(), 18.0 * s, false, icon_w as i32, ih, DT_CENTER) {
            draw_text(c, &m, pad as i32, (hf / 2.0 - ih as f32 / 2.0) as i32, white, 1.0);
        }
        // Name line: title and dim note on the left, one small LED per target on the right.
        // Ligne du nom : titre et note atténuée à gauche, une petite LED par cible à droite.
        let line_h = (18.0 * s) as i32;
        let y = if content.info { (hf / 2.0 - line_h as f32 / 2.0) as i32 } else { (9.0 * s) as i32 };
        let dots_w = if content.dots.len() > 1 { content.dots.len() as f32 * 11.0 * s + 6.0 * s } else { 0.0 };
        let avail = (right - left - dots_w) as i32;
        let mut x = left as i32;
        if let Some(m) = text_mask(&content.title, w!("Segoe UI"), 12.5 * s, true, avail, line_h, DT_LEFT) {
            draw_text(c, &m, x, y, white, 1.0);
            x += m.text_w;
        }
        let mut extra = String::new();
        if !content.subtitle.is_empty() {
            extra += &format!(" · {}", content.subtitle);
        }
        let rest = (left as i32 + avail) - x;
        if !extra.is_empty() && rest > 10 {
            if let Some(m) = text_mask(&extra, w!("Segoe UI"), 12.0 * s, false, rest, line_h, DT_LEFT) {
                draw_text(c, &m, x, y, dim, 1.0);
            }
        }
        // Percentage / Pourcentage
        let pct = match (content.level, content.muted) {
            (None, _) => "—".to_string(),
            (Some(_), true) => tr!("Muet", "Muted").to_string(),
            (Some(l), false) => format!("{}", (l * 100.0).round() as i32),
        };
        let ph = (24.0 * s) as i32;
        let pct_mask = if content.info { None } else { text_mask(&pct, w!("Segoe UI"), 15.0 * s, true, pct_w as i32, ph, DT_CENTER) };
        if let Some(m) = pct_mask {
            draw_text(c, &m, (wf - pad - pct_w) as i32, (hf / 2.0 - ph as f32 / 2.0) as i32, white, 1.0);
        }
    }

    // Target LEDs (like the deck's knob ring): active one bright and bigger.
    // LED des cibles (comme l'anneau du potentiomètre) : la cible active est plus grande et lumineuse.
    if content.dots.len() > 1 {
        let cy = if content.info { hf / 2.0 } else { 9.0 * s + 9.0 * s };
        let n = content.dots.len();
        for (i, col) in content.dots.iter().enumerate() {
            let cx = right - (n - 1 - i) as f32 * 11.0 * s - 3.5 * s;
            let active = i == content.active_dot;
            let rad = if active { 4.0 * s } else { 3.0 * s };
            let a = if active { 1.0 } else { 0.4 };
            if active {
                // soft halo / halo doux
                c.fill_sdf((cx - 8.0 * s, cy - 8.0 * s, cx + 8.0 * s, cy + 8.0 * s), rgb(*col), 0.25, |px, py| {
                    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - rad * 1.8
                });
            }
            c.fill_sdf((cx - 6.0 * s, cy - 6.0 * s, cx + 6.0 * s, cy + 6.0 * s), rgb(*col), a, |px, py| {
                ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - rad
            });
        }
    }

    // Bar: track, fill in the target colour, small thumb / Barre : piste, remplissage aux couleurs de la cible, petit curseur.
    let by = 38.0 * s;
    let bt = 4.0 * s;
    let track =
        |x: f32, y: f32| rounded_rect_sdf(x, y, (left + right) / 2.0, by, (right - left) / 2.0, bt / 2.0, bt / 2.0);
    if !content.info {
        c.fill_sdf((left - 2.0, by - bt, right + 2.0, by + bt), [1.0, 1.0, 1.0], 0.18, track);
    }
    if content.info {
        // no bar / pas de barre
    } else if let Some(l) = content.level {
        let fill_col = if content.muted { [0.5, 0.5, 0.54] } else { accent };
        let end = left + (right - left) * l.clamp(0.0, 1.0);
        if l > 0.0 {
            c.fill_sdf((left - 2.0, by - bt, end + 2.0, by + bt), fill_col, 1.0, |x, y| {
                rounded_rect_sdf(x, y, (left + end) / 2.0, by, (end - left) / 2.0, bt / 2.0, bt / 2.0)
            });
        }
        let tr = 6.0 * s;
        c.fill_sdf((end - tr - 2.0, by - tr - 2.0, end + tr + 2.0, by + tr + 2.0), [0.15, 0.15, 0.16], 1.0, |x, y| {
            ((x - end).powi(2) + (y - by).powi(2)).sqrt() - tr
        });
        c.fill_sdf((end - tr, by - tr, end + tr, by + tr), fill_col, 1.0, |x, y| {
            ((x - end).powi(2) + (y - by).powi(2)).sqrt() - tr * 0.6
        });
    }

    // Upload as premultiplied BGRA / Transfert en BGRA prémultiplié.
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        ReleaseDC(None, screen);
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let bmp = CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let out = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
        for (o, p) in out.iter_mut().zip(&c.px) {
            let a = p[3].clamp(0.0, 1.0);
            let q = |v: f32| ((v * a).clamp(0.0, 1.0) * 255.0).round() as u32;
            *o = ((a * 255.0).round() as u32) << 24 | q(p[0]) << 16 | q(p[1]) << 8 | q(p[2]);
        }
        let old = SelectObject(dc, bmp.into());
        Some(Surface { dc, bmp, old, pos, size: SIZE { cx: w, cy: h } })
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    /// Renders the overlay into a BMP (over grey) for a visual check:
    /// `cargo test -p deck-app overlay -- --ignored`, file path in DECK_OVERLAY_BMP.
    ///
    /// Rend le bandeau dans un fichier BMP (sur fond gris) pour vérification visuelle :
    /// `cargo test -p deck-app overlay -- --ignored`, chemin du fichier dans `DECK_OVERLAY_BMP`.
    #[test]
    #[ignore]
    fn render_preview() {
        let content = OverlayContent {
            title: "Casque".into(),
            subtitle: "sortie Windows".into(),
            level: Some(0.62),
            muted: false,
            color: [170, 90, 240],
            dots: vec![[80, 160, 255], [170, 90, 240], [60, 210, 110]],
            active_dot: 1,
            info: std::env::var("DECK_OVERLAY_INFO").is_ok(),
        };
        let s: f32 = std::env::var("DECK_OVERLAY_SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(1.5);
        let (w, h) = ((BASE_W * s) as i32, (BASE_H * s) as i32);
        let mut canvas = Canvas::new(0, 0);
        let sf = render(&mut canvas, &content, s, w, h, POINT { x: 0, y: 0 }).unwrap();
        // Read back the premultiplied pixels from the DIB section.
        // Relit les pixels prémultipliés depuis la section DIB.
        let mut bits = vec![0u32; (w * h) as usize];
        unsafe {
            use windows::Win32::Graphics::Gdi::GetDIBits;
            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            GetDIBits(sf.dc, sf.bmp, 0, h as u32, Some(bits.as_mut_ptr() as *mut _), &mut bmi, DIB_RGB_COLORS);
        }
        // Composite over grey, write a 24-bit BMP / Composite sur fond gris, écrit un BMP 24 bits.
        let row = ((w * 3 + 3) / 4 * 4) as usize;
        let mut data = vec![0u8; row * h as usize];
        for y in 0..h as usize {
            for x in 0..w as usize {
                let p = bits[y * w as usize + x];
                let a = (p >> 24) as f32 / 255.0;
                let bg = 110.0 * (1.0 - a);
                let o = (h as usize - 1 - y) * row + x * 3;
                data[o] = ((p & 0xFF) as f32 + bg) as u8;
                data[o + 1] = (((p >> 8) & 0xFF) as f32 + bg) as u8;
                data[o + 2] = (((p >> 16) & 0xFF) as f32 + bg) as u8;
            }
        }
        let mut f = Vec::new();
        f.extend_from_slice(b"BM");
        f.extend_from_slice(&((54 + data.len()) as u32).to_le_bytes());
        f.extend_from_slice(&[0, 0, 0, 0]);
        f.extend_from_slice(&54u32.to_le_bytes());
        f.extend_from_slice(&40u32.to_le_bytes());
        f.extend_from_slice(&w.to_le_bytes());
        f.extend_from_slice(&h.to_le_bytes());
        f.extend_from_slice(&1u16.to_le_bytes());
        f.extend_from_slice(&24u16.to_le_bytes());
        f.extend_from_slice(&[0u8; 24]);
        f.extend_from_slice(&data);
        let path = std::env::var("DECK_OVERLAY_BMP").unwrap_or_else(|_| "overlay-preview.bmp".into());
        std::fs::write(&path, f).unwrap();
    }
}
} // mod imp (windows) / module imp (Windows)

#[cfg(not(windows))]
mod imp {
    use super::*;
    use crate::ipc::Wire;
    use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, StrokeKind, Vec2};
    use std::os::unix::net::UnixDatagram;
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    fn osd_sock_path() -> PathBuf {
        if let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR") {
            return PathBuf::from(rt).join("deck-osd-v1.sock");
        }
        let uid = unsafe { libc::geteuid() };
        PathBuf::from(format!("/tmp/deck-osd-v1-{uid}.sock"))
    }

    #[derive(Clone)]
    pub struct Overlay {
        child: Arc<Mutex<Option<Child>>>,
    }

    impl Overlay {
        pub fn start() -> Self {
            Self { child: Arc::new(Mutex::new(None)) }
        }

        pub fn show(&self, content: OverlayContent, cfg: &OverlayConfig) {
            if !cfg.enabled {
                return;
            }
            let mut payload = Vec::with_capacity(128);
            (content, cfg.clone()).enc(&mut payload);
            let sock_path = osd_sock_path();

            let mut guard = self.child.lock().unwrap();
            let alive = guard.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)));
            if alive {
                if let Ok(tx) = UnixDatagram::unbound() {
                    if tx.send_to(&payload, &sock_path).is_ok() {
                        return;
                    }
                }
            }
            *guard = None;
            let init_hex: String = payload.iter().map(|b| format!("{b:02x}")).collect();
            if let Ok(exe) = std::env::current_exe() {
                if let Ok(c) = Command::new(exe)
                    .arg("--osd")
                    .arg(init_hex)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                {
                    *guard = Some(c);
                }
            }
        }
    }

    pub fn run_osd_process(init_hex: &str) -> eframe::Result {
        let bytes: Vec<u8> = (0..init_hex.len() / 2)
            .filter_map(|i| u8::from_str_radix(&init_hex[2 * i..2 * i + 2], 16).ok())
            .collect();
        let mut slice = &bytes[..];
        let Some((content, cfg)) = <(OverlayContent, OverlayConfig)>::dec(&mut slice) else {
            return Ok(());
        };
        let sock_path = osd_sock_path();
        let _ = std::fs::remove_file(&sock_path);
        let sock = UnixDatagram::bind(&sock_path).ok();
        if let Some(s) = &sock {
            let _ = s.set_nonblocking(true);
        }

        let w = (300.0 * cfg.scale).round();
        let h = (56.0 * cfg.scale).round();
        let options = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title("Deck OSD")
                .with_decorations(false)
                .with_transparent(true)
                .with_always_on_top()
                .with_mouse_passthrough(true)
                .with_taskbar(false)
                .with_resizable(false)
                .with_inner_size([w, h]),
            renderer: eframe::Renderer::Glow,
            ..Default::default()
        };

        eframe::run_native(
            "deck-osd",
            options,
            Box::new(move |cc| {
                crate::ui::theme::install_fonts(&cc.egui_ctx);
                let mut visuals = egui::Visuals::dark();
                visuals.panel_fill = Color32::TRANSPARENT;
                visuals.window_fill = Color32::TRANSPARENT;
                cc.egui_ctx.set_visuals(visuals);
                Ok(Box::new(OsdApp {
                    content,
                    cfg,
                    shown_at: Instant::now(),
                    sock,
                    placed: false,
                    place_frames: 0,
                    drawn: false,
                }))
            }),
        )
    }

    struct OsdApp {
        content: OverlayContent,
        cfg: OverlayConfig,
        shown_at: Instant,
        sock: Option<UnixDatagram>,
        /// Window moved to its anchor for the current settings.
        ///
        /// Fenêtre déplacée vers son ancrage pour les réglages actuels.
        placed: bool,
        /// Frames spent waiting for the monitor size before drawing anyway.
        ///
        /// Images passées à attendre la taille de l'écran avant de dessiner malgré tout.
        place_frames: u8,
        /// The banner has been drawn at least once (after that, moving it never skips a frame).
        ///
        /// Le bandeau a été dessiné au moins une fois (ensuite, le déplacer ne saute jamais d'image).
        drawn: bool,
    }

    impl OsdApp {
        /// Move the window to its anchor (same rule as the Windows overlay: margins from the screen edges,
        /// then the anchor's fraction of the remaining space). Coordinates are relative to the main
        /// screen, so "screen of the active window" is not followed here. Wayland ignores window positions.
        ///
        /// Déplace la fenêtre vers son ancrage (même règle que le bandeau Windows : marges depuis les bords
        /// de l'écran, puis la fraction de l'ancrage dans l'espace restant). Les coordonnées sont relatives à
        /// l'écran principal : « écran de la fenêtre active » n'est pas suivi ici. Wayland ignore la
        /// position des fenêtres.
        fn place(&mut self, ctx: &egui::Context) -> bool {
            if self.placed {
                return true;
            }
            let Some(monitor) = ctx.input(|i| i.viewport().monitor_size) else {
                self.place_frames += 1;
                // No monitor size after a few frames: draw where the system put the window.
                // Pas de taille d'écran après quelques images : on dessine là où le système a mis la fenêtre.
                self.placed = self.place_frames > 3;
                return self.placed;
            };
            let s = self.cfg.scale;
            let size = Vec2::new((300.0 * s).round(), (56.0 * s).round());
            let margin = Vec2::new(self.cfg.margin_x as f32 * s, self.cfg.margin_y as f32 * s);
            let free = (monitor - size - 2.0 * margin).max(Vec2::ZERO);
            let (fx, fy) = self.cfg.anchor.fractions();
            let pos = Pos2::new(margin.x + free.x * fx, margin.y + free.y * fy);
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
            self.placed = true;
            // First time only: skip drawing this frame so the banner never shows up at the system's spot.
            // Première fois seulement : on ne dessine pas cette image, pour que le bandeau n'apparaisse
            // jamais à l'endroit choisi par le système.
            self.drawn
        }
    }

    impl eframe::App for OsdApp {
        fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
            [0.0, 0.0, 0.0, 0.0]
        }

        fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
            let ctx = ui.ctx().clone();
            if let Some(sock) = &self.sock {
                let mut buf = [0u8; 4096];
                while let Ok(n) = sock.recv(&mut buf) {
                    let mut sl = &buf[..n];
                    if let Some((c, cfg)) = <(OverlayContent, OverlayConfig)>::dec(&mut sl) {
                        // Resize / move only when the settings ask for it: doing it on every volume step
                        // made the banner flicker.
                        // Redimensionner / déplacer seulement si les réglages le demandent : le faire à
                        // chaque cran de volume faisait clignoter le bandeau.
                        let resized = cfg.scale != self.cfg.scale;
                        let moved = resized
                            || cfg.anchor != self.cfg.anchor
                            || cfg.margin_x != self.cfg.margin_x
                            || cfg.margin_y != self.cfg.margin_y;
                        self.content = c;
                        self.cfg = cfg;
                        self.shown_at = Instant::now();
                        if resized {
                            let nw = (300.0 * self.cfg.scale).round();
                            let nh = (56.0 * self.cfg.scale).round();
                            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(nw, nh)));
                        }
                        if moved {
                            self.placed = false;
                            self.place_frames = 0;
                        }
                    }
                }
            }
            if !self.place(&ctx) {
                ctx.request_repaint_after(Duration::from_millis(16));
                return;
            }

            let hold = Duration::from_millis(self.cfg.duration_ms as u64);
            let fade = Duration::from_millis(250);
            let el = self.shown_at.elapsed();
            if el >= hold + fade {
                let _ = std::fs::remove_file(osd_sock_path());
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            let alpha = if el < hold {
                self.cfg.opacity
            } else {
                self.cfg.opacity * (1.0 - (el - hold).as_secs_f32() / fade.as_secs_f32()).clamp(0.0, 1.0)
            };

            self.drawn = true;
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    let s = self.cfg.scale;
                    let rect = ui.max_rect();
                    let p = ui.painter();
                    let mul_a = |c: Color32, a: f32| c.gamma_multiply((a * alpha).clamp(0.0, 1.0));
                    p.rect(
                        rect.shrink(0.5),
                        8.0 * s,
                        mul_a(Color32::from_rgb(38, 38, 41), 0.96),
                        Stroke::new(1.0, mul_a(Color32::from_rgb(70, 70, 76), 1.0)),
                        StrokeKind::Inside,
                    );
                    let pad = 14.0 * s;
                    let icon_w = 24.0 * s;
                    let pct_w = 44.0 * s;
                    let left = rect.left() + pad + icon_w + 10.0 * s;
                    let right = rect.right() - pad - pct_w - 6.0 * s;
                    let white = mul_a(Color32::from_rgb(245, 245, 248), 1.0);
                    let dim = mul_a(Color32::from_rgb(168, 170, 178), 1.0);
                    let accent = mul_a(Color32::from_rgb(self.content.color[0], self.content.color[1], self.content.color[2]), 1.0);

                    let glyph = if self.content.info {
                        crate::ui::theme::icon::PROFILE
                    } else if self.content.muted || self.content.level.is_none() {
                        crate::ui::theme::icon::NONE
                    } else {
                        crate::ui::theme::icon::VOLUME
                    };
                    p.text(
                        Pos2::new(rect.left() + pad + icon_w * 0.5, rect.center().y),
                        Align2::CENTER_CENTER,
                        glyph,
                        FontId::proportional(18.0 * s),
                        white,
                    );

                    let y = if self.content.info { rect.center().y } else { rect.top() + 18.0 * s };
                    let title_text = if self.content.subtitle.is_empty() {
                        self.content.title.clone()
                    } else {
                        format!("{} · {}", self.content.title, self.content.subtitle)
                    };
                    p.text(
                        Pos2::new(left, y),
                        Align2::LEFT_CENTER,
                        title_text,
                        FontId::proportional(13.0 * s),
                        white,
                    );

                    if self.content.dots.len() > 1 {
                        let n = self.content.dots.len();
                        for (i, col) in self.content.dots.iter().enumerate() {
                            let cx = right - (n - 1 - i) as f32 * 11.0 * s - 3.5 * s;
                            let active = i == self.content.active_dot;
                            let rad = if active { 4.0 * s } else { 3.0 * s };
                            let dc = mul_a(Color32::from_rgb(col[0], col[1], col[2]), if active { 1.0 } else { 0.4 });
                            p.circle_filled(Pos2::new(cx, y), rad, dc);
                        }
                    }

                    if !self.content.info {
                        let pct = match (self.content.level, self.content.muted) {
                            (None, _) => "—".to_string(),
                            (Some(_), true) => tr!("Muet", "Muted").to_string(),
                            (Some(l), false) => format!("{}", (l * 100.0).round() as i32),
                        };
                        p.text(
                            Pos2::new(rect.right() - pad - pct_w * 0.5, rect.center().y),
                            Align2::CENTER_CENTER,
                            pct,
                            FontId::proportional(15.0 * s),
                            white,
                        );
                        let by = rect.top() + 38.0 * s;
                        let bt = 4.0 * s;
                        let track = Rect::from_min_max(Pos2::new(left, by - bt * 0.5), Pos2::new(right, by + bt * 0.5));
                        p.rect_filled(track, bt * 0.5, dim.gamma_multiply(0.3));
                        if let Some(l) = self.content.level {
                            let fill_col = if self.content.muted { dim } else { accent };
                            let end = left + (right - left) * l.clamp(0.0, 1.0);
                            if l > 0.0 {
                                let fill = Rect::from_min_max(Pos2::new(left, by - bt * 0.5), Pos2::new(end, by + bt * 0.5));
                                p.rect_filled(fill, bt * 0.5, fill_col);
                            }
                            p.circle_filled(Pos2::new(end, by), 5.0 * s, fill_col);
                        }
                    }
                });

            if el >= hold {
                ctx.request_repaint_after(Duration::from_millis(16));
            } else {
                ctx.request_repaint_after((hold - el).min(Duration::from_millis(50)));
            }
        }
    }
}
