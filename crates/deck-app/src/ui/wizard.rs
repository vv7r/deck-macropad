//! "Set up the deck" wizard: write the app's codes once, then map every physical control
//! by pressing it (the deck's internal numbering does not follow its physical layout).
//!
//! Assistant « Configurer le deck » : écrit une fois les codes neutres de l'appli, puis associe
//! chaque contrôle physique en le faisant actionner (la numérotation interne du deck ne suit pas
//! sa disposition physique).

use std::time::{Duration, Instant};

use deck_core::mapping::Signature;
use deck_core::model::{Control, KnobAction};
use eframe::egui::{self, RichText};

use super::deck_visual::{self, Selected};
use super::theme::{icon, BAD, GOOD as OK, WARN};
use super::widgets;
use crate::app::DeckApp;
use crate::config::MappingEntry;

pub enum Wizard {
    /// Step 1: write the codes into the deck / Étape 1 : écrire les codes dans le deck.
    Write { error: bool },
    /// Step 2: press each control in turn / Étape 2 : actionner chaque contrôle à tour de rôle.
    Calibrate {
        idx: usize,
        learned: Vec<(Control, Signature)>,
        last: Option<(Signature, Instant)>,
        warn: Option<String>,
    },
    Done,
}

fn order() -> Vec<Control> {
    Control::all()
}

fn instruction(c: Control, o: crate::config::Orientation) -> String {
    match c {
        Control::Key(k) => trf!(
            "Appuie sur la touche {} (celle qui est entourée)",
            "Press key {} (the one outlined)",
            o.key_number(k)
        ),
        Control::Knob(n, KnobAction::Ccw) => trf!(
            "Tourne le potentiomètre {} d'un cran vers la GAUCHE (sens inverse des aiguilles d'une montre)",
            "Turn the {} knob one notch to the LEFT (anticlockwise)",
            o.knob_place(n)
        ),
        Control::Knob(n, KnobAction::Cw) => trf!(
            "Tourne le potentiomètre {} d'un cran vers la DROITE (sens des aiguilles d'une montre)",
            "Turn the {} knob one notch to the RIGHT (clockwise)",
            o.knob_place(n)
        ),
        Control::Knob(n, KnobAction::Press) => {
            trf!("Appuie (clic) sur le potentiomètre {}", "Press (click) the {} knob", o.knob_place(n))
        }
    }
}

pub fn start(app: &mut DeckApp) {
    app.wizard = Some(Wizard::Write { error: false });
}

pub fn on_program_done(app: &mut DeckApp, ok: bool) {
    if matches!(app.wizard, Some(Wizard::Write { .. })) {
        if ok {
            begin_calibration(app);
        } else {
            app.wizard = Some(Wizard::Write { error: true });
        }
    }
}

fn begin_calibration(app: &mut DeckApp) {
    app.set_calibrating(true);
    app.wizard = Some(Wizard::Calibrate { idx: 0, learned: Vec::new(), last: None, warn: None });
}

pub fn cancel(app: &mut DeckApp) {
    app.set_calibrating(false);
    app.programming_deck = false;
    app.wizard = None;
}

/// Consume signatures collected by the engine. Called every frame.
///
/// Consomme les signatures reçues du moteur. Appelé à chaque image.
pub fn poll(app: &mut DeckApp) {
    let sigs: Vec<Signature> = std::mem::take(&mut app.live.calib_sigs);
    if sigs.is_empty() {
        return;
    }
    let Some(Wizard::Calibrate { idx, learned, last, warn }) = app.wizard.as_mut() else { return };
    let all = order();
    for sig in sigs {
        // A knob notch can produce a burst of identical events: ignore repeats.
        // Un cran de potentiomètre peut émettre une rafale d'événements identiques : on ignore les doublons.
        if let Some((s, t)) = last {
            if *s == sig && t.elapsed() < Duration::from_millis(400) {
                *t = Instant::now();
                continue;
            }
        }
        *last = Some((sig, Instant::now()));
        if let Some((c, _)) = learned.iter().find(|(_, s)| *s == sig) {
            *warn = Some(trf!(
                "Ce code est déjà associé à « {c} ». Actionne bien le contrôle entouré.",
                "This code is already linked to “{c}”. Use the outlined control."
            ));
            continue;
        }
        let Some(&control) = all.get(*idx) else { break };
        learned.push((control, sig));
        *idx += 1;
        *warn = None;
    }
    if *idx >= all.len() {
        let entries: Vec<MappingEntry> =
            learned.iter().map(|&(control, signature)| MappingEntry { control, signature }).collect();
        app.config.mapping = entries;
        app.config.complete_mapping();
        app.set_calibrating(false);
        app.wizard = Some(Wizard::Done);
    }
}

