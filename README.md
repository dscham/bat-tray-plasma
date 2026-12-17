# bat-tray-plasma

A minimal, vendor-agnostic Linux system tray battery daemon written in Rust for **KDE Plasma** (and any desktop supporting `StatusNotifierItem`).

> **Transparency note:** This project is explicitly **AI-coded** (built with AI coding agents and tested on real Linux/KDE Plasma hardware).

## Why?

The Linux kernel and **UPower** already track battery levels for most wireless peripherals (Logitech LIGHTSPEED/Unifying/Bolt via `hid-logitech-hidpp`, Bluetooth mice/keyboards/headsets, DualSense/Xbox controllers, etc.)—without needing vendor daemons running in the background.

On desktop Linux setups (especially KDE Plasma 6 on Wayland), getting a clean tray icon with live percentage and a hover overview of all wireless devices usually means either:
- running heavy vendor-specific apps (e.g., Solaar, OpenRazer, HeadsetControl) that can also contend with HID++ configurators, or
- installing third-party Plasma QML widgets that run directly inside `plasmashell`.

`bat-tray-plasma` takes a simpler approach: one tiny standalone Rust daemon (~3–6 MB RAM, ~0% idle CPU) that listens to **UPower** over D-Bus and exposes a native **StatusNotifierItem** tray icon, all-device hover tooltip, and **DBusMenu** settings backed by a plain TOML config file.

## Status

Initial repository scaffold — Rust implementation coming next.

## Planned Features

- **100% UPower D-Bus, event-driven:** Zero polling and never touches `/dev/hidraw*`, so it will never collide with tools like `g502-hub`, `g502-hub-web`, or `Solaar`.
- **Tray icon + hover overview:** See live battery status directly on the tray icon (percentage badge, ring, or native Plasma theme icon) and hover to view **all** connected wireless devices at once.
- **Native tray settings backed by TOML:** Toggle display mode (lowest battery / pinned device / per-device icons), icon style, hidden devices, auto-hide when empty, and low-battery warnings directly from the tray menu—all persisted to `~/.config/bat-tray-plasma/config.toml`.
- **Safe & portable:** Runs as an isolated `systemd --user` service using standard `org.kde.StatusNotifierItem` + `DBusMenu` (cannot freeze `plasmashell`; works on KDE Plasma, XFCE, GNOME with AppIndicator, Waybar, etc.).
- **One-command user install:** Copy/paste user-level installer (no `sudo` required) into `~/.local/bin` + `systemd --user` service, with clean uninstall.

## Development Setup

This project uses [mise](https://mise.jdx.dev/) for the Rust toolchain and dev tasks:

```sh
mise trust
mise install
mise run check
mise run test
mise run lint
mise run build
```

## License

Licensed under the [0BSD License](LICENSE).
