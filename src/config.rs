use std::collections::BTreeMap;
use std::env;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

const APP_DIR_NAME: &str = "bat-tray-plasma";
const CONFIG_FILE_NAME: &str = "config.toml";

const CONFIG_HEADER: &str = "\
# bat-tray-plasma configuration
# Changes made from the tray menu are written back to this file automatically.
#
# display_mode: \"lowest\" | \"pinned\" | \"per_device\"
# icon_style:   \"badge\" | \"number\" | \"ring\" | \"device\" | \"theme\"
#
# Example device aliases:
# [aliases]
# \"device-id\" = \"Desk Mouse\"

";

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayMode {
    #[default]
    Lowest,
    Pinned,
    PerDevice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconStyle {
    #[default]
    Badge,
    Number,
    Ring,
    Device,
    Theme,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub display_mode: DisplayMode,
    pub pinned_device: Option<String>,
    pub icon_style: IconStyle,
    pub include_system_batteries: bool,
    pub auto_hide_when_empty: bool,
    pub low_threshold: u8,
    pub critical_threshold: u8,
    pub notify_low_battery: bool,
    pub hidden_devices: Vec<String>,
    pub aliases: BTreeMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            display_mode: DisplayMode::Lowest,
            pinned_device: None,
            icon_style: IconStyle::Badge,
            include_system_batteries: false,
            auto_hide_when_empty: true,
            low_threshold: 20,
            critical_threshold: 10,
            notify_low_battery: false,
            hidden_devices: Vec::new(),
            aliases: BTreeMap::new(),
        }
    }
}

#[derive(Debug)]
pub enum ConfigError {
    NoHomeDir,
    Io(io::Error),
    Parse(toml::de::Error),
    Serialize(toml::ser::Error),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoHomeDir => write!(f, "neither XDG_CONFIG_HOME nor HOME is set"),
            Self::Io(err) => write!(f, "config I/O error: {err}"),
            Self::Parse(err) => write!(f, "failed to parse config TOML: {err}"),
            Self::Serialize(err) => write!(f, "failed to serialize config TOML: {err}"),
        }
    }
}

impl std::error::Error for ConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::NoHomeDir => None,
            Self::Io(err) => Some(err),
            Self::Parse(err) => Some(err),
            Self::Serialize(err) => Some(err),
        }
    }
}

impl From<io::Error> for ConfigError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<toml::de::Error> for ConfigError {
    fn from(value: toml::de::Error) -> Self {
        Self::Parse(value)
    }
}

impl From<toml::ser::Error> for ConfigError {
    fn from(value: toml::ser::Error) -> Self {
        Self::Serialize(value)
    }
}

impl Config {
    pub fn normalize(&mut self) {
        self.low_threshold = self.low_threshold.clamp(1, 100);
        self.critical_threshold = self.critical_threshold.clamp(1, self.low_threshold);

        self.pinned_device = self
            .pinned_device
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        self.hidden_devices.iter_mut().for_each(|id| {
            let trimmed = id.trim();
            if trimmed.len() != id.len() {
                *id = trimmed.to_owned();
            }
        });
        self.hidden_devices.retain(|id| !id.is_empty());
        self.hidden_devices.sort();
        self.hidden_devices.dedup();

        let cleaned_aliases = self
            .aliases
            .iter()
            .filter_map(|(k, v)| {
                let key = k.trim();
                let val = v.trim();
                if key.is_empty() || val.is_empty() {
                    None
                } else {
                    Some((key.to_owned(), val.to_owned()))
                }
            })
            .collect();
        self.aliases = cleaned_aliases;
    }

    pub fn is_hidden(&self, device_id: &str) -> bool {
        self.hidden_devices.iter().any(|id| id == device_id)
    }

    pub fn set_hidden(&mut self, device_id: &str, hidden: bool) {
        let id = device_id.trim();
        if id.is_empty() {
            return;
        }
        if hidden {
            if !self.is_hidden(id) {
                self.hidden_devices.push(id.to_owned());
                self.hidden_devices.sort();
                self.hidden_devices.dedup();
            }
        } else {
            self.hidden_devices.retain(|entry| entry != id);
        }
    }

