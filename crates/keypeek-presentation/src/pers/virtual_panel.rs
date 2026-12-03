//! Settings-window panel for driving the virtual keyboard (layers and key presses).

use crate::ui_widgets::titled_group;
use keypeek_protocol::firmware::virtual_kbd;

/// Draws the panel. Does nothing unless a virtual keyboard is connected.
pub fn draw(ui: &mut egui::Ui) {
    let Some(controller) = virtual_kbd::controller() else {
        return;
    };

    titled_group(ui, "Virtual Keyboard", |ui| {
        let active = controller.active_layers();
        ui.horizontal_wrapped(|ui| {
            ui.label("Layers");
            for (index, name) in controller.layer_names().iter().enumerate() {
                if index == 0 {
                    if ui
                        .selectable_label(active == 0, name)
                        .on_hover_text("Back to the base layer only")
                        .clicked()
                    {
                        controller.set_layers(0);
                    }
                    continue;
                }
                let bit = 1u32 << index;
                let response = ui.selectable_label(active & bit != 0, name).on_hover_text(
                    "Left-click: switch to this layer. Right-click: toggle it on top.",
                );
                if response.clicked() {
                    controller.set_layers(bit);
                } else if response.secondary_clicked() {
                    controller.set_layers(active ^ bit);
                }
            }
        });

        ui.horizontal(|ui| {
            let levels = keypeek_protocol::pers::battery::levels();
            let mut known = !levels.is_empty();
            let mut left = levels.peripheral.unwrap_or(80);
            let mut right = levels.central.unwrap_or(80);
            let mut changed = ui.checkbox(&mut known, "Battery").changed();
            ui.add_enabled_ui(known, |ui| {
                ui.label("L");
                changed |= ui
                    .add(egui::DragValue::new(&mut left).range(1..=100).suffix(" %"))
                    .changed();
                ui.label("R");
                changed |= ui
                    .add(egui::DragValue::new(&mut right).range(1..=100).suffix(" %"))
                    .changed();
            });
            if changed {
                controller.set_battery(known.then_some(right), known.then_some(left));
            }
        });

        ui.collapsing("Keys", |ui| {
            ui.weak("Left-click: tap. Right-click: hold / release.");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
                for position in 0..controller.key_count() {
                    let pressed = controller.is_pressed(position);
                    let response = ui.add_sized(
                        [30.0, 20.0],
                        egui::Button::selectable(pressed, position.to_string()),
                    );
                    if response.clicked() {
                        controller.tap_key(position);
                    } else if response.secondary_clicked() {
                        controller.set_key(position, !pressed);
                    }
                }
            });
        });
    });
}
