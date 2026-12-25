# Phase 0 실기기 프로브 결과 (2026-12-25)

> **호스트:** MacBook Air M3 (`Mac15,12`), macOS 27.2.1 (`26B131`), 덮개 열림(내장 `Color LCD` + `Wisecoco` 2화면 구성, LG 4K 미연결)  
> **연결 방식:** USB-C 직결 (`usb-drd0` / `AppleT8122USBXHCI@00000000`)

---

## 1. 핵심 실측 결과 요약

| 항목 | 기존 조사 예상 | **실기기 실측 결과** | 비고 |
|---|---|---|---|
| **디스플레이 출력** | `3840×1100 @ 60Hz` | **`3840×1100 @ 60.00Hz` 정상 출력** | `UI Looks like: 3840 x 1100 @ 60.00Hz`, Rotation Supported |
| **EDID / DisplayHints** | `BOE NV140XTM` (~282.89 MHz) | `ProductName="Wisecoco"`, `ProductID=0x2320 (8992)`, `EDID UUID=26132320-0000-0000-1E21-0104B5000078`, `MaxTotalPixelRate=282890000`, `MaxW=3840`, `MaxH=1200`, `MaxBpc=10` | 2023년 30주차 제조 |
| **내장 USB 허브** | — | `USB 2.0 Hub` (`VID=0x1a40`, `PID=0x0801`, 480Mbps) | 모니터 내부 허브 경유 |
| **터치 컨트롤러** | ILITEK `222a:0001` | **`Istaric` (`VID=0x3632`, `PID=0x0503`, product=`"istaric"`, serial=`"20240527"`, `bcdDevice=0x0100`)** | **리스크 R3 적중!** USB 1.1 Full Speed (12Mbps) |
| **HID Usage** | `0x0D / 0x04` | **`0x0D / 0x04` (Touch Screen)**, `MaxInputReportSize=63` | 인터페이스 1개 (`bInterfaceNumber=0`, EP 2개) |
| **Xcode / Swift** | Swift 6 (CLT) | **Apple Swift 6.4.4** (`/Applications/Xcode.app/Contents/Developer`) | 로컬 코드사이닝 인증서 현재 0개 |

---

## 2. Istaric `3632:0503` HID Report Descriptor 분석 (858 bytes)

실기기에서 추출한 858바이트 디스크립터는 4개의 Top-Level Application Collection을 포함합니다:

1. **Touch Screen (`0x0D / 0x04`, Report ID `0x22` / 34):**
   - **하이브리드 멀티터치:** 1개 리포트에 **최대 5개 Finger Collection (`0x0D / 0x22`)** 포함 (10점 터치 시 2개 리포트로 분할 전송 예상).
   - 각 Finger (10 bytes):
     - Byte 0: bit 0 `TipSwitch(0x42)`, bit 1 `InRange(0x32)`, bit 2 `Confidence(0x47)`, bits 3..7 padding
     - Byte 1: `ContactID(0x51)` (`0..127`)
     - Bytes 2..3: `X(0x01/0x30)` uint16 LE, Logical `0..32767`, Physical `0..1640` (`Unit=0x11`, `UnitExp=-2`)
     - Bytes 4..5: `Y(0x01/0x31)` uint16 LE, Logical `0..32767`, Physical `0..480`
     - Bytes 6..7: `Width(0x0D/0x48)` uint16 LE, Logical `0..32767`
     - Bytes 8..9: `Height(0x0D/0x49)` uint16 LE, Logical `0..32767`
   - Tail (5 bytes):
     - `Contact Count(0x54)` (1 byte, `0..40`) + 4 bytes padding
   - 총 리포트 길이: `1 (ID) + 50 (5×10) + 5 = 56 bytes`
   - **Feature Report ID `0x02`:** `Contact Count Maximum(0x55)` (1B, `0..128`), `Device Identifier(0x53)` (1B, `0..128`)

2. **Device Configuration (`0x0D / 0x0E`, Feature Report ID `0x05`):**
   - `Input Mode / Device Mode(0x52)` (1B, `0..10`) — Windows 멀티터치 표준(`0=Mouse`, `3=Multi-Touch`)
   - `Device Identifier(0x53)` (1B, `0..10`)

3. **Absolute Mouse (`0x01 / 0x02`, Report ID `0x23` / 35):**
   - 주의: 마우스 컬렉션(`Buttons 1..8`, `Wheel`, `X/Y 0..32767`)을 **동시에 선언**하고 있음!
   - 따라서 `Input Mode(0x05) = 3` 초기화 및/또는 Seize/무시 처리로 마우스 에뮬레이션 간섭을 차단해야 함.

4. **Vendor Defined (`0xFF00 / 0x01`, Report ID `0x0E` / 14):**
   - Input 62B / Output 62B (펌웨어/튜닝 채널 추정)

---

## 3. Go/No-Go 판정 및 다음 단계

- **판정: A (Go — Tier 1 → Tier 2 순차 진행)**
  - `3840×1100 @ 60Hz` 네이티브 출력 정상 확인.
  - `TouchCore` 파서는 **Istaric `3632:0503` (Report ID `0x22` + `0x23` + Feature `0x02`/`0x05`)**를 기본 실기기 타깃으로 포함하며, ILITEK `222a:0001` 등 범용 Digitizer도 함께 지원하도록 구현.
  - **실측 추가 (2026-12-25 클램쉘 + `T4D110` TB4 독):**
    - `LG HDR 4K` (`2560×1440` HiDPI `5120×2880 @ 60Hz`, MAIN) + **`Wisecoco` (`3840×1100 @ 60Hz`, `bounds=(2560,0 3840x1100)`) 동시 출력 정상 확인!**
    - `istaric` 위치가 `loc=0x1131000` (`T4D110 → USB2.0 Hub@01100000 → 내장 USB2.0 Hub@01130000 → istaric@01131000`)으로 변경됨.
    - 주의: `Feature 0x02`/`0x05` `GET_REPORT` 응답이 `[04 03 09 04]`(USB LANGID 디스크립터 `0x0409`와 동일)로 반환되는 펌웨어 특성이 관측됨. 따라서 `wisecoco-bard`는 `3632:0503` 감지 시 기본적으로 `GET_REPORT(Feature)`를 생략하며, `--init-mt` 지정 시에만 디스크립터 규격 3바이트 `[0x05, 0x03, 0x00]`을 전송함.
    - **검증 완료 (Phase 2 & 3):** `T4D110` 클램쉘 상태에서 `--no-feature-init` 및 수정된 `--init-mt` 모두 터치 패킷 정상 수신 확인, Phase 3 전용 Metal 프레임버퍼(`3840×1100` 전체 화면, 정방향 멀티터치 리플, `PointerGuard` 커서 격리) 실기기 검증 완료.
