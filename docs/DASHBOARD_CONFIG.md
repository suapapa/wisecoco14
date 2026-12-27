# Wisecoco 14" Dashboard 설정 가이드 (`dashboard.yaml`)

Wisecoco 14" (`3840×1100`) 전용 대시보드의 YAML 설정 구조, **날씨 지역 조회 및 설정 방법(기본 지역: 경기도 광주시)**, 그리고 **`agy usage` / `grok usage` 파싱 규격**을 정리한 문서입니다.

- **메인 프리뷰:** [dashboard_preview.png](dashboard_preview.png) (`공통` 탭 + 시계/경기도 광주시 날씨/시스템/Usage/각시)
- **앱별 매크로 탭 프리뷰:** [dashboard_preview_tabs.png](dashboard_preview_tabs.png) (`Hermes` / `Antigravity` / `GrokBuild`, 각 `4×5 = 20`버튼)

---

## 1. 설정 파일 경로

대시보드 상태 및 사용자 설정은 단일 YAML 파일로 관리합니다.

- 기본 경로: `~/.config/wisecoco14/dashboard.yaml`
- 실행 시 별도 경로 지정: `--config /path/to/dashboard.yaml`
- 메뉴바의 **설정 열기... (`Cmd+,`)**를 선택하면 GPUI 기반 설정 UI(`wisecoco-settings`)가 열리며, 수정 사항은 `dashboard.yaml`에 원자적으로 자동 저장됩니다. YAML 파일을 직접 편집하려면 **설정 파일 직접 열기 (YAML)**를 사용하세요.
- 대시보드에서 활성 매크로 탭을 터치로 변경하면 해당 상태가 `dashboard.yaml`에 자동 반영됩니다.
- 배경(`background.current`), 각시 캐릭터(`gaksi.current`), 패널/버튼 투명도(`display.panel_opacity`, `display.button_opacity`), 날씨 지역, AI 사용량 명령어, 매크로 버튼은 설정 UI 또는 `dashboard.yaml`에서 수정할 수 있으며, 저장 후 **1초 내 자동 반영(핫리로드)** 됩니다.

---

## 2. 날씨 지역 조회 및 설정 방법 (기본값: 경기도 광주시)

