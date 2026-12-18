use std::collections::HashMap;

use zbus::Connection;
use zbus::zvariant::Value;

use crate::config::Config;
use crate::device::{BatteryDevice, BatteryState, WarningLevel};

pub const HYSTERESIS_PCT: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertKind {
    Low,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatteryAlert {
    pub device_id: String,
    pub display_name: String,
    pub percentage: u8,
    pub kind: AlertKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum AlertState {
    #[default]
    None,
    Low,
    Critical,
}

#[derive(Debug, Default)]
pub struct LowBatteryTracker {
    states: HashMap<String, AlertState>,
}

impl LowBatteryTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn evaluate(&mut self, visible: &[BatteryDevice], config: &Config) -> Vec<BatteryAlert> {
        if !config.notify_low_battery {
            self.states.clear();
            return Vec::new();
        }

        let mut alerts = Vec::new();
        let low_recover = config.low_threshold.saturating_add(HYSTERESIS_PCT);
        let crit_recover = config.critical_threshold.saturating_add(HYSTERESIS_PCT);

        for dev in visible {
            let pct = dev.percentage_u8();

            if dev.state.is_charging() || dev.state.is_full() {
                self.states.insert(dev.id.clone(), AlertState::None);
                continue;
            }

            let mut state = self
                .states
                .get(&dev.id)
                .copied()
                .unwrap_or(AlertState::None);

            // Apply upward hysteresis recovery before checking triggers.
            match state {
                AlertState::Critical if pct > crit_recover => {
                    state = if pct > low_recover {
                        AlertState::None
                    } else {
                        AlertState::Low
                    };
                }
                AlertState::Low if pct > low_recover => {
                    state = AlertState::None;
                }
                _ => {}
            }

            let is_critical = dev.state == BatteryState::Empty
                || matches!(
                    dev.warning_level,
                    WarningLevel::Critical | WarningLevel::Action
                )
                || pct <= config.critical_threshold;

            let is_low = dev.warning_level == WarningLevel::Low || pct <= config.low_threshold;

            if is_critical {
                if state != AlertState::Critical {
                    state = AlertState::Critical;
                    alerts.push(BatteryAlert {
                        device_id: dev.id.clone(),
                        display_name: dev.display_name(&config.aliases),
                        percentage: pct,
                        kind: AlertKind::Critical,
                    });
                }
            } else if is_low && state == AlertState::None {
                state = AlertState::Low;
                alerts.push(BatteryAlert {
                    device_id: dev.id.clone(),
                    display_name: dev.display_name(&config.aliases),
                    percentage: pct,
                    kind: AlertKind::Low,
                });
            }

            self.states.insert(dev.id.clone(), state);
        }

        alerts
    }
}

#[zbus::proxy(
    interface = "org.freedesktop.Notifications",
    default_service = "org.freedesktop.Notifications",
    default_path = "/org/freedesktop/Notifications"
)]
trait Notifications {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: &str,
        replaces_id: u32,
        app_icon: &str,
        summary: &str,
        body: &str,
        actions: &[&str],
        hints: HashMap<&str, Value<'_>>,
        expire_timeout: i32,
    ) -> zbus::Result<u32>;
}

#[derive(Default)]
pub struct DesktopNotifier {
    connection: Option<Connection>,
    replaces_ids: HashMap<String, u32>,
}

impl DesktopNotifier {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn send(&mut self, alert: &BatteryAlert) {
        let conn = match &self.connection {
            Some(c) => c.clone(),
            None => match Connection::session().await {
                Ok(c) => {
                    self.connection = Some(c.clone());
                    c
                }
                Err(err) => {
                    eprintln!("bat-tray-plasma: notification session D-Bus error: {err}");
                    return;
                }
            },
        };

        let proxy = match NotificationsProxy::builder(&conn)
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .await
        {
            Ok(p) => p,
            Err(err) => {
                eprintln!("bat-tray-plasma: notification proxy error: {err}");
                return;
            }
        };

        let replaces_id = self
            .replaces_ids
            .get(&alert.device_id)
            .copied()
            .unwrap_or(0);
        let (icon, summary, body, urgency) = match alert.kind {
            AlertKind::Low => (
                "battery-caution-symbolic",
                format!("Low battery: {}", alert.display_name),
                format!("Battery is at {}%.", alert.percentage),
                1u8,
            ),
            AlertKind::Critical => (
                "battery-empty-symbolic",
                format!("Critical battery: {}", alert.display_name),
                format!(
                    "Battery is critically low at {}%. Plug in soon.",
                    alert.percentage
                ),
                2u8,
            ),
        };

