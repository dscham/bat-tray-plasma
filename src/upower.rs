use std::collections::HashMap;
use std::fmt;

use futures_util::StreamExt;
use tokio::sync::mpsc;
use zbus::fdo::{DBusProxy, PropertiesProxy};
use zbus::names::InterfaceName;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};
use zbus::{Connection, MatchRule, MessageStream};

use crate::device::{BatteryDevice, BatteryState, DeviceType, WarningLevel, derive_stable_id};

const UPOWER_SERVICE: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
const UPOWER_DEVICE_IFACE: &str = "org.freedesktop.UPower.Device";

#[derive(Debug)]
pub enum UpowerError {
    Dbus(zbus::Error),
}

impl fmt::Display for UpowerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Dbus(err) => write!(f, "UPower D-Bus error: {err}"),
        }
    }
}

impl std::error::Error for UpowerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Dbus(err) => Some(err),
        }
    }
}

impl From<zbus::Error> for UpowerError {
    fn from(value: zbus::Error) -> Self {
        Self::Dbus(value)
    }
}

#[zbus::proxy(
    interface = "org.freedesktop.UPower",
    default_service = "org.freedesktop.UPower",
    default_path = "/org/freedesktop/UPower"
)]
trait UPower {
    fn enumerate_devices(&self) -> zbus::Result<Vec<OwnedObjectPath>>;

    #[zbus(signal)]
    fn device_added(&self, device: OwnedObjectPath) -> zbus::Result<()>;

    #[zbus(signal)]
    fn device_removed(&self, device: OwnedObjectPath) -> zbus::Result<()>;
}

pub fn parse_device_properties(
    object_path: &str,
    props: &HashMap<String, OwnedValue>,
) -> BatteryDevice {
    let mut device = BatteryDevice {
        object_path: object_path.to_owned(),
        id: String::new(),
        native_path: String::new(),
        vendor: String::new(),
        model: String::new(),
        serial: String::new(),
        device_type: DeviceType::Unknown,
        power_supply: false,
        is_present: false,
        is_rechargeable: false,
        percentage: 0.0,
        state: BatteryState::Unknown,
        warning_level: WarningLevel::Unknown,
        icon_name: String::new(),
    };
    apply_changed_properties(&mut device, props);
    device.id = derive_stable_id(&device.serial, &device.native_path, &device.object_path);
    device
}

pub fn apply_changed_properties(
    device: &mut BatteryDevice,
    changed: &HashMap<String, OwnedValue>,
) -> bool {
    let mut modified = false;

    if let Some(val) = changed.get("NativePath").and_then(value_as_str)
        && device.native_path != val
    {
        device.native_path = val.to_owned();
        modified = true;
    }
    if let Some(val) = changed.get("Vendor").and_then(value_as_str)
        && device.vendor != val
    {
        device.vendor = val.to_owned();
        modified = true;
    }
    if let Some(val) = changed.get("Model").and_then(value_as_str)
        && device.model != val
    {
        device.model = val.to_owned();
        modified = true;
    }
    if let Some(val) = changed.get("Serial").and_then(value_as_str)
        && device.serial != val
    {
        device.serial = val.to_owned();
        modified = true;
    }
    if let Some(val) = changed.get("Type").and_then(value_as_u32) {
        let parsed = DeviceType::from_upower(val);
        if device.device_type != parsed {
            device.device_type = parsed;
            modified = true;
        }
    }
    if let Some(val) = changed.get("PowerSupply").and_then(value_as_bool)
        && device.power_supply != val
    {
        device.power_supply = val;
        modified = true;
    }
    if let Some(val) = changed.get("IsPresent").and_then(value_as_bool)
        && device.is_present != val
    {
        device.is_present = val;
        modified = true;
    }
    if let Some(val) = changed.get("IsRechargeable").and_then(value_as_bool)
        && device.is_rechargeable != val
    {
        device.is_rechargeable = val;
        modified = true;
    }
    if let Some(val) = changed.get("Percentage").and_then(value_as_f64)
        && (device.percentage - val).abs() > f64::EPSILON
    {
        device.percentage = val;
        modified = true;
    }
    if let Some(val) = changed.get("State").and_then(value_as_u32) {
        let parsed = BatteryState::from_upower(val);
        if device.state != parsed {
            device.state = parsed;
            modified = true;
        }
    }
    if let Some(val) = changed.get("WarningLevel").and_then(value_as_u32) {
        let parsed = WarningLevel::from_upower(val);
        if device.warning_level != parsed {
            device.warning_level = parsed;
            modified = true;
        }
    }
    if let Some(val) = changed.get("IconName").and_then(value_as_str)
        && device.icon_name != val
    {
        device.icon_name = val.to_owned();
        modified = true;
    }

    let updated_id = derive_stable_id(&device.serial, &device.native_path, &device.object_path);
    if device.id != updated_id {
        device.id = updated_id;
        modified = true;
    }

    modified
}

