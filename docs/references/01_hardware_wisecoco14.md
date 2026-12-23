# 01. Wisecoco 14" 바 형 모니터 하드웨어 & Apple M3 호스트 제약 분석

## 1. Wisecoco 14" 바 형 모니터 제원 (R140U01T / R140U01T-HB)

Wisecoco 14인치 4K 스트레치 바 터치 모니터는 일반적으로 **BOE `NV140XTM` (예: `NV140XTM-N52`)** LCD 패널과 범용 eDP-to-HDMI/USB-C 컨트롤러 보드, 정전식 멀티터치 디지타이저 보드로 구성됩니다.

### 1.1 LCD 패널 제원 (`BOE NV140XTM-N52`)
| 항목 | 사양 | 비고 |
|---|---|---|
| 패널 모델 | BOE `NV140XTM` (`NV140XTM-N52` 등) | a-Si TFT-LCD, ADS (IPS 동급, Normally Black) |
| 대각 크기 | 14.0" / 14.1" | Active Area `344.22 mm (H) × 98.60 mm (V)` |
| 외곽 치수 | `350.52 × 118.65 × 2.5 mm` | 베어 패널 기준 |
| 네이티브 해상도 | **3840 × 1100** | 약 3.49:1 울트라와이드 바 비율 |
| 픽셀 밀도 | **283 PPI** | LoDPI(1:1) 사용 시 UI가 매우 작아 HiDPI(예: `1920×550` 논리 해상도) 권장 |
| 주사율 | **60 Hz** | |
| 밝기 / 명암비 | 300~350 cd/m² / 1200:1 | 안티글레어 |
| 색역 / 색심도 | 72% NTSC (~100% sRGB) / 8-bit (16.7M) | |
| 내부 인터페이스 | eDP 1.3 (2-Lane, HBR2 5.4 Gbps/lane), 30-pin | 컨트롤러 보드가 HDMI / DP Alt Mode를 eDP로 브릿지 |

### 1.2 비디오 타이밍 & 픽셀 클럭 (`3840×1100 @ 60Hz`)
`3840×1100`은 16:9 / 16:10 표준 CEA 해상도가 아닌 비표준 울트라와이드(>3:1)입니다.
- **표준 CVT-RB (Reduced Blanking) 픽셀 클럭:** 약 **`282.89 MHz` ~ `283 MHz`** (컨트롤러 펌웨어 블랭킹 설정에 따라 최대 ~353 MHz)
- **대표 Modeline (CVT-RB):**
  ```text
  Modeline "3840x1100_60.00" 282.89 3840 3888 3920 4100 1100 1103 1108 1150 -hsync +vsync
  ```
- **참고용 1/2 스케일 (`1920×550 @ 60Hz`) 픽셀 클럭:** 약 `68~75 MHz` (단, 패널 컨트롤러 보드의 내부 스케일러가 `1920×550` 입력을 수락하는지는 실기기 EDID 검증 필요)
- **macOS에서의 핵심 이슈:**
  1. 컨트롤러 보드의 EDID 칩이 `3840×1100` DTD(Detailed Timing Descriptor)를 정상 광고하지 않거나 TV 프로파일(YCbCr)로 잘못 광고하면 macOS에서 화면이 찌그러지거나(1920×1080 강제) 무신호가 됩니다.
  2. `3840×1100`이 인식되더라도 Apple Silicon macOS는 비표준 해상도에 대해 기본 LoDPI만 노출하는 경우가 많아, **BetterDisplay의 Flexible Scaling / HiDPI(논리 `1920×550`)** 또는 **Virtual Screen 미러링**이 필요할 수 있습니다.
  3. **슬립 시 무신호 버그(커뮤니티 보고):** 일부 Wisecoco 컨트롤러 보드는 호스트 절전 시 완전 절전에 들어가지 않고 백라이트 유지 또는 RGB 테스트 화면을 순환하는 경우가 보고되어 있어, 절전/전원 관리 시나리오를 확인해야 합니다.

