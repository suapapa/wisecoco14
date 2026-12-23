# 04. 최악의 경우 대안: 프레임버퍼 장치 + 전용 서비스 데몬 아키텍처 조사

> **문제 정의:**  
> macOS의 일반 외장 모니터로 Wisecoco 14"를 사용하기 어렵거나 원치 않는 최악의 상황:
> 1. **Apple M3 MacBook Air의 물리적 디스플레이 수 제한:** 노트북 화면을 연 채로 기존 `LG HDR 4K`를 쓰면 네이티브 외장 디스플레이 파이프가 0개 남음.
> 2. **USB-C DP Alt Mode / EDID 호환 실패:** 특정 독/케이블 조합 또는 macOS 업데이트로 `3840×1100` 비표준 해상도 신호/스케일링이 거부되거나 불안정함.
> 3. **WindowServer 완전 격리 요구:** macOS 데스크톱(커서, Spaces, Mission Control, Dock, 창 복원)이 바 모니터의 존재 자체를 모르게 하고, 순수 **프레임버퍼 + 터치 입출력 장치(Touch Bar / Stream Deck 확장판)**로만 운용하고 싶음.

---

## 1. Apple Silicon macOS에서의 커널 프레임버퍼 한계

| 기술 | macOS (Apple Silicon) 가능 여부 | 설명 |
|---|---|---|
| 레거시 `IOFramebuffer` KEXT | ❌ **불가** | Apple Silicon에서 서드파티 그래픽 KEXT 폐기 및 차단 |
| `DriverKit` 직접 프레임버퍼 노출 | ❌ **공개 API 없음** | DriverKit에는 USB/HID/Audio/Network만 공개, 디스플레이 프레임버퍼 패밀리 미공개 |
| `CGVirtualDisplay` + `ScreenCaptureKit` + `USBDriverKit` | ✅ **가능 (DisplayLink 방식)** | 비공개 CoreGraphics API로 가상 모니터 생성 → ScreenCaptureKit으로 픽셀 캡처 → USB로 전송. 단, macOS WindowServer에 모니터로 등록되며 **Screen Recording 권한**이 필요 |
| **순수 유저스페이스 데몬 → USB/네트워크 → 외부 디스플레이 브릿지** | ✅ **완전 가능 (가장 깨끗한 비모니터 프레임버퍼)** | macOS WindowServer와 100% 무관! 데몬이 메모리 버퍼(`RGBA8888`)를 직접 렌더링해 USB Bulk / USB-NCM Ethernet으로 하드웨어 브릿지에 푸시. **Screen Recording 권한 불필요, M3 외장 모니터 개수 제한 완전 우회!** |

---

## 2. 물리 계층 현실 점검: Wisecoco 14"는 영상 신호(DP/HDMI)를 요구한다

Wisecoco 14" (`R140U01T`)의 입력 인터페이스는 **DP Alt Mode (USB-C)** 및 **Mini-HDMI**뿐입니다.  
따라서 Mac이 DP/HDMI 영상을 직접 쏘지 않는 "순수 프레임버퍼 장치"로 만들려면 아래 3가지 하드웨어 경로 중 하나를 선택해야 합니다.

---

## 3. 비모니터 프레임버퍼 구현 후보 3종 비교

### 후보 A (⭐ 최우선 권장): Linux SBC USB-C Gadget 프레임버퍼 브릿지 (Raspberry Pi 4 / Pi 5 / CM4)

Mac과 Wisecoco 14" 사이에 소형 Linux SBC(권장: **Raspberry Pi 5** 또는 **Pi 4 / CM4**)를 두고, SBC가 Linux **DRM/KMS 프레임버퍼(`/dev/dri/card0`)**와 **멀티터치(`hid-multitouch` `/dev/input/eventX`)**를 전담하는 구조입니다.

```text
[Apple M3 MacBook Air]
  └─ wisecoco-daemon (Swift/Rust)
       ├─ 자체 2D/GPU 렌더러 또는 클라이언트 SHM 프레임버퍼 (3840×1100 BGRA)
       ├─ Dirty-Rect 타일 분할 + LZ4/Zstd/QOI 압축 (또는 H.264/MJPEG 스트림)
       └─ USB-C 케이블 1본 (USB Gadget: NCM Ethernet 또는 Custom USB Bulk)
              │
              ▼
[Linux SBC Bridge: Raspberry Pi 5 / Pi 4]
  ├─ USB-C OTG Gadget (libcomposite: f_ncm + 선택적 f_hid)
  ├─ wisecoco-fb-agent (Rust/C, systemd)
  │    ├─ 수신 타일 디코드 → DRM/KMS Dumb Buffer mmap 블릿 (더블 버퍼링, 60Hz VSync)
  │    └─ /dev/input/eventX (ILITEK 222a:0001 10점 멀티터치) → Mac 데몬으로 실시간 전송
  └─ Micro-HDMI 2.0 (3840×1100 @ 60Hz, CVT-RB 282.89MHz) + USB 데이터 (터치)
              │
              ▼
[Wisecoco 14" Bar Monitor (3840×1100, 10-Point Touch)]
```

