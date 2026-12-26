# wisecoco14

**Wisecoco 14" 바 형 터치 모니터 (`3840×1100 @ 60Hz`, USB-C)**를 Apple Silicon macOS에서 **멀티터치 포함**으로 사용하기 위한 통합 드라이버 · 전용 프레임버퍼 서비스 데몬 프로젝트입니다.

일반 macOS 확장 모니터 + 멀티터치 모드(**Tier 1**)와 메인 마우스 커서·포커스를 전혀 방해하지 않는 전용 Metal 프레임버퍼 데몬 모드(**Tier 2**)를 하나의 통합 아키텍처로 제공합니다.

---

## 현재 진행 상태 (2026-12-26)

| 단계 | 상태 | 주요 성과 |
|---|---|---|
| **Phase 0: 실기기 프로브 & Go/No-Go** | 완료 | **`Wisecoco 3840×1100@60Hz`** 출력 및 **`T4D110` TB4 독 클램쉘(`LG 4K` + `Wisecoco`)** 동시 출력 확인. 터치 컨트롤러는 **`Istaric 3632:0503`**(리포트 `0x22` 10점 하이브리드)로 실측 확정. |
| **Phase 1: 기반 & `TouchCore` / 진단 CLI** | 완료 | SwiftPM(`Swift 6`) 워크스페이스, 858B 실기기 디스크립터 파서, 18점 캘리브레이션, 스톰 필터, `wisecoco-ctl probe [--raw]` 구현 및 검증 (`201/201` 패킷 정상). |
| **Phase 2: Tier 1 (`wisecoco-bard` 데몬)** | 완료 | `IOHIDManager` 단일 소유권, `GestureEngine`(탭/더블탭/우클릭/드래그/스크롤/핀치/스와이프), `CGEvent` 주입 + 포인터 원위치 복귀, Unix Socket IPC, `LaunchAgent` 스크립트. |
| **Phase 3: Tier 2 (전용 Metal FB + `PointerGuard`)** | 완료 | POSIX SHM 더블버퍼(`BGRA8888`, PID별 격리), 보더리스 `NSPanel`+`CAMetalLayer` Dirty Rect 렌더링, 커서 완전 격리(`Option` 임시 우회), Python/Rust 데모 및 단축키 패드·Gaksi 바 클라이언트 구현. |
| **Phase 4: 내구성·메뉴바 앱·패키징** | 진행 중 | 잠금/해제·슬립/웨이크·디스플레이 재구성 자동 복구, `PointerGuard` 전용 스레드 격리, `flock` 중복 실행 방지, 비동기 IPC 종료 데드락 수정 반영. 실기기 장기 검증·메뉴바 앱(`WisecocoBarMenu`)·DDC/CI(선택) 예정. |

---

## 핵심 실기기 조사 결과 및 내구성 설계

1. **디스플레이 (`Wisecoco`, `vendor=0x2613`, `model=0x2023`):**
   - `3840×1100 @ 60.00Hz` 네이티브 출력 (`MaxTotalPixelRate=282.89 MHz`, `MaxBpc=10`).
   - `MacBook Air M3` **클램쉘 모드 + `T4D110` TB4 독**에서 `LG HDR 4K` (`2560×1440` HiDPI) + `Wisecoco` (`3840×1100` LoDPI) **동시 출력 및 터치 정상 동작 확인**.
2. **실기기 터치 컨트롤러 (`Istaric 3632:0503`):**
   - 오픈소스 조사 기준 예상했던 ILITEK `222a:0001`이 아니라, 실기기는 **`Istaric 3632:0503`** (USB 1.1 12Mbps, 내장 허브 `1a40:0801` 경유, serial=`20240527`).
   - `Report ID 0x22` 하이브리드 멀티터치(패킷당 5슬롯, 최대 10점) + `0x23` 마우스 컬렉션 동시 선언.
   - **펌웨어 특이사항:** `GET_REPORT(Feature 0x02/0x05)` 응답으로 `[04 03 09 04]`(USB LANGID `0x0409`)가 반환되므로, `wisecoco-bard`는 `3632:0503` 감지 시 기본적으로 `GET_REPORT(Feature)`를 생략합니다(`--init-mt` 지정 시 디스크립터 규격 `[05 03 00]`만 전송).
