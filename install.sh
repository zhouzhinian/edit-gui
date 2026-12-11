#!/bin/sh
# Build Edit GUI and install it for the current user.
set -eu

cd "$(dirname "$0")"

echo "==> building (release)"
cargo build --release

BIN_DIR="${BIN_DIR:-$HOME/.local/bin}"
APP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
ICON_ROOT="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor"

echo "==> installing binary to $BIN_DIR"
install -Dm755 target/release/edit-gui "$BIN_DIR/edit-gui"

echo "==> installing desktop entry"
install -Dm644 assets/edit-gui.desktop "$APP_DIR/edit-gui.desktop"

echo "==> installing icons"
install -Dm644 assets/edit-gui.png "$ICON_ROOT/256x256/apps/edit-gui.png"
install -Dm644 assets/edit-gui.svg "$ICON_ROOT/scalable/apps/edit-gui.svg"
for size in 16 24 32 48 64 128; do
    install -Dm644 "assets/icons/$size/edit-gui.png" "$ICON_ROOT/${size}x${size}/apps/edit-gui.png"
done

command -v update-desktop-database >/dev/null 2>&1 \
    && update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true

echo
echo "完成。现在可以从应用菜单中搜索 “Edit GUI”，或者直接运行：edit-gui"
