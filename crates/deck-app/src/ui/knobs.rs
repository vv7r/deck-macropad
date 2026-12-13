//! Knobs page: one card per knob (ring gauge, role, current target) and the inspector of the
//! selected knob (role, step, applications or outputs).
//!
//! Page des potentiomètres : une carte par potentiomètre (jauge annulaire, rôle, cible actuelle)
//! et l'inspecteur du potentiomètre sélectionné (rôle, pas, applications ou sorties).

use eframe::egui::{self, Color32, RichText, Vec2};

use super::theme::{icon, Palette, BAD, WARN};
use super::widgets;
use crate::app::DeckApp;
use crate::config::{app_color, KnobMode, Target, TargetKind, PALETTE};

pub fn center(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    super::page_top(app, ui, p, tr!("Potentiomètres", "Knobs"), "");
    let cols = if ui.available_width() > 640.0 { 2 } else { 1 };
    let mut select = None;
    ui.columns(cols, |c| {
        for n in 0..app.config.knobs.len() {
            let ui = &mut c[n % cols];
            if cols == 1 && n > 0 {
                ui.add_space(12.0);
            }
            if knob_card(app, ui, p, n) {
                select = Some(n as u8);
            }
        }
    });
    if let Some(n) = select {
        app.selected_knob = n;
    }
    ui.add_space(14.0);
    widgets::tips(
        ui,
        p,
        &[
            tr!("Tourner règle le volume de la cible, cliquer passe à la cible suivante.", "Turn to set the target's volume, click to move to the next target."),
            tr!(
                "« Applications » suit les applis qui jouent du son (Spotify, Discord, un jeu…).",
                "“Applications” follows the apps playing sound (Spotify, Discord, a game…)."
            ),
            tr!(
                "« Sortie audio » fait aussi basculer la sortie audio du système au clic. Une sortie a la même couleur sur les deux potentiomètres.",
                "“Audio output” also switches the system audio output on click. An output has the same colour on both knobs."
            ),
            tr!("L'overlay affiche la cible et son volume.", "The overlay shows the target and its volume."),
        ],
    );
}

/// Card of knob `n`. Returns true when clicked.
///
/// Carte du potentiomètre `n`. Renvoie vrai au clic.
fn knob_card(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette, n: usize) -> bool {
    let (color, name, level, muted) = {
        let live = &app.live;
        let (c, name) = super::knob_target(live, n, &app.config.knobs[n]);
        (c, name, live.knob_level[n].map(|s| s.level), live.knob_level[n].is_some_and(|s| s.muted))
    };
    let col = Color32::from_rgb(color[0], color[1], color[2]);
    let selected = app.selected_knob as usize == n;
    let place = app.config.ui.orientation.knob_place(n as u8);
    let role = match app.config.knobs[n].mode() {
        KnobMode::Apps => tr!("Applications", "Applications"),
        KnobMode::Outputs => tr!("Sortie audio", "Audio output"),
    };
    let resp = egui::Frame::new()
        .fill(if selected { p.card_hover } else { p.card })
        .stroke(egui::Stroke::new(if selected { 1.5 } else { 1.0 }, if selected { p.accent_light } else { p.border }))
        .corner_radius(20)
        .inner_margin(egui::Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(112.0), egui::Sense::hover());
                let text = if muted { tr!("Muet", "Muted").to_string() } else { level.map(|l| format!("{:.0}%", l * 100.0)).unwrap_or("—".into()) };
                super::theme::radial_glow(ui.painter(), rect.center(), 70.0, col, 0.18);
                widgets::ring(ui.painter(), rect.center(), 46.0, level, col, Color32::from_white_alpha(22), 8.0, &text, 20.0, p.text);
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(crate::i18n::capitalize(&trf!("Potentiomètre {place}", "{place} knob"))).font(super::theme::heading(16.0)).color(p.text));
                    ui.label(RichText::new(role).size(12.5).color(p.text_dim));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        widgets::dot(ui, col);
                        ui.add(egui::Label::new(RichText::new(name).size(14.0).color(p.text)).truncate());
                    });
                    ui.label(RichText::new(trf!("{:.1} % par cran", "{:.1} % per notch", app.config.knobs[n].step_percent)).size(12.0).color(p.text_faint));
                });
            });
        })
        .response;
    resp.interact(egui::Sense::click()).clicked()
}

