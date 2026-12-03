//! Where and how strongly the overlay is drawn: custom dragged position and opacity.
//!
//! Upstream anchors the overlay to a screen corner. With a custom position the overlay
//! becomes a movable egui window instead: it can be dragged while the settings window
//! is open (the only time the overlay accepts the mouse), and the spot is saved.

use super::runtime::runtime;

/// Positions closer than this are the same spot; avoids rewriting the settings file
/// for sub-pixel jitter.
const SAME_SPOT: f32 = 0.5;

pub trait PersPlace {
    /// Applies the custom position if one is set, otherwise upstream's anchor.
    fn pers_place(self, anchor: (egui::Align2, egui::Vec2), editing: bool) -> Self;
}

impl PersPlace for egui::Window<'_> {
    fn pers_place(self, anchor: (egui::Align2, egui::Vec2), editing: bool) -> Self {
        match runtime().settings().custom_position {
            // `default_pos` seeds the position once; afterwards egui tracks drags itself.
            Some((x, y)) => self.default_pos(egui::pos2(x, y)).movable(editing),
            None => self.anchor(anchor.0, anchor.1),
        }
    }
}

/// Call before the overlay content is drawn.
pub fn before_keys(ui: &mut egui::Ui) {
    ui.set_opacity(runtime().settings().opacity);
}

/// Whether a drag ended on a new spot that should be saved.
pub fn should_save_position(
    saved: Option<(f32, f32)>,
    current: (f32, f32),
    editing: bool,
    pointer_down: bool,
) -> bool {
    let Some(saved) = saved else {
        return false;
    };
    editing
        && !pointer_down
        && ((saved.0 - current.0).abs() > SAME_SPOT || (saved.1 - current.1).abs() > SAME_SPOT)
}

/// Call after the overlay content is drawn, with the rectangle the keys occupy.
pub fn after_keys(ui: &egui::Ui, overlay_rect: egui::Rect, editing: bool) {
    let runtime = runtime();
    let current = (overlay_rect.min.x, overlay_rect.min.y);
    runtime.set_overlay_position(current);

    let pointer_down = ui.ctx().input(|input| input.pointer.any_down());
    if should_save_position(
        runtime.settings().custom_position,
        current,
        editing,
        pointer_down,
    ) {
        runtime.update_settings(|settings| settings.custom_position = Some(current));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchored_overlay_never_saves_a_position() {
        assert!(!should_save_position(None, (10.0, 10.0), true, false));
    }

    #[test]
    fn position_is_saved_when_a_drag_ends_elsewhere() {
        let saved = Some((100.0, 100.0));
        assert!(should_save_position(saved, (140.0, 100.0), true, false));
        // Still dragging: wait for the release.
        assert!(!should_save_position(saved, (140.0, 100.0), true, true));
        // Settings closed: the overlay cannot be dragged, so nothing to save.
        assert!(!should_save_position(saved, (140.0, 100.0), false, false));
        // Same spot.
        assert!(!should_save_position(saved, (100.2, 99.9), true, false));
    }
}
