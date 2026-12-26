# Wisecoco 14" macOS 터치 & 전용 프레임버퍼 데몬 구현 계획

> **관련 설계서:** [docs/DESIGN.md](DESIGN.md)  
> **수집 자료:** [docs/references/INDEX.md](references/INDEX.md)

---

## 0. 전체 마일스톤 로드맵

```mermaid
flowchart LR
    P0["Phase 0<br/>실기기 프로브 &<br/>Go/No-Go 게이트"] --> P1["Phase 1<br/>기반·서명·TouchCore<br/>& 진단 CLI"]
    P1 --> P2["Phase 2<br/>Tier 1: OS 모니터<br/>멀티터치 드라이버"]
    P2 --> P3["Phase 3<br/>Tier 2: 전용 Metal FB<br/>& 서비스 데몬"]
    P3 --> P4["Phase 4 (조건부/폴백)<br/>Tier 3A: RPi 4/5<br/>비모니터 FB 브릿지"]
    P4 --> P5["Phase 5<br/>내구성·DDC/CI·<br/>패키징 및 릴리스"]
    P1 -. "Phase 0에서 macOS 영상 출력 불가 판정 시<br/>Tier 1/2 건너뛰고 즉시 착수" .-> P4
```

> **핵심 일정 전략:** Phase 0의 실기기 테스트 결과에 따라 **네이티브 경로(Phase 1 → 2 → 3)**로 진행할지, 아니면 **최악의 경우 경로(Phase 1 → 4: 비모니터 프레임버퍼 브릿지)**로 즉시 분기할지 첫날 확정합니다. 어떤 경로를 택하든 `TouchCore`, `FramebufferHub(SHM)`, `IPCServer` 코드는 100% 재사용됩니다.

---

## Phase 0: 실기기 하드웨어 프로브 & Go/No-Go 의사결정 (0.5 ~ 1일)

코드 작성 전, 실제 Wisecoco 14"와 MacBook Air M3(`Mac15,12`) 조합의 물리적 동작 특성을 확정하는 단계입니다.

### 작업 항목
1. **연결 토폴로지별 영상 출력 매트릭스 실측:**
   - Case 0-A: MacBook Air M3 **클램쉘 모드** + LG 4K(포트 1 / TB4 Dock) + Wisecoco 14"(포트 2 직결 USB-C 풀기능 케이블)
   - Case 0-B: MacBook Air M3 **클램쉘 모드** + `T4D110` TB4 Dock 단일 케이블 뒤에 LG 4K + Wisecoco 14" 동시 연결
   - Case 0-C: MacBook Air M3 **덮개 열림** + LG 4K 연결 상태에서 Wisecoco 14" 연결 (M3 1-외장 한계 확인)
   - Case 0-D: Wisecoco 단독 USB-C 전원 vs 보조 전원(`5V/2A`) 연결 시 밝기 100% 안정성 및 커널 USB `transaction error` 유무 확인
2. **EDID & 해상도/HiDPI 프로브:**
   - `system_profiler SPDisplaysDataType` 및 `ioreg -lw0 | grep -i IODisplayEDID` 캡처 저장 (`docs/references/hardware_capture/`).
   - `3840×1100@60Hz` 네이티브 인식 여부 및 **BetterDisplay**로 HiDPI `1920×550` 활성화 가능 여부 확인.
3. **USB 터치 컨트롤러 프로브:**
   - `hidutil list` 및 `ioreg -p IOUSB -l -w 0`로 정확한 `VID:PID` 확인 (예상: ILITEK `222a:0001`, Usage Page `0x0D`).
   - *(선택적 5분 스모크 테스트)* 오픈소스 `kashmeister/mactouch`로 `mactouch --check` / `mactouch --probe --raw`를 1회 실행해 패널이 실제 10점 멀티터치 패킷을 정상 송출하는지 하드웨어 불량 여부를 사전 판별.