pub fn draw(app: &mut DeckApp, ui: &mut egui::Ui) {
    let Some(w) = &app.wizard else { return };
    let p = super::theme::palette(app.config.ui.theme);
    ui.label(
        RichText::new(format!("{}  {}", icon::SETTINGS, tr!("Configurer le deck", "Set up the deck")))
            .font(super::theme::heading(18.0)),
    );
    ui.add_space(6.0);
    match w {
        Wizard::Write { error } => {
            let error = *error;
            ui.label(
                RichText::new(tr!(
                    "Étape 1 / 2 : écrire les codes de l'appli dans le deck",
                    "Step 1 / 2: write the app's codes into the deck"
                ))
                .strong(),
            );
            widgets::hint(
                ui,
                &p,
                tr!(
                    "Le deck reçoit des codes multimédia que rien d'autre n'utilise, ni le système, ni les jeux. C'est enregistré dans sa mémoire : à faire une seule fois, ou après avoir utilisé l'appli d'origine.",
                    "The deck gets media codes nothing else uses, neither the system nor games. They are stored in its memory: do it once, or after using the vendor app."
                ),
            );
            if error {
                ui.label(
                    RichText::new(tr!("L'écriture a échoué (voir le journal).", "Writing failed (see the log)."))
                        .color(BAD),
                );
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let can = app.device_connected && !app.programming_deck;
                let btn_label = if app.programming_deck {
                    tr!("Écriture en cours…", "Writing…").to_string()
                } else {
                    format!("{}  {}", icon::EDIT, tr!("Écrire les codes", "Write the codes"))
                };
                if can && widgets::primary_button(ui, &p, &btn_label, 0.0).clicked() {
                    app.request_program_deck();
                }
                if !app.programming_deck
                    && widgets::ghost_button(ui, &p, tr!("Déjà fait → calibrer", "Already done → calibrate"), 0.0)
                        .clicked()
                {
                    begin_calibration(app);
                }
                if widgets::ghost_button(ui, &p, tr!("Annuler", "Cancel"), 0.0).clicked() {
                    cancel(app);
                }
            });
            if !app.device_connected {
                ui.label(
                    RichText::new(tr!("Deck non détecté : branche-le.", "Deck not detected: plug it in.")).color(BAD),
                );
            }
        }
        Wizard::Calibrate { idx, warn, .. } => {
            let all = order();
            let (idx, warn) = (*idx, warn.clone());
            let Some(&current) = all.get(idx) else { return };
            ui.label(
                RichText::new(trf!(
                    "Étape 2 / 2 : calibration ({}/{})",
                    "Step 2 / 2: calibration ({}/{})",
                    idx + 1,
                    all.len()
                ))
                .strong(),
            );
            ui.add(egui::ProgressBar::new(idx as f32 / all.len() as f32).desired_width(380.0));
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!("→ {}", instruction(current, app.config.ui.orientation)))
                    .size(18.0)
                    .color(WARN),
            );
            if let Some(w) = warn {
                ui.label(RichText::new(w).color(BAD));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(idx > 0, egui::Button::new(tr!("← Revenir d'un pas", "← One step back")))
                    .clicked()
                {
                    if let Some(Wizard::Calibrate { idx, learned, last, warn }) = app.wizard.as_mut() {
                        learned.pop();
                        *idx -= 1;
                        *last = None;
                        *warn = None;
                    }
                }
                if ui.button(tr!("Recommencer", "Start over")).clicked() {
                    begin_calibration(app);
                }
                if ui.button(tr!("Annuler", "Cancel")).clicked() {
                    cancel(app);
                }
            });
            ui.add_space(8.0);
            // Visual with the control to press highlighted / Visuel mettant en évidence le contrôle à actionner.
            let mut view = super::build_view(app, &p, ui.input(|i| i.time), false);
            view.selected = Some(match current {
                Control::Key(k) => Selected::Key(k),
                Control::Knob(n, _) => Selected::Knob(n),
            });
            let width = if view.orientation.is_landscape() { 460.0 } else { 300.0 };
            deck_visual::show(ui, &view, width);
        }
        Wizard::Done => {
            ui.label(
                RichText::new(trf!(
                    "{} Deck configuré : chaque touche et chaque potentiomètre est reconnu.",
                    "{} Deck set up: every key and knob is recognised.",
                    icon::CHECK
                ))
                .color(OK)
                .size(16.0),
            );
            widgets::hint(
                ui,
                &p,
                tr!(
                    "Tous les autres réglages (sons, raccourcis, cibles, overlay, éclairage) s'enregistrent automatiquement.",
                    "Every other setting (sounds, shortcuts, targets, overlay, lighting) is saved automatically."
                ),
            );
            if widgets::primary_button(ui, &p, tr!("Terminer", "Finish"), 0.0).clicked() {
                app.wizard = None;
            }
        }
    }
}
