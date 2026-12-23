# 03. 오픈소스 macOS 터치 드라이버 & 바 모니터 프로젝트 조사

> 상세 원문 README 및 설계 문서는 [raw/](raw/) 디렉터리에 오프라인 아카이브되어 있습니다.

## 1. 핵심 오픈소스 프로젝트 비교표

| 프로젝트 | 언어 / 라이선스 | 최근 활동 | 핵심 타깃 | Wisecoco 14" 적용성 & 배울 점 |
|---|---|---|---|---|
| **[kashmeister/mactouch](https://github.com/kashmeister/mactouch)** | Swift / MIT | 2026-12 | 범용 USB 터치 모니터 | **⭐ 최우선 참고:** **Wisecoco 3840×1100 (ILITEK `222a:0001`) 실기기 검증 완료!** 4종 컨트롤러 통합 처리, Windows 순서 Feature Report 초기화, 18점 엣지 보정 캘리브레이션, 포인터 복귀, CLI 진단(`--check`, `--probe --raw`, `--capture`). |
| **[Seol-JY/xeneon-edge-companion](https://github.com/Seol-JY/xeneon-edge-companion)** | Swift 6 / MIT | 2026-12 | Corsair Xeneon Edge (`2560×720`) | **⭐ Tier 2(전용 대시보드/데몬) 최고 참고:** 일반 모니터 모드 ↔ 대시보드 모드 전환, 포인터 가드(`Option`키로 통과), Dock 차단, 창 튕겨내기, `IOAVService` 기반 DDC/CI 화이트밸런스, 로컬 코드사이닝(`make-cert.sh`), 한국어 UI. |
| **[joshsorenson/edge-starter](https://github.com/joshsorenson/edge-starter)** | Rust + Tauri 2 / MIT | 2026-11 | Corsair Xeneon Edge (`2560×720`) | **⭐ 커서 없는 전용 UI 레퍼런스:** macOS **27.2 (Apple Silicon)** 검증! 모든 HID 인터페이스 개별 `SEIZE_DEVICE` 점유, Retina 2x 메인 + 1x 바 모니터 경계 배치, 웹 UI에 `edgetouch` 원시 터치 이벤트 직접 주입, `IOHIDCheckAccess` 버그 우회. |
| **[hasanbahadirkoca/macTouchScreen](https://github.com/hasanbahadirkoca/macTouchScreen)** (TouchRemap) | Swift / MIT | 2026-10 | ARZOPA A1-T (ILITEK `222a:0001`) | **Wisecoco와 동일 ILITEK `222a:0001` 단일 USB-C 검증!** Apple Silicon `IORegistry` (`usb-drdN` ↔ `atcN-dpphy`) 자동 포트-디스플레이 매핑 기법. |
| **[mrnocreativity/xeneon-wch-touchscreen-driver-macos](https://github.com/mrnocreativity/xeneon-wch-touchscreen-driver-macos)** | Swift / MIT | 2026-11 | WCH `27c0:0859` 바 모니터 | 터치 스톰(report storm) 신뢰도 추적 필터링, `AXUIElement` 기반 이전 창 포커스 무클릭 복원, Unix 소켓 기반 `status`/`re-pair` 데몬 CLI 아키텍처. |
| **[shueber/Touch-Up](https://github.com/shueber/Touch-Up)** | Obj-C / MIT | 2026-10 | 범용 USB 터치 모니터 | RWTH Aachen HCI 연구실 제작. 재사용 가능한 `TouchUpCore` 프레임워크 분리 설계, iPadOS 스타일 제스처 모델. |
| **[waydabber/BetterDisplay](https://github.com/waydabber/BetterDisplay)** + **[betterdisplaycli](https://github.com/waydabber/betterdisplaycli)** | Swift / 상용(무료/Pro) | 2026-12 | macOS 디스플레이 제어 | `3840×1100` 비표준 해상도의 HiDPI(`1920×550`) 강제, EDID 오버라이드, Virtual Screen 스트리밍(DisplayLink 우회), CLI 자동화. |
| **[Stengo/DeskPad](https://github.com/Stengo/DeskPad)** | Swift / MIT | 2026-02 | 가상 모니터 (`CGVirtualDisplay`) | macOS 비공개 `CGVirtualDisplay` API 래핑 및 윈도우 미러링 패턴(DisplayLink/가상 화면 구현 참조). |

---

## 2. 상용 대안 요약

- **UPDD (Touch-Base Universal Pointer Device Driver):** https://touch-base.com/download-macos
  - 장점: 오랜 기간 검증된 상용 macOS 멀티터치 드라이버, 다양한 컨트롤러 지원.
  - 한계: 유료 라이선스, 클로즈드 소스, 전용 프레임버퍼/위젯 데몬이나 커서 무간섭 직접 이벤트 라우팅 같은 커스텀 확장이 불가능.

---

## 3. 프로젝트별 핵심 아키텍처 패턴 추출

### 패턴 1: "진단 우선" 설계 (`MacTouch` + `Xeneon WCH Driver`)
- 드라이버를 설치/구동하기 전에 `hidutil list`, `--probe --raw`, `--capture=VID:PID`로 실제 장치가 어떤 Usage Page, Report ID, Logical Min/Max, Contact Count를 보내는지 즉시 덤프할 수 있어야 합니다.
- 데몬이 백그라운드(LaunchAgent)로 실행 중일 때 두 번째 프로세스가 HID를 중복 점유하지 않도록 **로컬 Unix Domain Socket**을 통해 `status`, `mode`, `re-pair`, `probe` 명령을 전달합니다.

### 패턴 2: 이중 모드(OS 모니터 모드 ↔ 전용 바 데몬 모드) 전환 (`EdgeCompanion`)
- 사용자가 바 모니터를 일반 확장 화면(타임라인, 터미널, 메신저 배치)으로 쓰고 싶을 때와, 메인 작업을 방해하지 않는 전용 터치 대시보드/컨트롤 서페이스(시계, 리소스 모니터, 미디어, AI/에이전트 상태, 매크로 패드)로 쓰고 싶을 때가 다릅니다.
- **전용 모드에서의 핵심 UX 장치:**
  1. 보더리스 풀스크린 창(macOS 네이티브 풀스크린 Space 대신 `CGShieldingWindowLevel` 또는 메뉴바 상단 레벨 보더리스 `NSPanel` 사용 — 네이티브 풀스크린은 메뉴바 앱이 유지하기 어렵고 Mission Control을 오염시킴).
  2. **포인터 가드:** `CGEventTap`으로 마우스 커서가 바 모니터 영역으로 진입하는 것을 차단(`Option` 홀드 시 일시 해제).
  3. **Dock / 외래 창 차단:** Dock이 바 모니터로 이동하는 것을 막고, 실수로 바 모니터에 뜬 일반 앱 창을 메인 디스플레이로 재배치.
  4. **커서 무이동 터치:** 터치 이벤트를 `CGEvent`가 아닌 내부 IPC/WebView/Metal 서페이스로 직송.

### 패턴 3: Apple Silicon `IOAVService` 기반 DDC/CI 제어 (`EdgeCompanion` / `MonitorControl`)
- USB-C DP Alt Mode로 연결된 모니터는 Apple Silicon의 비공개 `IOAVService` API를 통해 소프트웨어적으로 밝기(VCP `0x10`)나 색온도/RGB 게인(VCP `0x14`, `0x16`, `0x18`, `0x1A`) 제어가 가능할 수 있습니다.
- 단, 저가형 바 모니터 보드는 전원/입력 전환 VCP 코드에 민감하거나 물리 버튼이 없어 오동작할 위험이 있으므로, 밝기/RGB 외 위험한 VCP 코드는 쓰지 않는 안전 가드레일이 필요합니다(그리고 `IOAVService` 호출 실패 시 앱이 죽지 않도록 선택적 기능으로 격리).

### 패턴 4: 다중 해상도/스케일링 환경에서의 좌표계 정확성 (`edge-starter` / `MacTouch`)
- 메인 모니터가 Retina 2x (`LG HDR 4K`, 논리 `2560×1440`, 물리 `5120×2880`)이고 Wisecoco가 1x LoDPI(`3840×1100`) 또는 2x HiDPI(`1920×550`)일 때, **물리 픽셀이 아닌 CoreGraphics 글로벌 포인트 좌표계(`CGDisplayBounds`)**를 기준으로 윈도우 배치와 터치 정규화(`0.0~1.0` → `bounds.origin + (nx * bounds.width, ny * bounds.height)`)를 수행해야 어긋나지 않습니다.
- 디스플레이 회전(`0°/90°/180°/270°`) 및 엣지 비선형성(정전식 패널 가장자리 10% 구간에서 좌표가 안쪽으로 쏠리는 현상)을 보정하기 위해 캘리브레이션 계수는 **패널 고유 축 기준 정규화 좌표**로 저장합니다.
