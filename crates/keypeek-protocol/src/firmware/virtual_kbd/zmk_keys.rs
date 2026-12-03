//! ZMK key name (`dt-bindings/zmk/keys.h`) to HID usage lookup for the virtual keyboard.
//!
//! Covers the names a hand-written keymap normally uses. Unknown names return `None`
//! and the caller shows them as a custom binding with the raw name.

use keypeek_core::{HidKey, Modifiers};

const SHIFT: u8 = 0x02;

/// Resolves a ZMK key expression such as `A`, `LEFT_SHIFT`, `EXCL` or `LC(LS(TAB))`.
pub fn resolve(expr: &str) -> Option<(HidKey, Modifiers)> {
    let expr = expr.trim();
    if let Some((func, inner)) = split_call(expr) {
        let extra = modifier_fn_mask(func)?;
        let (key, mods) = resolve(inner)?;
        return Some((key, Modifiers::from_hid_mask(mods.to_hid_mask() | extra)));
    }
    let (page, id, mask) = lookup(expr)?;
    Some((HidKey::new(page, id), Modifiers::from_hid_mask(mask)))
}

/// HID modifier mask of a modifier key name (`LSHFT` -> 0x02), if `expr` names a modifier.
pub fn modifier_mask(expr: &str) -> Option<u8> {
    let (key, mods) = resolve(expr)?;
    if key.page == 0x07 && (0xE0..=0xE7).contains(&key.id) {
        Some(mods.to_hid_mask() | (1u8 << (key.id - 0xE0)))
    } else {
        None
    }
}

fn split_call(expr: &str) -> Option<(&str, &str)> {
    let open = expr.find('(')?;
    if !expr.ends_with(')') {
        return None;
    }
    Some((&expr[..open], &expr[open + 1..expr.len() - 1]))
}

fn modifier_fn_mask(func: &str) -> Option<u8> {
    Some(match func {
        "LC" => 0x01,
        "LS" => 0x02,
        "LA" => 0x04,
        "LG" => 0x08,
        "RC" => 0x10,
        "RS" => 0x20,
        "RA" => 0x40,
        "RG" => 0x80,
        _ => return None,
    })
}

