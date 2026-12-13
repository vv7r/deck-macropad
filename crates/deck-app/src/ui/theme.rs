//! Design of the settings window: night indigo background, frosted cards and a three-colour
//! accent gradient. Four accent variants share the same layout.
//!
//! Design de la fenêtre de réglages : fond indigo nuit, cartes dépolies et dégradé d'accentuation
//! à trois couleurs. Quatre variantes d'accentuation partagent la même mise en page.

use eframe::egui::{self, epaint, Color32, CornerRadius, Pos2, Rect, Shadow, Stroke, Vec2};
use serde::{Deserialize, Serialize};

/// Colour variant. The variant names are kept from older versions so saved settings still load.
///
/// Variante de couleurs. Les identifiants sont conservés pour la rétrocompatibilité du fichier `config.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeId {
    /// Violet → magenta → cyan / Violet → magenta → cyan.
    #[default]
    Nebuleuse,
    /// Green → teal → lime / Vert → sarcelle → citron vert.
    Emeraude,
    /// Blue → cyan → ice / Bleu → cyan → glace.
    Glacier,
    /// Rose → orange → yellow ("Corail") / Rose → orange → jaune (« Corail »).
    Menthe,
}

impl ThemeId {
    pub const ALL: [ThemeId; 4] = [ThemeId::Nebuleuse, ThemeId::Emeraude, ThemeId::Glacier, ThemeId::Menthe];

    pub fn label(self) -> &'static str {
        match self {
            ThemeId::Nebuleuse => tr!("Nébuleuse", "Nebula"),
            ThemeId::Emeraude => tr!("Émeraude", "Emerald"),
            ThemeId::Glacier => tr!("Glacier", "Glacier"),
            ThemeId::Menthe => tr!("Corail", "Coral"),
        }
    }
}

/// Glyphs for icons: native Segoe Fluent Icons / MDL2 Assets on Windows, universal Unicode
/// symbols (backed by `default_fonts` + system fonts) on Linux and macOS.
///
/// Glyphes d'icônes : Segoe Fluent Icons / MDL2 Assets natifs sous Windows, symboles Unicode
/// universels (fournis par `default_fonts` + polices système) sous Linux et macOS.
#[cfg(windows)]
pub mod icon {
    pub const DASHBOARD: &str = "\u{F246}";
    pub const SETTINGS: &str = "\u{E713}";
    pub const INFO: &str = "\u{E946}";
    pub const TILES: &str = "\u{ECA5}";
    pub const LIGHT: &str = "\u{EA80}";
    pub const VOLUME: &str = "\u{E767}";
    pub const MONITOR: &str = "\u{E7F4}";
    pub const DEVICES: &str = "\u{E772}";
    pub const NONE: &str = "\u{E711}";
    pub const KEYBOARD: &str = "\u{E765}";
    pub const STOP: &str = "\u{E71A}";
    pub const PLAY: &str = "\u{E768}";
    pub const AUDIO: &str = "\u{E8D6}";
    pub const MUSIC: &str = "\u{EC4F}";
    pub const EDIT: &str = "\u{E70F}";
    pub const RECORD: &str = "\u{E7C8}";
    pub const REFRESH: &str = "\u{E72C}";
    pub const VIEW: &str = "\u{E890}";
    pub const APPS: &str = "\u{E71D}";
    pub const SPEAKERS: &str = "\u{E7F5}";
    pub const POWER: &str = "\u{E7E8}";
    pub const LAUNCH: &str = "\u{E8A7}";
    pub const PROFILE: &str = "\u{E77B}";
    pub const ADD: &str = "\u{E710}";
    pub const UP: &str = "\u{E70E}";
    pub const DOWN: &str = "\u{E70D}";
    pub const DELETE: &str = "\u{E74D}";
    pub const FOLDER: &str = "\u{E8B7}";
    pub const KNOB: &str = "\u{E9E9}";
    pub const CHECK: &str = "\u{E73E}";
    pub const WARN: &str = "\u{E7BA}";
    pub const LANGUAGE: &str = "\u{F2B7}";
    pub const SEARCH: &str = "\u{E721}";
}

