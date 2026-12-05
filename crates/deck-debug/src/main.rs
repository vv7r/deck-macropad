//! Debug tool for the 1189:8840 macropad: device info, live view of the 18 inputs,
//! raw event log, mapping programming and LED tests.
//!
//! Outil de diagnostic pour le macropad 1189:8840 : informations périphérique, vue temps réel
//! des 18 entrées, journal brut d'événements, programmation du mapping et tests des LED.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[macro_use]
extern crate deck_core;

mod app;
mod ui;

fn main() -> eframe::Result {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    // Follow the OS language unless `--en` / `--fr` is given; the FR / EN switch in the top bar changes it.
    // Suit la langue du système sauf avec `--en` / `--fr` ; le sélecteur FR / EN de la barre du haut la change.
    let forced = std::env::args().find_map(|a| match a.as_str() {
        "--en" => Some(true),
        "--fr" => Some(false),
        _ => None,
    });
    deck_core::lang::set_english(forced.unwrap_or_else(|| !deck_core::lang::system_is_french()));
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Deck — debug")
            .with_inner_size([1100.0, 760.0])
            .with_min_inner_size([820.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "deck-debug",
        options,
        Box::new(|cc| Ok(Box::new(app::DebugApp::new(cc)))),
    )
}
