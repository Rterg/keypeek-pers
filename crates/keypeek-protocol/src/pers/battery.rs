//! Battery levels of both keyboard halves, sent by the `keypeek-pers-battery`
//! firmware module over Raw HID.
//!
//! Packet format (see the firmware repository, `modules/keypeek-pers-battery/README.md`):
//!
//! - keyboard to PC: `[0xBA, 0x01, central, N, peripheral 0, ...]`, levels in percent,
//!   `0xFF` = not known yet, peripheral `0` = not connected
//! - PC to keyboard: `[0xBA, 0x00]` asks for the current levels
//!
//! Levels are kept in a process-wide slot instead of travelling as a `DeviceEvent`,
//! so upstream's event enum and its handlers stay untouched.

use crate::protocols::RawHidTransport;
use std::sync::{Arc, Mutex};

/// Chosen to stay clear of KeyPeek's markers: `0xF1` key, `0xF2` Studio RPC, `0xFF` layers.
pub const MARKER: u8 = 0xBA;
const TYPE_REQUEST: u8 = 0x00;
const TYPE_LEVELS: u8 = 0x01;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BatteryLevels {
    /// Central half (the right one on the Charybdis), in percent.
    pub central: Option<u8>,
    /// First peripheral (the left half), in percent.
    pub peripheral: Option<u8>,
}

impl BatteryLevels {
    pub fn is_empty(&self) -> bool {
        self.central.is_none() && self.peripheral.is_none()
    }

    /// The lowest known level.
    pub fn lowest(&self) -> Option<u8> {
        self.central.into_iter().chain(self.peripheral).min()
    }
}

/// 1..=100 is a level; 0 (no battery / half not connected) and anything else is "no value".
fn level(raw: u8) -> Option<u8> {
    (1..=100).contains(&raw).then_some(raw)
}

/// Decodes a levels packet. Returns `None` for anything else.
pub fn decode(packet: &[u8]) -> Option<BatteryLevels> {
    // Same convention as the upstream decoder: an unnumbered report may carry a leading 0.
    let packet = match packet {
        [0, rest @ ..] if rest.first() == Some(&MARKER) => rest,
        other => other,
    };
    let [MARKER, TYPE_LEVELS, central, count, peripherals @ ..] = packet else {
        return None;
    };
    let peripheral = (*count >= 1)
        .then(|| peripherals.first().copied())
        .flatten()
        .and_then(level);
    Some(BatteryLevels {
        central: level(*central),
        peripheral,
    })
}

/// The packet asking the keyboard for its current levels.
pub fn request_packet() -> [u8; 2] {
    [MARKER, TYPE_REQUEST]
}

type Callback = Arc<dyn Fn() + Send + Sync>;

static LEVELS: Mutex<BatteryLevels> = Mutex::new(BatteryLevels {
    central: None,
    peripheral: None,
});
static ON_CHANGE: Mutex<Option<Callback>> = Mutex::new(None);

/// The most recently reported levels.
pub fn levels() -> BatteryLevels {
    *LEVELS.lock().unwrap()
}

/// Stores new levels and notifies the UI when they differ from the previous ones.
pub fn set_levels(new_levels: BatteryLevels) {
    let changed = {
        let mut current = LEVELS.lock().unwrap();
        let changed = *current != new_levels;
        *current = new_levels;
        changed
    };
    if changed {
        let callback = ON_CHANGE.lock().unwrap().clone();
        if let Some(notify) = callback {
            notify();
        }
    }
}

/// Registers the callback run when levels change (the UI repaint request).
pub fn set_on_change(callback: Callback) {
    *ON_CHANGE.lock().unwrap() = Some(callback);
}

/// Handles a raw packet if it is a battery packet. Returns whether it was one.
pub fn intercept(packet: &[u8]) -> bool {
    match decode(packet) {
        Some(levels) => {
            set_levels(levels);
            true
        }
        None => false,
    }
}

/// Forgets the previous device's levels and asks the newly opened one for its own.
/// Keyboards without the battery module ignore the request, which leaves the indicator hidden.
pub fn request_levels(transport: &mut dyn RawHidTransport) {
    set_levels(BatteryLevels::default());
    if let Err(e) = transport.write_output_report(&request_packet()) {
        log::warn!("KeyPeek-Pers: battery level request failed: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(bytes: &[u8]) -> Vec<u8> {
        let mut report = vec![0u8; 32];
        report[..bytes.len()].copy_from_slice(bytes);
        report
    }

    #[test]
    fn decodes_both_halves() {
        assert_eq!(
            decode(&packet(&[0xBA, 0x01, 92, 1, 87])),
            Some(BatteryLevels {
                central: Some(92),
                peripheral: Some(87),
            })
        );
    }

    #[test]
    fn unknown_and_disconnected_levels_become_none() {
        assert_eq!(
            decode(&packet(&[0xBA, 0x01, 0xFF, 1, 0])),
            Some(BatteryLevels::default())
        );
        assert_eq!(
            decode(&packet(&[0xBA, 0x01, 50, 1, 0xFF])),
            Some(BatteryLevels {
                central: Some(50),
                peripheral: None,
            })
        );
        // Values above 100 are not percentages.
        assert_eq!(
            decode(&packet(&[0xBA, 0x01, 101, 1, 200]))
                .unwrap()
                .lowest(),
            None
        );
    }

    #[test]
    fn keyboard_without_peripherals_reports_only_the_central() {
        // Count 0: the byte after it is padding, not a level.
        assert_eq!(
            decode(&[0xBA, 0x01, 77, 0, 55]),
            Some(BatteryLevels {
                central: Some(77),
                peripheral: None,
            })
        );
    }

    #[test]
    fn leading_report_id_is_skipped() {
        let mut report = vec![0u8];
        report.extend(packet(&[0xBA, 0x01, 40, 1, 30]));
        assert_eq!(decode(&report).unwrap().lowest(), Some(30));
    }

    #[test]
    fn other_packets_are_not_battery_packets() {
        assert_eq!(decode(&packet(&[0xFF, 4, 1, 0, 0, 0])), None); // layer state
        assert_eq!(decode(&packet(&[0xF1, 0, 5, 1])), None); // key event
        assert_eq!(decode(&packet(&[0xBA, 0x00])), None); // our own request type
        assert_eq!(decode(&[0xBA, 0x01, 50]), None); // truncated
        assert_eq!(decode(&[]), None);
    }

    #[test]
    fn request_packet_matches_the_firmware() {
        assert_eq!(request_packet(), [0xBA, 0x00]);
    }

    #[test]
    fn opening_a_device_sends_the_request() {
        let mock = crate::protocols::MockHidTransport::new();
        let mut transport = mock.clone();
        request_levels(&mut transport);
        assert_eq!(mock.written_packets(), vec![vec![0xBA, 0x00]]);
    }
}
