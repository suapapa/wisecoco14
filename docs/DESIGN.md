# Wisecoco 14" macOS 터치 및 전용 프레임버퍼 데몬 시스템 설계서

> **대상 하드웨어:** Wisecoco 14" 바 형 터치 모니터 (`R140U01T` / BOE `NV140XTM`, `3840×1100 @ 60Hz`, ILITEK `222a:0001` 10점 멀티터치)  
> **대상 환경:** Apple Silicon macOS (개발 검증 기준: MacBook Air M3 `Mac15,12`, macOS 27.2.1, LG HDR 4K + TB4 Dock)  
> **관련 조사 자료:** [docs/references/INDEX.md](references/INDEX.md)

---

## 1. 설계 목표 및 핵심 원칙

### 1.1 프로젝트 목표
1. **기본 목표 (Tier 1):** Wisecoco 14" 바 모니터를 USB-C 단일 케이블(필요 시 보조 전원)로 Mac에 연결하여 `3840×1100`(또는 HiDPI `1920×550`) 디스플레이 출력과 **10점 멀티터치 및 제스처**를 안정적으로 사용한다.
2. **전용 서페이스 목표 (Tier 2):** 바 모니터를 일반 데스크톱 확장이 아닌 **메인 마우스 커서/포커스를 전혀 건드리지 않는 전용 터치 대시보드·프레임버퍼 장치**로 전환하여 사용할 수 있게 한다.
3. **덮개 열림 3화면 대안 (DisplayLink 폴백):** Apple M3 외장 모니터 개수 한계(노트북 덮개 열림 + LG 4K 동시 사용)가 필요한 경우 DisplayLink DL-6950 어댑터 위에 동일한 Tier 2 데몬을 올려 운용한다.

### 1.2 핵심 설계 원칙
- **단일 코어, 교체 가능한 입출력 백엔드:** Tier 1과 Tier 2(네이티브 DP 또는 DisplayLink) 모두 동일한 서비스 데몬(`wisecoco-bard`)과 터치/프레임버퍼 추상화 계층 위에서 동작한다.
- **단일 HID 소유권(Single Owner):** 백그라운드 서비스 데몬(`LaunchAgent`)만 USB HID 장치를 열고, CLI(`wisecoco-ctl`)와 메뉴바 UI(`WisecocoBarMenu`)는 로컬 Unix Domain Socket으로 데몬과 통신한다.
- **커서 무간섭 우선:** OS 모니터 모드(Tier 1)에서는 포인터 복귀 + AX 포커스 복원을, 전용 모드(Tier 2)에서는 `CGEventPost`를 완전히 배제한 직접 IPC 터치 전달을 사용한다.
- **안전한 하드웨어 내구성:** 터치 컨트롤러 스톰(report storm) 격리, 슬립/웨이크 및 잠금/해제·핫플러그 자동 복구, 전용 스레드 `PointerGuard`, 로컬 코드 사이닝 인증서를 통한 TCC 권한 유지를 설계 단계부터 내재화한다.

---

## 2. 아키텍처 전략 (Tier 1 ↔ Tier 2)

실기기 연결 결과와 사용자의 사용 용도에 따라 아래 의사결정 트리로 동작 티어를 선택합니다.

```mermaid
flowchart TD
    Start["Wisecoco 14\" USB-C 연결 및 Phase 0 프로브"] --> Q1{"macOS에서 3840x1100<br/>영상 출력 가능한가?<br/>(M3 덮개/포트 제약 포함)"}

    Q1 -- "예: 네이티브 DP Alt Mode / HDMI 정상" --> Q2{"사용 용도 선택<br/>(런타임 모드 토글 가능)"}
    Q2 -- "일반 macOS 확장 모니터" --> T1["Tier 1: Native OS Monitor + Multi-Touch<br/>(IOHIDManager -> CGEvent + 포인터 복귀)"]
    Q2 -- "전용 바 대시보드 / 커서 무간섭" --> T2["Tier 2: Exclusive Surface + Service Daemon<br/>(Borderless Metal FB + 포인터 가드 + 직접 IPC 터치)"]

    Q1 -- "아니오: M3 1-외장 한계(덮개 열림)" --> T3C["DisplayLink DL-6950 + Tier 2 데몬<br/>(CGVirtualDisplay로 M3 한계 우회 + 키오스크 격리)"]
```