/// Returns `(usage page, usage id, implicit modifier mask)`.
fn lookup(name: &str) -> Option<(u16, u16, u8)> {
    const KB: u16 = 0x07;
    const CONSUMER: u16 = 0x0C;

    // Single letters.
    if name.len() == 1 {
        let c = name.as_bytes()[0];
        if c.is_ascii_uppercase() {
            return Some((KB, 0x04 + (c - b'A') as u16, 0));
        }
    }
    // N0..N9 / NUMBER_0..NUMBER_9
    if let Some(d) = name
        .strip_prefix("NUMBER_")
        .or_else(|| name.strip_prefix('N'))
        .filter(|rest| rest.len() == 1)
        .and_then(|rest| rest.parse::<u16>().ok())
    {
        return Some((KB, if d == 0 { 0x27 } else { 0x1D + d }, 0));
    }
    // F1..F24
    if let Some(n) = name
        .strip_prefix('F')
        .and_then(|rest| rest.parse::<u16>().ok())
    {
        return match n {
            1..=12 => Some((KB, 0x39 + n, 0)),
            13..=24 => Some((KB, 0x68 + (n - 13), 0)),
            _ => None,
        };
    }
    // Keypad digits.
    if let Some(d) = name
        .strip_prefix("KP_N")
        .or_else(|| name.strip_prefix("KP_NUMBER_"))
        .and_then(|rest| rest.parse::<u16>().ok())
    {
        return Some((KB, if d == 0 { 0x62 } else { 0x58 + d }, 0));
    }

    let kb = |id: u16| Some((KB, id, 0));
    let shifted = |id: u16| Some((KB, id, SHIFT));
    let consumer = |id: u16| Some((CONSUMER, id, 0));

    match name {
        "ENTER" | "RETURN" | "RET" => kb(0x28),
        "ESCAPE" | "ESC" => kb(0x29),
        "BACKSPACE" | "BSPC" => kb(0x2A),
        "TAB" => kb(0x2B),
        "SPACE" => kb(0x2C),
        "MINUS" => kb(0x2D),
        "EQUAL" => kb(0x2E),
        "LEFT_BRACKET" | "LBKT" => kb(0x2F),
        "RIGHT_BRACKET" | "RBKT" => kb(0x30),
        "BACKSLASH" | "BSLH" => kb(0x31),
        "NON_US_HASH" | "NUHS" => kb(0x32),
        "SEMICOLON" | "SEMI" => kb(0x33),
        "SINGLE_QUOTE" | "SQT" | "APOSTROPHE" | "APOS" => kb(0x34),
        "GRAVE" => kb(0x35),
        "COMMA" => kb(0x36),
        "PERIOD" | "DOT" => kb(0x37),
        "SLASH" | "FSLH" => kb(0x38),
        "CAPSLOCK" | "CAPS" | "CLCK" => kb(0x39),
        "PRINTSCREEN" | "PSCRN" => kb(0x46),
        "SCROLLLOCK" | "SLCK" => kb(0x47),
        "PAUSE_BREAK" => kb(0x48),
        "INSERT" | "INS" => kb(0x49),
        "HOME" => kb(0x4A),
        "PAGE_UP" | "PG_UP" => kb(0x4B),
        "DELETE" | "DEL" => kb(0x4C),
        "END" => kb(0x4D),
        "PAGE_DOWN" | "PG_DN" => kb(0x4E),
        "RIGHT_ARROW" | "RIGHT" => kb(0x4F),
        "LEFT_ARROW" | "LEFT" => kb(0x50),
        "DOWN_ARROW" | "DOWN" => kb(0x51),
        "UP_ARROW" | "UP" => kb(0x52),
        "KP_NUMLOCK" | "KP_NUM" | "KP_NLCK" => kb(0x53),
        "KP_DIVIDE" | "KP_SLASH" => kb(0x54),
        "KP_MULTIPLY" | "KP_ASTERISK" => kb(0x55),
        "KP_MINUS" | "KP_SUBTRACT" => kb(0x56),
        "KP_PLUS" => kb(0x57),
        "KP_ENTER" => kb(0x58),
        "KP_DOT" => kb(0x63),
        "NON_US_BACKSLASH" | "NUBS" | "NON_US_BSLH" => kb(0x64),
        "K_APPLICATION" | "K_APP" | "K_CONTEXT_MENU" | "K_CMENU" => kb(0x65),
        "LANGUAGE_1" | "LANG1" | "LANG_HANGEUL" => kb(0x90),
        "LANGUAGE_2" | "LANG2" | "LANG_HANJA" => kb(0x91),
        "LANGUAGE_3" | "LANG3" => kb(0x92),
        "LANGUAGE_4" | "LANG4" => kb(0x93),
        "LANGUAGE_5" | "LANG5" => kb(0x94),
        "INTERNATIONAL_1" | "INT1" | "INT_RO" => kb(0x87),
        "INTERNATIONAL_2" | "INT2" | "INT_KANA" => kb(0x88),
        "INTERNATIONAL_3" | "INT3" | "INT_YEN" => kb(0x89),
        "INTERNATIONAL_4" | "INT4" | "INT_HENKAN" => kb(0x8A),
        "INTERNATIONAL_5" | "INT5" | "INT_MUHENKAN" => kb(0x8B),

        "LEFT_CONTROL" | "LCTRL" => kb(0xE0),
        "LEFT_SHIFT" | "LSHIFT" | "LSHFT" => kb(0xE1),
        "LEFT_ALT" | "LALT" => kb(0xE2),
        "LEFT_GUI" | "LGUI" | "LEFT_WIN" | "LWIN" | "LEFT_COMMAND" | "LCMD" | "LEFT_META"
        | "LMETA" => kb(0xE3),
        "RIGHT_CONTROL" | "RCTRL" => kb(0xE4),
        "RIGHT_SHIFT" | "RSHIFT" | "RSHFT" => kb(0xE5),
        "RIGHT_ALT" | "RALT" => kb(0xE6),
        "RIGHT_GUI" | "RGUI" | "RIGHT_WIN" | "RWIN" | "RIGHT_COMMAND" | "RCMD" | "RIGHT_META"
        | "RMETA" => kb(0xE7),

        "EXCLAMATION" | "EXCL" => shifted(0x1E),
        "AT_SIGN" | "AT" => shifted(0x1F),
        "HASH" | "POUND" => shifted(0x20),
        "DOLLAR" | "DLLR" => shifted(0x21),
        "PERCENT" | "PRCNT" => shifted(0x22),
        "CARET" => shifted(0x23),
        "AMPERSAND" | "AMPS" => shifted(0x24),
        "ASTERISK" | "ASTRK" | "STAR" => shifted(0x25),
        "LEFT_PARENTHESIS" | "LPAR" => shifted(0x26),
        "RIGHT_PARENTHESIS" | "RPAR" => shifted(0x27),
        "UNDERSCORE" | "UNDER" => shifted(0x2D),
        "PLUS" => shifted(0x2E),
        "LEFT_BRACE" | "LBRC" => shifted(0x2F),
        "RIGHT_BRACE" | "RBRC" => shifted(0x30),
        "PIPE" => shifted(0x31),
        "COLON" => shifted(0x33),
        "DOUBLE_QUOTES" | "DQT" => shifted(0x34),
        "TILDE" => shifted(0x35),
        "LESS_THAN" | "LT" => shifted(0x36),
        "GREATER_THAN" | "GT" => shifted(0x37),
        "QUESTION" | "QMARK" => shifted(0x38),

        "C_BRIGHTNESS_INC" | "C_BRI_UP" | "C_BRI_INC" => consumer(0x6F),
        "C_BRIGHTNESS_DEC" | "C_BRI_DN" | "C_BRI_DEC" => consumer(0x70),
        "C_NEXT" => consumer(0xB5),
        "C_PREVIOUS" | "C_PREV" => consumer(0xB6),
        "C_STOP" => consumer(0xB7),
        "C_PLAY_PAUSE" | "C_PP" => consumer(0xCD),
        "C_MUTE" => consumer(0xE2),
        "C_VOLUME_UP" | "C_VOL_UP" => consumer(0xE9),
        "C_VOLUME_DOWN" | "C_VOL_DN" => consumer(0xEA),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kb(expr: &str) -> (u16, u8) {
        let (key, mods) = resolve(expr).unwrap_or_else(|| panic!("unresolved: {expr}"));
        assert_eq!(key.page, 0x07);
        (key.id, mods.to_hid_mask())
    }

    #[test]
    fn letters_digits_and_function_keys() {
        assert_eq!(kb("A"), (0x04, 0));
        assert_eq!(kb("Z"), (0x1D, 0));
        assert_eq!(kb("N1"), (0x1E, 0));
        assert_eq!(kb("N0"), (0x27, 0));
        assert_eq!(kb("F1"), (0x3A, 0));
        assert_eq!(kb("F12"), (0x45, 0));
        assert_eq!(kb("F13"), (0x68, 0));
        assert_eq!(kb("F24"), (0x73, 0));
    }

    #[test]
    fn names_used_by_the_charybdis_keymap() {
        for name in [
            "ESC",
            "BACKSPACE",
            "TAB",
            "BSLH",
            "LEFT_SHIFT",
            "SEMI",
            "SQT",
            "LCTRL",
            "COMMA",
            "LEFT_BRACKET",
            "FSLH",
            "MINUS",
            "LEFT_ALT",
            "SPACE",
            "LWIN",
            "ENTER",
            "CAPS",
            "UP",
            "LEFT",
            "DOWN",
            "RIGHT",
            "PERIOD",
            "RIGHT_BRACKET",
            "EQUAL",
            "LANG1",
        ] {
            assert!(resolve(name).is_some(), "{name} should resolve");
        }
    }

    #[test]
    fn shifted_and_wrapped_keys_carry_modifiers() {
        assert_eq!(kb("EXCL"), (0x1E, 0x02));
        assert_eq!(kb("LC(C)"), (0x06, 0x01));
        assert_eq!(kb("LC(LS(TAB))"), (0x2B, 0x03));
    }

    #[test]
    fn modifier_mask_only_for_modifier_keys() {
        assert_eq!(modifier_mask("LSHFT"), Some(0x02));
        assert_eq!(modifier_mask("RALT"), Some(0x40));
        assert_eq!(modifier_mask("A"), None);
    }

    #[test]
    fn unknown_names_are_none() {
        assert!(resolve("NOT_A_KEY").is_none());
        assert!(resolve("F99").is_none());
    }
}
