//! Keys page: the deck in the middle (click to select, drag onto another key to swap), the
//! inspector of the selected key on the right.
//!
//! Page des touches : le deck au centre (cliquer pour sélectionner, glisser sur une autre touche
//! pour échanger), l'inspecteur de la touche sélectionnée à droite.

use std::time::Duration;

use eframe::egui::{self, RichText};

use super::deck_visual::Selected;
use super::theme::{icon, Palette, WARN};
use super::widgets;
use crate::app::{DeckApp, Page};
use crate::config::{FxEffect, KeyAction};
use crate::shortcut::Shortcut;

pub fn center(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    // The deck sends codes the app does not know: the vendor configuration is still on it.
    // Le deck envoie des codes inconnus de l'appli : la configuration d'usine est encore active.
    let unknown = app.live.last_unknown;
    if let Some((sig, t)) = unknown {
        if t.elapsed() < Duration::from_secs(60) {
            widgets::card(ui, p, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(trf!(
                            "{} Le deck envoie « {sig} », un code inconnu : il faut le configurer (une seule fois).",
                            "{} The deck sends “{sig}”, an unknown code: it needs to be set up (once).",
                            icon::WARN
                        ))
                        .color(WARN),
                    );
                    if widgets::primary_button(ui, p, &format!("{}  {}", icon::SETTINGS, tr!("Configurer le deck…", "Set up the deck…")), 0.0).clicked() {
                        app.page = Page::Device;
                        super::wizard::start(app);
                    }
                });
            });
            ui.add_space(12.0);
        }
    }

    let deck_card = |app: &mut DeckApp, ui: &mut egui::Ui, w: f32, h: f32| {
        widgets::card(ui, p, |ui| {
            let resp = super::show_deck(app, ui, p, w, h, true);
            match resp.clicked {
                Some(Selected::Key(k)) => app.selected = Selected::Key(k),
                Some(Selected::Knob(n)) => {
                    app.selected_knob = n;
                    app.page = Page::Knobs;
                }
                None => {}
            }
        });
    };
    let mut tips = vec![
            tr!("Clique une touche pour la modifier dans l'inspecteur.", "Click a key to edit it in the inspector."),
            tr!(
                "Glisse une touche sur une autre : leurs actions, leurs noms et leurs couleurs s'échangent.",
                "Drag a key onto another one: their actions, names and colours are swapped."
            ),
    ];
    // Not true of the codes of an earlier version (see super::codes_strip).
    // Faux pour les codes d'une version précédente (voir super::codes_strip).
    if !app.live.former_codes {
        tips.push(tr!(
            "Le deck envoie des codes multimédia que rien d'autre n'utilise : l'appli les reconnaît dans n'importe quelle fenêtre, et les jeux ne les voient pas.",
            "The deck sends media codes nothing else uses: the app recognises them in any window, and games do not see them."
        ));
    }
    let (w, h) = super::deck_card_size(app, ui.available_width() - 36.0);
    deck_card(app, ui, w, h);
    widgets::tips(ui, p, &tips);
}

