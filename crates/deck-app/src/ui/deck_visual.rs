//! Painted replica of the deck: lit key bed (LED colour and mode), glowing knob rings in the
//! colour of the selected target, volume arcs, live key presses. Clicking selects a control.
//!
//! Réplique dessinée du deck : fond de touches éclairé (couleur et mode LED), bagues lumineuses
//! des potentiomètres à la couleur de la cible sélectionnée, arcs de volume, appuis en direct.
//! Cliquer sélectionne un contrôle.

use std::f32::consts::{PI, TAU};

use deck_core::model::{COLUMNS, KEY_COUNT};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};

use crate::config::{LedModeCfg, Orientation, Rgb};

/// Painter working in "portrait" coordinates (origin at the deck's top-left in portrait) and
/// drawing rotated on screen according to the orientation. Only axis-aligned rects and circles
/// go through it, so rotating corners / centres is exact. Text stays upright.
///
/// Peintre travaillant en coordonnées « portrait » (origine en haut à gauche du deck en portrait)
/// et dessinant tourné à l'écran selon l'orientation. Seuls des rectangles alignés sur les axes et
/// des cercles y passent, donc la rotation des coins / centres est exacte. Le texte reste droit.
struct TPainter {
    p: Painter,
    o: Orientation,
    origin: Pos2,
    /// Portrait size of the deck.
    ///
    /// Taille du deck en portrait.
    w: f32,
    h: f32,
}

impl TPainter {
    fn tp(&self, q: Pos2) -> Pos2 {
        let v = match self.o {
            Orientation::Portrait => q.to_vec2(),
            Orientation::PaysageGauche => Vec2::new(q.y, self.w - q.x),
            Orientation::PaysageDroite => Vec2::new(self.h - q.y, q.x),
            Orientation::PortraitInverse => Vec2::new(self.w - q.x, self.h - q.y),
        };
        self.origin + v
    }
    /// Inverse of [`Self::tp`]: screen point → portrait coordinates.
    ///
    /// Inverse de [`Self::tp`] : point écran → coordonnées portrait.
    fn itp(&self, s: Pos2) -> Pos2 {
        let d = s - self.origin;
        match self.o {
            Orientation::Portrait => Pos2::new(d.x, d.y),
            Orientation::PaysageGauche => Pos2::new(self.w - d.y, d.x),
            Orientation::PaysageDroite => Pos2::new(d.y, self.h - d.x),
            Orientation::PortraitInverse => Pos2::new(self.w - d.x, self.h - d.y),
        }
    }
    fn tr(&self, r: Rect) -> Rect {
        Rect::from_two_pos(self.tp(r.min), self.tp(r.max))
    }
    fn raw(&self) -> &Painter {
        &self.p
    }
    fn rect_filled(&self, r: Rect, cr: impl Into<CornerRadius>, fill: impl Into<Color32>) {
        self.p.rect_filled(self.tr(r), cr, fill);
    }
    fn rect_stroke(&self, r: Rect, cr: impl Into<CornerRadius>, stroke: impl Into<Stroke>, kind: StrokeKind) {
        self.p.rect_stroke(self.tr(r), cr, stroke, kind);
    }
    fn circle_filled(&self, c: Pos2, radius: f32, fill: impl Into<Color32>) {
        self.p.circle_filled(self.tp(c), radius, fill);
    }
    fn circle_stroke(&self, c: Pos2, radius: f32, stroke: impl Into<Stroke>) {
        self.p.circle_stroke(self.tp(c), radius, stroke);
    }
    fn line_segment(&self, pts: [Pos2; 2], stroke: impl Into<Stroke>) {
        self.p.line_segment([self.tp(pts[0]), self.tp(pts[1])], stroke);
    }
    fn text(&self, pos: Pos2, anchor: Align2, text: impl ToString, font: FontId, color: Color32) {
        self.p.text(self.tp(pos), anchor, text, font, color);
    }
}

