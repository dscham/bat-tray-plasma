#!/bin/sh
set -eu

REPO="${BAT_TRAY_REPO:-dscham/bat-tray-plasma}"
BINARY_NAME="bat-tray-plasma"
SERVICE_NAME="bat-tray-plasma.service"
BIN_DIR="${BAT_TRAY_BIN_DIR:-$HOME/.local/bin}"
CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}"
UNIT_DIR="${BAT_TRAY_UNIT_DIR:-$CONFIG_HOME/systemd/user}"

MODE="install"
FROM_SOURCE=0

usage() {
    cat <<EOF
Usage: install.sh [OPTIONS]

User-level installer for $BINARY_NAME (no root/sudo required).

Options:
  --from-source   Build locally with cargo instead of downloading a release binary
  --uninstall     Stop/disable the systemd user service and remove installed files
  -h, --help      Show this help message
EOF
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --uninstall)
            MODE="uninstall"
            ;;
        --from-source)
            FROM_SOURCE=1
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            printf 'Error: unknown option: %s\n' "$1" >&2
            usage >&2
            exit 2
            ;;
    esac
    shift
done

systemd_available() {
    command -v systemctl >/dev/null 2>&1 && systemctl --user show-environment >/dev/null 2>&1
}

uninstall() {
    if systemd_available; then
        systemctl --user disable --now "$SERVICE_NAME" 2>/dev/null || true
    fi

    rm -f "$UNIT_DIR/$SERVICE_NAME"
    rm -f "$BIN_DIR/$BINARY_NAME"

    if systemd_available; then
        systemctl --user daemon-reload 2>/dev/null || true
        systemctl --user reset-failed "$SERVICE_NAME" 2>/dev/null || true
    fi

    printf 'Uninstalled %s from %s and %s.\n' "$BINARY_NAME" "$BIN_DIR" "$UNIT_DIR"
    printf 'Config file (if present) was kept at: %s/%s/config.toml\n' "$CONFIG_HOME" "$BINARY_NAME"
}

detect_target() {
    os="$(uname -s)"
    if [ "$os" != "Linux" ]; then
        printf 'Error: %s only supports Linux (detected %s).\n' "$BINARY_NAME" "$os" >&2
        exit 1
    fi
    arch="$(uname -m)"
    case "$arch" in
        x86_64|amd64)
            printf 'x86_64-unknown-linux-gnu'
            ;;
        aarch64|arm64)
            printf 'aarch64-unknown-linux-gnu'
            ;;
        *)
            printf ''
            ;;
    esac
}

find_local_repo_root() {
    if [ -f "./Cargo.toml" ] && grep -q 'name = "bat-tray-plasma"' "./Cargo.toml" 2>/dev/null; then
        pwd
        return 0
    fi
    if [ -n "${0:-}" ] && [ -f "$0" ]; then
        script_dir="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
        candidate="$(CDPATH= cd -- "$script_dir/.." && pwd)"
        if [ -f "$candidate/Cargo.toml" ] && grep -q 'name = "bat-tray-plasma"' "$candidate/Cargo.toml" 2>/dev/null; then
            printf '%s' "$candidate"
            return 0
        fi
    fi
    return 1
}

download_file() {
    url="$1"
    dest="$2"
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL "$url" -o "$dest"
        return $?
    elif command -v wget >/dev/null 2>&1; then
        wget -qO "$dest" "$url"
        return $?
    else
        return 1
    fi
}

write_service_unit() {
    mkdir -p "$UNIT_DIR"
    exec_path="$BIN_DIR/$BINARY_NAME"
    if [ "$BIN_DIR" = "$HOME/.local/bin" ]; then
        exec_path="%h/.local/bin/$BINARY_NAME"
    fi

    cat > "$UNIT_DIR/$SERVICE_NAME" <<EOF
[Unit]
Description=UPower battery status tray daemon
Documentation=https://github.com/$REPO
PartOf=graphical-session.target
After=graphical-session.target
StartLimitIntervalSec=60
StartLimitBurst=5

[Service]
Type=simple
ExecStart=$exec_path
ExecReload=/bin/kill -HUP \$MAINPID
Restart=on-failure
RestartSec=3

[Install]
WantedBy=graphical-session.target
EOF
}

