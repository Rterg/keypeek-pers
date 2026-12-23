//! Small "the app is running" notice shown where the overlay will appear.
//!
//! Connecting over Bluetooth takes over ten seconds. Without this nothing is on screen
//! meanwhile, and the app looks as if it had not started.

use super::runtime::runtime;
use crate::key_paint::to_egui_color;
use crate::overlay_window::KeyPeekAppCore;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long to announce a keyboard that is not there (off, asleep). After that the
/// search goes on silently, so the notice does not sit on top of a game forever.
const SEARCH_NOTICE: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The keyboard was found and its keymap is being read.
    Connecting,
    /// The last used keyboard is not there yet.
    Searching,
}

/// Inputs of the decision, separated from where they come from so it can be tested.
#[derive(Clone, Copy, Debug)]
pub struct NoticeInputs {
    pub connecting: bool,
    pub waiting_for_keyboard: bool,
    pub window_open: bool,
    pub hidden_by_user: bool,
}

pub fn phase(inputs: NoticeInputs) -> Option<Phase> {
    if inputs.window_open || inputs.hidden_by_user {
        None
    } else if inputs.connecting {
        Some(Phase::Connecting)
    } else if inputs.waiting_for_keyboard {
        Some(Phase::Searching)
    } else {
        None
    }
}

pub fn text(phase: Phase, seconds: u64, korean_font: bool) -> String {
    match (phase, korean_font) {
        (Phase::Connecting, true) => format!("KeyPeek  키보드 연결 중… {seconds}초"),
        (Phase::Connecting, false) => format!("KeyPeek  Connecting… {seconds}s"),
        (Phase::Searching, true) => format!("KeyPeek  키보드 찾는 중… {seconds}초"),
        (Phase::Searching, false) => format!("KeyPeek  Looking for the keyboard… {seconds}s"),
    }
}

/// The phase being shown and when it began.
static CURRENT: Mutex<Option<(Phase, Instant)>> = Mutex::new(None);

/// Seconds spent in `phase` so far; starts over when the phase changes.
fn elapsed_in(current: &mut Option<(Phase, Instant)>, phase: Phase, now: Instant) -> Duration {
    match current {
        Some((shown, since)) if *shown == phase => now.duration_since(*since),
        _ => {
            *current = Some((phase, now));
            Duration::ZERO
        }
    }
}

/// Draws the notice if there is something to wait for. Call once per frame.
pub fn draw(ctx: &egui::Context, core: &KeyPeekAppCore, anchor: (egui::Align2, egui::Vec2)) {
    let runtime = runtime();
    let settings = runtime.settings();
    let manager = &core.connection_mgr;
    let phase = phase(NoticeInputs {
        connecting: manager.is_connecting() || manager.is_scanning(),
        waiting_for_keyboard: manager.is_disconnected()
            && settings.autoconnect
            && settings.last_device.is_some(),
        window_open: core.is_any_window_open(),
        hidden_by_user: runtime.is_overlay_hidden(),
    });
    let mut current = CURRENT.lock().unwrap();
    let Some(phase) = phase else {
        *current = None;
        return;
    };
    let elapsed = elapsed_in(&mut current, phase, Instant::now());
    if phase == Phase::Searching && elapsed >= SEARCH_NOTICE {
        return;
    }

    let theme = &core.settings.active.theme;
    let area = egui::Area::new(egui::Id::new("pers_notice")).interactable(false);
    let area = match settings.custom_position {
        Some((x, y)) => area.fixed_pos(egui::pos2(x, y)),
        None => area.anchor(anchor.0, anchor.1),
    };
    area.show(ctx, |ui| {
        egui::Frame::NONE
            .fill(to_egui_color(theme.layer_color(0)))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::symmetric(18, 12))
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(text(
                            phase,
                            elapsed.as_secs(),
                            runtime.korean_font_available(),
                        ))
                        .size(20.0)
                        .color(to_egui_color(theme.font_color)),
                    )
                    .extend(),
                );
            });
    });
    // Only the seconds change; one redraw per second is enough.
    ctx.request_repaint_after(Duration::from_secs(1));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> NoticeInputs {
        NoticeInputs {
            connecting: false,
            waiting_for_keyboard: false,
            window_open: false,
            hidden_by_user: false,
        }
    }

    #[test]
    fn announces_connecting_and_searching() {
        assert_eq!(phase(inputs()), None);
        let connecting = NoticeInputs {
            connecting: true,
            ..inputs()
        };
        assert_eq!(phase(connecting), Some(Phase::Connecting));
        let waiting = NoticeInputs {
            waiting_for_keyboard: true,
            ..inputs()
        };
        assert_eq!(phase(waiting), Some(Phase::Searching));
    }

    #[test]
    fn stays_away_when_hidden_or_a_window_is_open() {
        for (window_open, hidden_by_user) in [(true, false), (false, true)] {
            assert_eq!(
                phase(NoticeInputs {
                    connecting: true,
                    waiting_for_keyboard: true,
                    window_open,
                    hidden_by_user,
                }),
                None
            );
        }
    }

    #[test]
    fn seconds_restart_when_the_phase_changes() {
        let start = Instant::now();
        let mut current = None;
        elapsed_in(&mut current, Phase::Searching, start);
        let later = start + Duration::from_secs(7);
        assert_eq!(
            elapsed_in(&mut current, Phase::Searching, later),
            Duration::from_secs(7)
        );
        assert_eq!(
            elapsed_in(&mut current, Phase::Connecting, later),
            Duration::ZERO
        );
    }
}
