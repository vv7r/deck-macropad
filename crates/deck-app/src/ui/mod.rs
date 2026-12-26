//! Settings window: navigation on the left, the page in the middle, a contextual panel on the
//! right (inspector, audio sessions, effect settings).
//!
//! Fenêtre de réglages : navigation à gauche, la page au centre, un panneau contextuel à
//! droite (inspecteur, sessions audio, réglages de l'effet).

mod dashboard;
pub mod deck_visual;
pub(crate) mod fx_preview;
mod keys;
mod knobs;
mod library;
mod lighting;
mod settings;
pub mod theme;
pub mod titlebar;
mod widgets;
pub mod wizard;

use std::time::Duration;

use deck_core::model::{Control, KnobAction};
use eframe::egui::{self, Align2, Color32, FontId, Margin, RichText, Vec2};

use crate::app::{DeckApp, Page};
use crate::config::{FxConfig, FxEffect, LedColorCfg, LedModeCfg, Rgb};
use deck_visual::{DeckView, KeyView, KnobView, Selected};
use theme::{icon, Palette, BAD, GOOD, WARN};

pub fn led_rgb(c: LedColorCfg) -> Rgb {
    c.proto().rgb()
}

/// Window width under which the navigation shows icons only.
///
/// Largeur de fenêtre sous laquelle la navigation n'affiche que les icônes.
const COMPACT_NAV: f32 = 1120.0;
/// Window width under which the right panel goes below the page.
///
/// Largeur de fenêtre sous laquelle le panneau de droite passe sous la page.
const SIDE_INLINE: f32 = 1040.0;
/// Height of the top of the window (logo, page title, window buttons), which does not scroll.
///
/// Hauteur du haut de la fenêtre (logo, titre de la page, boutons de la fenêtre), qui ne défile pas.
const HEADER: f32 = 66.0;

pub fn draw(app: &mut DeckApp, ui: &mut egui::Ui) {
    let p = theme::palette(app.config.ui.theme);
    theme::paint_background(ui.ctx(), &p);
    let window = ui.ctx().content_rect();
    let width = window.width();
    let compact = width < COMPACT_NAV;
    if titlebar::OURS {
        titlebar::drag_area(ui, egui::Rect::from_min_size(window.min, Vec2::new(width, HEADER)));
    }

    egui::Panel::left("nav")
        .exact_size(if compact { 76.0 } else { 232.0 })
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::new().fill(p.nav).inner_margin(Margin { left: 12, right: 12, top: 18, bottom: 14 }))
        .show(ui, |ui| {
            egui::Panel::bottom("nav_device")
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::new().inner_margin(Margin { left: 0, right: 0, top: 8, bottom: 0 }))
                .show(ui, |ui| nav_device(app, ui, &p, compact));
            brand(app, ui, compact);
            egui::ScrollArea::vertical().id_salt("nav_scroll").auto_shrink([false, false]).show(ui, |ui| nav(app, ui, &p, compact));
        });

    codes_strip(app, ui, &p);

    let has_side = matches!(app.page, Page::Dashboard | Page::Keys | Page::Knobs | Page::Lighting);
    let side_panel = has_side && width >= SIDE_INLINE;
    if side_panel {
        // Below the window buttons / Sous les boutons de la fenêtre.
        let top = if titlebar::OURS { 40 } else { 22 };
        egui::Panel::right("side")
            .exact_size(330.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(p.nav).inner_margin(Margin { left: 18, right: 18, top, bottom: 16 }))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("side_scroll").auto_shrink([false, false]).show(ui, |ui| side(app, ui, &p));
            });
    }

    // Errors, if any, in a slim strip at the bottom / Erreurs éventuelles dans un bandeau fin en bas.
    let mut messages: Vec<(String, Color32)> = Vec::new();
    if let Some(e) = &app.listener_error {
        messages.push((format!("Raw Input : {e}"), BAD));
    }
    if let Some(e) = &app.save_error {
        messages.push((trf!("Sauvegarde : {e}", "Saving: {e}"), BAD));
    }
    if let Some((t, e)) = app.live.errors.back().cloned() {
        if t.elapsed() < Duration::from_secs(20) {
            messages.push((e, WARN));
        }
    }
    if !messages.is_empty() {
        egui::Panel::bottom("messages")
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(p.nav).inner_margin(Margin { left: 28, right: 18, top: 8, bottom: 8 }))
            .show(ui, |ui| {
                for (m, c) in messages {
                    ui.label(RichText::new(m).color(c));
                }
            });
    }

    egui::Panel::top("header")
        .exact_size(HEADER)
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::new().inner_margin(Margin { left: 28, right: 42, top: 22, bottom: 0 }))
        .show(ui, |ui| header(app, ui, &p, titlebar::OURS && !side_panel));

    egui::CentralPanel::default()
        .frame(egui::Frame::new().inner_margin(Margin { left: 28, right: 28, top: 0, bottom: 16 }))
        .show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt(("page", app.page as u8)).auto_shrink([false, false]).show(ui, |ui| {
                egui::Frame::new().inner_margin(Margin { left: 0, right: 14, top: 13, bottom: 0 }).show(ui, |ui| {
                    page(app, ui, &p);
                    if has_side && !side_panel {
                        ui.add_space(14.0);
                        widgets::card(ui, &p, |ui| side(app, ui, &p));
                    }
                });
            });
        });

    if titlebar::OURS {
        titlebar::resize_edges(ui, window);
        titlebar::buttons(ui, &p, window);
    }
}