fn value_as_str(value: &OwnedValue) -> Option<&str> {
    value.downcast_ref::<&str>().ok()
}

fn value_as_u32(value: &OwnedValue) -> Option<u32> {
    value.downcast_ref::<u32>().ok()
}

fn value_as_bool(value: &OwnedValue) -> Option<bool> {
    value.downcast_ref::<bool>().ok()
}

fn value_as_f64(value: &OwnedValue) -> Option<f64> {
    value.downcast_ref::<f64>().ok()
}

async fn fetch_device(conn: &Connection, path: &str) -> zbus::Result<BatteryDevice> {
    let props_proxy = PropertiesProxy::builder(conn)
        .destination(UPOWER_SERVICE)?
        .path(path)?
        .build()
        .await?;
    let iface = InterfaceName::from_static_str_unchecked(UPOWER_DEVICE_IFACE);
    let props = props_proxy.get_all(iface).await?;
    Ok(parse_device_properties(path, &props))
}

async fn refresh_all_devices(
    conn: &Connection,
    upower: &UPowerProxy<'_>,
) -> zbus::Result<HashMap<String, BatteryDevice>> {
    let paths = upower.enumerate_devices().await?;
    let mut devices = HashMap::with_capacity(paths.len());
    for path in paths {
        let path_str = path.as_str();
        if path_str.ends_with("/DisplayDevice") {
            continue;
        }
        match fetch_device(conn, path_str).await {
            Ok(dev) => {
                devices.insert(path_str.to_owned(), dev);
            }
            Err(err) => {
                eprintln!("bat-tray-plasma: failed reading UPower device {path_str}: {err}");
            }
        }
    }
    Ok(devices)
}

pub async fn start_watcher() -> Result<
    (
        Vec<BatteryDevice>,
        mpsc::UnboundedReceiver<Vec<BatteryDevice>>,
    ),
    UpowerError,
