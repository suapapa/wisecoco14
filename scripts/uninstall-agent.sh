#!/usr/bin/env bash
set -euo pipefail

PLIST="$HOME/Library/LaunchAgents/dev.wisecoco.bard.plist"
if [[ -f "$PLIST" ]]; then
  launchctl unload "$PLIST" 2>/dev/null || true
  rm -f "$PLIST"
  echo "Unloaded and removed $PLIST"
else
  echo "LaunchAgent not installed at $PLIST"
fi