#[cfg(not(windows))]
// Every glyph exists in a font loaded by install_fonts (system UI font, Ubuntu, Noto Emoji or emoji-icon-font).
// Chaque glyphe existe dans une police chargée par install_fonts (police système, Ubuntu, Noto Emoji ou emoji-icon-font).
pub mod icon {
    pub const DASHBOARD: &str = "⊞";
    pub const SETTINGS: &str = "⚙";
    pub const INFO: &str = "ℹ";
    pub const TILES: &str = "🔢";
    pub const LIGHT: &str = "☀";
    pub const VOLUME: &str = "♪";
    pub const MONITOR: &str = "▣";
    pub const DEVICES: &str = "🔌";
    pub const NONE: &str = "✖";
    pub const KEYBOARD: &str = "⌨";
    pub const STOP: &str = "■";
    pub const PLAY: &str = "▶";
    pub const AUDIO: &str = "♫";
    pub const MUSIC: &str = "♫";
    pub const EDIT: &str = "✏";
    pub const RECORD: &str = "●";
    pub const REFRESH: &str = "↻";
    pub const VIEW: &str = "👁";
    pub const APPS: &str = "🖥";
    pub const SPEAKERS: &str = "🔊";
    pub const POWER: &str = "⏻";
    pub const LAUNCH: &str = "↗";
    pub const PROFILE: &str = "👤";
    pub const ADD: &str = "+";
    pub const UP: &str = "▲";
    pub const DOWN: &str = "▼";
    pub const DELETE: &str = "✖";
    pub const FOLDER: &str = "📁";
    pub const KNOB: &str = "◎";
    pub const CHECK: &str = "✓";
    pub const WARN: &str = "⚠";
    pub const LANGUAGE: &str = "🌐";
    pub const SEARCH: &str = "🔍";
}

/// Snap dynamic font sizes to 2-px steps so egui never re-rasterizes the GPU glyph atlas
/// when switching tabs or resizing the window.
///
/// Arrondit les tailles de police dynamiques par pas de 2 px pour éviter qu'`egui` ne régénère
/// l'atlas GPU de glyphes lors des changements d'onglet ou du redimensionnement.
pub fn qsize(size: f32) -> f32 {
    (size * 0.5).round().max(5.0) * 2.0
}

/// Family of the semibold font used for titles.
///
/// Famille de police semi-grasse utilisée pour les titres.
pub fn heading_family() -> egui::FontFamily {
    egui::FontFamily::Name("semibold".into())
}

/// Font for titles (Segoe UI Semibold on Windows, system UI font elsewhere).
///
/// Police des titres (Segoe UI Semibold sous Windows, police système ailleurs).
pub fn heading(size: f32) -> egui::FontId {
    egui::FontId::new(size, heading_family())
}

/// Install OS UI fonts:
/// - **Windows**: Segoe UI + Segoe UI Semibold + Segoe Fluent Icons (empty base, zero default_fonts).
/// - **Linux / macOS**: system UI font if found, falling back to embedded `default_fonts` + emoji icons.
///
/// Installe les polices système :
/// - **Windows** : Segoe UI + Segoe UI Semibold + Segoe Fluent Icons (sans aucune police embarquée).
/// - **Linux / macOS** : police système si disponible, avec repli sur `default_fonts` + icônes Unicode.
#[cfg(windows)]
pub fn install_fonts(ctx: &egui::Context) {
    let fonts_dir = std::env::var_os("WINDIR")
        .map(|w| std::path::PathBuf::from(w).join("Fonts"))
        .unwrap_or_else(|| "C:\\Windows\\Fonts".into());
    let mut defs = egui::FontDefinitions::empty();
    let mut load = |name: &str, file: &str| -> bool {
        match std::fs::read(fonts_dir.join(file)) {
            Ok(bytes) => {
                // Segoe sits low in its line (large descent): lift it so text looks centred in buttons and pills.
                // Segoe est placée bas dans sa ligne (grande descente) : on la remonte pour centrer le texte dans les boutons et pastilles.
                let lift = if name == "icons" { -0.08 } else { -0.15 };
                let data = egui::FontData::from_owned(bytes).tweak(egui::FontTweak { y_offset_factor: lift, ..Default::default() });
                defs.font_data.insert(name.into(), std::sync::Arc::new(data));
                true
            }
            Err(_) => false,
        }
    };
    let segoe = load("segoe", "segoeui.ttf") || load("segoe", "arial.ttf");
    let semibold = load("semibold", "seguisb.ttf");
    let icons = load("icons", "SegoeIcons.ttf") || load("icons", "segmdl2.ttf");

    let mut prop = Vec::new();
    if segoe {
        prop.push("segoe".into());
    }
    if icons {
        prop.push("icons".into());
    }
    defs.families.insert(egui::FontFamily::Proportional, prop.clone());
    defs.families.insert(egui::FontFamily::Monospace, prop.clone());

    let mut head = Vec::new();
    if semibold {
        head.push("semibold".into());
    }
    head.extend(prop);
    defs.families.insert(heading_family(), head);
    ctx.set_fonts(defs);
}

