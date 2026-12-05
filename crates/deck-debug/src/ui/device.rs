use eframe::egui::{self, RichText};

use super::{BAD, OK};
use crate::app::DebugApp;

pub fn draw(app: &mut DebugApp, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        if ui.button(tr!("🔄 Rescanner", "🔄 Rescan")).clicked() {
            app.rescan();
        }
        ui.label(tr!(
            "Le rescan est automatique au branchement / débranchement.",
            "Rescanning is automatic when the deck is plugged in or out."
        ));
    });
    if let Some(e) = &app.scan_error {
        ui.label(RichText::new(e).color(BAD));
    }
    ui.separator();
    if app.collections.is_empty() {
        ui.label(RichText::new(tr!(
            "Aucun périphérique 1189:8840 trouvé. Vérifie le câble USB.",
            "No 1189:8840 device found. Check the USB cable."
        )).color(BAD));
        return;
    }
    let first = &app.collections[0];
    ui.label(trf!(
        "Fabricant : {}   Produit : {}   Série : {}   Version : 0x{:04X}",
        "Manufacturer: {}   Product: {}   Serial: {}   Version: 0x{:04X}",
        empty(&first.manufacturer),
        empty(&first.product),
        empty(&first.serial),
        first.release
    ));
    ui.label(tr!(
        "Pilotes Windows génériques (HidUsb / kbdhid / mouhid) : aucun driver spécifique n'est nécessaire.",
        "Generic Windows drivers (HidUsb / kbdhid / mouhid): no specific driver is needed."
    ));
    ui.add_space(8.0);
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("collections").striped(true).num_columns(6).spacing([16.0, 6.0]).show(ui, |ui| {
            for h in [
                "Interface",
                "Usage",
                tr!("Rôle", "Role"),
                "Reports in/out/feature",
                tr!("IDs sortie", "Output IDs"),
                tr!("Chemin", "Path"),
            ] {
                ui.strong(h);
            }
            ui.end_row();
            for c in &app.collections {
                let iface = format!("MI_{:02}", c.interface);
                ui.label(if c.is_program_interface() { RichText::new(iface).color(OK).strong() } else { RichText::new(iface) });
                ui.monospace(format!("0x{:04X}/0x{:04X}", c.usage_page, c.usage));
                ui.label(c.describe_usage());
                match &c.caps {
                    Ok(k) => {
                        ui.monospace(format!("{} / {} / {}", k.input_len, k.output_len, k.feature_len));
                        ui.monospace(format!("{:?}", k.output_report_ids));
                    }
                    Err(e) => {
                        ui.label(RichText::new(e).color(BAD));
                        ui.label("");
                    }
                }
                ui.add(egui::Label::new(RichText::new(&c.path).monospace().small()).truncate())
                    .on_hover_text(&c.path);
                ui.end_row();
            }
        });
    });
}

fn empty(s: &str) -> &str {
    if s.is_empty() { "—" } else { s }
}
