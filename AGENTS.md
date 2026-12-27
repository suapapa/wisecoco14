# AGENTS.md

Guidance for coding agents and developers working in **wisecoco14 (`WisecocoBar`)** — an Apple Silicon macOS multi-touch driver daemon (`wisecoco-bard`), menu bar supervisor (`WisecocoBar.app`), diagnostic CLI (`wisecoco-ctl`), and native 60 FPS Rust Tier 2 dashboard (`wisecoco-dashboard`) for the **Wisecoco 14" bar touch monitor (`3840×1100 @ 60Hz`, USB-C)**.

> Read [`docs/DESIGN.md`](docs/DESIGN.md) for the unified architecture and protocol spec, [`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md) for hardware findings, manual runs, and phase status, and [`docs/PACKAGING.md`](docs/PACKAGING.md) for `.app`/`.dmg` signing, notarization, and Homebrew Cask distribution.

---

## Core Product & Hardware Invariants

1. **Two-Tier Unified Architecture**:
   - **Tier 1 (`os`)**: Standard macOS extended monitor + `IOHIDManager` multi-touch (`GestureEngine` → `CGEvent` injection + pointer restore).
   - **Tier 2 (`exclusive_fb`)**: Borderless `UnconstrainedPanel` + `CAMetalLayer` backed by PID-isolated POSIX SHM double-buffers (`/wisecoco_<pid>_fb0/1`, `BGRA8888`) + `DirtyRect` commits, with `PointerGuard` isolating the main cursor (`Option` temporary bypass) so touch never steals desktop focus.
2. **Real Hardware Controller Quirks (`Istaric 3632:0503`)**:
   - Actual hardware is **`Istaric 3632:0503`** (USB 1.1 12Mbps behind internal hub `1a40:0801`), NOT ILITEK `222a:0001`.
   - Uses `Report ID 0x22` hybrid multi-touch (5 slots/packet, up to 10 contacts) + `0x23` mouse collection.
   - `GET_REPORT(Feature 0x02/0x05)` returns `[04 03 09 04]` (USB LANGID `0x0409`); `wisecoco-bard` **skips `GET_REPORT(Feature)` by default** for `3632:0503` (`--init-mt` sends descriptor-compliant `[05 03 00]` only).
3. **Daemon Resilience & Thread Isolation**:
   - Single-instance enforcement via `flock` (`bard.sock.lock` for daemon, `~/Library/Application Support/WisecocoBar/run/app.lock` for menu bar app).
   - `PointerGuard` `CGEventTap` MUST run on a dedicated `.userInteractive` background `RunLoop` thread so Metal `nextDrawable()` stalls never freeze system mouse input.
   - Sleep/wake, screen lock/unlock, and display reconfiguration must realign panel + `PointerGuard` bounds and schedule `+3s/+8s` HID Feature re-init after wake.
4. **Sibling `../gaksi` Dependency**:
   - `dashboard/Cargo.toml` depends on sibling crates `../../gaksi/crates/{gaksi-model,gaksi-render,gaksi-rig}` (`suapapa/gaksi`, public repo). Never modify files inside `../gaksi` unless explicitly asked.
   - CI (`.github/workflows/release.yml`) checks out `suapapa/wisecoco14` into `wisecoco14/` and `suapapa/gaksi` into `gaksi/` side by side.
5. **Zero-Interference Dashboard Performance**:
   - Pre-blur background once on background change (0 per-frame blur cost); redraw static `ui_layer` only on dirty state; render only the transparent `wgpu` Gaksi stage per frame and send minimal `DirtyRect`s over Unix socket IPC.
   - Keep `sysinfo`, Open-Meteo weather/air-quality, `agy`/`grok` usage polling, and `CGEventPost` macro injection on dedicated background threads.

---

## Workspace Layout

```text
wisecoco14/
├── README.md                             # End-user guide (Wisecoco 14" owners)
├── AGENTS.md                             # Developer & agent guardrails and doc index
├── Makefile                              # Build, test, check, .app/.dmg sign, notarize, install
├── .github/workflows/release.yml         # Tag `v*` -> signed/notarized DMG + homebrew-tools cask bump
├── docs/
│   ├── DESIGN.md                         # Unified architecture & IPC/SHM protocol design
│   ├── IMPLEMENTATION_PLAN.md            # Phased roadmap and implementation notes
│   ├── DEVELOPMENT.md                    # Phase status, hardware findings, manual runs, examples
│   ├── PACKAGING.md                      # Makefile, codesigning, notarization, GitHub Release & Brew Cask
│   ├── DASHBOARD_CONFIG.md               # dashboard.yaml schema, Open-Meteo lookup, usage parsers
│   ├── dashboard_preview.png             # Main dashboard preview
│   ├── dashboard_preview_tabs.png        # Macro tabs preview
│   └── references/                       # Hardware/HID/OSS research & captures (INDEX.md)
├── macos/                                # SwiftPM workspace (Swift 6, macOS 14+)
│   ├── Package.swift
│   ├── Sources/
│   │   ├── ShmShim/                      # arm64 ABI-safe POSIX shm_open C shim
│   │   ├── TouchCore/                    # HID parser, 18-pt calibration, storm filter, gestures, IPC, WFB1
│   │   ├── WisecocoBarApp/               # LSUIElement menu bar supervisor app (WisecocoBar)
│   │   ├── WisecocoBard/                 # Daemon (IOHIDManager, CGEvent, Metal FB, PointerGuard, IPC)
│   │   └── WisecocoCtl/                  # Hardware probe & daemon control CLI
│   └── Tests/TouchCoreTests/             # Unit tests (including 858B real device descriptor)
├── dashboard/                            # Cargo workspace: dashboard + shared config + GPUI settings
│   ├── Cargo.toml                        # Crate version (source of truth for Makefile VERSION)
│   ├── README.md                         # Dashboard architecture & CLI flags
│   ├── dashboard.default.yaml            # Bundled default config (relative asset paths)
│   ├── crates/
│   │   ├── wisecoco-config/              # Shared YAML schema, KeyAction, assets & geocoding
│   │   └── wisecoco-settings/            # Native GPUI settings editor (gpui-kit)
│   └── src/                              # config, layout, text, renderer, gaksi, sysinfo, weather, usage, ipc, keyboard
├── packaging/macos/                      # Info.plist.in, Entitlements.plist, app-icon.{svg,png}, AppIcon.icns
├── scripts/
│   ├── generate-icon.sh                  # Renders AppIcon.icns from packaging/macos/app-icon.svg
│   ├── update-homebrew-cask.sh           # Updates suapapa/homebrew-tools Casks/wisecoco-bar.rb
│   ├── probe-hardware.sh                 # Phase 0 one-click hardware probe
│   ├── make-cert.sh                      # Local self-signed codesign cert helper
│   ├── build-app.sh                      # Legacy Swift debug/release build + codesign helper
│   ├── install-agent.sh                  # Standalone LaunchAgent registration
│   └── uninstall-agent.sh                # Standalone LaunchAgent removal
├── 3dmodels/stand/                       # OpenSCAD VESA 75×75 stand (v3) & monitor mockup
├── assets/
│   ├── bg/                               # 3840×1100+ PD/CC0 art wallpapers & artworks.yaml
│   └── gaksi/                            # Bundled .gaksi characters (sull, ka, jang)
└── examples/
    ├── python_fb_client/                 # Tier 2 POSIX SHM demo (Python stdlib)
    ├── rust_fb_client/                   # Tier 2 POSIX SHM demo & shared canvas/ipc (Rust)
    ├── rust_gaksi_bar/                   # Tier 2 interactive Gaksi bar prototype (Rust, wgpu)
    └── rust_shortcut_pad/                # Tier 2 focus-free shortcut pad (Rust, README.md)
```

---

## Coding Standards & Guardrails

- **Swift (`macos/`)**: Swift 6 strict concurrency enabled. Keep `swift test --package-path macos` passing with zero concurrency errors. Keep `NSApplication` / `NSStatusItem` / `NSPanel` operations on `@MainActor`, and `PointerGuard` event tap on its dedicated `.userInteractive` thread.
- **Rust (`dashboard/`)**: Keep `cargo clippy --manifest-path dashboard/Cargo.toml --workspace --all-targets -- -D warnings` and `cargo test --manifest-path dashboard/Cargo.toml --workspace` clean. Return `anyhow::Result` in fallible paths; avoid `.unwrap()` / `.expect()` in production runtime code.
- **Asset Portability**: Bundled paths in `dashboard/dashboard.default.yaml` must stay relative (`assets/bg`, `assets/gaksi`) so `config::resolve_asset_dir` resolves them inside `WisecocoBar.app/Contents/Resources/assets/`, `$WISECOCO_ASSETS_DIR`, and repo checkouts alike.
- **Secret Hygiene**: Never echo or commit credentials from `~/Documents/apple-cert/` or `.env` files. Never commit `dist/` build artifacts.

---

## Verification Gate

Run before committing or cutting a release:

```sh
make check   # cargo clippy (-D warnings) + swift test
make test    # swift test + cargo test
```

For packaging verification:

```sh
make package # builds dist/WisecocoBar.app + dist/WisecocoBar-<version>-arm64.dmg and verifies codesign
```

---

## Version Bump & Release Procedure

When the user asks to bump the version (`버전 업 해 줘`, `버전업`, `버전 올려줘`, `version bump`, `release cut`):

1. **Choose the next SemVer version (`X.Y.Z`)**:
   - Check the current `version` in [`dashboard/Cargo.toml`](dashboard/Cargo.toml) (`Makefile` reads `VERSION` from this field) and inspect commits since the latest `v*` tag (`git log "$(git describe --tags --abbrev=0)"..HEAD --oneline`).
   - If the user did not specify an exact version, pick the appropriate bump:
     - **Patch (`X.Y.Z+1`)**: bug fixes, icon/UI/docs/packaging tweaks, small maintenance changes.
     - **Minor (`X.Y+1.0`)**: new user-facing features or notable capability additions.
     - **Major (`X+1.0.0`)**: breaking changes or explicit user request.
2. **Bump `dashboard/Cargo.toml` and refresh `dashboard/Cargo.lock`**:
   - Update `version = "X.Y.Z"` in [`dashboard/Cargo.toml`](dashboard/Cargo.toml).
   - Refresh `dashboard/Cargo.lock` without upgrading third-party dependencies:
     ```sh
     cargo metadata --manifest-path dashboard/Cargo.toml --offline --format-version 1 >/dev/null
     ```
3. **Run verification**:
   ```sh
   make check && make test
   ```
4. **Commit and create a `v`-prefixed annotated tag (`vX.Y.Z`)**:
   - Make sure any pending release changes are already committed cleanly before the version bump commit.
   - Commit the version bump and tag it with `v` + the bumped version:
     ```sh
     git add dashboard/Cargo.toml dashboard/Cargo.lock
     git commit -m "Bump version to X.Y.Z"
     git tag -a "vX.Y.Z" -m "Release WisecocoBar vX.Y.Z"
     ```
5. **Push branch and tag** (triggers release CI):
   ```sh
   git push origin main
   git push origin "vX.Y.Z"
   ```
   Pushing `v*` triggers [`.github/workflows/release.yml`](.github/workflows/release.yml) (build, sign, notarize, GitHub Release, and `suapapa/homebrew-tools` `Casks/wisecoco-bar.rb` bump). Only push when the user asks to push/release (otherwise leave the local commit + `vX.Y.Z` tag ready and report them). See [`docs/PACKAGING.md`](docs/PACKAGING.md) for local notarization/tap fallback if hosted macOS runners are unavailable.

---

## Document Index

| Document | Read when working on… |
| --- | --- |
| [`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md) | Phase 0–4 status, real hardware probe findings (`Istaric 3632:0503`, `T4D110` dock), daemon resilience notes, manual CLI/daemon/example runs, `LaunchAgent` scripts |
| [`docs/PACKAGING.md`](docs/PACKAGING.md) | `Makefile` targets, `WisecocoBar.app` inside-out signing, Apple notarization, icon generation, GitHub Actions secrets, and `suapapa/homebrew-tools` Cask updates |
| [`docs/DESIGN.md`](docs/DESIGN.md) | Unified Tier 1/Tier 2 architecture, `WFB1` / POSIX SHM IPC protocol, `PointerGuard`, and `TouchCore` design |
| [`docs/IMPLEMENTATION_PLAN.md`](docs/IMPLEMENTATION_PLAN.md) | Phased implementation roadmap and verification milestones |
| [`docs/DASHBOARD_CONFIG.md`](docs/DASHBOARD_CONFIG.md) | `dashboard.yaml` schema, hot-reload fields, Open-Meteo location lookup, and `agy`/`grok` usage parsers |
| [`docs/references/INDEX.md`](docs/references/INDEX.md) | Hardware specs, macOS HID touch protocol research, OSS survey, and `hardware_capture/` raw dumps |
| [`dashboard/README.md`](dashboard/README.md) | Native Rust dashboard internals, 60 FPS dirty-rect pipeline, and CLI options |
| [`examples/rust_shortcut_pad/README.md`](examples/rust_shortcut_pad/README.md) | Standalone shortcut pad example options and TCC setup |
