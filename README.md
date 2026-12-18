# bat-tray-plasma

A minimal, vendor-agnostic Linux system tray battery daemon written in pure Rust for **KDE Plasma** (Wayland/X11) and any desktop supporting the freedesktop/KDE **StatusNotifierItem (SNI)** specification.

> **Transparency note:** This project is explicitly **AI-coded** (built with AI coding agents and tested on real Linux/KDE Plasma hardware).

## Why?

The Linux kernel and **UPower** already track battery levels for most wireless peripherals (Logitech LIGHTSPEED/Unifying/Bolt via `hid-logitech-hidpp`, Bluetooth mice/keyboards/headsets, DualSense/Xbox controllers, etc.)—without needing vendor daemons running in the background.

On desktop Linux setups (especially KDE Plasma 6 on Wayland), getting a clean tray icon with live battery status and a hover overview of all wireless devices usually means either:
- running heavy vendor-specific apps (e.g., Solaar, OpenRazer, HeadsetControl) that can contend with HID++ configurators, or
- installing third-party Plasma QML widgets that run directly inside `plasmashell`.

`bat-tray-plasma` takes a simpler approach: one tiny standalone pure-Rust daemon (no GTK/Qt/C-library GUI deps, ~0% idle CPU) that listens to **UPower** over D-Bus and exposes a native **StatusNotifierItem** tray icon, all-device hover tooltip, and **DBusMenu** settings backed by a plain TOML config file.

## Features

- **100% UPower D-Bus, event-driven:** Subscribes to `DeviceAdded`, `DeviceRemoved`, and `PropertiesChanged` signals with zero polling and never touches `/dev/hidraw*`, so it never collides with tools like `g502-hub`, `g502-hub-web`, `Solaar`, or `libratbag`.
- **Multi-device hover overview:** Hover the tray icon to inspect **all** active connected devices with their name/alias, percentage, and charging state.
- **Flexible HiDPI-clean tray icons:**
  - `badge` — battery outline + bold live `%` (32×32 & 64×64 ARGB32, color-coded for normal, charging, low, and critical)
  - `number` — large live `%` + horizontal color charge bar
  - `ring` — anti-aliased circular gauge + live `%`
  - `device` — native system theme device-class icon (mouse, keyboard, headset, headphones, gamepad, etc.) with charging/low status overlay
  - `theme` — native freedesktop/Breeze symbolic battery icon (`battery-*-symbolic`)
- **Native DBusMenu settings backed by TOML:** Pin a device, switch display mode (`lowest` / `pinned` / `per_device`), switch icon style, include/exclude system laptop batteries, hide individual devices, toggle auto-hide (`Status::Passive`), configure optional desktop notifications, open `config.toml`, or reload config—all applied immediately and saved atomically.
- **Safe & isolated:** Runs as a `systemd --user` service (never inside `plasmashell`), supports live reload via `SIGHUP` or `systemctl --user reload bat-tray-plasma`, and works on KDE Plasma, XFCE, GNOME (with AppIndicator), Waybar, and other SNI hosts.

## Installation

### Requirements

- Linux with **UPower** running (`org.freedesktop.UPower` on the system D-Bus)
- A desktop environment / bar supporting **StatusNotifierItem** (KDE Plasma 5/6, XFCE, GNOME with AppIndicator, Waybar, etc.)

### Quick Install (Prebuilt Binary, No `sudo` Required)