install_binary() {
    src="$1"
    mkdir -p "$BIN_DIR"
    tmp_bin="$BIN_DIR/.${BINARY_NAME}.tmp.$$"
    cp "$src" "$tmp_bin"
    chmod 0755 "$tmp_bin"
    mv -f "$tmp_bin" "$BIN_DIR/$BINARY_NAME"
}

if [ "$MODE" = "uninstall" ]; then
    uninstall
    exit 0
fi

TARGET="$(detect_target)"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT HUP INT TERM

INSTALLED_FROM=""

if [ "$FROM_SOURCE" -eq 0 ] && [ -n "$TARGET" ]; then
    ARCHIVE_NAME="${BINARY_NAME}-${TARGET}.tar.gz"
    TARBALL_URL="https://github.com/$REPO/releases/latest/download/${ARCHIVE_NAME}"
    TARBALL_PATH="$TMP_DIR/${ARCHIVE_NAME}"
    CHECKSUM_PATH="$TMP_DIR/${ARCHIVE_NAME}.sha256"
    printf 'Checking for prebuilt release (%s)...\n' "$TARGET"
    if download_file "$TARBALL_URL" "$TARBALL_PATH" 2>/dev/null; then
        if command -v sha256sum >/dev/null 2>&1 && download_file "${TARBALL_URL}.sha256" "$CHECKSUM_PATH" 2>/dev/null; then
            if ! (cd "$TMP_DIR" && sha256sum -c "$CHECKSUM_PATH" >/dev/null 2>&1); then
                printf 'Error: SHA-256 checksum verification failed for %s\n' "$ARCHIVE_NAME" >&2
                exit 1
            fi
            printf 'Verified SHA-256 checksum for %s.\n' "$ARCHIVE_NAME"
        fi
        if tar -xzf "$TARBALL_PATH" -C "$TMP_DIR" 2>/dev/null; then
            BIN_CANDIDATE="$(find "$TMP_DIR" -maxdepth 3 -type f -name "$BINARY_NAME" | head -n 1 || true)"
            if [ -n "$BIN_CANDIDATE" ] && [ -f "$BIN_CANDIDATE" ]; then
                install_binary "$BIN_CANDIDATE"
                INSTALLED_FROM="release ($TARGET)"
            fi
        fi
    fi
fi

if [ -z "$INSTALLED_FROM" ]; then
    if REPO_ROOT="$(find_local_repo_root)"; then
        if ! command -v cargo >/dev/null 2>&1; then
            printf 'Error: cargo not found in PATH; install Rust or mise first.\n' >&2
            exit 1
        fi
        printf 'Building %s from local checkout (%s)...\n' "$BINARY_NAME" "$REPO_ROOT"
        (cd "$REPO_ROOT" && cargo build --release)
        install_binary "$REPO_ROOT/target/release/$BINARY_NAME"
        INSTALLED_FROM="local source build"
    else
        printf 'Error: no prebuilt release binary available for "%s" and not inside a local repository checkout.\n' "${TARGET:-$(uname -m)}" >&2
        printf 'Clone https://github.com/%s and run ./scripts/install.sh --from-source\n' "$REPO" >&2
        exit 1
    fi
fi

write_service_unit

if systemd_available; then
    systemctl --user daemon-reload
    systemctl --user enable "$SERVICE_NAME" >/dev/null
    systemctl --user restart "$SERVICE_NAME"
    printf 'Installed %s (%s) and started %s.\n' "$BINARY_NAME" "$INSTALLED_FROM" "$SERVICE_NAME"
    printf 'Check status with: systemctl --user status %s\n' "$SERVICE_NAME"
else
    printf 'Installed %s (%s) to %s/%s and wrote %s/%s.\n' \
        "$BINARY_NAME" "$INSTALLED_FROM" "$BIN_DIR" "$BINARY_NAME" "$UNIT_DIR" "$SERVICE_NAME"
    printf 'Start later inside a desktop session with:\n'
    printf '  systemctl --user daemon-reload && systemctl --user enable --now %s\n' "$SERVICE_NAME"
fi

case ":${PATH:-}:" in
    *":$BIN_DIR:"*) ;;
    *)
        printf 'Note: %s is not in your PATH (the systemd user service still runs fine).\n' "$BIN_DIR"
        ;;
esac
