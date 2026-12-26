# Wisecoco 14" macOS 터치 및 전용 프레임버퍼 데몬 시스템 설계서

> **대상 하드웨어:** Wisecoco 14" 바 형 터치 모니터 (`R140U01T` / BOE `NV140XTM`, `3840×1100 @ 60Hz`, ILITEK `222a:0001` 10점 멀티터치)  
> **대상 환경:** Apple Silicon macOS (개발 검증 기준: MacBook Air M3 `Mac15,12`, macOS 27.2.1, LG HDR 4K + TB4 Dock)  
> **관련 조사 자료:** [docs/references/INDEX.md](references/INDEX.md)

---

## 1. 설계 목표 및 핵심 원칙

### 1.1 프로젝트 목표
1. **기본 목표 (Tier 1):** Wisecoco 14" 바 모니터를 USB-C 단일 케이블(필요 시 보조 전원)로 Mac에 연결하여 `3840×1100`(또는 HiDPI `1920×550`) 디스플레이 출력과 **10점 멀티터치 및 제스처**를 안정적으로 사용한다.
2. **전용 서페이스 목표 (Tier 2):** 바 모니터를 일반 데스크톱 확장이 아닌 **메인 마우스 커서/포커스를 전혀 건드리지 않는 전용 터치 대시보드·프레임버퍼 장치**로 전환하여 사용할 수 있게 한다.
3. **최악의 경우 대안 (Tier 3):** Apple M3 외장 모니터 개수 한계(노트북 덮개 열림 + LG 4K 동시 사용), DP Alt Mode / EDID 거부, 또는 macOS WindowServer와 완전히 단절해야 하는 상황에서 **macOS 모니터로 등록하지 않고 순수 프레임버퍼 장치 + 전용 서비스 데몬**으로 구동한다.

### 1.2 핵심 설계 원칙
- **단일 코어, 교체 가능한 입출력 백엔드:** Tier 1, Tier 2, Tier 3 모두 동일한 서비스 데몬(`wisecoco-bard`)과 터치/프레임버퍼 추상화 계층 위에서 동작하도록 설계한다. 최악의 경우 Tier 3로 폴백하더라도 상위 위젯·대시보드·IPC 클라이언트 코드를 버리지 않는다.
- **단일 HID 소유권(Single Owner):** 백그라운드 서비스 데몬(`LaunchAgent`)만 USB HID 장치를 열고, CLI(`wisecoco-ctl`)와 메뉴바 UI(`WisecocoBarMenu`)는 로컬 Unix Domain Socket으로 데몬과 통신한다.
- **커서 무간섭 우선:** OS 모니터 모드(Tier 1)에서는 포인터 복귀 + AX 포커스 복원을, 전용 모드(Tier 2/3)에서는 `CGEventPost`를 완전히 배제한 직접 IPC 터치 전달을 사용한다.
- **안전한 하드웨어 내구성:** 터치 컨트롤러 스톰(report storm) 격리, 슬립/웨이크 및 핫플러그 자동 복구, 로컬 코드 사이닝 인증서를 통한 TCC 권한 유지를 설계 단계부터 내재화한다.

---

## 2. 3단계 아키텍처 전략 (Tier 1 → Tier 2 → Tier 3)

실기기 연결 결과와 사용자의 MacBook Air M3 운용 형태(클램쉘 vs 덮개 열림)에 따라 아래 의사결정 트리로 동작 티어를 선택합니다.

```mermaid
flowchart TD
    Start["Wisecoco 14\" USB-C 연결 및 Phase 0 프로브"] --> Q1{"macOS에서 3840x1100<br/>영상 출력 가능한가?<br/>(M3 덮개/포트 제약 포함)"}

    Q1 -- "예: 네이티브 DP Alt Mode / HDMI 정상" --> Q2{"사용 용도 선택<br/>(런타임 모드 토글 가능)"}
    Q2 -- "일반 macOS 확장 모니터" --> T1["Tier 1: Native OS Monitor + Multi-Touch<br/>(IOHIDManager -> CGEvent + 포인터 복귀)"]
    Q2 -- "전용 바 대시보드 / 커서 무간섭" --> T2["Tier 2: Exclusive Surface + Service Daemon<br/>(Borderless Metal FB + 포인터 가드 + 직접 IPC 터치)"]

    Q1 -- "아니오: M3 1-외장 한계(덮개 열림)<br/>또는 DP/EDID 호환 실패" --> Q3{"macOS WindowServer 완전 격리 및<br/>네이티브 3840x1100@60Hz 필수인가?"}

    Q3 -- "예 (최악의 경우 권장안)" --> T3A["Tier 3A: Linux SBC USB-C Gadget Bridge<br/>(RPi 4/5 DRM/KMS FB + evdev 터치 <-> Mac 데몬)<br/>※ macOS 모니터 0대, TCC 권한 0개"]
    Q3 -- "기성 USB 어댑터 선호<br/>(Screen Recording 허용)" --> T3C["Tier 3C: DisplayLink DL-6950 + Tier 2 데몬<br/>(CGVirtualDisplay로 M3 한계 우회 + 키오스크 격리)"]
    Q3 -- "초저비용 실험용<br/>(1920x550 이하 감수)" --> T3B["Tier 3B: MS9132/FL2000 libusb FB<br/>(실험적 폴백, 3840x1100 물리 불가)"]
```

