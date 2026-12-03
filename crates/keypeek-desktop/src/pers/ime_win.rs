//! Reads the Korean/English input state of the foreground window on Windows.
//!
//! Windows has no notification for "the IME mode of some other app changed", so a
//! background thread asks the focused window a few times per second and wakes the UI
//! only when the answer changed. Nothing is asked while the indicator is not shown.

use std::time::Duration;

use keypeek_presentation::pers::ime::{interpret, ImeReading, ImeState};
use keypeek_presentation::pers::runtime::runtime;
use keypeek_protocol::UiWake;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::Ime::ImmGetDefaultIMEWnd;
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, SendMessageTimeoutW,
    GUITHREADINFO, SMTO_ABORTIFHUNG, WM_IME_CONTROL,
};

const POLL_INTERVAL: Duration = Duration::from_millis(200);
const ANSWER_TIMEOUT_MS: u32 = 50;
const IMC_GETCONVERSIONMODE: usize = 0x0001;
const IMC_GETOPENSTATUS: usize = 0x0005;

/// Starts the polling thread. Call once at startup.
pub fn start(ui_wake: UiWake) {
    let spawned = std::thread::Builder::new()
        .name("pers-ime".to_string())
        .spawn(move || loop {
            let settings = runtime().settings();
            if settings.show_ime && !runtime().is_overlay_hidden() {
                let state = read_foreground();
                if runtime().set_ime_state(state) {
                    ui_wake.request_repaint();
                }
            }
            std::thread::sleep(POLL_INTERVAL);
        });
    if let Err(e) = spawned {
        eprintln!("KeyPeek-Pers: could not start the IME thread: {e}");
    }
}

fn ask(ime_window: HWND, command: usize) -> Option<isize> {
    let mut result = 0usize;
    let answered = unsafe {
        SendMessageTimeoutW(
            ime_window,
            WM_IME_CONTROL,
            WPARAM(command),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            ANSWER_TIMEOUT_MS,
            Some(&mut result),
        )
    };
    (answered.0 != 0).then_some(result as isize)
}

fn read_foreground() -> ImeState {
    let foreground = unsafe { GetForegroundWindow() };
    if foreground.0.is_null() {
        return ImeState::Unknown;
    }
    let thread = unsafe { GetWindowThreadProcessId(foreground, None) };
    if thread == 0 {
        return ImeState::Unknown;
    }

    // The IME belongs to the focused control, which may differ from the top-level window.
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    let focused = match unsafe { GetGUIThreadInfo(thread, &mut info) } {
        Ok(()) if !info.hwndFocus.0.is_null() => info.hwndFocus,
        _ => foreground,
    };

    let layout = unsafe { GetKeyboardLayout(thread) };
    let layout_lang = (!layout.0.is_null()).then_some((layout.0 as usize & 0xFFFF) as u16);

    let ime_window = unsafe { ImmGetDefaultIMEWnd(focused) };
    let has_ime_window = !ime_window.0.is_null();
    let (open_status, conversion_mode) = if has_ime_window {
        (
            ask(ime_window, IMC_GETOPENSTATUS),
            ask(ime_window, IMC_GETCONVERSIONMODE),
        )
    } else {
        (None, None)
    };

    interpret(ImeReading {
        layout_lang,
        has_ime_window,
        open_status,
        conversion_mode,
    })
}
