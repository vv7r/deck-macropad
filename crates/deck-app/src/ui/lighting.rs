//! Lighting page: a gallery of effects with painted previews and a live deck in the middle, the
//! settings of the effect on the right.
//!
//! Page Éclairage : galerie d'effets avec aperçus dessinés et deck interactif au centre, réglages
//! de l'effet sélectionné à droite.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};

use super::deck_visual::Selected;
use super::theme::{self, gradient_rect, icon, Palette, BAD, GOOD, WARN};
use super::widgets;
use crate::app::DeckApp;
use crate::config::{FxConfig, FxEffect, FxPress, LedColorCfg, LedModeCfg, Rgb};

fn c32(c: Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Title and subtitle of an original-firmware mode.
///
/// Titre et sous-titre d'un mode du firmware d'origine.
pub fn original_mode_labels(m: LedModeCfg) -> (&'static str, &'static str) {
    match m {
        LedModeCfg::Off => (tr!("Éteint", "Off"), tr!("LED éteintes", "LEDs off")),
        LedModeCfg::Backlight => (tr!("Fixe", "Static"), tr!("Lumière fixe", "Steady light")),
        LedModeCfg::Shock => (tr!("Vague", "Wave"), tr!("Défilement à l'appui", "Runs on each press")),
        LedModeCfg::Shock2 => (tr!("Vague 2", "Wave 2"), tr!("Défilement inverse", "Reverse run")),
        LedModeCfg::Press => (tr!("À l'appui", "On press"), tr!("Touche pressée", "Pressed key")),
        LedModeCfg::BacklightWhite => (tr!("Blanc", "White"), ""),
    }
}

fn color_name(c: LedColorCfg) -> &'static str {
    match c {
        LedColorCfg::White => tr!("Blanc", "White"),
        LedColorCfg::Red => tr!("Rouge", "Red"),
        LedColorCfg::Orange => tr!("Orange", "Orange"),
        LedColorCfg::Yellow => tr!("Jaune", "Yellow"),
        LedColorCfg::Green => tr!("Vert", "Green"),
        LedColorCfg::Cyan => tr!("Cyan", "Cyan"),
        LedColorCfg::Blue => tr!("Bleu", "Blue"),
        LedColorCfg::Purple => tr!("Violet", "Purple"),
    }
}

/// Gallery of the effects (custom firmware) or of the modes (original one).
///
/// Galerie des effets (firmware maison) ou des modes (firmware d'origine).
fn effects(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    let w = ui.available_width();
    let per_row = if w > 760.0 { 5 } else if w > 480.0 { 3 } else { 2 };
    let gap = 12.0;
    let card_w = ((w - gap * (per_row as f32 - 1.0)) / per_row as f32).floor();
    let card_h = 78.0;
    if app.fw.is_some() {
        let fx = app.config.led.fx.clone();
        let mut chosen = None;
        grid(ui, FxEffect::ALL.len(), per_row, card_w, card_h, gap, |ui, i| {
            let e = FxEffect::ALL[i];
            let (title, sub) = e.labels();
            if effect_card(ui, p, card_w, card_h, fx.effect == e, title, sub, |painter, r| paint_effect(painter, r, e, &fx)) {
                chosen = Some(e);
            }
        });
        if let Some(e) = chosen {
            app.config.led.fx.effect = e;
        }
    } else {
        let mut chosen = None;
        let modes: Vec<LedModeCfg> = LedModeCfg::ALL.into_iter().filter(|m| *m != LedModeCfg::BacklightWhite).collect();
        let current = app.config.led.mode;
        let color = super::led_rgb(app.config.led.color);
        grid(ui, modes.len(), per_row, card_w, card_h, gap, |ui, i| {
            let m = modes[i];
            let (title, sub) = original_mode_labels(m);
            if effect_card(ui, p, card_w, card_h, current == m, title, sub, |painter, r| paint_original(painter, r, m, color)) {
                chosen = Some(m);
            }
        });
        if let Some(m) = chosen {
            app.config.led.mode = m;
        }
    }
}

