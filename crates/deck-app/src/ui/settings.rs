//! Overlay, profiles, device, settings and about pages.
//!
//! Pages Overlay, Profils, Appareil, Paramètres et À propos.

use eframe::egui::{self, Color32, RichText, Vec2};

use super::theme::{self, icon, Palette, ThemeId, BAD, GOOD, WARN};
use super::widgets;
use crate::app::DeckApp;
use crate::config::Anchor;
use crate::overlay::OverlayContent;

/// Content column with a comfortable maximum width.
///
/// Colonne de contenu à largeur maximale confortable.
fn column<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        ui.set_max_width(ui.available_width().min(860.0));
        add(ui)
    })
    .inner
}

pub fn overlay(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    column(ui, |ui| {
        widgets::page_header(ui, p, "Overlay", "");
        let mut test = false;
        let mut changed = false;
        widgets::card(ui, p, |ui| {
            let o = &mut app.config.overlay;
            widgets::toggle(ui, p, &mut o.enabled, tr!("Afficher l'overlay", "Show the overlay"));
            ui.add_space(8.0);
            egui::Grid::new("overlay_grid").num_columns(2).spacing([24.0, 12.0]).show(ui, |ui| {
                let label = |ui: &mut egui::Ui, t: &str| {
                    ui.label(RichText::new(t).color(p.text_dim));
                };
                label(ui, tr!("Position", "Position"));
                egui::ComboBox::from_id_salt("anchor").selected_text(o.anchor.label()).width(220.0).show_ui(ui, |ui| {
                    for a in Anchor::ALL {
                        ui.selectable_value(&mut o.anchor, a, a.label());
                    }
                });
                ui.end_row();
                label(ui, tr!("Marge horizontale", "Horizontal margin"));
                ui.add(egui::Slider::new(&mut o.margin_x, 0..=800).suffix(" px"));
                ui.end_row();
                label(ui, tr!("Marge verticale", "Vertical margin"));
                ui.add(egui::Slider::new(&mut o.margin_y, 0..=800).suffix(" px"));
                ui.end_row();
                label(ui, tr!("Opacité", "Opacity"));
                ui.add(egui::Slider::new(&mut o.opacity, 0.1..=1.0).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)));
                ui.end_row();
                label(ui, tr!("Taille", "Size"));
                ui.add(egui::Slider::new(&mut o.scale, 0.6..=2.0).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)));
                ui.end_row();
                label(ui, tr!("Durée d'affichage", "Display time"));
                let mut secs = o.duration_ms as f32 / 1000.0;
                if ui.add(egui::Slider::new(&mut secs, 0.5..=6.0).step_by(0.1).suffix(" s")).changed() {
                    o.duration_ms = (secs * 1000.0) as u32;
                }
                ui.end_row();
                label(ui, tr!("Écran", "Screen"));
                ui.horizontal(|ui| {
                    ui.radio_value(&mut o.follow_active_screen, true, tr!("celui de la fenêtre active", "the one of the active window"));
                    ui.radio_value(&mut o.follow_active_screen, false, tr!("écran principal", "main screen"));
                });
                ui.end_row();
            });
            changed = ui.ctx().input(|i| i.pointer.any_released()) && ui.ui_contains_pointer();
            ui.add_space(10.0);
            test = widgets::primary_button(ui, p, &format!("{}  {}", icon::VIEW, tr!("Tester l'overlay", "Test the overlay")), 180.0).clicked();
        });
        widgets::tips(
            ui,
            p,
            &[
                tr!(
                    "L'overlay est la petite barre qui s'affiche quand tu tournes ou cliques un potentiomètre.",
                    "The overlay is the small bar shown when you turn or click a knob."
                ),
                tr!("Il ne prend jamais le focus et laisse passer les clics.", "It never takes the focus and lets clicks through."),
            ],
        );
        if test || (changed && app.config.overlay.enabled) {
            let k = app
                .config
                .knobs
                .iter()
                .find(|k| k.mode() == crate::config::KnobMode::Outputs && !k.targets.is_empty())
                .unwrap_or(&app.config.knobs[0]);
            let (title, color, dots) = match k.targets.first() {
                Some(t) => (crate::engine::short_name(&t.kind.name()), t.color, k.targets.iter().map(|t| t.color).collect()),
                None => (tr!("Sortie par défaut", "Default output").into(), [80, 160, 255], vec![]),
            };
            app.show_overlay(OverlayContent {
                title,
                subtitle: String::new(),
                level: Some(0.62),
                muted: false,
                color,
                dots,
                active_dot: 0,
                info: false,
            });
        }
    });
}