/// Inspector of the selected knob.
///
/// Inspecteur du potentiomètre sélectionné.
pub fn inspector(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    let n = (app.selected_knob as usize).min(app.config.knobs.len() - 1);
    let idx = n;
    let place = app.config.ui.orientation.knob_place(n as u8);
    ui.horizontal(|ui| {
        widgets::section(ui, p, tr!("Inspecteur", "Inspector"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(crate::i18n::capitalize(&trf!("Potentiomètre {place}", "{place} knob"))).size(12.0).color(p.accent_light));
        });
    });
    ui.add_space(8.0);
    widgets::field_label(ui, p, tr!("Rôle", "Role"));
    let mode = app.config.knobs[idx].mode();
    let w = ((ui.available_width() - 8.0) / 2.0).floor();
    ui.horizontal(|ui| {
        for m in KnobMode::ALL {
            let (ic, title, sub) = match m {
                KnobMode::Apps => (icon::APPS, tr!("Applications", "Applications"), tr!("Clic : appli suivante", "Click: next app")),
                KnobMode::Outputs => (icon::SPEAKERS, tr!("Sortie audio", "Audio output"), tr!("Clic : sortie suivante", "Click: next output")),
            };
            if widgets::action_card(ui, p, mode == m, ic, title, sub, w).clicked() && mode != m {
                app.config.knobs[idx].mode = Some(m);
                if m == KnobMode::Outputs && app.config.knobs[idx].targets.is_empty() {
                    push_target(app, idx, TargetKind::DefaultOutput);
                }
            }
        }
    });
    ui.add_space(10.0);
    let step = app.config.knobs[idx].step_percent;
    widgets::field_label(ui, p, &trf!("Pas par cran · {step:.1} %", "Step per notch · {step:.1} %"));
    let mut s = step;
    if ui.add(egui::Slider::new(&mut s, 0.5..=10.0).step_by(0.5).show_value(false)).changed() {
        app.config.knobs[idx].step_percent = s;
    }
    ui.add_space(12.0);
    match app.config.knobs[idx].mode() {
        KnobMode::Apps => apps(app, ui, p, n),
        KnobMode::Outputs => outputs(app, ui, p, n),
    }
    if let Some(e) = &app.lists_error {
        ui.label(RichText::new(e).color(BAD));
    }
}

fn apps(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette, n: usize) {
    widgets::section(ui, p, tr!("Applications avec du son", "Applications with sound"));
    ui.add_space(4.0);
    let current = app.live.current_app[n].clone();
    if app.running_apps.is_empty() {
        ui.label(RichText::new(tr!("Aucune application ne joue de son pour le moment.", "No application is playing sound right now.")).color(WARN));
    }
    let mut select: Option<String> = None;
    for a in &app.running_apps {
        let [r, g, b] = app_color(&a.exe);
        let col = Color32::from_rgb(r, g, b);
        let active = current.as_deref() == Some(a.exe.as_str());
        ui.horizontal(|ui| {
            widgets::dot(ui, col);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if active {
                    ui.label(RichText::new(tr!("● active", "● active")).color(p.accent_light));
                } else if ui.small_button(tr!("Activer", "Select")).clicked() {
                    select = Some(a.exe.clone());
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let name = RichText::new(&a.name).color(if active { p.text } else { p.text_dim });
                    ui.add(egui::Label::new(name).truncate()).on_hover_text(&a.exe);
                });
            });
        });
    }
    if let Some(exe) = select {
        app.select_knob_app(n, exe);
    }
    ui.add_space(6.0);
    widgets::hint(ui, p, tr!("La liste se met à jour toute seule.", "The list updates by itself."));
}

