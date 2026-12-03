//! KeyPeek-Pers settings, stored in their own `pers.ini` next to upstream's `settings.ini`
//! so the upstream settings type stays untouched.

use super::hotkey::Hotkey;
use ini::Ini;
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const SECTION: &str = "pers";

/// When the overlay is on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayMode {
    /// Shown from startup on, including on the base layer.
    AlwaysOn,
    /// Upstream behavior: pops up on layer changes and fades out.
    Popup,
}

impl DisplayMode {
    pub const ALL: [Self; 2] = [Self::AlwaysOn, Self::Popup];
}

impl fmt::Display for DisplayMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::AlwaysOn => "Always on",
            Self::Popup => "Popup on layer change",
        })
    }
}

impl FromStr for DisplayMode {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "always_on" => Ok(Self::AlwaysOn),
            "popup" => Ok(Self::Popup),
            _ => Err(()),
        }
    }
}

impl DisplayMode {
    fn key(self) -> &'static str {
        match self {
            Self::AlwaysOn => "always_on",
            Self::Popup => "popup",
        }
    }
}

/// What the trackball does on a given layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackballMode {
    Pointer,
    Scroll,
    Precision,
}

impl TrackballMode {
    pub const ALL: [Self; 3] = [Self::Pointer, Self::Scroll, Self::Precision];

    fn key(self) -> &'static str {
        match self {
            Self::Pointer => "pointer",
            Self::Scroll => "scroll",
            Self::Precision => "precision",
        }
    }
}

impl fmt::Display for TrackballMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Pointer => "Pointer",
            Self::Scroll => "Scroll",
            Self::Precision => "Precision",
        })
    }
}

impl FromStr for TrackballMode {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|mode| mode.key() == value)
            .ok_or(())
    }
}

/// Parses `x,y` into a finite point.
fn parse_point(value: &str) -> Option<(f32, f32)> {
    let (x, y) = value.split_once(',')?;
    let (x, y) = (x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?);
    (x.is_finite() && y.is_finite()).then_some((x, y))
}

#[derive(Clone, Debug, PartialEq)]
pub struct PersSettings {
    pub display_mode: DisplayMode,
    pub toggle_hotkey: Hotkey,
    /// Layer -> trackball mode. Layers not listed are `Pointer`.
    pub trackball_modes: BTreeMap<u8, TrackballMode>,
    pub show_trackball: bool,
    /// Center of the trackball indicator in key units from the overlay's top-left corner.
    pub trackball_position: (f32, f32),
    pub show_ime: bool,
    pub show_battery: bool,
    pub show_modifiers: bool,
    /// Battery percentage at or below which the warning color is used.
    pub battery_low_percent: u8,
    /// Overlay opacity, 0.1..=1.0.
    pub opacity: f32,
    /// Overlay top-left corner in screen points when dragged to a custom spot.
    pub custom_position: Option<(f32, f32)>,
    /// Monitor index the overlay window covers; `None` keeps the default monitor.
    pub monitor: Option<usize>,
    /// Connect to `last_device` at startup and skip the settings window.
    pub autoconnect: bool,
    /// Display name of the device connected most recently.
    pub last_device: Option<String>,
}

impl Default for PersSettings {
    fn default() -> Self {
        Self {
            display_mode: DisplayMode::AlwaysOn,
            toggle_hotkey: Hotkey::default(),
            // Matches `scroll-layers = <1>` of the trackball in the firmware.
            trackball_modes: BTreeMap::from([(1, TrackballMode::Scroll)]),
            show_trackball: true,
            // Right thumb area of the Charybdis 4x6 layout in the firmware repository.
            trackball_position: (11.75, 5.25),
            show_ime: true,
            show_battery: true,
            show_modifiers: true,
            battery_low_percent: 20,
            opacity: 1.0,
            custom_position: None,
            monitor: None,
            autoconnect: true,
            last_device: None,
        }
    }
}

impl PersSettings {
    pub const MIN_OPACITY: f32 = 0.1;

    pub fn trackball_mode(&self, layer: u8) -> TrackballMode {
        self.trackball_modes
            .get(&layer)
            .copied()
            .unwrap_or(TrackballMode::Pointer)
    }

    /// Sets the mode for `layer`; `Pointer` is the default and is not stored.
    pub fn set_trackball_mode(&mut self, layer: u8, mode: TrackballMode) {
        if mode == TrackballMode::Pointer {
            self.trackball_modes.remove(&layer);
        } else {
            self.trackball_modes.insert(layer, mode);
        }
    }

    pub fn to_ini(&self) -> Ini {
        let mut conf = Ini::new();
        let mut section = conf.with_section(Some(SECTION));
        section.set("display_mode", self.display_mode.key());
        section.set("toggle_hotkey", self.toggle_hotkey.to_string());
        let modes: Vec<String> = self
            .trackball_modes
            .iter()
            .map(|(layer, mode)| format!("{layer}:{}", mode.key()))
            .collect();
        section.set("trackball_modes", modes.join(","));
        section.set("show_trackball", self.show_trackball.to_string());
        section.set(
            "trackball_position",
            format!(
                "{},{}",
                self.trackball_position.0, self.trackball_position.1
            ),
        );
        section.set("show_ime", self.show_ime.to_string());
        section.set("show_battery", self.show_battery.to_string());
        section.set("show_modifiers", self.show_modifiers.to_string());
        section.set("battery_low_percent", self.battery_low_percent.to_string());
        section.set("opacity", self.opacity.to_string());
        if let Some((x, y)) = self.custom_position {
            section.set("custom_position", format!("{x},{y}"));
        }
        if let Some(monitor) = self.monitor {
            section.set("monitor", monitor.to_string());
        }
        section.set("autoconnect", self.autoconnect.to_string());
        if let Some(device) = &self.last_device {
            section.set("last_device", device.as_str());
        }
        conf
    }

