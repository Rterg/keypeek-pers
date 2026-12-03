//! Startup behavior added by KeyPeek-Pers.

use crate::overlay_window::DesktopOverlayApp;
use keypeek_protocol::firmware::virtual_kbd;

/// Set to `virtual` to select and connect the virtual keyboard right at startup.
pub const AUTOCONNECT_ENV: &str = "KEYPEEK_PERS_AUTOCONNECT";

/// Connects the device requested through [`AUTOCONNECT_ENV`], if any.
pub fn autoconnect(app: &mut DesktopOverlayApp) {
    let Ok(target) = std::env::var(AUTOCONNECT_ENV) else {
        return;
    };
    if !target.eq_ignore_ascii_case("virtual") {
        return;
    }
    let index = app
        .core
        .connection_mgr
        .available_devices()
        .iter()
        .position(|device| device.driver_id == virtual_kbd::DRIVER_ID);
    if let Some(index) = index {
        app.core.connection_mgr.select_device(index);
        app.connect_from_ui();
    }
}
