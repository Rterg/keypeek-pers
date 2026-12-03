//! Decides whether the overlay is on screen, adding the always-on mode and the
//! show/hide toggle on top of upstream's popup timing.

use super::runtime::{runtime, PersRuntime};
use super::settings::DisplayMode;
use crate::overlay_window::KeyPeekAppCore;

/// Inputs of the decision, separated from where they come from so it can be tested.
#[derive(Clone, Copy, Debug)]
pub struct VisibilityInputs {
    pub connected: bool,
    /// Settings or the keymap editor is open; the overlay doubles as their preview.
    pub window_open: bool,
    /// The user hid the overlay with the toggle hotkey.
    pub hidden_by_user: bool,
    pub mode: DisplayMode,
    /// Upstream's layer-change popup timing says "visible".
    pub popup_visible: bool,
}

pub fn decide(inputs: VisibilityInputs) -> bool {
    if !inputs.connected {
        return false;
    }
    if inputs.window_open {
        return true;
    }
    if inputs.hidden_by_user {
        return false;
    }
    match inputs.mode {
        DisplayMode::AlwaysOn => true,
        DisplayMode::Popup => inputs.popup_visible,
    }
}

pub fn overlay_visible_with(core: &KeyPeekAppCore, runtime: &PersRuntime) -> bool {
    decide(VisibilityInputs {
        connected: core.connection_mgr.is_connected(),
        window_open: core.is_any_window_open(),
        hidden_by_user: runtime.is_overlay_hidden(),
        mode: runtime.settings().display_mode,
        popup_visible: core.is_overlay_visible(),
    })
}

/// Whether the overlay should be drawn this frame.
pub fn overlay_visible(core: &KeyPeekAppCore) -> bool {
    overlay_visible_with(core, runtime())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> VisibilityInputs {
        VisibilityInputs {
            connected: true,
            window_open: false,
            hidden_by_user: false,
            mode: DisplayMode::AlwaysOn,
            popup_visible: false,
        }
    }

    #[test]
    fn always_on_shows_on_the_base_layer_without_any_event() {
        assert!(decide(inputs()));
    }

    #[test]
    fn nothing_is_shown_without_a_keyboard() {
        assert!(!decide(VisibilityInputs {
            connected: false,
            window_open: true,
            ..inputs()
        }));
    }

    #[test]
    fn toggle_hides_in_both_modes() {
        for mode in DisplayMode::ALL {
            assert!(!decide(VisibilityInputs {
                hidden_by_user: true,
                popup_visible: true,
                mode,
                ..inputs()
            }));
        }
    }

    #[test]
    fn open_settings_window_overrides_hidden() {
        assert!(decide(VisibilityInputs {
            hidden_by_user: true,
            window_open: true,
            ..inputs()
        }));
    }

    #[test]
    fn popup_mode_follows_upstream_timing() {
        let popup = VisibilityInputs {
            mode: DisplayMode::Popup,
            ..inputs()
        };
        assert!(!decide(popup));
        assert!(decide(VisibilityInputs {
            popup_visible: true,
            ..popup
        }));
    }
}