pub fn device(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    column(ui, |ui| {
        widgets::page_header(ui, p, tr!("Appareil", "Device"), "");
        widgets::card(ui, p, |ui| {
            ui.horizontal(|ui| {
                if app.device_connected {
                    widgets::status_pill(ui, GOOD, tr!("Deck 1189:8840 connecté", "Deck 1189:8840 connected"));
                } else {
                    widgets::status_pill(ui, BAD, tr!("Deck non détecté", "Deck not detected"));
                }
            });
            ui.add_space(10.0);
            if app.wizard.is_some() {
                super::wizard::draw(app, ui);
            } else {
                widgets::card_title(ui, p, tr!("Configuration du deck", "Deck setup"));
                ui.add_space(6.0);
                if widgets::primary_button(ui, p, &format!("{}  {}", icon::SETTINGS, tr!("Configurer le deck…", "Set up the deck…")), 200.0).clicked() {
                    super::wizard::start(app);
                }
            }
        });
        if app.device_connected {
            ui.add_space(12.0);
            widgets::card(ui, p, |ui| {
                widgets::card_title(ui, p, tr!("Firmware", "Firmware"));
                match app.fw {
                    Some(fw) => {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("Firmware v{}.{}", fw.major, fw.minor)).color(p.text));
                            ui.add_space(8.0);
                            ui.hyperlink_to(tr!("Dépôt GitHub", "GitHub repository"), super::REPO_URL);
                        });
                        widgets::hint(
                            ui,
                            p,
                            tr!(
                                "Mode mise à jour : le deck redémarre en mode UBOOT pour recevoir un nouveau firmware (deck-tool). Débranche-le et rebranche-le pour en sortir.",
                                "Update mode: the deck restarts in UBOOT mode to receive a new firmware (deck-tool). Unplug it and plug it back to leave."
                            ),
                        );
                        ui.add_space(6.0);
                        if widgets::ghost_button(ui, p, &format!("{}  {}", icon::REFRESH, tr!("Redémarrer en mode mise à jour", "Restart in update mode")), 0.0).clicked() {
                            app.reboot_deck_to_update();
                        }
                    }
                    None => {
                        ui.label(RichText::new(tr!("Firmware d'origine (effets de lumière limités).", "Original firmware (limited lighting effects).")).color(p.text_dim));
                    }
                }
            });
        }
        widgets::tips(
            ui,
            p,
            &[
                tr!(
                    "« Configurer le deck » est à faire une seule fois, ou après avoir utilisé l'appli d'origine : l'assistant écrit les codes de l'appli dans le deck, puis te fait actionner chaque contrôle pour le reconnaître.",
                    "“Set up the deck” is needed once, or after using the vendor app: the wizard writes the app's codes into the deck, then asks you to use each control to recognise it."
                ),
                tr!("Tous les autres réglages s'enregistrent automatiquement.", "Every other setting is saved automatically."),
            ],
        );
        let errors: Vec<String> = app.live.errors.iter().rev().take(8).map(|(_, e)| e.clone()).collect();
        if !app.device_log.is_empty() || !errors.is_empty() {
            ui.add_space(12.0);
            widgets::card_titled(ui, p, tr!("Journal", "Log"), |ui| {
                for l in app.device_log.iter().rev().take(8) {
                    let col = if l.starts_with(icon::NONE) || l.starts_with('✗') { BAD } else { GOOD };
                    ui.label(RichText::new(l).color(col).monospace());
                }
                for e in errors {
                    ui.label(RichText::new(e).color(WARN).monospace());
                }
            });
        }
    });
}