pub fn center(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    let fw = app.fw.is_some();
    // LEDs left to another app: the page keeps its layout; only the press effect is not greyed out.
    // LED laissées à une autre appli : la page garde sa disposition ; seul l'effet à l'appui n'est pas grisé.
    let external = app.config.led.external;
    ui.add_enabled_ui(!external, |ui| effects(app, ui, p));
    ui.add_space(16.0);
    let mut tips = vec![if fw {
        tr!("Calculé par le deck : l'éclairage tourne même appli fermée.", "Computed by the deck: the lighting keeps running with the app closed.")
    } else {
        tr!("Firmware d'origine : un mode et une couleur pour tout le deck.", "Original firmware: one mode and one colour for the whole deck.")
    }];
    tips.push(tr!("Clique une touche de l'aperçu pour voir l'effet à l'appui.", "Click a key in the preview to see the press effect."));
    if fw {
        tips.push(tr!(
            "Les réglages sont envoyés au deck tout de suite et enregistrés dans sa mémoire 2 s après le dernier changement.",
            "Settings are sent to the deck at once and saved in its memory 2 s after the last change."
        ));
    }
    let h = if app.config.ui.orientation.is_landscape() { 330.0 } else { 520.0 };
    // 36 = side margins of the card, so it lines up with the ones above / 36 = marges de la carte, pour l'aligner sur celles du dessus.
    let w = ui.available_width() - 36.0;
    ui.add_enabled_ui(fw || !external, |ui| preview(app, ui, p, w.min(620.0), h));
    ui.add_space(8.0);
    status(app, ui, p);
    if external {
        tips = vec![tr!(
            "Le deck garde son dernier éclairage tant que l'autre appli ne l'a pas changé.",
            "The deck keeps its last lighting until the other app changes it."
        )];
        if fw {
            tips.push(tr!(
                "L'effet à l'appui se règle toujours ici : le deck le joue par-dessus les couleurs de l'autre appli.",
                "The press effect is still set here: the deck plays it over the other app's colours."
            ));
            tips.push(tr!("Clique une touche de l'aperçu pour le voir.", "Click a key in the preview to see it."));
        }
    }
    widgets::tips(ui, p, &tips);
}

/// Live deck of the lighting page: clicking a key plays the press effect on it.
///
/// Aperçu interactif du deck sur la page Éclairage : cliquer une touche joue l'effet à l'appui.
fn preview(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette, w: f32, h: f32) {
    widgets::card(ui, p, |ui| {
        widgets::card_title(ui, p, tr!("Aperçu", "Preview"));
        ui.add_space(6.0);
        let resp = super::show_deck(app, ui, p, w, h, false);
        if let Some(Selected::Key(k)) = resp.clicked {
            app.preview_hit = Some((k, std::time::Instant::now()));
            app.fx_key = k;
            app.selected = Selected::Key(k);
        }
    });
}

/// Lays out `n` cells in rows of `per_row`.
///
/// Dispose `n` cellules par lignes de `per_row`.
fn grid(ui: &mut egui::Ui, n: usize, per_row: usize, w: f32, h: f32, gap: f32, mut cell: impl FnMut(&mut egui::Ui, usize)) {
    let rows = n.div_ceil(per_row);
    for r in 0..rows {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for c in 0..per_row {
                let i = r * per_row + c;
                if i < n {
                    cell(ui, i);
                } else {
                    ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
                }
            }
        });
        if r + 1 < rows {
            ui.add_space(gap - ui.spacing().item_spacing.y);
        }
    }
}

/// Card with a painted preview, a title and a subtitle. Returns true when clicked.
///
/// Carte avec aperçu dessiné, titre et sous-titre. Renvoie `true` au clic.
#[allow(clippy::too_many_arguments)]
fn effect_card(ui: &mut egui::Ui, p: &Palette, w: f32, h: f32, selected: bool, title: &str, sub: &str, paint: impl FnOnce(&egui::Painter, Rect)) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let painter = ui.painter_at(rect.expand(4.0));
    paint(&painter, rect);
    // Darken the bottom for the text / Assombrit le bas pour la lisibilité du texte.
    gradient_rect(&painter, rect, 18.0, &[Color32::TRANSPARENT, Color32::from_black_alpha(170)], 90.0, 1.0);
    painter.text(rect.left_bottom() + Vec2::new(12.0, -28.0), Align2::LEFT_BOTTOM, title, theme::heading(14.0), Color32::WHITE);
    painter.text(rect.left_bottom() + Vec2::new(12.0, -11.0), Align2::LEFT_BOTTOM, sub, FontId::proportional(11.0), Color32::from_white_alpha(200));
    if selected {
        painter.rect_stroke(rect.expand(2.0), 20.0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
        let c = rect.right_top() + Vec2::new(-16.0, 16.0);
        painter.circle_filled(c, 10.0, Color32::WHITE);
        painter.text(c, Align2::CENTER_CENTER, icon::CHECK, FontId::proportional(11.0), p.accent);
    } else {
        painter.rect_stroke(rect, 18.0, Stroke::new(1.0, if resp.hovered() { p.border_strong } else { p.border }), StrokeKind::Inside);
    }
    resp.clicked()
}

