# Wisecoco Shortcut Pad (`examples/rust_shortcut_pad`)

Wisecoco 14"를 **Tier 2 (`exclusive_fb`) 전용 터치 단축키 패드**로 사용하는 Rust 예제입니다.  
화면의 버튼을 눌러도 **주 모니터의 마우스 커서와 윈도우 포커스를 전혀 빼앗지 않고**, 현재 커서가 놓인 입력창/앱(예: Claude Code, Codex, Gemini CLI, 터미널, 에디터 등)에 키 입력과 명령어를 즉시 전달합니다.

---

## 동작 원리

1. `wisecoco-bard --seize`가 Wisecoco 화면을 `nonactivatingPanel` + `ignoresMouseEvents` + `PointerGuard`로 격리합니다.
2. 터치 좌표는 마우스 커서를 움직이지 않고 Unix Domain Socket(`subscribe_touch`)으로 이 클라이언트에 직접 전달됩니다.
3. 버튼 탭이 완료(같은 버튼에서 `began` → `ended`, 120ms 디바운스)되면 `CoreGraphics`의 `CGEventPost(kCGHIDEventTap, ...)`로 키 이벤트를 전송합니다.
4. 주 모니터의 활성 앱/입력창이 포커스를 유지하고 있으므로 키 입력이 그대로 전달됩니다.

---

## 기본 제공 버튼

| 버튼 | 종류 | 전달 동작 | 비고 |
|---|---|---|---|
| `FN` | 단일 모디파이어 | `kVK_Function (0x3F)` + `kCGEventFlagMaskSecondaryFn` | 기본 `--fn-mode=flags` (`flags` / `key` / `double` 선택 가능) |
| `ESC` | 단일 키 | `kVK_Escape (0x35)` | 모디파이어 플래그 초기화 후 전송 |
| `SHIFT+TAB` | 조합 키 | `Shift FlagsChanged` → `Tab Down/Up (0x30)` → `Shift FlagsChanged(0)` | CLI/TUI 모드 전환 등에 안정적 |
| `/NEW` | 텍스트 + 엔터 | UTF-16 `"/new"` → `kVK_Return (0x24)` | 한글 입력기(IME) 상태에서도 영문 그대로 입력 |
| `/USAGE` | 텍스트 + 엔터 | UTF-16 `"/usage"` → `kVK_Return (0x24)` | 한글 입력기(IME) 상태에서도 영문 그대로 입력 |

---

## 사전 준비 (TCC 권한)

이 예제는 `wisecoco-bard` 데몬을 수정하지 않고 클라이언트 프로세스에서 직접 `CGEventPost`를 호출합니다.

1. 터미널(또는 실행할 앱)에 **시스템 설정 → 개인정보 보호 및 보안 → 손쉬운 사용(Accessibility)** 권한을 허용하세요.
2. 권한이 없으면 화면 우측 상단 배지가 `AX:DENIED`로 표시됩니다. 실행 중 권한을 허용하면 1초 안에 자동으로 `AX:OK`로 바뀝니다.
3. 권한 팝업을 바로 띄우고 싶다면 `--prompt-ax` 옵션을 추가하세요.

> **향후 확장 참고:** 여러 클라이언트에 개별적으로 손쉬운 사용 권한을 주지 않고 `wisecoco-bard` 단일 데몬만 권한을 갖도록 하려면, 추후 IPC 프로토콜에 `send_key` / `send_text` 메시지를 추가해 데몬으로 위임하는 구조를 권장합니다.

---

## 실행 방법

### 1) 데몬 실행 (터미널 1)
```bash
./macos/.build/debug/wisecoco-bard --seize
```

### 2) 드라이런 테스트 (키 입력 없이 터치·이벤트 시퀀스만 확인)
```bash
cargo run --manifest-path examples/rust_shortcut_pad/Cargo.toml --release -- --dry-run
```
버튼을 누르면 터미널에 실제로 전송될 `EventStep` 시퀀스가 출력됩니다.

### 3) 실전 실행 (터미널 2)
```bash
cargo run --manifest-path examples/rust_shortcut_pad/Cargo.toml --release
```
실행 후 주 모니터의 AI 에이전트 입력창이나 테스트용 텍스트 에디터에 커서를 두고, Wisecoco 화면의 버튼을 눌러 테스트하세요.

---

## CLI 옵션

