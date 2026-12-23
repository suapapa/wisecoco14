# 02. macOS USB HID 터치 프로토콜 & 시스템 권한 기술 자료

## 1. USB HID Digitizer 표준 규격 (Usage Page `0x0D`)

Windows에서 별도 드라이버 없이 플러그앤플레이로 동작하는 10점 멀티터치 모니터(Wisecoco의 ILITEK `222a:0001` 포함)는 **USB-IF HID Usage Tables (Digitizer Page `0x0D`)** 및 Microsoft Windows Touch 규격을 따릅니다.

### 1.1 주요 HID Usage 코드
| Usage Page | Usage ID | 명칭 | 역할 |
|---|---|---|---|
| `0x0D` (Digitizer) | `0x04` | Touch Screen | 최상위 Application Collection (터치스크린 선언) |
| `0x0D` (Digitizer) | `0x22` | Finger | 개별 손가락 1개의 데이터를 묶는 Logical Collection |
| `0x0D` (Digitizer) | `0x42` | **Tip Switch** | 1-bit 플래그 (`1`=접촉 중, `0`=뗌/호버) |
| `0x0D` (Digitizer) | `0x47` | Confidence | 유효 터치 여부 (팜 리젝션 등) |
| `0x0D` (Digitizer) | `0x51` | **Contact Identifier** | 손가락별 고유 추적 ID (멀티터치 트래킹 핵심) |
| `0x0D` (Digitizer) | `0x54` | **Contact Count** | 현재 패킷에 포함된 유효 접촉 수 |
| `0x0D` (Digitizer) | `0x55` | **Contact Count Maximum** | Feature Report: 장치가 지원하는 최대 동시 터치 수 |
| `0x0D` (Digitizer) | `0x52` | **Input Mode** | Feature Report: 동작 모드 전환 (Mouse / Single / Multi-Touch) |
| `0x0D` (Digitizer) | `0x53` | Device Index / Surface Switch (`0x57`), Button Switch (`0x58`) | Feature Report: 멀티터치 리포트 활성화 스위치 |
| `0x0D` (Digitizer) | `0x56` | Scan Time | 하드웨어 타임스탬프 (100µs 단위) |
| `0x01` (Generic Desktop) | `0x30` / `0x31` | **X / Y** | 절대 좌표 (보통 `LogicalMin=0`, `LogicalMax=4095` 또는 `16384`/`32767`) |

### 1.2 Windows 순서의 Feature Report 초기화 시퀀스
일부 컨트롤러(Hotlotus `0712:0010`, 일부 EETI/WCH/ILITEK 펌웨어)는 호스트가 아래 순서로 Feature Report를 조회/설정하기 전까지 멀티터치 패킷을 보내지 않거나 마우스 에뮬레이션 모드로 머뭅니다(`mactouch` `DECISIONS.md` 검증 내용).

1. **Read `Contact Count Maximum` (`0x0D / 0x55`)** — 반드시 비동기(`IOHIDDeviceGetReportWithCallback`)로 호출하며 타임아웃(500ms) 설정 (주의: macOS `IOHIDDeviceGetReportWithCallback` 타임아웃 단위는 **밀리초(ms)**가 아닌 함수 시그니처 확인 필요 — `mactouch` 가드레일: `timeout` 인자는 ms 단위이므로 `0.5`를 넘기면 타임아웃 없음으로 동작).
2. **Write `Input Mode` (`0x0D / 0x52`)** — Multi-Touch 모드 값(보통 `0x02` 또는 descriptor에 정의된 multi-input 값) 기록.
3. **Write `Surface Switch` / `Button Switch`** (존재할 경우 활성화).
4. **재초기화 트리거:** 디스플레이가 슬립 후 깨어나거나 재연결될 때 패널이 터치 컨트롤러를 리셋할 수 있으므로, **초기 연결 시 + 디스플레이 재연결 시 + Wake 후 3초/8초 시점**에 Feature Report 초기화를 재실행해야 합니다.

---

## 2. macOS에서 터치 컨트롤러 4가지 유형과 캡처 API

실제 오픈소스 사례(`MacTouch`, `edge-starter`, `TouchRemap`, `Xeneon WCH Driver`)를 종합하면 macOS에서 마주치는 USB 터치 컨트롤러는 4가지 유형으로 나뉩니다.

