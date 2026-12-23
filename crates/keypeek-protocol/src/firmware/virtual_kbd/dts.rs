//! Minimal devicetree-source reader for the virtual keyboard.
//!
//! Reads exactly two things from a ZMK config: the layers of the `zmk,keymap` node
//! and the `keys` of a `zmk,physical-layout` node. It is a text scanner, not a
//! devicetree compiler: preprocessor macros other than key names are not expanded.

use super::zmk_keys;
use keypeek_core::geometry::flattened_top_left_after_center_rotation;
use keypeek_core::{
    BluetoothAction, CustomBinding, CustomKind, CustomParam, HidKey, Key, KeySpec, LayerActivation,
    LightingAction, Modifiers, MouseAction, MouseButton, OutputTarget, PowerAction, RgbAction,
};

/// One keymap layer as written in the `.keymap` file.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedLayer {
    pub name: String,
    pub bindings: Vec<KeySpec>,
}

/// Removes `//` and `/* */` comments, keeping string literals intact.
pub fn strip_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            in_string = c != '"';
            out.push(c);
        } else if c == '"' {
            in_string = true;
            out.push(c);
        } else if c == '/' && chars.peek() == Some(&'/') {
            for skipped in chars.by_ref() {
                if skipped == '\n' {
                    out.push('\n');
                    break;
                }
            }
        } else if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            let mut previous = ' ';
            for skipped in chars.by_ref() {
                if previous == '*' && skipped == '/' {
                    break;
                }
                previous = skipped;
            }
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out
}

