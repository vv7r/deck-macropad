use std::time::{Duration, Instant};

use deck_core::mapping::Mapping;
use deck_core::model::{Control, KnobAction, COLUMNS, KEY_COUNT, ROWS};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use super::{ACCENT, OK, WARN};
use crate::app::DebugApp;

const FLASH: Duration = Duration::from_millis(450);
const KEY: f32 = 86.0;
const GAP: f32 = 14.0;
const KNOB_R: f32 = 40.0;

fn flash(app: &DebugApp, c: Control, now: Instant) -> f32 {
    app.live
        .last_hit
        .get(&c)
        .map(|t| 1.0 - (now.saturating_duration_since(*t).as_secs_f32() / FLASH.as_secs_f32()))
        .unwrap_or(0.0)
        .clamp(0.0, 1.0)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

pub fn draw(app: &mut DebugApp, ui: &mut egui::Ui) {
    let now = Instant::now();
    ui.horizontal_top(|ui| {
        deck_view(app, ui, now);
        ui.add_space(16.0);
        ui.vertical(|ui| checklist(app, ui));
    });
    let animating = app.live.last_hit.values().any(|t| now.saturating_duration_since(*t) < FLASH);
    if animating {
        ui.ctx().request_repaint_after(Duration::from_millis(16));
    }
}

fn deck_view(app: &mut DebugApp, ui: &mut egui::Ui, now: Instant) {
    let width = 3.0 * KEY + 2.0 * GAP + 44.0;
    let height = 170.0 + 4.0 * KEY + 3.0 * GAP + 26.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter_at(rect);
    let body = Color32::from_rgb(28, 29, 33);
    let key_bg = Color32::from_rgb(50, 52, 58);
    let text = Color32::from_rgb(220, 220, 225);
    let dim = Color32::from_rgb(140, 140, 150);
    painter.rect_filled(rect, 26.0, body);

    let mut clicked: Option<Vec<Control>> = None;

    // Knobs / Potentiomètres
    for n in 0..2u8 {
        let center = Pos2::new(rect.left() + width * (if n == 0 { 0.27 } else { 0.73 }), rect.top() + 82.0);
        let press = Control::Knob(n, KnobAction::Press);
        let ccw = Control::Knob(n, KnobAction::Ccw);
        let cw = Control::Knob(n, KnobAction::Cw);
        let held = app.live.held.contains(&press);
        let fp = if held { 1.0 } else { flash(app, press, now) };
        painter.circle_filled(center, KNOB_R + 4.0, Color32::from_rgb(70, 72, 80));
        painter.circle_filled(center, KNOB_R, mix(Color32::from_rgb(95, 98, 108), ACCENT, fp));
        // Position indicator: one notch = 15° / Repère angulaire : un cran = 15°.
        let count = |c| *app.live.counts.get(&c).unwrap_or(&0) as f32;
        let angle = (count(cw) - count(ccw)) * 15f32.to_radians() - std::f32::consts::FRAC_PI_2;
        let tip = center + Vec2::angled(angle) * (KNOB_R - 8.0);
        painter.line_segment([center + Vec2::angled(angle) * 12.0, tip], Stroke::new(4.0, text));
        let fl = flash(app, ccw, now);
        let fr = flash(app, cw, now);
        painter.text(
            center - Vec2::new(KNOB_R + 16.0, 0.0),
            Align2::CENTER_CENTER,
            "◀",
            FontId::proportional(22.0),
            mix(Color32::from_rgb(60, 62, 70), OK, fl),
        );
        painter.text(
            center + Vec2::new(KNOB_R + 16.0, 0.0),
            Align2::CENTER_CENTER,
            "▶",
            FontId::proportional(22.0),
            mix(Color32::from_rgb(60, 62, 70), OK, fr),
        );
        painter.text(
            center + Vec2::new(0.0, KNOB_R + 16.0),
            Align2::CENTER_CENTER,
            trf!("Pot. {}", "Knob {}", n + 1),
            FontId::proportional(13.0),
            dim,
        );
        let hit = Rect::from_center_size(center, Vec2::splat(KNOB_R * 2.0));
        let resp = ui
            .interact(hit, ui.scope_id().with(("knob", n)), Sense::click())
            .on_hover_text(trf!(
                "{}\n{}\n{}\nClic : réapprendre ce potentiomètre",
                "{}\n{}\n{}\nClick: learn this knob again",
                sig_line(&app.mapping, ccw),
                sig_line(&app.mapping, press),
                sig_line(&app.mapping, cw)
            ));
        if resp.clicked() {
            clicked = Some(vec![ccw, press, cw]);
        }
    }

    // Keys / Touches
    let grid_left = rect.left() + 22.0;
    let grid_top = rect.top() + 170.0;
    for k in 0..KEY_COUNT {
        let (row, col) = (k / COLUMNS, k % COLUMNS);
        debug_assert!(row < ROWS);
        let min = Pos2::new(
            grid_left + col as f32 * (KEY + GAP),
            grid_top + row as f32 * (KEY + GAP),
        );
        let r = Rect::from_min_size(min, Vec2::splat(KEY));
        let c = Control::Key(k);
        let held = app.live.held.contains(&c);
        let f = if held { 1.0 } else { flash(app, c, now) * 0.7 };
        let learning = app.learn.as_ref().and_then(|l| l.current()) == Some(c);
        painter.rect_filled(r.translate(Vec2::new(0.0, 4.0)), 10.0, Color32::from_rgb(15, 15, 18));
        let base = if learning { mix(key_bg, crate::ui::WARN, 0.5) } else { key_bg };
        painter.rect_filled(r, 10.0, mix(base, ACCENT, f));
        painter.text(r.center(), Align2::CENTER_CENTER, format!("{}", k + 1), FontId::proportional(26.0), text);
        if let Some(sig) = app.mapping.signature_of(c) {
            painter.text(
                r.center_bottom() - Vec2::new(0.0, 12.0),
                Align2::CENTER_CENTER,
                sig.to_string(),
                FontId::proportional(10.0),
                dim,
            );
        }
        if app.live.tested.contains(&c) {
            painter.circle_filled(r.right_top() + Vec2::new(-10.0, 10.0), 5.0, OK);
        }
        let resp = ui
            .interact(r, ui.scope_id().with(("key", k)), Sense::click())
            .on_hover_text(trf!(
                "{}\nClic : réapprendre cette touche",
                "{}\nClick: learn this key again",
                sig_line(&app.mapping, c)
            ));
        if resp.clicked() {
            clicked = Some(vec![c]);
        }
    }

    if let Some(v) = clicked {
        app.start_learn(v);
    }
}

fn sig_line(m: &Mapping, c: Control) -> String {
    match m.signature_of(c) {
        Some(s) => format!("{c} ← {s}"),
        None => trf!("{c} ← (non associé)", "{c} ← (not mapped)"),
    }
}

fn checklist(app: &mut DebugApp, ui: &mut egui::Ui) {
    let all = Control::all();
    let done = all.iter().filter(|c| app.live.tested.contains(c)).count();
    ui.heading(trf!("Test des entrées : {done}/{}", "Input test: {done}/{}", all.len()));
    if done == all.len() {
        ui.label(RichText::new(tr!("✔ Toutes les entrées sont reconnues", "✔ All inputs are recognized")).color(OK).strong());
    }
    ui.horizontal(|ui| {
        if ui.button(tr!("Réinitialiser le test", "Reset the test")).clicked() {
            app.reset_live();
        }
        if app.learn.is_some() {
            if ui.button(tr!("Arrêter l'apprentissage", "Stop learning")).clicked() {
                app.learn = None;
            }
        } else if ui
            .button(tr!("Apprendre les 18 entrées", "Learn the 18 inputs"))
            .on_hover_text(tr!(
                "Associe les codes que le deck envoie actuellement, sans rien écrire dedans",
                "Maps the codes the deck currently sends, without writing anything to it"
            ))
            .clicked()
        {
            app.start_learn(Control::all());
        }
        if ui
            .button(tr!("Mapping preset debug", "Debug preset mapping"))
            .on_hover_text(tr!(
                "Codes multimédia 0x120–0x12B pour les touches, 0x130–0x135 pour les potentiomètres (et ceux des versions précédentes)",
                "Media codes 0x120–0x12B for the keys, 0x130–0x135 for the knobs (and those of earlier versions)"
            ))
            .clicked()
        {
            app.mapping = Mapping::debug_preset();
            app.decoder.reset();
        }
    });
    if let Some(l) = &app.learn {
        if let Some(c) = l.current() {
            ui.label(
                RichText::new(trf!("➡ Actionne : {c}  ({}/{})", "➡ Use: {c}  ({}/{})", l.idx + 1, l.queue.len()))
                    .color(WARN)
                    .size(18.0),
            );
        }
    }
    if let Some((sig, t)) = app.live.last_unknown {
        if t.elapsed() < Duration::from_secs(8) && app.learn.is_none() {
            ui.label(
                RichText::new(trf!(
                    "Code non associé reçu : {sig}. Écris le mapping debug (onglet Programmation) \
                     ou lance l'apprentissage.",
                    "Unmapped code received: {sig}. Write the debug mapping (Programming tab) \
                     or start learning."
                ))
                .color(WARN),
            );
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
    }
    ui.add_space(8.0);
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("checklist").striped(true).num_columns(4).spacing([14.0, 4.0]).show(ui, |ui| {
            ui.strong("");
            ui.strong(tr!("Entrée", "Input"));
            ui.strong(tr!("Appuis", "Presses"));
            ui.strong(tr!("Code attendu", "Expected code"));
            ui.end_row();
            for c in all {
                if app.live.tested.contains(&c) {
                    ui.label(RichText::new("✔").color(OK));
                } else {
                    ui.label("○");
                }
                let mut name = RichText::new(c.to_string());
                if app.live.held.contains(&c) {
                    name = name.color(ACCENT).strong();
                }
                ui.label(name);
                ui.label(app.live.counts.get(&c).copied().unwrap_or(0).to_string());
                ui.label(
                    app.mapping
                        .signature_of(c)
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| "—".into()),
                );
                ui.end_row();
            }
        });
    });
}