    pub fn toggle_pin_device(&mut self, device_id: &str) {
        let id = device_id.trim();
        if id.is_empty() {
            return;
        }
        if self.display_mode == DisplayMode::Pinned && self.pinned_device.as_deref() == Some(id) {
            self.display_mode = DisplayMode::Lowest;
            self.pinned_device = None;
        } else {
            self.display_mode = DisplayMode::Pinned;
            self.pinned_device = Some(id.to_owned());
        }
    }

    pub fn set_low_threshold(&mut self, pct: u8) {
        self.low_threshold = pct.clamp(1, 100);
        if self.critical_threshold > self.low_threshold {
            self.critical_threshold = self.low_threshold;
        }
    }

    pub fn to_toml_string(&self) -> Result<String, ConfigError> {
        let mut normalized = self.clone();
        normalized.normalize();
        let body = toml::to_string_pretty(&normalized)?;
        Ok(format!("{CONFIG_HEADER}{body}"))
    }

    pub fn from_toml_str(input: &str) -> Result<Self, ConfigError> {
        let mut config: Self = toml::from_str(input)?;
        config.normalize();
        Ok(config)
    }

    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let raw = fs::read_to_string(path)?;
        Self::from_toml_str(&raw)
    }

    pub fn load_or_create(path: &Path) -> Result<Self, ConfigError> {
        match fs::read_to_string(path) {
            Ok(raw) => Self::from_toml_str(&raw),
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                let default_cfg = Self::default();
                default_cfg.save_atomic(path)?;
                Ok(default_cfg)
            }
            Err(err) => Err(ConfigError::Io(err)),
        }
    }

    pub fn save_atomic(&self, path: &Path) -> Result<(), ConfigError> {
        let content = self.to_toml_string()?;
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;

        let pid = std::process::id();
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(CONFIG_FILE_NAME);
        let tmp_path = parent.join(format!(".{file_name}.tmp.{pid}.{seq}"));

        let write_result = (|| -> io::Result<()> {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp_path)?;
            file.write_all(content.as_bytes())?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp_path, path)?;
            if let Ok(dir) = File::open(parent) {
                let _ = dir.sync_all();
            }
            Ok(())
        })();

        if let Err(err) = write_result {
            let _ = fs::remove_file(&tmp_path);
            return Err(ConfigError::Io(err));
        }

        Ok(())
    }
}

pub fn default_config_path() -> Result<PathBuf, ConfigError> {
    let xdg = env::var_os("XDG_CONFIG_HOME");
    let home = env::var_os("HOME");
    config_path_from_env(xdg.as_deref(), home.as_deref())
}