/// Returns the index just past the `}` matching the `{` at `open`.
fn matching_brace(text: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (offset, c) in text[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + offset + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// Finds the body (between the braces) of the node containing `compatible = "<compatible>"`.
fn node_body_by_compatible<'a>(text: &'a str, compatible: &str) -> Option<&'a str> {
    let needle = format!("\"{compatible}\"");
    let at = text.find(&needle)?;
    // Walk backwards to the `{` that encloses this property.
    let mut depth = 0i32;
    let mut open = None;
    for (idx, c) in text[..at].char_indices().rev() {
        match c {
            '}' => depth += 1,
            '{' => {
                if depth == 0 {
                    open = Some(idx);
                    break;
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    let open = open?;
    let close = matching_brace(text, open)?;
    Some(&text[open + 1..close - 1])
}

/// Extracts the text inside `<...>` of `name = <...>;` (first occurrence, direct text search).
fn cell_property<'a>(body: &'a str, name: &str) -> Option<&'a str> {
    let mut search_from = 0;
    while let Some(rel) = body[search_from..].find(name) {
        let at = search_from + rel;
        let before_ok = at == 0
            || !body[..at]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '-' || c == '_');
        let rest = body[at + name.len()..].trim_start();
        if before_ok && rest.starts_with('=') {
            let end = rest.find(';')?;
            return Some(&rest[1..end]);
        }
        search_from = at + name.len();
    }
    None
}

fn string_property(body: &str, name: &str) -> Option<String> {
    let value = cell_property(body, name)?.trim();
    let value = value.strip_prefix('"')?;
    let end = value.find('"')?;
    Some(value[..end].to_string())
}

/// Splits on whitespace while keeping parenthesized groups such as `RGB_COLOR_HSB(1, 2, 3)` whole.
fn split_params(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    for c in text.chars() {
        match c {
            '(' => {
                depth += 1;
                current.push(c);
            }
            ')' => {
                depth -= 1;
                current.push(c);
            }
            c if c.is_whitespace() && depth <= 0 => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
            c if c.is_whitespace() => {}
            _ => current.push(c),
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// Parses every layer of the `zmk,keymap` node, in file order.
pub fn parse_keymap(src: &str) -> Result<Vec<ParsedLayer>, String> {
    let text = strip_comments(src);
    let keymap = node_body_by_compatible(&text, "zmk,keymap")
        .ok_or_else(|| "No zmk,keymap node found".to_string())?;

    let mut layers = Vec::new();
    let mut cursor = 0;
    while let Some(rel) = keymap[cursor..].find('{') {
        let open = cursor + rel;
        let close = matching_brace(keymap, open)
            .ok_or_else(|| "Unbalanced braces in keymap node".to_string())?;
        let node_name = keymap[cursor..open]
            .rsplit([';', '}'])
            .next()
            .unwrap_or("")
            .trim()
            .rsplit(':')
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        let body = &keymap[open + 1..close - 1];
        if let Some(cells) = cell_property(body, "bindings") {
            let cells = cells.trim().trim_start_matches('<').trim_end_matches('>');
            let bindings = cells
                .split('&')
                .map(str::trim)
                .filter(|b| !b.is_empty())
                .map(parse_binding)
                .collect();
            let name = string_property(body, "display-name").unwrap_or(node_name);
            layers.push(ParsedLayer { name, bindings });
        }
        cursor = close;
    }

    if layers.is_empty() {
        return Err("Keymap node has no layers".to_string());
    }
    Ok(layers)
}

fn custom(text: &str, kind: CustomKind) -> KeySpec {
    KeySpec::Custom(CustomBinding {
        kind,
        id: 0,
        name: Some(text.to_string()),
        param1: None,
        param2: None,
    })
}

fn key_press(expr: &str) -> Option<(HidKey, Modifiers)> {
    zmk_keys::resolve(expr)
}

/// Converts one binding (without the leading `&`), e.g. `kp LEFT_SHIFT` or `to 1`.
pub fn parse_binding(binding: &str) -> KeySpec {
    let parts = split_params(binding);
    let Some((behavior, params)) = parts.split_first() else {
        return KeySpec::None;
    };
    let p = |i: usize| params.get(i).map(String::as_str);
    let layer = |i: usize| p(i).and_then(|v| v.parse::<u8>().ok());
    let fallback = || custom(&parts.join(" "), CustomKind::User);

    let spec = match behavior.as_str() {
        "trans" => Some(KeySpec::Transparent),
        "none" => Some(KeySpec::None),
        "kp" => p(0)
            .and_then(key_press)
            .map(|(key, modifiers)| KeySpec::KeyPress { key, modifiers }),
        "kt" => p(0)
            .and_then(key_press)
            .map(|(key, modifiers)| KeySpec::KeyToggle { key, modifiers }),
        "mo" => layer(0).map(|layer| KeySpec::Layer {
            layer,
            activation: LayerActivation::Momentary,
        }),
        "to" => layer(0).map(|layer| KeySpec::Layer {
            layer,
            activation: LayerActivation::To,
        }),
        "to_slow" => layer(0).map(|layer| {
            KeySpec::Custom(CustomBinding {
                kind: CustomKind::User,
                id: 0,
                name: Some(crate::pers::trackball::SLOW_LAYER_KEY.to_string()),
                param1: Some(CustomParam::Layer(layer)),
                param2: None,
            })
        }),
        "tog" => layer(0).map(|layer| KeySpec::Layer {
            layer,
            activation: LayerActivation::Toggle,
        }),
        "sl" => layer(0).map(|layer| KeySpec::Layer {
            layer,
            activation: LayerActivation::Sticky,
        }),
        "lt" => layer(0)
            .zip(p(1).and_then(key_press))
            .map(|(layer, (tap, tap_modifiers))| KeySpec::LayerTap {
                layer,
                tap,
                tap_modifiers,
            }),
        "mt" => p(0)
            .and_then(zmk_keys::modifier_mask)
            .zip(p(1).and_then(key_press))
            .map(|(hold, (tap, tap_modifiers))| KeySpec::ModTap {
                hold: Modifiers::from_hid_mask(hold),
                tap,
                tap_modifiers,
            }),
        "sk" => p(0).and_then(|expr| match zmk_keys::modifier_mask(expr) {
            Some(mask) => Some(KeySpec::StickyKey {
                key: None,
                modifiers: Modifiers::from_hid_mask(mask),
            }),
            None => key_press(expr).map(|(key, modifiers)| KeySpec::StickyKey {
                key: Some(key),
                modifiers,
            }),
        }),
        "mkp" => p(0).map(|button| {
            KeySpec::Mouse(MouseAction::Press(match button {
                "MB1" | "LCLK" => MouseButton::Left,
                "MB2" | "RCLK" => MouseButton::Right,
                "MB3" | "MCLK" => MouseButton::Middle,
                "MB4" => MouseButton::Button4,
                "MB5" => MouseButton::Button5,
                _ => MouseButton::Other(0),
            }))
        }),
        "bt" => p(0).and_then(|cmd| {
            let index = p(1).and_then(|v| v.parse::<u8>().ok()).unwrap_or(0);
            Some(KeySpec::Bluetooth(match cmd {
                "BT_CLR" => BluetoothAction::Clear,
                "BT_CLR_ALL" => BluetoothAction::ClearAll,
                "BT_NXT" => BluetoothAction::Next,
                "BT_PRV" => BluetoothAction::Prev,
                "BT_SEL" => BluetoothAction::Select(index),
                "BT_DISC" => BluetoothAction::Disconnect(index),
                _ => return None,
            }))
        }),
        "out" => p(0).and_then(|cmd| {
            Some(KeySpec::Output(match cmd {
                "OUT_TOG" => OutputTarget::Toggle,
                "OUT_USB" => OutputTarget::Usb,
                "OUT_BLE" => OutputTarget::Ble,
                _ => return None,
            }))
        }),
        "rgb_ug" => p(0).and_then(|cmd| {
            let action = match cmd {
                "RGB_TOG" => RgbAction::Toggle,
                "RGB_ON" => RgbAction::On,
                "RGB_OFF" => RgbAction::Off,
                "RGB_HUI" => RgbAction::HueInc,
                "RGB_HUD" => RgbAction::HueDec,
                "RGB_SAI" => RgbAction::SatInc,
                "RGB_SAD" => RgbAction::SatDec,
                "RGB_BRI" => RgbAction::BrightInc,
                "RGB_BRD" => RgbAction::BrightDec,
                "RGB_SPI" => RgbAction::SpeedInc,
                "RGB_SPD" => RgbAction::SpeedDec,
                "RGB_EFF" => RgbAction::EffectInc,
                "RGB_EFR" => RgbAction::EffectDec,
                _ if cmd.starts_with("RGB_COLOR_HSB") => RgbAction::Color,
                _ => return None,
            };
            Some(KeySpec::Lighting(LightingAction::Rgb(action)))
        }),
        "bootloader" => Some(KeySpec::Power(PowerAction::Bootloader)),
        "sys_reset" => Some(KeySpec::Power(PowerAction::Reset)),
        "soft_off" => Some(KeySpec::Power(PowerAction::SoftOff)),
        "studio_unlock" => Some(KeySpec::Power(PowerAction::UnlockKeymap)),
        "caps_word" => Some(KeySpec::CapsWord),
        "key_repeat" => Some(KeySpec::KeyRepeat),
        "gresc" => Some(KeySpec::GraveEscape),
        _ => None,
    };
    spec.unwrap_or_else(fallback)
}

/// Parses the `keys` of the first `zmk,physical-layout` node into KeyPeek keys.
///
/// Key `i` gets matrix coordinate `(0, i)`, matching ZMK's 1xN position addressing.
pub fn parse_physical_layout(src: &str) -> Result<Vec<Key>, String> {
    let text = strip_comments(src);
    let node = node_body_by_compatible(&text, "zmk,physical-layout")
        .ok_or_else(|| "No zmk,physical-layout node found".to_string())?;
    let cells =
        cell_property(node, "keys").ok_or_else(|| "Physical layout has no keys".to_string())?;

    let mut keys = Vec::new();
    for entry in cells.split('<').skip(1) {
        let entry = entry.split('>').next().unwrap_or("");
        let numbers: Vec<i32> = entry
            .split_whitespace()
            .skip(1) // &key_physical_attrs
            .map(|token| {
                token
                    .trim_matches(|c| c == '(' || c == ')')
                    .parse::<i32>()
                    .map_err(|_| format!("Bad number '{token}' in physical layout"))
            })
            .collect::<Result<_, _>>()?;
        let [w, h, x, y, rot, rx, ry] = numbers[..] else {
            return Err(format!(
                "Physical layout key {} needs 7 values, found {}",
                keys.len(),
                numbers.len()
            ));
        };

        let (w, h) = (w as f32 / 100.0, h as f32 / 100.0);
        let angle_deg = rot as f32 / 100.0;
        // Same convention as the live ZMK path: a zero pivot means "the key's own corner".
        let pivot_x = if rx == 0 { x } else { rx } as f32 / 100.0;
        let pivot_y = if ry == 0 { y } else { ry } as f32 / 100.0;
        let (x, y) = flattened_top_left_after_center_rotation(
            x as f32 / 100.0,
            y as f32 / 100.0,
            w,
            h,
            angle_deg,
            pivot_x,
            pivot_y,
        );
        keys.push(Key {
            row: 0,
            col: keys.len(),
            x,
            y,
            w,
            h,
            r: angle_deg,
        });
    }

    if keys.is_empty() {
        return Err("Physical layout has no keys".to_string());
    }
    Ok(keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYMAP: &str = r#"
/ {
    macros {
        To1_macro: To1_macro {
            compatible = "zmk,behavior-macro";
            bindings = <&rgb_ug RGB_EFF &to 1>;
        };
    };
    keymap {
        compatible = "zmk,keymap";
        layer_0 {
            bindings = <
&kp ESC  &kp N1  &to 1 // comment &kp X
&mkp MB1 &rgb_ug RGB_COLOR_HSB(128, 100, 50) &To1_macro
            >;
            sensor-bindings = <&scroll &scroll>;
        };
        nav: layer_1 {
            display-name = "Nav";
            bindings = <&trans &none &bt BT_SEL 2 &mo 3 &lt 2 SPACE &mt LSHFT A>;
        };
        /* layer_2 { bindings = <&kp A>; }; */
    };
};
"#;

    #[test]
    fn parses_layers_in_order_and_skips_comments() {
        let layers = parse_keymap(KEYMAP).unwrap();
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[0].name, "layer_0");
        assert_eq!(layers[1].name, "Nav");
        assert_eq!(layers[0].bindings.len(), 6);
        assert_eq!(layers[1].bindings.len(), 6);
    }

    #[test]
    fn maps_behaviors_to_key_specs() {
        let layers = parse_keymap(KEYMAP).unwrap();
        let l0 = &layers[0].bindings;
        assert_eq!(
            l0[0],
            KeySpec::KeyPress {
                key: HidKey::keyboard(0x29),
                modifiers: Modifiers::default()
            }
        );
        assert_eq!(
            l0[2],
            KeySpec::Layer {
                layer: 1,
                activation: LayerActivation::To
            }
        );
        assert_eq!(l0[3], KeySpec::Mouse(MouseAction::Press(MouseButton::Left)));
        assert_eq!(
            l0[4],
            KeySpec::Lighting(LightingAction::Rgb(RgbAction::Color))
        );
        assert!(matches!(&l0[5], KeySpec::Custom(c) if c.name.as_deref() == Some("To1_macro")));

        let l1 = &layers[1].bindings;
        assert_eq!(l1[0], KeySpec::Transparent);
        assert_eq!(l1[1], KeySpec::None);
        assert_eq!(l1[2], KeySpec::Bluetooth(BluetoothAction::Select(2)));
        assert!(matches!(l1[4], KeySpec::LayerTap { layer: 2, .. }));
        assert!(matches!(l1[5], KeySpec::ModTap { hold, .. } if hold.shift));
    }

    #[test]
    fn unknown_key_name_falls_back_to_custom() {
        assert!(matches!(
            parse_binding("kp NOT_A_KEY"),
            KeySpec::Custom(c) if c.name.as_deref() == Some("kp NOT_A_KEY")
        ));
    }

    const LAYOUT: &str = r#"
/ {
    physical_layout_0: physical_layout_0 {
        compatible = "zmk,physical-layout";
        display-name = "default";
        keys  //                     w   h    x    y     rot    rx    ry
            = <&key_physical_attrs 100 100    0    0       0     0     0>
            , <&key_physical_attrs 100 150  100   50       0     0     0>
            , <&key_physical_attrs 100 100  300  400  (-1500)  350   450>
            ;
    };
};
"#;

    #[test]
    fn parses_physical_layout_positions() {
        let keys = parse_physical_layout(LAYOUT).unwrap();
        assert_eq!(keys.len(), 3);
        assert_eq!((keys[0].row, keys[0].col), (0, 0));
        assert_eq!((keys[1].x, keys[1].y, keys[1].h), (1.0, 0.5, 1.5));
        assert_eq!(keys[2].col, 2);
        assert_eq!(keys[2].r, -15.0);
        // Rotating around the key's own center leaves its position unchanged.
        assert!((keys[2].x - 3.0).abs() < 1e-4);
        assert!((keys[2].y - 4.0).abs() < 1e-4);
    }

    #[test]
    fn missing_nodes_are_errors() {
        assert!(parse_keymap("/ { };").is_err());
        assert!(parse_physical_layout("/ { };").is_err());
    }
}
