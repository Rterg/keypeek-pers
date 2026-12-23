//! Process-wide KeyPeek-Pers state shared between the UI and platform helpers.
//!
//! A global keeps the upstream app structs free of extra fields: upstream code
//! reaches this state through a handful of one-line calls into `crate::pers`.

use super::hotkey::Hotkey;
use super::ime::ImeState;
use super::modifiers::ModifierState;
use super::placement::Follow;
use super::settings::{DisplayMode, PersSettings};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

type Callback = Arc<dyn Fn() + Send + Sync>;

/// Overrides the location of `pers.ini`.
pub const CONFIG_PATH_ENV: &str = "KEYPEEK_PERS_CONFIG";

pub struct PersRuntime {
    settings: Mutex<PersSettings>,
    /// Where settings are persisted; `None` keeps them in memory only (tests).
    path: Option<PathBuf>,
    /// The user hid the overlay with the toggle hotkey.
    overlay_hidden: AtomicBool,
    /// The settings window is waiting for the user to press the new hotkey.
    capturing_hotkey: AtomicBool,
    /// Why the hotkey could not be registered, if it could not.
    hotkey_error: Mutex<Option<String>>,
    /// Tells the platform hotkey service that the hotkey or capture state changed.
    hotkey_service: Mutex<Option<Callback>>,
    /// Input state of the foreground window, as `ImeState::to_u8`.
    ime_state: AtomicU8,
    /// Held modifiers and Caps Lock, as `ModifierState::bits`.
    modifier_state: AtomicU8,
    /// Copies of `show_ime` / `show_modifiers` for the polling thread, which must not
    /// clone the whole settings 25 times per second.
    show_ime: AtomicBool,
    show_modifiers: AtomicBool,
    /// A font with Hangul glyphs was loaded, so "한" can be drawn.
    korean_font: AtomicBool,
    /// Top-left corner of the overlay as last drawn, in screen points.
    overlay_position: Mutex<Option<(f32, f32)>>,
    /// Size of the overlay as last drawn, in screen points.
    overlay_size: Mutex<Option<(f32, f32)>>,
    /// Moving the overlay to the mouse pointer (see `placement`).
    follow: Mutex<Follow>,
    /// Descriptions of the attached monitors, in the order `PersSettings::monitor` indexes.
    monitor_names: Mutex<Vec<String>>,
    /// Copy of `PersSettings::monitor` (`usize::MAX` = none) for the per-frame check.
    monitor_choice: std::sync::atomic::AtomicUsize,
}

impl PersRuntime {
    pub fn new(settings: PersSettings, path: Option<PathBuf>) -> Self {
        Self {
            show_ime: AtomicBool::new(settings.show_ime),
            show_modifiers: AtomicBool::new(settings.show_modifiers),
            modifier_state: AtomicU8::new(0),
            overlay_position: Mutex::new(None),
            overlay_size: Mutex::new(None),
            follow: Mutex::new(Follow::default()),
            monitor_names: Mutex::new(Vec::new()),
            monitor_choice: std::sync::atomic::AtomicUsize::new(
                settings.monitor.unwrap_or(usize::MAX),
            ),
            settings: Mutex::new(settings),
            path,
            overlay_hidden: AtomicBool::new(false),
            capturing_hotkey: AtomicBool::new(false),
            hotkey_error: Mutex::new(None),
            hotkey_service: Mutex::new(None),
            ime_state: AtomicU8::new(ImeState::Unknown.to_u8()),
            korean_font: AtomicBool::new(false),
        }
    }

    pub fn settings(&self) -> PersSettings {
        self.settings.lock().unwrap().clone()
    }

    /// Applies `change` and persists the result when it differs from the current settings.
    pub fn update_settings(&self, change: impl FnOnce(&mut PersSettings)) {
        let (changed, hotkey_changed, snapshot) = {
            let mut guard = self.settings.lock().unwrap();
            let before = guard.clone();
            change(&mut guard);
            (
                *guard != before,
                guard.toggle_hotkey != before.toggle_hotkey,
                guard.clone(),
            )
        };
        if !changed {
            return;
        }
        self.show_ime.store(snapshot.show_ime, Ordering::Relaxed);
        self.monitor_choice
            .store(snapshot.monitor.unwrap_or(usize::MAX), Ordering::Relaxed);
        self.show_modifiers
            .store(snapshot.show_modifiers, Ordering::Relaxed);
        if let Some(path) = &self.path {
            if let Err(e) = snapshot.save_to(path) {
                eprintln!("Failed to save KeyPeek-Pers settings: {e}");
            }
        }
        if hotkey_changed {
            self.notify_hotkey_service();
        }
    }

    pub fn is_overlay_hidden(&self) -> bool {
        self.overlay_hidden.load(Ordering::Relaxed)
    }