/// Strip at the bottom of the window while the deck still has the codes of an earlier version, which press Ctrl,
/// Shift and Alt: one click writes the new ones, with no new calibration ([`crate::config::Config::complete_mapping`]).
///
/// Bandeau en bas de la fenêtre tant que le deck a encore les codes d'une version précédente, qui appuient sur
/// Ctrl, Maj et Alt : un clic écrit les nouveaux, sans nouvelle calibration.
fn codes_strip(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    const SHOW_RESULT: Duration = Duration::from_secs(20);
    let result = app.codes_written.filter(|(_, t)| t.elapsed() < SHOW_RESULT);
    let done = matches!(result, Some((true, _)));
    if app.wizard.is_some() || !(app.live.former_codes || done) {
        return;
    }
    if let Some((_, t)) = result {
        ui.ctx().request_repaint_after(SHOW_RESULT.saturating_sub(t.elapsed()));
    }
    egui::Panel::bottom("codes")
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::new().fill(p.nav).inner_margin(Margin { left: 28, right: 18, top: 10, bottom: 10 }))
        .show(ui, |ui| {
            if !app.live.former_codes {
                let t = tr!("Deck mis à jour : les jeux ne voient plus ses codes.", "Deck updated: games no longer see its codes.");
                ui.label(RichText::new(format!("{}  {t}", icon::CHECK)).color(GOOD));
                return;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if app.programming_deck {
                    tr!("Écriture en cours…", "Writing…")
                } else {
                    tr!("Mettre à jour le deck", "Update the deck")
                };
                let can = app.device_connected && !app.programming_deck;
                ui.add_enabled_ui(can, |ui| {
                    if widgets::primary_button(ui, p, label, 0.0).clicked() {
                        app.request_program_deck();
                    }
                });
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    let (text, color) = if matches!(result, Some((false, _))) && !app.programming_deck {
                        (tr!("L'écriture a échoué : débranche le deck, rebranche-le, puis réessaie.", "Writing failed: unplug the deck, plug it back, then try again."), BAD)
                    } else {
                        (tr!("Dans un jeu, ton deck appuie aussi sur Ctrl, Maj et Alt.", "In a game, your deck also presses Ctrl, Shift and Alt."), WARN)
                    };
                    ui.label(RichText::new(text).color(color));
                    widgets::hint(
                        ui,
                        p,
                        tr!(
                            "Un clic suffit. Sur un autre ordinateur, mets aussi Deck à jour.",
                            "One click fixes it. On another computer, update Deck too."
                        ),
                    );
                });
            });
        });
}

fn page_name(page: Page) -> &'static str {
    match page {
        Page::Dashboard => tr!("Tableau de bord", "Dashboard"),
        Page::Keys => tr!("Touches", "Keys"),
        Page::Knobs => tr!("Potentiomètres", "Knobs"),
        Page::Lighting => tr!("Éclairage", "Lighting"),
        Page::Overlay => "Overlay",
        Page::Profiles => tr!("Profils", "Profiles"),
        Page::Sounds => tr!("Sons", "Sounds"),
        Page::Device => tr!("Appareil", "Device"),
        Page::Settings => tr!("Paramètres", "Settings"),
        Page::About => tr!("À propos", "About"),
    }
}