#### 대역폭 계산 (USB 2.0 OTG 480Mbps 환경 기준)
- 전체 프레임 비압축: `3840 × 1100 × 4 bytes = 16.9 MB/frame` (60fps 비압축은 `1.01 GB/s`로 USB 2.0 초과)
- **실전 대시보드/UI 프레임버퍼 (Dirty-Rect 타일 + LZ4/Zstd/QOI):**
  - 정적 UI/위젯/텍스트/그래프 화면은 프레임당 변경 면적이 보통 **2% ~ 15%** 수준.
  - UI/텍스트 영역은 LZ4/Zstd 압축률이 **5:1 ~ 20:1**로 매우 높음 → 초당 전송량 **1 ~ 15 MB/s** (`8 ~ 120 Mbps`).
  - USB 2.0 High-Speed 실효 대역폭(`~35~40 MB/s = 280~320 Mbps`) 내에서 30~60fps UI 갱신이 매우 쾌적하게 동작!
  - 전체 화면 동영상/스크롤 시에는 동적으로 1/2 해상도(`1920×550`) 스케일링 또는 하드웨어 JPEG/H.264/HEVC 타일 인코딩으로 자동 폴백 가능.
- **추가 이점 (하이브리드 씬 클라이언트 모드):**
  - 픽셀 프레임버퍼 푸시뿐만 아니라, SBC에서 경량 로컬 렌더러(DRM/Skia 또는 Wayland/WPE WebKit)를 띄우고 Mac 데몬이 JSON/WebSocket 상태만 보내는 모드도 같은 USB-NCM 링크 위에서 바로 확장 가능 (CPU/대역폭 1% 미만).

#### SBC별 적합성 비교
| SBC | `3840×1100 @ 60Hz` HDMI 출력 | USB Gadget 모드 | 평가 |
|---|---|---|---|
| **Raspberry Pi 5** | ✅ 듀얼 4K@60Hz (KMS `video=HDMI-A-1:3840x1100@60` 또는 커스텀 EDID) | ✅ XHCI/dwc2 `libcomposite` 지원 | **최적 (강력한 CPU + 안정적 4K60 KMS)** |
| **Raspberry Pi 4 / CM4** | ✅ 4K@60Hz (단일 포트, `config.txt` `hdmi_timings` 또는 KMS) | ✅ `dwc2` USB-C OTG 지원 | **우수 (가성비, CM4는 초소형 캐리어 가능)** |
| Raspberry Pi Zero 2 W | ⚠️ HDMI 1.4 한계 (1080p60 / 3840×1100@30 또는 `1920×550@60`) | ✅ Micro-USB OTG | 저해상도/30Hz 타협 시에만 가능 |
| Radxa Zero 3W (RK3566) | ⚠️ 비표준 울트라와이드 DT/클럭 튜닝 난이도 높음 | ✅ USB2 OTG | 커널 튜닝 리스크로 비권장 |

---

### 후보 B (실험적/저비용): 저가 USB-to-HDMI 동글 + Mac 유저스페이스 `libusb` 프레임버퍼 드라이버

MacroSilicon **MS9132** (`345f:9132`, USB 3.0) 또는 Fresco Logic **FL2000** (`1d5c:2000`, USB 3.0) 같은 $10~$20 USB-to-HDMI 어댑터를 macOS 드라이버 없이 `libusb`로 직접 제어해 프레임버퍼로 쓰는 방식입니다.