fn rainbow_stops() -> [Color32; 6] {
    [
        Color32::from_rgb(244, 63, 94),
        Color32::from_rgb(245, 158, 11),
        Color32::from_rgb(34, 197, 94),
        Color32::from_rgb(34, 211, 238),
        Color32::from_rgb(99, 102, 241),
        Color32::from_rgb(168, 85, 247),
    ]
}

/// Painted preview of a custom-firmware effect with the user's colours.
///
/// Aperçu dessiné d'un effet du firmware maison avec les couleurs choisies.
fn paint_effect(painter: &egui::Painter, r: Rect, e: FxEffect, fx: &FxConfig) {
    let dark = Color32::from_rgb(18, 22, 46);
    match e {
        FxEffect::Off | FxEffect::Reactive | FxEffect::Ripple => {
            gradient_rect(painter, r, 18.0, &[Color32::from_rgb(22, 27, 56), Color32::from_rgb(12, 15, 34)], 90.0, 1.0);
            painter.text(r.right_top() + Vec2::new(-16.0, 16.0), Align2::CENTER_CENTER, icon::POWER, FontId::proportional(15.0), Color32::from_white_alpha(80));
        }
        FxEffect::Static => {
            let c = c32(fx.color);
            gradient_rect(painter, r, 18.0, &[c, theme::mix(c, Color32::BLACK, 0.45)], 120.0, 1.0);
        }
        FxEffect::PerKey => {
            painter.rect_filled(r, 18.0, dark);
            let cell = Vec2::new((r.width() - 20.0) / 4.0, ((r.height() - 54.0) / 2.0).max(6.0));
            for i in 0..8 {
                let c = fx.key_colors.get(i).copied().unwrap_or([0, 60, 255]);
                let pos = r.min + Vec2::new(8.0 + (i % 4) as f32 * (cell.x + 1.3), 6.0 + (i / 4) as f32 * (cell.y + 2.0));
                painter.rect_filled(Rect::from_min_size(pos, cell - Vec2::splat(2.0)), 5.0, c32(c));
            }
        }
        FxEffect::Gradient => {
            let mut stops = vec![c32(fx.gradient_color1), c32(fx.color2)];
            if fx.gradient_three {
                stops.push(c32(fx.color3));
            }
            gradient_rect(painter, r, 18.0, &stops, fx.gradient_angle as f32, 1.0);
        }
        FxEffect::Rainbow => gradient_rect(painter, r, 18.0, &rainbow_stops(), 0.0, 1.0),
        FxEffect::Cycle => {
            let s = rainbow_stops();
            gradient_rect(painter, r, 18.0, &[s[5], s[0], s[1]], 135.0, 1.0);
        }
        FxEffect::Breath => {
            let c = c32(fx.breath_color);
            gradient_rect(painter, r, 18.0, &[dark, theme::mix(dark, c, 0.45), c], 90.0, 1.0);
        }
        FxEffect::Twinkle => {
            painter.rect_filled(r, 18.0, dark);
            let c = c32(fx.twinkle_color);
            for (x, y, s) in [(0.2, 0.25, 2.5), (0.55, 0.2, 1.8), (0.8, 0.4, 2.2), (0.35, 0.5, 1.6), (0.68, 0.62, 2.8), (0.12, 0.62, 1.8)] {
                let pos = Pos2::new(r.left() + r.width() * x, r.top() + r.height() * y);
                theme::radial_glow(painter, pos, s * 6.0, c, 0.5);
                painter.circle_filled(pos, s, Color32::WHITE);
            }
        }
        FxEffect::Fire => {
            let (ember, flame) = (c32(fx.fire_ember), c32(fx.fire_flame));
            gradient_rect(painter, r, 18.0, &[Color32::from_rgb(30, 8, 6), ember, flame], 90.0, 1.0);
        }
    }
}

