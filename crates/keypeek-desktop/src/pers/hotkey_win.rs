//! Global show/hide hotkey on Windows.
//!
//! `RegisterHotKey` delivers `WM_HOTKEY` to the registering thread's message queue,
//! so the hotkey lives on its own thread with a message loop. The same thread reads
//! the next key press when the settings window asks for a new hotkey.

use std::sync::Arc;

use keypeek_presentation::pers::hotkey::{
    is_modifier_vk, is_stuck_after_press_vk, Hotkey, VK_ESCAPE, VK_F14,
};
use keypeek_presentation::pers::runtime::runtime;
use keypeek_protocol::UiWake;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL,
    MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, KillTimer, PeekMessageW, PostThreadMessageW, SetTimer, MSG, PM_NOREMOVE, WM_APP,
    WM_HOTKEY, WM_TIMER, WM_USER,
};

const HOTKEY_ID: i32 = 0x4B50;
/// Posted to the hotkey thread when the hotkey or the capture state changed.
const WM_PERS_REFRESH: u32 = WM_APP + 1;
const CAPTURE_POLL_MS: u32 = 25;
const MOVE_HOTKEY_ID: i32 = 0x4B51;
const MOVE_POLL_MS: u32 = 15;

/// Starts the hotkey thread. Call once at startup.
pub fn start(ui_wake: UiWake) {
    let spawned = std::thread::Builder::new()
        .name("pers-hotkey".to_string())
        .spawn(move || run(ui_wake));
    if let Err(e) = spawned {
        eprintln!("KeyPeek-Pers: could not start the hotkey thread: {e}");
    }
}

fn key_down(vk: u32) -> bool {
    (unsafe { GetAsyncKeyState(vk as i32) } as u16) & 0x8000 != 0
}

/// The non-modifier key currently held, if any. Mouse buttons (below 0x08) are skipped,
/// and so are Han/Eng and Hanja, which would look held forever.
fn pressed_key() -> Option<u32> {
    (0x08..=0xFEu32)
        .find(|vk| !is_modifier_vk(*vk) && !is_stuck_after_press_vk(*vk) && key_down(*vk))
}

struct Service {
    registered: Option<Hotkey>,
    timer: usize,
    /// Capture only accepts a key after every key was released once, so the click
    /// or key press that started the capture is not taken as the new hotkey.
    armed: bool,
    ui_wake: UiWake,
}

impl Service {
    fn unregister(&mut self) {
        if self.registered.take().is_some() {
            unsafe {
                let _ = UnregisterHotKey(None, HOTKEY_ID);
            }
        }
    }

    fn register(&mut self, hotkey: Hotkey) {
        if self.registered == Some(hotkey) {
            return;
        }
        self.unregister();

        let mut modifiers = MOD_NOREPEAT;
        for (held, flag) in [
            (hotkey.ctrl, MOD_CONTROL),
            (hotkey.shift, MOD_SHIFT),
            (hotkey.alt, MOD_ALT),
            (hotkey.win, MOD_WIN),
        ] {
            if held {
                modifiers |= flag;
            }
        }
        let modifiers: HOT_KEY_MODIFIERS = modifiers;

        match unsafe { RegisterHotKey(None, HOTKEY_ID, modifiers, hotkey.vk) } {
            Ok(()) => {
                self.registered = Some(hotkey);
                runtime().set_hotkey_error(None);
            }
            Err(_) => runtime().set_hotkey_error(Some(format!(
                "Could not register {hotkey}. Another app may already use it."
            ))),
        }
        self.ui_wake.request_repaint();
    }

    fn stop_timer(&mut self) {
        if self.timer != 0 {
            unsafe {
                let _ = KillTimer(None, self.timer);
            }
            self.timer = 0;
        }
    }

    /// Brings registration and capture polling in line with the runtime state.
    fn refresh(&mut self) {
        if runtime().is_capturing_hotkey() {
            // The current hotkey must reach the capture instead of toggling the overlay.
            self.unregister();
            if self.timer == 0 {
                self.armed = false;
                self.timer = unsafe { SetTimer(None, 0, CAPTURE_POLL_MS, None) };
            }
        } else {
            self.stop_timer();
            self.register(runtime().settings().toggle_hotkey);
        }
    }

    fn poll_capture(&mut self) {
        if !runtime().is_capturing_hotkey() {
            self.refresh();
            return;
        }
        let Some(vk) = pressed_key() else {
            self.armed = true;
            return;
        };
        if !self.armed {
            return;
        }
        let captured = (vk != VK_ESCAPE).then(|| Hotkey {
            vk,
            ctrl: key_down(0x11),
            shift: key_down(0x10),
            alt: key_down(0x12),
            win: key_down(0x5B) || key_down(0x5C),
        });
        // Notifies this thread again, which re-registers through `refresh`.
        runtime().finish_hotkey_capture(captured);
        self.ui_wake.request_repaint();
    }
}

fn run(ui_wake: UiWake) {
    let thread_id = unsafe { GetCurrentThreadId() };
    let mut msg = MSG::default();
    // Creates this thread's message queue before anyone posts to it.
    unsafe {
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
    }
    runtime().set_hotkey_service(Arc::new(move || unsafe {
        let _ = PostThreadMessageW(thread_id, WM_PERS_REFRESH, WPARAM(0), LPARAM(0));
    }));

    let mut service = Service {
        registered: None,
        timer: 0,
        armed: false,
        ui_wake: ui_wake.clone(),
    };
    service.refresh();

    // Hotkeys only report the press, so a timer watches for the release.
    let mut move_timer = 0usize;
    if let Err(e) = unsafe { RegisterHotKey(None, MOVE_HOTKEY_ID, MOD_NOREPEAT, VK_F14) } {
        eprintln!("KeyPeek-Pers: could not register the overlay move key: {e}");
    }

    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
        match msg.message {
            WM_HOTKEY if msg.wParam.0 as i32 == HOTKEY_ID => {
                runtime().toggle_overlay_hidden();
                ui_wake.request_repaint();
            }
            WM_HOTKEY if msg.wParam.0 as i32 == MOVE_HOTKEY_ID => {
                runtime().begin_follow();
                ui_wake.request_repaint();
                if move_timer == 0 {
                    move_timer = unsafe { SetTimer(None, 0, MOVE_POLL_MS, None) };
                }
            }
            WM_TIMER if move_timer != 0 && msg.wParam.0 == move_timer => {
                if !key_down(VK_F14) {
                    unsafe {
                        let _ = KillTimer(None, move_timer);
                    }
                    move_timer = 0;
                    runtime().end_follow();
                    ui_wake.request_repaint();
                }
            }
            WM_PERS_REFRESH => service.refresh(),
            WM_TIMER => service.poll_capture(),
            _ => {}
        }
    }
}
