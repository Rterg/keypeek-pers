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
        if let Some((x, y)) = runtime().follow_position() {
            return self.current_pos(egui::pos2(x, y)).movable(false);
        }
        match runtime().settings().custom_position {
            // `default_pos` seeds the position once; afterwards egui tracks drags itself.
            Some((x, y)) => self.default_pos(egui::pos2(x, y)).movable(editing),
            None => self.anchor(anchor.0, anchor.1),
        }
    }
}

/// Frames that still track the pointer after the key is released. A short tap needs them:
/// the overlay may have been hidden or on another monitor, so its size settles late.
const SETTLE_FRAMES: u8 = 6;

/// Progress of moving the overlay to the mouse pointer.
#[derive(Debug, Default)]
pub struct Follow {
    held: bool,
    frames_left: u8,
    position: Option<(f32, f32)>,
}

impl Follow {
    pub fn begin(&mut self) {
        self.held = true;
        self.frames_left = SETTLE_FRAMES;
    }

    pub fn release(&mut self) {
        self.held = false;
    }

    pub fn is_active(&self) -> bool {
        self.held || self.frames_left > 0
    }

    pub fn position(&self) -> Option<(f32, f32)> {
        self.position.filter(|_| self.is_active())
    }

    /// Records this frame's position; returns whether it was the last one.
    pub fn advance(&mut self, position: (f32, f32)) -> bool {
        self.position = Some(position);
        if self.held || self.frames_left == 0 {
            return false;
        }
        self.frames_left -= 1;
        self.frames_left == 0
    }
}

/// Top-left corner that centers the overlay on the pointer without leaving the screen.
pub fn centered_on_pointer(
    pointer: (f32, f32),
    overlay: (f32, f32),
    screen: (f32, f32),
) -> (f32, f32) {
    let axis = |pointer: f32, overlay: f32, screen: f32| {
        (pointer - overlay / 2.0).clamp(0.0, (screen - overlay).max(0.0))
    };
    (
        axis(pointer.0, overlay.0, screen.0),
        axis(pointer.1, overlay.1, screen.1),
    )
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
    runtime.set_overlay_size((overlay_rect.width(), overlay_rect.height()));
    if runtime.is_following() {
        return;
    }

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
    fn overlay_is_centered_on_the_pointer_and_stays_on_screen() {
        let place = |x, y| centered_on_pointer((x, y), (400.0, 200.0), (1920.0, 1080.0));
        assert_eq!(place(960.0, 540.0), (760.0, 440.0));
        assert_eq!(place(0.0, 0.0), (0.0, 0.0));
        assert_eq!(place(1920.0, 1080.0), (1520.0, 880.0));
        // Larger than the screen: keep the top-left corner visible.
        assert_eq!(
            centered_on_pointer((50.0, 50.0), (400.0, 200.0), (300.0, 100.0)),
            (0.0, 0.0)
        );
    }

    #[test]
    fn a_tap_still_tracks_the_pointer_for_a_few_frames() {
        let mut follow = Follow::default();
        assert!(!follow.is_active());
        follow.begin();
        follow.release();
        let frames = (1..=20).find(|x| follow.advance((*x as f32, 0.0))).unwrap();
        assert_eq!(frames, SETTLE_FRAMES as i32);
        assert_eq!(follow.position(), None);
    }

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