### 티어별 핵심 특성 비교

| 구분 | Tier 1 (OS 확장 모니터) | Tier 2 (전용 서페이스 데몬) | Tier 3A (SBC 프레임버퍼 브릿지) |
|---|---|---|---|
| **macOS 모니터 등록** | 등록됨 (확장 데스크톱) | 등록됨 (단, 포인터·Dock·창 차단) | **미등록 (순수 주변장치)** |
| **영상 경로** | Mac USB-C DP Alt Mode (또는 HDMI) | Mac USB-C / HDMI / DisplayLink | Mac USB-C (NCM) → RPi 4/5 HDMI 2.0 |
| **해상도 / 주사율** | `3840×1100@60Hz` (HiDPI `1920×550`) | `3840×1100@60Hz` (Metal 직출력) | `3840×1100@60Hz` (Linux DRM/KMS) |
| **터치 경로** | Mac `IOHIDManager` → `CGEvent` | Mac `IOHIDManager`(Seize) → Daemon IPC | RPi `evdev` → USB-NCM → Daemon IPC |
| **메인 커서 간섭** | 순간 이동 후 원위치 복귀 | **완전 0 (커서 이동 없음)** | **완전 0 (물리적 분리)** |
| **필요 TCC 권한** | Input Monitoring + Accessibility | Input Monitoring (+ 선택 Accessibility) | **없음 (0개)** |
| **M3 Air 덮개 열림 + LG 4K** | 불가 (클램쉘 필요) | DisplayLink 결합 시 가능 | **완전 가능** |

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
        Mode["Mode & Lifecycle Manager<br/>(Tier1 / Tier2 / Tier3A 전환, Sleep/Wake)"]

        subgraph TouchPipe["TouchCore Pipeline"]
            Norm["Normalizer & 18-pt Calibrator"]
            Storm["Touch Storm Filter"]
            Gest["Gesture Engine<br/>(Tap/Drag/Scroll/Pinch/Swipe)"]
        end

        subgraph Backends["Pluggable Backends"]
            TIn["TouchInputBackend<br/>(IOHIDDigitizer / SeizedMouse /<br/>IOUSBHost / RemoteEvdev)"]
            DOut["DisplayOutputBackend<br/>(OSMonitor / MetalExclusiveSurface /<br/>RemoteUsbFb)"]
            Guard["PointerGuard & DDC/CI<br/>(CGEventTap / IOAVService)"]
        end
    end

    subgraph HW["하드웨어 / 브릿지 계층"]
        Direct["Wisecoco 14\" 직접 연결<br/>(DP Alt Mode + ILITEK 222a:0001)"]
        SBC["[Tier 3A] RPi 4/5 Bridge<br/>wisecoco-fb-agent (Rust)<br/>DRM/KMS + evdev + USB-C NCM"]
    end

    CLI & Menu & App1 & App2 <--> IPC
    App1 & App2 -- "BGRA8888 프레임 쓰기" --> SHM
    IPC <--> Mode
    SHM --> DOut
    TIn --> Norm --> Storm
    Storm -- "Tier 1" --> Gest --> Direct
    Storm -- "Tier 2 & 3A (커서 무이동)" --> IPC
    DOut --> Direct
    DOut <== "WFB1 프로토콜 (TCP/USB-NCM)" ==> SBC
    SBC <--> Direct
    Guard --> Direct
