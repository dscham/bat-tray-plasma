# AGENTS.md

Instructions and architecture conventions for AI agents and contributors working on `bat-tray-plasma`.

## AI Authorship Policy

This project is explicitly **AI-coded**. Be transparent about AI involvement everywhere:

- Keep the AI-coded disclosure accurate and clearly visible in `README.md`.
- Note AI authorship honestly in commit messages (for example, `AI-Coded: yes` / concise note on what was tested on real hardware vs. unit tests).
- Never disguise or obscure AI assistance in docs, PRs, issues, or release notes.

## Project Goal

`bat-tray-plasma` is a tiny, vendor-agnostic Linux system tray daemon written in **Rust** for KDE Plasma (Wayland/X11) and any other desktop supporting the freedesktop/KDE **StatusNotifierItem (SNI)** specification.

It monitors wireless peripheral batteries (and optionally system batteries) via **UPower over D-Bus**, renders a crisp tray icon + multi-device hover tooltip, and exposes interactive settings directly in the tray's native **DBusMenu** backed by a TOML config file.

## Architecture & Hard Constraints

1. **UPower D-Bus only — zero direct hardware access**
   - Read battery state exclusively from `org.freedesktop.UPower` on the system bus using pure Rust (`zbus`).
   - Subscribe to `PropertiesChanged`, `DeviceAdded`, and `DeviceRemoved` signals (event-driven, zero polling loops).
   - **Never** open `/dev/hidraw*`, USB devices, Bluetooth sockets, or vendor-specific sysfs nodes. This avoids HID++ contention with configurators such as `g502-hub`, `g502-hub-web`, `Solaar`, or `libratbag`.
   - Default to peripheral batteries (`PowerSupply == false` and `IsPresent == true`), with an opt-in config toggle to also include system/laptop batteries (`PowerSupply == true`).

2. **Minimal footprint — no GUI toolkits in the resident daemon**
   - Use `StatusNotifierItem` + `DBusMenu` (`ksni`) directly over session D-Bus.
   - Do **not** link GTK, Qt, Electron, or heavy font/rendering stacks into the daemon. Target ~3–6 MB RSS and ~0% idle CPU.
   - Never run code inside `plasmashell` (no Plasma QML plasmoids); run strictly as an isolated `systemd --user` service.

3. **TOML as single source of truth**
   - Config path: `$XDG_CONFIG_HOME/bat-tray-plasma/config.toml` (falling back to `~/.config/bat-tray-plasma/config.toml`).
   - Settings changed from the tray's native `DBusMenu` (device pinning, display mode, icon style, hidden devices, low-battery notification thresholds, auto-hide) must apply immediately and persist atomically (`write temp file` + `fsync` + `rename`) back to `config.toml`.
   - Support opening `config.toml` via `xdg-open` and live reloading from the menu (and `SIGHUP` if implemented).

4. **HiDPI-clean tray icons**
   - Support standard icon-theme icons (`IconName` / `OverlayIconName` for native battery-level and device-class icons like mouse, keyboard, headset, gamepad) as well as dynamic pure-Rust ARGB32 big-endian `IconPixmap` rendering (32×32 and 64×64) for crisp `%` badges/numbers/rings on both 1× and 2× Plasma panels—rendered only on UPower events with zero extra crate dependencies.
   - Use SNI `Status` cleanly (`Active`, `Passive` for auto-hide when no matching devices are connected, `NeedsAttention` for low battery).
   - Keep the SNI `ToolTip` clear and readable, listing every active matching device with its name/alias, percentage, and charging state.

5. **Easy single copy/paste user install (no root required)**
   - Ship a clean `systemd --user` service unit (`bat-tray-plasma.service`) and a single-command user-level installer (`scripts/install.sh`) that installs the binary to `~/.local/bin/bat-tray-plasma`, writes the unit to `~/.config/systemd/user/bat-tray-plasma.service`, and runs `systemctl --user daemon-reload && systemctl --user enable --now bat-tray-plasma.service`.
   - The installer should support both grabbing a prebuilt GitHub Release binary (when available) and falling back to a local `cargo build --release` when run from a clone, plus an `--uninstall` flag for clean removal.
   - Wire `mise run install` / `mise run uninstall` to this flow and include a GitHub Actions workflow to run tests/lints and publish release binaries on tags.

## Development Environment

This repo uses **`mise`** (`mise.toml`) to manage the Rust toolchain and common tasks:

```sh
mise trust
mise install
mise run check
mise run test
mise run lint
mise run build
```

## Coding & Testing Conventions

- Keep pure domain logic (TOML config parsing/defaults/saving, UPower device model/filtering/sorting, tooltip formatting, low-battery state machine, icon theme mapping and ARGB32 rendering) decoupled from live D-Bus I/O so `cargo test` runs completely offline without requiring a desktop session or physical hardware.
- Keep `cargo fmt --all -- --check` and `cargo clippy --all-targets -- -D warnings` passing cleanly with zero warnings before committing.
- Prefer small, focused modules and minimal crate dependencies.
- Verify real-world behavior on KDE Plasma 6 (tray icon visibility, hover tooltip rendering, DBusMenu toggles persisting to `config.toml`, device disconnect/reconnect, idle RSS/CPU) when making user-facing changes.

## License

`0BSD` — see [LICENSE](LICENSE).