/// What the visual shows for one key.
///
/// Ce que le visuel affiche pour une touche.
pub struct KeyView {
    pub icon: &'static str,
    pub caption: String,
    /// 0..1 press flash.
    ///
    /// Flash d'appui entre 0 et 1.
    pub flash: f32,
    /// Its sound is playing right now.
    ///
    /// Son son est en cours de lecture.
    pub playing: bool,
    /// Own LED colour (custom firmware: per-key, gradient, rainbow…), drawn instead of the bed tint.
    ///
    /// Couleur LED propre (firmware personnalisé : par touche, dégradé, arc-en-ciel…), dessinée à la place de la teinte du fond.
    pub led: Option<Rgb>,
}

pub struct KnobView {
    pub color: Rgb,
    pub name: String,
    pub level: Option<f32>,
    pub muted: bool,
    /// 0..1 flash for turn / press.
    ///
    /// Flash entre 0 et 1 lors d'une rotation ou d'un clic.
    pub flash: f32,
}

pub struct DeckView {
    pub led_mode: LedModeCfg,
    pub led_color: Rgb,
    /// Custom firmware: colour of the effect drawn on the pressed key.
    ///
    /// Firmware personnalisé : couleur de l'effet dessiné sur la touche pressée.
    pub press_color: Option<Rgb>,
    pub keys: Vec<KeyView>,
    pub knobs: Vec<KnobView>,
    pub selected: Option<Selected>,
    /// Most recent key press (index, seconds ago) for the "wave" LED modes.
    ///
    /// Dernier appui de touche (indice, âge en secondes) pour les modes LED « vague ».
    pub wave: Option<(usize, f32)>,
    /// Theme accent, for the selection outline.
    ///
    /// Couleur d'accent du thème, pour le contour de sélection.
    pub accent: Color32,
    /// The deck is plugged in (status LED).
    ///
    /// Le deck est branché (LED d'état).
    pub connected: bool,
    pub orientation: Orientation,
    /// Keys can be dragged onto each other (swap).
    ///
    /// Les touches peuvent être glissées l'une sur l'autre (échange).
    pub draggable: bool,
}

/// What happened on the deck drawing this frame.
///
/// Ce qui s'est passé sur le dessin du deck durant cette image.
#[derive(Debug, Default, Clone, Copy)]
pub struct DeckResponse {
    pub clicked: Option<Selected>,
    /// A key was dragged onto another one: (from, to).
    ///
    /// Une touche a été glissée sur une autre : (source, cible).
    pub swap: Option<(u8, u8)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selected {
    Key(u8),
    Knob(u8),
}

fn c32(c: Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

fn with_alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Soft glow around a rounded rectangle (3 light layers instead of 10).
///
/// Halo doux autour d'un rectangle arrondi (3 couches légères au lieu de 10).
fn glow_rect(p: &TPainter, r: Rect, radius: f32, color: Color32, intensity: f32, spread: f32) {
    if intensity <= 0.01 {
        return;
    }
    let steps = 3;
    for i in (0..steps).rev() {
        let t = (i + 1) as f32 / steps as f32;
        let a = intensity * 0.24 * (1.0 - i as f32 / steps as f32).powi(2);
        p.rect_filled(r.expand(spread * t), radius + spread * t, with_alpha(color, a));
    }
}

fn glow_circle(p: &TPainter, c: Pos2, radius: f32, color: Color32, intensity: f32, spread: f32) {
    if intensity <= 0.01 {
        return;
    }
    let steps = 3;
    for i in (0..steps).rev() {
        let t = (i + 1) as f32 / steps as f32;
        let a = intensity * 0.26 * (1.0 - i as f32 / steps as f32).powi(2);
        p.circle_filled(c, radius + spread * t, with_alpha(color, a));
    }
}

/// Arc around portrait point `c`, drawn upright on screen (not rotated with the deck).
///
/// Arc autour du point portrait `c`, dessiné droit à l'écran (sans tourner avec le deck).
fn arc(p: &TPainter, c: Pos2, r: f32, from: f32, to: f32, stroke: Stroke) {
    let c = p.tp(c);
    let n = ((to - from).abs() / TAU * 48.0).ceil().max(2.0) as usize;
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let a = from + (to - from) * i as f32 / n as f32;
            c + Vec2::angled(a) * r
        })
        .collect();
    p.raw().line(pts, stroke);
}