### 티어별 핵심 특성 비교

| 구분 | Tier 1 (OS 확장 모니터) | Tier 2 (전용 서페이스 데몬) |
|---|---|---|
| **macOS 모니터 등록** | 등록됨 (확장 데스크톱) | 등록됨 (단, 포인터·Dock·창 차단) |
| **영상 경로** | Mac USB-C DP Alt Mode (또는 HDMI) | Mac USB-C / HDMI / DisplayLink |
| **해상도 / 주사율** | `3840×1100@60Hz` (HiDPI `1920×550`) | `3840×1100@60Hz` (Metal 직출력) |
| **터치 경로** | Mac `IOHIDManager` → `CGEvent` | Mac `IOHIDManager`(Seize) → Daemon IPC |
| **메인 커서 간섭** | 순간 이동 후 원위치 복귀 | **완전 0 (커서 이동 없음)** |
| **필요 TCC 권한** | Input Monitoring + Accessibility | Input Monitoring (+ 선택 Accessibility) |
| **M3 Air 덮개 열림 + LG 4K** | 불가 (클램쉘 필요) | DisplayLink 결합 시 가능 |

---

## 3. 통합 소프트웨어 아키텍처

```mermaid
flowchart LR
    subgraph Clients["클라이언트 계층"]
        CLI["wisecoco-ctl<br/>(진단/모드전환/캘리브레이션)"]
        Menu["WisecocoBarMenu.app<br/>(메뉴바 상태/설정 UI)"]
        App1["Dashboard / Widget App<br/>(시스템 모니터·미디어·AI 상태)"]
        App2["Custom FB Client<br/>(Python/Rust/Web Canvas)"]
    end

    subgraph Daemon["wisecoco-bard (macOS LaunchAgent, Swift 6)"]
        IPC["IPC Server<br/>(Unix Domain Socket)"]
        SHM["Framebuffer Hub<br/>(POSIX SHM 더블버퍼 + Dirty Rects)"]
        Mode["Mode & Lifecycle Manager<br/>(Tier1 / Tier2 전환, Sleep/Wake/Lock)"]

        subgraph TouchPipe["TouchCore Pipeline"]
            Norm["Normalizer & 18-pt Calibrator"]
            Storm["Touch Storm Filter"]
            Gest["Gesture Engine<br/>(Tap/Drag/Scroll/Pinch/Swipe)"]
        end

        subgraph Backends["Pluggable Backends"]
            TIn["TouchInputBackend<br/>(IOHIDDigitizer / SeizedMouse /<br/>IOUSBHost)"]
            DOut["DisplayOutputBackend<br/>(OSMonitor / MetalExclusiveSurface)"]
            Guard["PointerGuard & DDC/CI<br/>(CGEventTap / IOAVService)"]
        end
    end

    subgraph HW["하드웨어 계층"]
        Direct["Wisecoco 14\" 직접 연결<br/>(DP Alt Mode + Istaric 3632:0503)"]
    end

    CLI & Menu & App1 & App2 <--> IPC
    App1 & App2 -- "BGRA8888 프레임 쓰기" --> SHM
    IPC <--> Mode
    SHM --> DOut
    TIn --> Norm --> Storm
    Storm -- "Tier 1" --> Gest --> Direct
    Storm -- "Tier 2 (커서 무이동)" --> IPC
    DOut --> Direct
    Guard --> Direct
```

---

## 4. 세부 서브시스템 설계

### 4.1 기술 스택 선정
| 컴포넌트 | 언어 / 프레임워크 | 선정 근거 |
|---|---|---|
| **macOS 데몬 & 코어 (`wisecoco-bard`, `TouchCore`, `wisecoco-ctl`)** | **Swift 6** (SwiftPM, macOS 14+ / Apple Silicon) | `IOKit`(`IOHIDManager`, `IOUSBHost`), `CoreGraphics`, `Metal`, `AppKit`, `AXUIElement`에 FFI 오버헤드 없이 직접 접근. Command Line Tools만으로 빌드 가능하며 검증된 오픈소스(`MacTouch`, `EdgeCompanion`)와 생태계 일치. |
| **메뉴바 앱 (`WisecocoBarMenu.app`)** | **SwiftUI + AppKit** | 최소 리소스(CPU 1% 미만), 보더리스 `NSPanel` 및 `CAMetalLayer` 직접 제어. |
| **외부 클라이언트 SDK (샘플)** | **Rust / Python** | 사용자가 원하는 대시보드(터미널, 모니터링, 단축키 패드 등)를 언어 제약 없이 프레임버퍼에 그릴 수 있도록 제공. |