4. **Go/No-Go 분기 판정:**
   - **판정 A (영상 + 터치 모두 정상, 클램쉘 사용 가능):** Phase 1 → 2 → 3 순차 진행 (Phase 4는 선택적 확장).
   - **판정 B (M3 덮개 열림 3화면 필수 또는 DP Alt Mode/EDID 출력 실패):** Phase 1(공통 코어) 직후 **Phase 4 (Tier 3A RPi 4/5 프레임버퍼 브릿지)** 또는 **Tier 3C (DisplayLink DL-6950 + Phase 3)**로 즉시 전환.

### 산출물 및 검증 기준
- [x] `scripts/probe-hardware.sh` (원클릭 진단 스크립트)
- [x] 실기기 EDID 정보 및 Istaric `3632:0503` 858B Report Descriptor 로그 저장 완료 (`docs/references/hardware_capture/`)
- [x] 주력 티어 확정 (**판정 A: Tier 1 → Tier 2 진행**, `T4D110` TB4 독 클램쉘 `LG 4K` + `Wisecoco` 동시 출력 및 터치 확인)

---

## Phase 1: 프로젝트 골격, 로컬 코드사이닝 & `TouchCore` / 진단 CLI (2 ~ 3일)

macOS TCC 권한 손실 문제를 원천 차단하고, 하드웨어 없이도 테스트 가능한 핵심 파싱/보정 엔진을 구축합니다.

### 작업 항목
1. **SwiftPM 워크스페이스 구성 (`macos/Package.swift`):**
   - 라이브러리 타깃: `TouchCore` (순수 Swift, 단위 테스트 100% 가능)
   - 실행 타깃: `wisecoco-bard`, `wisecoco-ctl`, `WisecocoBarMenu`
2. **로컬 코드사이닝 자동화 (`scripts/make-cert.sh`, `scripts/build-app.sh`):**
   - 로그인 키체인에 자체 서명 코드 사이닝 인증서 1회 생성.
   - 고정 Bundle ID(`dev.wisecoco.bar`)와 일관된 서명으로 재빌드 시 Input Monitoring / Accessibility 권한 유지 검증.
3. **`TouchCore` 구현:**
   - HID Digitizer (`0x0D/0x04`, Finger `0x22`, `TipSwitch`, `ContactID`, `X/Y`) 및 비표준 컬렉션/중복 필드 파서.
   - 18점 엣지 보정 캘리브레이션 수학 모델 (`CalibrationModel`) 및 `0°/90°/180°/270°` 회전 변환.
   - 터치 스톰(report storm) 감지기 및 신뢰도 추적 필터 (`StormFilter`).
   - `WFB1` 바이너리 프레이밍 인코더/디코더 및 Dirty Rect 병합 알고리즘.
4. **진단 CLI (`wisecoco-ctl probe [--raw]`):**
   - 연결된 디스플레이 목록(Vendor/Model/Serial/Bounds/Scale), USB HID 터치 장치 목록, `IORegistry` USB-C 포트 매칭 결과, 실시간 원시 터치 좌표 스트림 출력.
5. **단위 테스트 (`TouchCoreTests`):**
   - 실기기 캡처 샘플 기반 멀티터치 파싱, 엣지 캘리브레이션 오차 감소 검증, 합성 스톰 패킷 차단 회귀 테스트.

### 검증 기준
- [x] `swift test` 전 항목 통과 (`TouchCoreTests` 9/9, 실기기 858B Istaric 디스크립터 파싱 포함)
- [x] `wisecoco-ctl probe --raw` 실행 시 Wisecoco 14" 터치 좌표 정규화(`0.0~1.0`) 실시간 출력 확인 (`201/201` 패킷, 마우스 폴백 `0`)
- [ ] 로컬 인증서(`make-cert.sh`) 발급 후 재빌드 시 Input Monitoring 권한 유지 실측 *(스크립트 완료, 사용자 선택 실행)*

---

## Phase 2: Tier 1 — 네이티브 확장 모니터 멀티터치 드라이버 MVP (4 ~ 5일)

Wisecoco 14"를 macOS의 일반 확장 모니터로 쓰면서 멀티터치·제스처·포인터 복귀까지 매끄럽게 동작시키는 단계입니다.

