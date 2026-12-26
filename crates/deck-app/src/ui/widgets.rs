//! Building blocks of the design: frosted cards, gradient hero, navigation items, gradient
//! buttons, tiles, switches, segmented controls, ring gauges, colour swatches.
//!
//! Briques visuelles de l'interface : cartes dépolies, bannière dégradée (« hero »), entrées de
//! navigation, boutons dégradés, tuiles, interrupteurs, sélecteurs segmentés, jauges annulaires
//! et nuanciers de couleurs.

use std::f32::consts::PI;

use eframe::egui::{
    self, Align2, Color32, FontId, Margin, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
};

use super::theme::{alpha, gradient_rect, gradient_shape, heading, mix, qsize, Palette};
use crate::config::Rgb;

/// Frosted card filling the available width.
///
/// Carte dépolie occupant toute la largeur disponible.
pub fn card<R>(ui: &mut Ui, p: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(18)
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().slider_width = (ui.available_width() - 70.0).clamp(120.0, 480.0);
            add(ui)
        })
        .inner
}

/// Card with a small title on top.
///
/// Carte surmontée d'un petit titre.
pub fn card_titled<R>(ui: &mut Ui, p: &Palette, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    card(ui, p, |ui| {
        ui.label(RichText::new(title).font(heading(13.5)).color(p.text_dim));
        ui.add_space(6.0);
        add(ui)
    })
}

/// Card whose background is the accent gradient (the "hero" of a page).
///
/// Carte dont le fond utilise le dégradé d'accentuation (bannière principale d'une page).
pub fn hero<R>(ui: &mut Ui, p: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    let bg = ui.painter().add(Shape::Noop);
    let resp = egui::Frame::new()
        .stroke(Stroke::new(1.0, Color32::from_white_alpha(36)))
        .corner_radius(24)
        .inner_margin(Margin::same(20))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
    ui.painter().set(bg, gradient_shape(resp.response.rect, 24.0, &p.gradient(), 25.0, 0.6));
    resp.inner
}

/// One line of text whose capital letters are centred on `at.y` (`align`: where it stands around
/// `at.x`). The middle of a line is not the middle of its letters: in Segoe UI they sit up to 2 px
/// higher, more or less depending on the size.
///
/// Une ligne de texte dont les majuscules sont centrées sur `at.y` (`align` : sa place autour de
/// `at.x`). Le milieu d'une ligne n'est pas le milieu de ses lettres : en Segoe UI, elles sont jusqu'à
/// 2 px plus haut, plus ou moins selon la taille.
fn text_mid(painter: &egui::Painter, at: Pos2, align: egui::Align, text: &str, font: FontId, color: Color32) {
    let capital = painter.layout_no_wrap("H".into(), font.clone(), color);
    let gap = capital.rect.center().y - capital.mesh_bounds.center().y;
    painter.text(at + Vec2::new(0.0, gap), Align2([align, egui::Align::Center]), text, font, color);
}

/// Tips card at the bottom of a page: one tip per line, in italics.
///
/// Carte « Astuces » en bas de page : un conseil par ligne, en italique.
pub fn tips(ui: &mut Ui, p: &Palette, lines: &[&str]) {
    ui.add_space(16.0);
    card(ui, p, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(super::theme::icon::LIGHT).size(15.0).color(p.accent_light));
            ui.label(RichText::new(tr!("Astuces", "Tips")).font(heading(13.5)).color(p.text_dim));
        });
        ui.add_space(4.0);
        for l in lines {
            ui.horizontal_top(|ui| {
                ui.label(RichText::new("•").size(12.5).color(p.text_faint));
                ui.add(egui::Label::new(RichText::new(*l).italics().size(12.5).color(p.text_dim)).wrap());
            });
        }
    });
}

/// Small upper-case label (side panel sections).
///
/// Petit libellé en majuscules (sections du panneau latéral).
pub fn section(ui: &mut Ui, p: &Palette, text: &str) {
    ui.add_space(2.0);
    ui.label(RichText::new(text.to_uppercase()).size(11.0).color(p.text_faint));
}

/// Title inside a card.
///
/// Titre interne d'une carte.
pub fn card_title(ui: &mut Ui, p: &Palette, text: &str) {
    ui.label(RichText::new(text).font(heading(15.0)).color(p.text));
}