> {
    let conn = Connection::system().await?;
    let upower = UPowerProxy::builder(&conn)
        .destination(UPOWER_SERVICE)?
        .path(UPOWER_PATH)?
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await?;

    let mut device_added = upower.receive_device_added().await?;
    let mut device_removed = upower.receive_device_removed().await?;

    let props_rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(UPOWER_SERVICE)?
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .build();
    let mut props_stream = MessageStream::for_match_rule(props_rule, &conn, Some(64)).await?;

    let dbus_proxy = DBusProxy::new(&conn).await?;
    let mut owner_changed = dbus_proxy
        .receive_name_owner_changed_with_args(&[(0, UPOWER_SERVICE)])
        .await?;

    let mut devices = refresh_all_devices(&conn, &upower).await?;
    let initial: Vec<BatteryDevice> = devices.values().cloned().collect();

    let (tx, rx) = mpsc::unbounded_channel();

    tokio::spawn(async move {
        let emit = |map: &HashMap<String, BatteryDevice>| -> bool {
            tx.send(map.values().cloned().collect()).is_ok()
        };

        loop {
            tokio::select! {
                Some(sig) = device_added.next() => {
                    if let Ok(args) = sig.args() {
                        let path_str = args.device.as_str().to_owned();
                        if !path_str.ends_with("/DisplayDevice") {
                            match fetch_device(&conn, &path_str).await {
                                Ok(dev) => {
                                    devices.insert(path_str, dev);
                                    if !emit(&devices) {
                                        break;
                                    }
                                }
                                Err(err) => {
                                    eprintln!("bat-tray-plasma: failed reading added device {path_str}: {err}");
                                }
                            }
                        }
                    }
                }
                Some(sig) = device_removed.next() => {
                    if let Ok(args) = sig.args() {
                        let path_str = args.device.as_str();
                        if devices.remove(path_str).is_some() && !emit(&devices) {
                            break;
                        }
                    }
                }
                Some(msg_res) = props_stream.next() => {
                    let Ok(msg) = msg_res else {
                        continue;
                    };
                    let header = msg.header();
                    let Some(path) = header.path() else {
                        continue;
                    };
                    let path_str = path.as_str().to_owned();
                    if path_str.ends_with("/DisplayDevice") {
                        continue;
                    }
                    let Ok((iface, changed, invalidated)) = msg
                        .body()
                        .deserialize::<(String, HashMap<String, OwnedValue>, Vec<String>)>()
                    else {
                        continue;
                    };
                    if iface != UPOWER_DEVICE_IFACE {
                        continue;
                    }

                    let mut should_emit = false;
                    if !invalidated.is_empty() || !devices.contains_key(&path_str) {
                        if let Ok(dev) = fetch_device(&conn, &path_str).await {
                            devices.insert(path_str, dev);
                            should_emit = true;
                        }
                    } else if let Some(dev) = devices.get_mut(&path_str) {
                        should_emit = apply_changed_properties(dev, &changed);
                    }

                    if should_emit && !emit(&devices) {
                        break;
                    }
                }
                Some(sig) = owner_changed.next() => {
                    if let Ok(args) = sig.args() {
                        if args.new_owner.is_some() {
                            if let Ok(refreshed) = refresh_all_devices(&conn, &upower).await {
                                devices = refreshed;
                                if !emit(&devices) {
                                    break;
                                }
                            }
                        } else if !devices.is_empty() {
                            devices.clear();
                            if !emit(&devices) {
                                break;
                            }
                        }
                    }
                }
                else => break,
            }
        }
    });

    Ok((initial, rx))
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::Value;

    fn owned<T: Into<Value<'static>>>(v: T) -> OwnedValue {
        OwnedValue::try_from(v.into()).expect("convert to OwnedValue")
    }

    #[test]
    fn parses_upower_device_properties_and_applies_incremental_updates() {
        let mut props = HashMap::new();
        props.insert("NativePath".to_owned(), owned("hidpp_battery_0"));
        props.insert("Vendor".to_owned(), owned("Acme"));
        props.insert("Model".to_owned(), owned("Acme Wireless Mouse"));
        props.insert("Serial".to_owned(), owned("11-22-33-44"));
        props.insert("Type".to_owned(), owned(5u32));
        props.insert("PowerSupply".to_owned(), owned(false));
        props.insert("IsPresent".to_owned(), owned(true));
        props.insert("IsRechargeable".to_owned(), owned(true));
        props.insert("Percentage".to_owned(), owned(84.0f64));
        props.insert("State".to_owned(), owned(2u32));
        props.insert("WarningLevel".to_owned(), owned(1u32));
        props.insert("IconName".to_owned(), owned("battery-good-symbolic"));

        let mut dev = parse_device_properties(
            "/org/freedesktop/UPower/devices/mouse_hidpp_battery_0",
            &props,
        );
        assert_eq!(dev.id, "11-22-33-44");
        assert_eq!(dev.device_type, DeviceType::Mouse);
        assert_eq!(dev.percentage_u8(), 84);
        assert_eq!(dev.state, BatteryState::Discharging);
        assert!(dev.is_trackable(false));

        let mut delta = HashMap::new();
        delta.insert("Percentage".to_owned(), owned(83.0f64));
        delta.insert("State".to_owned(), owned(1u32));
        assert!(apply_changed_properties(&mut dev, &delta));
        assert_eq!(dev.percentage_u8(), 83);
        assert_eq!(dev.state, BatteryState::Charging);

        // Reapplying identical properties reports no modification.
        assert!(!apply_changed_properties(&mut dev, &delta));
    }
}
