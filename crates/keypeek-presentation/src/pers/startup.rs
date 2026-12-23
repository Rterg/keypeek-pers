//! Startup behavior added by KeyPeek-Pers: connect right away so the overlay is
//! on screen from launch, without a trip through the settings window.

use super::runtime::runtime;
use crate::overlay_window::{DesktopOverlayApp, KeyPeekAppCore};
use keypeek_protocol::firmware::virtual_kbd;
use keypeek_protocol::DiscoveredDevice;

/// Set to `virtual` to connect the virtual keyboard at startup, whatever was used last.
pub const AUTOCONNECT_ENV: &str = "KEYPEEK_PERS_AUTOCONNECT";

/// Picks the device to connect at startup.
///
/// The environment override wins; otherwise it is the most recently connected
/// device, provided autoconnect is on and that device is present.
pub fn startup_device_index(
    devices: &[DiscoveredDevice],
    env_target: Option<&str>,
    autoconnect: bool,
    last_device: Option<&str>,
) -> Option<usize> {
    if env_target.is_some_and(|target| target.eq_ignore_ascii_case("virtual")) {
        return devices
            .iter()
            .position(|device| device.driver_id == virtual_kbd::DRIVER_ID);
    }
    let last_device = last_device.filter(|_| autoconnect)?;
    devices
        .iter()
        .position(|device| device.display_name() == last_device)
}

/// Development aid: keeps the settings window open after connecting at startup.
const SHOW_SETTINGS_ENV: &str = "KEYPEEK_PERS_SHOW_SETTINGS";

/// Connects the startup device, if there is one, and skips the settings window.
pub fn autoconnect(app: &mut DesktopOverlayApp) {
    let settings = runtime().settings();
    let env_target = std::env::var(AUTOCONNECT_ENV).ok();
    let index = startup_device_index(
        app.core.connection_mgr.available_devices(),
        env_target.as_deref(),
        settings.autoconnect,
        settings.last_device.as_deref(),
    );
    if let Some(index) = index {
        app.core.connection_mgr.select_device(index);
        app.connect_from_ui();
        app.core.ui.settings_visible = std::env::var_os(SHOW_SETTINGS_ENV).is_some();
    } else if settings.autoconnect && settings.last_device.is_some() {
        // The known keyboard is not there yet (asleep, still pairing). Stay out of the
        // way; the desktop app keeps scanning and connects when it appears.
        app.core.ui.settings_visible = false;
    }
}

/// Remembers the connected device for the next startup. Called every frame; it only
/// touches the settings when the device actually changed.
pub fn remember_connected_device(core: &KeyPeekAppCore) {
    if !core.connection_mgr.is_connected() {
        return;
    }
    let Some(device) = core.connection_mgr.selected_device() else {
        return;
    };
    // The virtual keyboard is a development tool; it never becomes the startup device.
    if device.driver_id == virtual_kbd::DRIVER_ID {
        return;
    }
    let name = device.display_name();
    runtime().update_settings(|settings| {
        if settings.last_device.as_deref() != Some(name.as_str()) {
            settings.last_device = Some(name);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use keypeek_protocol::ConnectionSpec;

    fn device(name: &str, driver_id: &'static str) -> DiscoveredDevice {
        DiscoveredDevice {
            base_name: name.to_string(),
            vid: 1,
            pid: 2,
            driver_id,
            protocol_label: "ZMK BLE",
            requires_layout_file: false,
            spec: ConnectionSpec::Vial { vid: 1, pid: 2 },
        }
    }

    fn devices() -> Vec<DiscoveredDevice> {
        vec![
            device("Other", "zmk"),
            device("XI-MK1_2", "zmk"),
            device("Virtual Charybdis", virtual_kbd::DRIVER_ID),
        ]
    }

    #[test]
    fn env_override_selects_the_virtual_keyboard() {
        let last = devices()[1].display_name();
        assert_eq!(
            startup_device_index(&devices(), Some("Virtual"), true, Some(&last)),
            Some(2)
        );
    }

    #[test]
    fn last_device_is_selected_when_autoconnect_is_on() {
        let last = devices()[1].display_name();
        assert_eq!(
            startup_device_index(&devices(), None, true, Some(&last)),
            Some(1)
        );
        assert_eq!(
            startup_device_index(&devices(), None, false, Some(&last)),
            None
        );
    }

    #[test]
    fn missing_or_unknown_device_selects_nothing() {
        assert_eq!(startup_device_index(&devices(), None, true, None), None);
        assert_eq!(
            startup_device_index(&devices(), None, true, Some("Gone (ZMK BLE, 0001:0002)")),
            None
        );
        assert_eq!(
            startup_device_index(&devices(), Some("other"), true, None),
            None
        );
    }
}
