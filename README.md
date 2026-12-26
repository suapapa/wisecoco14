# wisecoco14

**Wisecoco 14" 바 형 터치 모니터 (`3840×1100 @ 60Hz`, USB-C)**를 Apple Silicon macOS에서 **멀티터치 포함**으로 사용하기 위한 통합 드라이버 · 전용 프레임버퍼 서비스 데몬 프로젝트입니다.

일반 macOS 확장 모니터 + 멀티터치 모드(**Tier 1**)뿐만 아니라, 메인 마우스 커서와 포커스를 전혀 방해하지 않는 전용 Metal 프레임버퍼 데몬 모드(**Tier 2**), 그리고 최악의 경우(M3 덮개 열림 + 외장 2대 등)를 대비한 **비모니터 하드웨어 프레임버퍼 브릿지(Tier 3A)** 구조까지 하나의 통합 아키텍처로 설계·구현하고 있습니다.

---

## 현재 진행 상태 (2026-12-25)

| 단계 | 상태 | 주요 성과 |
|---|---|---|
| **Phase 0: 실기기 프로브 & Go/No-Go** | 완료 | **`Wisecoco 3840×1100@60Hz`** 출력 및 **`T4D110` TB4 독 클램쉘(`LG 4K` + `Wisecoco`)** 동시 출력 확인. 터치 컨트롤러는 **`Istaric 3632:0503`**(리포트 `0x22` 10점 하이브리드)로 실측 확정. |
| **Phase 1: 기반 & `TouchCore` / 진단 CLI** | 완료 | SwiftPM(`Swift 6`) 워크스페이스, 858B 실기기 디스크립터 파서, 18점 캘리브레이션, 스톰 필터, `WFB1` 프로토콜, `wisecoco-ctl probe [--raw]` 구현 및 검증 (`201/201` 패킷 정상). |
| **Phase 2: Tier 1 (`wisecoco-bard` 데몬)** | 완료 | `IOHIDManager` 단일 소유권, `GestureEngine`(탭/더블탭/우클릭/드래그/스크롤/핀치/스와이프), `CGEvent` 주입 + 포인터 원위치 복귀, Unix Socket IPC, LaunchAgent 스크립트. |
| **Phase 3: Tier 2 (전용 Metal FB + `PointerGuard`)** | **완료** | POSIX SHM 더블버퍼(`BGRA8888`), 보더리스 `NSPanel`+`CAMetalLayer` Dirty Rect 렌더링(`1920×550 → 3840×1100` 2× 스케일), 커서 완전 격리(`Option` 임시 우회), Python 데모 클라이언트 실기기 검증 완료. |
| **Phase 4 (조건부 폴백): Tier 3A RPi 4/5 브릿지** | 대기 | 설계·`WFB1` 프레이밍 완료. 덮개 열림 3화면 필요 시 착수. |
| **Phase 5: 내구성·메뉴바 앱·패키징** | 예정 | 절전/웨이크/핫플러그 장기 검증, 메뉴바 앱(`WisecocoBarMenu`), DDC/CI(선택). |

---

## 핵심 실기기 조사 결과

1. **디스플레이 (`Wisecoco`, `vendor=0x2613`, `model=0x2023`):**
   - `3840×1100 @ 60.00Hz` 네이티브 출력 (`MaxTotalPixelRate=282.89 MHz`, `MaxBpc=10`).
   - `MacBook Air M3` **클램쉘 모드 + `T4D110` TB4 독**에서 `LG HDR 4K` (`2560×1440` HiDPI) + `Wisecoco` (`3840×1100` LoDPI) **동시 출력 및 터치 정상 동작 확인**.
2. **실기기 터치 컨트롤러 (`Istaric 3632:0503`):**
   - 오픈소스 조사 기준 예상했던 ILITEK `222a:0001`이 아니라, 실기기는 **`Istaric 3632:0503`** (USB 1.1 12Mbps, 내장 허브 `1a40:0801` 경유, serial=`20240527`).
   - `Report ID 0x22` 하이브리드 멀티터치(패킷당 5슬롯, 최대 10점) + `0x23` 마우스 컬렉션 동시 선언.
   - **펌웨어 특이사항:** `GET_REPORT(Feature 0x02/0x05)` 응답으로 `[04 03 09 04]`(USB LANGID `0x0409`)가 반환되므로, `wisecoco-bard`는 `3632:0503` 감지 시 기본적으로 `GET_REPORT(Feature)`를 생략합니다(`--init-mt` 지정 시 디스크립터 규격 `[05 03 00]`만 전송).

---

## 빠른 실행 가이드

### 빌드 & 단위 테스트
```bash
swift test --package-path macos
./scripts/build-app.sh debug
```
*(재빌드 후 TCC 권한을 유지하려면 `./scripts/make-cert.sh`를 1회 실행합니다.)*

### 1) 하드웨어 / 원시 터치 진단 (`wisecoco-ctl`)
```bash
./macos/.build/debug/wisecoco-ctl probe
./macos/.build/debug/wisecoco-ctl probe --raw --duration 15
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

### 3) Tier 2: 커서 무간섭 전용 Metal 프레임버퍼 데모
```bash
# 터미널 1: 데몬 실행 (--seize 권장: Option 우회 시에도 WindowServer 터치 숨김 방지)
./macos/.build/debug/wisecoco-bard --seize

# 터미널 2-A: Rust SHM 더블버퍼 + 멀티터치 리플 데모 (권장, ~53 fps)
cargo run --manifest-path examples/rust_fb_client/Cargo.toml --release

# 터미널 2-B: Rust 터치 단축키 패드 (포커스 무간섭: Fn / ESC / Shift+Tab / /new / /usage)
cargo run --manifest-path examples/rust_shortcut_pad/Cargo.toml --release

# 터미널 2-C: Python SHM 더블버퍼 + 멀티터치 리플 데모 (외부 의존성 없음, ~27 fps)
python3 examples/python_fb_client/demo_client.py
```
일반 확장 모니터 모드로 복귀:
```bash
./macos/.build/debug/wisecoco-ctl mode os
```

### 4) `LaunchAgent` 자동 실행 등록 / 해제
```bash
./scripts/install-agent.sh debug
./scripts/uninstall-agent.sh
```

---

## 프로젝트 구조

```text
wisecoco14/
├── README.md
├── docs/
│   ├── DESIGN.md                         # 통합 3단계 아키텍처 & 프로토콜 설계서
│   ├── IMPLEMENTATION_PLAN.md            # 단계별 구현 로드맵 및 완료 현황
│   └── references/                       # 하드웨어/HID/OSS 조사 및 실기기 캡처(PHASE0_REPORT.md)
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
    ├── rust_gaksi_bar/                   # Tier 2 인터랙티브 Gaksi 아바타 바 (Rust)
    └── rust_shortcut_pad/                # Tier 2 AI 에이전트/앱 단축키 패드 (Rust, README 포함)
```
