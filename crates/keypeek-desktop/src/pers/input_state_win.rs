//! Reads input state the overlay shows but the keyboard does not report: held modifier
//! keys, Caps Lock, and the Korean/English state of the foreground window.
//!
//! Windows has no notification for "the IME mode of some other app changed", so a
//! background thread polls and wakes the UI only when something changed. Nothing is
//! read while the overlay is hidden or the indicator is switched off.

use std::time::Duration;

use keypeek_presentation::pers::ime::{interpret, ImeReading, ImeState};
use keypeek_presentation::pers::modifiers::ModifierState;
use keypeek_presentation::pers::runtime::runtime;
use keypeek_protocol::UiWake;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::Ime::ImmGetDefaultIMEWnd;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, GetKeyboardLayout,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, SendMessageTimeoutW,
    GUITHREADINFO, SMTO_ABORTIFHUNG, WM_IME_CONTROL,
};

/// Modifiers are read every tick; held keys should show up without a visible delay.
const POLL_INTERVAL: Duration = Duration::from_millis(40);
/// The IME is asked every this many ticks (about 5 times per second).
const IME_EVERY_TICKS: u32 = 5;
const ANSWER_TIMEOUT_MS: u32 = 50;
const IMC_GETCONVERSIONMODE: usize = 0x0001;
const IMC_GETOPENSTATUS: usize = 0x0005;

/// Starts the polling thread. Call once at startup.
pub fn start(ui_wake: UiWake) {
    let spawned = std::thread::Builder::new()
        .name("pers-input-state".to_string())
        .spawn(move || {
            let mut tick = 0u32;
            loop {
                let runtime = runtime();
                if !runtime.is_overlay_hidden() {
                    let (show_ime, show_modifiers) = runtime.indicator_flags();
                    let mut changed = false;
                    if show_modifiers {
                        changed |= runtime.set_modifier_state(read_modifiers());
                    }
                    if show_ime && tick.is_multiple_of(IME_EVERY_TICKS) {
                        changed |= runtime.set_ime_state(read_foreground());
                    }
                    if changed {
                        ui_wake.request_repaint();
                    }
                }
                tick = tick.wrapping_add(1);
                std::thread::sleep(POLL_INTERVAL);
            }
        });
    if let Err(e) = spawned {
        eprintln!("KeyPeek-Pers: could not start the input state thread: {e}");
    }
}

fn read_modifiers() -> ModifierState {
    let held = |vk: i32| (unsafe { GetAsyncKeyState(vk) } as u16) & 0x8000 != 0;
    // Low bit of GetKeyState is the toggle state of a lock key.
    let caps_lock = unsafe { GetKeyState(0x14) } & 1 != 0;
    ModifierState::new(
        held(0x11),
        held(0x10),
        held(0x12),
        held(0x5B) || held(0x5C),
        caps_lock,
    )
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