/// Page title, with the active-profile picker on the right on the pages that depend on it.
/// `window_buttons`: they are above this part of the window, so leave them their room.
///
/// Titre de la page, avec le sélecteur de profil actif à droite sur les pages qui en dépendent.
/// `window_buttons` : ils sont au-dessus de cette partie de la fenêtre, on leur laisse leur place.
fn header(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette, window_buttons: bool) {
    ui.horizontal(|ui| {
        // Not selectable, so the window can be moved by its title too / Non sélectionnable, pour pouvoir déplacer la fenêtre aussi par son titre.
        ui.add(egui::Label::new(RichText::new(page_name(app.page)).font(theme::heading(26.0)).color(p.text)).selectable(false));
        if matches!(app.page, Page::Dashboard | Page::Keys | Page::Knobs | Page::Lighting | Page::Sounds) {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                if window_buttons {
                    // The panel's margin already leaves 42 px of it; 12 px of gap.
                    // La marge du panneau en laisse déjà 42 px ; 12 px d'écart.
                    ui.add_space(titlebar::BUTTONS.x - 42.0 + 12.0);
                }
                profile_picker(app, ui, p);
            });
        }
    });
}

fn page(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    match app.page {
        Page::Dashboard => dashboard::center(app, ui, p),
        Page::Keys => keys::center(app, ui, p),
        Page::Knobs => knobs::center(app, ui, p),
        Page::Lighting => lighting::center(app, ui, p),
        Page::Overlay => settings::overlay(app, ui, p),
        Page::Profiles => settings::profiles(app, ui, p),
        Page::Sounds => library::page(app, ui, p),
        Page::Device => settings::device(app, ui, p),
        Page::Settings => settings::settings(app, ui, p),
        Page::About => settings::about(app, ui, p),
    }
}

fn side(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    ui.spacing_mut().slider_width = (ui.available_width() - 8.0).max(120.0);
    match app.page {
        Page::Dashboard => dashboard::side(app, ui, p),
        Page::Keys => keys::inspector(app, ui, p),
        Page::Knobs => knobs::inspector(app, ui, p),
        Page::Lighting => lighting::side(app, ui, p),
        _ => {}
    }
}

/// Logo and "DECK" wordmark at the top of the navigation.
///
/// Logo et logotype « DECK » en haut de la navigation.
fn brand(app: &mut DeckApp, ui: &mut egui::Ui, compact: bool) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(if compact { ui.available_width() } else { 34.0 }, 34.0), egui::Sense::hover());
        let logo = egui::Rect::from_center_size(if compact { rect.center() } else { rect.center() + Vec2::new(6.0, 0.0) }, Vec2::splat(32.0));
        // The Windows icon itself (smooth edges, same colours whatever the theme) / L'icône Windows elle-même (bords lisses, mêmes couleurs quel que soit le thème).
        let tex = app.logo.get_or_insert_with(|| {
            let img = egui::ColorImage::from_rgba_unmultiplied([64, 64], crate::tray::ICON_64);
            let opts = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
            ui.ctx().load_texture("deck-logo", img, opts)
        });
        ui.painter().image(tex.id(), logo, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        if !compact {
            ui.add_space(10.0);
            // "DECK" wordmark (assets/wordmark.svg, rendered at 3x) / Logotype « DECK » (assets/wordmark.svg, rendu en 3x).
            let tex = app.wordmark.get_or_insert_with(|| {
                let img = egui::ColorImage::from_rgba_unmultiplied([246, 81], WORDMARK);
                let opts = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
                ui.ctx().load_texture("deck-wordmark", img, opts)
            });
            // Same height as the icon / Même hauteur que l'icône.
            ui.add(egui::Image::new((tex.id(), Vec2::new(100.0, 33.0))));
        }
    });
}