### 1.3 포트 구성 및 USB-C 단일 케이블 제약
| 포트 | 역할 | macOS 연결 시 주의점 |
|---|---|---|
| **Full-Featured USB-C** | DP Alt Mode 영상 + USB 2.0 터치 데이터 + 전원 | 반드시 **USB 3.1 Gen2 / USB4 / Thunderbolt 풀기능 케이블** 필요 (충전 전용 케이블 불가) |
| **Power-Only USB-C** (번개 아이콘) | 보조 전원 입력 (`5V / 2A` ~ `5V / 3A`) | Mac 포트 전력 부족 시 밝기 상승/화면 깜빡임 또는 **USB 2.0 터치 링크 단절(kernel transaction error)** 발생 → 안정성 확보를 위해 보조 전원 권장 |
| **Mini-HDMI** | 영상 입력 전용 | HDMI 사용 시 터치를 쓰려면 **별도의 USB 데이터 케이블**을 Mac과 연결해야 함 |
| **3.5mm Audio Out** | 헤드폰/라인 출력 | 내장 듀얼 스피커 포함 모델 존재 |

> **중요한 물리적 사실 (프레임버퍼 대안 설계 시 핵심):**  
> Wisecoco 14" 모니터의 USB-C 포트는 **DisplayPort Alternate Mode(고속 차동 영상 신호)** + **USB 2.0(터치 HID)** 구조이며, VoCore나 AX206 같은 **네이티브 USB Bulk 프레임버퍼 모드를 내장하고 있지 않습니다.**  
> 따라서 macOS가 DP Alt Mode / HDMI 영상을 출력하지 못하는 최악의 환경에서 "프레임버퍼 장치"로 쓰려면, **USB-to-HDMI/DP 하드웨어 브릿지**(예: Raspberry Pi 4/5 USB-C Gadget, DisplayLink DL-6950, 또는 저해상도 MS9132/FL2000)가 물리적으로 중간에 위치해야 합니다.

---

## 2. 터치 컨트롤러 실측 정보

오픈소스 `kashmeister/mactouch` 메인테이너의 실기기 검증(`docs/HARDWARE.md`, `docs/HOW-IT-WORKS.md`)을 통해 확인된 Wisecoco 14" (`3840×1100`) 터치 컨트롤러 정보는 다음과 같습니다.

| 항목 | 확인된 값 | 출처 |
|---|---|---|
| 제조사 / 컨트롤러 | **ILITEK** | `kashmeister/mactouch` `HARDWARE.md` |
| USB `VID:PID` | **`222a:0001`** (ILITEK-TOUCH) | `mactouch`, `hasanbahadirkoca/macTouchScreen` |
| 최대 동시 터치 | **10점 멀티터치 (10 contacts)** | 표준 Windows HID Multi-Touch Digitizer |
| HID Usage Page / Usage | Page `0x0D` (Digitizer) / Usage `0x04` (Touch Screen), Finger `0x22` | USB-IF HUT 표준 |
| macOS 기본 동작 | macOS 일반 HID 드라이버가 인터페이스를 점유하지만 **터치해도 아무 동작도 일어나지 않음** | `mactouch` `HOW-IT-WORKS.md` |

### 생산 리비전 변동 가능성 (반드시 실기기 프로브 필요)
중국 OEM 바 모니터는 동일 외관이라도 로트(lot)에 따라 다른 터치 컨트롤러가 탑재될 수 있습니다:
- **ILITEK (`222a:0001`):** 가장 유력. 표준 10점 HID 디지타이저.
- **WCH / QinHeng (`27c0:0859`):** Corsair Xeneon Edge / Prechen HD-123 등에 널리 사용. macOS에서 마우스 에뮬레이션 인터페이스로 동작해 **메인 화면으로 커서가 점프**하는 문제 발생(단일 터치 위주).
- **Hotlotus (`0712:0010`), ELAN (`04f3:5512`), Goodix, Weida, eGalax:** 각각 Contact Count Maximum 읽기 필요, 중복 필드 등 고유 quirk 존재.

