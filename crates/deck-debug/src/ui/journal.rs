use eframe::egui::{self, RichText, TextStyle};

use super::{ACCENT, WARN};
use crate::app::DebugApp;

pub fn draw(app: &mut DebugApp, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.checkbox(&mut app.paused, "Pause");
        ui.checkbox(&mut app.show_all_devices, tr!("Afficher aussi les autres périphériques", "Also show other devices"));
        if ui.button(tr!("Effacer", "Clear")).clicked() {
            app.clear_log();
        }
        if let Some(l) = &app.listener {
            if ui
                .button(tr!("Réenregistrer Raw Input", "Re-register Raw Input"))
                .on_hover_text(tr!("À utiliser si plus aucun événement n'arrive", "Use it if no events arrive anymore"))
                .clicked()
            {
                l.reregister();
            }
        }
        ui.label(trf!("{} événements", "{} events", app.log.len()));
    });
    ui.label(
        RichText::new(
            tr!(
                "Seuls les événements du deck sont affichés par défaut : ton clavier principal ne doit pas apparaître.",
                "Only the deck's events are shown by default: your main keyboard should not appear."
            ),
        )
        .weak(),
    );
    ui.separator();
    let row_h = ui.text_style_height(&TextStyle::Monospace) + 2.0;
    egui::ScrollArea::vertical()
        .stick_to_bottom(true)
        .auto_shrink([false, false])
        .show_rows(ui, row_h, app.log.len(), |ui, range| {
            for e in app.log.range(range) {
                ui.horizontal(|ui| {
                    ui.monospace(format!("{:>9.3}s", e.t.as_secs_f64()));
                    let src = if e.is_deck { format!("DECK {:<11}", e.source) } else { trf!("autre {:<10}", "other {:<10}", e.source) };
                    let src = RichText::new(src).monospace();
                    ui.label(if e.is_deck { src.color(ACCENT) } else { src.weak() });
                    ui.monospace(&e.text);
                    if let Some(d) = &e.decoded {
                        ui.label(RichText::new(format!("⇒ {d}")).monospace().color(WARN));
                    }
                });
            }
        });
}
