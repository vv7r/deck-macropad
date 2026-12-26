//! Dashboard: the live deck in the same card as the keys page, summary cards, audio sessions.
//!
//! Tableau de bord : le deck en direct dans la même carte que la page des touches, cartes de résumé, sessions audio.

use eframe::egui::{self, Color32, RichText, Vec2};

use super::deck_visual::Selected;
use super::theme::{self, icon, Palette};
use super::widgets;
use crate::app::{DeckApp, Page};
use crate::config::{app_color, KnobMode};

pub fn center(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    // Upright deck: the summary cards go next to it, inside the deck card.
    // Deck vertical : les cartes de résumé se placent à côté, dans la carte du deck.
    let fit = super::upright_fit(app, ui.available_width() - 40.0, 540.0, 200.0);
    widgets::card(ui, p, |ui| {
        if let Some((w, h)) = fit {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(w);
                    live_deck(app, ui, p, w, h);
                });
                ui.add_space(18.0);
                ui.vertical(|ui| summary(app, ui, p, 1));
            });
        } else {
            let (w, h) = super::deck_card_size(app, ui.available_width());
            live_deck(app, ui, p, w, h);
        }
    });
    if fit.is_none() {
        ui.add_space(16.0);
        let cols = if ui.available_width() > 480.0 { 3 } else { 1 };
        summary(app, ui, p, cols);
    }
    widgets::tips(
        ui,
        p,
        &[
            tr!(
                "Le deck s'anime en direct : appuie sur ses touches ou tourne ses potentiomètres pour les voir ici.",
                "The deck moves live: press its keys or turn its knobs to see them here."
            ),
            tr!("Clique une touche ou un potentiomètre pour le régler.", "Click a key or a knob to set it up."),
        ],
    );
}

/// The deck, clickable: a key opens the keys page, a knob the knobs page.
///
/// Le deck cliquable : une touche ouvre la page des touches, un potentiomètre celle des potentiomètres.
fn live_deck(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette, w: f32, h: f32) {
    let resp = super::show_deck(app, ui, p, w, h, false);
    match resp.clicked {
        Some(Selected::Key(k)) => {
            app.selected = Selected::Key(k);
            app.page = Page::Keys;
        }
        Some(Selected::Knob(n)) => {
            app.selected_knob = n;
            app.page = Page::Knobs;
        }
        None => {}
    }
}