/// Painted preview of an original-firmware mode.
///
/// Aperçu dessiné d'un mode du firmware d'origine.
fn paint_original(painter: &egui::Painter, r: Rect, m: LedModeCfg, color: Rgb) {
    let c = c32(color);
    let dark = Color32::from_rgb(18, 22, 46);
    match m {
        LedModeCfg::Off => {
            gradient_rect(painter, r, 18.0, &[Color32::from_rgb(22, 27, 56), Color32::from_rgb(12, 15, 34)], 90.0, 1.0);
            painter.text(r.right_top() + Vec2::new(-16.0, 16.0), Align2::CENTER_CENTER, icon::POWER, FontId::proportional(15.0), Color32::from_white_alpha(80));
        }
        LedModeCfg::Backlight | LedModeCfg::BacklightWhite => gradient_rect(painter, r, 18.0, &[c, theme::mix(c, Color32::BLACK, 0.45)], 120.0, 1.0),
        LedModeCfg::Shock | LedModeCfg::Shock2 => {
            let a = if m == LedModeCfg::Shock { 0.0 } else { 180.0 };
            gradient_rect(painter, r, 18.0, &[dark, c, dark], a, 1.0);
        }
        LedModeCfg::Press => {
            gradient_rect(painter, r, 18.0, &[dark, c, dark], 0.0, 1.0);
        }
    }
}

/// Result of the last write to the deck.
///
/// Résultat du dernier envoi au deck.
fn status(app: &DeckApp, ui: &mut egui::Ui, p: &Palette) {
    if app.config.led.external {
        let t = if app.fw.is_some() {
            tr!("LED laissées à une autre appli : Deck ne garde que l'effet à l'appui.", "LEDs left to another app: Deck only keeps the press effect.")
        } else {
            tr!("LED laissées à une autre appli : Deck n'y touche plus.", "LEDs left to another app: Deck leaves them alone.")
        };
        ui.label(RichText::new(t).color(p.text_dim));
    } else if !app.device_connected {
        ui.label(RichText::new(tr!("Deck non branché : l'éclairage sera envoyé dès qu'il le sera.", "Deck not plugged in: the lighting will be sent as soon as it is.")).color(WARN));
        return;
    }
    match &app.led_status {
        Some(Err(e)) => {
            ui.label(RichText::new(trf!("{} Envoi au deck impossible : {e}", "{} Could not send to the deck: {e}", icon::NONE)).color(BAD));
        }
        Some(Ok(())) => {
            let t = if app.fw.is_some() {
                trf!("{} Appliqué au deck (enregistré 2 s après le dernier réglage)", "{} Applied to the deck (saved 2 s after the last change)", icon::CHECK)
            } else {
                trf!("{} Appliqué au deck", "{} Applied to the deck", icon::CHECK)
            };
            ui.label(RichText::new(t).color(GOOD));
        }
        None => {}
    }
}

pub fn side(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    // First, since it decides whether the settings below apply.
    // En premier, puisqu'il décide si les réglages du dessous s'appliquent.
    widgets::section(ui, p, tr!("Contrôle des LED", "LED control"));
    ui.add_space(6.0);
    widgets::toggle(ui, p, &mut app.config.led.external, tr!("Laisser les LED à une autre appli", "Let another app control the LEDs"));
    ui.add_space(14.0);
    let deck_drives = !app.config.led.external;
    if app.fw.is_none() {
        ui.add_enabled_ui(deck_drives, |ui| side_original(app, ui, p));
        return;
    }
    ui.add_enabled_ui(deck_drives, |ui| side_effect(app, ui, p));
    ui.add_space(14.0);
    side_press(&mut app.config.led.fx, ui, p); // drawn by the deck over anything / dessiné par le deck par-dessus tout
    ui.add_space(14.0);
    ui.add_enabled_ui(deck_drives, |ui| side_volume(&mut app.config.led.fx, ui, p));
}

