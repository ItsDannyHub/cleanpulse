#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
APP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/cleanpulse/app"
UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"

echo "[1/4] Building Vue 3 frontend..."
cd "$ROOT_DIR/frontend"
npm install
npm run build

echo "[2/4] Building Rust backend (release)..."
cd "$ROOT_DIR/backend"
cargo build --release

echo "[3/4] Installing into $APP_DIR..."
mkdir -p "$APP_DIR/frontend" "$UNIT_DIR"
cp "$ROOT_DIR/backend/target/release/cleanpulse" "$APP_DIR/cleanpulse"
chmod +x "$APP_DIR/cleanpulse"
rm -rf "$APP_DIR/frontend"/*
cp -r "$ROOT_DIR/frontend/dist/." "$APP_DIR/frontend/"

echo "[4/4] Installing systemd --user service..."
cp "$ROOT_DIR/scripts/arch/cleanpulse.service" "$UNIT_DIR/cleanpulse.service"
systemctl --user daemon-reload
systemctl --user enable cleanpulse.service

echo ""
echo "Installed CleanPulse safely (System Proxy, TUN, and live Windscribe are OFF by default)."
echo "Start now:     systemctl --user start cleanpulse.service"
echo "Dashboard URL: http://127.0.0.1:7777"
echo "Optional TUN capability (only if you intentionally want TUN mode):"
echo "  sudo setcap cap_net_admin,cap_net_bind_service=+eip \"\${XDG_DATA_HOME:-\$HOME/.local/share}/cleanpulse/bin/sing-box\""