---

### 4.2 터치 입력 계층 (`TouchInputBackend` & `TouchCore`)

#### A. 컨트롤러 자동 판별 및 어댑터
1. **`IOHIDDigitizerBackend` (주력 — Wisecoco Istaric `3632:0503` / ILITEK `222a:0001`)**
   - `IOHIDManager`로 Usage Page `0x0D` / Usage `0x04`(Touch Screen) 매칭.
   - Finger 컬렉션(`0x0D / 0x22`) 및 비표준 접촉 컬렉션(Tip Switch + X + Y 직접 보유, 펜/마우스 제외)에서 최대 10개 접촉점(`ContactID`, `TipSwitch`, `X`, `Y`) 추출.
   - **Windows 순서 Feature Report 초기화:** 장치 연결, 디스플레이 재연결, Wake 후 +3s/+8s 시점에 비동기 `Contact Count Maximum(0x55)` 읽기(500ms 타임아웃) → `Input Mode(0x52)` 멀티터치 설정 → `Surface/Button Switch` 활성화. *(단, Istaric `3632:0503`은 `GET_REPORT(Feature)` 응답 버그로 인해 기본적으로 생략하며 `--init-mt` 지정 시에만 전송.)*
2. **`IOHIDSeizedMouseBackend` (폴백 — WCH `27c0:0859` 등 마우스 에뮬레이션 리비전)**
   - 동일 `VID:PID`에 속한 **모든 HID 인터페이스(Digitizer + Mouse + Vendor)**를 `IOServiceGetMatchingServices`로 열거해 각각 `IOHIDDeviceOpen(dev, kIOHIDOptionsTypeSeizeDevice)`로 독점 점유.
   - `IOHIDCheckAccess` 오동작(macOS 27.2 버그)을 회피하기 위해 실제 `IOHIDDeviceOpen`의 반환 코드(`0xe00002e2` = `kIOReturnNotPermitted`)를 기준으로 3초 간격 자동 재시도.
   - Seize 실패 시 `CGEventTap`으로 메인 화면 오클릭 차단.
3. **`IOUSBHostRawBackend` (확장 슬롯 — 드라이버리스 멀티터치 컨트롤러)**
   - 향후 다른 바 패널 대응을 위해 `KnownDevices` 리포트 레이아웃 테이블 기반 `IOUSBHost` 직접 읽기 인터페이스 확보.

#### B. 공통 데이터 모델 (`TouchFrame`)
```swift
public struct TouchContact: Sendable, Codable {
    public let id: UInt8          // Contact Identifier (0..9)
    public let phase: TouchPhase  // .began, .moved, .stationary, .ended, .cancelled
    public let normX: Double      // 패널 고유 축 정규화 좌표 (0.0 ... 1.0)
    public let normY: Double      // 패널 고유 축 정규화 좌표 (0.0 ... 1.0)
}

public struct TouchFrame: Sendable, Codable {
    public let timestampNs: UInt64
    public let sourceId: String
    public let contacts: [TouchContact]
}
```

#### C. 디스플레이 페어링 & 18점 엣지 보정 캘리브레이션
- **자동 페어링 우선순위:**
  1. Apple Silicon `IORegistry` 물리 USB-C 포트 추적 (`usb-drdN` ↔ `atcN-dpphy` ↔ `AppleATCDPAltModePort.DisplayHints` EDID Vendor/Product ID)
  2. 저장된 하드웨어 프로필 매칭 (`USB VID:PID:Serial` ↔ `CGDisplay Vendor:Model:Serial`)
  3. 인터랙티브 **Tap-to-Identify 오버레이** (각 외장 화면 서로 다른 좌표에 타깃 표시 → 터치한 화면으로 바인딩)
- **캘리브레이션 수학 모델:**
  - 9개 내부점 + 9개 엣지/코너점(총 18점) 측정으로 축별 선형 보정(`touched = a * target + b`) + 가장자리 10% 구간 비선형 쏠림 보정을 **패널 고유 축 기준**으로 저장하여 `0°/90°/180°/270°` 회전 시에도 재보정이 필요 없게 유지.

