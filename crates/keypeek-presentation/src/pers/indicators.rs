//! The indicators in the gap between the two halves: input language, battery and
//! modifier keys.
//!
//! State is shown by position and shape, never by hue, so the overlay stays quiet on top
//! of a game: a held modifier slides sideways and turns into a light plate, the language
//! plate sits on the left or the right, a low battery is hatched.
//!
//! Positions are in key units; `gap_top` is the top of the overlay, in the middle of the gap.

use super::ime::ImeState;
use super::modifiers::ModifierState;
use keypeek_protocol::pers::battery::BatteryLevels;

/// Height of the first key row's center. The rows below follow the keyboard's rows.
const TOP_ROW: f32 = 0.6;
/// Width shared by the language switch and the modifier column.
const COLUMN_WIDTH: f32 = 1.3;
/// How far a modifier slides to the right while it is on.
const SLIDE: f32 = 0.3;
/// Distance of the battery symbols from the middle, towards the half they belong to.
const BATTERY_OFFSET: f32 = 1.2;

/// Neutral shades derived from the theme's base layer and font.
#[derive(Clone, Copy)]
pub struct Palette {
    /// Faint backing that keeps idle text readable on any background.
    backing: egui::Color32,
    plate: egui::Color32,
    font: egui::Color32,
    dim: egui::Color32,
    /// Light plate and dark text, like the strips of a pressed key.
    lit: egui::Color32,
    lit_font: egui::Color32,
}

impl Palette {
    pub fn new(base: egui::Color32, font: egui::Color32) -> Self {
        Self {
            backing: base.gamma_multiply(0.6),
            plate: base,
            font,
            dim: font.gamma_multiply(0.7),
            lit: base.lerp_to_gamma(egui::Color32::WHITE, 0.8),
            lit_font: base.lerp_to_gamma(egui::Color32::BLACK, 0.8),
        }
    }
}

/// Paints with sizes given in key units.
pub struct Indicators<'a> {
    pub painter: &'a egui::Painter,
    pub gap_top: egui::Pos2,
    pub unit: f32,
    pub palette: Palette,
}

/// Side of the switch the language plate sits on; `None` when the state is unknown.
fn ime_side(state: ImeState) -> Option<usize> {
    match state {
        ImeState::English => Some(0),
        ImeState::Hangul => Some(1),
        ImeState::Unknown => None,
    }
}

/// Left edge of a modifier plate, relative to the middle of the gap.
fn modifier_left(on: bool) -> f32 {
    -COLUMN_WIDTH / 2.0 + if on { SLIDE } else { 0.0 }
}

fn is_low(level: u8, low_percent: u8) -> bool {
    level <= low_percent
}