### 작업 항목
1. **HID 입력 매니저 (`IOHIDDigitizerBackend` & `IOHIDSeizedMouseBackend`):**
   - Windows 순서 비동기 Feature Report 초기화 (`Contact Count Maximum` 500ms 타임아웃 → `Input Mode` 멀티터치 설정).
   - `IOHIDDeviceOpen` 반환 코드(`0xe00002e2`) 기반 3초 주기 TCC 권한 대기/자동 복구 루프.
   - Wake 후 +3s/+8s Feature Report 재초기화 및 핫플러그 자동 재연결.
2. **디스플레이 매핑 & 페어링:**
   - Apple Silicon `IORegistry`(`usb-drdN` ↔ `atcN-dpphy`) 자동 매칭.
   - 매칭 불가(독/HDMI 분리) 시 `WisecocoBarMenu`의 인터랙티브 Tap-to-Identify 오버레이 및 18점 캘리브레이션 마법사 구현.
   - 프로필 영속화 (`~/Library/Application Support/WisecocoBar/profiles.json`).
3. **제스처 엔진 & `CGEvent` 주입기:**
   - 탭/더블탭(정착 중앙값 + 리프트 점프 억제), 1/2손가락 관성 스크롤(트랙패드 Phase), 핀치 줌, 3/4손가락 Spaces/Mission Control 스와이프.
   - **Return Pointer After Touch** + 타 디스플레이 점프 후 150ms 드래그 가드 + `AXUIElement` 이전 창 포커스 복원.
   - `IOPMAssertionDeclareUserActivity`로 슬립 깨우기(첫 터치는 화면만 깨우고 오클릭 방지).
4. **데몬 & 메뉴바 컨트롤러 (`LaunchAgent`):**
   - Unix Domain Socket(`bard.sock`) 제어 프로토콜(`status`, `pause`, `re-pair`, `calibrate`).
   - 메뉴바 상태 아이콘 및 `launchctl` 설치/제거 스크립트.

### 검증 기준
- [x] `wisecoco-bard` 데몬, `CGEventInjector`, `GestureEngine`, `IPCServer`, `LaunchAgent` 스크립트 구현 및 빌드 경고 0건
- [x] `T4D110` TB4 독 + 클램쉘 환경에서 `Istaric 3632:0503` 터치 패킷 수신 확인 (`Feature GET_REPORT` `[04 03 09 04]` 펌웨어 버그 우회 반영)
- [ ] 케이블 분리→재연결 및 Mac 절전→복귀 5회 반복 내구성 테스트 *(Phase 5에서 통합 검증)*

---

## Phase 3: Tier 2 — 전용 프레임버퍼 서페이스 + 커서 무간섭 서비스 데몬 (4 ~ 5일)

Tier 1 위에 **전용 프레임버퍼 장치 모드**를 추가하여, 메인 마우스 커서와 macOS 데스크톱을 100% 격리한 채 바 모니터를 전용 터치 서페이스로 운용할 수 있게 합니다.

### 작업 항목
1. **POSIX 공유 메모리 `FramebufferHub` 구현:**
   - 더블 버퍼 SHM (`/wisecoco_bar_fb_0`, `/wisecoco_bar_fb_1`, `BGRA8888`, `3840×1100` 또는 `1920×550`).
   - `fb_acquire` / `fb_commit(dirty_rects)` / `fb_released` Unix Socket IPC 핸들러 구현.
2. **보더리스 전용 Metal 서페이스 (`MacOSExclusiveSurfaceBackend`):**
   - `NSPanel` (`.nonactivatingPanel`, `.canJoinAllSpaces`, `mainMenuWindow + 1`)을 Wisecoco `CGDisplayBounds`에 픽셀 단위로 고정.
   - `CAMetalLayer` + `MTLTexture` Dirty Rect 부분 업로드 및 60Hz 렌더링.
   - 디스플레이 해상도/배치 변경 시 자동 위치 재고정.
