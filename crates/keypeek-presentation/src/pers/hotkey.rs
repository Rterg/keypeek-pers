//! Global hotkey description: a Windows virtual-key code plus modifiers.
//!
//! Pure data and naming only; registering with the OS lives in the desktop crate.

use std::fmt;
use std::str::FromStr;

pub const VK_ESCAPE: u32 = 0x1B;
pub const VK_F13: u32 = 0x7C;
/// Moves the overlay to the mouse pointer; held, the overlay follows it.
pub const VK_F14: u32 = 0x7D;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    /// Windows virtual-key code of the main key.
    pub vk: u32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
}

impl Hotkey {
    pub const fn plain(vk: u32) -> Self {
        Self {
            vk,
            ctrl: false,
            shift: false,
            alt: false,
            win: false,
        }
    }
}

impl Default for Hotkey {
    /// F13: the overlay toggle key of the keyboard's firmware keymap.
    fn default() -> Self {
        Self::plain(VK_F13)
    }
}

/// Virtual keys that only make sense as modifiers and never complete a hotkey.
pub fn is_modifier_vk(vk: u32) -> bool {
    matches!(vk, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
}

/// Han/Eng and Hanja. Sent as the HID keys LANG1/LANG2, Windows gets no release for them,
/// so they read as held from the first press on. A hotkey capture must ignore them.
pub fn is_stuck_after_press_vk(vk: u32) -> bool {
    matches!(vk, 0x15 | 0x19)
}

const NAMED_KEYS: &[(u32, &str)] = &[
    (0x08, "Backspace"),
    (0x09, "Tab"),
    (0x0D, "Enter"),
    (0x13, "Pause"),
    (0x14, "CapsLock"),
    (0x15, "HanEng"),
    (0x19, "Hanja"),
    (0x1B, "Esc"),
    (0x20, "Space"),
    (0x21, "PageUp"),
    (0x22, "PageDown"),
    (0x23, "End"),
    (0x24, "Home"),
    (0x25, "Left"),
    (0x26, "Up"),
    (0x27, "Right"),
    (0x28, "Down"),
    (0x2C, "PrintScreen"),
    (0x2D, "Insert"),
    (0x2E, "Delete"),
    (0x5D, "Menu"),
    (0x6A, "Num*"),
    (0x6B, "Num+"),
    (0x6D, "Num-"),
    (0x6E, "Num."),
    (0x6F, "Num/"),
    (0x90, "NumLock"),
    (0x91, "ScrollLock"),
    (0xBA, ";"),
    (0xBB, "="),
    (0xBC, ","),
    (0xBD, "-"),
    (0xBE, "."),
    (0xBF, "/"),
    (0xC0, "`"),
    (0xDB, "["),
    (0xDC, "\\"),
    (0xDD, "]"),
    (0xDE, "'"),
];

/// Human-readable name of a virtual key (`F13`, `A`, `Space`, `VK 0xE8`).
pub fn vk_name(vk: u32) -> String {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from(vk as u8).to_string(),
        0x60..=0x69 => format!("Num{}", vk - 0x60),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        _ => NAMED_KEYS
            .iter()
            .find(|(code, _)| *code == vk)
            .map(|(_, name)| (*name).to_string())
            .unwrap_or_else(|| format!("VK 0x{vk:02X}")),
    }
}

fn vk_from_name(name: &str) -> Option<u32> {
    if let Some(hex) = name.strip_prefix("VK 0x") {
        return u32::from_str_radix(hex, 16).ok();
    }
    if let Some((code, _)) = NAMED_KEYS.iter().find(|(_, n)| *n == name) {
        return Some(*code);
    }
    if let Some(n) = name.strip_prefix("Num").and_then(|d| d.parse::<u32>().ok()) {
        return (n <= 9).then_some(0x60 + n);
    }
    if let Some(n) = name.strip_prefix('F').and_then(|d| d.parse::<u32>().ok()) {
        return (1..=24).contains(&n).then_some(0x6F + n);
    }
    let mut chars = name.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_digit() || c.is_ascii_uppercase() => Some(c as u32),
        _ => None,
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (held, name) in [
            (self.ctrl, "Ctrl"),
            (self.shift, "Shift"),
            (self.alt, "Alt"),
            (self.win, "Win"),
        ] {
            if held {
                write!(f, "{name}+")?;
            }
        }
        write!(f, "{}", vk_name(self.vk))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct ParseHotkeyError;

impl FromStr for Hotkey {
    type Err = ParseHotkeyError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let mut hotkey = Hotkey::plain(0);
        let mut rest = value.trim();
        loop {
            let (flag, tail) = if let Some(tail) = rest.strip_prefix("Ctrl+") {
                (&mut hotkey.ctrl, tail)
            } else if let Some(tail) = rest.strip_prefix("Shift+") {
                (&mut hotkey.shift, tail)
            } else if let Some(tail) = rest.strip_prefix("Alt+") {
                (&mut hotkey.alt, tail)
            } else if let Some(tail) = rest.strip_prefix("Win+") {
                (&mut hotkey.win, tail)
            } else {
                break;
            };
            *flag = true;
            rest = tail;
        }
        hotkey.vk = vk_from_name(rest).ok_or(ParseHotkeyError)?;
        Ok(hotkey)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn han_eng_and_hanja_do_not_block_a_capture() {
        assert!(is_stuck_after_press_vk(0x15));
        assert!(is_stuck_after_press_vk(0x19));
        assert!(!is_stuck_after_press_vk(VK_F13));
        assert!(!is_stuck_after_press_vk(VK_ESCAPE));
    }

    #[test]
    fn default_is_f13() {
        assert_eq!(Hotkey::default().to_string(), "F13");
        assert_eq!(Hotkey::default().vk, 0x7C);
    }

    #[test]
    fn names_round_trip_for_every_virtual_key() {
        for vk in 0x01..=0xFE {
            assert_eq!(vk_from_name(&vk_name(vk)), Some(vk), "vk 0x{vk:02X}");
        }
    }

    #[test]
    fn display_and_parse_with_modifiers() {
        let hotkey = Hotkey {
            vk: 0x4B,
            ctrl: true,
            shift: true,
            alt: false,
            win: true,
        };
        assert_eq!(hotkey.to_string(), "Ctrl+Shift+Win+K");
        assert_eq!("Ctrl+Shift+Win+K".parse(), Ok(hotkey));
        assert_eq!("F24".parse(), Ok(Hotkey::plain(0x87)));
        assert_eq!("Alt+Num+".parse::<Hotkey>().map(|h| h.vk), Ok(0x6B));
    }

    #[test]
    fn rejects_unknown_names() {
        assert_eq!("Ctrl+".parse::<Hotkey>(), Err(ParseHotkeyError));
        assert_eq!("F25".parse::<Hotkey>(), Err(ParseHotkeyError));
        assert_eq!("Banana".parse::<Hotkey>(), Err(ParseHotkeyError));
    }

    #[test]
    fn modifier_keys_do_not_complete_a_hotkey() {
        for vk in [0x10, 0x11, 0x12, 0x5B, 0x5C, 0xA0, 0xA5] {
            assert!(is_modifier_vk(vk));
        }
        assert!(!is_modifier_vk(VK_F13));
    }
}