fn nav(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette, compact: bool) {
    ui.add_space(18.0);
    let fx_badge = if app.config.led.external {
        Some(tr!("Autre appli", "Other app"))
    } else {
        app.fw.map(|_| app.config.led.fx.effect.labels().0)
    };
    let profiles = app.config.profiles.len().to_string();
    let sounds = app.sounds_count().to_string();
    let mut item = |ui: &mut egui::Ui, page: Page, ic: &str, badge: Option<&str>| {
        if widgets::nav_item(ui, p, app.page == page, ic, page_name(page), badge, compact) {
            app.page = page;
        }
    };
    item(ui, Page::Dashboard, icon::DASHBOARD, None);
    item(ui, Page::Keys, icon::TILES, None);
    item(ui, Page::Knobs, icon::KNOB, None);
    item(ui, Page::Lighting, icon::LIGHT, fx_badge);
    item(ui, Page::Overlay, icon::MONITOR, None);
    if compact {
        ui.add_space(8.0);
    } else {
        widgets::nav_section(ui, p, tr!("Bibliothèque", "Library"));
    }
    item(ui, Page::Profiles, icon::PROFILE, Some(&profiles));
    item(ui, Page::Sounds, icon::MUSIC, Some(&sounds));
    if compact {
        ui.add_space(8.0);
    } else {
        widgets::nav_section(ui, p, tr!("Système", "System"));
    }
    item(ui, Page::Device, icon::DEVICES, None);
    item(ui, Page::Settings, icon::SETTINGS, None);
    item(ui, Page::About, icon::INFO, None);
}

/// Device card at the bottom of the navigation (connection, firmware, language).
///
/// Carte de l'appareil en bas de la navigation (connexion, firmware, langue).
const WORDMARK: &[u8] = include_bytes!("../../assets/wordmark.rgba");

/// Project page (sources, firmware, docs) / Page du projet (sources, firmware, documentation).
pub(crate) const REPO_URL: &str = "https://github.com/vv7r/deck-macropad";

fn nav_device(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette, compact: bool) {
    {
        if compact {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), egui::Sense::click());
            let col = if app.device_connected { GOOD } else { BAD };
            ui.painter().circle_filled(rect.center(), 5.0, col);
            let tip = if app.device_connected { tr!("Deck connecté", "Deck connected") } else { tr!("Deck absent", "Deck not connected") };
            if resp.on_hover_text(tip).clicked() {
                app.page = Page::Device;
            }
            return;
        }
        egui::Frame::new()
            .fill(p.card)
            .stroke(egui::Stroke::new(1.0, p.border))
            .corner_radius(16)
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("Macropad 1189:8840").font(theme::heading(13.5)).color(p.text));
                    ui.add_space(2.0);
                    if app.device_connected {
                        widgets::status_pill(ui, GOOD, tr!("Connecté", "Connected"));
                    } else {
                        widgets::status_pill(ui, BAD, tr!("Non branché", "Not connected"));
                    }
                    if app.device_connected {
                        let fw = match app.fw {
                            Some(f) => format!("Firmware v{}.{}", f.major, f.minor),
                            None => tr!("Firmware d'origine", "Original firmware").to_string(),
                        };
                        ui.label(RichText::new(fw).size(12.0).color(p.text_dim));
                    }
                });
            });
    }
}

fn profile_picker(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette) {
    let names: Vec<String> = app.config.profiles.iter().map(|p| p.name.clone()).collect();
    let active = app.config.active_profile;
    let mut choice = None;
    egui::ComboBox::from_id_salt("profile_pick")
        .selected_text(RichText::new(format!("{}  {}", icon::PROFILE, app.config.profile_name())).color(p.text))
        .width(200.0)
        .show_ui(ui, |ui| {
            for (i, n) in names.iter().enumerate() {
                if ui.selectable_label(i == active, n).clicked() {
                    choice = Some(i);
                }
            }
        });
    if let Some(i) = choice {
        app.config.switch_profile(i);
    }
}

/// Effects to draw. LEDs left to another program: only the press effect, since Deck does not know
/// what they show behind it.
///
/// Effets à dessiner. LED laissées à un autre programme : seulement l'effet à l'appui, puisque Deck
/// ne sait pas ce qu'elles affichent derrière.
fn shown_fx(app: &DeckApp) -> std::borrow::Cow<'_, FxConfig> {
    use std::borrow::Cow;
    let led = &app.config.led;
    if led.external {
        Cow::Owned(FxConfig { effect: FxEffect::Off, ..led.fx.clone() })
    } else {
        Cow::Borrowed(&led.fx)
    }
}