    /// The overlay is on screen without upstream's layer popup, so every key and layer
    /// event has to redraw it.
    pub fn is_shown_without_popup(&self) -> bool {
        !self.is_overlay_hidden()
            && self.settings.lock().unwrap().display_mode == DisplayMode::AlwaysOn
    }

    pub fn set_overlay_hidden(&self, hidden: bool) {
        self.overlay_hidden.store(hidden, Ordering::Relaxed);
    }

    /// Flips the user's show/hide choice; returns whether the overlay is now hidden.
    pub fn toggle_overlay_hidden(&self) -> bool {
        !self.overlay_hidden.fetch_xor(true, Ordering::Relaxed)
    }

    pub fn is_capturing_hotkey(&self) -> bool {
        self.capturing_hotkey.load(Ordering::Relaxed)
    }

    /// Starts waiting for the next key press to become the toggle hotkey.
    pub fn begin_hotkey_capture(&self) {
        self.capturing_hotkey.store(true, Ordering::Relaxed);
        self.notify_hotkey_service();
    }

    /// Ends capture. `Some` stores the new hotkey; `None` keeps the current one.
    pub fn finish_hotkey_capture(&self, hotkey: Option<Hotkey>) {
        self.capturing_hotkey.store(false, Ordering::Relaxed);
        match hotkey {
            Some(hotkey) if hotkey != self.settings().toggle_hotkey => {
                // Notifies the service through the settings change.
                self.update_settings(|s| s.toggle_hotkey = hotkey);
            }
            _ => self.notify_hotkey_service(),
        }
    }

    pub fn hotkey_error(&self) -> Option<String> {
        self.hotkey_error.lock().unwrap().clone()
    }

    pub fn set_hotkey_error(&self, error: Option<String>) {
        *self.hotkey_error.lock().unwrap() = error;
    }

    pub fn ime_state(&self) -> ImeState {
        ImeState::from_u8(self.ime_state.load(Ordering::Relaxed))
    }

    /// Stores the input state; returns whether it changed.
    pub fn set_ime_state(&self, state: ImeState) -> bool {
        self.ime_state.swap(state.to_u8(), Ordering::Relaxed) != state.to_u8()
    }

    /// `(show_ime, show_modifiers)` without locking the settings.
    pub fn indicator_flags(&self) -> (bool, bool) {
        (
            self.show_ime.load(Ordering::Relaxed),
            self.show_modifiers.load(Ordering::Relaxed),
        )
    }

    pub fn modifier_state(&self) -> ModifierState {
        ModifierState::from_bits(self.modifier_state.load(Ordering::Relaxed))
    }

    /// Stores the modifier state; returns whether it changed.
    pub fn set_modifier_state(&self, state: ModifierState) -> bool {
        self.modifier_state.swap(state.bits(), Ordering::Relaxed) != state.bits()
    }

    pub fn overlay_position(&self) -> Option<(f32, f32)> {
        *self.overlay_position.lock().unwrap()
    }

    pub fn set_overlay_position(&self, position: (f32, f32)) {
        *self.overlay_position.lock().unwrap() = Some(position);
    }

    pub fn overlay_size(&self) -> Option<(f32, f32)> {
        *self.overlay_size.lock().unwrap()
    }

    pub fn set_overlay_size(&self, size: (f32, f32)) {
        *self.overlay_size.lock().unwrap() = Some(size);
    }

    /// The move key went down: the overlay shows up and follows the pointer.
    pub fn begin_follow(&self) {
        self.set_overlay_hidden(false);
        self.follow.lock().unwrap().begin();
    }

    /// The move key was released: the overlay stays where the pointer is now.
    pub fn end_follow(&self) {
        self.follow.lock().unwrap().release();
    }

    pub fn is_following(&self) -> bool {
        self.follow.lock().unwrap().is_active()
    }

    /// Where the overlay has to be drawn while it follows the pointer.
    pub fn follow_position(&self) -> Option<(f32, f32)> {
        self.follow.lock().unwrap().position()
    }

    /// One frame of following; saves the spot with the last one.
    pub fn advance_follow(&self, position: (f32, f32)) {
        let finished = self.follow.lock().unwrap().advance(position);
        if finished {
            self.update_settings(|settings| settings.custom_position = Some(position));
        }
    }

    pub fn monitor_names(&self) -> Vec<String> {
        self.monitor_names.lock().unwrap().clone()
    }

    pub fn set_monitor_names(&self, names: Vec<String>) {
        *self.monitor_names.lock().unwrap() = names;
    }

    /// The monitor the overlay should be on; `None` = wherever the window was created.
    pub fn monitor_choice(&self) -> Option<usize> {
        let choice = self.monitor_choice.load(Ordering::Relaxed);
        (choice != usize::MAX).then_some(choice)
    }