/// Settings page: language, colours, orientation, start-up.
///
/// Page « Paramètres » : langue, couleurs, orientation, démarrage automatique.
pub fn settings(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    column(ui, |ui| {
        widgets::page_header(ui, p, tr!("Paramètres", "Settings"), "");

        widgets::card_titled(ui, p, &format!("{}  {}", icon::LANGUAGE, tr!("Langue", "Language")), |ui| {
            use crate::i18n::Lang;
            let current = match app.config.ui.language {
                None => 0,
                Some(Lang::Fr) => 1,
                Some(Lang::En) => 2,
            };
            let auto = trf!("Auto ({})", "Auto ({})", if crate::i18n::system() == Lang::Fr { "Français" } else { "English" });
            if let Some(i) = widgets::segmented(ui, p, &[&auto, "Français", "English"], current) {
                app.config.ui.language = [None, Some(Lang::Fr), Some(Lang::En)][i];
            }
            let lang_hint = if cfg!(windows) {
                tr!("Auto suit la langue de Windows.", "Auto follows the language of Windows.")
            } else {
                tr!("Auto suit la langue du système.", "Auto follows the system language.")
            };
            widgets::hint(ui, p, lang_hint);
        });
        ui.add_space(12.0);

        widgets::card_titled(ui, p, tr!("Couleurs", "Colours"), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for id in ThemeId::ALL {
                    let selected = app.config.ui.theme == id;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(150.0, 110.0), egui::Sense::click());
                    let tp = theme::palette(id);
                    let preview = egui::Rect::from_min_size(rect.min, Vec2::new(rect.width(), 78.0));
                    let painter = ui.painter();
                    theme::gradient_rect(painter, preview, 14.0, &[tp.bg_top, tp.bg_bottom], 90.0, 1.0);
                    let bar = egui::Rect::from_min_size(preview.min + Vec2::new(12.0, 14.0), Vec2::new(preview.width() - 24.0, 22.0));
                    theme::gradient_rect(painter, bar, 8.0, &tp.gradient(), 0.0, 1.0);
                    for i in 0..3 {
                        let r = egui::Rect::from_min_size(preview.min + Vec2::new(12.0 + i as f32 * 44.0, 44.0), Vec2::new(38.0, 22.0));
                        painter.rect_filled(r, 6.0, tp.card);
                    }
                    let stroke = if selected {
                        egui::Stroke::new(2.0, Color32::WHITE)
                    } else if resp.hovered() {
                        egui::Stroke::new(1.0, p.border_strong)
                    } else {
                        egui::Stroke::new(1.0, p.border)
                    };
                    painter.rect_stroke(preview, 14.0, stroke, egui::StrokeKind::Outside);
                    painter.text(
                        egui::pos2(rect.left() + 2.0, preview.bottom() + 18.0),
                        egui::Align2::LEFT_CENTER,
                        id.label(),
                        egui::FontId::proportional(13.5),
                        if selected { p.text } else { p.text_dim },
                    );
                    if resp.clicked() {
                        app.config.ui.theme = id;
                    }
                }
            });
            widgets::hint(ui, p, tr!("Le visuel du deck garde la couleur réelle de ses LED.", "The deck drawing keeps the real colour of its LEDs."));
        });
        ui.add_space(12.0);

        widgets::card_titled(ui, p, tr!("Orientation du deck", "Deck orientation"), |ui| {
            ui.horizontal_wrapped(|ui| {
                for o in crate::config::Orientation::ALL {
                    let selected = app.config.ui.orientation == o;
                    if orientation_card(ui, p, o, selected) {
                        app.config.ui.orientation = o;
                    }
                }
            });
            widgets::hint(
                ui,
                p,
                tr!(
                    "Pose le deck de la même façon. Les touches gardent leurs actions ; seule leur numérotation suit le sens de lecture. Pas besoin de recalibrer.",
                    "Place the deck the same way. Keys keep their actions; only their numbering follows the reading order. No need to recalibrate."
                ),
            );
        });
        ui.add_space(12.0);

        widgets::card_titled(ui, p, tr!("Démarrage", "Start-up"), |ui| {
            let mut auto = app.autostart;
            let label = if cfg!(windows) {
                tr!("Lancer Deck au démarrage de Windows (dans la zone de notification)", "Start Deck with Windows (in the notification area)")
            } else {
                tr!("Lancer Deck à l'ouverture de session (dans la zone de notification)", "Start Deck at login (in the notification area)")
            };
            if widgets::toggle(ui, p, &mut auto, label) {
                match crate::autostart::set(auto) {
                    Ok(()) => app.autostart = auto,
                    Err(e) => app.device_log.push(trf!("{} Démarrage auto : {e:#}", "{} Auto-start: {e:#}", icon::NONE)),
                }
            }
        });
    });
}

