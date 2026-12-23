//! "KeyPeek-Pers" group of the settings window.

use super::runtime::runtime;
use super::settings::{DisplayMode, TrackballMode};
use crate::ui_widgets::titled_group;
use keypeek_protocol::pers::trackball::{self, Speeds};

/// `layer_names` are the connected keyboard's layers; empty when nothing is connected.
pub fn draw(ui: &mut egui::Ui, layer_names: &[String]) {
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

                ui.label("Opacity");
                ui.add(
                    egui::Slider::new(
                        &mut settings.opacity,
                        super::settings::PersSettings::MIN_OPACITY..=1.0,
                    )
                    .custom_formatter(|value, _| format!("{:.0} %", value * 100.0)),
                );
                ui.end_row();

                ui.label("Position");
                let mut custom = settings.custom_position.is_some();
                if ui
                    .checkbox(
                        &mut custom,
                        "Custom: drag the overlay while this window is open",
                    )
                    .on_hover_text("Unchecked: the overlay follows the Alignment setting above")
                    .changed()
                {
                    settings.custom_position =
                        custom.then(|| runtime.overlay_position().unwrap_or((40.0, 40.0)));
                }
                ui.end_row();

                let monitors = runtime.monitor_names();
                if monitors.len() > 1 {
                    ui.label("Monitor");
                    let selected = settings.monitor.unwrap_or(0).min(monitors.len() - 1);
                    egui::ComboBox::from_id_salt("pers_monitor")
                        .width(ui.available_width())
                        .selected_text(monitors[selected].as_str())
                        .show_ui(ui, |ui| {
                            for (index, name) in monitors.iter().enumerate() {
                                if ui.selectable_label(index == selected, name).clicked() {
                                    settings.monitor = Some(index);
                                }
                            }
                        });
                    ui.end_row();
                }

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

        ui.add_space(6.0);
        ui.checkbox(&mut settings.show_ime, "Show Korean / English input state");
        ui.checkbox(
            &mut settings.show_modifiers,
            "Show modifier keys and Caps Lock",
        );
        ui.horizontal(|ui| {
            ui.checkbox(&mut settings.show_battery, "Show battery, warn at");
            ui.add(
                egui::DragValue::new(&mut settings.battery_low_percent)
                    .range(0..=100)
                    .suffix(" %"),
            );
        });
        ui.checkbox(&mut settings.show_trackball, "Show trackball mode");
        if settings.show_trackball && !layer_names.is_empty() {
            ui.collapsing("Trackball mode per layer", |ui| {
                egui::Grid::new("pers_trackball_grid")
                    .num_columns(2)
                    .spacing([20.0, 6.0])
                    .show(ui, |ui| {
                        for (index, name) in layer_names.iter().enumerate().take(32) {
                            let layer = index as u8;
                            let mut mode = settings.trackball_mode(layer);
                            ui.label(if name.is_empty() {
                                format!("Layer {index}")
                            } else {
                                format!("{index}: {name}")
                            });
                            egui::ComboBox::from_id_salt(("pers_trackball_mode", index))
                                .selected_text(mode.to_string())
                                .show_ui(ui, |ui| {
                                    for option in TrackballMode::ALL {
                                        ui.selectable_value(&mut mode, option, option.to_string());
                                    }
                                });
                            settings.set_trackball_mode(layer, mode);
                            ui.end_row();
                        }
                    });
            });
        }
    });

    draw_trackball_speed(ui);

    runtime.update_settings(|current| {
        current.display_mode = settings.display_mode;
        current.autoconnect = settings.autoconnect;
        current.opacity = settings.opacity;
        // `custom_position` also changes when the overlay is dragged, so only the
        // on/off switch is taken from this panel.
        if current.custom_position.is_some() != settings.custom_position.is_some() {
            current.custom_position = settings.custom_position;
        }
        current.monitor = settings.monitor;
        current.show_trackball = settings.show_trackball;
        current.show_ime = settings.show_ime;
        current.show_modifiers = settings.show_modifiers;
        current.show_battery = settings.show_battery;
        current.battery_low_percent = settings.battery_low_percent;
        current.trackball_modes = settings.trackball_modes.clone();
    });
}

/// Speeds stored on the keyboard. Hidden while the connected keyboard has no trackball module.
fn draw_trackball_speed(ui: &mut egui::Ui) {
    let Some(state) = trackball::state() else {
        return;
    };
    let mut speeds = state.speeds;
    titled_group(ui, "Trackball Speed", |ui| {
        egui::Grid::new("pers_trackball_speed_grid")
            .num_columns(2)
            .striped(true)
            .spacing([20.0, 10.0])
            .show(ui, |ui| {
                ui.label("Pointer");
                ui.add(
                    egui::Slider::new(
                        &mut speeds.pointer_cpi,
                        trackball::POINTER_CPI_MIN..=state.sensor_cpi,
                    )
                    .step_by(50.0)
                    .suffix(" CPI"),
                );
                ui.end_row();

                ui.label("Scroll");
                ui.add(
                    egui::Slider::new(&mut speeds.scroll_percent, trackball::SCROLL_PERCENT)
                        .step_by(5.0)
                        .suffix(" %"),
                );
                ui.end_row();

                ui.label("Slow mode");
                ui.add(
                    egui::Slider::new(&mut speeds.slow_percent, trackball::SLOW_PERCENT)
                        .step_by(5.0)
                        .suffix(" %"),
                )
                .on_hover_text("Speed while the layer key is held, relative to the normal speed");
                ui.end_row();
            });
        ui.horizontal(|ui| {
            if ui.button("Reset to defaults").clicked() {
                speeds = Speeds::default();
            }
            ui.weak("Stored on the keyboard");
        });
    });
    trackball::set_speeds(speeds);
}