---

## 3. 현재 호스트 환경 분석 (MacBook Air M3 `Mac15,12`)

현재 워크스페이스 로컬 머신(`system_profiler`, `ioreg`)에서 확인된 환경과 핵심 하드웨어 제약입니다.

- **호스트 머신:** `MacBook Air` (`Mac15,12`, Apple M3 8-Core CPU / 10-Core GPU, 16GB RAM)
- **OS:** macOS `27.2.1` (Build `26B131`, arm64, Metal 4)
- **현재 연결된 주변장치:**
  - 외장 모니터: `LG HDR 4K` (현재 Main Display, 논리 `2560×1440 @ 60Hz`, 렌더링 `5120×2880`)
  - 독(Dock): `Thunderbolt 4 / USB4 DOCK T4D110` (`VID 0x3447`, `PID 0xa4d1`)
  - 기타: Elgato Wave:3, Fresco Logic USB Hub/Vendor HID(`0x1d5c:0x5530`), USB-C Billboard(`0x0639:0x7213`)

### Apple M3 MacBook Air 외장 디스플레이 하드웨어 제약 (결정적 변수!)
| 사용 모드 | M3 MacBook Air 네이티브 외장 모니터 지원 한도 | Wisecoco 14" + LG 4K 동시 사용 가능 여부 |
|---|---|---|
| **노트북 덮개 열림 (Open)** | **외장 1대** (최대 6K@60Hz) | ❌ **불가** (LG 4K가 유일한 외장 파이프 점유 → DisplayLink 또는 외부 SBC 프레임버퍼 브릿지 필수!) |
| **노트북 덮개 닫힘 (Clamshell)** | **외장 2대** (6K@60Hz + 5K@60Hz) | ✅ **가능** (단, Thunderbolt 독 단일 케이블 다중 출력 제한 주의 — macOS는 DP MST 미지원. 독이 독립 2-stream TB4 터널을 못 넘기면 Mac의 두 번째 USB-C 포트에 직접 연결 필요) |

> **이 제약이 설계에 미치는 영향:**  
> 사용자가 **클램쉘 모드**로 LG 4K + Wisecoco 14"를 쓸 경우 네이티브 USB-C DP Alt Mode(Tier 1/2)가 가능하지만, **MacBook Air 화면을 연 채로(3화면 구성)** 쓰거나 단일 TB 독 뒤에 붙이려 하면 **Apple M3 디스플레이 파이프 물리 한계**에 부딪힙니다. 따라서 사용자가 언급한 **"최악의 경우 맥의 모니터 말고 프레임버퍼 장치 + 전용 서비스 데몬"** 아키텍처(Tier 3)는 단순 보험이 아니라 M3 MacBook Air 환경에서 실질적으로 매우 가치 있는 대안입니다.

---

## 4. 실기기 도착 시 최초 진단 체크리스트 (Phase 0)

실제 Wisecoco 14"를 USB-C로 연결한 직후 아래 명령으로 하드웨어 프로파일을 확정합니다.

```bash
# 1. 디스플레이 인식 여부, 해상도, EDID, 벤더/모델 ID 확인
system_profiler SPDisplaysDataType
ioreg -lw0 | grep -iE "IODisplayEDID|DisplayProductID|DisplayVendorID|AppleATCDPAltModePort"

# 2. USB 터치 컨트롤러 VID/PID 및 HID Usage Page 확인 (Page 13 = 0x0D Digitizer)
hidutil list
ioreg -p IOUSB -l -w 0 | grep -E "USB Product Name|USB Vendor Name|idVendor|idProduct|bcdDevice"

# 3. USB 링크 에러(전력 부족 / 케이블 불량) 확인
log show --last 5m --predicate 'process == "kernel" AND eventMessage CONTAINS "transaction error"'
```