3. **커서/데스크톱 완전 격리 (`PointerGuard`):**
   - `CGEventTap`으로 물리 마우스 커서의 Wisecoco 진입 차단 (`Option` 키 홀드 시 임시 허용).
   - Dock 및 타 앱 창이 Wisecoco에 침범 시 메인 모니터로 자동 이동.
   - 전용 모드 활성 중 `CGEventPost`를 비활성화하고 `TouchFrame`을 소켓 구독 클라이언트로 직접 브로드캐스트.
4. **런타임 모드 전환 (`os_monitor` ↔ `exclusive_fb`):**
   - 메뉴바 및 `wisecoco-ctl mode <os|fb>` 명령으로 재시작 없이 즉시 전환.
5. **참조 클라이언트 2종 제작 (`examples/`):**
   - `examples/python_fb_client/`: Python `mmap` + Unix Socket으로 60fps 컬러 패턴·멀티터치 10점 리플(ripple) 테스트 앱.
   - `examples/web_dashboard/` 또는 SwiftUI 내장 데모: 시계·CPU/메모리·미디어·매크로 버튼이 배치된 3840×1100 전용 바 대시보드 샘플.

### 검증 기준
- [x] 메인 모니터(LG 4K)에서 마우스/타이핑을 유지한 채 Wisecoco 14"에 멀티터치를 수행해도 메인 커서·포커스 완전 격리 확인 (`PointerGuard` 정상 동작)
- [x] `examples/python_fb_client/demo_client.py`가 POSIX SHM(`1920×550 → 3840×1100` 2× 스케일)에 전체 화면 렌더링 및 정방향 멀티터치 리플 실기기 검증 완료 (`~27.6 fps`)
- [x] `wisecoco-ctl mode os` ↔ `wisecoco-ctl mode fb` 런타임 전환 구현 및 검증 완료
- [x] 실기기 수정 내역: `NSPanel(contentRect:screen:)` origin 이중 가산 제거, `CIImage(mtlTexture:)` 수직 반전 보정(`.oriented(.downMirrored)`), arm64 안전 `ShmShim` 추가

---

## Phase 4: Tier 3A — 최악의 경우(비모니터) 하드웨어 프레임버퍼 브릿지 (5 ~ 7일)

macOS가 Wisecoco를 모니터로 구동할 수 없거나(예: M3 Air 덮개 열림 + LG 4K 동시 사용) macOS 디스플레이 스택에서 완전히 분리해야 할 때 가동하는 **진짜 프레임버퍼 장치** 구현 단계입니다.

### 필요 하드웨어 (Tier 3A 선택 시)
- **Raspberry Pi 5** (권장) 또는 **Raspberry Pi 4 / CM4** (4GB 이상 권장)
- Micro-HDMI to Mini-HDMI 케이블 (4K@60Hz 대응)
- USB-C OTG 데이터 케이블 (Mac ↔ RPi USB-C 포트) + 별도 전원 경로(RPi 전원 및 Wisecoco 보조 5V/2A 전원)
- USB 데이터 케이블 (RPi USB-A ↔ Wisecoco 터치 포트)

### 작업 항목
1. **RPi 4/5 OS & USB-C NCM Gadget 프로비저닝 (`scripts/rpi/`):**
   - `libcomposite` systemd 서비스: CDC-NCM USB Ethernet 가젯 자동 생성, 고정 IP `169.254.14.2/30` 할당.
   - macOS 측 USB Ethernet 인터페이스 자동 감지(Link-local `169.254.14.1/30` 또는 mDNS `wisecoco-fb.local`).
2. **Linux DRM/KMS `3840×1100 @ 60Hz` 출력 설정:**
   - RPi 5: `/boot/firmware/cmdline.txt` 커스텀 모드(`video=HDMI-A-1:3840x1100@60D`) 및 필요 시 커스텀 EDID 바이너리 생성기(`scripts/rpi/gen-edid.py`) 작성.
   - RPi 4: `hdmi_enable_4kp60=1` + CVT-RB `282.89MHz` 타이밍 적용.