This downloads the latest prebuilt `x86_64` release tarball from [GitHub Releases](https://github.com/dscham/bat-tray-plasma/releases/latest), verifies its SHA-256 checksum, installs the binary to `~/.local/bin/bat-tray-plasma`, writes `~/.config/systemd/user/bat-tray-plasma.service`, and enables/starts the user service:

```sh
curl -fsSL https://raw.githubusercontent.com/dscham/bat-tray-plasma/main/scripts/install.sh | sh
```

Or with `wget`:

```sh
wget -qO- https://raw.githubusercontent.com/dscham/bat-tray-plasma/main/scripts/install.sh | sh
```

> Re-running the same command later upgrades `bat-tray-plasma` in place and restarts the service while preserving your `config.toml`.

### Manual Release Install

If you prefer not to pipe a script to `sh`, download `bat-tray-plasma-x86_64-unknown-linux-gnu.tar.gz` (and `.sha256`) from [GitHub Releases](https://github.com/dscham/bat-tray-plasma/releases/latest):

```sh
sha256sum -c bat-tray-plasma-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -xzf bat-tray-plasma-x86_64-unknown-linux-gnu.tar.gz
install -Dm755 bat-tray-plasma-x86_64-unknown-linux-gnu/bat-tray-plasma ~/.local/bin/bat-tray-plasma
install -Dm644 bat-tray-plasma-x86_64-unknown-linux-gnu/packaging/bat-tray-plasma.service ~/.config/systemd/user/bat-tray-plasma.service
systemctl --user daemon-reload
systemctl --user enable --now bat-tray-plasma.service
```

### Build & Install from Source

Works on any Linux architecture (including `aarch64`) using Rust or [mise](https://mise.jdx.dev/):

```sh
git clone https://github.com/dscham/bat-tray-plasma.git
cd bat-tray-plasma
mise trust
mise install
mise run install
```

Without `mise` (with `cargo` already installed):

```sh
git clone https://github.com/dscham/bat-tray-plasma.git
cd bat-tray-plasma
./scripts/install.sh --from-source
```

### Uninstall

Stops/disables the user service and removes the binary and unit file (your `config.toml` is left untouched):

```sh
curl -fsSL https://raw.githubusercontent.com/dscham/bat-tray-plasma/main/scripts/install.sh | sh -s -- --uninstall
```

Or from a local clone:

```sh
mise run uninstall
```

### Managing the Service

```sh
systemctl --user status bat-tray-plasma.service
systemctl --user reload bat-tray-plasma.service   # sends SIGHUP to reload config.toml
systemctl --user restart bat-tray-plasma.service
journalctl --user -u bat-tray-plasma.service -f
```

## Configuration

The daemon reads and writes `$XDG_CONFIG_HOME/bat-tray-plasma/config.toml` (defaulting to `~/.config/bat-tray-plasma/config.toml`) and auto-creates defaults on first launch. Changes made in the tray menu are written back atomically.

Example `config.toml`:

```toml
# "lowest" | "pinned" | "per_device"
display_mode = "lowest"

# Optional device ID when display_mode = "pinned" (also set by clicking a device in the tray menu)
# pinned_device = "example-mouse-id"

# "badge" | "number" | "ring" | "device" | "theme"
icon_style = "badge"

# Include system/laptop batteries (UPower PowerSupply == true)
include_system_batteries = false

# Set SNI status to Passive when no visible battery devices are connected
auto_hide_when_empty = true

# Low and critical warning thresholds (percentages)
low_threshold = 20
critical_threshold = 10

# Optional org.freedesktop.Notifications alerts (off by default to avoid duplicating KDE's alerts)
notify_low_battery = false

# Device IDs hidden from the tray icon and tooltip
hidden_devices = []

# Optional custom display labels keyed by stable UPower device ID (serial, native path, or object path)
[aliases]
# "example-mouse-id" = "Desk Mouse"
# "example-headset-id" = "Wireless Headset"
```

## Development & Auto-Releases

This project uses [mise](https://mise.jdx.dev/) for the Rust toolchain and common tasks:

```sh
mise trust
mise install
mise run check
mise run test
mise run lint
mise run build
```

All unit tests run completely offline without requiring a live D-Bus session or physical hardware.

**Automatic GitHub Releases:** Every push to `main` checks `version` in `Cargo.toml`. When tag `v<version>` does not yet exist, GitHub Actions automatically verifies formatting, clippy, unit tests, and installer syntax, builds the `x86_64-unknown-linux-gnu` release tarball + SHA-256 checksum, tags `v<version>`, and publishes the GitHub Release.

## License

Licensed under the [0BSD License](LICENSE).