/// Settings of the background effect (custom firmware).
///
/// Réglages de l'effet de fond (firmware maison).
fn side_effect(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    let effect = app.config.led.fx.effect;
    ui.horizontal(|ui| {
        widgets::section(ui, p, effect.labels().0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(tr!("réglages", "settings")).size(11.0).color(p.text_faint));
        });
    });
    ui.add_space(6.0);
    let fx = &mut app.config.led.fx;
    if effect.has_color() {
        widgets::field_label(ui, p, tr!("Couleur", "Colour"));
        widgets::color_row(ui, p, fx.effect_color_mut());
        ui.add_space(6.0);
    }
    if effect == FxEffect::PerKey {
        let k = app.fx_key.min(11) as usize;
        let num = app.config.ui.orientation.key_number(k as u8);
        let fx = &mut app.config.led.fx;
        widgets::field_label(ui, p, &trf!("Touche {num} (clique une touche dans l'aperçu)", "Key {num} (click a key in the preview)"));
        if let Some(c) = fx.key_colors.get_mut(k) {
            widgets::color_row(ui, p, c);
        }
        if widgets::ghost_button(ui, p, tr!("Cette couleur sur toutes les touches", "This colour on every key"), ui.available_width()).clicked() {
            let c = fx.key_colors[k];
            fx.key_colors.iter_mut().for_each(|x| *x = c);
        }
        ui.add_space(6.0);
    }
    let fx = &mut app.config.led.fx;
    if effect == FxEffect::Gradient {
        widgets::field_label(ui, p, tr!("Couleur 1", "Colour 1"));
        widgets::color_row(ui, p, &mut fx.gradient_color1);
        widgets::field_label(ui, p, tr!("Couleur 2", "Colour 2"));
        widgets::color_row(ui, p, &mut fx.color2);
        widgets::toggle(ui, p, &mut fx.gradient_three, tr!("Ajouter une 3ᵉ couleur", "Add a 3rd colour"));
        if fx.gradient_three {
            widgets::field_label(ui, p, tr!("Couleur 3", "Colour 3"));
            widgets::color_row(ui, p, &mut fx.color3);
        }
        widgets::field_label(ui, p, &trf!("Angle · {}°", "Angle · {}°", fx.gradient_angle));
        let mut a = fx.gradient_angle as i32;
        if ui.add(egui::Slider::new(&mut a, 0..=359).show_value(false)).changed() {
            fx.gradient_angle = a as u16;
        }
        ui.horizontal_wrapped(|ui| {
            for (label, deg) in [("0°", 0u16), ("45°", 45), ("90°", 90), ("135°", 135), ("180°", 180), ("225°", 225), ("270°", 270), ("315°", 315)] {
                if ui.selectable_label(fx.gradient_angle == deg, label).clicked() {
                    fx.gradient_angle = deg;
                }
            }
        });
        ui.add_space(6.0);
    }
    if effect == FxEffect::Fire {
        widgets::field_label(ui, p, tr!("Braises", "Embers"));
        widgets::color_row(ui, p, &mut fx.fire_ember);
        widgets::field_label(ui, p, tr!("Flammes", "Flames"));
        widgets::color_row(ui, p, &mut fx.fire_flame);
        ui.add_space(6.0);
    }
    if effect.has_speed() {
        widgets::field_label(ui, p, tr!("Vitesse", "Speed"));
        ui.add(egui::Slider::new(&mut fx.speed, 1..=255).show_value(false));
    }
    if effect != FxEffect::Off {
        widgets::field_label(ui, p, &trf!("Luminosité · {:.0} %", "Brightness · {:.0} %", fx.brightness as f32 / 2.55));
        ui.add(egui::Slider::new(&mut fx.brightness, 8..=255).show_value(false));
    }
}