| 유형 | macOS 기본 동작 | 대표 하드웨어 | 권장 캡처 전략 |
|---|---|---|---|
| **Type A: 표준 HID 멀티터치 디지타이저** | 일반 HID 드라이버가 점유하지만 **OS가 터치 입력을 무시(무반응)** | **Wisecoco 14" (ILITEK `222a:0001`, 10점)**, ARZOPA A1-T, Iiyama | `IOHIDManager`로 오픈(Seize 불필요 또는 선택적 Seize), Finger 컬렉션(`0x0D/0x22`) 파싱 |
| **Type B: 절대좌표 마우스 에뮬레이션 (단일터치 / 복합 HID)** | OS가 터치를 **메인 디스플레이의 마우스 클릭으로 변환** (커서 점프) | Corsair Xeneon Edge / Prechen (WCH `27c0:0859`), CX158 마우스모드 | **모든 HID 인터페이스**(Digitizer + Mouse + Vendor)를 각각 `IOHIDDeviceOpen(dev, kIOHIDOptionsTypeSeizeDevice)`로 독점 점유. 실패 시 `CGEventTap` 폴백 필터 |
| **Type C: 드라이버리스 멀티터치 인터페이스** | HID Report Descriptor 요청이 stall되어 macOS가 드라이버 미부착 | CX158 (`eeef:2828`) | `IOUSBHost` 유저스페이스 API로 인터페이스 직접 오픈 후 고정 오프셋 바이트 파싱 |
| **Type D: macOS HID 탐색 시 마우스 모드로 강등되는 장치** | 부팅 직후 디지타이저지만 macOS HID가 읽는 순간 마우스 모드로 고정 | CX156A (`0416:c168` → `c169`) | 장치 연결 수 ms 내에 `IOUSBHost`로 전체 USB 장치를 탈취해 드라이버 없이 재구성 |

> **Wisecoco 14" 핵심 포인트:**  
> ILITEK `222a:0001`(Type A)는 macOS가 원래 마우스 커서를 움직이지 않기 때문에 **Tier 2(전용 데몬/프레임버퍼 모드)에서 "커서 점프 없는 독립 터치"를 구현하기에 가장 이상적인 컨트롤러**입니다! 만약 다른 리비전(Type B, WCH 등)이 걸리더라도 모든 인터페이스를 `kIOHIDOptionsTypeSeizeDevice`로 점유하면 동일하게 메인 마우스 커서와 완전히 격리할 수 있습니다.

---

## 3. Apple Silicon 디스플레이 ↔ 터치 자동 매핑 (`IORegistry`)

단일 USB-C 케이블로 연결된 경우(`macTouchScreen` 검증 기법), Apple Silicon의 `IORegistry` 트리를 따라가면 터치 컨트롤러가 꽂힌 물리 Type-C 포트와 해당 포트에서 나가는 DisplayPort Alt Mode 디스플레이를 자동으로 1:1 매칭할 수 있습니다:

```text
IOHIDDevice (ILITEK 222a:0001)
  └─ 부모 체인 추적 ─▶ usb-drdN (Type-C 포트 N의 USB 컨트롤러)
  └─ 동일 포트 인덱스 N ─▶ atcN-dpphy ─▶ AppleATCDPAltModePort.DisplayHints (EDID Vendor/Product ID)
  └─ CoreGraphics 매칭 ─▶ CGDisplayVendorNumber / CGDisplayModelNumber (/ CGDisplaySerialNumber)
```

**폴백 정책:** Thunderbolt 독(`T4D110`), USB 허브 경유, HDMI+USB 분리 연결, 또는 EDID 시리얼이 0인 동일 패널 2대 환경에서는 포트 자동 추론이 불가능할 수 있습니다. 따라서:
1. 1순위: `IORegistry` USB-C 포트 매칭
2. 2순위: 저장된 프로필 매칭 (`USB VID:PID:Serial` ↔ `CGDisplay Vendor:Model:Serial`)
3. 3순위: **인터랙티브 페어링 오버레이** (각 외장 화면 서로 다른 위치에 타깃 원 표시 → 사용자가 터치한 타깃으로 즉시 바인딩)

---

## 4. macOS 이벤트 주입 vs 직접 전달 (커서 간섭 해결)

### 4.1 일반 모니터 모드 (Tier 1: `CGEvent` 주입)
- `CGEventCreateMouseEvent` (`leftMouseDown`, `leftMouseDragged`, `leftMouseUp`, `rightMouseDown/Up`)
- `CGEventCreateScrollWheelEvent` (트랙패드 Phase: `began` → `changed` → `ended` → `momentum` 부여 시 iOS/트랙패드식 바운스 & 관성 스크롤 가능)
- **핵심 실전 함정들 (`mactouch` & `xeneon-wch-driver` 교훈):**
  1. **Return Pointer After Touch (포인터 복귀):** 터치 시작 전 물리 마우스 좌표를 저장하고, 제스처 종료 시 원래 위치로 되돌려 메인 화면 작업 방해 최소화.
  2. **150ms 드래그 지연:** 포인터가 다른 디스플레이에서 점프해 온 직후 0ms 만에 `leftMouseDown`을 쏘면 macOS WindowServer가 창 드래그를 놓침 → 타 디스플레이에서 넘어온 드래그는 150ms 대기 후 누름 처리.
  3. **AX 기반 이전 윈도우 포커스 복원:** 터치 시 바 모니터 창을 `AXUIElement`로 활성화하고 제스처 후 이전 활성 앱/창을 합성 클릭 없이 복원.
  4. **유저 활동 선언 (`IOPMAssertionDeclareUserActivity`):** 합성 `CGEvent`는 화면 보호기/절전을 깨우지 못하므로 터치 다운 시 명시적으로 사용자 활동 선언 필요.
  5. **터치 리포트 스톰 격리:** 저가 터치 컨트롤러가 노이즈 패킷 폭주(touch storm)를 낼 때 공간 연속성 검증기로 이상 좌표를 격리하고 1초 무음 복구 프로베이션 적용.