const WAVE_SECS: f32 = 1.4;
const WAVE_SPEED: f32 = 9.0; // keys per second / touches par seconde
/// Key order (0-based, portrait) of the "wave" effect: 10 7 4 1 11 8 5 2 12 9 6 3.
///
/// Ordre des touches (base 0, portrait) de l'effet « vague » : 10 7 4 1 11 8 5 2 12 9 6 3.
const WAVE_ORDER: [usize; 12] = [9, 6, 3, 0, 10, 7, 4, 1, 11, 8, 5, 2];

/// Global glow factor (0..1) and colour for the current LED mode.
///
/// Facteur de halo global (0..1) et couleur pour le mode LED actuel.
fn led_glow(view: &DeckView) -> (Color32, f32) {
    let base = c32(view.led_color);
    match view.led_mode {
        LedModeCfg::Off => (base, 0.0),
        LedModeCfg::Backlight => (base, 1.0),
        LedModeCfg::BacklightWhite => (Color32::from_rgb(235, 238, 245), 1.0),
        // Wave modes: dark at rest, a wave runs on key presses (handled per key).
        // Modes vague : éteint au repos, une vague défile lors des appuis (géré par touche).
        LedModeCfg::Shock => (base, 0.0),
        LedModeCfg::Shock2 => (base, 0.0),
        // "Press": only pressed keys light up (handled per key) / « À l'appui » : seules les touches pressées s'allument (géré par touche).
        LedModeCfg::Press => (base, 0.0),
    }
}

/// True while something animates (the caller should keep repainting).
///
/// Vrai tant qu'une animation est en cours (l'appelant doit continuer à redessiner).
pub fn animating(view: &DeckView) -> bool {
    view.wave.is_some_and(|(_, age)| age < WAVE_SECS)
        || view.keys.iter().any(|k| k.flash > 0.0)
        || view.knobs.iter().any(|k| k.flash > 0.0)
}

// Key grid: the same spacing between keys and between the keys and the bed edge.
// Grille des touches : même espacement entre les touches et entre les touches et le bord du fond.
const BED_TOP_U: f32 = 0.545;
const BED_W_U: f32 = 0.91;
const SPACE_U: f32 = 0.035;

/// Portrait height / width of the deck drawing.
///
/// Rapport hauteur / largeur en portrait du dessin du deck.
fn portrait_ratio() -> f32 {
    let cols = COLUMNS as usize;
    let rows = (KEY_COUNT as usize).div_ceil(cols);
    let key_u = (BED_W_U - (cols as f32 + 1.0) * SPACE_U) / cols as f32;
    let bed_h_u = rows as f32 * key_u + (rows as f32 + 1.0) * SPACE_U;
    BED_TOP_U + bed_h_u + 0.045
}

/// On-screen height / width of the deck drawing for an orientation.
///
/// Rapport hauteur / largeur à l'écran du dessin du deck selon l'orientation.
pub fn screen_aspect(o: Orientation) -> f32 {
    if o.is_landscape() { 1.0 / portrait_ratio() } else { portrait_ratio() }
}

