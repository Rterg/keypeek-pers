//! Lets the app ask for a redraw on every device event.
//!
//! Upstream redraws on a key event only while its layer popup is showing. In always-on
//! mode the overlay is on screen without that popup, so key highlights would stay stale
//! until something else caused a redraw.

use std::sync::{Arc, Mutex};

type Predicate = Arc<dyn Fn() -> bool + Send + Sync>;

static SHOWN_WITHOUT_POPUP: Mutex<Option<Predicate>> = Mutex::new(None);

/// Registers the check for "the overlay is on screen regardless of the layer popup".
pub fn set_shown_without_popup(predicate: Predicate) {
    *SHOWN_WITHOUT_POPUP.lock().unwrap() = Some(predicate);
}

/// Whether a device event needs a redraw even if upstream's popup is not showing.
pub fn on_every_event() -> bool {
    let predicate = SHOWN_WITHOUT_POPUP.lock().unwrap().clone();
    predicate.is_some_and(|shown| shown())
}