/// Inspector of the selected key.
///
/// Inspecteur de la touche sélectionnée.
pub fn inspector(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    let k = match app.selected {
        Selected::Key(k) => k,
        Selected::Knob(_) => {
            app.selected = Selected::Key(0);
            0
        }
    };
    let idx = k as usize;
    let num = app.config.ui.orientation.key_number(k);
    ui.horizontal(|ui| {
        widgets::section(ui, p, tr!("Inspecteur", "Inspector"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(trf!("Touche {num}", "Key {num}")).size(12.0).color(p.accent_light));
        });
    });
    ui.add_space(8.0);

    // Name shown on the key / Nom affiché sur la touche.
    widgets::field_label(ui, p, tr!("Nom affiché sur la touche", "Name shown on the key"));
    let hint = app.config.keys[idx].caption();
    ui.add(
        egui::TextEdit::singleline(&mut app.config.keys[idx].label)
            .hint_text(if hint.is_empty() { trf!("Touche {num}", "Key {num}") } else { hint })
            .desired_width(f32::INFINITY)
            .margin(egui::Margin::symmetric(10, 7)),
    );
    ui.add_space(10.0);

    // Action type / Type d'action.
    widgets::field_label(ui, p, tr!("Action", "Action"));
    let current = app.config.keys[idx].action.clone();
    let choices = [
        (KeyAction::None, icon::NONE, tr!("Aucune", "None")),
        (
            match &current {
                s @ KeyAction::Sound { .. } => s.clone(),
                _ => KeyAction::Sound { path: Default::default(), volume: 1.0, looping: false, stop_others: false },
            },
            icon::VOLUME,
            tr!("Son", "Sound"),
        ),
        (
            match &current {
                s @ KeyAction::Shortcut { .. } => s.clone(),
                _ => KeyAction::Shortcut { shortcut: Shortcut::NONE },
            },
            icon::KEYBOARD,
            tr!("Raccourci", "Shortcut"),
        ),
        (
            match &current {
                s @ KeyAction::Launch { .. } => s.clone(),
                _ => KeyAction::Launch { path: Default::default(), args: String::new() },
            },
            icon::LAUNCH,
            tr!("Lancer", "Launch"),
        ),
        (KeyAction::StopSounds, icon::STOP, tr!("Stop sons", "Stop sounds")),
        (
            match &current {
                s @ KeyAction::SwitchProfile { .. } => s.clone(),
                _ => KeyAction::SwitchProfile { target: None },
            },
            icon::PROFILE,
            tr!("Profil", "Profile"),
        ),
    ];
    let sp = 6.0;
    let w = ((ui.available_width() - 2.0 * sp) / 3.0).floor();
    egui::Grid::new("action_tiles").spacing([sp, sp]).show(ui, |ui| {
        for (i, (c, ic, label)) in choices.into_iter().enumerate() {
            let selected = std::mem::discriminant(&c) == std::mem::discriminant(&current);
            if widgets::tile(ui, p, selected, ic, label, w).clicked() && !selected {
                app.cancel_capture();
                let start = matches!(&c, KeyAction::Shortcut { shortcut } if !shortcut.is_set());
                app.config.keys[idx].action = c;
                if start {
                    app.start_capture(k); // go straight to recording / passer directement à l'enregistrement
                }
            }
            if i % 3 == 2 {
                ui.end_row();
            }
        }
    });
    ui.add_space(12.0);

    match app.config.keys[idx].action.clone() {
        KeyAction::None => widgets::hint(ui, p, tr!("Cette touche ne fait rien.", "This key does nothing.")),
        KeyAction::StopSounds => widgets::hint(
            ui,
            p,
            tr!("Arrête tous les sons en cours, y compris ceux en boucle.", "Stops every sound playing, looping ones included."),
        ),
        KeyAction::Sound { path, volume, looping, stop_others } => sound(app, ui, p, k, path, volume, looping, stop_others),
        KeyAction::Launch { path, args } => launch(app, ui, p, k, path, args),
        KeyAction::SwitchProfile { target } => profile(app, ui, p, k, target),
        KeyAction::Shortcut { shortcut } => shortcut_editor(app, ui, p, k, shortcut),
    }

    // LED colour of this key (custom firmware) / Couleur LED de cette touche (firmware personnalisé).
    if app.fw.is_some() {
        ui.add_space(14.0);
        ui.separator();
        ui.add_space(6.0);
        widgets::field_label(ui, p, tr!("Couleur de la touche", "Key colour"));
        if app.config.led.external {
            widgets::hint(
                ui,
                p,
                tr!(
                    "Les LED sont laissées à une autre appli (réglage de la page Éclairage).",
                    "The LEDs are left to another app (setting on the Lighting page)."
                ),
            );
        } else if app.config.led.fx.effect == FxEffect::PerKey {
            if let Some(c) = app.config.led.fx.key_colors.get_mut(idx) {
                widgets::color_row(ui, p, c);
            }
        } else {
            widgets::hint(
                ui,
                p,
                tr!(
                    "Les couleurs par touche servent avec l'effet « Par touche ».",
                    "Per-key colours are used by the “Per key” lighting effect."
                ),
            );
            if widgets::ghost_button(ui, p, tr!("Utiliser l'effet Par touche", "Use the Per key effect"), 0.0).clicked() {
                app.config.led.fx.effect = FxEffect::PerKey;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn sound(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette, k: u8, path: std::path::PathBuf, volume: f32, looping: bool, stop_others: bool) {
    let idx = k as usize;
    widgets::field_label(ui, p, tr!("Fichier son", "Sound file"));
    let name = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    widgets::field_box(ui, p, &name, tr!("Aucun fichier", "No file"), ui.available_width()).on_hover_text(path.display().to_string());
    ui.add_space(4.0);
    let mut picked: Option<std::path::PathBuf> = None;
    ui.horizontal(|ui| {
        if widgets::ghost_button(ui, p, &format!("{}  {}", icon::FOLDER, tr!("Parcourir…", "Browse…")), 0.0).clicked() {
            let mut d = rfd::FileDialog::new()
                .set_title(tr!("Son pour la touche", "Sound for the key"))
                .add_filter("Audio", &["mp3", "wav", "ogg", "flac", "m4a", "aac"]);
            if let Some(dir) = path.parent().filter(|d| d.exists()) {
                d = d.set_directory(dir);
            }
            picked = d.pick_file();
        }
        // Pick from the library / Choisir dans la bibliothèque.
        let sounds = app.sounds_cached();
        egui::ComboBox::from_id_salt(("lib_pick", k))
            .selected_text(format!("{}  {}", icon::MUSIC, tr!("Bibliothèque", "Library")))
            .width(150.0)
            .show_ui(ui, |ui| {
                if sounds.is_empty() {
                    ui.label(tr!("Bibliothèque vide", "Library is empty"));
                }
                for (s, _) in sounds {
                    let n = s.file_stem().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                    if ui.selectable_label(*s == path, n).on_hover_text(s.display().to_string()).clicked() {
                        picked = Some(s.clone());
                    }
                }
            });
    });
    if let Some(new_path) = picked {
        if let KeyAction::Sound { path, .. } = &mut app.config.keys[idx].action {
            *path = new_path.clone();
        }
        if !app.config.sound.library.contains(&new_path) {
            app.config.sound.library.push(new_path);
        }
    }
    ui.add_space(8.0);
    widgets::field_label(ui, p, &trf!("Volume · {:.0} %", "Volume · {:.0} %", volume * 100.0));
    let mut vol = volume;
    if ui.add(egui::Slider::new(&mut vol, 0.0..=1.0).show_value(false)).changed() {
        if let KeyAction::Sound { volume, .. } = &mut app.config.keys[idx].action {
            *volume = vol;
        }
    }
    ui.add_space(4.0);
    let mut lp = looping;
    if widgets::toggle(ui, p, &mut lp, tr!("En boucle (réappuyer pour arrêter)", "Loop (press again to stop)")) {
        if let KeyAction::Sound { looping, .. } = &mut app.config.keys[idx].action {
            *looping = lp;
        }
    }
    let mut so = stop_others;
    if widgets::toggle(ui, p, &mut so, tr!("Arrêter les autres sons", "Stop the other sounds")) {
        if let KeyAction::Sound { stop_others, .. } = &mut app.config.keys[idx].action {
            *stop_others = so;
        }
    }
    ui.add_space(10.0);
    let playing = app.playing.contains(&k);
    let label = if playing { format!("{}  {}", icon::STOP, tr!("Arrêter", "Stop")) } else { format!("{}  {}", icon::PLAY, tr!("Tester", "Test")) };
    if widgets::primary_button(ui, p, &label, ui.available_width()).clicked() {
        if playing {
            app.stop_sounds();
        } else if !path.as_os_str().is_empty() {
            app.play_sound(k, path, volume * app.config.sound.volume, true, looping, stop_others);
        }
    }
    widgets::hint(ui, p, tr!("Sortie et volume général : page Sons.", "Output and master volume: Sounds page."));
}

fn launch(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette, k: u8, path: std::path::PathBuf, args: String) {
    let idx = k as usize;
    widgets::field_label(ui, p, tr!("Application, fichier ou adresse web", "Application, file or web address"));
    let mut text = path.to_string_lossy().into_owned();
    if ui
        .add(egui::TextEdit::singleline(&mut text).hint_text("C:\\…\\app.exe, https://…").desired_width(f32::INFINITY).margin(egui::Margin::symmetric(10, 7)))
        .changed()
    {
        if let KeyAction::Launch { path, .. } = &mut app.config.keys[idx].action {
            *path = text.into();
        }
    }
    ui.add_space(4.0);
    if widgets::ghost_button(ui, p, &format!("{}  {}", icon::FOLDER, tr!("Parcourir…", "Browse…")), 0.0).clicked() {
        let mut d = rfd::FileDialog::new()
            .set_title(tr!("Application à lancer", "Application to launch"))
            .add_filter(tr!("Applications et raccourcis", "Applications and shortcuts"), &["exe", "lnk", "bat", "cmd", "url"])
            .add_filter(tr!("Tous les fichiers", "All files"), &["*"]);
        if let Some(dir) = path.parent().filter(|d| d.is_dir()) {
            d = d.set_directory(dir);
        }
        if let Some(new_path) = d.pick_file() {
            if let KeyAction::Launch { path, .. } = &mut app.config.keys[idx].action {
                *path = new_path;
            }
        }
    }
    ui.add_space(8.0);
    widgets::field_label(ui, p, tr!("Arguments (facultatif)", "Arguments (optional)"));
    let mut a = args.clone();
    if ui.add(egui::TextEdit::singleline(&mut a).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(10, 7))).changed() {
        if let KeyAction::Launch { args, .. } = &mut app.config.keys[idx].action {
            *args = a;
        }
    }
    ui.add_space(10.0);
    if widgets::primary_button(ui, p, &format!("{}  {}", icon::PLAY, tr!("Tester", "Test")), ui.available_width()).clicked() {
        if let Err(e) = crate::launch::open(&path, &args) {
            app.live.error(format!("{e:#}"));
        }
    }
}

fn profile(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette, k: u8, target: Option<usize>) {
    let idx = k as usize;
    widgets::field_label(ui, p, tr!("Profil à activer", "Profile to activate"));
    let names: Vec<String> = app.config.profiles.iter().map(|p| p.name.clone()).collect();
    let next = tr!("Profil suivant (en boucle)", "Next profile (cycling)");
    let current = match target {
        None => next.to_string(),
        Some(i) => names.get(i).cloned().unwrap_or_default(),
    };
    let mut choice: Option<Option<usize>> = None;
    egui::ComboBox::from_id_salt(("switch_profile", k)).selected_text(current).width(ui.available_width() - 8.0).show_ui(ui, |ui| {
        if ui.selectable_label(target.is_none(), next).clicked() {
            choice = Some(None);
        }
        for (i, n) in names.iter().enumerate() {
            if ui.selectable_label(target == Some(i), n).clicked() {
                choice = Some(Some(i));
            }
        }
    });
    if let Some(c) = choice {
        app.config.keys[idx].action = KeyAction::SwitchProfile { target: c };
    }
    ui.add_space(4.0);
    widgets::hint(
        ui,
        p,
        tr!(
            "Mets aussi une touche « Profil » dans les autres profils pour pouvoir revenir.",
            "Also put a “Profile” key in the other profiles so you can come back."
        ),
    );
}

fn shortcut_editor(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette, k: u8, shortcut: Shortcut) {
    widgets::field_label(ui, p, tr!("Combinaison de touches", "Key combination"));
    let text = if shortcut.is_set() { shortcut.to_string() } else { tr!("Aucune", "None").to_string() };
    egui::Frame::new()
        .fill(p.field)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(12)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text).font(super::theme::heading(16.0)).color(if shortcut.is_set() { p.text } else { p.text_faint }));
        });
    ui.add_space(8.0);
    if app.capture_for == Some(k) {
        ui.label(RichText::new(trf!("{} Appuie sur la combinaison… (Échap = annuler)", "{} Press the combination… (Esc = cancel)", icon::RECORD)).color(WARN));
        if widgets::ghost_button(ui, p, tr!("Annuler", "Cancel"), ui.available_width()).clicked() {
            app.cancel_capture();
        }
    } else {
        let label = if shortcut.is_set() { tr!("Changer", "Change") } else { tr!("Enregistrer", "Record") };
        if widgets::primary_button(ui, p, &format!("{}  {label}", icon::RECORD), ui.available_width()).clicked() {
            app.start_capture(k);
        }
    }
    widgets::hint(
        ui,
        p,
        tr!(
            "La combinaison est tapée dans la fenêtre active quand tu appuies sur la touche.",
            "The combination is typed into the active window when you press the key."
        ),
    );
}