/// Small dim label above a field.
///
/// Petit libellé discret au-dessus d'un champ.
pub fn field_label(ui: &mut Ui, p: &Palette, text: &str) {
    ui.label(RichText::new(text).size(12.5).color(p.text_dim));
}

/// Dim help text.
///
/// Texte d'aide discret.
pub fn hint(ui: &mut Ui, p: &Palette, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(p.text_faint));
}

/// Navigation entry (icon + label + optional badge). Triggers immediately on pointer press
/// so switching tabs has zero mouse-release latency.
///
/// Entrée de navigation (icône + libellé + badge optionnel). Réagit dès l'appui du bouton
/// souris afin d'éliminer tout délai au changement d'onglet.
pub fn nav_item(ui: &mut Ui, p: &Palette, selected: bool, icon: &str, label: &str, badge: Option<&str>, compact: bool) -> bool {
    let size = Vec2::new(ui.available_width(), 40.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let pressed_now = resp.hovered() && ui.input(|i| i.pointer.primary_pressed());
    let painter = ui.painter();
    if selected {
        gradient_rect(painter, rect, 12.0, &[p.accent, alpha(p.accent2, 0.6), Color32::TRANSPARENT], 0.0, 0.55);
        painter.rect_filled(
            Rect::from_min_size(rect.left_top() + Vec2::new(0.0, 9.0), Vec2::new(3.0, rect.height() - 18.0)),
            2.0,
            p.accent_light,
        );
    } else if resp.hovered() {
        painter.rect_filled(rect, 12.0, Color32::from_white_alpha(10));
    }
    let col = if selected { p.text } else if resp.hovered() { mix(p.text_dim, p.text, 0.5) } else { p.text_dim };
    if compact {
        painter.text(rect.center(), Align2::CENTER_CENTER, icon, FontId::proportional(18.0), col);
        let resp = resp.on_hover_text(label);
        return pressed_now || resp.clicked();
    }
    painter.text(rect.left_center() + Vec2::new(18.0, 0.0), Align2::CENTER_CENTER, icon, FontId::proportional(16.0), col);
    painter.text(rect.left_center() + Vec2::new(38.0, 0.0), Align2::LEFT_CENTER, label, FontId::proportional(14.0), col);
    if let Some(b) = badge {
        let font = FontId::proportional(11.0);
        let g = painter.layout_no_wrap(b.to_owned(), font.clone(), p.accent3);
        let br = Rect::from_min_size(
            Pos2::new(rect.right() - g.size().x - 22.0, rect.center().y - 9.0),
            Vec2::new(g.size().x + 14.0, 18.0),
        );
        painter.rect_filled(br, 9.0, alpha(p.accent3, 0.15));
        text_mid(painter, br.center(), egui::Align::Center, b, font, p.accent3);
    }
    pressed_now || resp.clicked()
}

/// Upper-case group title in the navigation.
///
/// Titre de groupe en majuscules dans la barre de navigation.
pub fn nav_section(ui: &mut Ui, p: &Palette, text: &str) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(RichText::new(text.to_uppercase()).size(10.5).color(p.text_faint));
    });
    ui.add_space(2.0);
}

fn button_core(ui: &mut Ui, text: &str, min_width: f32, height: f32) -> (Rect, Response, FontId) {
    let font = FontId::proportional(14.0);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE);
    let size = Vec2::new((galley.size().x + 32.0).max(min_width), height);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    (rect, resp, font)
}

/// Gradient button (main action).
///
/// Bouton dégradé (action principale).
pub fn primary_button(ui: &mut Ui, p: &Palette, text: &str, min_width: f32) -> Response {
    let (rect, resp, font) = button_core(ui, text, min_width, 36.0);
    let painter = ui.painter();
    let o = if resp.is_pointer_button_down_on() { 0.8 } else if resp.hovered() { 1.0 } else { 0.92 };
    if resp.hovered() {
        painter.rect_filled(rect.expand(3.0), 15.0, alpha(p.accent, 0.25));
    }
    gradient_rect(painter, rect, 12.0, &p.gradient(), 0.0, o);
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font, p.on_accent);
    resp
}

