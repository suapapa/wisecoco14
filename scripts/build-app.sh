#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
PKG_DIR="$ROOT_DIR/macos"
BUILD_CONFIG="${1:-debug}"
CERT_NAME="${WISECOCO_SIGN_IDENTITY:-WisecocoBar Local Dev}"

echo "Building WisecocoBar ($BUILD_CONFIG)..."
swift build --package-path "$PKG_DIR" -c "$BUILD_CONFIG"

BIN_DIR="$(swift build --package-path "$PKG_DIR" -c "$BUILD_CONFIG" --show-bin-path)"
HAVE_CERT=0
if security find-identity -v -p codesigning 2>/dev/null | grep -q "$CERT_NAME"; then
  HAVE_CERT=1
else
  echo "Note: '$CERT_NAME' not found; applying ad-hoc signatures."
  echo "Run ./scripts/make-cert.sh once to keep TCC permissions across rebuilds."
fi

for pair in "wisecoco-bard:dev.wisecoco.bar.daemon" "wisecoco-ctl:dev.wisecoco.bar.ctl"; do
  NAME="${pair%%:*}"
  ID="${pair##*:}"
  BIN="$BIN_DIR/$NAME"
  if [[ "$HAVE_CERT" -eq 1 ]]; then
    echo "Signing $NAME with '$CERT_NAME' ($ID)..."
    codesign --force --sign "$CERT_NAME" --identifier "$ID" "$BIN"
  else
    codesign --force --sign - --identifier "$ID" "$BIN"
  fi
done

echo "Built binaries:"
echo "  $BIN_DIR/wisecoco-bard"
echo "  $BIN_DIR/wisecoco-ctl"