        let mut hints: HashMap<&str, Value<'_>> = HashMap::new();
        hints.insert("urgency", Value::U8(urgency));
        hints.insert("category", Value::from("device.battery"));

        match proxy
            .notify(
                "bat-tray-plasma",
                replaces_id,
                icon,
                &summary,
                &body,
                &[],
                hints,
                -1,
            )
            .await
        {
            Ok(id) => {
                self.replaces_ids.insert(alert.device_id.clone(), id);
            }
            Err(err) => {
                eprintln!("bat-tray-plasma: failed to send desktop notification: {err}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::DeviceType;

    fn device(id: &str, pct: f64, state: BatteryState) -> BatteryDevice {
        BatteryDevice {
            object_path: format!("/org/freedesktop/UPower/devices/{id}"),
            id: id.to_owned(),
            native_path: id.to_owned(),
            vendor: "Acme".to_owned(),
            model: "Mouse".to_owned(),
            serial: id.to_owned(),
            device_type: DeviceType::Mouse,
            power_supply: false,
            is_present: true,
            is_rechargeable: true,
            percentage: pct,
            state,
            warning_level: WarningLevel::None,
            icon_name: String::new(),
        }
    }

    #[test]
    fn disabled_notifications_emit_nothing() {
        let mut tracker = LowBatteryTracker::new();
        let cfg = Config {
            notify_low_battery: false,
            ..Config::default()
        };
        let alerts = tracker.evaluate(&[device("m1", 5.0, BatteryState::Discharging)], &cfg);
        assert!(alerts.is_empty());
    }

    #[test]
    fn hysteresis_prevents_jitter_spam_and_allows_escalation_and_recovery() {
        let mut tracker = LowBatteryTracker::new();
        let cfg = Config {
            notify_low_battery: true,
            low_threshold: 20,
            critical_threshold: 10,
            ..Config::default()
        };

        // Above threshold -> no alert.
        assert!(
            tracker
                .evaluate(&[device("m1", 25.0, BatteryState::Discharging)], &cfg)
                .is_empty()
        );

        // Crosses into low -> emits Low once.
        let alerts = tracker.evaluate(&[device("m1", 20.0, BatteryState::Discharging)], &cfg);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].kind, AlertKind::Low);

        // Jitter back up to 22 (within hysteresis 20 + 3 = 23) and down to 19 -> no duplicate.
        assert!(
            tracker
                .evaluate(&[device("m1", 22.0, BatteryState::Discharging)], &cfg)
                .is_empty()
        );
        assert!(
            tracker
                .evaluate(&[device("m1", 19.0, BatteryState::Discharging)], &cfg)
                .is_empty()
        );

        // Drops to critical -> escalates once to Critical.
        let alerts = tracker.evaluate(&[device("m1", 10.0, BatteryState::Discharging)], &cfg);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].kind, AlertKind::Critical);

        // Jitter at 12 (within 10 + 3 = 13) and back to 9 -> no duplicate.
        assert!(
            tracker
                .evaluate(&[device("m1", 12.0, BatteryState::Discharging)], &cfg)
                .is_empty()
        );
        assert!(
            tracker
                .evaluate(&[device("m1", 9.0, BatteryState::Discharging)], &cfg)
                .is_empty()
        );

        // Plugging in to charge resets state cleanly.
        assert!(
            tracker
                .evaluate(&[device("m1", 12.0, BatteryState::Charging)], &cfg)
                .is_empty()
        );

        // Unplugging while still low triggers again.
        let alerts = tracker.evaluate(&[device("m1", 18.0, BatteryState::Discharging)], &cfg);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].kind, AlertKind::Low);

        // Rising above hysteresis margin (24 > 23) resets state, then dropping triggers again.
        assert!(
            tracker
                .evaluate(&[device("m1", 24.0, BatteryState::Discharging)], &cfg)
                .is_empty()
        );
        let alerts = tracker.evaluate(&[device("m1", 20.0, BatteryState::Discharging)], &cfg);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].kind, AlertKind::Low);
    }

    #[test]
    fn direct_drop_to_critical_emits_single_critical_alert() {
        let mut tracker = LowBatteryTracker::new();
        let cfg = Config {
            notify_low_battery: true,
            low_threshold: 20,
            critical_threshold: 10,
            ..Config::default()
        };

        let alerts = tracker.evaluate(&[device("m1", 8.0, BatteryState::Discharging)], &cfg);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].kind, AlertKind::Critical);
    }
}