#[cfg(not(windows))]
pub fn install_fonts(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    let candidates: &[(&str, &str)] = &[
        ("sys_ui", "/System/Library/Fonts/SFNS.ttf"),
        ("sys_ui", "/System/Library/Fonts/Supplemental/Arial.ttf"),
        ("sys_ui", "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf"),
        ("sys_ui", "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf"),
        ("sys_ui", "/usr/share/fonts/noto/NotoSans-Regular.ttf"),
        ("sys_ui", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
        ("sys_ui", "/usr/share/fonts/TTF/DejaVuSans.ttf"),
    ];
    for (name, path) in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            defs.font_data.insert((*name).into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
            if let Some(f) = defs.families.get_mut(&egui::FontFamily::Proportional) {
                f.insert(0, (*name).into());
            }
            break;
        }
    }
    let head = defs.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default();
    defs.families.insert(heading_family(), head);
    ctx.set_fonts(defs);
}

/// Colours used by the custom widgets.
///
/// Palette de couleurs utilisée par les composants graphiques sur mesure.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg_top: Color32,
    pub bg_bottom: Color32,
    /// Soft coloured glows painted in the window background / Halos colorés diffus en arrière-plan.
    pub glow: Color32,
    pub glow2: Color32,
    /// Navigation and side panels (translucent) / Panneaux latéraux et navigation (translucides).
    pub nav: Color32,
    /// Frosted cards / Cartes dépolies.
    pub card: Color32,
    pub card_hover: Color32,
    /// Text fields, tracks, insets / Champs de saisie, pistes et encarts.
    pub field: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub text_faint: Color32,
    /// Accent gradient, from first to last colour / Dégradé d'accentuation (du début à la fin).
    pub accent: Color32,
    pub accent2: Color32,
    pub accent3: Color32,
    /// Light accent for outlines and selected text / Accent clair pour contours et texte sélectionné.
    pub accent_light: Color32,
    pub on_accent: Color32,
}

impl Palette {
    pub fn gradient(&self) -> [Color32; 3] {
        [self.accent, self.accent2, self.accent3]
    }
}

pub const GOOD: Color32 = Color32::from_rgb(52, 211, 153);
pub const BAD: Color32 = Color32::from_rgb(248, 113, 113);
pub const WARN: Color32 = Color32::from_rgb(251, 191, 36);

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_premultiplied(
        (r as u16 * a as u16 / 255) as u8,
        (g as u16 * a as u16 / 255) as u8,
        (b as u16 * a as u16 / 255) as u8,
        a,
    )
}

pub fn palette(id: ThemeId) -> Palette {
    let base = Palette {
        bg_top: rgb(13, 19, 48),
        bg_bottom: rgb(7, 10, 26),
        glow: rgb(124, 58, 237),
        glow2: rgb(34, 211, 238),
        nav: rgba(6, 9, 24, 150),
        card: rgba(32, 40, 80, 150),
        card_hover: rgba(46, 56, 104, 175),
        field: rgba(3, 6, 18, 165),
        border: rgba(255, 255, 255, 20),
        border_strong: rgba(255, 255, 255, 40),
        text: rgb(241, 244, 255),
        text_dim: rgb(160, 168, 204),
        text_faint: rgb(112, 121, 160),
        accent: rgb(124, 58, 237),
        accent2: rgb(192, 38, 211),
        accent3: rgb(34, 211, 238),
        accent_light: rgb(183, 160, 255),
        on_accent: rgb(255, 255, 255),
    };
    match id {
        ThemeId::Nebuleuse => base,
        ThemeId::Emeraude => Palette {
            bg_top: rgb(8, 26, 26),
            bg_bottom: rgb(4, 14, 15),
            glow: rgb(16, 185, 129),
            glow2: rgb(132, 204, 22),
            card: rgba(24, 56, 52, 150),
            card_hover: rgba(34, 74, 68, 175),
            text_dim: rgb(152, 192, 180),
            text_faint: rgb(104, 140, 130),
            accent: rgb(5, 150, 105),
            accent2: rgb(13, 148, 136),
            accent3: rgb(163, 230, 53),
            accent_light: rgb(110, 231, 183),
            ..base
        },
        ThemeId::Glacier => Palette {
            bg_top: rgb(10, 22, 46),
            bg_bottom: rgb(5, 11, 26),
            glow: rgb(59, 130, 246),
            glow2: rgb(6, 182, 212),
            card: rgba(28, 46, 86, 150),
            card_hover: rgba(38, 62, 110, 175),
            text_dim: rgb(160, 180, 210),
            accent: rgb(37, 99, 235),
            accent2: rgb(6, 182, 212),
            accent3: rgb(165, 243, 252),
            accent_light: rgb(147, 197, 253),
            ..base
        },
        ThemeId::Menthe => Palette {
            bg_top: rgb(30, 13, 26),
            bg_bottom: rgb(15, 7, 14),
            glow: rgb(244, 63, 94),
            glow2: rgb(249, 115, 22),
            card: rgba(64, 32, 52, 150),
            card_hover: rgba(84, 42, 66, 175),
            text_dim: rgb(214, 170, 186),
            text_faint: rgb(160, 118, 134),
            accent: rgb(225, 29, 72),
            accent2: rgb(234, 88, 12),
            accent3: rgb(250, 204, 21),
            accent_light: rgb(253, 164, 175),
            ..base
        },
    }
}

