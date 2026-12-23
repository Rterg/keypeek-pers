//! Trackball speed of the keyboard, adjusted through the `keypeek-pers-trackball` firmware
//! module over Raw HID.
//!
//! Packet format (see the firmware repository, `modules/keypeek-pers-trackball/README.md`),
//! two-byte numbers are little-endian:
//!
//! - keyboard to PC: `[0xBB, 0x01, pointer cpi (2), scroll % (2), slow %, slow held, sensor cpi (2)]`
//! - PC to keyboard: `[0xBB, 0x00]` asks for the state,
//!   `[0xBB, 0x02, pointer cpi (2), scroll % (2), slow %]` sets the speeds
//!
//! Like the battery levels, the state lives in a process-wide slot. The HID device belongs to
//! its reader thread, so changes from the UI wait in an outbox that this thread empties.

use crate::protocols::RawHidTransport;
use keypeek_core::{CustomBinding, CustomParam, KeySpec, LayerActivation};
use std::ops::RangeInclusive;
use std::sync::{Arc, Mutex};

/// Chosen to stay clear of `0xBA` battery, `0xF1` key, `0xF2` Studio RPC and `0xFF` layers.
pub const MARKER: u8 = 0xBB;
const TYPE_REQUEST: u8 = 0x00;
const TYPE_STATE: u8 = 0x01;
const TYPE_SET: u8 = 0x02;

pub const POINTER_CPI_MIN: u16 = 100;
pub const SCROLL_PERCENT: RangeInclusive<u16> = 25..=400;
pub const SLOW_PERCENT: RangeInclusive<u8> = 10..=100;

/// Display name of the firmware's "tap: switch layer, hold: slow trackball" key.
pub const SLOW_LAYER_KEY: &str = "Layer / Slow Trackball";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Speeds {
    pub pointer_cpi: u16,
    pub scroll_percent: u16,
    /// Speed while slow mode is held, relative to the normal one.
    pub slow_percent: u8,
}