fn outputs(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette, n: usize) {
    let idx = n;
    widgets::section(ui, p, tr!("Sorties, dans l'ordre du clic", "Outputs, in click order"));
    ui.add_space(4.0);
    let current = app.live.current_target[idx];
    let len = app.config.knobs[idx].targets.len();
    let mut action: Option<(usize, i32)> = None; // (index, -1 up / +1 down / 0 delete / 2 select) — (indice, -1 monter / +1 descendre / 0 retirer / 2 activer)
    let mut recolor: Option<(TargetKind, [u8; 3])> = None;
    for i in 0..len {
        let active = current % len == i;
        ui.horizontal(|ui| {
            let t = &mut app.config.knobs[idx].targets[i];
            if egui::color_picker::color_edit_button_srgb(ui, &mut t.color)
                .on_hover_text(tr!("Couleur de la bague et de l'overlay", "Colour of the ring and the overlay"))
                .changed()
            {
                recolor = Some((t.kind.clone(), t.color));
            }
            let full = t.kind.name();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button(icon::DELETE).on_hover_text(tr!("Retirer", "Remove")).clicked() {
                    action = Some((i, 0));
                }
                if ui.add_enabled(i + 1 < len, egui::Button::new(icon::DOWN).small()).on_hover_text(tr!("Descendre", "Move down")).clicked() {
                    action = Some((i, 1));
                }
                if ui.add_enabled(i > 0, egui::Button::new(icon::UP).small()).on_hover_text(tr!("Monter", "Move up")).clicked() {
                    action = Some((i, -1));
                }
                if !active && ui.small_button(tr!("Activer", "Select")).clicked() {
                    action = Some((i, 2));
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let name = RichText::new(&full).color(if active { p.text } else { p.text_dim });
                    ui.add(egui::Label::new(if active { name.strong() } else { name }).truncate()).on_hover_text(full.clone());
                });
            });
        });
    }
    if len == 0 {
        ui.label(RichText::new(tr!("Aucune sortie : ajoute-en une ci-dessous.", "No output: add one below.")).color(BAD));
    }
    // One output = one colour, on both knobs / Une sortie = une couleur, sur les deux potentiomètres.
    if let Some((kind, color)) = recolor {
        app.config.set_target_color(&kind, color);
    }
    if let Some((i, op)) = action {
        match op {
            -1 => app.config.knobs[idx].targets.swap(i, i - 1),
            1 => app.config.knobs[idx].targets.swap(i, i + 1),
            0 => {
                app.config.knobs[idx].targets.remove(i);
            }
            _ => {
                let switch_id = match &app.config.knobs[idx].targets[i].kind {
                    TargetKind::Output { id, .. } => Some(id.clone()),
                    _ => None,
                };
                app.select_knob_output(idx, i, switch_id);
            }
        }
    }

    ui.add_space(8.0);
    let used: Vec<TargetKind> = app.config.knobs[idx].targets.iter().map(|t| t.kind.clone()).collect();
    let mut add: Option<TargetKind> = None;
    let combo = egui::ComboBox::from_id_salt(("add_target", n))
        .selected_text(format!("{}  {}", icon::ADD, tr!("Ajouter une sortie…", "Add an output…")))
        .width(ui.available_width() - 8.0)
        .show_ui(ui, |ui| {
            let mut entry = |ui: &mut egui::Ui, kind: TargetKind, label: String| {
                if !used.contains(&kind) && ui.selectable_label(false, label).clicked() {
                    add = Some(kind);
                }
            };
            entry(ui, TargetKind::DefaultOutput, format!("{}  {}", icon::SPEAKERS, tr!("Sortie Windows par défaut", "Windows default output")));
            ui.separator();
            for o in &app.outputs {
                entry(ui, TargetKind::Output { id: o.id.clone(), name: o.name.clone() }, format!("{}  {}", icon::SPEAKERS, o.name));
            }
        });
    // Refresh the list each time the menu opens (devices plugged / unplugged).
    // Actualise la liste à chaque ouverture du menu (périphériques branchés / débranchés).
    let open = combo.inner.is_some();
    if open && !app.add_combo_open {
        app.refresh_lists();
    }
    app.add_combo_open = open;
    if let Some(kind) = add {
        push_target(app, idx, kind);
    }
}

fn push_target(app: &mut DeckApp, idx: usize, kind: TargetKind) {
    // Same output on the other knob: same colour. Otherwise a colour no target uses yet.
    // Même sortie sur l'autre potentiomètre : même couleur. Sinon une couleur encore inutilisée.
    let existing = app.config.knobs.iter().flat_map(|k| k.targets.iter()).find(|t| t.kind == kind).map(|t| t.color);
    let used: Vec<[u8; 3]> = app.config.knobs.iter().flat_map(|k| k.targets.iter().map(|t| t.color)).collect();
    let color = existing.unwrap_or_else(|| PALETTE.iter().copied().find(|c| !used.contains(c)).unwrap_or(PALETTE[0]));
    app.config.knobs[idx].targets.push(Target { kind, color });
}
