# 수집 자료 인덱스 (References Index)

> **수집 일시:** 2026-12-23  
> **대상 하드웨어:** Wisecoco 14" 바 형 터치 모니터 (`R140U01T` / `BOE NV140XTM`, `3840×1100 @ 60Hz`, ILITEK `222a:0001` 10점 멀티터치)  
> **개발/타깃 환경:** Apple Silicon macOS (현재 로컬 머신: MacBook Air M3 `Mac15,12`, macOS 27.2.1, LG HDR 4K + Thunderbolt 4 Dock `T4D110`)

---

## 1. 정리 문서 목록 (`docs/references/`)

| 문서 | 핵심 내용 |
|---|---|
| [01_hardware_wisecoco14.md](01_hardware_wisecoco14.md) | Wisecoco 14" 패널(`BOE NV140XTM-N52`) 제원, `3840×1100@60Hz` 타이밍/EDID, USB-C DP Alt Mode & 전력 제약, 터치 컨트롤러(`ILITEK 222a:0001` 등), Apple M3 MacBook Air 외장 디스플레이 하드웨어 제약 |
| [02_macos_hid_touch_protocol.md](02_macos_hid_touch_protocol.md) | USB HID Digitizer(`0x0D`) 프로토콜 규격, macOS `IOHIDManager` / `kIOHIDOptionsTypeSeizeDevice` / `IOUSBHost` 4가지 컨트롤러 유형별 처리 전략, TCC 권한(`Input Monitoring`, `Accessibility`) 및 코드 사이닝 함정 |
| [03_macos_display_and_oss_survey.md](03_macos_display_and_oss_survey.md) | 오픈소스 macOS 터치 드라이버 및 바 모니터 전용 앱 비교 분석 (`MacTouch`, `EdgeCompanion`, `edge-starter`, `Touch-Up`, `macTouchScreen`, `xeneon-wch-touchscreen-driver-macos`, `BetterDisplay`, `DeskPad`) |
| [04_framebuffer_fallback_research.md](04_framebuffer_fallback_research.md) | 최악의 경우(macOS 일반 모니터 미사용) 프레임버퍼 장치 + 전용 데몬 대안 조사: Apple Silicon 디스플레이 파이프라인 한계, DisplayLink/CGVirtualDisplay, Linux SBC(RPi 4/5) USB-C Gadget DRM/KMS 브릿지, FL2000/MS9132 `libusb` 대안 비교 |

---

## 2. 원본 아카이브 (`docs/references/raw/`)

GitHub REST API를 통해 오프라인 참조용으로 직접 수집한 주요 MIT 오픈소스 레포지토리의 공식 문서 및 핵심 참조 코드입니다.