/// Output volume, lighting and profile cards, in `cols` columns.
///
/// Cartes du volume de sortie, de l'éclairage et du profil, sur `cols` colonnes.
fn summary(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette, cols: usize) {
    ui.columns(cols, |c| {
        let mut i = 0;
        let mut next = || {
            let n = i % cols;
            i += 1;
            n
        };
        let gap = |ui: &mut egui::Ui| {
            if cols == 1 {
                ui.add_space(10.0);
            }
        };
        // Output volume (the knob that drives outputs, else the right one).
        // Volume de sortie (le potentiomètre qui pilote les sorties, sinon celui de droite).
        let n = app.config.knobs.iter().position(|k| k.mode() == KnobMode::Outputs).unwrap_or(1);
        let (level, muted, name) = {
            let live = &app.live;
            let (_, name) = super::knob_target(live, n, &app.config.knobs[n]);
            (live.knob_level[n].map(|s| s.level), live.knob_level[n].is_some_and(|s| s.muted), name)
        };
        let ui = &mut c[next()];
        widgets::card_titled(ui, p, tr!("Volume de sortie", "Output volume"), |ui| {
            let big = match (level, muted) {
                (_, true) => tr!("Muet", "Muted").to_string(),
                (Some(l), _) => format!("{:.0}%", l * 100.0),
                (None, _) => "—".to_string(),
            };
            ui.label(RichText::new(big).font(theme::heading(28.0)).color(p.text));
            ui.label(RichText::new(name).size(12.5).color(p.text_dim));
            ui.add_space(6.0);
            widgets::bar(ui, p, level.unwrap_or(0.0), None);
        });

        // Lighting / Éclairage.
        let ui = &mut c[next()];
        gap(ui);
        widgets::card_titled(ui, p, tr!("Éclairage", "Lighting"), |ui| {
            if app.config.led.external {
                ui.label(RichText::new(tr!("Autre appli", "Other app")).font(theme::heading(24.0)).color(p.text));
                let sub = if app.fw.is_some() {
                    trf!("À l'appui : {}", "On press: {}", app.config.led.fx.press.labels().0)
                } else {
                    tr!("Deck n'y touche pas", "Deck leaves it alone").to_string()
                };
                ui.label(RichText::new(sub).size(12.5).color(p.text_dim));
            } else if app.fw.is_some() {
                let fx = &app.config.led.fx;
                ui.label(RichText::new(fx.effect.labels().0).font(theme::heading(24.0)).color(p.text));
                let press = fx.press.labels().0;
                ui.label(
                    RichText::new(trf!(
                        "À l'appui : {} · {:.0}%",
                        "On press: {} · {:.0}%",
                        press,
                        fx.brightness as f32 / 2.55
                    ))
                    .size(12.5)
                    .color(p.text_dim),
                );
            } else {
                ui.label(RichText::new(super::lighting::original_mode_labels(app.config.led.mode).0).font(theme::heading(24.0)).color(p.text));
                ui.label(RichText::new(tr!("Firmware d'origine", "Original firmware")).size(12.5).color(p.text_dim));
            }
            ui.add_space(8.0);
            swatches(ui, app);
        });

        // Profile / Profil.
        let ui = &mut c[next()];
        gap(ui);
        let set = app.config.keys.iter().filter(|k| !matches!(k.action, crate::config::KeyAction::None)).count();
        widgets::card_titled(ui, p, tr!("Profil", "Profile"), |ui| {
            ui.label(RichText::new(app.config.profile_name()).font(theme::heading(24.0)).color(p.text));
            ui.label(RichText::new(trf!("{set} touches réglées sur 12", "{set} of 12 keys set")).size(12.5).color(p.text_dim));
            ui.add_space(6.0);
            widgets::bar(ui, p, set as f32 / 12.0, None);
        });
    });
}

/// Small row of the colours the lighting uses.
///
/// Petite rangée des couleurs utilisées par l'éclairage.
fn swatches(ui: &mut egui::Ui, app: &DeckApp) {
    use crate::config::FxEffect;
    const DARK: [u8; 3] = [40, 44, 70];
    let colors: Vec<[u8; 3]> = if app.config.led.external {
        vec![DARK]
    } else if app.fw.is_some() {
        let fx = &app.config.led.fx;
        match fx.effect {
            FxEffect::Off => vec![DARK],
            FxEffect::PerKey => fx.key_colors.iter().take(6).copied().collect(),
            FxEffect::Gradient => {
                let mut v = vec![fx.gradient_color1, fx.color2];
                if fx.gradient_three {
                    v.push(fx.color3);
                }
                v
            }
            FxEffect::Fire => vec![fx.fire_ember, fx.fire_flame],
            FxEffect::Rainbow | FxEffect::Cycle => {
                vec![[244, 63, 94], [245, 158, 11], [34, 197, 94], [34, 211, 238], [99, 102, 241], [168, 85, 247]]
            }
            _ => vec![fx.effect_color()],
        }
    } else {
        vec![super::led_rgb(app.config.led.color)]
    };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 8.0), egui::Sense::hover());
    let n = colors.len().max(1) as f32;
    let w = (rect.width() - (n - 1.0) * 4.0) / n;
    for (i, c) in colors.iter().enumerate() {
        let r = egui::Rect::from_min_size(rect.min + Vec2::new(i as f32 * (w + 4.0), 0.0), Vec2::new(w, 8.0));
        ui.painter().rect_filled(r, 4.0, Color32::from_rgb(c[0], c[1], c[2]));
    }
}