```

---

## 4. 세부 서브시스템 설계

### 4.1 기술 스택 선정
| 컴포넌트 | 언어 / 프레임워크 | 선정 근거 |
|---|---|---|
| **macOS 데몬 & 코어 (`wisecoco-bard`, `TouchCore`, `wisecoco-ctl`)** | **Swift 6** (SwiftPM, macOS 14+ / Apple Silicon) | `IOKit`(`IOHIDManager`, `IOUSBHost`), `CoreGraphics`, `Metal`, `AppKit`, `AXUIElement`에 FFI 오버헤드 없이 직접 접근. Command Line Tools만으로 빌드 가능하며 검증된 오픈소스(`MacTouch`, `EdgeCompanion`)와 생태계 일치. |
| **메뉴바 앱 (`WisecocoBarMenu.app`)** | **SwiftUI + AppKit** | 최소 리소스(CPU 1% 미만), 보더리스 `NSPanel` 및 `CAMetalLayer` 직접 제어. |
| **Tier 3A Linux SBC 에이전트 (`wisecoco-fb-agent`)** | **Rust** (`drm`, `evdev`, `lz4_flex`, `tokio`) | Raspberry Pi 4/5용 단일 정적 바이너리 배포, 무가비지컬렉션(Zero-GC) 실시간 60Hz DRM 페이지 플립 및 `<2ms` 터치 포워딩 보장. |
| **외부 클라이언트 SDK (샘플)** | **Python / Swift / WebSocket** | 사용자가 원하는 대시보드(터미널, 모니터링, 커스텀 UI)를 언어 제약 없이 프레임버퍼에 그릴 수 있도록 제공. |

---

### 4.2 터치 입력 계층 (`TouchInputBackend` & `TouchCore`)

#### A. 4종 컨트롤러 자동 판별 및 어댑터
1. **`IOHIDDigitizerBackend` (주력 — Wisecoco ILITEK `222a:0001`)**
   - `IOHIDManager`로 Usage Page `0x0D` / Usage `0x04`(Touch Screen) 매칭.
   - Finger 컬렉션(`0x0D / 0x22`) 및 비표준 접촉 컬렉션(Tip Switch + X + Y 직접 보유, 펜/마우스 제외)에서 최대 10개 접촉점(`ContactID`, `TipSwitch`, `X`, `Y`) 추출.
   - **Windows 순서 Feature Report 초기화:** 장치 연결, 디스플레이 재연결, Wake 후 +3s/+8s 시점에 비동기 `Contact Count Maximum(0x55)` 읽기(500ms 타임아웃) → `Input Mode(0x52)` 멀티터치 설정 → `Surface/Button Switch` 활성화.
   - ILITEK `222a:0001`은 macOS가 기본 무시하므로 비점유(Non-seize) 또는 선택적 Seize로 안전하게 동작.
2. **`IOHIDSeizedMouseBackend` (폴백 — WCH `27c0:0859` 등 마우스 에뮬레이션 리비전)**
   - 동일 `VID:PID`에 속한 **모든 HID 인터페이스(Digitizer + Mouse + Vendor)**를 `IOServiceGetMatchingServices`로 열거해 각각 `IOHIDDeviceOpen(dev, kIOHIDOptionsTypeSeizeDevice)`로 독점 점유.
   - `IOHIDCheckAccess` 오동작(macOS 27.2 버그)을 회피하기 위해 실제 `IOHIDDeviceOpen`의 반환 코드(`0xe00002e2` = `kIOReturnNotPermitted`)를 기준으로 3초 간격 자동 재시도.
   - Seize 실패 시 `CGEventTap`으로 메인 화면 오클릭 차단.
3. **`IOUSBHostRawBackend` (확장 슬롯 — 드라이버리스 멀티터치 컨트롤러)**
   - 향후 다른 바 패널 대응을 위해 `KnownDevices` 리포트 레이아웃 테이블 기반 `IOUSBHost` 직접 읽기 인터페이스 확보.
4. **`RemoteEvdevTouchBackend` (Tier 3A 전용)**
   - Linux SBC의 `/dev/input/eventX`(`ABS_MT_SLOT`, `ABS_MT_TRACKING_ID`, `ABS_MT_POSITION_X/Y`)에서 올라온 멀티터치 프레임을 `WFB1` 프로토콜로 수신해 `TouchCore`의 동일한 `TouchFrame` 모델로 주입.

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

### 4.3 출력 계층 (`DisplayOutputBackend`) — 3가지 모드 상세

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

#### Mode 3: `RemoteUsbFbBackend` (Tier 3A — 최악의 경우 하드웨어 프레임버퍼 브릿지)
- **macOS에서 Wisecoco를 모니터로 전혀 인식시키지 않는 완전 격리 아키텍처.**
- **물리 연결:**
  - Mac USB-C ──(USB-C 데이터 케이블 1본)──▶ **Raspberry Pi 5 / Pi 4** ──(Micro-HDMI 2.0 + USB 터치 케이블)──▶ **Wisecoco 14"**
  - *(전원: RPi 5는 별도 5V/5A 전원 또는 PD 스플리터, Wisecoco 보조 전원은 5V/2A 어댑터 권장)*
- **USB-C Gadget 구성 (Linux `libcomposite`):**
  - `f_ncm` (CDC-NCM USB Ethernet — macOS 내장 드라이버로 드라이버 설치 없이 즉시 인식!).
  - 고정 포인트투포인트 서브넷 할당: Mac `169.254.14.1/30` ↔ RPi `169.254.14.2/30` (Wi-Fi/LAN 라우팅 간섭 없음, 지연 `<0.5ms`, USB 2.0 OTG 실효 대역폭 `~35 MB/s`).
- **RPi 측 디스플레이 출력 (`3840×1100 @ 60Hz`):**
  - Linux DRM/KMS (`vc4-kms-v3d`)에 커스텀 타이밍 적용:
    - RPi 5 (Bookworm KMS): `/boot/firmware/cmdline.txt`에 `video=HDMI-A-1:3840x1100@60D` 또는 커스텀 EDID 바이너리(`drm.edid_firmware=HDMI-A-1:edid/wisecoco_3840x1100.bin`) 주입.
    - RPi 4: `hdmi_enable_4kp60=1` + KMS 커스텀 EDID / `hdmi_timings=3840 48 32 180 1100 3 5 39 0 0 0 60 0 282890000 3`.
  - X11/Wayland 데스크톱 컴포지터 없이 `wisecoco-fb-agent`가 `/dev/dri/card0`의 **Dumb Buffer 2개(Front/Back Double Buffering)**를 직접 `mmap`하여 블릿 + `drmModePageFlip`으로 티어링(tearing) 없는 60Hz 출력.
- **RPi 측 터치 캡처:**
  - 커널 내장 `hid-multitouch`가 ILITEK `222a:0001`을 `/dev/input/eventX`로 자동 노출.
  - `wisecoco-fb-agent`가 `EVIOCGRAB`으로 독점 수신 후 멀티터치 슬롯(`ABS_MT_*`)을 정규화해 `WFB1` 프로토콜로 Mac 데몬에 전송.
- **Mac 측 (`wisecoco-bard`):**
  - `FramebufferHub`의 Dirty Rect를 `64×64` (또는 가변 바운딩 박스) 타일로 추출 → **LZ4**(초저지연) 또는 **Zstd** 압축 → TCP(`169.254.14.2:14100`, `TCP_NODELAY`)로 전송.
  - 대역폭 초과(전체 화면 동영상/고속 스크롤) 감지 시 자동으로 **동적 해상도 스케일(`1920×550` 2x 업스케일)** 또는 **JPEG 타일 모드**로 적응형 다운시프트.

---

## 5. 프로토콜 명세

### 5.1 로컬 호스트 IPC 및 프레임버퍼 계약 (클라이언트 ↔ `wisecoco-bard`)

- **소켓 경로:** `~/Library/Application Support/WisecocoBar/run/bard.sock` (`chmod 0600`, 현재 사용자 전용)
- **공유 메모리 이름:** `/wisecoco_bar_fb_0`, `/wisecoco_bar_fb_1` (더블 버퍼)
  - 기본 포맷: `BGRA8888` (32-bit, Metal & Linux DRM `XRGB8888`과 바이트 순서 일치 → 채널 스와핑 비용 0!)
  - 기본 논리 버퍼 선택 가능: `3840×1100` (16.9 MB/buffer) 또는 `1920×550` (4.2 MB/buffer, 백엔드 2× 스케일)
- **프레이밍:** 4-byte Little-Endian 길이 프리픽스 + UTF-8 JSON 페이로드

| 방향 | 메시지 타입 | 주요 필드 | 용도 |
|---|---|---|---|
| Client → Daemon | `get_status` | `{}` | 현재 티어, 연결된 디스플레이/터치 상태, FPS, 스톰 상태 조회 |
| Client → Daemon | `set_mode` | `{"mode": "os_monitor" \| "exclusive_fb" \| "remote_fb"}` | 동작 모드 즉시 전환 |
| Client → Daemon | `fb_acquire` | `{"width": 3840, "height": 1100, "format": "BGRA8888"}` | SHM 프레임버퍼 슬롯 할당 요청 |
| Client → Daemon | `fb_commit` | `{"buffer_idx": 0, "rects": [{"x":0,"y":0,"w":3840,"h":120}]}` | Dirty Rect 커밋 및 출력 트리거 |
| Client → Daemon | `re_pair` / `calibrate` | `{"action": "start" \| "cancel"}` | 인터랙티브 페어링 또는 18점 캘리브레이션 시작 |
| Daemon → Client | `touch_frame` | `{"ts_ns": ..., "contacts": [{"id":0,"phase":"began","x":1200,"y":400}]}` | 정규화/보정 완료된 10점 멀티터치 스트림 |
| Daemon → Client | `fb_released` | `{"buffer_idx": 0, "frame_seq": 42}` | VSync/전송 완료 통지 (백프레셔 제어) |

### 5.2 원격 프레임버퍼 바이너리 프로토콜 `WFB1` (Tier 3A: Mac ↔ RPi 4/5)

```text
 0                   1                   2                   3
 0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|                     Magic = "WFB1" (4B)                       |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|  MsgType (1B) |   Codec (1B)  |          Flags (2B)           |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|                         Sequence (4B)                         |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|                       PayloadLength (4B)                      |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|                       Payload (N bytes)                       |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