/// View of the deck at `t` seconds (time of the animations); `lighting`: simulate the custom
/// firmware's LEDs (costs a repaint every frame while an effect moves).
///
/// Vue du deck à `t` secondes (temps des animations) ; `lighting` : simule les LED du firmware
/// personnalisé (coûte un redessin à chaque image tant qu'un effet bouge).
pub(crate) fn build_view(app: &DeckApp, p: &Palette, t: f64, lighting: bool) -> DeckView {
    let live = &app.live;
    let playing = &app.playing;
    // Latest key press (real deck or a click in the lighting page), for the wave preview.
    // Dernier appui de touche (vrai deck ou clic dans la page d'éclairage), pour l'aperçu de vague.
    let real = live
        .last_hit
        .iter()
        .filter_map(|(c, t)| match c {
            Control::Key(k) => Some((*k as usize, *t)),
            _ => None,
        })
        .max_by_key(|(_, t)| *t);
    let wave = [real, app.preview_hit.map(|(k, t)| (k as usize, t))]
        .into_iter()
        .flatten()
        .max_by_key(|(_, t)| *t)
        .map(|(k, t)| (k, t.elapsed().as_secs_f32() * app.fx_clock.map_or(1.0, |c| c.pace()) as f32));
    // Custom firmware: every LED is simulated (background effect + press effect).
    // Firmware personnalisé : chaque LED est simulée (effet de fond + effet à l'appui).
    let leds = app.fw.filter(|_| lighting).map(|_| {
        let press = wave.map(|(key, age)| fx_preview::Press { key, age });
        fx_preview::frame(&shown_fx(app), app.config.ui.orientation, t, press)
    });
    let keys = app
        .config
        .keys
        .iter()
        .enumerate()
        .map(|(k, kc)| KeyView {
            icon: kc.icon(),
            caption: kc.caption(),
            flash: app.flash(&live, Control::Key(k as u8)),
            playing: playing.contains(&(k as u8)),
            led: leds.and_then(|l| l.get(k).copied().flatten()),
        })
        .collect();
    let knobs = app
        .config
        .knobs
        .iter()
        .enumerate()
        .map(|(n, kc)| {
            let (color, name) = knob_target(&live, n, kc);
            let flash = KnobAction::ALL
                .iter()
                .map(|&a| app.flash(&live, Control::Knob(n as u8, a)))
                .fold(0.0, f32::max);
            KnobView {
                color,
                name,
                level: live.knob_level[n].map(|s| s.level),
                muted: live.knob_level[n].is_some_and(|s| s.muted),
                flash,
            }
        })
        .collect();
    // Custom firmware: everything is in the per-key colours; original firmware: bed tint + modes.
    // Firmware personnalisé : tout passe par les couleurs par touche ; firmware d'origine : teinte du fond + modes.
    // LEDs left to another program: no modes drawn / LED laissées à un autre programme : aucun mode dessiné.
    let (led_mode, led_color, press_color) = if app.fw.is_some() || app.config.led.external {
        (LedModeCfg::Off, app.config.led.fx.color, None)
    } else {
        (app.config.led.mode, led_rgb(app.config.led.color), None)
    };
    DeckView {
        led_mode,
        led_color,
        press_color,
        keys,
        knobs,
        selected: Some(app.selected),
        wave,
        accent: p.accent_light,
        connected: app.device_connected,
        orientation: app.config.ui.orientation,
        draggable: false,
    }
}

/// Colour and name of the current target of knob `n`.
///
/// Couleur et nom de la cible actuelle du potentiomètre `n`.
pub(crate) fn knob_target(live: &crate::engine::Live, n: usize, kc: &crate::config::KnobConfig) -> (Rgb, String) {
    match kc.mode() {
        crate::config::KnobMode::Apps => match &live.current_app[n] {
            Some(exe) => (crate::config::app_color(exe), crate::audio::pretty_exe(exe)),
            None => ([90, 96, 130], tr!("Aucune appli", "No app").to_string()),
        },
        crate::config::KnobMode::Outputs if kc.targets.is_empty() => ([90, 96, 130], tr!("Aucune sortie", "No output").to_string()),
        crate::config::KnobMode::Outputs => {
            let t = &kc.targets[live.current_target[n] % kc.targets.len()];
            (t.color, crate::engine::short_name(&t.kind.name()))
        }
    }
}