#### D. 터치 스톰(Report Storm) 격리 필터
- 연속 패킷 간 비정상적 좌표 점프(물리적 손가락 속도 한계 초과)나 고속 오작동 버스트를 탐지하면 해당 컨트롤러만 `storm_confidence` 모드로 격리.
- 일관된 궤적이 없는 이상치는 폐기하고, 1초간 원시 무음(raw silence) 감지 후 정상 3회 탭 완료 시 일반 모드로 자동 복귀.

---

### 4.3 출력 계층 (`DisplayOutputBackend`) — 2가지 모드 상세

#### Mode 1: `OSMonitorBackend` (Tier 1)
- macOS 확장 모니터로 동작.
- **해상도/HiDPI 관리:**
  - 네이티브 `3840×1100` (283 PPI)은 UI가 지나치게 작으므로, BetterDisplay(`betterdisplaycli`) 또는 macOS 디스플레이 설정과 연동해 **HiDPI `1920×550` (2x Retina 렌더링)**을 권장 기본 프로필로 제공.
- **제스처 → `CGEvent` 변환:**
  - 탭/더블탭(손가락 떼는 순간 점프 방지를 위해 정착 중앙값 사용), 1손가락/2손가락 관성 스크롤(트랙패드 Phase 포함, 99.8%/ms 감쇠), 핀치 줌(확장량 vs 중심 이동량 비교 판정), 3/4손가락 스와이프(Spaces `⌃←/⌃→`, Mission Control, App Exposé).
  - **Return Pointer After Touch** 기본 활성화 + 타 디스플레이 점프 직후 드래그 시 **150ms 대기** + `AXUIElement` 기반 이전 창 포커스 무클릭 복원 + `IOPMAssertionDeclareUserActivity`로 슬립 해제.

#### Mode 2: `MacOSExclusiveSurfaceBackend` (Tier 2 — 소프트웨어 프레임버퍼 모드)
- macOS가 바 모니터에 영상 신호를 출력할 수 있을 때(네이티브 USB-C, Mini-HDMI, 또는 DisplayLink DL-6950), 바 모니터를 **전용 프레임버퍼 서페이스**로 격리하는 모드.
- **윈도우 배치:**
  - macOS 네이티브 풀스크린 Space를 사용하지 않고, 바 모니터의 `CGDisplayBounds` 정확히 일치하는 **보더리스 비활성화 `NSPanel`**(`.nonactivatingPanel`, `.canJoinAllSpaces`, 레벨 `mainMenuWindow + 1`)을 고정 배치.
  - Retina 2x 메인 모니터 + 1x/2x 바 모니터 혼합 환경에서도 CoreGraphics 포인트 좌표계를 기준으로 픽셀 정확도 유지.
- **렌더링 파이프라인:**
  - `CAMetalLayer` + `MTLTexture`가 `FramebufferHub`의 POSIX 공유 메모리(SHM) 버퍼를 읽고 Dirty Rect 영역만 `replaceRegion`으로 업로드해 60Hz VSync 출력.
- **Pointer Guard & Window Quarantine:**
  - `CGEventTap`이 물리 마우스 커서의 `location`을 감시해 바 모니터 경계 진입을 차단(`Option` 키 홀드 시에만 임시 진입 허용).
  - Dock 이동 및 타 앱 창이 바 모니터에 생성되면 자동으로 메인 모니터로 이동.
- **터치 라우팅:** `CGEventPost`를 전혀 호출하지 않고 `TouchFrame`을 `IPCServer`로 직송 → 메인 작업 완전 무간섭.

---

## 5. 로컬 호스트 IPC 및 프레임버퍼 계약 (클라이언트 ↔ `wisecoco-bard`)

- **소켓 경로:** `~/Library/Application Support/WisecocoBar/run/bard.sock` (`chmod 0600`, 현재 사용자 전용)
- **공유 메모리 이름:** `/wisecoco_<pid>_fb0`, `/wisecoco_<pid>_fb1` (더블 버퍼, 데몬 PID별 격리)
  - 기본 포맷: `BGRA8888` (32-bit, Metal과 바이트 순서 일치 → 채널 스와핑 비용 0)
  - 기본 논리 버퍼 선택 가능: `3840×1100` (16.9 MB/buffer) 또는 `1920×550` (4.2 MB/buffer, 백엔드 2× 스케일)
