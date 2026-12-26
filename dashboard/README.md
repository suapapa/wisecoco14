# Wisecoco Dashboard (`dashboard/`)

**Wisecoco 14" (`3840×1100 @ 60Hz`) Tier 2 (`exclusive_fb`) 전용 네이티브 Rust 대시보드**입니다.  
메인 모니터의 마우스 커서와 포커스를 전혀 방해하지 않으면서 실시간 시스템 리소스, 시계/날씨(기본: 경기도 광주시), `agy usage` / `grok usage` 사용량, 투명 배경 Gaksi 캐릭터, `4×5`(20개) × 4탭 에이전트 매크로 단축 버튼을 `D2Coding` 폰트와 프리블러(pre-blurred) 프로스티드 글래스 UI로 렌더링합니다.

- 설정 · 날씨 지역 조회 · Usage 파싱 가이드: [docs/DASHBOARD_CONFIG.md](../docs/DASHBOARD_CONFIG.md)
- 메인 프리뷰: [docs/dashboard_preview.png](../docs/dashboard_preview.png)
- 앱별 탭 프리뷰: [docs/dashboard_preview_tabs.png](../docs/dashboard_preview_tabs.png)

---

## 주요 특징

- **고성능 60 FPS 설계**:
  - 배경 이미지 변경 시 1회 4× 다운스케일 3-pass 박스 블러 캐시 생성(프레임당 블러 연산 `0`).
  - 정적 UI 카드(시계/날씨/시스템/Usage/매크로 패드)는 `ui_layer`에 Dirty 상태일 때만 재렌더링.
  - 중앙 Gaksi 캐릭터(`wgpu` `gaksi-render`, `BackgroundMode::Transparent`)만 매 프레임 렌더링해 `bg_clean` 위에 premultiplied alpha-over 합성.
  - POSIX SHM 더블버퍼 + 변경된 `DirtyRect`만 `wisecoco-bard`로 전송.
- **논블로킹 백그라운드 워커**: `sysinfo` (1 Hz), Open-Meteo 날씨/미세먼지 (600s), `agy`/`grok` usage 파싱 (60s), `CGEventPost` 키 매크로 주입을 각각 독립 스레드로 분리.
- **YAML 설정 자동 저장 & 핫리로드**: 기본 경로 `~/.config/wisecoco14/dashboard.yaml` (없으면 `dashboard.default.yaml`로 자동 생성). 배경(`background.current`), Gaksi 캐릭터(`gaksi.current`), 패널/버튼 투명도(`display.panel_opacity`, `display.button_opacity`)는 화면 스위처 버튼 없이 YAML 파일 수정만으로 1초 내 핫리로드되며, 활성 매크로 탭은 터치 변경 시 원자적으로 저장됩니다.

---

## 빌드 · 테스트 · 실행

```bash
# 단위 테스트 & lint
cargo test --manifest-path dashboard/Cargo.toml
cargo clippy --manifest-path dashboard/Cargo.toml --all-targets -- -D warnings

# 릴리즈 빌드
cargo build --manifest-path dashboard/Cargo.toml --release

# 터미널 1: Tier 2 데몬 실행
./macos/.build/debug/wisecoco-bard --seize

# 터미널 2: Rust 대시보드 실행
./dashboard/target/release/wisecoco-dashboard --prompt-ax
```

### 유용한 CLI 옵션

| 옵션 | 설명 |
|---|---|
| `--config <path>` | YAML 설정 파일 경로 (기본: `~/.config/wisecoco14/dashboard.yaml`) |
| `--scale <0.25..=1.0>` | `3840×1100` 대비 렌더 스케일 (기본 `1.0`) |
| `--fps <n>` | 목표 FPS (기본 `60`) |
| `--fn-mode <flags\|key\|double>` | `FN` 키 전송 모드 (기본 `flags`) |
| `--text-mode <unicode\|keycode>` | 매크로 텍스트 전송 모드 (기본 `unicode`, 한글 IME 무관) |
| `--dry-run` | 실제 `CGEventPost` 없이 로그만 출력 |
| `--render-png <path>` | 하드웨어 데몬 없이 1프레임 오프라인 PNG 저장 |
| `--bench-frames <n>` | 오프라인 FPS / 프레임 타임 벤치마크 |
| `--bg <filename>` / `--tab <id>` | 시작 시 배경 / 활성 탭 임시 오버라이드 |
