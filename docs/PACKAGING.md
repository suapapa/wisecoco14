# 빌드 · 서명 · 패키징 · Homebrew 배포 (`PACKAGING.md`)

`WisecocoBar.app` (`dev.homin.wisecoco-bar`) 단일 번들 패키징, 코드사이닝, Apple 공증, GitHub Actions 자동 릴리즈 및 `suapapa/homebrew-tools` Cask 배포 가이드입니다.

---

## 번들 구조 (`WisecocoBar.app`)

메뉴바 슈퍼바이저 앱(`WisecocoBar`) 하나 안에 데몬, CLI, Rust 대시보드와 기본 에셋을 모두 포함합니다. macOS TCC 권한(손쉬운 사용 / 입력 모니터링)도 `WisecocoBar.app` 1개만 허용하면 하위 프로세스에 상속됩니다.

```text
WisecocoBar.app/
└── Contents/
    ├── Info.plist                      # packaging/macos/Info.plist.in (LSUIElement=true, min macOS 14.0)
    ├── PkgInfo
    ├── MacOS/
    │   ├── WisecocoBar                 # Swift AppKit 메뉴바 슈퍼바이저 (flock 단일 실행 + 크래시 백오프)
    │   ├── wisecoco-bard               # Tier 1/2 HID + Metal 프레임버퍼 데몬
    │   ├── wisecoco-ctl                # 진단/제어 CLI (Homebrew binary 링크 대상)
    │   └── wisecoco-dashboard          # Rust 네이티브 60 FPS 대시보드
    └── Resources/
        ├── AppIcon.icns
        ├── dashboard.default.yaml
        └── assets/
            ├── bg/                     # 3840×1100+ PD/CC0 명화 + artworks.yaml
            └── gaksi/                  # sull.gaksi, ka.gaksi, jang.gaksi
```

---

## `Makefile` 타깃

`VERSION`은 기본값으로 `dashboard/Cargo.toml`의 `version = "..."`에서 읽습니다.

| 타깃 | 동작 |
|---|---|
| `make build` | Swift (`macos/`) 및 Rust (`dashboard/`) 릴리즈 바이너리 빌드 |
| `make test` | Swift (`swift test`) + Rust (`cargo test`) 단위 테스트 |
| `make check` | `cargo clippy --all-targets -- -D warnings` + `swift test` |
| `make icon` | `packaging/macos/app-icon.svg` → `app-icon.png` → `AppIcon.icns` 재생성 (`scripts/generate-icon.sh`) |
| `make bundle` | `dist/WisecocoBar.app` 조립 및 `plutil -lint` 검증 |
| `make sign` / `make app` | 안쪽 바이너리(`wisecoco-bard`, `wisecoco-ctl`, `wisecoco-dashboard`)부터 바깥 `WisecocoBar.app`까지 inside-out 서명(`--options runtime --timestamp`) + `codesign --verify --deep --strict` |
| `make dmg` / `make zip` | 서명된 `dist/WisecocoBar-<version>-<arch>.dmg` 또는 `.zip` 생성 |
| `make package` | `app` + `dmg` 전체 빌드 (기본 타깃) |
| `make notarize` | `xcrun notarytool submit --wait` → `xcrun stapler staple` (`.app` & `.dmg`) → `spctl -a -vvv -t exec` |
| `make release` | `package` + `notarize` |
| `make signing-info` | 키체인 서명 인증서 및 `~/Documents/apple-cert/` 키 파일 확인 |
| `make import-cert` | `~/Documents/apple-cert/DeveloperID.p12`를 로그인 키체인으로 가져오기 |
| `make install` / `make run` | `/Applications/WisecocoBar.app` 설치(`ditto`) / 실행 |
| `make clean` / `make clean-all` | `dist/` 삭제 / `dist/` + `.build/` + `target/` 전체 삭제 |

`RESOLVE_SIGN_IDENTITY`는 `SIGN_IDENTITY` 환경변수를 우선 사용하고, 미지정 시 키체인에서 `Developer ID Application:` → `Apple Development:` → `WisecocoBar Local Dev` → ad-hoc(`-`) 순으로 자동 선택합니다.

---

## GitHub Actions 릴리즈 & Homebrew Tap 연동

태그 푸시(`v*`) 또는 수동 `workflow_dispatch`로 [`.github/workflows/release.yml`](../.github/workflows/release.yml)이 실행됩니다.

1. `suapapa/wisecoco14`와 형제 공개 저장소 `suapapa/gaksi`를 나란히 체크아웃 (`wisecoco14/`, `gaksi/`)
2. `macos-15` (`arm64`)에서 `make check && make test` 실행
3. `MACOS_SIGN_P12` 인증서 임포트 후 `make release VERSION="${VERSION}"`으로 빌드·서명·DMG·Apple 공증·스테이플링
4. GitHub Release 생성/갱신 (`gh release create` / `gh release upload --clobber`) 및 `WisecocoBar-<version>-arm64.dmg` 업로드
5. [`scripts/update-homebrew-cask.sh`](../scripts/update-homebrew-cask.sh)로 [`suapapa/homebrew-tools`](https://github.com/suapapa/homebrew-tools)의 `Casks/wisecoco-bar.rb` 자동 업데이트

### 필수 GitHub Actions 시크릿 (`suapapa/wisecoco14`)

- `MACOS_SIGN_P12` (`DeveloperID.p12` base64)
- `MACOS_SIGN_P12_PASSWORD`
- `MACOS_NOTARY_KEY` (App Store Connect `.p8` 키 본문)
- `MACOS_NOTARY_KEY_ID`
- `MACOS_NOTARY_ISSUER_ID`
- `HOMEBREW_TAP_GITHUB_TOKEN` (`suapapa/homebrew-tools`에 `contents: write` 권한이 있는 PAT)

### 로컬 수동 릴리즈 / Tap 업데이트 (CI 러너 장애 시 폴백)

```sh
# 1) 로컬 빌드·서명·공증·스테이플링 (~/Documents/apple-cert 기준)
make notarize VERSION=0.1.0

# 2) GitHub Release 업로드
gh release create v0.1.0 dist/WisecocoBar-0.1.0-arm64.dmg \
  --title "WisecocoBar 0.1.0" --generate-notes -R suapapa/wisecoco14

# 3) 형제 클론(../homebrew-tools)에 Cask 반영 및 푸시 (NO_PUSH=1로 드라이런 가능)
LOCAL_TAP_DIR=../homebrew-tools ./scripts/update-homebrew-cask.sh 0.1.0 dist/WisecocoBar-0.1.0-arm64.dmg
```
