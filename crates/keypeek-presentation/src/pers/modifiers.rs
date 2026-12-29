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

    /// Every key with whether it is on, always all of them and in the same order, so each
    /// one keeps its place on screen. Top to bottom as on the keyboard: Caps Lock, Shift and
    /// Ctrl below each other on the left edge, then the thumb keys.
    pub fn cells(self) -> [(&'static str, bool); 5] {
        [
            (Self::CAPS_LOCK, "Caps"),
            (Self::SHIFT, "Shift"),
            (Self::CTRL, "Ctrl"),
            (Self::ALT, "Alt"),
            (Self::WIN, "Win"),
        ]
        .map(|(bit, name)| (name, self.0 & bit != 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_keep_their_order_whatever_is_held() {
        let names = |state: ModifierState| state.cells().map(|(name, _)| name);
        let none = ModifierState::default();
        let some = ModifierState::new(false, true, false, true, false);
        assert_eq!(names(none), ["Caps", "Shift", "Ctrl", "Alt", "Win"]);
        assert_eq!(names(some), names(none));
        assert_eq!(none.cells().map(|(_, on)| on), [false; 5]);
        assert_eq!(
            some.cells().map(|(_, on)| on),
            [false, true, false, false, true]
        );
    }

    #[test]
    fn bits_round_trip() {
        let state = ModifierState::new(true, false, true, false, true);
        assert_eq!(ModifierState::from_bits(state.bits()), state);
        assert_eq!(ModifierState::from_bits(0xFF).bits(), 0b1_1111);
    }
}