    pub fn korean_font_available(&self) -> bool {
        self.korean_font.load(Ordering::Relaxed)
    }

    pub fn set_korean_font_available(&self, available: bool) {
        self.korean_font.store(available, Ordering::Relaxed);
    }

    /// Registers the platform callback invoked when hotkey state changes.
    pub fn set_hotkey_service(&self, notify: Callback) {
        *self.hotkey_service.lock().unwrap() = Some(notify);
    }

    fn notify_hotkey_service(&self) {
        let service = self.hotkey_service.lock().unwrap().clone();
        if let Some(notify) = service {
            notify();
        }
    }
}

/// The app-wide runtime, loading `pers.ini` on first use.
pub fn runtime() -> &'static PersRuntime {
    static RUNTIME: OnceLock<PersRuntime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        // The override keeps experiments and tests away from the real settings file.
        let path = std::env::var_os(CONFIG_PATH_ENV)
            .map(PathBuf::from)
            .or_else(PersSettings::default_path);
        let settings = path
            .as_deref()
            .map(PersSettings::load_from)
            .unwrap_or_default();
        PersRuntime::new(settings, path)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn runtime_with_counter() -> (PersRuntime, Arc<AtomicUsize>) {
        let runtime = PersRuntime::new(PersSettings::default(), None);
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&calls);
        runtime.set_hotkey_service(Arc::new(move || {
            counter.fetch_add(1, Ordering::Relaxed);
        }));
        (runtime, calls)
    }

    #[test]
    fn every_event_redraws_only_while_always_on_and_not_hidden() {
        let runtime = PersRuntime::new(PersSettings::default(), None);
        runtime.update_settings(|s| s.display_mode = DisplayMode::AlwaysOn);
        assert!(runtime.is_shown_without_popup());
        runtime.set_overlay_hidden(true);
        assert!(!runtime.is_shown_without_popup());
        runtime.set_overlay_hidden(false);
        runtime.update_settings(|s| s.display_mode = DisplayMode::Popup);
        assert!(!runtime.is_shown_without_popup());
    }

    #[test]
    fn following_shows_the_overlay_and_saves_the_last_spot() {
        let runtime = PersRuntime::new(PersSettings::default(), None);
        runtime.set_overlay_hidden(true);
        runtime.begin_follow();
        assert!(!runtime.is_overlay_hidden());
        runtime.advance_follow((10.0, 10.0));
        assert_eq!(runtime.settings().custom_position, None);
        runtime.end_follow();
        while runtime.is_following() {
            runtime.advance_follow((30.0, 40.0));
        }
        assert_eq!(runtime.settings().custom_position, Some((30.0, 40.0)));
    }

    #[test]
    fn toggle_flips_hidden_state() {
        let runtime = PersRuntime::new(PersSettings::default(), None);
        assert!(!runtime.is_overlay_hidden());
        assert!(runtime.toggle_overlay_hidden());
        assert!(runtime.is_overlay_hidden());
        assert!(!runtime.toggle_overlay_hidden());
        assert!(!runtime.is_overlay_hidden());
    }

    #[test]
    fn capture_stores_the_new_hotkey_and_notifies() {
        let (runtime, calls) = runtime_with_counter();
        runtime.begin_hotkey_capture();
        assert!(runtime.is_capturing_hotkey());
        assert_eq!(calls.load(Ordering::Relaxed), 1);

        let new_hotkey: Hotkey = "Ctrl+F14".parse().unwrap();
        runtime.finish_hotkey_capture(Some(new_hotkey));
        assert!(!runtime.is_capturing_hotkey());
        assert_eq!(runtime.settings().toggle_hotkey, new_hotkey);
        assert_eq!(calls.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn cancelled_capture_keeps_the_hotkey_and_still_notifies() {
        let (runtime, calls) = runtime_with_counter();
        runtime.begin_hotkey_capture();
        runtime.finish_hotkey_capture(None);
        assert_eq!(runtime.settings().toggle_hotkey, Hotkey::default());
        assert_eq!(calls.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn settings_changes_persist_to_the_file() {
        let dir = std::env::temp_dir().join(format!("keypeek_pers_rt_{}", std::process::id()));
        let path = dir.join("pers.ini");
        let runtime = PersRuntime::new(PersSettings::default(), Some(path.clone()));
        runtime.update_settings(|s| s.opacity = 0.4);
        assert_eq!(PersSettings::load_from(&path).opacity, 0.4);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unchanged_settings_do_not_notify() {
        let (runtime, calls) = runtime_with_counter();
        runtime.update_settings(|_| {});
        runtime.update_settings(|s| s.opacity = 0.9);
        assert_eq!(calls.load(Ordering::Relaxed), 0);
    }
}