impl Default for Speeds {
    /// The firmware's defaults.
    fn default() -> Self {
        Self {
            pointer_cpi: 400,
            scroll_percent: 100,
            slow_percent: 50,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackballState {
    pub speeds: Speeds,
    /// Slow mode is being held.
    pub slow: bool,
    /// Resolution the sensor runs at, which is the highest pointer speed.
    pub sensor_cpi: u16,
}

/// Decodes a state packet. Returns `None` for anything else.
pub fn decode(packet: &[u8]) -> Option<TrackballState> {
    // Same convention as the upstream decoder: an unnumbered report may carry a leading 0.
    let packet = match packet {
        [0, rest @ ..] if rest.first() == Some(&MARKER) => rest,
        other => other,
    };
    let [MARKER, TYPE_STATE, p0, p1, s0, s1, slow_percent, slow, c0, c1, ..] = packet else {
        return None;
    };
    Some(TrackballState {
        speeds: Speeds {
            pointer_cpi: u16::from_le_bytes([*p0, *p1]),
            scroll_percent: u16::from_le_bytes([*s0, *s1]),
            slow_percent: *slow_percent,
        },
        slow: *slow != 0,
        sensor_cpi: u16::from_le_bytes([*c0, *c1]),
    })
}

pub fn request_packet() -> [u8; 2] {
    [MARKER, TYPE_REQUEST]
}

pub fn set_packet(speeds: Speeds) -> [u8; 7] {
    let [p0, p1] = speeds.pointer_cpi.to_le_bytes();
    let [s0, s1] = speeds.scroll_percent.to_le_bytes();
    [MARKER, TYPE_SET, p0, p1, s0, s1, speeds.slow_percent]
}

/// How the slow-mode layer key is drawn: like the plain "to layer" key it replaces.
pub fn legend_spec(binding: &CustomBinding) -> Option<KeySpec> {
    match (binding.name.as_deref(), binding.param1) {
        (Some(SLOW_LAYER_KEY), Some(CustomParam::Layer(layer))) => Some(KeySpec::Layer {
            layer,
            activation: LayerActivation::To,
        }),
        _ => None,
    }
}

/// What is known about the connected keyboard, and what still has to be sent to it.
#[derive(Default)]
struct Link {
    /// `None` until a keyboard with the trackball module has answered.
    state: Option<TrackballState>,
    outbox: Option<Speeds>,
}

impl Link {
    const fn new() -> Self {
        Self {
            state: None,
            outbox: None,
        }
    }

    /// Takes over a state from the keyboard; returns whether anything visible changed.
    fn receive(&mut self, mut state: TrackballState) -> bool {
        // The user has moved on since the keyboard sent this: keep the newer speeds.
        if let Some(waiting) = self.outbox {
            state.speeds = waiting;
        }
        let changed = self.state != Some(state);
        self.state = Some(state);
        changed
    }

    fn change_speeds(&mut self, speeds: Speeds) {
        if let Some(state) = &mut self.state {
            if state.speeds != speeds {
                state.speeds = speeds;
                self.outbox = Some(speeds);
            }
        }
    }

    /// The packet that is waiting to be sent, if any.
    fn take_packet(&mut self) -> Option<[u8; 7]> {
        self.outbox.take().map(set_packet)
    }
}

type Callback = Arc<dyn Fn() + Send + Sync>;

static LINK: Mutex<Link> = Mutex::new(Link::new());
static ON_CHANGE: Mutex<Option<Callback>> = Mutex::new(None);

/// The connected keyboard's trackball, or `None` if it has no trackball module.
pub fn state() -> Option<TrackballState> {
    LINK.lock().unwrap().state
}

/// Stores a state reported by the keyboard and notifies the UI if it changed.
pub fn set_state(state: TrackballState) {
    let changed = LINK.lock().unwrap().receive(state);
    if changed {
        notify();
    }
}

/// Changes the speeds. They reach the keyboard with the next [`flush`].
pub fn set_speeds(speeds: Speeds) {
    LINK.lock().unwrap().change_speeds(speeds);
}

/// Registers the callback run when the state changes (the UI repaint request).
pub fn set_on_change(callback: Callback) {
    *ON_CHANGE.lock().unwrap() = Some(callback);
}

fn notify() {
    let callback = ON_CHANGE.lock().unwrap().clone();
    if let Some(notify) = callback {
        notify();
    }
}

/// Handles a raw packet if it is a trackball packet. Returns whether it was one.
pub fn intercept(packet: &[u8]) -> bool {
    match decode(packet) {
        Some(state) => {
            set_state(state);
            true
        }
        None => false,
    }
}

/// Forgets the previous device.
pub fn reset() {
    *LINK.lock().unwrap() = Link::new();
    notify();
}

/// Forgets the previous device and asks the newly opened one for its state. Keyboards
/// without the module ignore the request.
pub fn request_state(transport: &mut dyn RawHidTransport) {
    reset();
    if let Err(e) = transport.write_output_report(&request_packet()) {
        log::warn!("KeyPeek-Pers: trackball state request failed: {e}");
    }
}

/// Sends the latest speeds if they changed. Called by the HID reader thread between reads,
/// so a dragged slider sends only its newest value.
pub fn flush(transport: &mut dyn RawHidTransport) {
    let waiting = LINK.lock().unwrap().take_packet();
    if let Some(packet) = waiting {
        if let Err(e) = transport.write_output_report(&packet) {
            log::warn!("KeyPeek-Pers: setting the trackball speed failed: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keypeek_core::CustomKind;

    const STATE: TrackballState = TrackballState {
        speeds: Speeds {
            pointer_cpi: 1250,
            scroll_percent: 300,
            slow_percent: 40,
        },
        slow: true,
        sensor_cpi: 3200,
    };

    fn state_packet() -> Vec<u8> {
        let mut report = vec![0u8; 32];
        report[..10].copy_from_slice(&[0xBB, 0x01, 0xE2, 0x04, 0x2C, 0x01, 40, 1, 0x80, 0x0C]);
        report
    }

    #[test]
    fn decodes_the_state() {
        assert_eq!(decode(&state_packet()), Some(STATE));
        let mut with_report_id = vec![0u8];
        with_report_id.extend(state_packet());
        assert_eq!(decode(&with_report_id), Some(STATE));
    }

    #[test]
    fn other_packets_are_not_trackball_packets() {
        assert_eq!(decode(&[0xBA, 0x01, 92, 1, 87, 0, 0, 0, 0, 0]), None); // battery
        assert_eq!(decode(&[0xF1, 0, 5, 1, 0, 0, 0, 0, 0, 0]), None); // key event
        assert_eq!(decode(&[0xBB, 0x02, 0, 0, 0, 0, 0, 0, 0, 0]), None); // our own set packet
        assert_eq!(decode(&[0xBB, 0x01, 0xE2, 0x04]), None); // truncated
        assert_eq!(decode(&[]), None);
    }

    #[test]
    fn packets_to_the_keyboard_match_the_firmware() {
        assert_eq!(request_packet(), [0xBB, 0x00]);
        assert_eq!(
            set_packet(STATE.speeds),
            [0xBB, 0x02, 0xE2, 0x04, 0x2C, 0x01, 40]
        );
    }

    #[test]
    fn newer_speeds_survive_a_late_answer() {
        let mut link = Link::default();
        assert!(link.receive(STATE));
        assert!(!link.receive(STATE));

        let newer = Speeds {
            pointer_cpi: 800,
            ..STATE.speeds
        };
        link.change_speeds(newer);
        assert_eq!(link.outbox, Some(newer));
        link.receive(TrackballState {
            slow: false,
            ..STATE
        });
        let state = link.state.unwrap();
        assert_eq!(state.speeds, newer);
        assert!(!state.slow);
    }

    #[test]
    fn nothing_is_sent_without_a_trackball_or_a_change() {
        let mut link = Link::default();
        link.change_speeds(Speeds::default());
        assert_eq!(link.outbox, None);
        link.receive(STATE);
        link.change_speeds(STATE.speeds);
        assert_eq!(link.outbox, None);
    }

    // Not through the process-wide slot: the virtual keyboard's tests use it in parallel.
    #[test]
    fn only_the_newest_change_is_sent_and_only_once() {
        let mut link = Link::default();
        link.receive(STATE);
        for pointer_cpi in [500, 600, 700] {
            link.change_speeds(Speeds {
                pointer_cpi,
                ..STATE.speeds
            });
        }
        let newest = Speeds {
            pointer_cpi: 700,
            ..STATE.speeds
        };
        assert_eq!(link.take_packet(), Some(set_packet(newest)));
        assert_eq!(link.take_packet(), None);
    }

    #[test]
    fn opening_a_device_sends_the_request() {
        let mock = crate::protocols::MockHidTransport::new();
        let mut transport = mock.clone();
        request_state(&mut transport);
        assert_eq!(mock.written_packets(), vec![vec![0xBB, 0x00]]);
    }

    #[test]
    fn slow_layer_key_is_drawn_as_a_layer_key() {
        let mut binding = CustomBinding {
            kind: CustomKind::User,
            id: 32,
            name: Some(SLOW_LAYER_KEY.to_string()),
            param1: Some(CustomParam::Layer(1)),
            param2: None,
        };
        assert_eq!(
            legend_spec(&binding),
            Some(KeySpec::Layer {
                layer: 1,
                activation: LayerActivation::To
            })
        );
        binding.name = Some("To1_macro".to_string());
        assert_eq!(legend_spec(&binding), None);
    }
}