/// Draw the deck `width` wide (or less if `max_height` is smaller), centred, and handle clicks
/// and drags. Returns what happened.
///
/// Dessine le deck sur `width` de large (ou moins si `max_height` est plus petit), centré, et
/// gère les clics et glisser-déposer. Renvoie ce qui s'est passé.
pub(crate) fn show_deck(app: &mut DeckApp, ui: &mut egui::Ui, p: &Palette, max_width: f32, max_height: f32, draggable: bool) -> deck_visual::DeckResponse {
    // Deck time when known (firmware 1.5+), so the drawing shows the same phase as the keys.
    // Temps du deck quand il est connu (firmware 1.5+), pour que le dessin montre la même phase que les touches.
    let now = ui.input(|i| i.time);
    let t = app.fx_clock.map_or(now, |c| c.seconds(now));
    // The keys page edits actions: no lighting there (and no continuous repaint).
    // La page des touches édite les actions : pas d'éclairage ici (ni de redessin continu).
    let lighting = !draggable;
    let mut view = build_view(app, p, t, lighting);
    view.draggable = draggable;
    // The selection frame only means something on the keys page (dashboard, lighting: none).
    // Le cadre de sélection n'a de sens que sur la page des touches (tableau de bord, éclairage : aucun).
    if !draggable {
        view.selected = None;
    }
    let aspect = deck_visual::screen_aspect(view.orientation);
    let width = max_width.min(max_height / aspect).max(200.0);
    let press = view.wave.map(|(key, age)| fx_preview::Press { key, age });
    let animating = deck_visual::animating(&view)
        || !app.playing.is_empty()
        || (lighting && app.fw.is_some() && fx_preview::animated(&shown_fx(app), press));
    let resp = ui.vertical_centered(|ui| deck_visual::show(ui, &view, width)).inner;
    if animating {
        ui.ctx().request_repaint();
    }
    if let Some((a, b)) = resp.swap {
        app.config.swap_keys(a as usize, b as usize);
        app.selected = Selected::Key(b);
    }
    resp
}

/// Upright deck next to a column at least `side_min` wide: the deck width (≤ what `max_h` allows)
/// that fits, or None when there is not enough room (then stack them).
///
/// Deck vertical à côté d'une colonne d'au moins `side_min` de large : la largeur du deck (≤ ce
/// que `max_h` permet) qui rentre, ou None s'il manque de place (on les empile alors).
pub(crate) fn upright_fit(app: &DeckApp, avail: f32, max_h: f32, side_min: f32) -> Option<(f32, f32)> {
    if app.config.ui.orientation.is_landscape() {
        return None;
    }
    let aspect = deck_visual::screen_aspect(app.config.ui.orientation);
    let w = (avail - 40.0 - 16.0 - side_min).min(max_h / aspect);
    (w >= 200.0).then_some((w, w * aspect))
}

/// Size of the deck drawing in a full-width card (keys page, dashboard), from the card's inner width.
/// An upright deck is drawn taller so it fills the card.
///
/// Taille du dessin du deck dans une carte pleine largeur (page des touches, tableau de bord), d'après
/// la largeur intérieure de la carte. Un deck vertical est dessiné plus haut pour remplir la carte.
pub(crate) fn deck_card_size(app: &DeckApp, inner_w: f32) -> (f32, f32) {
    let h = if app.config.ui.orientation.is_landscape() { 430.0 } else { 620.0 };
    (inner_w.min(760.0), h)
}

/// Name of key `k` as shown to the user ("Touche 4 · Applause").
///
/// Nom de la touche `k` tel qu'affiché à l'utilisateur (« Touche 4 · Applause »).
pub(crate) fn key_title(app: &DeckApp, k: u8) -> String {
    let num = app.config.ui.orientation.key_number(k);
    let label = &app.config.keys[k as usize].label;
    if label.is_empty() {
        trf!("Touche {num}", "Key {num}")
    } else {
        trf!("Touche {num} · {label}", "Key {num} · {label}")
    }
}

/// Placeholder text in the middle of an empty area.
///
/// Texte indicatif au milieu d'une zone vide.
pub(crate) fn empty_state(ui: &mut egui::Ui, p: &Palette, ic: &str, text: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 90.0), egui::Sense::hover());
    ui.painter().text(rect.center() - Vec2::new(0.0, 14.0), Align2::CENTER_CENTER, ic, FontId::proportional(26.0), p.text_faint);
    ui.painter().text(rect.center() + Vec2::new(0.0, 20.0), Align2::CENTER_CENTER, text, FontId::proportional(13.0), p.text_dim);
}
