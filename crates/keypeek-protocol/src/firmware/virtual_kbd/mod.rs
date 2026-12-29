//! KeyPeek-Pers: virtual keyboard for developing without hardware.
//!
//! Reads the keymap and physical layout straight from a ZMK config directory (the same
//! files the firmware is built from) and exposes them as a connectable device. Layer
//! changes and key presses are injected through [`controller`].

pub mod dts;
pub mod zmk_keys;

use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};

use crate::device_discovery::{DeviceDriverScanner, DiscoveredDevice, DiscoveryContext};
use crate::firmware::zmk::{ZmkEditorProfile, ZmkKeyPresenter};
use crate::firmware::FirmwareBundle;
use crate::pers::trackball::{self, TrackballState};
use crate::protocols::{
    ConnectionSpec, DeviceError, DeviceEvent, EventSubscription, KeyboardProtocol, StopSignal,
};
use keypeek_core::keymap_editor::EditorProfile;
use keypeek_core::{
    KeyPresenter, KeySpec, KeyboardDefinition, KeyboardLayout, KeymapSnapshot, LayerActivation,
    LayerInfo,
};

/// Overrides where the ZMK config directory is looked up.
pub const CONFIG_DIR_ENV: &str = "KEYPEEK_PERS_ZMK_CONFIG";
/// Location of the firmware checkout next to this repository (personal build layout).
const DEFAULT_CONFIG_DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../zmk-for-charybdis/config"
);
/// Development aid: bitmask of layers that are active right after connecting (e.g. `2` = layer 1).
pub const INITIAL_LAYERS_ENV: &str = "KEYPEEK_PERS_VIRTUAL_LAYERS";
/// Development aid: battery levels right after connecting, as `right,left` (e.g. `92,15`).
pub const INITIAL_BATTERY_ENV: &str = "KEYPEEK_PERS_VIRTUAL_BATTERY";
/// Same as the firmware's tapping term of the "layer / slow trackball" key.
const SLOW_KEY_TAPPING_TERM: std::time::Duration = std::time::Duration::from_millis(200);
const LAYOUT_NAME: &str = "Charybdis 4x6";
pub const DRIVER_ID: &str = "virtual";

/// Resolves the ZMK config directory: environment override first, then the default checkout.
pub fn config_dir() -> PathBuf {
    std::env::var_os(CONFIG_DIR_ENV)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_CONFIG_DIR))
}

fn first_file_with_extension(dir: &Path, extension: &str) -> Option<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == extension))
        .collect();
    files.sort();
    files.into_iter().next()
}

/// Finds the first `.dtsi`/`.overlay` under `boards/shields` that defines a physical layout.
fn find_physical_layout_source(config: &Path) -> Option<String> {
    let shields = std::fs::read_dir(config.join("boards").join("shields")).ok()?;
    let mut candidates = Vec::new();
    for shield in shields.filter_map(Result::ok) {
        if let Ok(files) = std::fs::read_dir(shield.path()) {
            candidates.extend(files.filter_map(Result::ok).map(|f| f.path()).filter(|p| {
                p.extension()
                    .is_some_and(|ext| ext == "dtsi" || ext == "overlay")
            }));
        }
    }
    candidates.sort();
    candidates
        .into_iter()
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .find(|text| text.contains("zmk,physical-layout"))
}

/// Keymap and geometry loaded from firmware sources.
#[derive(Clone)]
pub struct VirtualKeyboardData {
    pub definition: KeyboardDefinition,
    pub snapshot: KeymapSnapshot,
}

