# Lunetile

**A modern Windows runtime for classic tile-based RPGs.** · [English summary](#english-summary)

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
![Platform: Windows x86](https://img.shields.io/badge/Platform-Windows%20x86-0078D4)
![Status: Experimental](https://img.shields.io/badge/Status-Experimental-orange)

**Lunetile**(루네타일)은 RPG Maker XP·VX Ace로 만든 게임을 최신 Windows에서 새 엔진으로 실행하는 독립 프로젝트입니다. 게임의 `Game.exe`와 데이터는 그대로 쓰고, 원본 RGSS DLL 대신 Ruby 4·C++17·Direct3D 11 기반의 `Lunetile.dll`(VX Ace는 `LunetileVXA.dll`)을 사용합니다.

> **실험 단계입니다.** 기본 스크립트를 쓰는 게임을 기준으로 검증했으며 모든 게임과 플러그인의 호환성을 보장하지 않습니다. 변환은 항상 원본과 분리된 복사본을 만듭니다.

## 내 게임 바꾸기

[릴리스 페이지](https://github.com/deran2016/lunetile/releases)에서 **`Lunetile-Tools.exe`**를 받습니다(alpha.19부터). 설치할 것은 없습니다.

1. RPG Maker XP 게임 폴더를 창에 끌어다 놓습니다. VX Ace 게임은 alpha.20부터 됩니다.
2. 신호등을 확인하고 **[바꾸기]**를 누릅니다. 원래 게임은 그대로 두고 옆에 새 폴더를 만듭니다.
3. **[게임 해 보기]**로 실행하거나 **[친구에게 보낼 파일 만들기]**로 ZIP을 만듭니다.

빨간불이 켜지거나 명령줄을 쓰고 싶다면 [Lunetile 도구 안내](docs/TOOLS.md)를 참고하세요. 아직 코드 서명이 없어 [Windows의 PC 보호 창](docs/TOOLS.md#그림-화면-도구)이 뜰 수 있습니다.

## 바로 실행해 보기

릴리스의 `lunetile-template-xp-windows-x86.zip` 또는 `lunetile-template-vxa-windows-x86.zip`을 새 폴더에 풀고 `Game.exe`를 실행합니다. 해당 엔진의 RTP가 설치되어 있어야 합니다. [템플릿 안내](docs/TEMPLATES.md)

## 주요 기능

- 기존 `Game.exe`의 XP 필수 RGSS 함수 5개·VX Ace 필수 함수 6개와 Ruby 스크립트 실행
- RGSS 값 형식, RPG 데이터 클래스, Marshal 데이터와 XP RGSSAD v1·VX Ace RGSS3A v3 읽기
- Bitmap, Sprite, Window, Tilemap, 글꼴, 화면 전환 및 Direct3D 11 렌더링
- 1280×720 와이드 맵·기본 UI, 창 크기 조절·최대화·Alt+Enter 전체 화면
- 120Hz 로직과 독립된 40/60/120FPS 출력, 게임 내 화면 설정과 개인 설정 저장
- 키보드·XInput 입력, WAV/Ogg/MP3/WMA/MIDI 오디오
- UTF-8·CP949·CP932 프로젝트 데이터 처리와 기존 세이브 가져오기
- 원본 보존을 전제로 한 프로젝트 변환, ABI 검사 및 회귀 검증 도구
- 새 기본 프로젝트의 키보드·패드 재설정/진동, 별도 자동 저장, 정상 백업 3개와 복구 메뉴: [조작·저장 안내](docs/CONTROLS_SAVES.md)
- DLL에 내장된 비동기 REST/JSON·TCP/TLS 클라이언트: [통신 API](docs/NETWORKING.md)
- 요청한 때만 생성하는 WebView2 패널과 마우스·한글 입력: [브라우저](docs/BROWSER.md) · [UIInput](docs/UI_INPUT.md)
- Windows Rust 서버·파일 DB·XP 온라인 클라이언트: [별도 예제](example/README.md)

## 한계

- Windows 11 x64에서 검증했습니다. DLL은 32비트(x86)이며 64비트 실행기용이 아닙니다.
- 사용자 스크립트와 이벤트 안의 Ruby 코드는 확인하고 선택하면 그대로 옮기며, 동작은 게임마다 직접 확인해야 합니다. 와이드 화면·120Hz는 기본 스크립트에만 맞춰지므로 사용자 스크립트의 화면 위치와 시간은 어긋날 수 있습니다. 수정된 기본 스크립트가 있는 게임은 변환하지 않습니다.
- 원본 XP DLL의 전체 66개 함수, 편집기 기능, 구형 Ruby 네이티브 확장은 지원하지 않습니다. RGSS2(VX)는 대상이 아닙니다.
- 새 저장은 원본 엔진에서 읽을 수 없습니다. 원본 게임과 저장은 그대로 남습니다.
- 그래픽 장치 복구는 흉내 낸 장치 손실로 확인했으며, 실제 드라이버 재시작으로는 확인하지 않았습니다.
- 물리 게임패드와 여러 모니터 간 DPI 변경은 확인하지 않았습니다. 모든 조건에서 원본보다 빠르다고 주장하지 않습니다. [alpha.16 비교 측정](docs/benchmarks/ALPHA16_VS_RGSS.md)

게임이 오류로 멈추면 오류 창에 스크립트 위치와 기록 파일 경로가 나옵니다. [문제 제보](https://github.com/deran2016/lunetile/issues)에는 게임 폴더의 `rgssxp.log`와 `Lunetile.dll`의 SHA-256을 함께 적어 주세요.

## 문서

| 사용 | 개발 |
|---|---|
| [Lunetile 도구](docs/TOOLS.md) · [템플릿](docs/TEMPLATES.md) · [VX Ace](docs/VXA.md) | [빌드와 검사](docs/BUILDING.md) · [검증 실행](docs/VERIFICATION.md) · [검증 기록](docs/VALIDATION.md) |
| [조작·저장](docs/CONTROLS_SAVES.md) · [와이드 화면](docs/WIDESCREEN.md) · [고주기 화면](docs/HIGH_REFRESH.md) | [변경 기록](CHANGELOG.md) · [릴리스 설명](docs/releases) |
| [REST·TCP 통신](docs/NETWORKING.md) · [웹 패널](docs/BROWSER.md) · [UIInput](docs/UI_INPUT.md) | 성능: [표시·문자](docs/CLIENT_PERFORMANCE.md) · [타일](docs/TILE_CLIENT_PERFORMANCE.md) · [제출·합성](docs/SUBMIT_TEXT_PERFORMANCE.md) · [기본 스크립트](docs/STOCK_SCRIPT_PERFORMANCE.md) |
| [온라인 예제](example/README.md) | [외부 구성 요소](docs/RUNTIME_THIRD_PARTY.md) · [분리 전 기록](docs/history) |

## 기여와 라이선스

기여 절차와 코드 규칙은 [AGENTS.md](AGENTS.md), 보안 문제 신고는 [SECURITY.md](SECURITY.md)를 확인하세요. 승인된 `template-xp/`·`template-vxa/` 외의 게임 원본·에셋·세이브와 원본 RGSS DLL은 첨부하거나 커밋하지 마세요.

자체 코드는 [MIT 라이선스](LICENSE)입니다. 외부 구성 요소의 고지는 `licenses/`와 [외부 구성 요소 안내](docs/RUNTIME_THIRD_PARTY.md)에 있습니다. 게임 실행기와 리소스의 사용·배포 권한은 별도이며 엔진의 MIT가 새로 적용되지 않습니다.

Lunetile은 RPG Maker의 공식 제품이 아니며 개발사·권리자와 제휴하거나 승인을 받지 않았습니다. 제품명은 호환 대상을 설명하기 위해 사용합니다. 기존 코드명 `RGSSXP`는 `rgssxp-ruby.exe`, `Saves/RGSSXP` 등에서 호환성을 위해 유지합니다.

## English summary

Lunetile runs games made with RPG Maker XP and VX Ace on current Windows with a new engine (Ruby 4, C++17, Direct3D 11) in place of the original RGSS DLL. It is experimental: it is verified against games that use the stock scripts, and it does not promise compatibility with every game or plugin.

1. Download `Lunetile-Tools.exe` from the [releases page](https://github.com/deran2016/lunetile/releases) (from alpha.19). Nothing needs to be installed. Switch to English at the top right.
2. Drop an RPG Maker XP game folder (or, from alpha.20, a VX Ace one) on the window and press **Convert**. The original folder is not changed; a copy is made next to it.
3. Play the copy, or build a ZIP for your players.

Most documentation is in Korean. When reporting a problem, attach `rgssxp.log` from the game folder and the SHA-256 of `Lunetile.dll`. Lunetile is MIT licensed and is not affiliated with or endorsed by the makers of RPG Maker.