대시보드 날씨 위젯은 **별도 API 키 발급 없이 무료로 동작하는 [Open-Meteo](https://open-meteo.com/)**를 기본 데이터 소스로 사용합니다.

- 기온 · 날씨 · 시간별/일별 예보: `https://api.open-meteo.com/v1/forecast`
- 미세먼지(PM10 / PM2.5 / AQI): `https://air-quality-api.open-meteo.com/v1/air-quality`
- 두 API 모두 **동일한 위도(`latitude`) · 경도(`longitude`)**를 사용하므로 별도 관측소 코드나 인증키를 찾을 필요가 없습니다.

### 2.1 기본 설정 (`경기도 광주시`)

`dashboard.yaml`의 `weather` 섹션 기본값은 **경기도 광주시**입니다.

```yaml
weather:
  provider: open-meteo
  display_name: "경기도 광주시"   # 대시보드 화면에 그대로 표시되는 지역명
  latitude: 37.4100              # 위도 (북위 +)
  longitude: 127.2572            # 경도 (동경 +)
  timezone: "Asia/Seoul"         # IANA 타임존 (한국은 Asia/Seoul 고정)
  geocoding_id: 1841810          # (선택) Open-Meteo Geocoding ID 참고용
  poll_interval_sec: 600         # 갱신 주기 (초, 기본 10분)
  air_quality: true              # 미세먼지(PM10/PM2.5) 함께 조회
```

---

### 2.2 원하는 지역(위도·경도)을 찾는 3가지 방법

#### 방법 1: Open-Meteo Geocoding API로 터미널에서 바로 검색 (권장)

API 키 없이 `curl` + `python3` 한 줄로 원하는 도시의 정확한 좌표와 `admin1`(시·도)을 확인할 수 있습니다.

```bash
# 예: "광주시" 검색
curl -sG "https://geocoding-api.open-meteo.com/v1/search" \
  --data-urlencode "name=광주시" \
  --data-urlencode "count=10" \
  --data-urlencode "language=ko" \
  --data-urlencode "format=json" \
| python3 -c '
import sys, json
for r in json.load(sys.stdin).get("results", []):
    if r.get("country_code") == "KR":
        print("id={} | {} {} | lat={}, lon={} | tz={}".format(
            r.get("id"), r.get("admin1", ""), r.get("name", ""),
            r.get("latitude"), r.get("longitude"), r.get("timezone", "")
        ))
'
```

출력 예시:
```text
id=1841810 | 경기도 광주시 | lat=37.41, lon=127.25722 | tz=Asia/Seoul
```

> **검색 시 꼭 알아둘 주의사항 (실측 확인됨)**
> 1. **`"경기도 광주시"`처럼 도+시를 합쳐 검색하면 결과가 비어 있습니다(`[]`).**  
>    반드시 시/군/구 이름만(`광주시`, `성남시`, `수원시`) 또는 영문 도시명(`Seoul`, `Seongnam`, `Suwon`, `Busan`, `Incheon`, `Jeju`)으로 검색하세요.
> 2. **동명이인 지역을 반드시 `admin1`(시·도)으로 구분하세요.**
>    - `name=Gwangju` 검색 시 1순위로 **`광주광역시` (`id=1841811`, `35.15472, 126.91556`)**가 나오고, 2순위로 **`경기도 광주시` (`id=1841810`, `37.41, 127.25722`)**가 반환됩니다.
>    - `name=부산` 검색 시 충청북도 소지명(`id=1838525`)이 먼저 반환될 수 있으므로, 영문(`Busan`)으로 검색한 뒤 `admin1: 부산광역시`인지 확인하세요.
>    - `name=Yongin`처럼 중소 지명 충돌이 많은 지역이나 특정 동·읍·면(예: 오포/신현동, 초월읍, 분당구 등)은 아래 **방법 3(지도 앱 좌표 복사)**가 가장 정확합니다.

브라우저에서 직접 JSON을 확인하고 싶다면 주소창에 아래 형식으로 열면 됩니다.
- `https://geocoding-api.open-meteo.com/v1/search?name=광주시&count=10&language=ko&format=json`

---

#### 방법 2: Open-Meteo 공식 웹 문서 검색창 사용

1. 브라우저에서 **[https://open-meteo.com/en/docs](https://open-meteo.com/en/docs)** 에 접속합니다.
2. 상단 **Location and Time** 섹션의 **`Search Locations`** 버튼을 클릭합니다.
3. 도시명(예: `광주시`, `Seongnam`, `Seoul`)을 입력하고 목록에서 **`경기도` / `South Korea`**가 맞는지 확인해 선택합니다.
4. 자동으로 채워진 **`Latitude`**, **`Longitude`**, **`Timezone`** 값을 복사해 `dashboard.yaml`의 `weather:` 항목에 붙여 넣습니다.

---

#### 방법 3: 지도 앱에서 우리 동네 정밀 좌표 직접 복사 (읍·면·동 단위 추천)

Open-Meteo는 격자 기반 기상 모델이므로 어떤 위도·경도든 그대로 입력할 수 있습니다. 특정 동네(예: 경기도 광주시 경안동, 오포/신현동, 초월읍, 곤지암읍 등)의 좌표를 쓰려면 지도 앱이 가장 간편합니다.

- **Google Maps (`maps.google.com`):** 원하는 위치 **우클릭** → 맨 위에 표시되는 `37.4292, 127.2551` 클릭 시 자동 복사 (앞이 `latitude`, 뒤가 `longitude`).
- **카카오맵 / 네이버 지도:** 원하는 지점 선택 후 공유 URL 또는 개발자 도구/장소 정보에서 위도(`37.xxxx`) · 경도(`127.xxxx`) 확인.
- 복사한 좌표를 `dashboard.yaml`에 입력하고 `display_name`에 화면에 띄울 이름을 자유롭게 적으면 됩니다.

```yaml
weather:
  provider: open-meteo
  display_name: "경기도 광주시"   # 원하면 "경기 광주 · 경안동" 등으로 변경 가능
  latitude: 37.4292
  longitude: 127.2551
  timezone: "Asia/Seoul"
```

---

### 2.3 검증된 한국 주요 지역 좌표 프리셋

아래 표의 값은 Open-Meteo Geocoding API (`country_code=KR`)로 직접 검증한 좌표입니다.

| 지역 (`display_name`) | Open-Meteo `id` | `admin1` | `latitude` | `longitude` | `timezone` |
|---|---:|---|---:|---:|---|
| **경기도 광주시 (기본값)** | `1841810` | 경기도 | `37.41000` | `127.25722` | `Asia/Seoul` |
| 서울특별시 | `1835848` | 서울특별시 | `37.56600` | `126.97840` | `Asia/Seoul` |
| 경기도 성남시 | `1897000` | 경기도 | `37.43861` | `127.13778` | `Asia/Seoul` |
| 경기도 수원시 | `1835553` | 경기도 | `37.27818` | `127.03164` | `Asia/Seoul` |
| 인천광역시 | `1843564` | 인천광역시 | `37.45646` | `126.70515` | `Asia/Seoul` |
| 부산광역시 | `1838524` | 부산광역시 | `35.10168` | `129.03004` | `Asia/Seoul` |
| 제주시 | `1846266` | 제주특별자치도 | `33.50972` | `126.52194` | `Asia/Seoul` |

> **참고 (동명이인 주의):** `광주광역시`는 `id=1841811` (`35.15472, 126.91556`)이며, 기본값인 **경기도 광주시**(`id=1841810`, `37.41000, 127.25722`)와 다릅니다.

---

## 3. AI Usage 파싱 규격 (`agy usage`, `grok usage`)

좌측 두 번째 열의 `ANTIGRAVITY` / `GROKBUILD` 사용량 카드는 별도 비공식 API나 크롤링 없이 로컬에 설치된 공식 CLI 명령 **`agy usage`** 와 **`grok usage`** 의 출력을 직접 파싱해 표시합니다.

- 두 CLI 모두 **`--json` 플래그를 공식 지원**하므로, 기본 파서는 `--json` 구조화 출력을 우선 파싱하고, `--json` 미지원 버전/오류 시 일반 텍스트 출력을 폴백 파싱하도록 설계합니다.
- 백그라운드(`LaunchAgent`) 실행 시 `PATH`가 제한될 수 있으므로 `dashboard.yaml`에서 절대 경로(`command`)를 지정할 수 있습니다.

---

### 3.1 Antigravity (`agy usage`) 파싱

#### 실측 출력 (`agy usage` — 탭 구분 TSV)
```text
Gemini Models	Weekly Limit Remaining	84%	2026-12-28T10:56:04Z
Gemini Models	Five Hour Limit Remaining	75%	2026-12-26T09:25:02Z
Claude and GPT models	Weekly Limit Remaining	100%	
Claude and GPT models	Five Hour Limit Remaining	100%	
```
- 4개 컬럼(`\t` 구분): `<model_group>\t<limit_label>\t<remaining_percent>\t<reset_time_utc_or_empty>`

#### 실측 출력 (`agy usage --json` — 우선 파싱 대상)
```json
{
  "status": "SUCCESS",
  "command": {
    "name": "usage",
    "data": {
      "groups": [
        {
          "name": "Gemini Models",
          "buckets": [
            {
              "id": "gemini-weekly",
              "name": "Weekly Limit Remaining",
              "window": "weekly",
              "remaining_fraction": 0.84258,
              "reset_time": "2026-12-28T10:56:04Z"
            },
            {
              "id": "gemini-5h",
              "name": "Five Hour Limit Remaining",
              "window": "5h",
              "remaining_fraction": 0.74984,
              "reset_time": "2026-12-26T09:25:02Z"
            }
          ]
        },
        {
          "name": "Claude and GPT models",
          "buckets": [
            { "id": "3p-weekly", "window": "weekly", "remaining_fraction": 1 },
            { "id": "3p-5h", "window": "5h", "remaining_fraction": 1 }
          ]
        }
      ]
    }
  }
}
```

#### UI 매핑 규칙
- **의미:** `agy usage` 수치는 **잔여량(`Remaining %`)** 기준입니다 (`round(remaining_fraction * 100)`).
- **그룹별 표시:** `Gemini Models` (`5h Limit`, `Weekly`) / `Claude / GPT` (`5h Limit`, `Weekly`).
- **리셋 시각:** `reset_time` (UTC RFC3339)과 현재 시각 차이로 `rst 01:14` / `rst 2d 02h`를 계산해 표시하며, `reset_time`이 비어 있고 `100%`이면 `full`로 표시합니다.

---

### 3.2 GrokBuild (`grok usage`) 파싱

#### 실측 출력 (`grok usage` — 텍스트 폴백)
```text
Plan: Pro
Monthly limit: 51%
Next reset: January 2, 00:03
```

#### 실측 출력 (`grok usage --json` — 우선 파싱 대상)
```json
{
  "status": "ok",
  "plan": "Pro",
  "period": "monthly",
  "usedPercent": 51.0957264957265,
  "resetsAt": "2027-01-01T15:03:59Z",
  "payAsYouGo": {
    "mode": "disabled"
  },
  "partialFailure": null
}
```

#### UI 매핑 규칙
- **의미 주의:** `grok usage`의 `Monthly limit` / `usedPercent`는 **사용량(`Used %`)** 기준입니다. (`agy usage`의 잔여량과 반대!)
- 대시보드에는 혼동을 없애기 위해 **`51% used · 49% left`** 형태로 사용량과 잔여량(`100 - usedPercent`)을 함께 표기합니다.
- **플랜 배지:** `plan` 필드 (`Pro` → `PRO`).
- **다음 리셋:** `resetsAt` (UTC RFC3339)을 로컬 타임존(`Asia/Seoul`)으로 변환해 `01/02 00:03` 및 남은 기간(`6d 07h 남음`)으로 표시합니다.
- **Pay-as-you-go:** `payAsYouGo.mode` (`disabled` → `OFF`, `enabled` → `ON`) 및 `period` (`Monthly`).

---

## 4. 전체 `dashboard.yaml` 예시

```yaml
version: 1

display:
  width: 3840
  height: 1100
  font_family: "D2Coding"
  show_top_ribbon: false          # 상단 리본 비활성화 (풀스크린 4열 레이아웃)
  panel_opacity: 0.53             # 정보 패널 불투명도 (0.0 투명 ~ 1.0 불투명)
  button_opacity: 0.48            # 매크로 버튼 불투명도 (0.0 투명 ~ 1.0 불투명)

background:
  directory: "/Users/suapapa/ws_suapapa/wisecoco14/assets/bg"
  metadata: "/Users/suapapa/ws_suapapa/wisecoco14/assets/bg/artworks.yaml"
  current: "wang-ximeng-thousand-li-03.jpg"

gaksi:
  directory: "/Users/suapapa/ws_suapapa/wisecoco14/assets/gaksi"
  current: "sull.gaksi"
  transparent_background: true

weather:
  provider: "open-meteo"
  display_name: "경기도 광주시"
  latitude: 37.41000
  longitude: 127.25722
  timezone: "Asia/Seoul"
  geocoding_id: 1841810
  poll_interval_sec: 600
  air_quality: true

usage:
  poll_interval_sec: 60
  timeout_sec: 10
  antigravity:
    enabled: true
    command: ["/Users/suapapa/.local/bin/agy", "usage", "--json"]
    fallback_command: ["/Users/suapapa/.local/bin/agy", "usage"]
  grokbuild:
    enabled: true
    command: ["/Applications/cmux.app/Contents/Resources/bin/grok", "usage", "--json"]
    fallback_command: ["/Applications/cmux.app/Contents/Resources/bin/grok", "usage"]

macros:
  active_tab: "common"
  grid:
    columns: 4
    rows: 5
    show_badge_row: false         # 각 버튼 상단 뱃지 줄 비표시
  tabs:
    - id: "common"
      label: "공통"
      accent: "#4CC2FF"
      buttons:
        - { label: "/new",      subtitle: "새 세션 시작",     accent: "#4CC2FF", featured: true, action: { kind: "text", value: "/new",      enter: true } }
        - { label: "/agents",   subtitle: "에이전트 관리",    accent: "#A48BFF", featured: true, action: { kind: "text", value: "/agents",   enter: true } }
        - { label: "do it!",    subtitle: "즉시 실행 승인",   accent: "#3DD68C", featured: true, action: { kind: "text", value: "do it!",    enter: true } }
        - { label: "/clear",    subtitle: "대화 내용 비우기", accent: "#F26D7D",                 action: { kind: "text", value: "/clear",    enter: true } }
        - { label: "/model",    subtitle: "모델 전환",        accent: "#4CC2FF",                 action: { kind: "text", value: "/model",    enter: true } }
        - { label: "/compact",  subtitle: "컨텍스트 압축",    accent: "#38D4C8",                 action: { kind: "text", value: "/compact",  enter: true } }
        - { label: "/usage",    subtitle: "사용량 조회",      accent: "#A48BFF",                 action: { kind: "text", value: "/usage",    enter: true } }
        - { label: "/plan",     subtitle: "플랜 모드",        accent: "#F2B84B",                 action: { kind: "text", value: "/plan",     enter: true } }
        - { label: "/resume",   subtitle: "세션 이어하기",    accent: "#38D4C8",                 action: { kind: "text", value: "/resume",   enter: true } }
        - { label: "/skills",   subtitle: "스킬 목록",        accent: "#F2B84B",                 action: { kind: "text", value: "/skills",   enter: true } }
        - { label: "/diff",     subtitle: "변경 내역 확인",   accent: "#4CC2FF",                 action: { kind: "text", value: "/diff",     enter: true } }
        - { label: "/review",   subtitle: "코드 리뷰 요청",   accent: "#A48BFF",                 action: { kind: "text", value: "/review",   enter: true } }
        - { label: "continue",  subtitle: "이어서 진행",      accent: "#3DD68C",                 action: { kind: "text", value: "continue",  enter: true } }
        - { label: "yes",       subtitle: "실행 확인 응답",   accent: "#3DD68C",                 action: { kind: "text", value: "yes",       enter: true } }
        - { label: "fix it",    subtitle: "오류 즉시 수정",   accent: "#38D4C8",                 action: { kind: "text", value: "fix it",    enter: true } }
        - { label: "run tests", subtitle: "테스트 실행",      accent: "#F2B84B",                 action: { kind: "text", value: "run tests", enter: true } }
        - { label: "ESC",       subtitle: "작업 중단 / 취소", accent: "#F26D7D",                 action: { kind: "key",  key: "esc" } }
        - { label: "SHIFT+TAB", subtitle: "모드 / 권한 순환", accent: "#F2B84B",                 action: { kind: "key",  modifiers: ["shift"], key: "tab" } }
        - { label: "CTRL+C",    subtitle: "강제 종료 / 취소", accent: "#F26D7D",                 action: { kind: "key",  modifiers: ["ctrl"],  key: "c" } }
        - { label: "FN",        subtitle: "받아쓰기 / 글로벌",accent: "#4CC2FF",                 action: { kind: "key",  key: "fn" } }

    - id: "hermes"
      label: "Hermes"
      accent: "#38D4C8"
      buttons:
        - { label: "/new",         subtitle: "새 세션 시작",     accent: "#4CC2FF", featured: true, action: { kind: "text", value: "/new",         enter: true } }
        - { label: "/compress",    subtitle: "컨텍스트 압축",    accent: "#38D4C8", featured: true, action: { kind: "text", value: "/compress",    enter: true } }
        - { label: "/memory",      subtitle: "장기 메모리 조회", accent: "#4CC2FF",                 action: { kind: "text", value: "/memory",      enter: true } }
        - { label: "/cron",        subtitle: "스케줄 작업 관리", accent: "#F2B84B",                 action: { kind: "text", value: "/cron",        enter: true } }
        - { label: "/branch",      subtitle: "세션 분기 생성",   accent: "#A48BFF",                 action: { kind: "text", value: "/branch",      enter: true } }
        - { label: "/retry",       subtitle: "마지막 턴 재시도", accent: "#38D4C8",                 action: { kind: "text", value: "/retry",       enter: true } }
        - { label: "/undo",        subtitle: "직전 턴 되돌리기", accent: "#F26D7D",                 action: { kind: "text", value: "/undo",        enter: true } }
        - { label: "/rollback",    subtitle: "체크포인트 복원",  accent: "#F26D7D",                 action: { kind: "text", value: "/rollback",    enter: true } }
        - { label: "/tools",       subtitle: "도구 / MCP 목록",  accent: "#38D4C8",                 action: { kind: "text", value: "/tools",       enter: true } }
        - { label: "/skills",      subtitle: "설치 스킬 목록",   accent: "#F2B84B",                 action: { kind: "text", value: "/skills",      enter: true } }
        - { label: "/personality", subtitle: "페르소나 전환",    accent: "#A48BFF",                 action: { kind: "text", value: "/personality", enter: true } }
        - { label: "/model",       subtitle: "모델 전환",        accent: "#4CC2FF",                 action: { kind: "text", value: "/model",       enter: true } }
        - { label: "/insights",    subtitle: "사용 · 비용 분석", accent: "#A48BFF",                 action: { kind: "text", value: "/insights",    enter: true } }
        - { label: "/status",      subtitle: "세션 · 시스템 상태", accent: "#38D4C8",               action: { kind: "text", value: "/status",      enter: true } }
        - { label: "/save",        subtitle: "현재 세션 저장",   accent: "#3DD68C",                 action: { kind: "text", value: "/save",        enter: true } }
        - { label: "/resume",      subtitle: "이전 세션 복구",   accent: "#4CC2FF",                 action: { kind: "text", value: "/resume",      enter: true } }
        - { label: "/config",      subtitle: "에이전트 설정",    accent: "#F2B84B",                 action: { kind: "text", value: "/config",      enter: true } }
        - { label: "/help",        subtitle: "명령어 도움말",    accent: "#4CC2FF",                 action: { kind: "text", value: "/help",        enter: true } }
        - { label: "/reset",       subtitle: "컨텍스트 초기화",  accent: "#F26D7D",                 action: { kind: "text", value: "/reset",       enter: true } }
        - { label: "/clear",       subtitle: "대화 내용 비우기", accent: "#F26D7D",                 action: { kind: "text", value: "/clear",       enter: true } }

    - id: "antigravity"
      label: "Antigravity"
      accent: "#F2B84B"
      buttons:
        - { label: "/new",         subtitle: "새 대화 시작",     accent: "#4CC2FF", featured: true, action: { kind: "text", value: "/new",         enter: true } }
        - { label: "/agents",      subtitle: "에이전트 매니저",  accent: "#A48BFF", featured: true, action: { kind: "text", value: "/agents",      enter: true } }
        - { label: "/plan",        subtitle: "구현 플랜 작성",   accent: "#F2B84B",                 action: { kind: "text", value: "/plan",        enter: true } }
        - { label: "/diff",        subtitle: "변경 Diff 뷰어",   accent: "#4CC2FF",                 action: { kind: "text", value: "/diff",        enter: true } }
        - { label: "/think",       subtitle: "추론 강도 전환",   accent: "#A48BFF",                 action: { kind: "text", value: "/think",       enter: true } }
        - { label: "/fast",        subtitle: "빠른 응답 모드",   accent: "#3DD68C",                 action: { kind: "text", value: "/fast",        enter: true } }
        - { label: "/rewind",      subtitle: "체크포인트 되감기", accent: "#F26D7D",                action: { kind: "text", value: "/rewind",      enter: true } }
        - { label: "/review",      subtitle: "코드 · 결과 리뷰", accent: "#A48BFF",                 action: { kind: "text", value: "/review",      enter: true } }
        - { label: "/model",       subtitle: "모델 선택",        accent: "#4CC2FF",                 action: { kind: "text", value: "/model",       enter: true } }
        - { label: "/compact",     subtitle: "컨텍스트 압축",    accent: "#38D4C8",                 action: { kind: "text", value: "/compact",     enter: true } }
        - { label: "/usage",       subtitle: "계정 쿼터 조회",   accent: "#A48BFF",                 action: { kind: "text", value: "/usage",       enter: true } }
        - { label: "/resume",      subtitle: "세션 이어하기",    accent: "#38D4C8",                 action: { kind: "text", value: "/resume",      enter: true } }
        - { label: "/mcp",         subtitle: "MCP 서버 관리",    accent: "#38D4C8",                 action: { kind: "text", value: "/mcp",         enter: true } }
        - { label: "/memory",      subtitle: "메모리 · 규칙 관리", accent: "#4CC2FF",               action: { kind: "text", value: "/memory",      enter: true } }
        - { label: "/skills",      subtitle: "스킬 목록 확인",   accent: "#F2B84B",                 action: { kind: "text", value: "/skills",      enter: true } }
        - { label: "/permissions", subtitle: "도구 실행 권한",   accent: "#F2B84B",                 action: { kind: "text", value: "/permissions", enter: true } }
        - { label: "/config",      subtitle: "CLI 환경 설정",    accent: "#F2B84B",                 action: { kind: "text", value: "/config",      enter: true } }
        - { label: "/doctor",      subtitle: "환경 · 인증 진단", accent: "#3DD68C",                 action: { kind: "text", value: "/doctor",      enter: true } }
        - { label: "/init",        subtitle: "프로젝트 초기화",  accent: "#38D4C8",                 action: { kind: "text", value: "/init",        enter: true } }
        - { label: "/help",        subtitle: "명령어 도움말",    accent: "#4CC2FF",                 action: { kind: "text", value: "/help",        enter: true } }

    - id: "grokbuild"
      label: "GrokBuild"
      accent: "#A48BFF"
      buttons:
        - { label: "/new",          subtitle: "새 세션 시작",     accent: "#4CC2FF", featured: true, action: { kind: "text", value: "/new",          enter: true } }
        - { label: "/plan",         subtitle: "플랜 모드 진입",   accent: "#F2B84B", featured: true, action: { kind: "text", value: "/plan",         enter: true } }
        - { label: "/view-plan",    subtitle: "활성 플랜 보기",   accent: "#F2B84B",                 action: { kind: "text", value: "/view-plan",    enter: true } }
        - { label: "/diff",         subtitle: "대기 변경 Diff",   accent: "#4CC2FF",                 action: { kind: "text", value: "/diff",         enter: true } }
        - { label: "/context",      subtitle: "컨텍스트 분석",    accent: "#4CC2FF",                 action: { kind: "text", value: "/context",      enter: true } }
        - { label: "/compact",      subtitle: "대화 기록 압축",   accent: "#38D4C8",                 action: { kind: "text", value: "/compact",      enter: true } }
        - { label: "/review",       subtitle: "자동 코드 리뷰",   accent: "#A48BFF",                 action: { kind: "text", value: "/review",       enter: true } }
        - { label: "/undo",         subtitle: "직전 수정 되돌리기", accent: "#F26D7D",               action: { kind: "text", value: "/undo",         enter: true } }
        - { label: "/model",        subtitle: "활성 모델 전환",   accent: "#4CC2FF",                 action: { kind: "text", value: "/model",        enter: true } }
        - { label: "/session-info", subtitle: "세션 · 모델 정보", accent: "#38D4C8",                 action: { kind: "text", value: "/session-info", enter: true } }
        - { label: "/usage",        subtitle: "플랜 사용량 조회", accent: "#A48BFF",                 action: { kind: "text", value: "/usage",        enter: true } }
        - { label: "/cost",         subtitle: "토큰 · 비용 조회", accent: "#A48BFF",                 action: { kind: "text", value: "/cost",         enter: true } }
        - { label: "/agents",       subtitle: "에이전트 설정",    accent: "#A48BFF",                 action: { kind: "text", value: "/agents",       enter: true } }
        - { label: "/skills",       subtitle: "설치 스킬 목록",   accent: "#F2B84B",                 action: { kind: "text", value: "/skills",       enter: true } }
        - { label: "/mcp",          subtitle: "MCP 도구 관리",    accent: "#38D4C8",                 action: { kind: "text", value: "/mcp",          enter: true } }
        - { label: "/memory",       subtitle: "교차 세션 메모리", accent: "#4CC2FF",                 action: { kind: "text", value: "/memory",       enter: true } }
        - { label: "/fork",         subtitle: "세션 분기 생성",   accent: "#38D4C8",                 action: { kind: "text", value: "/fork",         enter: true } }
        - { label: "/permissions",  subtitle: "실행 권한 관리",   accent: "#F2B84B",                 action: { kind: "text", value: "/permissions",  enter: true } }
        - { label: "/config",       subtitle: "config.toml 설정", accent: "#F2B84B",                 action: { kind: "text", value: "/config",       enter: true } }
        - { label: "/init",         subtitle: "AGENTS.md 초기화", accent: "#3DD68C",                 action: { kind: "text", value: "/init",         enter: true } }
```
