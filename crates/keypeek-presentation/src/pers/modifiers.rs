//! Held modifier keys and Caps Lock, as a compact bit set.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModifierState(u8);

impl ModifierState {
    pub const CTRL: u8 = 1 << 0;
    pub const SHIFT: u8 = 1 << 1;
    pub const ALT: u8 = 1 << 2;
    pub const WIN: u8 = 1 << 3;
    pub const CAPS_LOCK: u8 = 1 << 4;

    pub const fn from_bits(bits: u8) -> Self {
        Self(bits & 0b1_1111)
    }

    pub const fn bits(self) -> u8 {
        self.0
    }

    pub fn new(ctrl: bool, shift: bool, alt: bool, win: bool, caps_lock: bool) -> Self {
        let mut bits = 0;
        for (on, bit) in [
            (ctrl, Self::CTRL),
            (shift, Self::SHIFT),
            (alt, Self::ALT),
            (win, Self::WIN),
            (caps_lock, Self::CAPS_LOCK),
        ] {
            if on {
                bits |= bit;
            }
        }
        Self(bits)
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Names of everything that is on, in a fixed order; empty when nothing is.
    pub fn summary(self) -> String {
        [
            (Self::CTRL, "Ctrl"),
            (Self::SHIFT, "Shift"),
            (Self::ALT, "Alt"),
            (Self::WIN, "Win"),
            (Self::CAPS_LOCK, "Caps"),
        ]
        .into_iter()
        .filter(|(bit, _)| self.0 & bit != 0)
        .map(|(_, name)| name)
        .collect::<Vec<_>>()
        .join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_held_is_empty() {
        let state = ModifierState::default();
        assert!(state.is_empty());
        assert_eq!(state.summary(), "");
    }

    #[test]
    fn summary_lists_held_keys_in_order() {
        assert_eq!(
            ModifierState::new(true, true, false, false, false).summary(),
            "Ctrl Shift"
        );
        assert_eq!(
            ModifierState::new(false, false, true, true, true).summary(),
            "Alt Win Caps"
        );
    }

    #[test]
    fn bits_round_trip() {
        let state = ModifierState::new(true, false, true, false, true);
        assert_eq!(ModifierState::from_bits(state.bits()), state);
        assert_eq!(
            ModifierState::from_bits(0xFF).summary(),
            "Ctrl Shift Alt Win Caps"
        );
    }
}
