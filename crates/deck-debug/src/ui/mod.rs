mod device;
mod journal;
mod live;
mod program;

use eframe::egui::{self, Color32, RichText};

use crate::app::{DebugApp, Tab};

pub const OK: Color32 = Color32::from_rgb(80, 200, 120);
pub const BAD: Color32 = Color32::from_rgb(230, 90, 80);
pub const WARN: Color32 = Color32::from_rgb(235, 180, 60);
pub const ACCENT: Color32 = Color32::from_rgb(80, 160, 255);

pub fn draw(app: &mut DebugApp, ui: &mut egui::Ui) {
    egui::Panel::top("tabs").show(ui, |ui| {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.heading("Deck debug");
            ui.separator();
            for (tab, label) in [
                (Tab::Live, tr!("🎮 Vue live", "🎮 Live view")),
                (Tab::Journal, tr!("📜 Journal brut", "📜 Raw log")),
                (Tab::Device, tr!("🔌 Périphérique", "🔌 Device")),
                (Tab::Program, tr!("⚙ Programmation & LEDs", "⚙ Programming & LEDs")),
            ] {
                ui.selectable_value(&mut app.tab, tab, label);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let en = deck_core::lang::is_en();
                if ui.selectable_label(en, "EN").clicked() {
                    deck_core::lang::set_english(true);
                }
                if ui.selectable_label(!en, "FR").clicked() {
                    deck_core::lang::set_english(false);
                }
            });
        });
        ui.add_space(4.0);
    });

    egui::Panel::bottom("status").show(ui, |ui| {
        ui.horizontal(|ui| {
            if app.connected() {
                ui.label(RichText::new(tr!("⏺ Deck 1189:8840 connecté", "⏺ Deck 1189:8840 connected")).color(OK));
                ui.label(trf!("({} collections HID)", "({} HID collections)", app.collections.len()));
            } else {
                ui.label(RichText::new(tr!("⏺ Deck non détecté", "⏺ Deck not detected")).color(BAD));
            }
            ui.separator();
            match (&app.listener, &app.listener_error) {
                (_, Some(e)) => {
                    ui.label(RichText::new(trf!("Raw Input : {e}", "Raw Input: {e}")).color(BAD));
                }
                (Some(_), None) => {
                    ui.label(RichText::new(tr!("Raw Input actif", "Raw Input active")).color(OK));
                }
                (None, None) => {
                    ui.label(tr!("Raw Input inactif", "Raw Input inactive"));
                }
            }
            if let Some(e) = &app.api_error {
                ui.separator();
                ui.label(RichText::new(e).color(BAD));
            }
            if let Some(l) = &app.learn {
                ui.separator();
                if let Some(c) = l.current() {
                    ui.label(RichText::new(trf!("Apprentissage : actionne « {c} »", "Learning: use “{c}”")).color(WARN));
                }
            }
        });
    });

    egui::CentralPanel::default().show(ui, |ui| match app.tab {
        Tab::Live => live::draw(app, ui),
        Tab::Journal => journal::draw(app, ui),
        Tab::Device => device::draw(app, ui),
        Tab::Program => program::draw(app, ui),
    });
}
