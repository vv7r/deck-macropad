//! Sounds page: the sound library (files added by the user plus every file used by a key),
//! with preview, assignment to the selected key, and the output shared by all sounds.
//!
//! Page « Sons » : la bibliothèque de sons (fichiers ajoutés par l'utilisateur ainsi que tous ceux
//! utilisés par une touche), avec écoute, attribution à la touche sélectionnée et sortie commune.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, RichText, Vec2};

use super::deck_visual::Selected;
use super::theme::{icon, Palette, BAD, WARN};
use super::widgets;
use crate::app::{DeckApp, PREVIEW_KEY};
use crate::config::KeyAction;

const AUDIO_EXT: [&str; 6] = ["mp3", "wav", "ogg", "flac", "m4a", "aac"];

fn is_audio(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| AUDIO_EXT.contains(&e.to_ascii_lowercase().as_str()))
}

fn add_to_library(app: &mut DeckApp, files: impl IntoIterator<Item = PathBuf>) -> usize {
    let mut n = 0;
    for f in files {
        if is_audio(&f) && !app.config.sound.library.contains(&f) {
            app.config.sound.library.push(f);
            n += 1;
        }
    }
    if n > 0 {
        app.invalidate_sounds_cache();
        app.ensure_sounds_cache();
    }
    n
}

pub fn page(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    super::page_top(app, ui, p, tr!("Sons", "Sounds"), "");

    // Add files / a folder, and search — Ajouter des fichiers / un dossier, et rechercher.
    let search_id = ui.make_persistent_id("library_search");
    let mut search: String = ui.data(|d| d.get_temp(search_id)).unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        if widgets::primary_button(ui, p, &format!("{}  {}", icon::ADD, tr!("Ajouter des sons…", "Add sounds…")), 0.0).clicked() {
            if let Some(files) = rfd::FileDialog::new().set_title(tr!("Ajouter des sons", "Add sounds")).add_filter("Audio", &AUDIO_EXT).pick_files() {
                add_to_library(app, files);
            }
        }
        if widgets::ghost_button(ui, p, &format!("{}  {}", icon::FOLDER, tr!("Ajouter un dossier…", "Add a folder…")), 0.0).clicked() {
            if let Some(dir) = rfd::FileDialog::new().set_title(tr!("Dossier de sons", "Sound folder")).pick_folder() {
                let files: Vec<PathBuf> = std::fs::read_dir(&dir)
                    .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).collect())
                    .unwrap_or_default();
                let mut files = files;
                files.sort();
                add_to_library(app, files);
            }
        }
        ui.add_space(8.0);
        ui.add(
            egui::TextEdit::singleline(&mut search)
                .hint_text(format!("{}  {}", icon::SEARCH, tr!("Rechercher", "Search")))
                .desired_width(200.0)
                .margin(egui::Margin::symmetric(10, 7)),
        );
    });
    ui.data_mut(|d| d.insert_temp(search_id, search.clone()));
    ui.add_space(12.0);

    sound_list(app, ui, p, &search.to_lowercase());
    ui.add_space(14.0);
    output_card(app, ui, p);
    widgets::tips(
        ui,
        p,
        &[
            tr!(
                "La bibliothèque est commune à tous les profils. Les sons déjà mis sur une touche y apparaissent tout seuls.",
                "The library is shared by all profiles. Sounds already put on a key show up by themselves."
            ),
            tr!("Sélectionne une touche dans la page Touches, puis mets-y un son d'ici.", "Select a key in the Keys page, then put a sound on it from here."),
            tr!(
                "Pour que tes amis entendent les sons sur Discord, choisis un câble audio virtuel (ex. VB-Cable) comme sortie.",
                "To let your friends hear the sounds on Discord, pick a virtual audio cable (e.g. VB-Cable) as output."
            ),
        ],
    );
}