/// Install the design into egui (both light and dark slots, so the OS theme does not matter).
///
/// Applique le thème dans `egui` (slots clair et sombre à la fois, indépendamment du thème de l'OS).
pub fn apply(ctx: &egui::Context, id: ThemeId) {
    let p = palette(id);
    let mut v = egui::Visuals::dark();
    v.override_text_color = Some(p.text);
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = p.bg_top;
    v.window_stroke = Stroke::new(1.0, p.border_strong);
    v.window_corner_radius = CornerRadius::same(16);
    v.window_shadow = Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(140) };
    v.popup_shadow = Shadow { offset: [0, 8], blur: 20, spread: 0, color: Color32::from_black_alpha(120) };
    v.menu_corner_radius = CornerRadius::same(12);
    v.extreme_bg_color = p.field;
    v.text_edit_bg_color = Some(p.field);
    v.faint_bg_color = Color32::from_white_alpha(6);
    v.selection.bg_fill = p.accent;
    v.selection.stroke = Stroke::new(1.0, p.on_accent);
    v.hyperlink_color = p.accent_light;
    v.slider_trailing_fill = true;
    v.striped = false;
    let r = CornerRadius::same(10);
    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    w.noninteractive.corner_radius = r;
    for (wv, fill) in [
        (&mut w.inactive, Color32::from_white_alpha(14)),
        (&mut w.hovered, Color32::from_white_alpha(26)),
        (&mut w.active, mix(Color32::from_white_alpha(26), p.accent, 0.35)),
        (&mut w.open, Color32::from_white_alpha(22)),
    ] {
        wv.bg_fill = fill;
        wv.weak_bg_fill = fill;
        wv.corner_radius = r;
        wv.fg_stroke = Stroke::new(1.0, p.text);
    }
    w.inactive.bg_stroke = Stroke::new(1.0, p.border);
    w.hovered.bg_stroke = Stroke::new(1.0, p.border_strong);
    w.active.bg_stroke = Stroke::new(1.0, p.accent_light);
    ctx.set_visuals_of(egui::Theme::Dark, v.clone());
    ctx.set_visuals_of(egui::Theme::Light, v);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
        s.spacing.slider_width = 200.0;
        s.spacing.interact_size.y = 26.0;
    });
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// `c` with opacity `a` (0..1), keeping its own opacity into account.
///
/// Applique l'opacité `a` (0..1) à la couleur `c` en tenant compte de son alpha existant.
pub fn alpha(c: Color32, a: f32) -> Color32 {
    c.gamma_multiply(a.clamp(0.0, 1.0))
}

/// Window background: vertical gradient plus two soft glows (top-right and bottom-left).
///
/// Arrière-plan de la fenêtre : dégradé vertical et deux halos diffus (haut-droite et bas-gauche).
pub fn paint_background(ctx: &egui::Context, p: &Palette) {
    let rect = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::background());
    let mut mesh = epaint::Mesh::default();
    mesh.colored_vertex(rect.left_top(), p.bg_top);
    mesh.colored_vertex(rect.right_top(), p.bg_top);
    mesh.colored_vertex(rect.right_bottom(), p.bg_bottom);
    mesh.colored_vertex(rect.left_bottom(), p.bg_bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
    radial_glow(&painter, Pos2::new(rect.left() + rect.width() * 0.72, rect.top() - rect.height() * 0.1), rect.height() * 0.85, p.glow, 0.30);
    radial_glow(&painter, Pos2::new(rect.left(), rect.bottom() + rect.height() * 0.05), rect.height() * 0.7, p.glow2, 0.12);
}