#### 하드웨어 한계 분석 (조사 결과)
| 칩셋 | USB 인터페이스 | 최대 해상도 / 픽셀 클럭 | 내부 프레임버퍼 | `3840×1100 @ 60Hz` 가능 여부 |
|---|---|---|---|---|
| **MacroSilicon MS9132** (`345f:9132`) | USB 3.0 Bulk (UYVY 4:2:2 / 압축) | **최대 `1920×1080 @ 60Hz`** (~148.5 MHz) | 있음 (칩 내부) | ❌ **불가** (하드웨어 PLL/스케일러 상한). Wisecoco가 `1920×550@60Hz` 입력을 수락한다면 1/2 해상도로만 실험 가능 |
| **Fresco Logic FL2000** (`1d5c:2000`) | USB 3.0 Bulk (Raw RGB) | **최대 `1920×1080 @ 60Hz`** (~165 MHz) | ❌ **없음** (실시간 연속 스트리밍 필수) | ❌ **불가** (픽셀 클럭 부족 + 내부 FB 없어 유저스페이스 스케줄링 지터에 극도로 취약) |
| **DisplayLink DL-1xx** (`udl` / `libdlo`) | USB 2.0 | 최대 `1920×1080` / `2048×1152` | 있음 | ❌ **불가** (해상도 한계, 단종 구형) |

- **결론:** `libusb` USB-HDMI 동글 방식은 **네이티브 `3840×1100` 해상도를 물리적으로 출력할 수 없으며**, 비표준 `1920×550` 타이밍의 PLL 락도 불확실하므로 주력 대안이 아닌 **저비용 실험용 폴백(Tier 3B)**으로만 분류합니다.

---

### 후보 C (상용 브릿지 + 소프트웨어 격리): DisplayLink DL-6950 4K 어댑터 + Tier 2 키오스크 데몬

- **하드웨어:** DisplayLink **DL-6950** 기반 4K@60Hz USB-to-HDMI/DP 어댑터 또는 독 + 별도 USB 터치 연결.
- **동작 방식:**
  1. DisplayLink Manager가 Apple Silicon M3의 1-외장-디스플레이 제한(덮개 열림 시)을 우회하여 `CGVirtualDisplay`로 모니터를 노출합니다.
  2. DisplayLink가 `3840×1100`을 EDID로 바로 인식하지 못하면 **BetterDisplay Virtual Screen(`3840×1100`) → DisplayLink 디스플레이 스트리밍**으로 우회 가능합니다.
  3. 그 위에 우리의 **Tier 2 전용 키오스크 데몬 + 포인터 가드 + Seize/독립 HID 터치**를 얹으면 사용자 체감상 "전용 프레임버퍼 장치"처럼 격리됩니다.
- **장단점:**
  - 장점: SBC 리눅스 관리가 필요 없고 기성품 어댑터로 M3 덮개 열림 3화면 구성 즉시 해결.
  - 단점: Synaptics 사유 드라이버 + macOS Screen Recording 권한 상시 필요, HDCP/DRM 재생 제약, DisplayLink의 비표준 `3840×1100` EDID 수락 여부 실기기 검증 필요.

---

## 4. 종합 비교 및 선택 매트릭스

| 기준 | Tier 1: 네이티브 USB-C 모니터 + 터치 드라이버 | Tier 2: 네이티브/DisplayLink + 전용 서페이스 데몬 | Tier 3A: RPi 4/5 USB-C Gadget 프레임버퍼 + 데몬 | Tier 3B: MS9132/FL2000 `libusb` |
|---|---|---|---|---|
| **M3 Air 덮개 열림 + LG 4K 동시 사용** | ❌ 불가 (클램쉘 필요) | ⚠️ DisplayLink DL-6950 결합 시 가능 | ✅ **완전 가능** | ✅ 가능 (저해상도) |
| **네이티브 `3840×1100 @ 60Hz`** | ✅ 가능 | ✅ 가능 | ✅ **완전 가능** | ❌ 불가 (`1920×550` 이하) |
| **10점 멀티터치** | ✅ (`ILITEK 222a:0001`) | ✅ (`ILITEK 222a:0001`) | ✅ (Linux `hid-multitouch`) | ✅ (Mac 직접 USB) |
| **메인 마우스 커서 / 포커스 무간섭** | ⚠️ 포인터 복귀(순간 이동) | ✅ **완전 격리** | ✅ **100% 물리적 격리** | ✅ **100% 물리적 격리** |
| **macOS WindowServer / TCC 의존성** | Input Monitoring + Accessibility | Input Monitoring (+ 선택적 Accessibility) | **TCC 권한 0개!** (USB 네트워크 소켓) | USB 권한만 필요 |
| **추가 하드웨어 비용** | $0 (케이블만) | $0 ~ $70 (DL-6950 선택 시) | ~$60 ~ $90 (RPi 4/5 + 케이블) | ~$15 |
| **구현 복잡도** | 낮음~중간 | 중간 | 중간~높음 (Host + SBC 에이전트) | 높음 (레지스터 리버스 엔지니어링) |