fn sound_list(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette, search: &str) {
    let selected_key = match app.selected {
        Selected::Key(k) => k,
        Selected::Knob(_) => 0,
    };
    let selected_num = app.config.ui.orientation.key_number(selected_key);
    let sounds: Vec<(PathBuf, bool)> = app
        .sounds_cached()
        .iter()
        .filter(|(s, _)| search.is_empty() || s.to_string_lossy().to_lowercase().contains(search))
        .cloned()
        .collect();
    let playing_preview = app.playing.contains(&PREVIEW_KEY);
    widgets::card(ui, p, |ui| {
        ui.horizontal(|ui| {
            widgets::card_title(ui, p, &trf!("{} sons", "{} sounds", sounds.len()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                widgets::hint(ui, p, &trf!("Touche sélectionnée : {selected_num}", "Selected key: {selected_num}"));
            });
        });
        ui.add_space(6.0);
        if sounds.is_empty() {
            super::empty_state(
                ui,
                p,
                icon::MUSIC,
                if search.is_empty() {
                    tr!("Aucun son pour l'instant : ajoute des fichiers ou un dossier.", "No sounds yet: add files or a folder.")
                } else {
                    tr!("Aucun son ne correspond.", "No sound matches.")
                },
            );
            return;
        }
        enum Act {
            Preview(PathBuf),
            Stop,
            Assign(PathBuf),
            Remove(PathBuf),
        }
        let mut act = None;
        for (s, exists) in &sounds {
            let exists = *exists;
            let used: Vec<u8> = (0..app.config.keys.len() as u8)
                .filter(|&k| matches!(&app.config.keys[k as usize].action, KeyAction::Sound { path, .. } if path == s))
                .collect();
            let other_profiles = app
                .config
                .profiles
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != app.config.active_profile)
                .filter(|(_, pr)| pr.keys.iter().any(|k| matches!(&k.action, KeyAction::Sound { path, .. } if path == s)))
                .count();
            let this_preview = playing_preview && app.preview_path.as_ref() == Some(s);
            egui::Frame::new()
                .fill(if this_preview { super::theme::alpha(p.accent, 0.18) } else { Color32::from_white_alpha(7) })
                .stroke(egui::Stroke::new(1.0, if this_preview { p.accent_light } else { p.border }))
                .corner_radius(14)
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        // Play / stop — Lecture / arrêt.
                        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::click());
                        let hovered = resp.hovered();
                        if this_preview {
                            super::theme::gradient_rect(ui.painter(), rect, 17.0, &p.gradient(), 0.0, 1.0);
                        } else {
                            ui.painter().circle_filled(rect.center(), 17.0, Color32::from_white_alpha(if hovered { 30 } else { 16 }));
                        }
                        let glyph = if this_preview { icon::STOP } else { icon::PLAY };
                        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, glyph, egui::FontId::proportional(13.0), p.text);
                        let tip = if this_preview { tr!("Arrêter", "Stop") } else { tr!("Écouter", "Listen") };
                        if resp.on_hover_text(tip).clicked() && exists {
                            act = Some(if this_preview { Act::Stop } else { Act::Preview(s.clone()) });
                        }
                        ui.add_space(4.0);
                        // Name, folder, usage / Nom, dossier, utilisation.
                        ui.vertical(|ui| {
                            ui.set_max_width((ui.available_width() - 250.0).max(120.0));
                            let name = s.file_stem().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                            ui.add(egui::Label::new(RichText::new(name).size(14.0).color(p.text)).truncate()).on_hover_text(s.display().to_string());
                            let folder = s.parent().map(|d| d.display().to_string()).unwrap_or_default();
                            if exists {
                                ui.add(egui::Label::new(RichText::new(folder).size(11.0).color(p.text_faint)).truncate());
                            } else {
                                ui.label(RichText::new(tr!("Fichier introuvable", "File not found")).size(11.0).color(BAD));
                            }
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                for &k in &used {
                                    badge(ui, p.accent_light, &trf!("Touche {}", "Key {}", app.config.ui.orientation.key_number(k)));
                                }
                                if other_profiles > 0 {
                                    badge(ui, p.text_dim, &trf!("+{other_profiles} profil(s)", "+{other_profiles} profile(s)"));
                                }
                            });
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let in_library = app.config.sound.library.contains(s);
                            let remove = ui.add_enabled(in_library, egui::Button::new(icon::DELETE).frame(false));
                            let remove = if in_library {
                                remove.on_hover_text(tr!("Retirer de la bibliothèque", "Remove from the library"))
                            } else {
                                remove.on_disabled_hover_text(tr!("Utilisé par une touche", "Used by a key"))
                            };
                            if remove.clicked() {
                                act = Some(Act::Remove(s.clone()));
                            }
                            let assigned = used.contains(&selected_key);
                            let label = if assigned {
                                format!("{}  {}", icon::CHECK, trf!("Touche {selected_num}", "Key {selected_num}"))
                            } else {
                                trf!("Mettre sur la touche {selected_num}", "Put on key {selected_num}")
                            };
                            if widgets::ghost_button(ui, p, &label, 0.0).clicked() && !assigned {
                                act = Some(Act::Assign(s.clone()));
                            }
                        });
                    });
                });
            ui.add_space(6.0);
        }
        match act {
            Some(Act::Preview(path)) => {
                app.play_sound(PREVIEW_KEY, path.clone(), app.config.sound.volume, true, false, true);
                app.preview_path = Some(path);
            }
            Some(Act::Stop) => {
                app.stop_sounds();
                app.preview_path = None;
            }
            Some(Act::Assign(path)) => {
                let k = selected_key as usize;
                let (volume, looping, stop_others) = match &app.config.keys[k].action {
                    KeyAction::Sound { volume, looping, stop_others, .. } => (*volume, *looping, *stop_others),
                    _ => (1.0, false, false),
                };
                app.config.keys[k].action = KeyAction::Sound { path: path.clone(), volume, looping, stop_others };
                if !app.config.sound.library.contains(&path) {
                    app.config.sound.library.push(path);
                }
                app.invalidate_sounds_cache();
            }
            Some(Act::Remove(path)) => {
                app.config.sound.library.retain(|x| *x != path);
                app.invalidate_sounds_cache();
            }
            None => {}
        }
    });
}