```

- **MsgType:**
  - `0x01 HELLO`: 해상도(`width`, `height`), 지원 코덱, 리프레시율, 터치 장치 정보 협상
  - `0x02 FRAME_TILE`: `[x: u16, y: u16, w: u16, h: u16, src_scale: u8, rsv: u8] + compressed_BGRA_bytes`
  - `0x03 FRAME_SYNC`: 누적된 타일을 백버퍼에 반영 완료 → DRM Atomic Page Flip 실행 및 ACK 회신
  - `0x10 TOUCH_FRAME` (RPi → Mac): `[ts_us: u64, count: u8] + count * [id: u8, phase: u8, x_u16: u16, y_u16: u16]`
  - `0x20 DISPLAY_CTRL`: 화면 블랭크(DPMS On/Off), 밝기/소프트웨어 디밍 제어
  - `0x30 PING / 0x31 PONG`: 링크 RTT 측정 및 2초 하트비트 타임아웃 감지
- **Codec:** `0x00 RAW`, `0x01 LZ4` (기본), `0x02 ZSTD`, `0x03 QOI`, `0x04 JPEG_420` (동영상 폴백)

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
- **소켓 보안:** Unix Domain Socket은 사용자 홈 하위 디렉터리(`0700`)에 생성하며, Tier 3A TCP 링크는 USB-NCM 포인트투포인트 링크로컬 인터페이스(`169.254.14.0/30`)에만 바인딩해 외부 Wi-Fi/LAN 노출을 원천 차단한다.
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
- `IOAVService` 미지원(HDMI 어댑터/DisplayLink/Tier 3A) 환경에서는 자동으로 소프트웨어 오버레이 디밍으로 폴백한다.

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
│   ├── build-app.sh                      # Swift 빌드 + 서명 + LaunchAgent 설치
│   └── rpi/                              # [Tier 3A] RPi 4/5 USB-C NCM Gadget & KMS 프로비저닝 스크립트
├── macos/                                # SwiftPM 패키지 (macOS Host)
│   ├── Package.swift
│   ├── Sources/
│   │   ├── TouchCore/                    # 순수 로직 (정규화, 18점 캘리브레이션, 스톰 필터, 제스처, WFB1 코덱)
│   │   ├── WisecocoBard/                 # 데몬 (IOHID/IOUSBHost, Metal FB, PointerGuard, RemoteFb, IPC)
│   │   ├── WisecocoCtl/                  # CLI (probe, status, mode, pair, calibrate, test-fb)
│   │   └── WisecocoBarMenu/              # 메뉴바 앱 & 캘리브레이션/페어링 오버레이 UI
│   └── Tests/
│       └── TouchCoreTests/               # 하드웨어 없이 실행 가능한 단위/회귀/스톰 테스트
├── bridge-agent/                         # [Tier 3A] Rust 프로젝트 (Raspberry Pi 4/5용)
│   ├── Cargo.toml
│   └── src/
│       ├── main.rs
│       ├── drm_fb.rs                     # Linux DRM/KMS Dumb Buffer 더블버퍼링 출력
│       ├── evdev_touch.rs                # hid-multitouch 10점 멀티터치 리더
│       └── protocol.rs                   # WFB1 프레임/타일 디코더 & TCP 서버
└── examples/
    ├── python_fb_client/                 # SHM 프레임버퍼 + 멀티터치 에코/대시보드 데모
    └── web_dashboard/                    # 전용 모드용 3840x1100 샘플 위젯 대시보드
```