| 파일 | 원본 저장소 | 라이선스 | 핵심 참조 포인트 |
|---|---|---|---|
| [mactouch_README.md](raw/mactouch_README.md) | [kashmeister/mactouch](https://github.com/kashmeister/mactouch) | MIT | **Wisecoco 3840×1100 실기기 동작 확인**, CLI 진단/캡처/캘리브레이션 UX |
| [mactouch_HARDWARE.md](raw/mactouch_HARDWARE.md) | [kashmeister/mactouch](https://github.com/kashmeister/mactouch) | MIT | Wisecoco 3840×1100 = **ILITEK `222a:0001` (10 contacts)** 실측 호환성표 |
| [mactouch_HOW_IT_WORKS.md](raw/mactouch_HOW_IT_WORKS.md) | [kashmeister/mactouch](https://github.com/kashmeister/mactouch) | MIT | 4종 터치 컨트롤러 분류, Windows 순서 Feature Report 초기화, 제스처/포인터 복귀/18점 캘리브레이션 |
| [mactouch_DECISIONS.md](raw/mactouch_DECISIONS.md) | [kashmeister/mactouch](https://github.com/kashmeister/mactouch) | MIT | 하드웨어 로그 기반 설계 의사결정(타이틀바 드래그, 150ms 포인터 도착 대기, Contact Count Maximum 읽기 등) |
| [mactouch_KnownDevices.swift](raw/mactouch_KnownDevices.swift) | [kashmeister/mactouch](https://github.com/kashmeister/mactouch) | MIT | 드라이버리스 멀티터치(`IOUSBHost`) 리포트 레이아웃 파서 및 테스트 샘플 |
| [xeneon_edge_companion_README.md](raw/xeneon_edge_companion_README.md) | [Seol-JY/xeneon-edge-companion](https://github.com/Seol-JY/xeneon-edge-companion) | MIT | 바 모니터 전용 대시보드 모드(포인터 가드, Dock 차단, DDC/CI 화이트밸런스, 로컬 코드사이닝) |
| [edge_starter_README.md](raw/edge_starter_README.md) | [joshsorenson/edge-starter](https://github.com/joshsorenson/edge-starter) | MIT | macOS 27.2(Apple Silicon) 검증, 커서 이동 없는 Seize 기반 전용 앱, TCC 재시도 루프 |
| [edge_starter_touch.rs](raw/edge_starter_touch.rs) | [joshsorenson/edge-starter](https://github.com/joshsorenson/edge-starter) | MIT | Rust에서 IOKit `IOHIDDeviceOpen(SEIZE_DEVICE)`으로 모든 HID 인터페이스 점유 구현 레퍼런스 |
| [xeneon_wch_driver_README.md](raw/xeneon_wch_driver_README.md) | [mrnocreativity/xeneon-wch-touchscreen-driver-macos](https://github.com/mrnocreativity/xeneon-wch-touchscreen-driver-macos) | MIT | WCH `27C0:0859` 드라이버, 터치 스톰(report storm) 격리 필터, AX 기반 이전 윈도우 포커스 복원 |
| [macTouchScreen_README.md](raw/macTouchScreen_README.md) | [hasanbahadirkoca/macTouchScreen](https://github.com/hasanbahadirkoca/macTouchScreen) | MIT | ILITEK `222A:0001` 단일 USB-C 검증, Apple Silicon `IORegistry`(`usb-drdN`↔`atcN-dpphy`) 자동 포트 매칭 |
| [touch_up_README.md](raw/touch_up_README.md) | [shueber/Touch-Up](https://github.com/shueber/Touch-Up) | MIT | RWTH Aachen HCI 그룹 범용 유저스페이스 HID 드라이버 & `TouchUpCore` 프레임워크 |
| [deskpad_README.md](raw/deskpad_README.md) | [Stengo/DeskPad](https://github.com/Stengo/DeskPad) | MIT | macOS `CGVirtualDisplay` 기반 가상 모니터 생성 및 윈도우 미러링 레퍼런스 |
| [betterdisplaycli_README.md](raw/betterdisplaycli_README.md) | [waydabber/betterdisplaycli](https://github.com/waydabber/betterdisplaycli) | - | BetterDisplay CLI 제어(HiDPI, 가상 화면, DDC 밝기 자동화) |
| [fl2000_drm_README.md](raw/fl2000_drm_README.md) | [klogg/fl2000_drm](https://github.com/klogg/fl2000_drm) | GPL | Fresco Logic FL2000 (`1d5c:2000`) USB-to-HDMI 드라이버 제약(내부 FB 없음, 대역폭 한계) |
| [ms912x_README.md](raw/ms912x_README.md) | [rhgndf/ms912x](https://github.com/rhgndf/ms912x) | GPL | MacroSilicon MS912x/MS9132 (`534d:6021`, `345f:9132`) USB-HDMI 어댑터 리버스 엔지니어링 |

---

## 3. 외부 주요 링크 모음

- **패널/하드웨어:**
  - Wisecoco 공식 사이트: https://wisecocodisplay.com
  - BOE NV140XTM-N52 패널 스펙 (Panelook): https://www.panelook.com
  - Wisecoco R140U01T-HB 매뉴얼 아카이브: https://manuals.plus
- **macOS 디스플레이 / 가상 모니터 / DDC:**
  - BetterDisplay: https://github.com/waydabber/BetterDisplay (https://betterdisplay.pro)
  - DeskPad (`CGVirtualDisplay`): https://github.com/Stengo/DeskPad
  - MonitorControl (Apple Silicon `IOAVService` DDC/CI): https://github.com/MonitorControl/MonitorControl
- **macOS 오픈소스 터치 드라이버 / 바 모니터 앱:**
  - MacTouch: https://github.com/kashmeister/mactouch
  - EdgeCompanion: https://github.com/Seol-JY/xeneon-edge-companion
  - Edge Starter: https://github.com/joshsorenson/edge-starter
  - macTouchScreen (TouchRemap): https://github.com/hasanbahadirkoca/macTouchScreen
  - Touch-Up: https://github.com/shueber/Touch-Up
  - Xeneon WCH Touchscreen Driver: https://github.com/mrnocreativity/xeneon-wch-touchscreen-driver-macos
  - 상용 레퍼런스 UPDD (Touch-Base): https://touch-base.com/download-macos
- **USB 프레임버퍼 / 브릿지 참고:**
  - GUD (Generic USB Display): https://github.com/notro/gud
  - MacroSilicon MS912x/MS913x Linux DRM: https://github.com/rhgndf/ms912x / https://github.com/bambinounos/ms91xx-linux-drm
  - Fresco Logic FL2000 Linux DRM: https://github.com/klogg/fl2000_drm
  - DisplayLink macOS Manager (Synaptics): https://www.synaptics.com/products/displaylink-graphics
- **USB HID 표준:**
  - USB-IF HID Usage Tables (Digitizer Page `0x0D`): https://www.usb.org/hid
  - Microsoft Windows Touch / HID Digitizer Spec: https://learn.microsoft.com/en-us/windows-hardware/design/component-guidelines/touchscreen-required-hid-top-level-collections