/// Radial gradient as a triangle fan (centre colour fading to transparent).
///
/// Halo radial rendu en éventail de triangles (couleur centrale fondant vers le transparent).
pub fn radial_glow(painter: &egui::Painter, c: Pos2, radius: f32, color: Color32, strength: f32) {
    let mut mesh = epaint::Mesh::default();
    let n = 24usize;
    mesh.vertices.reserve(n + 2);
    mesh.indices.reserve(n * 3);
    mesh.colored_vertex(c, alpha(color, strength));
    for i in 0..=n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(c + Vec2::angled(a) * radius, Color32::TRANSPARENT);
    }
    for i in 1..=n as u32 {
        mesh.add_triangle(0, i, i + 1);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Outline of a rounded rectangle, clockwise from the top-left corner.
///
/// Contour polygonal d'un rectangle arrondi, dans le sens horaire depuis le coin haut-gauche.
fn rounded_outline(rect: Rect, radius: f32) -> Vec<Pos2> {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    let seg = 5;
    let corners = [
        (Pos2::new(rect.left() + r, rect.top() + r), std::f32::consts::PI),
        (Pos2::new(rect.right() - r, rect.top() + r), 1.5 * std::f32::consts::PI),
        (Pos2::new(rect.right() - r, rect.bottom() - r), 0.0),
        (Pos2::new(rect.left() + r, rect.bottom() - r), 0.5 * std::f32::consts::PI),
    ];
    let mut pts = Vec::with_capacity(4 * (seg + 1));
    for (c, start) in corners {
        for i in 0..=seg {
            let a = start + i as f32 / seg as f32 * std::f32::consts::FRAC_PI_2;
            pts.push(c + Vec2::angled(a) * r);
        }
    }
    pts
}

/// Colour of a 2- or 3-stop gradient at `t` (0..1).
///
/// Couleur interpolée d'un dégradé à 2 ou 3 arrêts en `t` (0..1).
pub fn gradient_at(stops: &[Color32], t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    match stops.len() {
        0 => Color32::TRANSPARENT,
        1 => stops[0],
        n => {
            let x = t * (n - 1) as f32;
            let i = (x.floor() as usize).min(n - 2);
            mix(stops[i], stops[i + 1], x - i as f32)
        }
    }
}

/// Rounded rectangle filled with a linear gradient (`angle` in degrees, 0 = left to right),
/// each stop at `opacity`.
///
/// Rectangle arrondi rempli d'un dégradé linéaire (`angle` en degrés, 0 = gauche vers droite),
/// avec l'opacité `opacity`.
pub fn gradient_rect(painter: &egui::Painter, rect: Rect, radius: f32, stops: &[Color32], angle: f32, opacity: f32) {
    painter.add(gradient_shape(rect, radius, stops, angle, opacity));
}

/// Shape of [`gradient_rect`] (for painting behind content laid out afterwards).
///
/// `Shape` de [`gradient_rect`] (pour dessiner un fond derrière un contenu calculé après coup).
pub fn gradient_shape(rect: Rect, radius: f32, stops: &[Color32], angle: f32, opacity: f32) -> egui::Shape {
    let dir = Vec2::angled(angle.to_radians());
    // Extent of the rectangle along the gradient direction / Étendue du rectangle selon l'axe du dégradé.
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    let proj: Vec<f32> = corners.iter().map(|c| c.to_vec2().dot(dir)).collect();
    let (lo, hi) = proj.iter().fold((f32::MAX, f32::MIN), |(a, b), &x| (a.min(x), b.max(x)));
    let color = |p: Pos2| alpha(gradient_at(stops, (p.to_vec2().dot(dir) - lo) / (hi - lo).max(1.0)), opacity);
    let mut mesh = epaint::Mesh::default();
    mesh.colored_vertex(rect.center(), color(rect.center()));
    let outline = rounded_outline(rect, radius);
    for p in &outline {
        mesh.colored_vertex(*p, color(*p));
    }
    let n = outline.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    egui::Shape::mesh(mesh)
}
