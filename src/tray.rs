use std::collections::{BTreeMap, HashSet};

use ksni::TrayMethods;
use tokio::sync::mpsc;

use crate::config::{Config, DisplayMode, IconStyle};
use crate::device::{
    BatteryDevice, BatterySeverity, discovered_devices, format_tooltip, select_primary,
    visible_devices,
};
use crate::icon::{ResolvedIcons, device_class_icon_name, resolve_tray_icons};

pub const NOTIFICATION_THRESHOLDS: [u8; 4] = [10, 15, 20, 25];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayAction {
    TogglePinDevice(String),
    SetDisplayMode(DisplayMode),
    SetIconStyle(IconStyle),
    SetIncludeSystem(bool),
    SetAutoHide(bool),
    SetDeviceHidden { device_id: String, hidden: bool },
    SetNotifyLow(bool),
    SetLowThreshold(u8),
    OpenConfig { activation_token: Option<String> },
    ReloadConfig,
    Quit,
}

/// Applies config-mutating tray menu actions. Returns `true` if `config` changed.
pub fn apply_config_action(config: &mut Config, action: &TrayAction) -> bool {
    let before = config.clone();
    match action {
        TrayAction::TogglePinDevice(device_id) => config.toggle_pin_device(device_id),
        TrayAction::SetDisplayMode(mode) => {
            config.display_mode = *mode;
            if *mode != DisplayMode::Pinned {
                config.pinned_device = None;
            }
        }
        TrayAction::SetIconStyle(style) => config.icon_style = *style,
        TrayAction::SetIncludeSystem(enabled) => config.include_system_batteries = *enabled,
        TrayAction::SetAutoHide(enabled) => config.auto_hide_when_empty = *enabled,
        TrayAction::SetDeviceHidden { device_id, hidden } => {
            config.set_hidden(device_id, *hidden);
        }
        TrayAction::SetNotifyLow(enabled) => config.notify_low_battery = *enabled,
        TrayAction::SetLowThreshold(pct) => config.set_low_threshold(*pct),
        TrayAction::OpenConfig { .. } | TrayAction::ReloadConfig | TrayAction::Quit => {
            return false;
        }
    }
    config.normalize();
    *config != before
}

pub fn escape_menu_label(label: &str) -> String {
    label.replace('_', "__")
}