| 옵션 | 기본값 | 설명 |
|---|---|---|
| `--scale <0.25..=1.0>` | `1.0` | `3840×1100` 기준 프레임버퍼 스케일 (`1.0` = `3840×1100` 네이티브, `0.5` = `1920×550`) |
| `--socket <path>` | `~/Library/Application Support/WisecocoBar/run/bard.sock` | `wisecoco-bard` Unix 소켓 경로 |
| `--config <buttons.json>` | 내장 5버튼 | 커스텀 버튼 정의 JSON 파일 경로 |
| `--fn-mode <flags\|key\|double>` | `flags` | `Fn` 키 전송 방식 (아래 주의사항 참고) |
| `--text-mode <unicode\|keycode>` | `unicode` | 텍스트 입력 방식 (`unicode`: 한글 IME 무관, `keycode`: US ANSI 가상키) |
| `--key-delay-ms <ms>` | `12` | 문자열 입력 시 문자 간 대기 시간(ms) |
| `--fps <n>` | `60` | 터치 리플/플래시 애니메이션 최대 주사율 (유휴 시 이벤트 기반으로 저전력 대기) |
| `--duration <sec>` | `0` | 지정 초 후 자동 종료 (`0` = Ctrl+C까지 실행) |
| `--prompt-ax` | off | 시작 시 macOS 손쉬운 사용 권한 요청 팝업 표시 |
| `--dry-run` | off | 실제 `CGEventPost` 없이 예정된 이벤트 시퀀스만 출력 |

---

## 테스트 시 알아두면 좋은 macOS 주의사항

### 1) `Fn` (Globe) 키 동작 차이
macOS에서 `Fn` 키는 일반 문자키와 달리 **모디파이어(`kCGEventFlagsChanged`)**로 동작하며, 앱마다 인식 방식이 다릅니다.

- `--fn-mode=flags` *(기본)*: `kCGEventFlagsChanged(0x3F, kCGEventFlagMaskSecondaryFn)` → 40ms → `kCGEventFlagsChanged(0x3F, 0)`. 글로벌 단축키 감지기·음성 입력 앱(Push-to-Talk 등) 테스트에 적합합니다.
- `--fn-mode=key`: `KeyDown(0x3F, SecondaryFn)` → 40ms → `KeyUp(0x3F, 0)`. 일반 키 이벤트를 기다리는 앱 테스트용입니다.
- `--fn-mode=double`: `FlagsChanged` 펄스를 2회 연속 전송합니다. macOS 받아쓰기(Fn 두 번) 같은 더블탭 트리거 테스트용입니다.

> 참고: 하드웨어 키보드 드라이버(HID) 수준에서만 감지되는 일부 macOS 시스템 예약 Globe 단축키나, 단독 `Fn`을 전달받지 않는 터미널 TUI는 `CGEvent` 방식에 반응하지 않을 수 있습니다.

### 2) 한글 입력기(IME)와 `/new`, `/usage`
- 기본값 `--text-mode=unicode`는 `CGEventKeyboardSetUnicodeString`으로 UTF-16 문자를 직접 주입하므로 **주 모니터 입력창이 한글(두벌식) 상태여도 `/ㅜㄷㅈ`로 깨지지 않고 `/new`가 그대로 입력**됩니다.
- 엔터는 `"\n"` 문자열이 아닌 **하드웨어 `kVK_Return (0x24)` 키 이벤트**로 전송하므로, Claude Code / Codex / Gemini CLI 등 대부분의 TUI에서 줄바꿈이 아니라 제출(Submit)로 정상 인식됩니다.
- 특정 앱이 Unicode 이벤트를 무시할 경우 `--text-mode=keycode`로 전환해 테스트할 수 있습니다.

### 3) `Shift+Tab` 조합키
단순히 `Tab` 이벤트에 플래그만 싣는 대신, `Shift FlagsChanged(press)` → `Tab KeyDown/KeyUp(Shift)` → `Shift FlagsChanged(release)` 순서로 전송하여 GUI 앱과 터미널 TUI 양쪽에서 안정적으로 동작합니다.

---

## 커스텀 버튼 설정 (`--config`)

[buttons.example.json](buttons.example.json)을 복사해 원하는 단축키나 슬래시 명령어를 추가·수정할 수 있습니다.

```bash
cp examples/rust_shortcut_pad/buttons.example.json /tmp/my_buttons.json
cargo run --manifest-path examples/rust_shortcut_pad/Cargo.toml --release -- --config /tmp/my_buttons.json
```

지원 `action` 스키마:
- 단일/조합키: `{ "kind": "key", "modifiers": ["shift", "cmd"], "key": "k" }`
  - 지원 `modifiers`: `shift`, `ctrl`, `option` (`alt`), `cmd`, `fn`
  - 지원 `key`: `a`-`z`, `0`-`9`, `esc`, `tab`, `enter`/`return`, `space`, `backspace`, `forwarddelete`, `fn`, `left`/`right`/`up`/`down`, `f1`-`f12`, 주요 기호키
- 문자열 + 선택적 엔터: `{ "kind": "text", "value": "/help", "enter": true }`

---

## 단위 테스트

```bash
cargo test --manifest-path examples/rust_shortcut_pad/Cargo.toml
```
`Fn` 모드별 이벤트 시퀀스, `ESC`/`Shift+Tab`, `/new`+Enter Unicode/Keycode 계획, 버튼 레이아웃 비중복, JSON 설정 파싱, 멀티터치 탭/디바운스/슬라이드 취소 상태 머신을 하드웨어 없이 검증합니다.