impl VirtualKeyboardData {
    /// Builds the data from keymap and physical-layout source text.
    pub fn from_sources(keymap_src: &str, layout_src: &str) -> Result<Self, String> {
        let keys = dts::parse_physical_layout(layout_src)?;
        let layers = dts::parse_keymap(keymap_src)?;
        let key_count = keys.len();

        let mut infos = Vec::with_capacity(layers.len());
        let mut actions = Vec::with_capacity(layers.len());
        for (index, layer) in layers.into_iter().enumerate() {
            if layer.bindings.len() != key_count {
                return Err(format!(
                    "Layer {index} ('{}') has {} bindings but the physical layout has {key_count} keys",
                    layer.name,
                    layer.bindings.len()
                ));
            }
            infos.push(LayerInfo {
                id: index as u32,
                name: Some(layer.name),
            });
            actions.push(vec![layer.bindings.into_iter().map(Some).collect()]);
        }

        Ok(Self {
            definition: KeyboardDefinition {
                vid: 0,
                pid: 0,
                rows: 1,
                cols: key_count,
                layouts: vec![KeyboardLayout {
                    name: LAYOUT_NAME.to_string(),
                    keys,
                }],
            },
            snapshot: KeymapSnapshot {
                layers: infos,
                actions,
            },
        })
    }

    /// Loads the data from a ZMK config directory.
    pub fn load(config: &Path) -> Result<Self, String> {
        let keymap_path = first_file_with_extension(config, "keymap")
            .ok_or_else(|| format!("No .keymap file in {}", config.display()))?;
        let keymap_src = std::fs::read_to_string(&keymap_path)
            .map_err(|e| format!("Failed to read {}: {e}", keymap_path.display()))?;
        let layout_src = find_physical_layout_source(config).ok_or_else(|| {
            format!(
                "No zmk,physical-layout found under {}",
                config.join("boards").join("shields").display()
            )
        })?;
        Self::from_sources(&keymap_src, &layout_src)
    }

    fn binding(&self, layer: usize, position: usize) -> Option<&KeySpec> {
        self.snapshot
            .actions
            .get(layer)?
            .first()?
            .get(position)?
            .as_ref()
    }

    /// The binding a press at `position` resolves to: highest active layer first,
    /// falling through transparent slots.
    fn effective_binding(&self, active_layers: u32, position: usize) -> Option<&KeySpec> {
        (0..self.snapshot.layers.len())
            .rev()
            .filter(|layer| *layer == 0 || active_layers & (1 << layer) != 0)
            .filter_map(|layer| self.binding(layer, position))
            .find(|spec| !matches!(spec, KeySpec::Transparent))
    }
}

/// Simulated firmware state: which layers are on and which keys are held.
struct VirtualState {
    data: VirtualKeyboardData,
    /// Bitmask of active layers, excluding the always-on default layer 0.
    active_layers: u32,
    /// Momentary layer held by each pressed position.
    held_layers: Vec<Option<u8>>,
    pressed: Vec<bool>,
    /// Held "layer / slow trackball" key: position, layer and time of the press.
    slow_key: Option<(usize, u8, std::time::Instant)>,
    event_tx: Option<mpsc::Sender<DeviceEvent>>,
}

impl VirtualState {
    fn new(data: VirtualKeyboardData) -> Self {
        let key_count = data.definition.cols;
        Self {
            data,
            active_layers: 0,
            held_layers: vec![None; key_count],
            pressed: vec![false; key_count],
            slow_key: None,
            event_tx: None,
        }
    }

    fn send(&self, event: DeviceEvent) {
        if let Some(tx) = &self.event_tx {
            let _ = tx.send(event);
        }
    }

    fn send_layers(&self) {
        self.send(DeviceEvent::LayersChanged {
            active_layers: self.active_layers | 1,
            default_layers: 1,
        });
    }

    fn set_layers(&mut self, mask: u32) {
        self.active_layers = mask & !1;
        self.send_layers();
    }

    /// Ends slow mode the way the firmware does: within the tapping term the layer switches,
    /// while layers whose key is still held stay on.
    fn finish_slow_key(&mut self) -> bool {
        let Some((_, layer, pressed_at)) = self.slow_key.take() else {
            return false;
        };
        Self::report_slow(false);
        let tapped = pressed_at.elapsed() < SLOW_KEY_TAPPING_TERM;
        if tapped {
            let held = self
                .held_layers
                .iter()
                .flatten()
                .fold(0u32, |mask, held| mask | (1 << held));
            self.active_layers = (held | (1u32 << layer)) & !1;
        }
        tapped
    }