impl Indicators<'_> {
    fn rect(&self, left: f32, center_y: f32, width: f32, height: f32) -> egui::Rect {
        egui::Rect::from_min_size(
            self.gap_top + egui::vec2(left, center_y - height / 2.0) * self.unit,
            egui::vec2(width, height) * self.unit,
        )
    }

    fn text(&self, center: egui::Pos2, text: &str, size: f32, color: egui::Color32) {
        self.painter.text(
            center,
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(size * self.unit),
            color,
        );
    }

    /// A light plate. The dark edge keeps its shape visible on a bright background.
    fn lit_plate(&self, rect: egui::Rect, radius: f32) {
        self.painter.rect(
            rect,
            radius * self.unit,
            self.palette.lit,
            egui::Stroke::new(0.03 * self.unit, self.palette.lit_font),
            egui::StrokeKind::Outside,
        );
    }

    fn outline(&self, rect: egui::Rect, radius: f32, color: egui::Color32) {
        self.painter.rect_stroke(
            rect,
            radius * self.unit,
            egui::Stroke::new(0.03 * self.unit, color),
            egui::StrokeKind::Inside,
        );
    }

    fn dashed_outline(&self, rect: egui::Rect, color: egui::Color32) {
        let rect = rect.shrink(0.015 * self.unit);
        let corners = [
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
            rect.left_top(),
        ];
        self.painter.extend(egui::Shape::dashed_line(
            &corners,
            egui::Stroke::new(0.025 * self.unit, color),
            0.09 * self.unit,
            0.06 * self.unit,
        ));
    }

    /// Diagonal stripes, like the keymap editor's warning pattern.
    fn hatching(&self, rect: egui::Rect, color: egui::Color32) {
        let painter = self.painter.with_clip_rect(rect);
        let stroke = egui::Stroke::new(0.035 * self.unit, color);
        let mut x = rect.left();
        while x < rect.right() + rect.height() {
            painter.line_segment(
                [
                    egui::pos2(x - rect.height(), rect.bottom()),
                    egui::pos2(x, rect.top()),
                ],
                stroke,
            );
            x += 0.1 * self.unit;
        }
    }

    /// A two-way switch: the plate is on "A" or on "한". Unknown: no plate, dashed outline.
    pub fn ime(&self, state: ImeState, korean_font: bool) {
        let palette = self.palette;
        let track = self.rect(-COLUMN_WIDTH / 2.0, TOP_ROW, COLUMN_WIDTH, 0.56);
        self.painter
            .rect_filled(track, 0.1 * self.unit, palette.backing);
        let side = ime_side(state);
        if side.is_none() {
            self.dashed_outline(track, palette.dim);
            self.text(track.center(), "?", 0.24, palette.font);
        }
        let labels = ["A", if korean_font { "한" } else { "KO" }];
        for (index, label) in labels.into_iter().enumerate() {
            let half = COLUMN_WIDTH / 2.0;
            let slot = self.rect((index as f32 - 1.0) * half, TOP_ROW, half, 0.56);
            let active = side == Some(index);
            if active {
                self.painter
                    .rect_filled(slot, 0.1 * self.unit, palette.plate);
                self.outline(slot, 0.1, palette.lit);
            }
            let (size, color) = if active {
                (0.32, palette.font)
            } else {
                (0.2, palette.dim)
            };
            self.text(slot.center(), label, size, color);
        }
    }

    /// One modifier per keyboard row, below the language switch.
    pub fn modifiers(&self, state: ModifierState) {
        let palette = self.palette;
        let width = COLUMN_WIDTH - SLIDE;
        for (row, (name, on)) in state.cells().into_iter().enumerate() {
            let y = TOP_ROW + 1.0 + row as f32;
            let plate = self.rect(modifier_left(on), y, width, 0.56);
            let (font, size) = if on {
                // Marks the place the plate has left.
                let bar = self.rect(modifier_left(false), y, 0.1, 0.56);
                self.lit_plate(bar, 0.05);
                self.lit_plate(plate, 0.1);
                (palette.lit_font, 0.3)
            } else {
                self.painter
                    .rect_filled(plate, 0.1 * self.unit, palette.backing);
                (palette.dim, 0.22)
            };
            self.text(plate.center(), name, size, font);
        }
    }

    /// A battery symbol next to each half. Hidden when no level is known.
    pub fn battery(&self, levels: BatteryLevels, low_percent: u8) {
        if levels.is_empty() {
            return;
        }
        self.battery_symbol(-BATTERY_OFFSET, levels.peripheral, low_percent);
        self.battery_symbol(BATTERY_OFFSET, levels.central, low_percent);
    }

    fn battery_symbol(&self, center_x: f32, level: Option<u8>, low_percent: u8) {
        const WIDTH: f32 = 0.66;
        const HEIGHT: f32 = 0.32;
        let palette = self.palette;
        let y = TOP_ROW - 0.12;
        let left = center_x - WIDTH / 2.0;
        let body = self.rect(left, y, WIDTH, HEIGHT);
        let label = self.rect(left - 0.03, TOP_ROW + 0.2, WIDTH + 0.06, 0.26);

        self.painter
            .rect_filled(body, 0.08 * self.unit, palette.plate);
        let Some(level) = level else {
            self.dashed_outline(body, palette.dim);
            self.painter
                .rect_filled(label, 0.06 * self.unit, palette.plate);
            self.text(label.center(), "--", 0.2, palette.dim);
            return;
        };

        let low = is_low(level, low_percent);
        let line = if low { palette.lit } else { palette.dim };
        self.outline(body, 0.08, line);
        self.painter.rect_filled(
            self.rect(left + WIDTH + 0.02, y, 0.05, 0.14),
            0.02 * self.unit,
            line,
        );
        let inner = body.shrink(0.065 * self.unit);
        if low {
            // The whole symbol is striped: the few percent left would be too small to see.
            self.hatching(inner, palette.lit);
            self.lit_plate(label, 0.06);
            self.text(
                label.center(),
                &format!("! {level}%"),
                0.21,
                palette.lit_font,
            );
        } else {
            let mut fill = inner;
            fill.set_width(inner.width() * f32::from(level.min(100)) / 100.0);
            self.painter
                .rect_filled(fill, 0.03 * self.unit, palette.font.gamma_multiply(0.8));
            self.painter
                .rect_filled(label, 0.06 * self.unit, palette.plate);
            self.text(label.center(), &format!("{level}%"), 0.2, palette.font);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_plate_changes_sides() {
        assert_eq!(ime_side(ImeState::English), Some(0));
        assert_eq!(ime_side(ImeState::Hangul), Some(1));
        assert_eq!(ime_side(ImeState::Unknown), None);
    }

    #[test]
    fn a_held_modifier_moves_but_stays_in_the_column() {
        assert!(modifier_left(true) > modifier_left(false));
        let right = modifier_left(true) + COLUMN_WIDTH - SLIDE;
        assert!((right - COLUMN_WIDTH / 2.0).abs() < 1e-6);
    }

    #[test]
    fn each_half_is_low_on_its_own() {
        assert!(is_low(20, 20));
        assert!(!is_low(21, 20));
    }

    #[test]
    fn a_grey_theme_stays_grey() {
        let base = egui::Color32::from_rgba_premultiplied(83, 83, 83, 239);
        let p = Palette::new(base, egui::Color32::WHITE);
        for c in [p.backing, p.plate, p.font, p.dim, p.lit, p.lit_font] {
            assert!(c.r() == c.g() && c.g() == c.b(), "{c:?}");
        }
    }
}