/// Settings of the press effect (custom firmware).
///
/// Réglages de l'effet à l'appui (firmware maison).
fn side_press(fx: &mut FxConfig, ui: &mut egui::Ui, p: &Palette) {
    widgets::section(ui, p, tr!("À l'appui", "On key press"));
    ui.add_space(6.0);
    let labels: Vec<&str> = FxPress::ALL.iter().map(|x| x.labels().0).collect();
    let cur = FxPress::ALL.iter().position(|x| *x == fx.press).unwrap_or(0);
    if let Some(i) = widgets::segmented(ui, p, &labels, cur) {
        fx.press = FxPress::ALL[i];
    }
    ui.add_space(4.0);
    widgets::hint(ui, p, fx.press.labels().1);
    if fx.press != FxPress::None {
        if fx.press.has_color() {
            widgets::field_label(ui, p, tr!("Couleur", "Colour"));
            widgets::color_row(ui, p, &mut fx.press_color);
        }
        let mut secs = fx.press_tenths as f32 / 10.0;
        widgets::field_label(ui, p, &trf!("Durée · {:.1} s", "Duration · {:.1} s", secs));
        if ui.add(egui::Slider::new(&mut secs, 0.2..=10.0).show_value(false)).changed() {
            fx.press_tenths = (secs * 10.0).round().clamp(2.0, 100.0) as u8;
        }
        widgets::toggle(ui, p, &mut fx.press_fade, tr!("Disparaît en fondu", "Fade out"));
        widgets::field_label(ui, p, &trf!("Luminosité · {:.0} %", "Brightness · {:.0} %", fx.press_brightness as f32 / 2.55));
        ui.add(egui::Slider::new(&mut fx.press_brightness, 8..=255).show_value(false));
    }
}

/// Settings of the volume bar shown on the keys (custom firmware).
///
/// Réglages de la barre de volume affichée sur les touches (firmware maison).
fn side_volume(fx: &mut FxConfig, ui: &mut egui::Ui, p: &Palette) {
    widgets::section(ui, p, tr!("Volume sur les touches", "Volume on the keys"));
    ui.add_space(6.0);
    widgets::toggle(ui, p, &mut fx.volume_on_keys, tr!("Afficher en tournant un potentiomètre", "Show while turning a knob"));
    if fx.volume_on_keys {
        let labels = [tr!("Couleur de la cible", "Target colour"), tr!("Couleur choisie", "Chosen colour")];
        if let Some(i) = widgets::segmented(ui, p, &labels, if fx.volume_target_color { 0 } else { 1 }) {
            fx.volume_target_color = i == 0;
        }
        if fx.volume_target_color {
            widgets::hint(ui, p, tr!("La couleur de l'appli ou de la sortie réglée.", "The colour of the app or output being set."));
        } else {
            widgets::color_row(ui, p, &mut fx.volume_color);
        }
        widgets::field_label(ui, p, &trf!("Luminosité · {:.0} %", "Brightness · {:.0} %", fx.volume_brightness as f32 / 2.55));
        ui.add(egui::Slider::new(&mut fx.volume_brightness, 8..=255).show_value(false));
        widgets::field_label(ui, p, &trf!("Retour à l'effet après · {} ms", "Back to the effect after · {} ms", fx.volume_hold_ms));
        ui.add(egui::Slider::new(&mut fx.volume_hold_ms, 200..=10_000).step_by(100.0).show_value(false));
    }
}

fn side_original(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    widgets::section(ui, p, tr!("Couleur", "Colour"));
    ui.add_space(6.0);
    if !app.config.led.mode.proto().has_color() {
        widgets::hint(ui, p, tr!("Ce mode n'a pas de couleur.", "This mode has no colour."));
    } else {
        ui.horizontal_wrapped(|ui| {
            for c in LedColorCfg::ALL {
                let col = c32(super::led_rgb(c));
                let selected = app.config.led.color == c;
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(30.0, 30.0), Sense::click());
                if selected {
                    ui.painter().rect_stroke(rect.expand(2.5), 11.0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
                }
                ui.painter().rect_filled(rect, 9.0, col);
                if resp.on_hover_text(color_name(c)).clicked() {
                    app.config.led.color = c;
                }
            }
        });
    }
    ui.add_space(10.0);
    let note = match app.config.led.mode {
        LedModeCfg::Shock | LedModeCfg::Shock2 => tr!("À chaque appui, les LED défilent touche par touche.", "On each press the LEDs run key by key."),
        LedModeCfg::Press => tr!("La touche pressée s'allume.", "The pressed key lights up."),
        _ => "",
    };
    if !note.is_empty() {
        widgets::hint(ui, p, note);
    }
    widgets::hint(
        ui,
        p,
        tr!(
            "Le firmware perso du deck ajoute 9 effets, des couleurs par touche et des effets à l'appui (voir le README).",
            "The deck's custom firmware adds 9 effects, per-key colours and press effects (see the README)."
        ),
    );
}
