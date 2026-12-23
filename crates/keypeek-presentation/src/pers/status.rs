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
use keypeek_protocol::pers::trackball;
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

/// Mode and label to show, given whether the slow-mode key is held.
fn displayed_mode(mode: TrackballMode, slow: bool) -> (TrackballMode, String) {
    match (mode, slow) {
        (TrackballMode::Pointer, true) => (
            TrackballMode::Precision,
            TrackballMode::Precision.to_string(),
        ),
        (TrackballMode::Scroll, true) => (mode, "Slow scroll".to_string()),
        _ => (mode, mode.to_string()),
    }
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

/// One chip per modifier key, always all of them: lit while on, dimmed otherwise.
pub fn modifier_chips(state: ModifierState, colors: &StatusColors) -> Vec<Chip> {
    state
        .cells()
        .into_iter()
        .map(|(name, on)| Chip {
            text: name.to_string(),
            fill: if on {
                colors.accent
            } else {
                colors.base.gamma_multiply(0.6)
            },
            font: if on {
                colors.font
            } else {
                colors.font.gamma_multiply(0.45)
            },
        })
        .collect()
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
    let slow = trackball::state().is_some_and(|state| state.slow);
    let (mode, label) = displayed_mode(mode, slow);
    let center = origin + egui::vec2(pers.trackball_position.0, pers.trackball_position.1) * unit;
    let radius = 0.72 * unit;
    let fill = match layer {
        _ if slow => colors.accent,
        Some(layer) => to_egui_color(upstream.theme.layer_color(layer)),
        None => colors.base,
    };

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
        label,
        egui::FontId::proportional(0.2 * unit),
        colors.font,
    );
}

/// Paints one row per entry; the chips of a row share its width equally.
fn paint_chips(
    painter: &egui::Painter,
    origin: egui::Pos2,
    unit: f32,
    overlay_width: f32,
    rows: &[Vec<Chip>],
) {
    let height = 0.46 * unit;
    let gap = 0.1 * unit;
    for (index, row) in rows.iter().enumerate() {
        // A row of several chips uses more of the 3.5-unit gap between the halves.
        let (row_width, spacing, font_size) = if row.len() > 1 {
            (3.3 * unit, 0.06 * unit, 0.2 * unit)
        } else {
            (2.3 * unit, 0.0, 0.24 * unit)
        };
        let count = row.len().max(1) as f32;
        let width = (row_width - spacing * (count - 1.0)) / count;
        let left = origin.x + (overlay_width - row_width) / 2.0;
        let top = origin.y + 0.25 * unit + index as f32 * (height + gap);
        for (column, chip) in row.iter().enumerate() {
            let rect = egui::Rect::from_min_size(
                egui::pos2(left + column as f32 * (width + spacing), top),
                egui::vec2(width, height),
            );
            painter.rect_filled(rect, 0.12 * unit, chip.fill);
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                &chip.text,
                egui::FontId::proportional(font_size),
                chip.font,
            );
        }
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

    let mut rows: Vec<Vec<Chip>> = Vec::new();
    if pers.show_ime {
        rows.push(vec![ime_chip(
            runtime.ime_state(),
            runtime.korean_font_available(),
            &colors,
        )]);
    }
    if pers.show_modifiers {
        rows.push(modifier_chips(runtime.modifier_state(), &colors));
    }
    if pers.show_battery {
        rows.extend(
            battery_chip(battery::levels(), pers.battery_low_percent, &colors)
                .map(|chip| vec![chip]),
        );
    }
    paint_chips(painter, overlay_rect.min, unit, overlay_rect.width(), &rows);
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
    fn modifier_chips_are_always_there_and_light_up() {
        let colors = StatusColors::from_settings(&Settings::default());
        let idle = modifier_chips(ModifierState::default(), &colors);
        let held = modifier_chips(
            ModifierState::new(true, false, false, false, false),
            &colors,
        );
        assert_eq!(idle.len(), 5);
        assert_eq!(held.len(), 5);
        assert_eq!(held[0].text, "Ctrl");
        assert_eq!(held[0].fill, colors.accent);
        assert_ne!(idle[0].fill, colors.accent);
        assert_eq!(held[1].fill, idle[1].fill);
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
    fn slow_key_changes_the_label() {
        assert_eq!(
            displayed_mode(TrackballMode::Pointer, false),
            (TrackballMode::Pointer, TrackballMode::Pointer.to_string())
        );
        assert_eq!(
            displayed_mode(TrackballMode::Pointer, true).0,
            TrackballMode::Precision
        );
        assert_eq!(
            displayed_mode(TrackballMode::Scroll, true),
            (TrackballMode::Scroll, "Slow scroll".to_string())
        );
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
