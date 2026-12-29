<img src="packaging/macos/app-icon.svg" alt="WisecocoBar" width="96" height="96" />

# WisecocoBar

**Wisecoco 14" 바 형 터치 모니터 (`3840×1100 @ 60Hz`, USB-C)**를 Apple Silicon macOS에서 **멀티터치와 전용 대시보드**까지 완벽하게 활용하기 위한 macOS 메뉴바 앱입니다.

![WisecocoBar 대시보드 프리뷰](docs/dashboard_preview.png)

*기본 대시보드 화면 — 시계·날씨, Mac 리소스, AI 에이전트 사용량, 투명 배경 Gaksi 캐릭터, 4×5 원터치 매크로 패드 ([앱별 매크로 탭 프리뷰 보기](docs/dashboard_preview_tabs.png)).*

---

## 이 앱이 하는 역할

macOS에 Wisecoco 14" 터치 모니터를 연결하면 화면은 출력되지만 멀티터치 제스처가 제대로 동작하지 않고, 보조 모니터로 마우스 커서가 자주 빠져나가거나 터치할 때마다 메인 작업 창의 포커스가 빼앗깁니다.

**WisecocoBar**는 메뉴바에서 두 가지 모드를 자유롭게 전환해 이 문제를 해결합니다.

### 1. 대시보드 모드 (Tier 2 · 기본값)
메인 모니터의 **마우스 커서와 창 포커스를 전혀 방해하지 않는** 전용 60 FPS 터치 대시보드입니다.
- **시계 & 날씨 / 미세먼지**: [Open-Meteo](https://open-meteo.com/) 기반으로 API 키 없이 동작 (기본 지역: 경기도 광주시, YAML로 지역 변경 가능)
- **실시간 Mac 리소스**: CPU · RAM · GPU · Disk · Network 상태 모니터링
- **AI 코딩 에이전트 사용량**: `agy usage` (Antigravity) · `grok usage` (GrokBuild) 사용량 자동 표시
- **투명 배경 Gaksi 캐릭터**: [Gaksi](https://github.com/suapapa/gaksi) 라이브 아바타가 명화 배경 위에 실시간 렌더링
- **원터치 매크로 패드 (`4×5` × 4탭)**: 현재 작업 중인 터미널/에디터의 포커스를 유지한 채 `/new`, `/agents`, `do it!`, `ESC`, `Shift+Tab` 같은 명령을 한 번의 터치로 전송 (`공통` / `Hermes` / `Antigravity` / `GrokBuild` 탭 제공)

### 2. OS 확장 모니터 모드 (Tier 1)
일반 macOS 확장 모니터로 쓰면서 Wisecoco 터치스크린의 **10점 멀티터치 제스처**(탭 · 더블탭 · 우클릭 · 드래그 · 두 손가락 스크롤 · 핀치 · 스와이프)를 사용할 수 있습니다.

---

## 지원 환경

- **Mac**: Apple Silicon (`arm64`)
- **macOS**: macOS 14 Sonoma 이상
- **모니터**: Wisecoco 14" 바 형 터치 모니터 (`3840×1100 @ 60Hz`, USB-C — Thunderbolt 독 및 클램쉘 모드 포함)
- **권장 폰트 (선택)**: 대시보드 고정폭 텍스트용 [`D2Coding`](https://github.com/naver/d2codingfont) 폰트
  ```sh
  brew install --cask font-d2coding
  ```

---

## 설치 방법

### Homebrew (권장)

Homebrew 6+에서는 서드파티 탭의 Cask 설치 시 탭 신뢰가 필요합니다. 아래 한 줄 명령으로 바로 설치할 수 있습니다.

```sh
brew install --cask suapapa/tools/wisecoco-bar
```

`/Applications/WisecocoBar.app`이 설치되고 `wisecoco-ctl` CLI가 Homebrew `bin` 경로에 함께 링크됩니다.

최신 버전으로 업데이트:

```sh
brew upgrade --cask suapapa/tools/wisecoco-bar
```

### 직접 다운로드 (DMG)

[GitHub Releases](https://github.com/suapapa/wisecoco14/releases/latest)에서 최신 `WisecocoBar-<version>-arm64.dmg`를 받아 `WisecocoBar.app`을 `Applications` 폴더로 드래그하세요. (Apple 공증 및 Developer ID 서명 완료)

---

## 처음 실행 및 macOS 권한 설정

1. `/Applications/WisecocoBar.app`을 실행하면 상단 메뉴바에 WisecocoBar 아이콘이 나타납니다.
2. 터치 입력 수신과 매크로 키 전송을 위해 macOS 권한 2개가 필요합니다. 메뉴바 아이콘 → **macOS 권한 설정 열기**에서 바로 이동할 수 있습니다.
   - **입력 모니터링 (Input Monitoring)**: Wisecoco 터치스크린 입력 수신
   - **손쉬운 사용 (Accessibility)**: 매크로 버튼 키 입력 전송 및 마우스 커서 격리
3. 두 권한에서 `WisecocoBar`를 허용한 뒤, 메뉴바에서 **전체 재시작 (데몬 + 대시보드)**를 클릭하면 바로 동작합니다.

---

## 사용 방법

### 메뉴바 메뉴

| 메뉴 항목 | 설명 |
|---|---|
| **대시보드 모드 (Tier 2)** | 포커스 무간섭 전용 터치 대시보드 표시 (기본 모드) |
| **OS 확장 모니터 모드 (Tier 1)** | 일반 macOS 확장 모니터 + 멀티터치 제스처 모드로 전환 |
| **대시보드 재시작 (`Cmd+R`)** | 대시보드 프로세스만 빠르게 재시작 |
| **전체 재시작 (데몬 + 대시보드)** | 권한 변경이나 모니터 재연결 후 전체 재시작 |
| **설정 열기... (`Cmd+,`)** | GPUI 기반 설정 창(`wisecoco-settings`) 열기 — 변경 즉시 저장 및 대시보드 반영 |
| **설정 파일 직접 열기 (YAML)** | `~/.config/wisecoco14/dashboard.yaml` 직접 편집 (없으면 기본 파일 자동 생성) |
| **로그 폴더 열기** | `~/Library/Logs/WisecocoBar/` 로그 확인 |
| **로그인 시 자동 실행** | Mac 부팅 및 로그인 시 WisecocoBar 자동 실행 (`SMAppService` · 시스템 설정 > 로그인 항목 연동) |

### 대시보드 커스터마이징 (설정 UI / `dashboard.yaml`)

메뉴바의 **설정 열기... (`Cmd+,`)**를 누르면 GPUI 기반 네이티브 설정 창(`wisecoco-settings`)이 열립니다. 변경 사항은 `~/.config/wisecoco14/dashboard.yaml`에 자동 저장되며 **1초 내에 대시보드 화면에 반영(핫리로드)**됩니다. 기존처럼 YAML을 직접 편집하려면 **설정 파일 직접 열기 (YAML)**를 선택하세요.

- **배경 명화 교체** (`background.current`)
- **Gaksi 캐릭터 교체** (`gaksi.current`)
- **패널 / 버튼 투명도 조절** (`display.panel_opacity`, `display.button_opacity`)
- **날씨 지역 변경** (`weather.display_name`, `latitude`, `longitude`)
- **매크로 탭 및 버튼 편집** (`macros.tabs`)

자세한 설정 방법과 날씨 지역 좌표 찾는 법, `agy` / `grok` 사용량 연동 규격은 **[대시보드 설정 가이드 (`docs/DASHBOARD_CONFIG.md`)](docs/DASHBOARD_CONFIG.md)**를 참고하세요.

### 커서 임시 우회 팁

대시보드 모드에서는 메인 마우스 커서가 Wisecoco 화면으로 넘어가지 않도록 자동 보호됩니다. 일시적으로 커서를 Wisecoco 화면 쪽으로 보내야 할 때는 **`Option` 키를 누른 채** 커서를 이동하세요.

### CLI 빠른 제어 (`wisecoco-ctl`)

터미널이나 단축어/스크립트에서도 상태를 확인하거나 모드를 전환할 수 있습니다.

```sh
wisecoco-ctl status      # 현재 모드 및 연결 상태 확인
wisecoco-ctl mode os     # OS 확장 모니터 모드로 전환
wisecoco-ctl pause       # 터치 입력 일시정지
wisecoco-ctl resume      # 터치 입력 재개
```

---

## 추가 리소스

Wisecoco 14" 모니터를 책상 위에 세팅하고 꾸미는 데 바로 활용할 수 있는 리소스를 저장소에 함께 제공합니다.

- **3D 프린팅 데스크 스탠드 ([`3dmodels/stand/`](3dmodels/stand/))**
  - [`wisecoco_14_vesa75_stand-v3.scad`](3dmodels/stand/wisecoco_14_vesa75_stand-v3.scad): Wisecoco 14" (`354×124×13mm`, VESA `75×75`) 전용 **15° 틸트 · 퀵디태치 도브테일 스탠드** (서포트프리 3D 프린팅 설계)
  - [`wisecoco_14.scad`](3dmodels/stand/wisecoco_14.scad): 모니터 본체 치수 및 조립 확인용 OpenSCAD 목업
- **고해상도 명화 배경 컬렉션 ([`assets/bg/`](assets/bg/))**
  - `3840×1100` 이상 퍼블릭 도메인 / CC0 명화 38장 및 작품 메타데이터([`artworks.yaml`](assets/bg/artworks.yaml), 14개 작품)가 앱에 기본 번들되어 있습니다. `dashboard.yaml`의 `background.current`에서 바로 바꿔 쓸 수 있습니다.
- **기본 Gaksi 캐릭터 ([`assets/gaksi/`](assets/gaksi/))**
  - `sull.gaksi`, `ka.gaksi`, `jang.gaksi` 3종이 기본 포함되어 있습니다. [Gaksi](https://github.com/suapapa/gaksi)의 `gaksi-character` 스킬로 직접 만든 `.gaksi` 캐릭터도 불러올 수 있습니다.

---

## 개발자 · 기여자 안내

소스 빌드, 아키텍처, 하드웨어/HID 조사 결과, 예제 클라이언트, 코드사이닝·패키징 및 릴리즈 절차는 **[`AGENTS.md`](AGENTS.md)**와 하위 문서를 참고하세요.