### 4.2 전용 데몬 / 프레임버퍼 모드 (Tier 2 & 3: 커서 완전 격리)
- **`CGEventPost`를 전혀 호출하지 않습니다.**
- Seize(또는 비점유 읽기)한 원시 멀티터치 프레임을 데몬 내부의 UI/프레임버퍼 클라이언트(Unix Socket / XPC / Shared Memory)로 직접 전달합니다.
- 결과: **메인 화면의 마우스 커서 위치, 호버 상태, 키보드 포커스가 단 1픽셀도 흔들리지 않습니다.**
- 추가로 Tier 2(macOS 화면 출력 사용)에서는 **`CGEventTap` 포인터 가드**를 걸어 물리 마우스가 실수로 바 모니터 영역으로 넘어가지 못하게 막고(`Option` 키 누를 때만 통과), Dock 침범을 차단합니다(`EdgeCompanion` 패턴).

---

## 5. macOS TCC 보안 권한 & 코드 사이닝 함정 (macOS 14 ~ 27.2)

실제 macOS 26/27(Apple Silicon) 프로젝트들(`EdgeCompanion`, `edge-starter`, `MacTouch`)이 공통으로 강조하는 필수 규칙입니다:

| 권한 | 필요한 모드 | 시스템 API / 주의점 |
|---|---|---|
| **Input Monitoring** (`ListenEvent`) | **모든 모드 (Tier 1/2/3-USB)** | HID 장치 읽기 및 `kIOHIDOptionsTypeSeizeDevice` 필수. **주의:** `edge-starter`(macOS 27.2 검증)에 따르면 `IOHIDCheckAccess`가 권한이 켜져 있어도 `denied`를 반환하는 버그가 있음 → `IOHIDCheckAccess`를 맹신하지 말고 실제 `IOHIDDeviceOpen` 반환값(`kIOReturnNotPermitted = 0xe00002e2`) 확인 + 3초 주기 재시도 루프 구현 필수! |
| **Accessibility** (`Accessibility`) | Tier 1 (필수), Tier 2 (포인터 가드 시 선택), Tier 3 (불필요) | `CGEventPost`, `CGEventTap`, `AXUIElement` 호출에 필요. `AXIsProcessTrustedWithOptions`로 확인. |
| **Screen Recording** | DisplayLink / `CGVirtualDisplay` 미러링 사용 시에만 필요 | 순수 Tier 1(네이티브 DP), Tier 2(자체 렌더링), Tier 3A(Linux SBC 프레임버퍼)에서는 **불필요**. |

### 코드 사이닝과 TCC 유지 전략
- **문제:** Ad-hoc 서명으로 매번 다시 빌드하면 바이너리 CDHash가 바뀌어 macOS TCC가 이전 빌드에 부여된 Input Monitoring / Accessibility 권한을 무효화합니다(UI 스위치는 켜져 있는데 `0xe00002e2` 에러가 계속 나는 유령 현상 발생!).
- **해결책:**
  1. 프로젝트 초기 세팅 스크립트로 Keychain에 **로컬 자체 서명 코드 사이닝 인증서**(예: `WisecocoBar Dev Cert`)를 1회 생성하고, 모든 빌드에서 동일한 `--sign "WisecocoBar Dev Cert"`와 고정 Bundle Identifier를 사용합니다.
  2. 권한이 꼬였을 때를 대비한 리셋 명령:
     ```bash
     tccutil reset ListenEvent <bundle-id>
     tccutil reset Accessibility <bundle-id>
     ```
- **DriverKit / KEXT를 쓰지 않는 이유:**
  - KEXT는 Apple Silicon에서 사실상 차단됨.
  - `HIDDriverKit`은 Apple 유료 개발자 계정의 특수 Entitlement(`com.apple.developer.driverkit.family.hid.device` 등) 승인이 필요하고, WindowServer 네이티브 터치 라우팅에는 비공개 `displayUUID` 게이트가 있어 개인/오픈소스 개발에 부적합함.
  - 반면 유저스페이스 `IOHIDManager` / `IOUSBHost` + `LaunchAgent`는 Apple 유료 인증서 없이 로컬 개발/배포가 100% 가능합니다.
