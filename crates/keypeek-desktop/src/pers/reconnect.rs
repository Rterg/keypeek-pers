//! Keeps looking for the last used keyboard while nothing is connected.
//!
//! Upstream scans for devices once, at startup. A wireless keyboard that wakes up
//! later would never be found, so while autoconnect is on and the app is idle and
//! disconnected, this rescans every few seconds on a background thread and connects
//! as soon as the keyboard shows up.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use keypeek_presentation::pers::runtime::runtime;
use keypeek_presentation::pers::startup::startup_device_index;
use keypeek_presentation::DesktopOverlayApp;
use keypeek_protocol::{discover_devices, scan_all_hid, DiscoveredDevice, UiWake};

const SCAN_INTERVAL: Duration = Duration::from_secs(5);

/// Whether a rescan makes sense right now.
///
/// Not while the settings window is open: there the user picks devices by hand, and
/// replacing the list under the cursor would be confusing.
pub fn wants_scan(
    autoconnect: bool,
    has_last_device: bool,
    disconnected: bool,
    settings_open: bool,
) -> bool {
    autoconnect && has_last_device && disconnected && !settings_open
}

pub struct AutoReconnect {
    ui_wake: UiWake,
    last_scan: Instant,
    pending: Option<mpsc::Receiver<Vec<DiscoveredDevice>>>,
}

impl AutoReconnect {
    pub fn new(ui_wake: UiWake) -> Self {
        Self {
            ui_wake,
            last_scan: Instant::now(),
            pending: None,
        }
    }

    /// Call once per frame, before the app draws.
    pub fn tick(&mut self, app: &mut DesktopOverlayApp, ctx: &egui::Context) {
        let settings = runtime().settings();
        let idle = wants_scan(
            settings.autoconnect,
            settings.last_device.is_some(),
            app.core.connection_mgr.is_disconnected(),
            app.core.ui.settings_visible,
        );

        if let Some(scan) = &self.pending {
            match scan.try_recv() {
                Ok(devices) => {
                    self.pending = None;
                    if idle {
                        self.connect_if_found(app, devices, settings.last_device.as_deref());
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => self.pending = None,
            }
        }

        if !idle || !app.core.connection_mgr.is_disconnected() {
            return;
        }

        let since_scan = self.last_scan.elapsed();
        if since_scan < SCAN_INTERVAL {
            ctx.request_repaint_after(SCAN_INTERVAL - since_scan);
            return;
        }

        self.last_scan = Instant::now();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ui_wake = self.ui_wake.clone();
        std::thread::spawn(move || {
            let _ = tx.send(discover_devices(scan_all_hid()));
            ui_wake.request_repaint();
        });
    }

    fn connect_if_found(
        &self,
        app: &mut DesktopOverlayApp,
        devices: Vec<DiscoveredDevice>,
        last_device: Option<&str>,
    ) {
        let Some(index) = startup_device_index(&devices, None, true, last_device) else {
            return;
        };
        app.core.connection_mgr.set_devices(devices);
        app.core.connection_mgr.select_device(index);
        app.connect_from_ui();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_only_when_idle_and_asked_to() {
        assert!(wants_scan(true, true, true, false));
        assert!(!wants_scan(false, true, true, false), "autoconnect off");
        assert!(!wants_scan(true, false, true, false), "no known keyboard");
        assert!(!wants_scan(true, true, false, false), "already connected");
        assert!(!wants_scan(true, true, true, true), "settings window open");
    }
}