/// About page.
///
/// Page « À propos ».
pub fn about(_app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    column(ui, |ui| {
        widgets::page_header(ui, p, tr!("À propos", "About"), "");
        widgets::hero(ui, p, |ui| {
            ui.label(RichText::new(concat!("Deck ", env!("CARGO_PKG_VERSION"))).font(theme::heading(24.0)).color(Color32::WHITE));
            ui.label(
                RichText::new(tr!(
                    "Contrôleur pour le macropad USB 1189:8840 (12 touches, 2 potentiomètres).",
                    "Controller for the 1189:8840 USB macropad (12 keys, 2 knobs)."
                ))
                .color(Color32::from_white_alpha(220)),
            );
            ui.add_space(4.0);
            ui.hyperlink_to(
                RichText::new(format!("{}  {}", tr!("Dépôt GitHub", "GitHub repository"), super::REPO_URL.trim_start_matches("https://")))
                    .color(Color32::WHITE)
                    .underline(),
                super::REPO_URL,
            );
        });
        ui.add_space(12.0);
        widgets::card(ui, p, |ui| {
            ui.label(
                RichText::new(tr!(
                    "Fermer la fenêtre la range dans la zone de notification ; « Quitter » est dans le menu de l'icône.",
                    "Closing the window hides it in the notification area; “Quit” is in the icon's menu."
                ))
                .color(p.text),
            );
            ui.add_space(8.0);
            ui.label(RichText::new(trf!("Configuration : {}", "Settings file: {}", crate::config::Config::path().display())).monospace().color(p.text_dim));
            ui.add_space(8.0);
            widgets::hint(
                ui,
                p,
                tr!(
                    "Protocole du deck d'après kriomant/ch57x-keyboard-tool (licence MIT). Puce JieLi : kagaimiq/jielie.",
                    "Deck protocol after kriomant/ch57x-keyboard-tool (MIT licence). JieLi chip: kagaimiq/jielie."
                ),
            );
        });
    });
}

/// Profiles page: list, rename, activate, duplicate, delete.
///
/// Page « Profils » : lister, renommer, activer, dupliquer, supprimer.
pub fn profiles(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    column(ui, |ui| {
        widgets::page_header(ui, p, tr!("Profils", "Profiles"), "");
        enum Act {
            Activate(usize),
            Duplicate(usize),
            Delete(usize),
            New,
        }
        let mut act = None;
        let n = app.config.profiles.len();
        for i in 0..n {
            let active = i == app.config.active_profile;
            let col = crate::config::PALETTE[i % crate::config::PALETTE.len()];
            let count = app.config.profile_key_count(i);
            egui::Frame::new()
                .fill(if active { p.card_hover } else { p.card })
                .stroke(egui::Stroke::new(if active { 1.5 } else { 1.0 }, if active { p.accent_light } else { p.border }))
                .corner_radius(18)
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let c = Color32::from_rgb(col[0], col[1], col[2]);
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::hover());
                        ui.painter().rect_filled(rect, 10.0, theme::alpha(c, 0.22));
                        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, icon::PROFILE, egui::FontId::proportional(15.0), c);
                        ui.vertical(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut app.config.profiles[i].name)
                                    .desired_width(240.0)
                                    .font(theme::heading(15.0))
                                    .frame(egui::Frame::NONE),
                            );
                            ui.label(RichText::new(trf!("{count} touche(s) réglée(s)", "{count} key(s) set")).size(12.0).color(p.text_dim));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add_enabled(n > 1, egui::Button::new(icon::DELETE).frame(false)).on_hover_text(tr!("Supprimer", "Delete")).clicked() {
                                act = Some(Act::Delete(i));
                            }
                            if widgets::ghost_button(ui, p, tr!("Dupliquer", "Duplicate"), 0.0).clicked() {
                                act = Some(Act::Duplicate(i));
                            }
                            if active {
                                widgets::status_pill(ui, GOOD, tr!("Actif", "Active"));
                            } else if widgets::ghost_button(ui, p, tr!("Activer", "Activate"), 0.0).clicked() {
                                act = Some(Act::Activate(i));
                            }
                        });
                    });
                });
            ui.add_space(8.0);
        }
        if widgets::primary_button(ui, p, &format!("{}  {}", icon::ADD, tr!("Nouveau profil", "New profile")), 180.0).clicked() {
            act = Some(Act::New);
        }
        widgets::tips(
            ui,
            p,
            &[
                tr!(
                    "Un profil regroupe les actions des touches et les rôles des potentiomètres. L'éclairage, l'overlay, les sons et les couleurs sont communs.",
                    "A profile groups the key actions and knob roles. Lighting, overlay, sounds and colours are shared."
                ),
                tr!("Change de profil avec le sélecteur en haut à droite des pages.", "Switch profiles with the picker at the top right of the pages."),
                tr!(
                    "Depuis le deck : règle une touche sur l'action « Profil », dans chaque profil où tu en as besoin. L'overlay affiche alors le nom du profil.",
                    "From the deck: set a key to the “Profile” action, in every profile where you need it. The overlay then shows the profile name."
                ),
            ],
        );
        match act {
            Some(Act::Activate(i)) => app.config.switch_profile(i),
            Some(Act::Duplicate(i)) => app.config.duplicate_profile(i),
            Some(Act::Delete(i)) => app.config.delete_profile(i),
            Some(Act::New) => app.config.add_profile(),
            None => {}
        }
    });
}

