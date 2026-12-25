#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
BUILD_CONFIG="${1:-release}"
"$ROOT_DIR/scripts/build-app.sh" "$BUILD_CONFIG"

BIN_DIR="$(swift build --package-path "$ROOT_DIR/macos" -c "$BUILD_CONFIG" --show-bin-path)"
INSTALL_DIR="$HOME/Library/Application Support/WisecocoBar/bin"
LOG_DIR="$HOME/Library/Logs/WisecocoBar"
PLIST="$HOME/Library/LaunchAgents/dev.wisecoco.bard.plist"

mkdir -p "$INSTALL_DIR" "$LOG_DIR" "$HOME/Library/LaunchAgents"
cp -f "$BIN_DIR/wisecoco-bard" "$INSTALL_DIR/wisecoco-bard"
cp -f "$BIN_DIR/wisecoco-ctl" "$INSTALL_DIR/wisecoco-ctl"
chmod +x "$INSTALL_DIR/wisecoco-bard" "$INSTALL_DIR/wisecoco-ctl"

cat > "$PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>dev.wisecoco.bard</string>
  <key>ProgramArguments</key>
  <array>
    <string>$INSTALL_DIR/wisecoco-bard</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <true/>
  <key>StandardOutPath</key>
  <string>$LOG_DIR/bard.out.log</string>
  <key>StandardErrorPath</key>
  <string>$LOG_DIR/bard.err.log</string>
</dict>
</plist>
EOF

launchctl unload "$PLIST" 2>/dev/null || true
launchctl load "$PLIST"

echo "Installed and started dev.wisecoco.bard!"
echo "Logs: $LOG_DIR/bard.out.log"
echo "Check status: \"$INSTALL_DIR/wisecoco-ctl\" status"