/// Translucent button (secondary action).
///
/// Bouton translucide (action secondaire).
pub fn ghost_button(ui: &mut Ui, p: &Palette, text: &str, min_width: f32) -> Response {
    let (rect, resp, font) = button_core(ui, text, min_width, 34.0);
    let fill = if resp.is_pointer_button_down_on() {
        Color32::from_white_alpha(30)
    } else if resp.hovered() {
        Color32::from_white_alpha(22)
    } else {
        Color32::from_white_alpha(12)
    };
    let painter = ui.painter();
    painter.rect(rect, 12.0, fill, Stroke::new(1.0, p.border), StrokeKind::Inside);
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font, p.text);
    resp
}

/// Small square tile (icon above a short label), as in the action picker of the inspector.
///
/// Petite tuile carrée (icône au-dessus d'un libellé court), utilisée dans le sélecteur d'actions.
pub fn tile(ui: &mut Ui, p: &Palette, selected: bool, icon: &str, label: &str, width: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 64.0), Sense::click());
    let painter = ui.painter();
    if selected {
        gradient_rect(painter, rect, 14.0, &[p.accent, p.accent2], 35.0, 0.55);
        painter.rect_stroke(rect, 14.0, Stroke::new(1.0, p.accent_light), StrokeKind::Inside);
    } else {
        let fill = if resp.hovered() { Color32::from_white_alpha(18) } else { Color32::from_white_alpha(8) };
        painter.rect(rect, 14.0, fill, Stroke::new(1.0, p.border), StrokeKind::Inside);
    }
    let col = if selected { p.text } else { p.text_dim };
    painter.text(rect.center_top() + Vec2::new(0.0, 22.0), Align2::CENTER_CENTER, icon, FontId::proportional(18.0), col);
    let (t, f) = fit_text(painter, label, rect.width() - 8.0, 12.0, 10.0);
    painter.text(rect.center_top() + Vec2::new(0.0, 47.0), Align2::CENTER_CENTER, t, f, col);
    resp
}

/// Big selectable card (icon, title, subtitle).
///
/// Grande carte sélectionnable (icône, titre, sous-titre).
pub fn action_card(ui: &mut Ui, p: &Palette, selected: bool, icon: &str, title: &str, subtitle: &str, width: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 86.0), Sense::click());
    let painter = ui.painter();
    if selected {
        gradient_rect(painter, rect, 16.0, &[p.accent, p.accent2], 35.0, 0.5);
        painter.rect_stroke(rect, 16.0, Stroke::new(1.0, p.accent_light), StrokeKind::Inside);
    } else {
        let fill = if resp.hovered() { Color32::from_white_alpha(18) } else { Color32::from_white_alpha(8) };
        painter.rect(rect, 16.0, fill, Stroke::new(1.0, p.border), StrokeKind::Inside);
    }
    let dy = if subtitle.is_empty() { 8.0 } else { 0.0 };
    let icol = if selected { p.text } else { p.text_dim };
    painter.text(rect.center_top() + Vec2::new(0.0, 24.0 + dy), Align2::CENTER_CENTER, icon, FontId::proportional(20.0), icol);
    let (t, f) = fit_text(painter, title, rect.width() - 12.0, 14.0, 10.0);
    painter.text(rect.center_top() + Vec2::new(0.0, 51.0 + dy), Align2::CENTER_CENTER, t, f, p.text);
    if !subtitle.is_empty() {
        let (s, sf) = fit_text(painter, subtitle, rect.width() - 12.0, 12.0, 10.0);
        painter.text(rect.center_top() + Vec2::new(0.0, 69.0), Align2::CENTER_CENTER, s, sf, if selected { p.text } else { p.text_faint });
    }
    resp
}

