# 개발 · 하드웨어 조사 · 수동 실행 가이드 (`DEVELOPMENT.md`)

`wisecoco14`의 단계별 진행 현황, 실기기 하드웨어 프로브 결과, 데몬 내구성 설계 요약, 그리고 개발 중 수동 빌드·진단·예제 클라이언트 실행 방법을 정리한 문서입니다.

---

## 현재 진행 상태 (2026-12-26)

| 단계 | 상태 | 주요 성과 |
|---|---|---|
| **Phase 0: 실기기 프로브 & Go/No-Go** | 완료 | **`Wisecoco 3840×1100@60Hz`** 출력 및 **`T4D110` TB4 독 클램쉘(`LG 4K` + `Wisecoco`)** 동시 출력 확인. 터치 컨트롤러는 **`Istaric 3632:0503`**(리포트 `0x22` 10점 하이브리드)로 실측 확정. |
| **Phase 1: 기반 & `TouchCore` / 진단 CLI** | 완료 | SwiftPM(`Swift 6`) 워크스페이스, 858B 실기기 디스크립터 파서, 18점 캘리브레이션, 스톰 필터, `wisecoco-ctl probe [--raw]` 구현 및 검증 (`201/201` 패킷 정상). |
| **Phase 2: Tier 1 (`wisecoco-bard` 데몬)** | 완료 | `IOHIDManager` 단일 소유권, `GestureEngine`(탭/더블탭/우클릭/드래그/스크롤/핀치/스와이프), `CGEvent` 주입 + 포인터 원위치 복귀, Unix Socket IPC, `LaunchAgent` 스크립트. |
| **Phase 3: Tier 2 (전용 Metal FB + `PointerGuard`)** | 완료 | POSIX SHM 더블버퍼(`BGRA8888`, PID별 격리), 보더리스 `NSPanel`+`CAMetalLayer` Dirty Rect 렌더링, 커서 완전 격리(`Option` 임시 우회), Python/Rust 데모 및 단축키 패드·Gaksi 바·Rust 네이티브 통합 대시보드(`dashboard/`) 구현. |
| **Phase 4: 내구성·메뉴바 앱·패키징** | 완료 (`v0.1.0`) | 잠금/해제·슬립/웨이크·디스플레이 재구성 자동 복구, `PointerGuard` 전용 스레드 격리, `flock` 중복 실행 방지, 비동기 IPC 종료 데드락 수정, 메뉴바 슈퍼바이저 앱(`WisecocoBar.app`, `dev.homin.wisecoco-bar`), Developer ID 서명·Apple 공증, Homebrew Cask(`suapapa/tools/wisecoco-bar`) 및 GitHub Actions 릴리즈 파이프라인 구성. |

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

원시 캡처 및 하드웨어/HID 조사 문서는 [`references/INDEX.md`](references/INDEX.md)와 `docs/references/hardware_capture/`를 참고하세요.

---

## 개발 빌드 & 단위 테스트

```sh
# 전체 검증 (clippy -D warnings + Swift/Rust 단위 테스트)
make check && make test

# 개별 실행
swift test --package-path macos
cargo test --manifest-path dashboard/Cargo.toml
cargo test --manifest-path examples/rust_shortcut_pad/Cargo.toml

# Swift 단독 디버그 빌드 + 로컬 코드사이닝
./scripts/build-app.sh debug
```

*(로컬 디버그 재빌드 후 macOS TCC 권한을 유지하려면 `./scripts/make-cert.sh`를 1회 실행해 자체 서명 인증서를 생성합니다.)*

---

## 수동 실행 & 진단 가이드

### 1) 하드웨어 / 원시 터치 진단 (`wisecoco-ctl`)

```sh
./macos/.build/debug/wisecoco-ctl probe
./macos/.build/debug/wisecoco-ctl probe --raw --duration 15
./macos/.build/debug/wisecoco-ctl displays
```

### 2) Tier 1: 일반 확장 모니터 + 멀티터치 데몬 (`wisecoco-bard`)

```sh
./macos/.build/debug/wisecoco-bard --seize
```

다른 터미널에서 제어:

```sh
./macos/.build/debug/wisecoco-ctl status
./macos/.build/debug/wisecoco-ctl watch-touch
./macos/.build/debug/wisecoco-ctl pause    # 일시정지 / resume 재개
```

### 3) Tier 2: 커서 무간섭 전용 Metal 프레임버퍼 클라이언트

```sh
# 터미널 1: 데몬 실행 (--seize 권장: Option 우회 시에도 WindowServer 터치 숨김 방지)
./macos/.build/debug/wisecoco-bard --seize

# 터미널 2-A: Rust 네이티브 통합 대시보드 (실시간 리소스/날씨/Usage/투명 Gaksi/4×5 매크로 패드)
#   설정 가이드: docs/DASHBOARD_CONFIG.md · 상세 옵션: dashboard/README.md
cargo run --manifest-path dashboard/Cargo.toml --release -- --prompt-ax

# 터미널 2-B: Rust SHM 더블버퍼 + 멀티터치 리플 데모 (권장, ~53 fps)
cargo run --manifest-path examples/rust_fb_client/Cargo.toml --release

# 터미널 2-C: Rust 터치 단축키 패드 (포커스 무간섭: Fn / ESC / Shift+Tab / /new / /usage)
#   상세 옵션 및 TCC 권한 안내: examples/rust_shortcut_pad/README.md
cargo run --manifest-path examples/rust_shortcut_pad/Cargo.toml --release

# 터미널 2-D: Rust 인터랙티브 Gaksi 아바타 바 (형제 경로 ../gaksi 워크스페이스 필요)
cargo run --manifest-path examples/rust_gaksi_bar/Cargo.toml --release

# 터미널 2-E: Python SHM 더블버퍼 + 멀티터치 리플 데모 (외부 의존성 없음, ~27 fps)
python3 examples/python_fb_client/demo_client.py
```

일반 확장 모니터 모드로 복귀:

```sh
./macos/.build/debug/wisecoco-ctl mode os
```

### 4) `LaunchAgent` 자동 실행 등록 / 해제 (데몬 단독)

메뉴바 앱(`WisecocoBar.app`) 대신 `wisecoco-bard`만 단독으로 자동 실행할 때 사용합니다.

```sh
./scripts/install-agent.sh debug
./scripts/uninstall-agent.sh
```