3. **Rust 브릿지 에이전트 (`bridge-agent/wisecoco-fb-agent`):**
   - `drm_fb.rs`: `/dev/dri/card0` 오픈, `3840×1100` `XRGB8888` Dumb Buffer 2개 생성, 타일 블릿 후 `drmModePageFlip` 원자적 스왑.
   - `evdev_touch.rs`: `/dev/input/event*`에서 ILITEK `222a:0001` 자동 탐색 및 `EVIOCGRAB`, `ABS_MT_*` 멀티터치 슬롯 파싱 → `WFB1 TOUCH_FRAME` 송신.
   - `protocol.rs`: TCP `169.254.14.2:14100` 서버, `LZ4`/`Zstd`/`RAW` 타일 디코드, 2초 하트비트 타임아웃 시 연결 정리 및 대기 화면 표시.
4. **macOS 데몬 원격 백엔드 (`RemoteUsbFbBackend` + `RemoteEvdevTouchBackend`):**
   - `FramebufferHub`의 Dirty Rect를 `64×64` 타일 단위로 압축(LZ4 기본) 후 `WFB1` 프로토콜로 송신.
   - 링크 포화 감지 시 동적 해상도 축소(`1920×550` 2x 업스케일) 자동 적용.
   - **핵심:** Phase 3에서 만든 `python_fb_client`와 대시보드 클라이언트를 **코드 한 줄 수정 없이** 그대로 Tier 3A 브릿지 위에서 실행 검증!

> **보조 폴백 (Tier 3C — SBC 없이 M3 덮개 열림 3화면 필요 시):**  
> DisplayLink **DL-6950** 4K 어댑터 + DisplayLink Manager (+ 필요 시 BetterDisplay Virtual Screen `3840×1100` 스트리밍)를 연결한 뒤 **Phase 3 (Tier 2 데몬)**을 그대로 얹으면 SBC 구축 없이도 즉시 3화면 전용 바 구성을 달성할 수 있습니다.

### 검증 기준
- [ ] macOS `시스템 설정 > 디스플레이`에 Wisecoco가 **전혀 표시되지 않음** (M3 Air 덮개 열림 + LG 4K와 완벽 공존)
- [ ] macOS TCC 권한(Input Monitoring / Accessibility / Screen Recording) **0개**로 동작
- [ ] RPi 4/5 → Wisecoco 14" 네이티브 `3840×1100 @ 60Hz` 화면 출력 및 Phase 3 샘플 클라이언트 정상 렌더링(UI 갱신 30~60fps, 터치 왕복 지연 `<15ms`)

---

## Phase 5: 안정화, DDC/CI 및 패키징 (2 ~ 3일)

### 작업 항목
1. **절전/웨이크 & 잠금/해제 & 핫플러그 내구성 강화:**
   - [x] `PointerGuard`의 `CGEventTap`을 전용 `.userInteractive` 백그라운드 `RunLoop` 스레드로 분리하여 Metal `nextDrawable()` 블로킹이 시스템 마우스 이동으로 전파되지 않도록 격리.
   - [x] `PointerGuard`에 잠금/절전 일시 중지(`setSuspended`), 대체 활성 디스플레이 존재 여부 검사, `lastAllowedPoint` 유효성 재검증 추가.
   - [x] `DaemonController`에 `CGDisplayRegisterReconfigurationCallback`, `NSApplication.didChangeScreenParametersNotification`, `NSWorkspace` 슬립/웨이크, `com.apple.screenIsLocked`/`Unlocked` 구독 및 지연 복구(`+0.4s/+0.5s/+1.5s`), 웨이크 후 `+3s/+8s` `HIDTouchManager.reinitFeatureReports()` 호출 연동.
   - [x] `ExclusiveMetalSurface`에 `UnconstrainedPanel`(`constrainFrameRect` 무변경), `contentView?.frame` 및 `autoresizingMask` 동기화, `present(...)` 시 프레임 드리프트 자가 복구 추가.
   - [x] `examples/rust_shortcut_pad`에서 실제 시각 변화(눌림/리플/플래시/상태 변경)가 없을 때 불필요한 전체 `3840×1100` `fb_commit`을 생략하도록 개선.
   - [ ] 20회 연속 USB-C 분리/재연결, Mac 잠자기/깨우기, LG 4K 분리/재연결 시 메모리 누수·유령 HID 핸들·포인터 가드 잠김 없음 실기기 검증.
   - [ ] Wisecoco 무신호 절전 버그(백라이트 유지/RGB 테스트 패턴) 발생 시 소프트웨어 블랙아웃(Tier 2) 또는 RPi HDMI DPMS OFF(Tier 3A) 워크어라운드 적용.