/// Switch with a label on its right. Returns true when toggled.
///
/// Interrupteur à bascule avec libellé à droite. Renvoie `true` en cas de changement.
pub fn toggle(ui: &mut Ui, p: &Palette, on: &mut bool, label: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(40.0, 22.0), Sense::click());
        if resp.clicked() {
            *on = !*on;
            changed = true;
        }
        let t = ui.ctx().animate_bool(resp.id, *on);
        let painter = ui.painter();
        painter.rect_filled(rect, 11.0, Color32::from_white_alpha(28));
        if t > 0.0 {
            gradient_rect(painter, rect, 11.0, &[p.accent, p.accent2], 0.0, t);
        }
        let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, t);
        painter.circle_filled(Pos2::new(x, rect.center().y), 8.0, Color32::WHITE);
        ui.add_space(4.0);
        if ui.add(egui::Label::new(RichText::new(label).color(p.text)).sense(Sense::click())).clicked() {
            *on = !*on;
            changed = true;
        }
    });
    changed
}

/// Segmented control. Returns the index clicked, if any.
///
/// Sélecteur segmenté. Renvoie l'indice cliqué le cas échéant.
pub fn segmented(ui: &mut Ui, p: &Palette, labels: &[&str], selected: usize) -> Option<usize> {
    let mut out = None;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::hover());
    ui.painter().rect(rect, 12.0, p.field, Stroke::new(1.0, p.border), StrokeKind::Inside);
    // Equal parts, unless a label is too long for its own: the free space is then shared out instead,
    // so that every label keeps the same size.
    // Parts égales, sauf si un libellé est trop long pour la sienne : on répartit alors l'espace libre,
    // pour que tous les libellés gardent la même taille.
    let inner = rect.width() - 8.0;
    let texts: Vec<f32> =
        labels.iter().map(|l| ui.painter().layout_no_wrap((*l).to_owned(), FontId::proportional(12.0), Color32::WHITE).size().x).collect();
    let n = labels.len().max(1) as f32;
    let free = (inner - texts.iter().sum::<f32>()) / n;
    let shared = free >= 8.0 && texts.iter().any(|t| t + 16.0 > inner / n);
    let mut x = rect.left() + 4.0;
    for (i, l) in labels.iter().enumerate() {
        let w = if shared { texts[i] + free } else { inner / n };
        let r = Rect::from_min_size(Pos2::new(x, rect.top() + 4.0), Vec2::new(w, rect.height() - 8.0));
        x += w;
        let resp = ui.interact(r, ui.make_persistent_id(("seg", i, *l)), Sense::click());
        let painter = ui.painter();
        if i == selected {
            gradient_rect(painter, r, 9.0, &[p.accent, p.accent2], 0.0, 0.7);
        } else if resp.hovered() {
            painter.rect_filled(r, 9.0, Color32::from_white_alpha(12));
        }
        let (t, f) = fit_text(painter, l, r.width() - 6.0, 12.0, 10.0);
        text_mid(painter, r.center(), egui::Align::Center, &t, f, if i == selected { p.text } else { p.text_dim });
        if resp.clicked() {
            out = Some(i);
        }
    }
    out
}

/// Small coloured status pill with a dot.
///
/// Petite pastille d'état colorée précédée d'un point lumineux.
pub fn status_pill(ui: &mut Ui, color: Color32, text: &str) {
    let font = FontId::proportional(12.0);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), color);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(galley.size().x + 28.0, 20.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 10.0, alpha(color, 0.15));
    let dot = rect.left_center() + Vec2::new(11.0, 0.0);
    painter.circle_filled(dot, 6.0, alpha(color, 0.25));
    painter.circle_filled(dot, 3.5, color);
    text_mid(painter, rect.left_center() + Vec2::new(20.0, 0.0), egui::Align::Min, text, font, color);
}

/// Ring gauge: a circle track with an arc from the top, clockwise, and an optional centre text.
///
/// Jauge annulaire : piste circulaire avec arc horaire partant du haut et texte central optionnel.
#[allow(clippy::too_many_arguments)]
pub fn ring(painter: &egui::Painter, center: Pos2, radius: f32, value: Option<f32>, color: Color32, track: Color32, width: f32, text: &str, text_size: f32, text_color: Color32) {
    painter.circle_stroke(center, radius, Stroke::new(width, track));
    if let Some(v) = value {
        let v = v.clamp(0.0, 1.0);
        if v > 0.0 {
            let start = -PI / 2.0;
            let n = ((v * 48.0).ceil() as usize).max(2);
            let pts: Vec<Pos2> =
                (0..=n).map(|i| center + Vec2::angled(start + v * 2.0 * PI * i as f32 / n as f32) * radius).collect();
            painter.add(Shape::line(pts, Stroke::new(width, color)));
        }
    }
    if !text.is_empty() {
        painter.text(center, Align2::CENTER_CENTER, text, heading(qsize(text_size)), text_color);
    }
}

