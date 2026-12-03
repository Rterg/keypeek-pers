//! "KeyPeek-Pers" group of the settings window.

use super::runtime::runtime;
use super::settings::DisplayMode;
use crate::ui_widgets::titled_group;

pub fn draw(ui: &mut egui::Ui) {
    let runtime = runtime();
    let mut settings = runtime.settings();

    titled_group(ui, "KeyPeek-Pers", |ui| {
        egui::Grid::new("pers_grid")
            .num_columns(2)
            .striped(true)
            .spacing([20.0, 10.0])
            .show(ui, |ui| {
                ui.label("Display mode");
                egui::ComboBox::from_id_salt("pers_display_mode")
                    .width(ui.available_width())
                    .selected_text(settings.display_mode.to_string())
                    .show_ui(ui, |ui| {
                        for mode in DisplayMode::ALL {
                            ui.selectable_value(&mut settings.display_mode, mode, mode.to_string());
                        }
                    });
                ui.end_row();

                ui.label("Show / hide hotkey");
                let capturing = runtime.is_capturing_hotkey();
                let label = if capturing {
                    "Press a key... (Esc cancels)".to_string()
                } else {
                    settings.toggle_hotkey.to_string()
                };
                let button = ui
                    .add_sized(
                        ui.available_size(),
                        egui::Button::selectable(capturing, label),
                    )
                    .on_hover_text("Click, then press the key (with modifiers) to use");
                if button.clicked() {
                    if capturing {
                        runtime.finish_hotkey_capture(None);
                    } else {
                        runtime.begin_hotkey_capture();
                    }
                }
                ui.end_row();

                ui.label("Startup");
                ui.checkbox(
                    &mut settings.autoconnect,
                    "Connect to the last keyboard automatically",
                );
                ui.end_row();
            });

        if let Some(error) = runtime.hotkey_error() {
            ui.colored_label(ui.visuals().warn_fg_color, error);
        }
    });

    runtime.update_settings(|current| {
        current.display_mode = settings.display_mode;
        current.autoconnect = settings.autoconnect;
    });
}
