# wisecoco14

**Wisecoco 14" 바 형 터치 모니터 (`3840×1100 @ 60Hz`, USB-C)**를 Apple Silicon macOS에서 **멀티터치 포함**으로 사용하기 위한 통합 드라이버 · 전용 프레임버퍼 서비스 데몬 프로젝트입니다.

일반 macOS 확장 모니터 + 멀티터치 모드(**Tier 1**)뿐만 아니라, 메인 마우스 커서를 전혀 방해하지 않는 전용 서페이스 데몬 모드(**Tier 2**), 그리고 Apple M3 외장 디스플레이 수 제한이나 DP Alt Mode/EDID 호환 실패 같은 최악의 경우를 대비한 **비모니터 하드웨어 프레임버퍼 장치 + 전용 서비스 데몬(Tier 3A)** 구조까지 하나의 통합 아키텍처로 설계했습니다.

---

## 핵심 조사 결과 요약

1. **하드웨어 확인 (`BOE NV140XTM`, `R140U01T`):**
   - `3840×1100 @ 60Hz` (283 PPI, CVT-RB 픽셀 클럭 ~282.89 MHz), Full-Featured USB-C (DP Alt Mode + USB 2.0 터치 + 전원) + 보조 전원 USB-C (`5V/2A`) + Mini-HDMI.
   - 오픈소스(`kashmeister/mactouch`) 실기기 검증 기준 터치 컨트롤러는 **ILITEK `222a:0001` (10점 멀티터치 HID 디지타이저)**입니다. macOS 기본 드라이버는 이 장치를 점유만 하고 터치를 무시합니다.
2. **현재 호스트(MacBook Air M3 `Mac15,12`, macOS 27.2.1) 핵심 제약:**
   - Base M3 MacBook Air는 **덮개 열림 시 외장 1대**, **클램쉘(덮개 닫힘) 시 외장 2대**까지 네이티브 출력 가능합니다.
   - 기존 `LG HDR 4K`와 함께 **노트북 화면을 연 채로 3화면**을 쓰려면 네이티브 DP Alt Mode만으로는 물리적 한계에 부딪히므로 **Tier 3A(Linux SBC 프레임버퍼 브릿지)** 또는 **Tier 3C(DisplayLink DL-6950 + Tier 2 데몬)**가 실질적 해법이 됩니다.
3. **물리적 프레임버퍼 제약:**
   - Wisecoco 14" 자체는 DP Alt Mode / HDMI 영상 입력 전용이며 네이티브 USB Bulk 프레임버퍼 모드가 없습니다. 또한 저가 `libusb` USB-HDMI 동글(`MS9132`, `FL2000`)은 `1920×1080` 상한 때문에 `3840×1100` 출력이 불가합니다.
   - 따라서 최악의 경우 **네이티브 `3840×1100@60Hz` 비모니터 프레임버퍼**를 달성하는 최적 경로는 **Raspberry Pi 4/5 USB-C NCM Gadget + Linux DRM/KMS + `evdev` 멀티터치 브릿지(Tier 3A)**입니다.

---

## 문서 구조

| 문서 | 설명 |
|---|---|
| [docs/DESIGN.md](docs/DESIGN.md) | 통합 3단계 아키텍처(Tier 1 / 2 / 3A), `TouchCore` 파이프라인, `IPC`/`SHM`/`WFB1` 프로토콜 명세, TCC·코드사이닝·상태머신 설계 |
| [docs/IMPLEMENTATION_PLAN.md](docs/IMPLEMENTATION_PLAN.md) | Phase 0(실기기 프로브 & Go/No-Go) ~ Phase 5(안정화/패키징) 단계별 구현 로드맵 및 리스크 레지스터 |
| [docs/references/INDEX.md](docs/references/INDEX.md) | 인터넷 수집 자료 전체 인덱스 및 오프라인 저장된 오픈소스 원문 목록 |
| [docs/references/01_hardware_wisecoco14.md](docs/references/01_hardware_wisecoco14.md) | Wisecoco 14" 패널(`NV140XTM`) 제원, EDID/타이밍, ILITEK `222a:0001`, M3 MacBook Air 제약 |
| [docs/references/02_macos_hid_touch_protocol.md](docs/references/02_macos_hid_touch_protocol.md) | USB HID Digitizer(`0x0D`) 규격, `IOHIDManager`/`Seize`/`IOUSBHost` 전략, macOS 27.2 TCC & 서명 주의점 |
| [docs/references/03_macos_display_and_oss_survey.md](docs/references/03_macos_display_and_oss_survey.md) | `MacTouch`, `EdgeCompanion`, `edge-starter`, `TouchRemap`, `Touch-Up`, `BetterDisplay`, `DeskPad` 비교 분석 |
| [docs/references/04_framebuffer_fallback_research.md](docs/references/04_framebuffer_fallback_research.md) | 최악의 경우 비모니터 프레임버퍼 대안 심층 비교 (RPi 4/5 USB-C Gadget, MS9132/FL2000 `libusb`, DisplayLink DL-6950) |

---

## 다음 단계 (Phase 0 실기기 확인)

실제 Wisecoco 14"를 MacBook Air M3에 USB-C로 연결한 뒤 아래 명령으로 하드웨어 상태를 먼저 캡처합니다:

```bash
system_profiler SPDisplaysDataType
ioreg -lw0 | grep -iE "IODisplayEDID|DisplayProductID|DisplayVendorID|AppleATCDPAltModePort"
hidutil list
ioreg -p IOUSB -l -w 0 | grep -E "USB Product Name|USB Vendor Name|idVendor|idProduct"
```

확인된 결과(M3 클램쉘/덮개 열림 운용 여부, `3840×1100` 출력 여부, 실제 터치 컨트롤러 `VID:PID`)에 따라 [docs/IMPLEMENTATION_PLAN.md](docs/IMPLEMENTATION_PLAN.md)의 **Phase 1(공통 코어 + 진단 CLI)**부터 착수합니다.