/// Draw the deck `width` points wide on screen. Returns the control clicked this frame.
///
/// Dessine le deck sur `width` points de large à l'écran. Renvoie le contrôle cliqué sur cette image.
pub fn show(ui: &mut egui::Ui, view: &DeckView, width: f32) -> DeckResponse {
    let cols = COLUMNS as usize;
    let rows = (KEY_COUNT as usize).div_ceil(cols);
    let (bed_top_u, bed_w_u, space_u) = (BED_TOP_U, BED_W_U, SPACE_U);
    let key_u = (bed_w_u - (cols as f32 + 1.0) * space_u) / cols as f32;
    let bed_h_u = rows as f32 * key_u + (rows as f32 + 1.0) * space_u;
    let ratio = portrait_ratio();
    // `w` is the portrait width (the deck's short side) / `w` est la largeur en portrait (petit côté du deck).
    let w = if view.orientation.is_landscape() { width / ratio } else { width };
    let h = ratio * w;
    let screen_size = if view.orientation.is_landscape() { Vec2::new(h, w) } else { Vec2::new(w, h) };
    let (screen, _) = ui.allocate_exact_size(screen_size, Sense::hover());
    let p = TPainter { p: ui.painter_at(screen.expand(2.0)), o: view.orientation, origin: screen.min, w, h };
    // Everything below is computed in portrait coordinates, starting at (0, 0).
    // Tout ce qui suit est calculé en coordonnées portrait, à partir de (0, 0).
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h));
    let o = rect.min;
    let u = |x: f32, y: f32| o + Vec2::new(x * w, y * w);
    let (led, glow) = led_glow(view);
    let mut clicked = None;
    let mut swap = None;
    let drag_id = ui.make_persistent_id("deck_drag_source");
    let dragging: Option<u8> = ui.data(|d| d.get_temp(drag_id));

    // Body: metal rim + dark face / Boîtier : bordure métallique + façade sombre.
    p.rect_filled(rect, 0.085 * w, Color32::from_rgb(52, 58, 92));
    p.rect_filled(rect.shrink(0.008 * w), 0.08 * w, Color32::from_rgb(12, 15, 32));
    p.rect_filled(rect.shrink(0.016 * w), 0.075 * w, Color32::from_rgb(24, 29, 56));

    // Top plate / Plaque supérieure.
    let plate = Rect::from_min_max(u(0.035, 0.035), u(0.965, 0.53));
    p.rect_filled(plate, 0.05 * w, Color32::from_rgb(28, 34, 64));
    p.rect_stroke(plate, 0.05 * w, Stroke::new(1.0, Color32::from_rgb(44, 52, 92)), StrokeKind::Inside);

    // Key bed, lit from below / Fond des touches, rétroéclairé.
    let bed = Rect::from_min_max(u(0.045, bed_top_u), u(0.045 + bed_w_u, bed_top_u + bed_h_u));
    p.rect_filled(bed, 0.04 * w, Color32::from_rgb(7, 9, 20));
    if glow > 0.0 {
        p.rect_filled(bed.shrink(0.01 * w), 0.035 * w, with_alpha(led, 0.55 * glow));
    }

    // Keys geometry / Géométrie des touches.
    let gap = space_u * w;
    let key = key_u * w;
    let grid_h = rows as f32 * key + (rows as f32 - 1.0) * gap;
    let top = bed.top() + gap;
    let left = bed.left() + gap;
    let key_rect = |k: usize| {
        let (r, c) = (k / cols, k % cols);
        Rect::from_min_size(
            Pos2::new(left + c as f32 * (key + gap), top + r as f32 * (key + gap)),
            Vec2::splat(key),
        )
    };

    // Bright cores in the gaps between keys / Cœurs lumineux dans les interstices entre les touches.
    if glow > 0.0 {
        for c in 1..cols {
            let x = left + c as f32 * (key + gap) - gap / 2.0;
            let r = Rect::from_center_size(Pos2::new(x, bed.center().y), Vec2::new(gap * 0.35, grid_h + gap));
            glow_rect(&p, r, gap * 0.2, lerp(led, Color32::WHITE, 0.35), glow * 1.4, gap * 0.7);
        }
        for r_ in 1..rows {
            let y = top + r_ as f32 * (key + gap) - gap / 2.0;
            let r = Rect::from_center_size(Pos2::new(bed.center().x, y), Vec2::new(bed.width() - gap, gap * 0.35));
            glow_rect(&p, r, gap * 0.2, lerp(led, Color32::WHITE, 0.35), glow * 1.4, gap * 0.7);
        }
    }

    for k in 0..KEY_COUNT as usize {
        let r = key_rect(k);
        let kv = &view.keys[k];
        if let Some(c) = kv.led {
            glow_rect(&p, r, 0.03 * w, c32(c), 1.7, gap * 1.2);
        }
        if let (Some(c), true) = (view.press_color, kv.flash > 0.0) {
            glow_rect(&p, r, 0.03 * w, c32(c), kv.flash * 1.8, gap * 1.2);
        }
        // "Press" LED mode: light around the pressed key / Mode LED « À l'appui » : lumière autour de la touche pressée.
        if view.led_mode == LedModeCfg::Press && kv.flash > 0.0 {
            glow_rect(&p, r, 0.03 * w, led, kv.flash * 1.6, gap * 1.1);
        }
        // Wave modes: on any press the deck lights the keys one after the other, in a fixed
        // order measured on the real deck (wave 2 is the reverse order).
        //
        // Modes vague : à chaque appui, le deck allume les touches l'une après l'autre dans un
        // ordre fixe mesuré sur le vrai deck (vague 2 parcourt l'ordre inverse).
        if let Some((_, age)) = view.wave {
            let front = age * WAVE_SPEED;
            let step = WAVE_ORDER.iter().position(|&x| x == k).map(|i| i as f32);
            let dist = match (view.led_mode, step) {
                (LedModeCfg::Shock, Some(i)) => i,
                (LedModeCfg::Shock2, Some(i)) => (WAVE_ORDER.len() - 1) as f32 - i,
                _ => f32::INFINITY,
            };
            let fade = (1.0 - age / WAVE_SECS).clamp(0.0, 1.0);
            let i = (-(front - dist).powi(2) / 0.35).exp() * fade;
            if i > 0.02 {
                glow_rect(&p, r, 0.03 * w, led, i * 1.8, gap * 1.2);
            }
        }
        // Shadow, key cap, top highlight / Ombre, cabochon de touche, reflet supérieur.
        p.rect_filled(r.expand(0.012 * w), 0.035 * w, with_alpha(Color32::BLACK, 0.55));
        let lifted = dragging == Some(k as u8);
        let mut cap = lerp(Color32::from_rgb(30, 37, 72), Color32::from_rgb(74, 86, 140), kv.flash);
        let mut face = lerp(Color32::from_rgb(25, 31, 62), Color32::from_rgb(82, 96, 152), kv.flash);
        // The LED shines through the key cap, as on the real deck / La LED transparaît à travers le cabochon, comme sur le vrai deck.
        if let Some(c) = kv.led {
            cap = lerp(cap, c32(c), 0.35);
            face = lerp(face, c32(c), 0.42);
        }
        p.rect_filled(r, 0.03 * w, if lifted { with_alpha(cap, 0.35) } else { cap });
        p.rect_filled(r.shrink(0.012 * w), 0.024 * w, if lifted { with_alpha(face, 0.25) } else { face });
        // Labels are drawn upright, in screen space / Les légendes sont dessinées droites, dans le repère de l'écran.
        let sr = p.tr(r);
        let sp = p.raw();
        sp.line_segment(
            [sr.left_top() + Vec2::new(0.03 * w, 0.006 * w), sr.right_top() + Vec2::new(-0.03 * w, 0.006 * w)],
            Stroke::new(1.0, Color32::from_rgb(56, 66, 112)),
        );
        let number = view.orientation.key_number(k as u8);
        if !lifted {
            draw_key_labels(sp, sr, w, number, kv);
        }
        let id = ui.make_persistent_id(("deck_key", k));
        let sense = if view.draggable { Sense::click_and_drag() } else { Sense::click() };
        let resp = ui.interact(sr, id, sense);
        if view.draggable {
            if resp.drag_started() {
                ui.data_mut(|d| d.insert_temp(drag_id, k as u8));
            }
            // Drop target under the pointer while another key is dragged / Cible de dépôt sous le pointeur pendant le glisser d'une autre touche.
            if let (Some(src), Some(pos)) = (dragging, ui.ctx().pointer_hover_pos()) {
                if src != k as u8 && sr.contains(pos) {
                    p.rect_stroke(r.expand(0.008 * w), 0.034 * w, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
                }
            }
            if resp.drag_stopped() {
                if let (Some(src), Some(pos)) = (dragging, ui.ctx().pointer_interact_pos()) {
                    let target = (0..KEY_COUNT as usize).find(|&j| p.tr(key_rect(j)).contains(pos));
                    if let Some(t) = target.filter(|&t| t as u8 != src) {
                        swap = Some((src, t as u8));
                    }
                }
                ui.data_mut(|d| d.remove::<u8>(drag_id));
            }
            if resp.hovered() && dragging.is_none() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
        }
        if resp.hovered() {
            p.rect_stroke(r, 0.03 * w, Stroke::new(1.0, Color32::from_rgb(110, 112, 120)), StrokeKind::Outside);
        }
        if kv.playing {
            glow_rect(&p, r, 0.03 * w, view.accent, 0.9, gap * 0.8);
        }
        if view.selected == Some(Selected::Key(k as u8)) && !lifted {
            p.rect_stroke(r.expand(0.006 * w), 0.034 * w, Stroke::new(2.5, view.accent), StrokeKind::Outside);
        }
        if resp.clicked() {
            clicked = Some(Selected::Key(k as u8));
        }
    }

    // The dragged key follows the pointer, above everything else / La touche glissée suit le pointeur, au-dessus de tout le reste.
    if let (Some(src), Some(pos)) = (dragging, ui.ctx().pointer_hover_pos()) {
        if ui.input(|i| i.pointer.any_down()) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            let size = p.tr(key_rect(src as usize)).size();
            let ghost = Rect::from_center_size(pos, size);
            let top = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, drag_id));
            top.rect_filled(ghost.expand(6.0), 0.04 * w, with_alpha(Color32::BLACK, 0.35));
            top.rect_filled(ghost, 0.03 * w, Color32::from_rgb(40, 50, 96));
            top.rect_stroke(ghost, 0.03 * w, Stroke::new(1.5, view.accent), StrokeKind::Outside);
            let number = view.orientation.key_number(src);
            draw_key_labels(&top, ghost, w, number, &view.keys[src as usize]);
        } else {
            ui.data_mut(|d| d.remove::<u8>(drag_id));
        }
    }

    // Knobs / Potentiomètres.
    for (n, kv) in view.knobs.iter().enumerate() {
        let mut c = u(if n == 0 { 0.25 } else { 0.75 }, 0.205);
        if view.orientation.is_landscape() {
            // Landscape: centre the knobs across the plate (portrait y 0.035..0.53) and lift
            // them a little so the name under the lower knob keeps some room.
            //
            // Paysage : centre les potentiomètres sur la plaque (y portrait 0.035..0.53) et les
            // remonte légèrement pour laisser de la place au nom sous le potentiomètre du bas.
            c = u(if n == 0 { 0.25 } else { 0.75 }, 0.2825);
            c = p.itp(p.tp(c) - Vec2::new(0.0, 0.045 * w));
        } else if view.orientation == Orientation::PortraitInverse {
            // Upside down the plate is at the bottom: lift the knobs so the name under each one
            // stays on the plate.
            //
            // À l'envers, la plaque est en bas : remonte les potentiomètres pour que le nom sous
            // chacun reste sur la plaque.
            c = p.itp(p.tp(c) - Vec2::new(0.0, 0.06 * w));
        }
        let ring_r = 0.118 * w;
        let cap_r = 0.082 * w;
        let col = c32(kv.color);
        let ring_glow = 0.55 + 0.45 * kv.flash;
        glow_circle(&p, c, ring_r, col, ring_glow, 0.06 * w);
        // Knurled ring / Bague crantée
        p.circle_filled(c, ring_r, Color32::from_rgb(20, 21, 24));
        p.circle_filled(c, ring_r - 0.004 * w, lerp(Color32::from_rgb(20, 21, 24), col, 0.55 * ring_glow));
        for i in 0..24 {
            let a = i as f32 / 24.0 * TAU;
            p.line_segment(
                [c + Vec2::angled(a) * (cap_r + 0.008 * w), c + Vec2::angled(a) * (ring_r - 0.006 * w)],
                Stroke::new(0.006 * w, with_alpha(Color32::from_rgb(12, 12, 14), 0.75)),
            );
        }
        // Cap / Capuchon
        p.circle_filled(c, cap_r + 0.008 * w, Color32::from_rgb(14, 14, 16));
        p.circle_filled(c, cap_r, Color32::from_rgb(52, 53, 58));
        p.circle_filled(c - Vec2::new(0.012 * w, 0.014 * w), cap_r * 0.82, Color32::from_rgb(60, 61, 67));
        p.circle_stroke(c, cap_r, Stroke::new(1.0, Color32::from_rgb(80, 82, 88)));
        // Volume arc around the ring (270°, starting bottom-left) / Arc de volume autour de la bague (270°, départ en bas à gauche).
        let start = 0.75 * PI;
        let arc_r = ring_r + 0.026 * w;
        arc(&p, c, arc_r, start, start + 1.5 * PI, Stroke::new(0.012 * w, Color32::from_rgb(34, 35, 39)));
        if let Some(l) = kv.level {
            let ac = if kv.muted { Color32::from_rgb(120, 120, 128) } else { lerp(col, Color32::WHITE, 0.15) };
            if l > 0.0 {
                arc(&p, c, arc_r, start, start + 1.5 * PI * l, Stroke::new(0.012 * w, ac));
            }
            let label = if kv.muted { tr!("MUET", "MUTED").to_string() } else { format!("{}%", (l * 100.0).round() as i32) };
            p.text(c, Align2::CENTER_CENTER, label, FontId::proportional(super::theme::qsize(0.04 * w)), Color32::from_rgb(225, 227, 232));
        }
        // Target name under the knob / Nom de la cible sous le potentiomètre.
        let name: String = if kv.name.chars().count() > 18 {
            kv.name.chars().take(17).collect::<String>() + "…"
        } else {
            kv.name.clone()
        };
        p.raw().text(p.tp(c) + Vec2::new(0.0, ring_r + 0.07 * w), Align2::CENTER_CENTER, name, FontId::proportional(super::theme::qsize(0.036 * w)), lerp(col, Color32::WHITE, 0.4));

        let hit = Rect::from_center_size(c, Vec2::splat(2.0 * (ring_r + 0.03 * w)));
        let id = ui.make_persistent_id(("deck_knob", n));
        let resp = ui.interact(p.tr(hit), id, Sense::click());
        if view.selected == Some(Selected::Knob(n as u8)) {
            p.circle_stroke(c, arc_r + 0.025 * w, Stroke::new(2.5, view.accent));
        } else if resp.hovered() {
            p.circle_stroke(c, arc_r + 0.025 * w, Stroke::new(1.0, Color32::from_rgb(110, 112, 120)));
        }
        if resp.clicked() {
            clicked = Some(Selected::Knob(n as u8));
        }
    }

    // Status LED: green when the deck is connected, off otherwise / LED d'état : verte quand le deck est connecté, éteinte sinon.
    let led_pos = u(0.1, 0.475);
    let dot = 0.022 * w;
    if view.connected {
        let green = Color32::from_rgb(60, 220, 110);
        glow_circle(&p, led_pos, dot, green, 0.9, 0.03 * w);
        p.circle_filled(led_pos, dot, lerp(green, Color32::WHITE, 0.25));
    } else {
        p.circle_filled(led_pos, dot, Color32::from_rgb(30, 31, 34));
        p.circle_stroke(led_pos, dot, Stroke::new(1.0, Color32::from_rgb(55, 56, 62)));
    }

    DeckResponse { clicked, swap }
}

