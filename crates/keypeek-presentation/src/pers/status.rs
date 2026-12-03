//! Status indicators painted on top of the keyboard overlay: the trackball mode at
//! the trackball's place, and a column of chips (IME, battery, modifiers) in the gap
//! between the two halves.
//!
//! Everything is painted at positions given in key units relative to the overlay's
//! top-left corner, so it scales with the "Key unit size" setting and takes no layout
//! space of its own.

use super::ime::ImeState;
use super::modifiers::ModifierState;
use super::settings::{PersSettings, TrackballMode};
use crate::key_paint::to_egui_color;
use crate::settings::Settings;
use keypeek_protocol::pers::battery::{self, BatteryLevels};
use keypeek_protocol::Keyboard;

/// Trackball mode in effect for a set of active layers.
///
/// Mirrors the firmware: a mode applies while its layer is active, even when another
/// layer sits on top of it. When several active layers have a mode, the highest wins.
/// Returns the mode and the layer that caused it (`None` for the pointer default).
pub fn trackball_mode_for(
    active_layers: u32,
    settings: &PersSettings,
) -> (TrackballMode, Option<u8>) {
    (0..32u8)
        .rev()
        .filter(|layer| active_layers & (1 << layer) != 0)
        .map(|layer| (settings.trackball_mode(layer), layer))
        .find(|(mode, _)| *mode != TrackballMode::Pointer)
        .map(|(mode, layer)| (mode, Some(layer)))
        .unwrap_or((TrackballMode::Pointer, None))
}

fn trackball_icon(mode: TrackballMode) -> &'static str {
    match mode {
        TrackballMode::Pointer => egui_phosphor::regular::CURSOR,
        TrackballMode::Scroll => egui_phosphor::regular::ARROWS_VERTICAL,
        TrackballMode::Precision => egui_phosphor::regular::CROSSHAIR,
    }
}

/// One line of the status column.
pub struct Chip {
    pub text: String,
    pub fill: egui::Color32,
    pub font: egui::Color32,
}

/// Colors shared by all indicators, derived from the upstream theme.
pub struct StatusColors {
    pub base: egui::Color32,
    pub font: egui::Color32,
    pub warning: egui::Color32,
    /// Highlight for "something is switched on" (Hangul input, held modifiers).
    pub accent: egui::Color32,
}

impl StatusColors {
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            base: to_egui_color(settings.theme.layer_color(0)),
            font: to_egui_color(settings.theme.font_color),
            warning: egui::Color32::from_rgba_unmultiplied(200, 70, 60, 239),
            accent: egui::Color32::from_rgba_unmultiplied(70, 110, 190, 239),
        }
    }
}

/// The input-language chip: "한" / "A" like the Windows taskbar, "?" when unknown.
pub fn ime_chip(state: ImeState, korean_font: bool, colors: &StatusColors) -> Chip {
    let (text, fill) = match state {
        ImeState::Hangul => (if korean_font { "한" } else { "KO" }, colors.accent),
        ImeState::English => ("A", colors.base),
        ImeState::Unknown => ("IME ?", colors.base.gamma_multiply(0.6)),
    };
    Chip {
        text: text.to_string(),
        fill,
        font: colors.font,
    }
}

/// The modifier chip, or `None` while no modifier is held and Caps Lock is off.
pub fn modifier_chip(state: ModifierState, colors: &StatusColors) -> Option<Chip> {
    (!state.is_empty()).then(|| Chip {
        text: state.summary(),
        fill: colors.accent,
        font: colors.font,
    })
}

/// The battery chip, or `None` when no level is known. Left is the peripheral half,
/// right the central one. Turns to the warning color at or below `low_percent`.
pub fn battery_chip(levels: BatteryLevels, low_percent: u8, colors: &StatusColors) -> Option<Chip> {
    let lowest = levels.lowest()?;
    let part = |label: &str, level: Option<u8>| match level {
        Some(level) => format!("{label} {level}%"),
        None => format!("{label} --"),
    };
    Some(Chip {
        text: format!(
            "{}   {}",
            part("L", levels.peripheral),
            part("R", levels.central)
        ),
        fill: if lowest <= low_percent {
            colors.warning
        } else {
            colors.base
        },
        font: colors.font,
    })
}

fn paint_trackball(
    painter: &egui::Painter,
    origin: egui::Pos2,
    unit: f32,
    active_layers: u32,
    upstream: &Settings,
    pers: &PersSettings,
    colors: &StatusColors,
) {
    let (mode, layer) = trackball_mode_for(active_layers, pers);
    let center = origin + egui::vec2(pers.trackball_position.0, pers.trackball_position.1) * unit;
    let radius = 0.72 * unit;
    let fill = layer
        .map(|layer| to_egui_color(upstream.theme.layer_color(layer)))
        .unwrap_or(colors.base);

    painter.circle(
        center,
        radius,
        fill,
        egui::Stroke::new(0.03 * unit, colors.font.gamma_multiply(0.35)),
    );
    painter.text(
        center - egui::vec2(0.0, 0.16 * unit),
        egui::Align2::CENTER_CENTER,
        trackball_icon(mode),
        egui::FontId::proportional(0.5 * unit),
        colors.font,
    );
    painter.text(
        center + egui::vec2(0.0, 0.36 * unit),
        egui::Align2::CENTER_CENTER,
        mode.to_string(),
        egui::FontId::proportional(0.2 * unit),
        colors.font,
    );
}