    fn report_slow(slow: bool) {
        if let Some(state) = trackball::state() {
            trackball::set_state(TrackballState { slow, ..state });
        }
    }

    /// Applies a key transition the way the firmware would: reports the key event
    /// and runs layer behaviors bound to that position.
    fn set_key(&mut self, position: usize, pressed: bool) {
        if position >= self.pressed.len() || self.pressed[position] == pressed {
            return;
        }
        self.pressed[position] = pressed;

        let mut layers_changed = false;
        let ends_slow_key = self.slow_key.is_some_and(|(held, _, pressed_at)| {
            (!pressed && held == position)
                || (pressed && pressed_at.elapsed() < SLOW_KEY_TAPPING_TERM)
        });
        if ends_slow_key {
            layers_changed = self.finish_slow_key();
        }
        if pressed {
            let binding = self
                .data
                .effective_binding(self.active_layers, position)
                .cloned();
            let hold_layer = match binding {
                Some(KeySpec::Layer { layer, activation }) => match activation {
                    LayerActivation::Momentary | LayerActivation::LayerMod(_) => Some(layer),
                    LayerActivation::To => {
                        self.active_layers = (1u32 << layer) & !1;
                        layers_changed = true;
                        None
                    }
                    LayerActivation::Toggle | LayerActivation::TapToggle => {
                        self.active_layers ^= (1u32 << layer) & !1;
                        layers_changed = true;
                        None
                    }
                    _ => None,
                },
                Some(KeySpec::LayerTap { layer, .. }) => Some(layer),
                Some(KeySpec::Custom(binding)) => {
                    if let Some(KeySpec::Layer { layer, .. }) = trackball::legend_spec(&binding) {
                        self.slow_key = Some((position, layer, std::time::Instant::now()));
                        Self::report_slow(true);
                    }
                    None
                }
                _ => None,
            };
            if let Some(layer) = hold_layer {
                self.held_layers[position] = Some(layer);
                self.active_layers |= (1u32 << layer) & !1;
                layers_changed = true;
            }
        } else if let Some(layer) = self.held_layers[position].take() {
            let still_held = self.held_layers.contains(&Some(layer));
            if !still_held {
                self.active_layers &= !(1u32 << layer);
                layers_changed = true;
            }
        }

        self.send(DeviceEvent::KeyPressed {
            row: 0,
            col: position,
            pressed,
        });
        if layers_changed {
            self.send_layers();
        }
    }
}

/// The currently connected virtual keyboard, if any.
static ACTIVE: Mutex<Option<Arc<Mutex<VirtualState>>>> = Mutex::new(None);

/// Handle for driving the connected virtual keyboard from the UI.
#[derive(Clone)]
pub struct VirtualController {
    state: Arc<Mutex<VirtualState>>,
}

/// Returns a controller while a virtual keyboard is connected.
pub fn controller() -> Option<VirtualController> {
    ACTIVE
        .lock()
        .unwrap()
        .as_ref()
        .map(|state| VirtualController {
            state: Arc::clone(state),
        })
}

impl VirtualController {
    pub fn layer_names(&self) -> Vec<String> {
        let state = self.state.lock().unwrap();
        state
            .data
            .snapshot
            .layers
            .iter()
            .enumerate()
            .map(|(index, layer)| layer.short_name(index).into_owned())
            .collect()
    }

    pub fn key_count(&self) -> usize {
        self.state.lock().unwrap().pressed.len()
    }

    /// Bitmask of active layers, excluding the default layer 0.
    pub fn active_layers(&self) -> u32 {
        self.state.lock().unwrap().active_layers
    }