/// Selectable card with a tiny drawing of the deck in that orientation.
///
/// Carte sélectionnable affichant un mini-schéma du deck dans cette orientation.
fn orientation_card(ui: &mut egui::Ui, p: &Palette, o: crate::config::Orientation, selected: bool) -> bool {
    use crate::config::Orientation;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(172.0, 132.0), egui::Sense::click());
    let painter = ui.painter();
    if selected {
        theme::gradient_rect(painter, rect, 16.0, &[p.accent, p.accent2], 35.0, 0.45);
        painter.rect_stroke(rect, 16.0, egui::Stroke::new(1.0, p.accent_light), egui::StrokeKind::Inside);
    } else {
        let fill = if resp.hovered() { Color32::from_white_alpha(18) } else { Color32::from_white_alpha(8) };
        painter.rect(rect, 16.0, fill, egui::Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
    }
    // Mini deck: knobs on the short side, 3x4 key grid / Mini deck : potentiomètres sur le petit côté, grille 3×4.
    let landscape = o.is_landscape();
    let size = if landscape { Vec2::new(78.0, 44.0) } else { Vec2::new(44.0, 78.0) };
    let body = egui::Rect::from_center_size(rect.center_top() + Vec2::new(0.0, 50.0), size);
    painter.rect_filled(body, 6.0, Color32::from_rgb(28, 34, 64));
    let knob_col = if selected { Color32::WHITE } else { p.text_dim };
    let key_col = Color32::from_rgb(56, 66, 112);
    let (knobs, grid): ([egui::Pos2; 2], egui::Rect) = match o {
        Orientation::Portrait => (
            [body.left_top() + Vec2::new(13.0, 12.0), body.right_top() + Vec2::new(-13.0, 12.0)],
            egui::Rect::from_min_max(body.left_top() + Vec2::new(5.0, 24.0), body.right_bottom() - Vec2::new(5.0, 5.0)),
        ),
        Orientation::PortraitInverse => (
            [body.left_bottom() + Vec2::new(13.0, -12.0), body.right_bottom() + Vec2::new(-13.0, -12.0)],
            egui::Rect::from_min_max(body.left_top() + Vec2::new(5.0, 5.0), body.right_bottom() - Vec2::new(5.0, 24.0)),
        ),
        Orientation::PaysageGauche => (
            [body.left_bottom() + Vec2::new(12.0, -13.0), body.left_top() + Vec2::new(12.0, 13.0)],
            egui::Rect::from_min_max(body.left_top() + Vec2::new(24.0, 5.0), body.right_bottom() - Vec2::new(5.0, 5.0)),
        ),
        Orientation::PaysageDroite => (
            [body.right_top() + Vec2::new(-12.0, 13.0), body.right_bottom() + Vec2::new(-12.0, -13.0)],
            egui::Rect::from_min_max(body.left_top() + Vec2::new(5.0, 5.0), body.right_bottom() - Vec2::new(24.0, 5.0)),
        ),
    };
    for k in knobs {
        painter.circle_filled(k, 6.0, knob_col);
    }
    let (cols, rows) = if landscape { (4, 3) } else { (3, 4) };
    let cw = grid.width() / cols as f32;
    let rh = grid.height() / rows as f32;
    for r in 0..rows {
        for c in 0..cols {
            let cell = egui::Rect::from_min_size(grid.min + Vec2::new(c as f32 * cw, r as f32 * rh), Vec2::new(cw, rh));
            painter.rect_filled(cell.shrink(1.5), 1.5, key_col);
        }
    }
    painter.text(rect.center_bottom() - Vec2::new(0.0, 34.0), egui::Align2::CENTER_CENTER, o.label(), theme::heading(14.0), p.text);
    painter.text(
        rect.center_bottom() - Vec2::new(0.0, 16.0),
        egui::Align2::CENTER_CENTER,
        o.detail(),
        egui::FontId::proportional(11.5),
        if selected { p.text } else { p.text_dim },
    );
    resp.clicked()
}