- **프레이밍:** 4-byte Little-Endian 길이 프리픽스 + UTF-8 JSON 페이로드

| 방향 | 메시지 타입 | 주요 필드 | 용도 |
|---|---|---|---|
| Client → Daemon | `get_status` | `{}` | 현재 티어, 연결된 디스플레이/터치 상태, FPS, 스톰 상태 조회 |
| Client → Daemon | `set_mode` | `{"mode": "os_monitor" \| "exclusive_fb"}` | 동작 모드 즉시 전환 |
| Client → Daemon | `fb_acquire` | `{"width": 3840, "height": 1100, "format": "BGRA8888"}` | SHM 프레임버퍼 슬롯 할당 요청 |
| Client → Daemon | `fb_commit` | `{"buffer_idx": 0, "rects": [{"x":0,"y":0,"w":3840,"h":120}]}` | Dirty Rect 커밋 및 출력 트리거 |
| Client → Daemon | `re_pair` / `calibrate` | `{"action": "start" \| "cancel"}` | 인터랙티브 페어링 또는 18점 캘리브레이션 시작 |
| Daemon → Client | `touch_frame` | `{"ts_ns": ..., "contacts": [{"id":0,"phase":"began","x":1200,"y":400}]}` | 정규화/보정 완료된 10점 멀티터치 스트림 |
| Daemon → Client | `fb_released` | `{"buffer_idx": 0, "frame_seq": 42}` | VSync/전송 완료 통지 (백프레셔 제어) |

---

## 6. 상태 머신, 절전/핫플러그 및 보안 설계

### 6.1 데몬 수명주기 상태 머신
```mermaid
stateDiagram-v2
    [*] --> WaitingForHardware
    WaitingForHardware --> NeedsPermission : HID 감지 & 0xe00002e2
    NeedsPermission --> WaitingForHardware : 장치 분리
    NeedsPermission --> NeedsPairing : 권한 획득(3s 재시도 성공)
    WaitingForHardware --> NeedsPairing : HID/Bridge 감지 & 프로필 미일치
    WaitingForHardware --> Active : HID/Bridge 감지 & 자동 매칭 성공
    NeedsPairing --> Active : 페어링 완료
    Active --> Suspended : 디스플레이 Sleep / 화면 잠금
    Suspended --> Active : Wake (+3s/+8s Feature Report 재초기화)
    Active --> WaitingForHardware : 케이블 분리 / USB 리셋
```

### 6.2 보안 및 TCC 권한 유지
- **코드 사이닝:** `scripts/make-cert.sh`로 로그인 키체인에 로컬 자체 서명 코드 사이닝 인증서를 생성하고, 모든 빌드에서 고정 Bundle ID(`dev.wisecoco.bar.daemon`)와 동일 서명을 유지해 재빌드 후에도 Input Monitoring / Accessibility 권한이 초기화되지 않게 한다.
- **소켓 보안:** Unix Domain Socket은 사용자 홈 하위 디렉터리(`0700`)에 생성한다.
- **안전한 종료(`SIGTERM`/`SIGINT`):** Seize한 모든 HID 장치 정상 해제(`IOHIDDeviceClose`), 포인터 가드 `CGEventTap` 해제, SHM 언링크.

### 6.3 잠금·절전·디스플레이 재구성 내구성 (Tier 2)
- **전용 스레드 `PointerGuard`:** `CGEventTap`을 메인 런루프에서 분리해 `.userInteractive` 전용 백그라운드 `RunLoop` 스레드에서 실행한다. `ExclusiveMetalSurface.present(...)`의 텍스처 업로드나 `CAMetalLayer.nextDrawable()` 대기가 발생해도 시스템 마우스 입력이 블로킹되지 않도록 보장한다.
- **안전한 커서 복귀 경계 검사:** `blockedBounds` 바깥에 다른 활성 디스플레이가 존재할 때만 차단을 활성화하고, `lastAllowedPoint`가 차단 영역 내부이거나 비활성 좌표가 되면 유효한 다른 디스플레이 중심으로 자동 재설정한다(단일 디스플레이 전환 중 커서 갇힘 방지).
- **수명주기 이벤트 동기화:** `CGDisplayRegisterReconfigurationCallback`, `NSApplication.didChangeScreenParametersNotification`, `NSWorkspace` 슬립/웨이크 알림, `com.apple.screenIsLocked` / `com.apple.screenIsUnlocked` 분산 알림을 구독한다.
  - 잠금/절전 중에는 `PointerGuard` 이벤트 탭과 `fb_commit` 프레임 프레젠트를 일시 중지해 잠금 화면 및 컴포지터 충돌을 방지한다.
  - 해제/웨이크/디스플레이 재구성 시 지연 재시도(`+0.4~1.5s`)로 `NSPanel` 프레임·`contentView`·`metalLayer` 스케일 및 `PointerGuard` 경계를 재정렬하고, 웨이크 후 `+3s/+8s` 시점에 `HIDTouchManager.reinitFeatureReports()`를 호출한다.