    pub fn is_pressed(&self, position: usize) -> bool {
        self.state
            .lock()
            .unwrap()
            .pressed
            .get(position)
            .copied()
            .unwrap_or(false)
    }

    /// Replaces the active layer set (bit 0 is ignored; layer 0 is always on).
    pub fn set_layers(&self, mask: u32) {
        self.state.lock().unwrap().set_layers(mask);
    }

    /// Presses or releases the key at `position`, running its layer behavior.
    pub fn set_key(&self, position: usize, pressed: bool) {
        self.state.lock().unwrap().set_key(position, pressed);
    }

    /// Reports battery levels the way the firmware module would (`None` = not known).
    pub fn set_battery(&self, right: Option<u8>, left: Option<u8>) {
        crate::pers::battery::set_levels(crate::pers::battery::BatteryLevels {
            central: right,
            peripheral: left,
        });
    }

    /// Presses the key and releases it shortly after.
    pub fn tap_key(&self, position: usize) {
        self.set_key(position, true);
        let controller = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(120));
            controller.set_key(position, false);
        });
    }
}

pub struct VirtualProtocol {
    state: Arc<Mutex<VirtualState>>,
    definition: KeyboardDefinition,
}

impl VirtualProtocol {
    pub fn new(data: VirtualKeyboardData) -> Self {
        let definition = data.definition.clone();
        Self {
            state: Arc::new(Mutex::new(VirtualState::new(data))),
            definition,
        }
    }

    pub fn controller(&self) -> VirtualController {
        VirtualController {
            state: Arc::clone(&self.state),
        }
    }
}

impl KeyboardProtocol for VirtualProtocol {
    fn get_layout_definition(&self) -> &KeyboardDefinition {
        &self.definition
    }

    fn read_keymap(&self) -> Result<KeymapSnapshot, DeviceError> {
        Ok(self.state.lock().unwrap().data.snapshot.clone())
    }

    fn subscribe_events(&mut self) -> Result<EventSubscription, DeviceError> {
        let (tx, rx) = mpsc::channel();
        {
            let mut state = self.state.lock().unwrap();
            state.event_tx = Some(tx);
            let initial_layers = std::env::var(INITIAL_LAYERS_ENV)
                .ok()
                .and_then(|value| value.trim().parse::<u32>().ok());
            if let Some(mask) = initial_layers {
                state.set_layers(mask);
            }
        }
        let initial_battery = std::env::var(INITIAL_BATTERY_ENV).ok().and_then(|value| {
            let (right, left) = value.split_once(',')?;
            Some((right.trim().parse().ok()?, left.trim().parse().ok()?))
        });
        self.controller().set_battery(
            initial_battery.map(|(right, _): (u8, u8)| right),
            initial_battery.map(|(_, left)| left),
        );
        trackball::reset();
        trackball::set_state(TrackballState {
            speeds: trackball::Speeds::default(),
            slow: false,
            sensor_cpi: 3200,
        });
        *ACTIVE.lock().unwrap() = Some(Arc::clone(&self.state));
        Ok(EventSubscription::new(rx, StopSignal::new()))
    }

    fn disconnect(&mut self) {
        self.state.lock().unwrap().event_tx = None;
        let mut active = ACTIVE.lock().unwrap();
        if active
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, &self.state))
        {
            *active = None;
        }
    }
}

impl Drop for VirtualProtocol {
    fn drop(&mut self) {
        self.disconnect();
    }
}

struct VirtualScanner;

impl DeviceDriverScanner for VirtualScanner {
    fn scan(&self, _ctx: &mut DiscoveryContext) -> Vec<DiscoveredDevice> {
        let config = config_dir();
        if first_file_with_extension(&config, "keymap").is_none() {
            return Vec::new();
        }
        vec![DiscoveredDevice {
            base_name: "Virtual Charybdis".to_string(),
            vid: 0,
            pid: 0,
            driver_id: DRIVER_ID,
            protocol_label: "Virtual",
            requires_layout_file: false,
            spec: ConnectionSpec::Virtual {
                config_dir: config.to_string_lossy().into_owned(),
            },
        }]
    }
}

