#!/usr/bin/env bash
# Update Casks/wisecoco-bar.rb in suapapa/homebrew-tools for a published GitHub Release.
#
# Usage:
#   ./scripts/update-homebrew-cask.sh <version> <arm64-dmg>
#
# Modes:
#   - CI remote mode (default): requires GH_TOKEN or HOMEBREW_TAP_GITHUB_TOKEN with
#     write access to suapapa/homebrew-tools.
#   - Local tap mode (LOCAL_TAP_DIR=../homebrew-tools): updates an existing local clone
#     directly using your configured git identity (set NO_PUSH=1 to skip git push).
set -euo pipefail

if [ "${1:-}" = "" ] || [ "${2:-}" = "" ]; then
  echo "Usage: $0 <version> <arm64-dmg>" >&2
  exit 1
fi

VERSION="${1#v}"
ARM_DMG="$2"
TAP_REPO="suapapa/homebrew-tools"

if [ ! -f "$ARM_DMG" ]; then
  echo "arm64 DMG not found: $ARM_DMG" >&2
  exit 1
fi

ARM_SHA="$(shasum -a 256 "$ARM_DMG" | awk '{print $1}')"

write_cask() {
  local dest="$1"
  cat >"$dest" <<EOF
# typed: false
# frozen_string_literal: true

cask "wisecoco-bar" do
  version "${VERSION}"
  sha256 "${ARM_SHA}"

  url "https://github.com/suapapa/wisecoco14/releases/download/v#{version}/WisecocoBar-#{version}-arm64.dmg"
  name "WisecocoBar"
  desc "Menu bar daemon and native Rust dashboard for Wisecoco 14\\" touch bar monitor"
  homepage "https://github.com/suapapa/wisecoco14"

  depends_on macos: :sonoma
  depends_on arch: :arm64

  app "WisecocoBar.app"
  binary "#{appdir}/WisecocoBar.app/Contents/MacOS/wisecoco-ctl"

  zap trash: [
    "~/.config/wisecoco14",
    "~/Library/Application Support/WisecocoBar",
    "~/Library/Logs/WisecocoBar",
    "~/Library/Preferences/dev.homin.wisecoco-bar.plist",
  ]
end
EOF
}

if [ -n "${LOCAL_TAP_DIR:-}" ]; then
  if [ ! -e "${LOCAL_TAP_DIR}/.git" ]; then
    echo "LOCAL_TAP_DIR is not a git repository: ${LOCAL_TAP_DIR}" >&2
    exit 1
  fi

  mkdir -p "${LOCAL_TAP_DIR}/Casks"
  CASK_PATH="${LOCAL_TAP_DIR}/Casks/wisecoco-bar.rb"
  write_cask "$CASK_PATH"
  ruby -c "$CASK_PATH" >/dev/null

  git -C "$LOCAL_TAP_DIR" add Casks/wisecoco-bar.rb
  if git -C "$LOCAL_TAP_DIR" diff --cached --quiet; then
    echo "homebrew-tools cask already up to date for wisecoco-bar ${VERSION}"
    exit 0
  fi

  git -C "$LOCAL_TAP_DIR" commit -m "Brew cask update for wisecoco-bar version v${VERSION}"
  if [ "${NO_PUSH:-0}" != "1" ]; then
    git -C "$LOCAL_TAP_DIR" push origin HEAD:main
  fi
  echo "Updated ${LOCAL_TAP_DIR}/Casks/wisecoco-bar.rb to v${VERSION}"
  exit 0
fi

if [ -n "${HOMEBREW_TAP_GITHUB_TOKEN:-}" ]; then
  GH_TOKEN="$HOMEBREW_TAP_GITHUB_TOKEN"
fi
export GH_TOKEN="${GH_TOKEN:-}"

if [ -z "$GH_TOKEN" ]; then
  echo "GH_TOKEN or HOMEBREW_TAP_GITHUB_TOKEN is required to update ${TAP_REPO}" >&2
  exit 1
fi

WORKDIR="$(mktemp -d)"
cleanup() { rm -rf "$WORKDIR"; }
trap cleanup EXIT

TAP_DIR="$WORKDIR/homebrew-tools"
git clone --depth 1 \
  "https://x-access-token:${GH_TOKEN}@github.com/${TAP_REPO}.git" \
  "$TAP_DIR"
git -C "$TAP_DIR" remote set-url origin "https://github.com/${TAP_REPO}.git"
mkdir -p "$TAP_DIR/Casks"

CASK_PATH="$TAP_DIR/Casks/wisecoco-bar.rb"
write_cask "$CASK_PATH"
ruby -c "$CASK_PATH" >/dev/null

git -C "$TAP_DIR" config user.name "github-actions[bot]"
git -C "$TAP_DIR" config user.email "41898282+github-actions[bot]@users.noreply.github.com"
git -C "$TAP_DIR" add Casks/wisecoco-bar.rb

if git -C "$TAP_DIR" diff --cached --quiet; then
  echo "homebrew-tools cask already up to date for wisecoco-bar ${VERSION}"
  exit 0
fi

git -C "$TAP_DIR" commit -m "Brew cask update for wisecoco-bar version v${VERSION}"
git -C "$TAP_DIR" push \
  "https://x-access-token:${GH_TOKEN}@github.com/${TAP_REPO}.git" \
  HEAD:main
echo "Updated ${TAP_REPO} Casks/wisecoco-bar.rb to v${VERSION}"
