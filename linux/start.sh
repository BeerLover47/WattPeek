#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
if [ -x "$SCRIPT_DIR/wattpeek" ]; then
    BIN="$SCRIPT_DIR/wattpeek"
    RULES="$SCRIPT_DIR/60-wattpeek-hid.rules"
else
    BIN="$ROOT/target/release/wattpeek"
    RULES="$ROOT/linux/60-wattpeek-hid.rules"
fi

if [ ! -x "$BIN" ]; then
    if ! command -v cargo >/dev/null 2>&1; then
        echo "[WattPeek] Rust/Cargo not found. Install from https://rustup.rs/"
        exit 1
    fi
    echo "[WattPeek] Building release binary..."
    (cd "$ROOT" && cargo build --release -p wattpeek)
fi

if [ ! -f /etc/udev/rules.d/60-wattpeek-hid.rules ] && [ -f "$RULES" ]; then
    echo "[WattPeek] Tip: if USB dongles require permissions, install udev rules:"
    echo "  sudo cp \"$RULES\" /etc/udev/rules.d/ && sudo udevadm control --reload-rules && sudo udevadm trigger"
fi

if [[ " $* " == *" --diag "* ]]; then
    exec "$BIN" "$@"
fi

nohup "$BIN" "$@" >/dev/null 2>&1 &
