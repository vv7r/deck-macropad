use deck_core::device::WriteMode;
use deck_core::protocol::{LedColor, LedMode};
use eframe::egui::{self, Color32, RichText};

use super::{BAD, OK, WARN};
use crate::app::DebugApp;

pub fn draw(app: &mut DebugApp, ui: &mut egui::Ui) {
    let connected = app.connected() && app.api.is_some();

    ui.horizontal(|ui| {
        ui.label(tr!("Format d'écriture HID :", "HID write format:"));
        egui::ComboBox::from_id_salt("write_mode")
            .selected_text(app.program.mode.label())
            .show_ui(ui, |ui| {
                for m in WriteMode::ALL {
                    ui.selectable_value(&mut app.program.mode, m, m.label());
                }
            });
        ui.label(RichText::new(tr!("(laisse « Auto » sauf si l'écriture échoue)", "(keep “Auto” unless writing fails)")).weak());
    });
    ui.separator();

    // --- Key mapping / Mapping des touches ---------------------------------------------------
    ui.heading(tr!("Mapping des touches", "Key mapping"));
    ui.label(tr!(
        "Écrit dans le deck des codes uniques et inoffensifs : touches 1–12 ➡ Ctrl+Shift+F13…F24, \
         potentiomètres (gauche / clic / droite) ➡ Ctrl+Alt+Shift+F13…F18. \
         L'appli les reconnaît ensuite sans confusion avec ton vrai clavier.",
        "Writes unique, harmless codes to the deck: keys 1–12 ➡ Ctrl+Shift+F13…F24, \
         knobs (left / press / right) ➡ Ctrl+Alt+Shift+F13…F18. \
         The app then recognizes them without mixing them up with your real keyboard."
    ));
    ui.horizontal(|ui| {
        ui.label(tr!("Couche :", "Layer:"));
        for l in 0..3u8 {
            ui.selectable_value(&mut app.program.layer, l, format!("{}", l + 1));
        }
        ui.add_enabled_ui(connected, |ui| {
            if ui.button(tr!("✏ Écrire le mapping debug…", "✏ Write the debug mapping…")).clicked() {
                app.program.confirm_open = true;
            }
        });
    });

    if app.program.confirm_open {
        let modal = egui::Modal::new(egui::Id::unique("confirm_write")).show(ui.ctx(), |ui| {
            ui.set_max_width(420.0);
            ui.heading(tr!("Écraser la configuration du deck ?", "Overwrite the deck's configuration?"));
            ui.label(trf!(
                "Les 12 touches et les 2 potentiomètres de la couche {} vont être reprogrammés. \
                 La configuration actuelle de cette couche sera perdue (tu peux la remettre avec \
                 l'appli d'origine).",
                "The 12 keys and 2 knobs of layer {} will be reprogrammed. \
                 This layer's current configuration will be lost (you can restore it with \
                 the original app).",
                app.program.layer + 1
            ));
            ui.add_space(8.0);
            let mut result = None;
            ui.horizontal(|ui| {
                if ui.button(RichText::new(tr!("Écrire", "Write")).color(WARN)).clicked() {
                    result = Some(true);
                }
                if ui.button(tr!("Annuler", "Cancel")).clicked() {
                    result = Some(false);
                }
            });
            result
        });
        match modal.inner {
            Some(true) => {
                app.program.confirm_open = false;
                app.write_debug_mapping();
            }
            Some(false) => app.program.confirm_open = false,
            None if modal.should_close() => app.program.confirm_open = false,
            None => {}
        }
    }

    ui.add_space(12.0);
    ui.separator();

    // --- LEDs / Éclairage LED ----------------------------------------------------------------
    ui.heading("LEDs");
    ui.horizontal(|ui| {
        ui.label(tr!("Couche :", "Layer:"));
        for l in 0..3u8 {
            ui.selectable_value(&mut app.program.led_layer, l, format!("{}", l + 1));
        }
        ui.separator();
        ui.label(tr!("Mode :", "Mode:"));
        egui::ComboBox::from_id_salt("led_mode")
            .selected_text(app.program.led_mode.label())
            .show_ui(ui, |ui| {
                for m in LedMode::ALL {
                    ui.selectable_value(&mut app.program.led_mode, m, m.label());
                }
            });
    });
    if app.program.led_mode.has_color() {
        ui.horizontal(|ui| {
            ui.label(tr!("Couleur :", "Color:"));
            for c in LedColor::ALL {
                let [r, g, b] = c.rgb();
                let selected = app.program.led_color == c;
                let text = RichText::new(format!("⏺ {}", c.label())).color(Color32::from_rgb(r, g, b));
                if ui.selectable_label(selected, text).clicked() {
                    app.program.led_color = c;
                }
            }
        });
    }
    ui.horizontal(|ui| {
        ui.add_enabled_ui(connected, |ui| {
            if ui.button(tr!("💡 Envoyer", "💡 Send")).clicked() {
                let p = &app.program;
                let (l, m, c) = (p.led_layer, p.led_mode, p.led_color);
                app.send_led(l, m, c);
            }
            if app.program.cycle.is_some() {
                if ui.button(tr!("⏹ Arrêter le cycle", "⏹ Stop the cycle")).clicked() {
                    app.program.cycle = None;
                }
            } else if ui
                .button(tr!("🌈 Cycle de test", "🌈 Test cycle"))
                .on_hover_text(tr!(
                    "Enchaîne tous les modes et couleurs (1,5 s chacun) sur la couche choisie",
                    "Goes through every mode and color (1.5 s each) on the chosen layer"
                ))
                .clicked()
            {
                app.start_led_cycle();
            }
        });
        if let Some(cy) = &app.program.cycle {
            if let Some((m, c)) = cy.idx.checked_sub(1).and_then(|i| cy.steps.get(i)) {
                let what = if m.has_color() { format!("{} {}", m.label(), c.label()) } else { m.label().into() };
                ui.label(trf!("{}/{} : {what}", "{}/{}: {what}", cy.idx, cy.steps.len()));
            }
        }
    });
    ui.label(
        RichText::new(tr!(
            "Les LEDs sont gérées par le firmware : on choisit un mode et une couleur par couche, \
             pas de contrôle touche par touche.",
            "The LEDs are handled by the firmware: you pick one mode and one color per layer, \
             no per-key control."
        ))
        .weak(),
    );

    ui.add_space(12.0);
    ui.separator();
    led_experiment(app, ui, connected);

    ui.add_space(12.0);
    ui.separator();
    ui.horizontal(|ui| {
        ui.heading(tr!("Journal d'écriture", "Write log"));
        if ui.button(tr!("Effacer", "Clear")).clicked() {
            app.program.log.clear();
        }
    });
    egui::ScrollArea::vertical()
        .stick_to_bottom(true)
        .auto_shrink([false, false])
        .show(ui, |ui| {
                for line in &app.program.log {
                    let t = RichText::new(line).monospace();
                    ui.label(if line.contains('✗') {
                        t.color(BAD)
                    } else if line.contains('✔') {
                        t.color(OK)
                    } else {
                        t
                    });
                }
            });
    }

    /// Raw LED packet editor, to discover the real "off" code and a possible brightness byte.
    ///
    /// Éditeur de paquet LED brut permettant de tester le code d'extinction et d'éventuels octets de luminosité.
    fn led_experiment(app: &mut DebugApp, ui: &mut egui::Ui, connected: bool) {
        egui::CollapsingHeader::new(tr!("🔬 LED expérimental (octets bruts)", "🔬 Experimental LED (raw bytes)"))
            .id_salt("led_experiment")
            .show(ui, |ui| {
            ui.label(
                RichText::new(tr!(
                    "Paquet LED : 03 FE B0 <couche> 08 … octet 10, octet 11, octet 12 = (couleur<<4)|mode, 13–15. \
                     Change un octet, envoie, et regarde le deck.",
                    "LED packet: 03 FE B0 <layer> 08 … byte 10, byte 11, byte 12 = (color<<4)|mode, 13–15. \
                     Change a byte, send it and watch the deck."
                ))
                .weak(),
            );
            let exp = &mut app.program.exp;
            ui.horizontal_wrapped(|ui| {
                for (i, byte) in exp.iter_mut().enumerate() {
                    ui.vertical(|ui| {
                        let sel = app.program.exp_sweep == i;
                        if ui.selectable_label(sel, format!("[{i}]")).on_hover_text(tr!("Octet balayé par ◀ ▶", "Byte swept by ◀ ▶")).clicked() {
                            app.program.exp_sweep = i;
                        }
                        let editable = i >= 3;
                        ui.add_enabled(
                            editable,
                            egui::DragValue::new(byte).hexadecimal(2, false, true).speed(0.2),
                        );
                    });
                }
            });
            ui.horizontal(|ui| {
                ui.add_enabled_ui(connected, |ui| {
                    let i = app.program.exp_sweep.max(3);
                    if ui.button(tr!("◀ −1 et envoyer", "◀ −1 and send")).clicked() {
                        app.program.exp[i] = app.program.exp[i].wrapping_sub(1);
                        app.send_led_raw();
                    }
                    if ui.button(tr!("Envoyer", "Send")).clicked() {
                        app.send_led_raw();
                    }
                    if ui.button(tr!("+1 et envoyer ▶", "+1 and send ▶")).clicked() {
                        app.program.exp[i] = app.program.exp[i].wrapping_add(1);
                        app.send_led_raw();
                    }
                });
                ui.checkbox(&mut app.program.exp_no_commit, tr!("Sans validation (n'envoie pas 03 FD FE FF)", "No commit (does not send 03 FD FE FF)"))
                    .on_hover_text(tr!(
                        "Pour tester un changement temporaire, non enregistré dans le deck",
                        "To test a temporary change, not saved in the deck"
                    ));
                if ui.button(tr!("Réinitialiser (cyan fixe)", "Reset (solid cyan)")).clicked() {
                    app.program.exp = [0x03, 0xfe, 0xb0, 0x01, 0x08, 0, 0, 0, 0, 0, 0x01, 0x00, 0x51, 0, 0, 0];
                }
            });
        });
}