    /// Reads settings, keeping the default for every missing or malformed value.
    pub fn from_ini(conf: &Ini) -> Self {
        let mut s = Self::default();
        let Some(section) = conf.section(Some(SECTION)) else {
            return s;
        };
        fn parsed<T: FromStr>(value: Option<&str>, target: &mut T) {
            if let Some(parsed) = value.and_then(|v| v.trim().parse().ok()) {
                *target = parsed;
            }
        }
        parsed(section.get("display_mode"), &mut s.display_mode);
        parsed(section.get("toggle_hotkey"), &mut s.toggle_hotkey);
        if let Some(value) = section.get("trackball_modes") {
            s.trackball_modes = value
                .split(',')
                .filter_map(|entry| {
                    let (layer, mode) = entry.trim().split_once(':')?;
                    Some((layer.parse().ok()?, mode.parse().ok()?))
                })
                .collect();
        }
        parsed(section.get("show_trackball"), &mut s.show_trackball);
        if let Some(position) = section.get("trackball_position").and_then(parse_point) {
            s.trackball_position = position;
        }
        parsed(section.get("show_ime"), &mut s.show_ime);
        parsed(section.get("show_battery"), &mut s.show_battery);
        parsed(section.get("show_modifiers"), &mut s.show_modifiers);
        parsed(
            section.get("battery_low_percent"),
            &mut s.battery_low_percent,
        );
        s.battery_low_percent = s.battery_low_percent.min(100);
        parsed(section.get("opacity"), &mut s.opacity);
        s.opacity = if s.opacity.is_finite() {
            s.opacity.clamp(Self::MIN_OPACITY, 1.0)
        } else {
            1.0
        };
        s.custom_position = section.get("custom_position").and_then(parse_point);
        s.monitor = section.get("monitor").and_then(|v| v.trim().parse().ok());
        parsed(section.get("autoconnect"), &mut s.autoconnect);
        s.last_device = section
            .get("last_device")
            .map(str::to_string)
            .filter(|name| !name.is_empty());
        s
    }

    /// `pers.ini` in the same directory as upstream's settings file.
    pub fn default_path() -> Option<PathBuf> {
        crate::settings::FileSettingsStore::default_config_path()
            .and_then(|path| path.parent().map(|dir| dir.join("pers.ini")))
    }

    pub fn load_from(path: &Path) -> Self {
        Ini::load_from_file(path)
            .map(|conf| Self::from_ini(&conf))
            .unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        self.to_ini().write_to_file(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(settings: &PersSettings) -> PersSettings {
        let mut buf = Vec::new();
        settings.to_ini().write_to(&mut buf).unwrap();
        let conf = Ini::load_from_str(&String::from_utf8(buf).unwrap()).unwrap();
        PersSettings::from_ini(&conf)
    }

    #[test]
    fn defaults_match_the_spec() {
        let s = PersSettings::default();
        assert_eq!(s.display_mode, DisplayMode::AlwaysOn);
        assert_eq!(s.toggle_hotkey.to_string(), "F13");
        assert_eq!(s.trackball_mode(0), TrackballMode::Pointer);
        assert_eq!(s.trackball_mode(1), TrackballMode::Scroll);
    }

    #[test]
    fn ini_round_trip_keeps_every_field() {
        let mut s = PersSettings {
            display_mode: DisplayMode::Popup,
            toggle_hotkey: "Ctrl+Alt+K".parse().unwrap(),
            show_trackball: false,
            trackball_position: (10.5, 4.75),
            show_ime: false,
            show_battery: false,
            show_modifiers: false,
            battery_low_percent: 35,
            opacity: 0.6,
            custom_position: Some((120.5, 48.0)),
            monitor: Some(1),
            autoconnect: false,
            last_device: Some("XI-MK1_2 (ZMK BLE, 1D50:615E)".to_string()),
            ..Default::default()
        };
        s.set_trackball_mode(1, TrackballMode::Pointer);
        s.set_trackball_mode(2, TrackballMode::Precision);
        s.set_trackball_mode(3, TrackballMode::Scroll);
        assert_eq!(round_trip(&s), s);
        assert_eq!(
            round_trip(&PersSettings::default()),
            PersSettings::default()
        );
    }

    #[test]
    fn malformed_values_fall_back_to_defaults() {
        let conf = Ini::load_from_str(
            "[pers]\ndisplay_mode=sideways\ntoggle_hotkey=Banana\nopacity=7\n\
             battery_low_percent=250\ntrackball_modes=1:scroll,x:y,2:nope\ncustom_position=abc\n",
        )
        .unwrap();
        let s = PersSettings::from_ini(&conf);
        assert_eq!(s.display_mode, DisplayMode::AlwaysOn);
        assert_eq!(s.toggle_hotkey, Hotkey::default());
        assert_eq!(s.opacity, 1.0);
        // 250 is a valid number, so it is clamped to 100 rather than replaced.
        assert_eq!(s.battery_low_percent, 100);
        assert_eq!(s.trackball_modes.len(), 1);
        assert_eq!(s.custom_position, None);
    }

    #[test]
    fn missing_section_gives_defaults() {
        let conf = Ini::load_from_str("[settings]\nsize=60\n").unwrap();
        assert_eq!(PersSettings::from_ini(&conf), PersSettings::default());
    }

    #[test]
    fn file_round_trip() {
        let dir = std::env::temp_dir().join(format!("keypeek_pers_test_{}", std::process::id()));
        let path = dir.join("pers.ini");
        let s = PersSettings {
            opacity: 0.5,
            ..Default::default()
        };
        s.save_to(&path).unwrap();
        assert_eq!(PersSettings::load_from(&path), s);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
