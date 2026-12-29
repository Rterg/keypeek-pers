//! The indicators in the gap between the two halves: input language, battery and
//! modifier keys.
//!
//! State is shown by position and shape, never by hue or a bright fill, so the overlay
//! stays quiet on top of a game and matches the keys: whatever is on gets a key-colored
//! plate with a thin outline, and a low battery is hatched. Everything is
//! symmetric around the middle of the gap.
//!
//! Positions are in key units; `gap_top` is the top of the overlay, in the middle of the gap.

use super::ime::ImeState;
use super::modifiers::ModifierState;
use keypeek_protocol::pers::battery::BatteryLevels;

/// Center of the first row, level with the first key row.
const TOP_ROW: f32 = 0.6;
/// Distance between the rows, leaving about the same gap as between keys.
const ROW_PITCH: f32 = 0.66;
const ROW_HEIGHT: f32 = 0.56;
/// Width shared by the language switch and the modifiers.
const COLUMN_WIDTH: f32 = 1.6;
/// Text size of the key legends. The same whether something is on or off.
const LABEL_SIZE: f32 = 0.25;
/// Distance of the battery symbols from the middle, towards the half they belong to.
const BATTERY_OFFSET: f32 = 1.28;

/// Neutral shades derived from the theme's base layer and font.
#[derive(Clone, Copy)]
pub struct Palette {
    /// Faint backing that keeps idle text readable on any background.
    backing: egui::Color32,
    plate: egui::Color32,
    font: egui::Color32,
    dim: egui::Color32,
    /// Outline of whatever is on.
    line: egui::Color32,
}

impl Palette {
    pub fn new(base: egui::Color32, font: egui::Color32) -> Self {
        Self {
            backing: base.gamma_multiply(0.6),
            plate: base,
            font,
            dim: font.gamma_multiply(0.7),
            line: base.lerp_to_gamma(egui::Color32::WHITE, 0.8),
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

fn is_low(level: u8, low_percent: u8) -> bool {
    level <= low_percent
}

impl Indicators<'_> {
    /// A rectangle centered at `x`, `y`, measured from the top middle of the gap.
    fn rect(&self, x: f32, y: f32, width: f32, height: f32) -> egui::Rect {
        egui::Rect::from_center_size(
            self.gap_top + egui::vec2(x, y) * self.unit,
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

    fn fill(&self, rect: egui::Rect, radius: f32, color: egui::Color32) {
        self.painter.rect_filled(rect, radius * self.unit, color);
    }

    fn outline(&self, rect: egui::Rect, radius: f32, color: egui::Color32) {
        self.painter.rect_stroke(
            rect,
            radius * self.unit,
            egui::Stroke::new(0.03 * self.unit, color),
            egui::StrokeKind::Inside,
        );
    }

    /// How everything that is on looks: like a key, with an outline.
    fn active_plate(&self, rect: egui::Rect, radius: f32) {
        self.fill(rect, radius, self.palette.plate);
        self.outline(rect, radius, self.palette.line);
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
        let track = self.rect(0.0, TOP_ROW, COLUMN_WIDTH, ROW_HEIGHT);
        self.fill(track, 0.1, palette.backing);
        let side = ime_side(state);
        if side.is_none() {
            self.dashed_outline(track, palette.dim);
            self.text(track.center(), "?", LABEL_SIZE, palette.font);
        }
        let half = COLUMN_WIDTH / 2.0;
        let labels = ["A", if korean_font { "한" } else { "KO" }];
        for (index, label) in labels.into_iter().enumerate() {
            let slot = self.rect((index as f32 - 0.5) * half, TOP_ROW, half, ROW_HEIGHT);
            let color = if side == Some(index) {
                self.active_plate(slot, 0.1);
                palette.font
            } else {
                palette.dim
            };
            self.text(slot.center(), label, LABEL_SIZE, color);
        }
    }

    /// The modifiers below the language switch. Each keeps its place whether it is on or not.
    pub fn modifiers(&self, state: ModifierState) {
        let palette = self.palette;
        for (row, (name, on)) in state.cells().into_iter().enumerate() {
            let y = TOP_ROW + ROW_PITCH * (row + 1) as f32;
            let plate = self.rect(0.0, y, COLUMN_WIDTH, ROW_HEIGHT);
            let color = if on {
                self.active_plate(plate, 0.1);
                palette.font
            } else {
                self.fill(plate, 0.1, palette.backing);
                palette.dim
            };
            self.text(plate.center(), name, LABEL_SIZE, color);
        }
    }

    /// A battery symbol next to each half. Hidden when no level is known.
    pub fn battery(&self, levels: BatteryLevels, low_percent: u8) {
        if levels.is_empty() {
            return;
        }
        self.battery_symbol(-1.0, levels.peripheral, low_percent);
        self.battery_symbol(1.0, levels.central, low_percent);
    }

    /// `side` is -1 for the left half and 1 for the right one. The two symbols mirror each
    /// other: the tip points outwards and the charge fills from the inner end.
    fn battery_symbol(&self, side: f32, level: Option<u8>, low_percent: u8) {
        const WIDTH: f32 = 0.66;
        const HEIGHT: f32 = 0.32;
        const BORDER: f32 = 0.065;
        let palette = self.palette;
        let x = side * BATTERY_OFFSET;
        let y = TOP_ROW - 0.12;
        let body = self.rect(x, y, WIDTH, HEIGHT);
        let label = self.rect(x, TOP_ROW + 0.2, WIDTH + 0.06, 0.26);

        self.fill(body, 0.08, palette.plate);
        let Some(level) = level else {
            self.dashed_outline(body, palette.dim);
            self.fill(label, 0.06, palette.plate);
            self.text(label.center(), "--", 0.2, palette.dim);
            return;
        };

        let low = is_low(level, low_percent);
        let line = if low { palette.line } else { palette.dim };
        self.outline(body, 0.08, line);
        let tip = self.rect(x + side * (WIDTH / 2.0 + 0.045), y, 0.05, 0.14);
        self.fill(tip, 0.02, line);
        if low {
            // The whole symbol is striped: the few percent left would be too small to see.
            self.hatching(body.shrink(BORDER * self.unit), palette.line);
            self.active_plate(label, 0.06);
            self.text(label.center(), &format!("! {level}%"), 0.2, palette.font);
        } else {
            let full = WIDTH - 2.0 * BORDER;
            let width = full * f32::from(level.min(100)) / 100.0;
            let charge = self.rect(
                x - side * (full - width) / 2.0,
                y,
                width,
                HEIGHT - 2.0 * BORDER,
            );
            self.fill(charge, 0.03, palette.font.gamma_multiply(0.8));
            self.fill(label, 0.06, palette.plate);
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
    fn each_half_is_low_on_its_own() {
        assert!(is_low(20, 20));
        assert!(!is_low(21, 20));
    }

    #[test]
    fn a_grey_theme_stays_grey() {
        let base = egui::Color32::from_rgba_premultiplied(83, 83, 83, 239);
        let p = Palette::new(base, egui::Color32::WHITE);
        for c in [p.backing, p.plate, p.font, p.dim, p.line] {
            assert!(c.r() == c.g() && c.g() == c.b(), "{c:?}");
        }
    }
}