3. **데몬 내구성 & 격리 (`wisecoco-bard`):**
   - **단일 인스턴스 & SHM 격리:** `bard.sock.lock` `flock`으로 중복 데몬 실행을 차단하고, POSIX SHM 이름을 `/wisecoco_<pid>_fb0/1`로 분리합니다.
   - **전용 스레드 `PointerGuard`:** `CGEventTap`을 `.userInteractive` 백그라운드 `RunLoop` 스레드에서 실행해 Metal `nextDrawable()` 대기가 시스템 마우스 입력으로 전파되지 않도록 격리합니다.
   - **잠금/해제·슬립/웨이크·디스플레이 재구성 복구:** `UnconstrainedPanel`로 AppKit 프레임 클램핑을 방지하고, 디스플레이 변경/잠금 해제/웨이크 시 패널·`PointerGuard` 경계 재정렬과 웨이크 후 `+3s/+8s` HID Feature 재초기화를 수행합니다.

---

## 빠른 실행 가이드

### 빌드 & 단위 테스트
```bash
swift test --package-path macos
cargo test --manifest-path examples/rust_shortcut_pad/Cargo.toml
./scripts/build-app.sh debug
```
*(재빌드 후 TCC 권한을 유지하려면 `./scripts/make-cert.sh`를 1회 실행합니다.)*

### 1) 하드웨어 / 원시 터치 진단 (`wisecoco-ctl`)
```bash
./macos/.build/debug/wisecoco-ctl probe
./macos/.build/debug/wisecoco-ctl probe --raw --duration 15
./macos/.build/debug/wisecoco-ctl displays
```

### 2) Tier 1: 일반 확장 모니터 + 멀티터치 데몬 (`wisecoco-bard`)
```bash
./macos/.build/debug/wisecoco-bard --seize
```
다른 터미널에서 제어:
```bash
./macos/.build/debug/wisecoco-ctl status
./macos/.build/debug/wisecoco-ctl watch-touch
./macos/.build/debug/wisecoco-ctl pause    # 일시정지 / resume 재개
```

### 3) Tier 2: 커서 무간섭 전용 Metal 프레임버퍼 클라이언트
```bash
# 터미널 1: 데몬 실행 (--seize 권장: Option 우회 시에도 WindowServer 터치 숨김 방지)
./macos/.build/debug/wisecoco-bard --seize

# 터미널 2-A: Rust 네이티브 통합 대시보드 (실시간 리소스/날씨/Usage/투명 Gaksi/4×5 매크로 패드)
#   설정 가이드: docs/DASHBOARD_CONFIG.md · 상세 옵션: dashboard/README.md
cargo run --manifest-path dashboard/Cargo.toml --release -- --prompt-ax

# 터미널 2-B: Rust SHM 더블버퍼 + 멀티터치 리플 데모 (권장, ~53 fps)
cargo run --manifest-path examples/rust_fb_client/Cargo.toml --release

# 터미널 2-B: Rust 터치 단축키 패드 (포커스 무간섭: Fn / ESC / Shift+Tab / /new / /usage)
#   상세 옵션 및 TCC 권한 안내: examples/rust_shortcut_pad/README.md
cargo run --manifest-path examples/rust_shortcut_pad/Cargo.toml --release

# 터미널 2-C: Rust 인터랙티브 Gaksi 아바타 바 (형제 경로 ../../../gaksi 워크스페이스 필요)
cargo run --manifest-path examples/rust_gaksi_bar/Cargo.toml --release

# 터미널 2-D: Python SHM 더블버퍼 + 멀티터치 리플 데모 (외부 의존성 없음, ~27 fps)
python3 examples/python_fb_client/demo_client.py
```
일반 확장 모니터 모드로 복귀:
```bash
./macos/.build/debug/wisecoco-ctl mode os
```