fn sanitize_sni_id_suffix(device_id: &str) -> String {
    let sanitized: String = device_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if sanitized.is_empty() {
        "device".to_owned()
    } else {
        sanitized
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum TrayKey {
    Primary,
    Device(String),
}

#[derive(Debug, Clone)]
struct TrayView {
    sni_id: String,
    title: String,
    status: ksni::Status,
    icons: ResolvedIcons,
    tooltip: ksni::ToolTip,
    config: Config,
    discovered: Vec<BatteryDevice>,
    visible: Vec<BatteryDevice>,
}

impl TrayView {
    fn build(
        sni_id: String,
        focused: Option<&BatteryDevice>,
        discovered: Vec<BatteryDevice>,
        visible: Vec<BatteryDevice>,
        config: Config,
    ) -> Self {
        let status = match focused {
            None => {
                if config.auto_hide_when_empty {
                    ksni::Status::Passive
                } else {
                    ksni::Status::Active
                }
            }
            Some(dev) => match dev.severity(config.low_threshold, config.critical_threshold) {
                BatterySeverity::Low | BatterySeverity::Critical => ksni::Status::NeedsAttention,
                _ => ksni::Status::Active,
            },
        };

        let icons = resolve_tray_icons(
            config.icon_style,
            focused,
            config.low_threshold,
            config.critical_threshold,
        );

        let tip = format_tooltip(focused, &visible, &config);
        let title = tip.title.clone();
        let tooltip = ksni::ToolTip {
            icon_name: icons.tooltip_icon_name.clone(),
            icon_pixmap: icons.tooltip_icon_pixmap.clone(),
            title: tip.title,
            description: tip.description,
        };

        Self {
            sni_id,
            title,
            status,
            icons,
            tooltip,
            config,
            discovered,
            visible,
        }
    }
}

struct BatteryTray {
    view: TrayView,
    action_tx: mpsc::UnboundedSender<TrayAction>,
}

impl BatteryTray {
    fn emit(&self, action: TrayAction) {
        let _ = self.action_tx.send(action);
    }
}

impl ksni::Tray for BatteryTray {
    const MENU_ON_ACTIVATE: bool = true;

    fn id(&self) -> String {
        self.view.sni_id.clone()
    }

    fn category(&self) -> ksni::Category {
        ksni::Category::Hardware
    }

    fn title(&self) -> String {
        self.view.title.clone()
    }

    fn status(&self) -> ksni::Status {
        self.view.status
    }

    fn icon_name(&self) -> String {
        self.view.icons.icon_name.clone()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.view.icons.icon_pixmap.clone()
    }

    fn overlay_icon_name(&self) -> String {
        self.view.icons.overlay_icon_name.clone()
    }

    fn attention_icon_name(&self) -> String {
        self.view.icons.attention_icon_name.clone()
    }

    fn attention_icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.view.icons.attention_icon_pixmap.clone()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        self.view.tooltip.clone()
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::*;

        let mut items: Vec<MenuItem<Self>> = Vec::new();
        let cfg = &self.view.config;

        // Live list of connected visible devices (clicking pins/unpins the device).
        if self.view.visible.is_empty() {
            items.push(
                StandardItem {
                    label: "No active battery devices".to_owned(),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            );
        } else {
            for dev in &self.view.visible {
                let name = dev.display_name(&cfg.aliases);
                let label = escape_menu_label(&format!(
                    "{name} — {}% ({})",
                    dev.percentage_u8(),
                    dev.state.label()
                ));
                let is_pinned = cfg.display_mode == DisplayMode::Pinned
                    && cfg.pinned_device.as_deref() == Some(dev.id.as_str());
                let device_id = dev.id.clone();

                items.push(
                    CheckmarkItem {
                        label,
                        checked: is_pinned,
                        icon_name: device_class_icon_name(Some(dev)).to_owned(),
                        activate: Box::new(move |this: &mut Self| {
                            this.emit(TrayAction::TogglePinDevice(device_id.clone()));
                        }),
                        ..Default::default()
                    }
                    .into(),
                );
            }
        }

        items.push(MenuItem::Separator);

        // Display submenu
        let mode_selected = match cfg.display_mode {
            DisplayMode::Lowest => 0,
            DisplayMode::PerDevice => 1,
            DisplayMode::Pinned => usize::MAX,
        };
        let style_selected = match cfg.icon_style {
            IconStyle::Badge => 0,
            IconStyle::Number => 1,
            IconStyle::Ring => 2,
            IconStyle::Device => 3,
            IconStyle::Theme => 4,
        };
        let include_system = cfg.include_system_batteries;
        let auto_hide = cfg.auto_hide_when_empty;

        items.push(
            SubMenu {
                label: "Display".to_owned(),
                icon_name: "preferences-desktop-display".to_owned(),
                submenu: vec![
                    RadioGroup {
                        selected: mode_selected,
                        select: Box::new(|this: &mut Self, idx| match idx {
                            0 => this.emit(TrayAction::SetDisplayMode(DisplayMode::Lowest)),
                            1 => this.emit(TrayAction::SetDisplayMode(DisplayMode::PerDevice)),
                            _ => {}
                        }),
                        options: vec![
                            RadioItem {
                                label: "Lowest battery".to_owned(),
                                ..Default::default()
                            },
                            RadioItem {
                                label: "One icon per device".to_owned(),
                                ..Default::default()
                            },
                        ],
                    }
                    .into(),
                    MenuItem::Separator,
                    RadioGroup {
                        selected: style_selected,
                        select: Box::new(|this: &mut Self, idx| {
                            let style = match idx {
                                0 => IconStyle::Badge,
                                1 => IconStyle::Number,
                                2 => IconStyle::Ring,
                                3 => IconStyle::Device,
                                4 => IconStyle::Theme,
                                _ => return,
                            };
                            this.emit(TrayAction::SetIconStyle(style));
                        }),
                        options: vec![
                            RadioItem {
                                label: "Badge".to_owned(),
                                ..Default::default()
                            },
                            RadioItem {
                                label: "Number".to_owned(),
                                ..Default::default()
                            },
                            RadioItem {
                                label: "Ring".to_owned(),
                                ..Default::default()
                            },
                            RadioItem {
                                label: "Device icon".to_owned(),
                                ..Default::default()
                            },
                            RadioItem {
                                label: "Theme battery".to_owned(),
                                ..Default::default()
                            },
                        ],
                    }
                    .into(),
                    MenuItem::Separator,
                    CheckmarkItem {
                        label: "Include system batteries".to_owned(),
                        checked: include_system,
                        activate: Box::new(move |this: &mut Self| {
                            this.emit(TrayAction::SetIncludeSystem(!include_system));
                        }),
                        ..Default::default()
                    }
                    .into(),
                    CheckmarkItem {
                        label: "Auto-hide when no devices".to_owned(),
                        checked: auto_hide,
                        activate: Box::new(move |this: &mut Self| {
                            this.emit(TrayAction::SetAutoHide(!auto_hide));
                        }),
                        ..Default::default()
                    }
                    .into(),
                ],
                ..Default::default()
            }
            .into(),
        );

        // Devices submenu (show/hide discovered devices)
        let device_toggles: Vec<MenuItem<Self>> = if self.view.discovered.is_empty() {
            vec![
                StandardItem {
                    label: "No devices detected".to_owned(),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            ]
        } else {
            self.view
                .discovered
                .iter()
                .map(|dev| {
                    let name = dev.display_name(&cfg.aliases);
                    let label = escape_menu_label(&format!("{name} ({}%)", dev.percentage_u8()));
                    let is_visible = !cfg.is_hidden(&dev.id);
                    let device_id = dev.id.clone();
                    CheckmarkItem {
                        label,
                        checked: is_visible,
                        icon_name: device_class_icon_name(Some(dev)).to_owned(),
                        activate: Box::new(move |this: &mut Self| {
                            this.emit(TrayAction::SetDeviceHidden {
                                device_id: device_id.clone(),
                                hidden: is_visible,
                            });
                        }),
                        ..Default::default()
                    }
                    .into()
                })
                .collect()
        };

        items.push(
            SubMenu {
                label: "Devices".to_owned(),
                icon_name: "battery".to_owned(),
                submenu: device_toggles,
                ..Default::default()
            }
            .into(),
        );

        // Notifications submenu
        let notify_low = cfg.notify_low_battery;
        let threshold_selected = NOTIFICATION_THRESHOLDS
            .iter()
            .position(|&pct| pct == cfg.low_threshold)
            .unwrap_or(usize::MAX);

        items.push(
            SubMenu {
                label: "Notifications".to_owned(),
                icon_name: "notifications".to_owned(),
                submenu: vec![
                    CheckmarkItem {
                        label: "Low-battery notifications".to_owned(),
                        checked: notify_low,
                        activate: Box::new(move |this: &mut Self| {
                            this.emit(TrayAction::SetNotifyLow(!notify_low));
                        }),
                        ..Default::default()
                    }
                    .into(),
                    MenuItem::Separator,
                    RadioGroup {
                        selected: threshold_selected,
                        select: Box::new(|this: &mut Self, idx| {
                            if let Some(&pct) = NOTIFICATION_THRESHOLDS.get(idx) {
                                this.emit(TrayAction::SetLowThreshold(pct));
                            }
                        }),
                        options: NOTIFICATION_THRESHOLDS
                            .iter()
                            .map(|pct| RadioItem {
                                label: format!("Low threshold: {pct}%"),
                                ..Default::default()
                            })
                            .collect(),
                    }
                    .into(),
                ],
                ..Default::default()
            }
            .into(),
        );

        items.push(MenuItem::Separator);

        items.push(
            StandardItem {
                label: "Open config.toml".to_owned(),
                icon_name: "document-edit".to_owned(),
                activate: Box::new(|this: &mut Self| {
                    let activation_token = ksni::current_xdg_activation_token();
                    this.emit(TrayAction::OpenConfig { activation_token });
                }),
                ..Default::default()
            }
            .into(),
        );

        items.push(
            StandardItem {
                label: "Reload config".to_owned(),
                icon_name: "view-refresh".to_owned(),
                activate: Box::new(|this: &mut Self| {
                    this.emit(TrayAction::ReloadConfig);
                }),
                ..Default::default()
            }
            .into(),
        );

        items.push(
            StandardItem {
                label: "Quit".to_owned(),
                icon_name: "application-exit".to_owned(),
                activate: Box::new(|this: &mut Self| {
                    this.emit(TrayAction::Quit);
                }),
                ..Default::default()
            }
            .into(),
        );

        items
    }
}

pub struct TrayManager {
    handles: BTreeMap<TrayKey, ksni::Handle<BatteryTray>>,
    action_tx: mpsc::UnboundedSender<TrayAction>,
}

impl TrayManager {
    pub fn new(action_tx: mpsc::UnboundedSender<TrayAction>) -> Self {
        Self {
            handles: BTreeMap::new(),
            action_tx,
        }
    }

    pub async fn sync(&mut self, all_devices: &[BatteryDevice], config: &Config) {
        let discovered = discovered_devices(all_devices, config);
        let visible = visible_devices(all_devices, config);

        let mut desired: Vec<(TrayKey, TrayView)> = Vec::new();
        if config.display_mode == DisplayMode::PerDevice && !visible.is_empty() {
            for dev in &visible {
                let sni_id = format!("bat-tray-plasma-{}", sanitize_sni_id_suffix(&dev.id));
                let view = TrayView::build(
                    sni_id,
                    Some(dev),
                    discovered.clone(),
                    visible.clone(),
                    config.clone(),
                );
                desired.push((TrayKey::Device(dev.id.clone()), view));
            }
        } else {
            let focused = select_primary(&visible, config);
            let view = TrayView::build(
                "bat-tray-plasma".to_owned(),
                focused,
                discovered,
                visible.clone(),
                config.clone(),
            );
            desired.push((TrayKey::Primary, view));
        }

        let desired_keys: HashSet<TrayKey> = desired.iter().map(|(k, _)| k.clone()).collect();
        let stale_keys: Vec<TrayKey> = self
            .handles
            .keys()
            .filter(|k| !desired_keys.contains(*k))
            .cloned()
            .collect();

        for key in stale_keys {
            if let Some(handle) = self.handles.remove(&key) {
                handle.shutdown().await;
            }
        }

        for (key, view) in desired {
            let mut needs_spawn = true;
            if let Some(handle) = self.handles.get(&key)
                && !handle.is_closed()
            {
                let updated = handle
                    .update(|tray| {
                        tray.view = view.clone();
                    })
                    .await;
                if updated.is_some() {
                    needs_spawn = false;
                }
            }

            if needs_spawn {
                let tray = BatteryTray {
                    view,
                    action_tx: self.action_tx.clone(),
                };
                match tray.assume_sni_available(true).spawn().await {
                    Ok(handle) => {
                        self.handles.insert(key, handle);
                    }
                    Err(err) => {
                        eprintln!("bat-tray-plasma: failed to spawn tray item: {err}");
                    }
                }
            }
        }
    }

    pub async fn shutdown_all(&mut self) {
        let handles = std::mem::take(&mut self.handles);
        for (_, handle) in handles {
            handle.shutdown().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_label_escapes_underscores() {
        assert_eq!(escape_menu_label("hidpp_battery_0"), "hidpp__battery__0");
        assert_eq!(escape_menu_label("Wireless Mouse"), "Wireless Mouse");
    }

    #[test]
    fn sanitize_sni_id_keeps_valid_chars() {
        assert_eq!(sanitize_sni_id_suffix("aa:bb:cc"), "aa_bb_cc");
        assert_eq!(sanitize_sni_id_suffix(""), "device");
    }

    #[test]
    fn apply_config_action_updates_settings_and_detects_noops() {
        let mut cfg = Config::default();

        assert!(apply_config_action(
            &mut cfg,
            &TrayAction::TogglePinDevice("mouse-1".to_owned())
        ));
        assert_eq!(cfg.display_mode, DisplayMode::Pinned);
        assert_eq!(cfg.pinned_device.as_deref(), Some("mouse-1"));

        assert!(apply_config_action(
            &mut cfg,
            &TrayAction::SetDisplayMode(DisplayMode::Lowest)
        ));
        assert_eq!(cfg.display_mode, DisplayMode::Lowest);
        assert_eq!(cfg.pinned_device, None);

        assert!(!apply_config_action(
            &mut cfg,
            &TrayAction::SetDisplayMode(DisplayMode::Lowest)
        ));

        assert!(apply_config_action(
            &mut cfg,
            &TrayAction::SetIconStyle(IconStyle::Device)
        ));
        assert_eq!(cfg.icon_style, IconStyle::Device);

        assert!(apply_config_action(
            &mut cfg,
            &TrayAction::SetDeviceHidden {
                device_id: "kb-1".to_owned(),
                hidden: true,
            }
        ));
        assert!(cfg.is_hidden("kb-1"));

        assert!(apply_config_action(
            &mut cfg,
            &TrayAction::SetLowThreshold(10)
        ));
        assert_eq!(cfg.low_threshold, 10);
        assert_eq!(cfg.critical_threshold, 10);

        assert!(apply_config_action(
            &mut cfg,
            &TrayAction::SetNotifyLow(true)
        ));
        assert!(cfg.notify_low_battery);

        assert!(!apply_config_action(&mut cfg, &TrayAction::ReloadConfig));
        assert!(!apply_config_action(&mut cfg, &TrayAction::Quit));
    }

    #[test]
    fn tray_view_status_reflects_auto_hide_and_low_battery_attention() {
        use crate::device::{BatteryState, DeviceType, WarningLevel};

        let mut cfg = Config::default();
        let passive = TrayView::build(
            "bat-tray-plasma".to_owned(),
            None,
            Vec::new(),
            Vec::new(),
            cfg.clone(),
        );
        assert_eq!(passive.status, ksni::Status::Passive);

        cfg.auto_hide_when_empty = false;
        let visible_empty = TrayView::build(
            "bat-tray-plasma".to_owned(),
            None,
            Vec::new(),
            Vec::new(),
            cfg.clone(),
        );
        assert_eq!(visible_empty.status, ksni::Status::Active);

        let low_dev = BatteryDevice {
            object_path: "/org/freedesktop/UPower/devices/mouse_0".to_owned(),
            id: "mouse-0".to_owned(),
            native_path: "hidpp_battery_0".to_owned(),
            vendor: "Acme".to_owned(),
            model: "Mouse".to_owned(),
            serial: "mouse-0".to_owned(),
            device_type: DeviceType::Mouse,
            power_supply: false,
            is_present: true,
            is_rechargeable: true,
            percentage: 15.0,
            state: BatteryState::Discharging,
            warning_level: WarningLevel::None,
            icon_name: String::new(),
        };
        let attention = TrayView::build(
            "bat-tray-plasma".to_owned(),
            Some(&low_dev),
            vec![low_dev.clone()],
            vec![low_dev.clone()],
            cfg,
        );
        assert_eq!(attention.status, ksni::Status::NeedsAttention);
        assert_eq!(attention.icons.attention_icon_pixmap.len(), 2);
    }
}