2. **안전한 DDC/CI 제어 (선택적):**
   - Apple Silicon `IOAVService`로 밝기(`0x10`) 및 화이트밸런스(`0x14/0x16/0x18/0x1A`)만 제한 허용, 미지원 시 소프트웨어 디밍 폴백.
3. **설치/제거 자동화 및 문서화:**
   - `./scripts/install.sh` / `./scripts/uninstall.sh` (`LaunchAgent` 등록, 로그 로테이션 `~/Library/Logs/WisecocoBar/`).
   - 트러블슈팅 가이드 업데이트 (`tccutil reset`, USB 전원 이슈, EDID 복구 절차).

---

## 리스크 레지스터 및 대응 전략

| ID | 리스크 | 발생 가능성 | 영향도 | 선제적 대응 및 완화 전략 |
|---|---|---|---|---|
| **R1** | M3 MacBook Air 덮개 열림 상태에서 LG 4K + Wisecoco 동시 DP 출력 불가 | **매우 높음** (하드웨어 사양) | 높음 | 클램쉘 운용 시 Tier 1/2 사용. 덮개 열림 3화면 필수 시 **Tier 3A (RPi 4/5 FB 브릿지)** 또는 **Tier 3C (DisplayLink DL-6950 + Tier 2)**로 분기 |
| **R2** | 단일 USB-C 포트 전력 부족으로 화면 깜빡임 또는 USB 2.0 터치 링크 단절 | 높음 | 높음 | Wisecoco 보조 전원 포트에 `5V/2A~3A` 어댑터 상시 연결, `probe-hardware.sh`에서 커널 `transaction error` 자동 검사 |
| **R3** | 실기기 터치 컨트롤러가 ILITEK(`222a:0001`)이 아닌 WCH(`27c0:0859`) 등 타 리비전임 | 중간 | 중간 | Phase 0에서 `VID:PID` 확정. `TouchInputBackend`에 Type A(Digitizer) + Type B(All-Interface Seize) + Type C(`IOUSBHost`) 모두 대비 |
| **R4** | macOS가 `3840×1100`을 LoDPI만 노출하거나 잘못된 비율로 출력 | 높음 | 중간 | BetterDisplay Flexible Scaling / HiDPI `1920×550` 프로필 적용, 최악의 경우 Tier 3A Linux KMS 커스텀 EDID로 우회 |
| **R5** | 재빌드 시 macOS TCC 권한 무효화 및 `IOHIDCheckAccess` 오반환(macOS 27.2) | **매우 높음** | 중간 | Phase 1부터 `make-cert.sh` 로컬 인증서 고정 서명 의무화 + `IOHIDDeviceOpen` 반환값(`0xe00002e2`) 기반 3초 재시도 루프 |
| **R6** | 저가 터치 컨트롤러의 터치 스톰(report storm)으로 메인 화면 오클릭 | 낮음~중간 | 높음 | `TouchCore`에 공간 연속성 검증기 + 1초 무음 프로베이션 격리 내장, 전용 모드에서는 `CGEventPost` 원천 차단 |
| **R7** | Tier 3A USB 2.0 OTG 대역폭 초과 (전체 화면 60fps 동영상 등) | 중간 | 낮음 | Dirty-Rect 타일 + LZ4 압축으로 일반 UI 1~15MB/s 유지, 대역폭 초과 프레임만 동적 `1920×550` 또는 JPEG 타일로 자동 다운시프트 |