/// Small rounded tag.
///
/// Petite étiquette arrondie.
fn badge(ui: &mut egui::Ui, color: Color32, text: &str) {
    egui::Frame::new()
        .fill(super::theme::alpha(color, 0.14))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(7, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.5).color(color));
        });
}

/// Output and volume shared by every sound.
///
/// Sortie et volume partagés par tous les sons.
fn output_card(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    widgets::card_titled(ui, p, &format!("{}  {}", icon::SPEAKERS, tr!("Sortie des sons", "Sound output")), |ui| {
        let default = if cfg!(windows) {
            tr!("Sortie Windows par défaut", "Windows default output")
        } else {
            tr!("Sortie système par défaut", "System default output")
        };
        ui.horizontal(|ui| {
            let current = app.config.sound.output_name.clone().unwrap_or_else(|| default.into());
            let mut choice: Option<Option<(String, String)>> = None;
            egui::ComboBox::from_id_salt("sound_out").selected_text(current).width(320.0).show_ui(ui, |ui| {
                if ui.selectable_label(app.config.sound.output_id.is_none(), default).clicked() {
                    choice = Some(None);
                }
                for o in &app.outputs {
                    let sel = app.config.sound.output_id.as_deref() == Some(o.id.as_str());
                    if ui.selectable_label(sel, &o.name).clicked() {
                        choice = Some(Some((o.id.clone(), o.name.clone())));
                    }
                }
            });
            if ui.button(icon::REFRESH).on_hover_text(tr!("Actualiser", "Refresh")).clicked() {
                app.refresh_lists();
            }
            if let Some(c) = choice {
                app.config.sound.output_id = c.as_ref().map(|(id, _)| id.clone());
                app.config.sound.output_name = c.map(|(_, n)| n);
            }
        });
        if let Some(id) = &app.config.sound.output_id {
            if !app.outputs.iter().any(|o| &o.id == id) {
                ui.label(RichText::new(tr!("Cette sortie n'est pas branchée actuellement.", "This output is not plugged in right now.")).color(WARN));
            }
        }
        ui.add_space(6.0);
        let v = app.config.sound.volume;
        widgets::field_label(ui, p, &trf!("Volume général · {:.0} %", "Master volume · {:.0} %", v * 100.0));
        let mut v2 = v;
        if ui.add(egui::Slider::new(&mut v2, 0.0..=1.0).show_value(false)).changed() {
            app.config.sound.volume = v2;
        }
        widgets::toggle(
            ui,
            p,
            &mut app.config.sound.restart_if_playing,
            tr!("Réappuyer relance le son (sinon les sons se superposent)", "Pressing again restarts the sound (otherwise sounds overlap)"),
        );
    });
}
