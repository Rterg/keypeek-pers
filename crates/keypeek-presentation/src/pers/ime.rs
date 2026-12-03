//! Korean/English input state of the foreground window.
//!
//! The reading itself is Windows-specific and lives in the desktop crate; this is the
//! shared state type and the interpretation of what Windows reports.

/// Language id of the Korean keyboard layout (low word of the HKL).
pub const LANG_KOREAN: u16 = 0x0412;
/// `IME_CMODE_NATIVE`: the conversion mode bit that means "Hangul" for the Korean IME.
pub const IME_CMODE_NATIVE: isize = 0x0001;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImeState {
    /// The foreground window does not expose its input state (many games).
    Unknown,
    English,
    Hangul,
}

impl ImeState {
    pub fn to_u8(self) -> u8 {
        match self {
            Self::Unknown => 0,
            Self::English => 1,
            Self::Hangul => 2,
        }
    }

    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::English,
            2 => Self::Hangul,
            _ => Self::Unknown,
        }
    }
}

/// What was read from the foreground window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImeReading {
    /// Language id of the window's keyboard layout, if it could be read.
    pub layout_lang: Option<u16>,
    /// The window has an IME window to ask.
    pub has_ime_window: bool,
    /// Answer to `IMC_GETOPENSTATUS`, if the window answered in time.
    pub open_status: Option<isize>,
    /// Answer to `IMC_GETCONVERSIONMODE`, if the window answered in time.
    pub conversion_mode: Option<isize>,
}

pub fn interpret(reading: ImeReading) -> ImeState {
    let Some(lang) = reading.layout_lang else {
        return ImeState::Unknown;
    };
    if lang != LANG_KOREAN {
        // A non-Korean layout can only type Latin text as far as this overlay cares.
        return ImeState::English;
    }
    if !reading.has_ime_window {
        return ImeState::Unknown;
    }
    match (reading.open_status, reading.conversion_mode) {
        (None, None) => ImeState::Unknown,
        (Some(0), _) => ImeState::English,
        (_, Some(mode)) => {
            if mode & IME_CMODE_NATIVE != 0 {
                ImeState::Hangul
            } else {
                ImeState::English
            }
        }
        (Some(_), None) => ImeState::Hangul,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn korean(open: Option<isize>, mode: Option<isize>) -> ImeReading {
        ImeReading {
            layout_lang: Some(LANG_KOREAN),
            has_ime_window: true,
            open_status: open,
            conversion_mode: mode,
        }
    }

    #[test]
    fn hangul_and_english_on_the_korean_ime() {
        assert_eq!(interpret(korean(Some(1), Some(1))), ImeState::Hangul);
        assert_eq!(interpret(korean(Some(1), Some(0))), ImeState::English);
        assert_eq!(interpret(korean(Some(0), Some(1))), ImeState::English);
        assert_eq!(interpret(korean(Some(1), None)), ImeState::Hangul);
        assert_eq!(interpret(korean(None, Some(0x0009))), ImeState::Hangul);
    }

    #[test]
    fn silent_window_is_unknown() {
        assert_eq!(interpret(korean(None, None)), ImeState::Unknown);
        assert_eq!(
            interpret(ImeReading {
                has_ime_window: false,
                ..korean(Some(1), Some(1))
            }),
            ImeState::Unknown
        );
        assert_eq!(interpret(ImeReading::default()), ImeState::Unknown);
    }

    #[test]
    fn other_layouts_count_as_english() {
        assert_eq!(
            interpret(ImeReading {
                layout_lang: Some(0x0409),
                ..Default::default()
            }),
            ImeState::English
        );
    }

    #[test]
    fn state_survives_the_atomic_encoding() {
        for state in [ImeState::Unknown, ImeState::English, ImeState::Hangul] {
            assert_eq!(ImeState::from_u8(state.to_u8()), state);
        }
    }
}
