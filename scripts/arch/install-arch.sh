#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
APP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/cleanpulse/app"
ICON_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/128x128/apps"
DESKTOP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"

# Verify build toolchain prerequisites
for tool in cargo npm; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "Missing required build tool: $tool"
        echo "Install build tools on Arch / Omarchy with:"
        echo "  sudo pacman -S --needed rust nodejs npm"
        exit 1
    fi
done

# Verify Arch Linux native WebKitGTK 4.1 build dependencies (NOT legacy AUR webkit2gtk)
if command -v pkg-config >/dev/null 2>&1; then
    if ! pkg-config --exists webkit2gtk-4.1 gtk+-3.0; then
        echo "Missing required system libraries for cleanpulse-desktop (webkit2gtk-4.1 / gtk3)."
        echo "Install them on Arch / Omarchy with:"
        echo "  sudo pacman -S --needed webkit2gtk-4.1 gtk3 pkgconf"
        exit 1
    fi
else
    echo "Missing pkgconf (pkg-config). Install required dependencies on Arch / Omarchy with:"
    echo "  sudo pacman -S --needed webkit2gtk-4.1 gtk3 pkgconf"
    exit 1
fi

echo "[1/5] Building Vue 3 frontend..."
cd "$ROOT_DIR/frontend"
npm install
npm run build

echo "[2/5] Building Rust backend + native WebKitGTK desktop app (release)..."
cd "$ROOT_DIR/backend"
cargo build --release --bins

echo "[3/5] Installing binaries, frontend, and icon into $APP_DIR..."
mkdir -p "$APP_DIR/frontend" "$ICON_DIR" "$DESKTOP_DIR" "$UNIT_DIR"
cp "$ROOT_DIR/backend/target/release/cleanpulse" "$APP_DIR/cleanpulse"
cp "$ROOT_DIR/backend/target/release/cleanpulse-desktop" "$APP_DIR/cleanpulse-desktop"
chmod +x "$APP_DIR/cleanpulse" "$APP_DIR/cleanpulse-desktop"
rm -rf "$APP_DIR/frontend"/*
cp -r "$ROOT_DIR/frontend/dist/." "$APP_DIR/frontend/"

ICON_FIELD="cleanpulse"
if [ -f "$ROOT_DIR/assets/cleanpulse.png" ]; then
    cp "$ROOT_DIR/assets/cleanpulse.png" "$APP_DIR/cleanpulse.png"
    cp "$ROOT_DIR/assets/cleanpulse.png" "$ICON_DIR/cleanpulse.png"
    ICON_FIELD="$APP_DIR/cleanpulse.png"
fi
if [ -f "$ROOT_DIR/assets/cleanpulse.ico" ]; then
    cp "$ROOT_DIR/assets/cleanpulse.ico" "$APP_DIR/cleanpulse.ico"
fi

echo "[4/5] Installing desktop launcher entry ($DESKTOP_DIR/cleanpulse.desktop)..."
cat > "$DESKTOP_DIR/cleanpulse.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=CleanPulse
Comment=Self-healing proxy/VPN orchestrator and Clean-IP scanner
Exec=$APP_DIR/cleanpulse-desktop --port 7777 --mixed-port 10818
Icon=$ICON_FIELD
Terminal=false
Categories=Network;Utility;
StartupWMClass=cleanpulse-desktop
EOF
chmod 644 "$DESKTOP_DIR/cleanpulse.desktop"
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$DESKTOP_DIR" >/dev/null 2>&1 || true
fi

echo "[5/5] Installing systemd --user service..."
cp "$ROOT_DIR/scripts/arch/cleanpulse.service" "$UNIT_DIR/cleanpulse.service"
systemctl --user daemon-reload
systemctl --user enable cleanpulse.service

echo ""
echo "Installed CleanPulse safely (System Proxy, TUN, and live Windscribe are OFF by default)."
echo "  Launch desktop app:  $APP_DIR/cleanpulse-desktop  (or search 'CleanPulse' in Omarchy launcher)"
echo "  Background service:  systemctl --user start cleanpulse.service"
echo "  Dashboard URL:       http://127.0.0.1:7777"
echo ""
echo "Optional TUN capability (only if you intentionally want TUN mode):"
echo "  sudo setcap cap_net_admin,cap_net_bind_service=+eip \"\${XDG_DATA_HOME:-\$HOME/.local/share}/cleanpulse/bin/sing-box\""
echo ""
if [ -f "$ROOT_DIR/docs/hyprland-rules.conf" ]; then
    echo "Optional Hyprland rules (NOT applied automatically — copy into ~/.config/hypr/hyprland.conf):"
    echo "--------------------------------------------------------------------------------"
    cat "$ROOT_DIR/docs/hyprland-rules.conf"
    echo "--------------------------------------------------------------------------------"
fi