/// Key number (top-left), action icon (top-right) and caption (bottom-left), upright.
///
/// Numéro de touche (en haut à gauche), icône d'action (en haut à droite) et légende (en bas à gauche), à l'endroit.
fn draw_key_labels(sp: &Painter, sr: Rect, w: f32, number: u8, kv: &KeyView) {
    let txt = Color32::from_rgb(232, 236, 255);
    let dim = Color32::from_rgb(118, 128, 172);
    let pad = 0.024 * w;
    sp.text(sr.left_top() + Vec2::new(pad, pad * 0.7), Align2::LEFT_TOP, format!("{number}"), FontId::proportional(super::theme::qsize(0.034 * w)), dim);
    if !kv.icon.is_empty() {
        sp.text(sr.right_top() + Vec2::new(-pad, pad * 0.8), Align2::RIGHT_TOP, kv.icon, FontId::proportional(super::theme::qsize(0.042 * w)), with_alpha(txt, 0.75));
    }
    if !kv.caption.is_empty() {
        let (cap, font) = super::widgets::fit_text(sp, &kv.caption, sr.width() - 2.0 * pad, 0.04 * w, 0.03 * w);
        sp.text(sr.left_bottom() + Vec2::new(pad, -pad * 0.8), Align2::LEFT_BOTTOM, cap, font, txt);
    }
}
