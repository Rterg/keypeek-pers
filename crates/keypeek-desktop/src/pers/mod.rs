//! KeyPeek-Pers platform helpers for the desktop app.

#[cfg(target_os = "windows")]
pub mod hotkey_win;
#[cfg(target_os = "windows")]
pub mod input_state_win;
#[cfg(target_os = "windows")]
pub mod monitor_win;
pub mod reconnect;

/// Starts every KeyPeek-Pers background service of this platform.
pub fn start_services(ui_wake: keypeek_protocol::UiWake) {
    {
        let ui_wake = ui_wake.clone();
        let repaint = std::sync::Arc::new(move || ui_wake.request_repaint());
        keypeek_protocol::pers::battery::set_on_change(repaint.clone());
        keypeek_protocol::pers::trackball::set_on_change(repaint);
    }
    keypeek_protocol::pers::redraw::set_shown_without_popup(std::sync::Arc::new(|| {
        keypeek_presentation::pers::runtime::runtime().is_shown_without_popup()
    }));
    #[cfg(target_os = "windows")]
    {
        hotkey_win::start(ui_wake.clone());
        input_state_win::start(ui_wake);
    }
    #[cfg(not(target_os = "windows"))]
    let _ = ui_wake;
}

/// Adds a system font with Hangul glyphs as a fallback, so Korean text renders.
/// Returns whether one was found.
pub fn add_korean_font(fonts: &mut egui::FontDefinitions) -> bool {
    const CANDIDATES: [&str; 2] = [
        r"C:\Windows\Fonts\malgun.ttf",
        r"C:\Windows\Fonts\gulim.ttc",
    ];
    let Some(bytes) = CANDIDATES.iter().find_map(|path| std::fs::read(path).ok()) else {
        return false;
    };
    fonts.font_data.insert(
        "pers-korean".to_owned(),
        std::sync::Arc::new(egui::FontData::from_owned(bytes)),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        if let Some(keys) = fonts.families.get_mut(&family) {
            keys.push("pers-korean".to_owned());
        }
    }
    true
}