### 4) `WisecocoBar.app` 단일 번들 & Homebrew 패키징 (`dev.homin.wisecoco-bar`)

메뉴바 슈퍼바이저 앱(`WisecocoBar`)이 `wisecoco-bard --seize`와 `wisecoco-dashboard`를 한 번들 안에서 관리하며, macOS TCC 권한도 `WisecocoBar.app` 1개만 허용하면 됩니다.

```bash
# 로컬 앱 번들 + DMG 빌드 & 서명
make package
make install      # /Applications/WisecocoBar.app 설치
make run          # 실행

# Developer ID 서명 + 공증 (~/Documents/apple-cert 기준)
make signing-info
make release

# Homebrew Cask 설치 (릴리즈 배포 후)
brew install --cask suapapa/tools/wisecoco-bar
```

### 5) `LaunchAgent` 자동 실행 등록 / 해제 (데몬 단독)
```bash
./scripts/install-agent.sh debug
./scripts/uninstall-agent.sh
```

---

## 추가 리소스

- **3D 프린팅 데스크 스탠드 (`3dmodels/stand/`):**
  - `wisecoco_14_vesa75_stand-v3.scad`: Wisecoco 14"(`354×124×13mm`, VESA `75×75`)용 15° 틸트·퀵디태치 도브테일 스탠드(Prusa i3 MK3S+ 서포트프리 출력 기준).
  - `wisecoco_14.scad`: 모니터 본체 치수/조립 확인용 OpenSCAD 목업.
- **배경 명화 에셋 (`assets/bg/`):**
  - `3840×1100` 이상 고해상도 퍼블릭 도메인 / CC0 명화 컬렉션(`artworks.yaml` 14개 작품 메타데이터, 총 38개 JPEG 파일).

---

## 프로젝트 구조

```text
wisecoco14/
├── README.md
├── docs/
│   ├── DESIGN.md                         # 통합 아키텍처 & 프로토콜 설계서
│   ├── IMPLEMENTATION_PLAN.md            # 단계별 구현 로드맵 및 완료 현황
│   └── references/                       # 하드웨어/HID/OSS 조사 및 실기기 캡처(PHASE0_REPORT.md)
├── 3dmodels/
│   └── stand/                            # OpenSCAD VESA 75×75 스탠드(v3) 및 모니터 목업
├── assets/
│   └── bg/                               # 3840×1100+ PD/CC0 명화 에셋 및 artworks.yaml
├── scripts/
│   ├── probe-hardware.sh                 # Phase 0 원클릭 하드웨어 프로브
│   ├── make-cert.sh                      # 로컬 코드사이닝 인증서 생성
│   ├── build-app.sh                      # Swift 빌드 + 코드사이닝
│   ├── install-agent.sh                  # LaunchAgent 등록
│   └── uninstall-agent.sh                # LaunchAgent 해제
├── macos/                                # SwiftPM 워크스페이스 (Swift 6)
│   ├── Package.swift
│   ├── Sources/
│   │   ├── ShmShim/                      # arm64 ABI 안전 POSIX shm_open C shim
│   │   ├── TouchCore/                    # 파서, 18점 캘리브레이션, 스톰 필터, 제스처, IPC, WFB1
│   │   ├── WisecocoBard/                 # 데몬 (HID, CGEvent, Metal FB, PointerGuard, IPC)
│   │   └── WisecocoCtl/                  # 진단·제어 CLI
│   └── Tests/TouchCoreTests/             # 단위 테스트 (실기기 858B 디스크립터 포함, 9/9 통과)
└── examples/
    ├── python_fb_client/demo_client.py   # Tier 2 POSIX SHM 데모 (Python stdlib)
    ├── rust_fb_client/                   # Tier 2 POSIX SHM 데모 & 공용 canvas/ipc (Rust)
    ├── rust_gaksi_bar/                   # Tier 2 인터랙티브 Gaksi 아바타 바 (Rust, wgpu)
    └── rust_shortcut_pad/                # Tier 2 AI 에이전트/앱 단축키 패드 (Rust, README 포함)
```