- **오버레이 프레임 클램핑 방지 & 자가 복구:** `UnconstrainedPanel`(`constrainFrameRect` 무변경)을 사용해 잠금 전환 중 AppKit이 패널을 다른 모서리로 밀어내지 않도록 하고, `present(...)` 시점에도 대상 `NSScreen`과 프레임 불일치가 있으면 자동 재정렬한다.
- **클라이언트 커밋 절감:** 전용 프레임버퍼 클라이언트는 빈/정적 터치 프레임마다 전체 `3840×1100` 버퍼를 재렌더링·커밋하지 않고, 눌림 상태·리플·플래시 등 실제 시각 변화가 있을 때만 `fb_commit`을 전송한다.

### 6.4 DDC/CI 안전 가드레일 (선택 기능)
- Apple Silicon `IOAVService` 기반 DDC/CI는 밝기(`VCP 0x10`)와 화이트밸런스(`VCP 0x14/0x16/0x18/0x1A`)만 허용 목록(allowlist)으로 제한한다.
- 전원(`0xD6`), 입력 전환(`0x60`), 공장초기화(`0x04`) 코드는 패널 벽돌/먹통 위험이 있으므로 **절대 전송 금지**한다.
- `IOAVService` 미지원(HDMI 어댑터/DisplayLink 등) 환경에서는 자동으로 소프트웨어 오버레이 디밍으로 폴백한다.

---

## 7. 디렉터리 구조 설계 (구현 시 목표 레이아웃)

```text
wisecoco14/
├── README.md
├── docs/
│   ├── DESIGN.md                         # 본 설계서
│   ├── IMPLEMENTATION_PLAN.md            # 단계별 구현 계획 및 검증 시나리오
│   └── references/                       # 인터넷 수집 자료 및 오픈소스 원문 아카이브
├── scripts/
│   ├── probe-hardware.sh                 # Phase 0 실기기 진단(EDID/USB/HID/커널에러)
│   ├── make-cert.sh                      # 로컬 코드사이닝 인증서 생성
│   ├── build-app.sh                      # Swift 빌드 + 서명
│   ├── install-agent.sh                  # LaunchAgent 등록
│   └── uninstall-agent.sh                # LaunchAgent 해제
├── macos/                                # SwiftPM 패키지 (macOS Host)
│   ├── Package.swift
│   ├── Sources/
│   │   ├── ShmShim/                      # arm64 안전 POSIX shm_open shim
│   │   ├── TouchCore/                    # 순수 로직 (정규화, 18점 캘리브레이션, 스톰 필터, 제스처)
│   │   ├── WisecocoBard/                 # 데몬 (IOHID, Metal FB, PointerGuard, IPC)
│   │   ├── WisecocoCtl/                  # CLI (probe, status, mode, pause/resume)
│   │   └── WisecocoBarMenu/              # 메뉴바 앱 & 캘리브레이션/페어링 오버레이 UI (예정)
│   └── Tests/
│       └── TouchCoreTests/               # 하드웨어 없이 실행 가능한 단위/회귀/스톰 테스트
└── examples/
    ├── python_fb_client/                 # Tier 2 POSIX SHM 데모 (Python stdlib)
    ├── rust_fb_client/                   # Tier 2 POSIX SHM 데모 & 공용 canvas/ipc (Rust)
    ├── rust_gaksi_bar/                   # Tier 2 인터랙티브 Gaksi 아바타 바 (Rust)
    └── rust_shortcut_pad/                # Tier 2 AI 에이전트/앱 단축키 패드 (Rust)
```