pub fn config_path_from_env(
    xdg_config_home: Option<&std::ffi::OsStr>,
    home: Option<&std::ffi::OsStr>,
) -> Result<PathBuf, ConfigError> {
    if let Some(xdg) = xdg_config_home.filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(xdg).join(APP_DIR_NAME).join(CONFIG_FILE_NAME));
    }
    if let Some(home) = home.filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(home)
            .join(".config")
            .join(APP_DIR_NAME)
            .join(CONFIG_FILE_NAME));
    }
    Err(ConfigError::NoHomeDir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    fn temp_dir(name: &str) -> PathBuf {
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!(
            "bat-tray-plasma-test-{}-{}-{}",
            name,
            std::process::id(),
            seq
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn default_values_match_spec() {
        let cfg = Config::default();
        assert_eq!(cfg.display_mode, DisplayMode::Lowest);
        assert_eq!(cfg.pinned_device, None);
        assert_eq!(cfg.icon_style, IconStyle::Badge);
        assert!(!cfg.include_system_batteries);
        assert!(cfg.auto_hide_when_empty);
        assert_eq!(cfg.low_threshold, 20);
        assert_eq!(cfg.critical_threshold, 10);
        assert!(!cfg.notify_low_battery);
        assert!(cfg.hidden_devices.is_empty());
        assert!(cfg.aliases.is_empty());
    }

    #[test]
    fn config_path_prefers_xdg_and_falls_back_to_home() {
        let xdg_path = config_path_from_env(
            Some(OsStr::new("/tmp/xdg-cfg")),
            Some(OsStr::new("/home/tester")),
        )
        .unwrap();
        assert_eq!(
            xdg_path,
            PathBuf::from("/tmp/xdg-cfg/bat-tray-plasma/config.toml")
        );

        let home_path = config_path_from_env(None, Some(OsStr::new("/home/tester"))).unwrap();
        assert_eq!(
            home_path,
            PathBuf::from("/home/tester/.config/bat-tray-plasma/config.toml")
        );

        let empty_xdg =
            config_path_from_env(Some(OsStr::new("")), Some(OsStr::new("/home/tester"))).unwrap();
        assert_eq!(
            empty_xdg,
            PathBuf::from("/home/tester/.config/bat-tray-plasma/config.toml")
        );

        assert!(config_path_from_env(None, None).is_err());
    }

    #[test]
    fn round_trip_toml_and_atomic_save() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("nested").join("config.toml");

        let mut cfg = Config {
            display_mode: DisplayMode::Pinned,
            pinned_device: Some("aa-bb-cc-dd".to_owned()),
            icon_style: IconStyle::Ring,
            include_system_batteries: true,
            auto_hide_when_empty: false,
            low_threshold: 25,
            critical_threshold: 12,
            notify_low_battery: true,
            hidden_devices: vec!["dev-b".to_owned(), "dev-a".to_owned(), "dev-a".to_owned()],
            aliases: BTreeMap::from([
                ("aa-bb-cc-dd".to_owned(), "Wireless Mouse".to_owned()),
                ("kb-01".to_owned(), "Mechanical Keyboard".to_owned()),
            ]),
        };

        cfg.save_atomic(&path).expect("save atomic");
        let loaded = Config::load(&path).expect("load config");

        cfg.normalize();
        assert_eq!(loaded, cfg);
        assert_eq!(loaded.hidden_devices, vec!["dev-a", "dev-b"]);

        let entries: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(entries.len(), 1, "no leftover temp files should remain");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_or_create_initializes_defaults_on_first_run() {
        let dir = temp_dir("first-run");
        let path = dir.join("bat-tray-plasma").join("config.toml");
        assert!(!path.exists());

        let cfg = Config::load_or_create(&path).expect("load_or_create");
        assert_eq!(cfg, Config::default());
        assert!(path.exists());

        let reloaded = Config::load(&path).expect("reload");
        assert_eq!(reloaded, Config::default());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn partial_toml_uses_defaults_and_normalizes_thresholds() {
        let partial = r#"
display_mode = "per_device"
low_threshold = 8
critical_threshold = 15
pinned_device = "   "
"#;
        let cfg = Config::from_toml_str(partial).expect("parse partial");
        assert_eq!(cfg.display_mode, DisplayMode::PerDevice);
        assert_eq!(cfg.icon_style, IconStyle::Badge);
        assert_eq!(cfg.low_threshold, 8);
        assert_eq!(cfg.critical_threshold, 8);
        assert_eq!(cfg.pinned_device, None);
    }

    #[test]
    fn toggle_pin_and_hidden_helpers() {
        let mut cfg = Config::default();
        cfg.toggle_pin_device("mouse-1");
        assert_eq!(cfg.display_mode, DisplayMode::Pinned);
        assert_eq!(cfg.pinned_device.as_deref(), Some("mouse-1"));

        cfg.toggle_pin_device("mouse-1");
        assert_eq!(cfg.display_mode, DisplayMode::Lowest);
        assert_eq!(cfg.pinned_device, None);

        cfg.set_hidden("headset-1", true);
        assert!(cfg.is_hidden("headset-1"));
        cfg.set_hidden("headset-1", false);
        assert!(!cfg.is_hidden("headset-1"));
    }
}