/// Thin horizontal progress bar with the accent gradient.
///
/// Fine barre de progression horizontale avec dégradé d'accentuation.
pub fn bar(ui: &mut Ui, p: &Palette, value: f32, color: Option<Color32>) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 3.0, Color32::from_white_alpha(20));
    let v = value.clamp(0.0, 1.0);
    if v > 0.0 {
        let fill = Rect::from_min_size(rect.min, Vec2::new((rect.width() * v).max(6.0), rect.height()));
        match color {
            Some(c) => {
                painter.rect_filled(fill, 3.0, c);
            }
            None => gradient_rect(painter, fill, 3.0, &p.gradient(), 0.0, 1.0),
        }
    }
}

/// Inset box showing a value (file name, path…), cut with "…" when too long.
///
/// Encart affichant une valeur (nom de fichier, chemin…), tronquée avec « … » si nécessaire.
pub fn field_box(ui: &mut Ui, p: &Palette, text: &str, placeholder: &str, width: f32) -> Response {
    egui::Frame::new()
        .fill(p.field)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(11, 7))
        .show(ui, |ui| {
            ui.set_width(width - 22.0);
            let rt = if text.is_empty() { RichText::new(placeholder).color(p.text_faint) } else { RichText::new(text).color(p.text) };
            ui.add(egui::Label::new(rt).truncate())
        })
        .inner
}

/// Coloured dot.
///
/// Pastille circulaire colorée.
pub fn dot(ui: &mut Ui, color: Color32) {
    let h = ui.spacing().interact_size.y;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(12.0, h), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.5, color);
}

/// LED presets plus a free colour picker.
///
/// Préréglages de couleurs LED accompagnés d'un sélecteur RVB libre.
pub fn color_row(ui: &mut Ui, p: &Palette, rgb: &mut Rgb) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for (fr, en, preset) in crate::config::FX_PRESETS {
            let selected = *rgb == preset;
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(21.0, 21.0), Sense::click());
            let c = Color32::from_rgb(preset[0], preset[1], preset[2]);
            if selected {
                ui.painter().rect_stroke(rect.expand(2.0), 8.0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
            } else if resp.hovered() {
                ui.painter().rect_stroke(rect.expand(1.5), 9.0, Stroke::new(1.0, p.border_strong), StrokeKind::Outside);
            }
            ui.painter().rect_filled(rect, 6.0, c);
            if resp.on_hover_text(if crate::i18n::is_en() { en } else { fr }).clicked() {
                *rgb = preset;
            }
        }
        ui.add_space(4.0);
        egui::color_picker::color_edit_button_srgb(ui, rgb).on_hover_text(tr!("Autre couleur", "Other colour"));
    });
}

/// Text and quantized font that fit in `max_w` using O(log N) truncation instead of linear layout loops.
///
/// Texte et police quantifiée tenant dans `max_w` par recherche dichotomique `O(log N)`.
pub fn fit_text(painter: &egui::Painter, text: &str, max_w: f32, size: f32, min_size: f32) -> (String, FontId) {
    let size = qsize(size);
    let min_size = qsize(min_size);
    let width = |t: &str, s: f32| painter.layout_no_wrap(t.to_owned(), FontId::proportional(s), Color32::WHITE).size().x;
    let full = width(text, size);
    if full <= max_w {
        return (text.to_owned(), FontId::proportional(size));
    }
    let scaled = qsize((size * max_w / full.max(1.0)).max(min_size));
    let min_w = width(text, scaled);
    if min_w <= max_w {
        return (text.to_owned(), FontId::proportional(scaled));
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let cand: String = chars[..mid].iter().collect::<String>().trim_end().to_owned() + "…";
        if width(&cand, min_size) <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo == 0 {
        ("…".into(), FontId::proportional(min_size))
    } else {
        let out = chars[..lo].iter().collect::<String>().trim_end().to_owned() + "…";
        (out, FontId::proportional(min_size))
    }
}