fn paint_chips(
    painter: &egui::Painter,
    origin: egui::Pos2,
    unit: f32,
    overlay_width: f32,
    chips: &[Chip],
) {
    let chip_size = egui::vec2(2.3 * unit, 0.46 * unit);
    let gap = 0.1 * unit;
    let left = origin.x + (overlay_width - chip_size.x) / 2.0;
    for (index, chip) in chips.iter().enumerate() {
        let top = origin.y + 0.25 * unit + index as f32 * (chip_size.y + gap);
        let rect = egui::Rect::from_min_size(egui::pos2(left, top), chip_size);
        painter.rect_filled(rect, 0.12 * unit, chip.fill);
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            &chip.text,
            egui::FontId::proportional(0.24 * unit),
            chip.font,
        );
    }
}

/// Paints all enabled indicators over the overlay occupying `overlay_rect`.
pub fn draw(
    ui: &egui::Ui,
    overlay_rect: egui::Rect,
    keyboard: &Keyboard,
    upstream: &Settings,
    unit: f32,
) {
    let runtime = super::runtime::runtime();
    let pers = runtime.settings();
    let colors = StatusColors::from_settings(upstream);
    let painter = ui.painter();

    if pers.show_trackball {
        paint_trackball(
            painter,
            overlay_rect.min,
            unit,
            keyboard.layer_state(),
            upstream,
            &pers,
            &colors,
        );
    }

    let mut chips: Vec<Chip> = Vec::new();
    if pers.show_ime {
        chips.push(ime_chip(
            runtime.ime_state(),
            runtime.korean_font_available(),
            &colors,
        ));
    }
    if pers.show_modifiers {
        chips.extend(modifier_chip(runtime.modifier_state(), &colors));
    }
    if pers.show_battery {
        chips.extend(battery_chip(
            battery::levels(),
            pers.battery_low_percent,
            &colors,
        ));
    }
    paint_chips(
        painter,
        overlay_rect.min,
        unit,
        overlay_rect.width(),
        &chips,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> PersSettings {
        let mut s = PersSettings::default(); // layer 1 = scroll
        s.set_trackball_mode(3, TrackballMode::Precision);
        s
    }

    #[test]
    fn ime_chip_text_follows_the_state_and_font() {
        let colors = StatusColors::from_settings(&Settings::default());
        assert_eq!(ime_chip(ImeState::Hangul, true, &colors).text, "한");
        assert_eq!(ime_chip(ImeState::Hangul, false, &colors).text, "KO");
        assert_eq!(ime_chip(ImeState::English, true, &colors).text, "A");
        assert_eq!(ime_chip(ImeState::Unknown, true, &colors).text, "IME ?");
    }

    #[test]
    fn modifier_chip_appears_only_while_something_is_on() {
        let colors = StatusColors::from_settings(&Settings::default());
        assert!(modifier_chip(ModifierState::default(), &colors).is_none());
        let chip = modifier_chip(ModifierState::new(true, false, true, false, false), &colors);
        assert_eq!(chip.unwrap().text, "Ctrl Alt");
    }

    #[test]
    fn battery_chip_is_hidden_without_values() {
        let colors = StatusColors::from_settings(&Settings::default());
        assert!(battery_chip(BatteryLevels::default(), 20, &colors).is_none());
    }

    #[test]
    fn battery_chip_shows_both_halves_and_warns_when_low() {
        let colors = StatusColors::from_settings(&Settings::default());
        let ok = battery_chip(
            BatteryLevels {
                central: Some(92),
                peripheral: Some(87),
            },
            20,
            &colors,
        )
        .unwrap();
        assert_eq!(ok.text, "L 87%   R 92%");
        assert_eq!(ok.fill, colors.base);

        let low = battery_chip(
            BatteryLevels {
                central: Some(92),
                peripheral: Some(20),
            },
            20,
            &colors,
        )
        .unwrap();
        assert_eq!(low.fill, colors.warning);

        let half = battery_chip(
            BatteryLevels {
                central: Some(64),
                peripheral: None,
            },
            20,
            &colors,
        )
        .unwrap();
        assert_eq!(half.text, "L --   R 64%");
    }

    #[test]
    fn base_layer_is_pointer() {
        assert_eq!(
            trackball_mode_for(0b0001, &settings()),
            (TrackballMode::Pointer, None)
        );
        assert_eq!(
            trackball_mode_for(0, &settings()),
            (TrackballMode::Pointer, None)
        );
    }

    #[test]
    fn scroll_layer_gives_scroll() {
        assert_eq!(
            trackball_mode_for(0b0011, &settings()),
            (TrackballMode::Scroll, Some(1))
        );
    }

    #[test]
    fn mode_stays_while_a_plain_layer_is_on_top() {
        // Layer 2 has no mode of its own; the scroll layer underneath still applies.
        assert_eq!(
            trackball_mode_for(0b0111, &settings()),
            (TrackballMode::Scroll, Some(1))
        );
    }

    #[test]
    fn highest_layer_with_a_mode_wins() {
        assert_eq!(
            trackball_mode_for(0b1011, &settings()),
            (TrackballMode::Precision, Some(3))
        );
    }
}
