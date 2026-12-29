//! Status indicators painted on top of the keyboard overlay: the trackball mode at
//! the trackball's place, and the [`indicators`](super::indicators) (IME, battery,
//! modifiers) in the gap between the two halves.
//!
//! Everything is painted at positions given in key units relative to the overlay's
//! top-left corner, so it scales with the "Key unit size" setting and takes no layout
//! space of its own.

use super::indicators::{Indicators, Palette};
use super::settings::{PersSettings, TrackballMode};
use crate::key_paint::to_egui_color;
use crate::settings::Settings;
use keypeek_protocol::pers::battery;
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

/// Colors of the trackball indicator, derived from the upstream theme.
pub struct StatusColors {
    pub base: egui::Color32,
    pub font: egui::Color32,
    /// Highlight for slow mode.
    pub accent: egui::Color32,
}

impl StatusColors {
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            base: to_egui_color(settings.theme.layer_color(0)),
            font: to_egui_color(settings.theme.font_color),
            accent: egui::Color32::from_rgba_unmultiplied(70, 110, 190, 239),
        }
    }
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

    let indicators = Indicators {
        painter,
        gap_top: overlay_rect.center_top(),
        unit,
        palette: Palette::new(colors.base, colors.font),
    };
    if pers.show_ime {
        indicators.ime(runtime.ime_state(), runtime.korean_font_available());
    }
    if pers.show_modifiers {
        indicators.modifiers(runtime.modifier_state());
    }
    if pers.show_battery {
        indicators.battery(battery::levels(), pers.battery_low_percent);
    }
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