pub struct VirtualBundle;

impl FirmwareBundle for VirtualBundle {
    fn create_presenter(&self) -> Arc<dyn KeyPresenter> {
        Arc::new(ZmkKeyPresenter)
    }

    fn create_profile(&self) -> Arc<dyn EditorProfile> {
        Arc::new(ZmkEditorProfile)
    }

    fn scanners(&self) -> Vec<Box<dyn DeviceDriverScanner>> {
        vec![Box::new(VirtualScanner)]
    }

    fn connect(&self, spec: &ConnectionSpec) -> Result<Box<dyn KeyboardProtocol>, DeviceError> {
        match spec {
            ConnectionSpec::Virtual { config_dir } => {
                let data = VirtualKeyboardData::load(Path::new(config_dir))
                    .map_err(DeviceError::Protocol)?;
                Ok(Box::new(VirtualProtocol::new(data)))
            }
            _ => Err(DeviceError::Unsupported(
                "Unsupported spec for the virtual keyboard".to_string(),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYOUT: &str = r#"
/ { pl: pl { compatible = "zmk,physical-layout";
    keys = <&key_physical_attrs 100 100 0 0 0 0 0>
         , <&key_physical_attrs 100 100 100 0 0 0 0>
         , <&key_physical_attrs 100 100 200 0 0 0 0>
         , <&key_physical_attrs 100 100 300 0 0 0 0>;
}; };"#;

    const KEYMAP: &str = r#"
/ { keymap { compatible = "zmk,keymap";
    base  { bindings = <&kp A   &to 1  &mo 2   &tog 2>; };
    mouse { bindings = <&trans  &to 0  &trans  &trans>; };
    fn    { bindings = <&kp F1  &trans &trans  &trans>; };
}; };"#;

    fn connected() -> (VirtualProtocol, EventSubscription, VirtualController) {
        let data = VirtualKeyboardData::from_sources(KEYMAP, LAYOUT).unwrap();
        let mut protocol = VirtualProtocol::new(data);
        let events = protocol.subscribe_events().unwrap();
        let controller = protocol.controller();
        (protocol, events, controller)
    }

    /// State of a keyboard whose key 1 is the "layer / slow trackball" key.
    fn slow_key_state() -> VirtualState {
        let keymap = KEYMAP
            .replace("&to 1", "&to_slow 1")
            .replace("&to 0", "&to_slow 0");
        VirtualState::new(VirtualKeyboardData::from_sources(&keymap, LAYOUT).unwrap())
    }

    fn make_held_long(state: &mut VirtualState) {
        state.slow_key.as_mut().unwrap().2 -= SLOW_KEY_TAPPING_TERM;
    }

    #[test]
    fn tapping_the_slow_key_switches_the_layer_on_release() {
        let mut state = slow_key_state();
        state.set_key(1, true);
        assert_eq!(state.active_layers, 0);
        state.set_key(1, false);
        assert_eq!(state.active_layers, 0b10);
        state.set_key(1, true);
        state.set_key(1, false);
        assert_eq!(state.active_layers, 0);
    }

    #[test]
    fn holding_the_slow_key_keeps_the_layer() {
        let mut state = slow_key_state();
        state.set_key(1, true);
        make_held_long(&mut state);
        // Another key, such as a mouse button, does not end slow mode.
        state.set_key(0, true);
        assert!(state.slow_key.is_some());
        state.set_key(0, false);
        state.set_key(1, false);
        assert_eq!(state.active_layers, 0);
        assert!(state.slow_key.is_none());
    }

    #[test]
    fn typing_right_after_the_slow_key_uses_the_new_layer() {
        let mut state = slow_key_state();
        state.set_key(1, true);
        state.set_key(0, true);
        assert_eq!(state.active_layers, 0b10);
        state.set_key(1, false);
        assert_eq!(state.active_layers, 0b10);
    }

    #[test]
    fn switching_the_layer_keeps_a_held_layer_on_top() {
        let mut state = slow_key_state();
        state.set_key(2, true); // hold layer 2
        for expected in [0b110, 0b100, 0b110] {
            state.set_key(1, true);
            state.set_key(1, false);
            assert_eq!(state.active_layers, expected);
        }
        state.set_key(2, false);
        assert_eq!(state.active_layers, 0b10);
    }

    fn drain(events: &EventSubscription) -> Vec<DeviceEvent> {
        events.try_iter().collect()
    }

    fn layers(active_layers: u32) -> DeviceEvent {
        DeviceEvent::LayersChanged {
            active_layers,
            default_layers: 1,
        }
    }

    fn key(col: usize, pressed: bool) -> DeviceEvent {
        DeviceEvent::KeyPressed {
            row: 0,
            col,
            pressed,
        }
    }

    #[test]
    fn builds_one_row_matrix_from_sources() {
        let data = VirtualKeyboardData::from_sources(KEYMAP, LAYOUT).unwrap();
        assert_eq!((data.definition.rows, data.definition.cols), (1, 4));
        assert_eq!(data.snapshot.layers.len(), 3);
        assert_eq!(data.snapshot.layers[1].name.as_deref(), Some("mouse"));
        assert_eq!(data.snapshot.actions[0][0].len(), 4);
    }

    /// Checks the real firmware checkout when it sits next to this repository.
    #[test]
    fn loads_the_charybdis_firmware_config_when_present() {
        let config = PathBuf::from(DEFAULT_CONFIG_DIR);
        if !config.exists() {
            return;
        }
        let data = VirtualKeyboardData::load(&config).unwrap();
        assert_eq!(data.definition.cols, 56);
        assert!(data.snapshot.layers.len() >= 2);
        // Every binding of the two layers in use resolves to something other than a raw fallback
        // unless it is a macro or an unsupported behavior; Base starts with Escape and F1 sits on the 1 key.
        assert!(matches!(
            data.binding(0, 0),
            Some(KeySpec::KeyPress { key, .. }) if key.id == 0x29
        ));
        assert!(matches!(
            data.binding(1, 1),
            Some(KeySpec::KeyPress { key, .. }) if key.id == 0x3A
        ));
    }

    #[test]
    fn binding_count_mismatch_is_an_error() {
        let keymap = r#"/ { keymap { compatible = "zmk,keymap"; l { bindings = <&kp A>; }; }; };"#;
        let err = VirtualKeyboardData::from_sources(keymap, LAYOUT)
            .err()
            .unwrap();
        assert!(err.contains("1 bindings"), "{err}");
    }

    #[test]
    fn plain_key_reports_press_and_release_only() {
        let (_protocol, events, controller) = connected();
        controller.set_key(0, true);
        controller.set_key(0, false);
        assert_eq!(drain(&events), vec![key(0, true), key(0, false)]);
    }

    #[test]
    fn to_layer_switches_and_stays() {
        let (_protocol, events, controller) = connected();
        controller.set_key(1, true);
        controller.set_key(1, false);
        assert_eq!(
            drain(&events),
            vec![key(1, true), layers(0b011), key(1, false)]
        );
        // On layer 1 the same position is `&to 0`.
        controller.set_key(1, true);
        assert_eq!(drain(&events), vec![key(1, true), layers(0b001)]);
    }

    #[test]
    fn momentary_layer_is_active_only_while_held() {
        let (_protocol, events, controller) = connected();
        controller.set_key(2, true);
        assert_eq!(controller.active_layers(), 0b100);
        controller.set_key(2, false);
        assert_eq!(controller.active_layers(), 0);
        assert_eq!(
            drain(&events),
            vec![key(2, true), layers(0b101), key(2, false), layers(0b001)]
        );
    }

    #[test]
    fn toggle_layer_flips_on_each_press() {
        let (_protocol, _events, controller) = connected();
        controller.set_key(3, true);
        controller.set_key(3, false);
        assert_eq!(controller.active_layers(), 0b100);
        controller.set_key(3, true);
        assert_eq!(controller.active_layers(), 0);
    }

    #[test]
    fn set_layers_ignores_default_layer_bit() {
        let (_protocol, events, controller) = connected();
        controller.set_layers(0b011);
        assert_eq!(controller.active_layers(), 0b010);
        assert_eq!(drain(&events), vec![layers(0b011)]);
    }

    /// End to end through the real `Keyboard`: injected events reach the overlay state.
    #[test]
    fn keyboard_follows_virtual_layer_and_key_events() {
        use crate::application::Keyboard;
        use crate::ui_wake::UiWake;
        use keypeek_core::OverlayConfig;
        use std::time::{Duration, Instant};

        let data = VirtualKeyboardData::from_sources(KEYMAP, LAYOUT).unwrap();
        let protocol = VirtualProtocol::new(data);
        let controller = protocol.controller();
        let keyboard = Keyboard::new(
            Box::new(protocol),
            LAYOUT_NAME.to_string(),
            OverlayConfig {
                timeout_ms: 2000,
                activation_delay_ms: 0,
                visible_layers: u32::MAX,
            },
            UiWake::new(Arc::new(|| ())),
            Arc::new(ZmkKeyPresenter),
        )
        .unwrap();

        let wait_for = |condition: &dyn Fn() -> bool| {
            let deadline = Instant::now() + Duration::from_secs(2);
            while !condition() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            condition()
        };

        controller.set_key(0, true);
        assert!(wait_for(&|| keyboard.is_key_pressed(0, 0)));
        controller.set_key(0, false);
        assert!(wait_for(&|| !keyboard.is_key_pressed(0, 0)));

        controller.set_key(1, true); // &to 1
        assert!(wait_for(&|| keyboard.layer_state() & 0b010 != 0));
        controller.set_layers(0);
        assert!(wait_for(&|| keyboard.layer_state() & 0b010 == 0));
    }

    /// Always-on mode on the base layer: upstream's popup is not showing, yet each press
    /// and each release must wake the UI, or the key highlight goes stale.
    #[test]
    fn key_events_on_the_base_layer_wake_an_always_on_overlay() {
        use crate::application::Keyboard;
        use crate::ui_wake::UiWake;
        use keypeek_core::OverlayConfig;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::{Duration, Instant};

        let protocol =
            VirtualProtocol::new(VirtualKeyboardData::from_sources(KEYMAP, LAYOUT).unwrap());
        let controller = protocol.controller();
        let wakes = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&wakes);
        let keyboard = Keyboard::new(
            Box::new(protocol),
            LAYOUT_NAME.to_string(),
            OverlayConfig {
                timeout_ms: 2000,
                activation_delay_ms: 0,
                visible_layers: u32::MAX,
            },
            UiWake::new(Arc::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
            })),
            Arc::new(ZmkKeyPresenter),
        )
        .unwrap();
        assert!(!keyboard.overlay_is_visible(web_time::Instant::now()));

        crate::pers::redraw::set_shown_without_popup(Arc::new(|| true));
        for (step, pressed) in [true, false, true, false].into_iter().enumerate() {
            controller.set_key(0, pressed);
            let deadline = Instant::now() + Duration::from_secs(2);
            while wakes.load(Ordering::SeqCst) <= step && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(wakes.load(Ordering::SeqCst), step + 1);
            assert_eq!(keyboard.is_key_pressed(0, 0), pressed);
        }
        crate::pers::redraw::set_shown_without_popup(Arc::new(|| false));
    }

    #[test]
    fn repeated_press_is_ignored() {
        let (_protocol, events, controller) = connected();
        controller.set_key(0, true);
        controller.set_key(0, true);
        assert_eq!(drain(&events), vec![key(0, true)]);
        assert!(controller.is_pressed(0));
    }
}