pub fn side(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    // Applications with sound and their volume / Applications jouant du son et leur volume.
    ui.horizontal(|ui| {
        widgets::section(ui, p, tr!("Sessions audio", "Audio sessions"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(tr!("en direct", "live")).size(11.0).color(p.text_faint));
        });
    });
    ui.add_space(4.0);
    let current = &app.live.current_app;
    if app.running_apps.is_empty() {
        widgets::hint(ui, p, tr!("Aucune application ne joue de son.", "No application is playing sound."));
    }
    for a in &app.running_apps {
        let [r, g, b] = app_color(&a.exe);
        let col = Color32::from_rgb(r, g, b);
        let active = current.iter().any(|c| c.as_deref() == Some(a.exe.as_str()));
        row(ui, p, |ui| {
            avatar(ui, col, &a.name);
            ui.vertical(|ui| {
                ui.label(RichText::new(&a.name).size(13.5).color(p.text));
                let sub = if active { tr!("sur le potentiomètre", "on the knob") } else { a.exe.as_str() };
                ui.label(RichText::new(sub).size(11.0).color(if active { p.accent_light } else { p.text_faint }));
                ui.add_space(2.0);
                widgets::bar(ui, p, app.app_levels.get(&a.exe).copied().unwrap_or(0.0), Some(col));
            });
        });
    }

    // Knobs / Potentiomètres.
    ui.add_space(14.0);
    widgets::section(ui, p, tr!("Potentiomètres", "Knobs"));
    ui.add_space(4.0);
    for n in 0..app.config.knobs.len() {
        let (color, name, level) = {
            let live = &app.live;
            let (c, name) = super::knob_target(live, n, &app.config.knobs[n]);
            (c, name, live.knob_level[n].map(|s| s.level))
        };
        let col = Color32::from_rgb(color[0], color[1], color[2]);
        let place = app.config.ui.orientation.knob_place(n as u8);
        let clicked = row(ui, p, |ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(40.0), egui::Sense::hover());
            let text = level.map(|l| format!("{:.0}", l * 100.0)).unwrap_or_default();
            widgets::ring(ui.painter(), rect.center(), 16.0, level, col, Color32::from_white_alpha(25), 4.0, &text, 11.0, p.text);
            ui.vertical(|ui| {
                ui.label(RichText::new(crate::i18n::capitalize(&trf!("Potentiomètre {place}", "{place} knob"))).size(12.0).color(p.text_dim));
                ui.label(RichText::new(name).size(13.5).color(p.text));
            });
        });
        if clicked {
            app.selected_knob = n as u8;
            app.page = Page::Knobs;
        }
    }

    // Sounds playing now / Sons en cours de lecture.
    let playing: Vec<u8> = app.playing.iter().copied().collect();
    if !playing.is_empty() {
        ui.add_space(14.0);
        widgets::section(ui, p, tr!("Sons en cours", "Playing now"));
        ui.add_space(4.0);
        for k in &playing {
            let title = if *k == crate::app::PREVIEW_KEY {
                tr!("Aperçu de la bibliothèque", "Library preview").to_string()
            } else {
                super::key_title(app, *k)
            };
            row(ui, p, |ui| {
                ui.label(RichText::new(icon::AUDIO).size(16.0).color(p.accent_light));
                ui.label(RichText::new(title).size(13.0).color(p.text));
            });
        }
        if widgets::ghost_button(ui, p, &format!("{}  {}", icon::STOP, tr!("Tout arrêter", "Stop all")), ui.available_width()).clicked() {
            app.stop_sounds();
        }
    }
}

/// Rounded row on a faint background. Returns true when clicked.
///
/// Ligne arrondie sur fond léger. Renvoie vrai au clic.
fn row(ui: &mut egui::Ui, p: &Palette, add: impl FnOnce(&mut egui::Ui)) -> bool {
    let resp = egui::Frame::new()
        .fill(Color32::from_white_alpha(8))
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(14)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(add);
        })
        .response;
    ui.add_space(6.0);
    resp.interact(egui::Sense::click()).clicked()
}

/// Square with the first letter of a name, in its colour.
///
/// Carré avec la première lettre d'un nom, dans sa couleur.
fn avatar(ui: &mut egui::Ui, col: Color32, name: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 10.0, theme::alpha(col, 0.2));
    let letter: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, letter, theme::heading(14.0), col);
}
