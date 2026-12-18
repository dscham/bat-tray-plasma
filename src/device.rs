use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::config::{Config, DisplayMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeviceType {
    Unknown,
    LinePower,
    Battery,
    Ups,
    Monitor,
    Mouse,
    Keyboard,
    Pda,
    Phone,
    MediaPlayer,
    Tablet,
    Computer,
    GamingInput,
    Pen,
    Touchpad,
    Modem,
    Network,
    Headset,
    Speakers,
    Headphones,
    Video,
    OtherAudio,
    RemoteControl,
    Printer,
    Scanner,
    Camera,
    Wearables,
    Toy,
    BluetoothGeneric,
    Other(u32),
}

impl DeviceType {
    pub fn from_upower(value: u32) -> Self {
        match value {
            0 => Self::Unknown,
            1 => Self::LinePower,
            2 => Self::Battery,
            3 => Self::Ups,
            4 => Self::Monitor,
            5 => Self::Mouse,
            6 => Self::Keyboard,
            7 => Self::Pda,
            8 => Self::Phone,
            9 => Self::MediaPlayer,
            10 => Self::Tablet,
            11 => Self::Computer,
            12 => Self::GamingInput,
            13 => Self::Pen,
            14 => Self::Touchpad,
            15 => Self::Modem,
            16 => Self::Network,
            17 => Self::Headset,
            18 => Self::Speakers,
            19 => Self::Headphones,
            20 => Self::Video,
            21 => Self::OtherAudio,
            22 => Self::RemoteControl,
            23 => Self::Printer,
            24 => Self::Scanner,
            25 => Self::Camera,
            26 => Self::Wearables,
            27 => Self::Toy,
            28 => Self::BluetoothGeneric,
            other => Self::Other(other),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::LinePower => "AC Power",
            Self::Battery => "Battery",
            Self::Ups => "UPS",
            Self::Monitor => "Monitor",
            Self::Mouse => "Mouse",
            Self::Keyboard => "Keyboard",
            Self::Pda => "PDA",
            Self::Phone => "Phone",
            Self::MediaPlayer => "Media Player",
            Self::Tablet => "Tablet",
            Self::Computer => "Computer",
            Self::GamingInput => "Controller",
            Self::Pen => "Stylus",
            Self::Touchpad => "Touchpad",
            Self::Modem => "Modem",
            Self::Network => "Network Device",
            Self::Headset => "Headset",
            Self::Speakers => "Speakers",
            Self::Headphones => "Headphones",
            Self::Video => "Video Device",
            Self::OtherAudio => "Audio Device",
            Self::RemoteControl => "Remote",
            Self::Printer => "Printer",
            Self::Scanner => "Scanner",
            Self::Camera => "Camera",
            Self::Wearables => "Wearable",
            Self::Toy => "Toy",
            Self::BluetoothGeneric => "Bluetooth Device",
            Self::Other(_) => "Device",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BatteryState {
    Unknown,
    Charging,
    Discharging,
    Empty,
    FullyCharged,
    PendingCharge,
    PendingDischarge,
}

impl BatteryState {
    pub fn from_upower(value: u32) -> Self {
        match value {
            1 => Self::Charging,
            2 => Self::Discharging,
            3 => Self::Empty,
            4 => Self::FullyCharged,
            5 => Self::PendingCharge,
            6 => Self::PendingDischarge,
            _ => Self::Unknown,
        }
    }

    pub fn is_charging(self) -> bool {
        matches!(self, Self::Charging | Self::PendingCharge)
    }

    pub fn is_full(self) -> bool {
        matches!(self, Self::FullyCharged)
    }

    pub fn is_discharging(self) -> bool {
        matches!(
            self,
            Self::Discharging | Self::PendingDischarge | Self::Empty
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::Charging => "Charging",
            Self::Discharging => "Discharging",
            Self::Empty => "Empty",
            Self::FullyCharged => "Full",
            Self::PendingCharge => "Pending charge",
            Self::PendingDischarge => "Pending discharge",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WarningLevel {
    Unknown,
    None,
    Discharging,
    Low,
    Critical,
    Action,
}

impl WarningLevel {
    pub fn from_upower(value: u32) -> Self {
        match value {
            1 => Self::None,
            2 => Self::Discharging,
            3 => Self::Low,
            4 => Self::Critical,
            5 => Self::Action,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BatterySeverity {
    Empty,
    Normal,
    Charging,
    Low,
    Critical,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BatteryDevice {
    pub object_path: String,
    pub id: String,
    pub native_path: String,
    pub vendor: String,
    pub model: String,
    pub serial: String,
    pub device_type: DeviceType,
    pub power_supply: bool,
    pub is_present: bool,
    pub is_rechargeable: bool,
    pub percentage: f64,
    pub state: BatteryState,
    pub warning_level: WarningLevel,
    pub icon_name: String,
}

impl BatteryDevice {
    pub fn percentage_u8(&self) -> u8 {
        if !self.percentage.is_finite() {
            return 0;
        }
        self.percentage.clamp(0.0, 100.0).round() as u8
    }

    pub fn is_trackable(&self, include_system: bool) -> bool {
        if self.object_path.ends_with("/DisplayDevice") {
            return false;
        }
        if !self.is_present {
            return false;
        }
        if matches!(
            self.device_type,
            DeviceType::Unknown | DeviceType::LinePower
        ) {
            return false;
        }
        include_system || !self.power_supply
    }

    pub fn display_name(&self, aliases: &BTreeMap<String, String>) -> String {
        if let Some(alias) = aliases.get(&self.id) {
            let trimmed = alias.trim();
            if !trimmed.is_empty() {
                return trimmed.to_owned();
            }
        }

        let vendor = self.vendor.trim();
        let model = self.model.trim();
        match (!vendor.is_empty(), !model.is_empty()) {
            (true, true) => {
                if starts_with_ignore_ascii_case(model, vendor) {
                    model.to_owned()
                } else {
                    format!("{vendor} {model}")
                }
            }
            (false, true) => model.to_owned(),
            (true, false) => format!("{vendor} {}", self.device_type.label()),
            (false, false) => {
                let native = self.native_path.trim();
                if !native.is_empty() {
                    format!("{} ({native})", self.device_type.label())
                } else if !self.id.is_empty() {
                    self.id.clone()
                } else {
                    self.device_type.label().to_owned()
                }
            }
        }
    }

    pub fn severity(&self, low_threshold: u8, critical_threshold: u8) -> BatterySeverity {
        if self.state.is_charging() {
            return BatterySeverity::Charging;
        }
        let pct = self.percentage_u8();
        if self.state == BatteryState::Empty
            || matches!(
                self.warning_level,
                WarningLevel::Critical | WarningLevel::Action
            )
            || pct <= critical_threshold
        {
            BatterySeverity::Critical
        } else if self.warning_level == WarningLevel::Low || pct <= low_threshold {
            BatterySeverity::Low
        } else {
            BatterySeverity::Normal
        }
    }
}

pub fn derive_stable_id(serial: &str, native_path: &str, object_path: &str) -> String {
    let serial = serial.trim();
    if is_usable_serial(serial) {
        return serial.to_owned();
    }

    let native_path = native_path.trim();
    if !native_path.is_empty() {
        return native_path.to_owned();
    }

    let stripped = object_path
        .trim()
        .strip_prefix("/org/freedesktop/UPower/devices/")
        .unwrap_or(object_path.trim());
    stripped.to_owned()
}

fn is_usable_serial(serial: &str) -> bool {
    if serial.is_empty() {
        return false;
    }
    serial
        .chars()
        .any(|c| c.is_ascii_alphanumeric() && c != '0')
}

fn starts_with_ignore_ascii_case(haystack: &str, prefix: &str) -> bool {
    haystack
        .get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

fn cmp_by_name_and_id(
    a: &BatteryDevice,
    b: &BatteryDevice,
    aliases: &BTreeMap<String, String>,
) -> Ordering {
    let name_a = a.display_name(aliases).to_lowercase();
    let name_b = b.display_name(aliases).to_lowercase();
    name_a.cmp(&name_b).then_with(|| a.id.cmp(&b.id))
}

pub fn discovered_devices(all: &[BatteryDevice], config: &Config) -> Vec<BatteryDevice> {
    let mut devices: Vec<BatteryDevice> = all
        .iter()
        .filter(|dev| dev.is_trackable(config.include_system_batteries))
        .cloned()
        .collect();
    devices.sort_by(|a, b| cmp_by_name_and_id(a, b, &config.aliases));
    devices
}

pub fn visible_devices(all: &[BatteryDevice], config: &Config) -> Vec<BatteryDevice> {
    discovered_devices(all, config)
        .into_iter()
        .filter(|dev| !config.is_hidden(&dev.id))
        .collect()
}

pub fn select_lowest<'a>(
    visible: &'a [BatteryDevice],
    aliases: &BTreeMap<String, String>,
) -> Option<&'a BatteryDevice> {
    visible.iter().min_by(|a, b| {
        a.percentage_u8()
            .cmp(&b.percentage_u8())
            .then_with(|| a.state.is_charging().cmp(&b.state.is_charging()))
            .then_with(|| a.percentage.total_cmp(&b.percentage))
            .then_with(|| cmp_by_name_and_id(a, b, aliases))
    })
}

pub fn select_primary<'a>(
    visible: &'a [BatteryDevice],
    config: &Config,
) -> Option<&'a BatteryDevice> {
    if config.display_mode == DisplayMode::Pinned
        && let Some(pinned_id) = config.pinned_device.as_deref()
        && let Some(dev) = visible.iter().find(|d| d.id == pinned_id)
    {
        return Some(dev);
    }
    select_lowest(visible, &config.aliases)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TooltipContent {
    pub title: String,
    pub description: String,
}

pub fn format_tooltip(
    focused: Option<&BatteryDevice>,
    visible: &[BatteryDevice],
    config: &Config,
) -> TooltipContent {
    if visible.is_empty() {
        return TooltipContent {
            title: "Battery Monitor".to_owned(),
            description: "No active battery devices".to_owned(),
        };
    }

    let title = match focused {
        Some(dev) if visible.len() == 1 || config.display_mode == DisplayMode::PerDevice => {
            format!(
                "{} — {}%",
                dev.display_name(&config.aliases),
                dev.percentage_u8()
            )
        }
        Some(dev) if config.display_mode == DisplayMode::Pinned => {
            format!(
                "{} — {}% ({} devices)",
                dev.display_name(&config.aliases),
                dev.percentage_u8(),
                visible.len()
            )
        }
        _ => format!("Batteries ({} active)", visible.len()),
    };

    let lines: Vec<String> = visible
        .iter()
        .map(|dev| {
            let name = dev.display_name(&config.aliases);
            let pct = dev.percentage_u8();
            let state = dev.state.label();
            let is_focused = visible.len() > 1
                && focused.is_some_and(|f| f.id == dev.id)
                && matches!(
                    config.display_mode,
                    DisplayMode::Pinned | DisplayMode::PerDevice
                );
            if is_focused {
                format!("• {name}: {pct}% ({state})")
            } else {
                format!("{name}: {pct}% ({state})")
            }
        })
        .collect();

    TooltipContent {
        title,
        description: lines.join("\n"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_device(
        id: &str,
        model: &str,
        pct: f64,
        state: BatteryState,
        power_supply: bool,
    ) -> BatteryDevice {
        BatteryDevice {
            object_path: format!("/org/freedesktop/UPower/devices/{id}"),
            id: id.to_owned(),
            native_path: id.to_owned(),
            vendor: "Acme".to_owned(),
            model: model.to_owned(),
            serial: id.to_owned(),
            device_type: if power_supply {
                DeviceType::Battery
            } else {
                DeviceType::Mouse
            },
            power_supply,
            is_present: true,
            is_rechargeable: true,
            percentage: pct,
            state,
            warning_level: WarningLevel::None,
            icon_name: String::new(),
        }
    }

    #[test]
    fn stable_id_derivation_priority() {
        assert_eq!(
            derive_stable_id(
                "aa-bb-cc-dd",
                "hidpp_battery_0",
                "/org/freedesktop/UPower/devices/mouse_hidpp_battery_0"
            ),
            "aa-bb-cc-dd"
        );
        assert_eq!(
            derive_stable_id(
                "00-00-00-00",
                "hidpp_battery_0",
                "/org/freedesktop/UPower/devices/mouse_hidpp_battery_0"
            ),
            "hidpp_battery_0"
        );
        assert_eq!(
            derive_stable_id(
                "",
                "",
                "/org/freedesktop/UPower/devices/mouse_hidpp_battery_0"
            ),
            "mouse_hidpp_battery_0"
        );
    }

    #[test]
    fn display_name_avoids_duplicate_vendor_and_respects_alias() {
        let mut dev = sample_device(
            "mouse-1",
            "Acme Pro Mouse",
            80.0,
            BatteryState::Discharging,
            false,
        );
        let empty = BTreeMap::new();
        assert_eq!(dev.display_name(&empty), "Acme Pro Mouse");

        dev.model = "Pro Mouse".to_owned();
        assert_eq!(dev.display_name(&empty), "Acme Pro Mouse");

        let aliases = BTreeMap::from([("mouse-1".to_owned(), "Desk Mouse".to_owned())]);
        assert_eq!(dev.display_name(&aliases), "Desk Mouse");
    }

    #[test]
    fn filtering_excludes_system_display_line_power_and_hidden() {
        let mut display = sample_device(
            "DisplayDevice",
            "Display",
            0.0,
            BatteryState::Unknown,
            false,
        );
        display.object_path = "/org/freedesktop/UPower/devices/DisplayDevice".to_owned();

        let mut ac = sample_device("AC", "AC", 100.0, BatteryState::Unknown, true);
        ac.device_type = DeviceType::LinePower;

        let mut absent = sample_device("absent", "Gone", 50.0, BatteryState::Discharging, false);
        absent.is_present = false;

        let mouse = sample_device("m1", "Mouse", 75.0, BatteryState::Discharging, false);
        let kb = sample_device("k1", "Keyboard", 40.0, BatteryState::Discharging, false);
        let laptop = sample_device("BAT0", "Internal", 60.0, BatteryState::Discharging, true);

        let all = vec![display, ac, absent, mouse, kb, laptop];
        let mut cfg = Config::default();

        let disc = discovered_devices(&all, &cfg);
        assert_eq!(
            disc.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(),
            vec!["k1", "m1"]
        );

        cfg.hidden_devices.push("k1".to_owned());
        let vis = visible_devices(&all, &cfg);
        assert_eq!(
            vis.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(),
            vec!["m1"]
        );

        cfg.include_system_batteries = true;
        let vis_with_sys = visible_devices(&all, &cfg);
        assert_eq!(
            vis_with_sys
                .iter()
                .map(|d| d.id.as_str())
                .collect::<Vec<_>>(),
            vec!["BAT0", "m1"]
        );
    }

    #[test]
    fn selection_prefers_pinned_and_falls_back_to_lowest_discharging() {
        let m1 = sample_device("m1", "Alpha Mouse", 30.0, BatteryState::Charging, false);
        let m2 = sample_device("m2", "Beta Mouse", 30.0, BatteryState::Discharging, false);
        let m3 = sample_device("m3", "Gamma Mouse", 90.0, BatteryState::Discharging, false);
        let visible = vec![m1, m2, m3];

        let mut cfg = Config::default();
        assert_eq!(select_primary(&visible, &cfg).unwrap().id, "m2");

        cfg.display_mode = DisplayMode::Pinned;
        cfg.pinned_device = Some("m3".to_owned());
        assert_eq!(select_primary(&visible, &cfg).unwrap().id, "m3");

        cfg.pinned_device = Some("missing".to_owned());
        assert_eq!(select_primary(&visible, &cfg).unwrap().id, "m2");
    }

    #[test]
    fn severity_classification_handles_charging_and_thresholds() {
        let charging_low = sample_device("c", "Mouse", 5.0, BatteryState::Charging, false);
        assert_eq!(charging_low.severity(20, 10), BatterySeverity::Charging);

        let crit = sample_device("cr", "Mouse", 10.0, BatteryState::Discharging, false);
        assert_eq!(crit.severity(20, 10), BatterySeverity::Critical);

        let low = sample_device("lo", "Mouse", 20.0, BatteryState::Discharging, false);
        assert_eq!(low.severity(20, 10), BatterySeverity::Low);

        let ok = sample_device("ok", "Mouse", 55.0, BatteryState::Discharging, false);
        assert_eq!(ok.severity(20, 10), BatterySeverity::Normal);
    }

    #[test]
    fn tooltip_lists_all_visible_devices() {
        let m1 = sample_device("m1", "Mouse", 85.0, BatteryState::Discharging, false);
        let k1 = sample_device("k1", "Keyboard", 42.0, BatteryState::Charging, false);
        let visible = vec![k1.clone(), m1.clone()];
        let cfg = Config {
            aliases: BTreeMap::from([("k1".to_owned(), "Work KB".to_owned())]),
            ..Config::default()
        };

        let tip = format_tooltip(Some(&k1), &visible, &cfg);
        assert_eq!(tip.title, "Batteries (2 active)");
        assert!(tip.description.contains("Work KB: 42% (Charging)"));
        assert!(tip.description.contains("Acme Mouse: 85% (Discharging)"));

        let empty_tip = format_tooltip(None, &[], &cfg);
        assert_eq!(empty_tip.title, "Battery Monitor");
        assert_eq!(empty_tip.description, "No active battery devices");
    }
}
