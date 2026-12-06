# Lunetile

**A modern Windows runtime for classic tile-based RPGs.**

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
![Platform: Windows x86](https://img.shields.io/badge/Platform-Windows%20x86-0078D4)
![Status: Experimental](https://img.shields.io/badge/Status-Experimental-orange)

**Lunetile**(루네타일)은 고전 타일 기반 RPG를 위한 독립 런타임 프로젝트입니다. 이름은 달을 뜻하는 *lune*과 *tile*을 합쳤습니다.

[Lunetile 도구](#lunetile-도구-설치-없이-게임-바꾸기) · [다운로드·실행](#게임-프로젝트-다운로드와-자동-릴리스) · [원본 RGSS 대비](#원본-rgss-대비-alpha16) · [프로젝트 변환](#프로젝트-변환과-실행) · [빌드](#빌드) · [문서](#저장소-구조와-문서)

일상 검증은 `python -X utf8 -B scripts/verify_runtime.py NEW_OUTPUT`의 빠른 모드를 사용합니다. 일반 릴리스와 정밀 성능 비교, 결과 재사용 조건은 [검증 실행 안내](docs/VERIFICATION.md)를 참고하세요. 기존 네 인자 상세 검증 명령은 유지합니다.

RPG Maker XP의 기존 32비트 실행기와 RGSS 인터페이스를 대상으로 합니다. Ruby 4.0.7, C++17, Direct3D 11 기반의 **`Lunetile.dll`**을 제공합니다. 배포 템플릿은 **1280×720 와이드 화면·120Hz 로직·기본 60FPS 출력**을 사용하며, 게임 내에서 40/60/120FPS를 선택할 수 있습니다. 이동·대기·타이머의 실제 진행 시간은 유지합니다. 옵션 없는 일반 변환은 기존 640×480·40Hz를 유지합니다.

검증된 기본 XP 스크립트 게임을 대상으로 합니다. 모든 RPG Maker XP 게임이나 사용자 플러그인과의 호환성을 보장하지 않으며, 적용할 때는 제공된 변환기로 **원본과 분리된 프로젝트 복사본**을 만듭니다.

**VX Ace:** 제공된 `template-vxa/`의 126개 기본 스크립트를 위한 별도 **`LunetileVXA.dll`**도 빌드합니다. 일반 변환은 544×416·60Hz를 유지하고, 배포 템플릿은 1280×720·120Hz 로직과 40/60/120FPS 출력을 사용합니다. VX Ace의 데이터·저장·ABI는 XP와 분리합니다. 변환과 배포 명령, 검증 범위는 [VX Ace 안내](docs/VXA.md)를 참고하세요.

> **개발 단계:** 검토된 기본 스크립트 범위의 실험적 런타임입니다. 원본 게임의 백업을 보관하고 별도 복사본에서 사용하세요.

Lunetile은 RPG Maker의 공식 제품이 아니며 해당 제품의 개발사·권리자와 제휴하거나 승인을 받은 프로젝트가 아닙니다. 제품명은 호환 대상을 설명하기 위해 사용합니다. 자체 엔진 파일명은 **`Lunetile.dll`**이며 변환본의 `Game.ini`에서 `Library=Lunetile.dll`로 선택합니다. RGSS 함수 이름, 기존 코드명 `RGSSXP`, `rgssxp-ruby.exe`, `Saves/RGSSXP`는 인터페이스·도구·저장 형식의 호환성을 위해 유지합니다.

## Lunetile 도구: 설치 없이 게임 바꾸기

**`Lunetile-Tools.exe`** 하나로 RPG Maker XP 게임을 Lunetile 게임으로 바꿉니다. Python·Ruby·Visual C++ 런타임을 설치하지 않아도 됩니다. 릴리스 페이지에서 받아 더블클릭하세요.

1. **게임 폴더를 창에 끌어다 놓습니다.** `Game.exe`가 있는 폴더입니다. [폴더 고르기]를 눌러도 되고, 폴더를 exe 아이콘에 끌어다 놓아도 됩니다.
2. **신호등을 확인합니다.** 초록은 바로 바꿀 수 있고, 노랑은 직접 넣은 스크립트가 있어 그대로 옮긴다는 뜻입니다. 빨강은 이유를 쉬운 문장으로 보여 줍니다. [자세히 보기]에는 도와줄 사람이 볼 기술 정보가 있습니다.
3. 글자 방식이 여러 가지로 읽히는 게임이면 **글자가 제대로 보이는 쪽을 누릅니다.**
4. **[바꾸기]를 누릅니다.** 원래 게임은 그대로 두고, 옆에 `게임이름 (Lunetile)` 폴더를 새로 만듭니다.
5. **[게임 해 보기]**로 바로 실행하거나, **[친구에게 보낼 파일 만들기]**로 바탕화면에 ZIP을 만듭니다. 플레이어 PC에 RTP가 필요하면 함께 알려 줍니다.

[고급 설정]에서 와이드 화면(1280×720)과 120Hz를 켤 수 있습니다. 이미 바꾼 게임을 넣으면 실행·ZIP 만들기 화면으로 바로 가고, 스크립트를 `.rb` 파일로 꺼내 고친 뒤 다시 넣을 수 있습니다. 화면 오른쪽 위에서 영어로 바꿀 수 있습니다.

**Windows의 보호 경고:** 아직 코드 서명이 없어 처음 실행할 때 "Windows의 PC 보호" 창이 뜰 수 있습니다. [추가 정보]를 누른 뒤 [실행]을 누르세요. 받은 파일이 맞는지는 `SHA256SUMS.txt`와 `Get-FileHash Lunetile-Tools.exe -Algorithm SHA256` 결과를 비교해 확인할 수 있습니다. 백신이 파일을 막거나 지우면 해시가 맞는지 먼저 확인한 뒤 백신 회사에 오탐으로 신고하세요(Microsoft Defender는 [파일 제출](https://www.microsoft.com/wdsi/filesubmission) 페이지). 도구는 변환에 쓰는 `rgssxp-ruby.exe`와 `Lunetile.dll`을 `%LOCALAPPDATA%\Lunetile\tools`에 꺼내 실행하므로, 일부 백신이 이 동작을 의심할 수 있습니다.

현재 RPG Maker XP 게임만 바꿉니다. VX Ace는 [VX Ace 안내](docs/VXA.md)의 명령줄 변환기를 사용하세요. 도구는 실행할 때 내장한 `Lunetile.dll`과 검사 도우미를 `%LOCALAPPDATA%\Lunetile\tools\`에 풀어 해시를 확인한 뒤 사용합니다.

## 원본 RGSS 대비 alpha.16

비교 대상은 [최신 공개 v0.1.0-alpha.16](https://github.com/deran2016/lunetile/releases/tag/v0.1.0-alpha.16)(2026-10-26)입니다. 이전 Lunetile 버전 간 최적화 수치와 과거 DLL의 원본 비교 수치는 포함하지 않습니다.

### 화면과 갱신 주기

원본 기본 설정과 alpha.16의 변환된 배포 템플릿을 비교합니다. 아래 증가는 **기능·설정 범위**이며 동일 장면의 처리 속도 개선율은 아닙니다.

| 항목 | 원본 RGSS | Lunetile alpha.16 | 변화 |
|---|---|---|---|
| XP 내부 화면 | 640×480 · 307,200픽셀 | 1280×720 · 921,600픽셀 | 표시 면적 **3배 · 200% 증가** |
| VX Ace 내부 화면 | 544×416 · 226,304픽셀 | 1280×720 · 921,600픽셀 | 표시 면적 **4.07배 · 307.2% 증가** |
| XP 출력 설정 | 기본 40FPS | 기본 60FPS · 40/60/120 선택 | 기본 **50%**, 120 설정 **200% 증가** |
| VX Ace 출력 설정 | 기본 60FPS | 기본 60FPS · 40/60/120 선택 | 120 설정 **100% 증가** |

고주기 변환본의 로직 갱신은 XP 40→120Hz(**3배**), VX Ace 60→120Hz(**2배**)입니다. 게임 속도를 높이는 기능은 아닙니다. 실제 출력 FPS는 하드웨어와 부하에 따라 달라지며, Present 제출 횟수와 모니터의 물리 표시 횟수는 구분합니다. 근거: [와이드 화면](docs/WIDESCREEN.md), [고주기 변환](docs/HIGH_REFRESH.md), [VX Ace](docs/VXA.md).

### 동일 조건의 실행 성능

공개 alpha.16 XP DLL을 원본 `RGSS104E.dll`과 **같은 640×480·40Hz**로 직접 비교했습니다(2026-10-27). 자체 40×30 시험 맵에서 각 장면 80프레임 워밍업 후 400프레임씩, 실행 순서를 바꿔 **3쌍** 측정했습니다. 표는 각 실행의 p95를 구한 뒤 3회 중앙값을 비교한 결과입니다. p95는 프레임 간격 표본의 95번째 백분위이며 낮을수록 지연이 작습니다.

| 시험 장면 | 원본 RGSS p95 | alpha.16 p95 | 프레임 간격 감소 |
|---|---:|---:|---:|
| 이벤트 0개 | 26.037ms | 25.235ms | **3.1%** |
| 정지 이벤트 100개 · 병렬 10개 포함 | 26.025ms | 25.238ms | **3.0%** |
| 정지 이벤트 300개 · 병렬 30개 포함 | 26.060ms | 25.236ms | **3.2%** |
| 이동 이벤트 300개 · 병렬 30개 포함 | 29.999ms | 25.249ms | **15.8%** |

이동 300개 장면의 p99는 **32.989→25.381ms(23.1% 감소)**, 37.5ms 초과는 엔진당 1,200표본에서 **6→0회**였습니다. 이는 관측된 지연 감소이며 40FPS 제한을 해제한 처리량이나 입력→표시 지연 측정은 아닙니다.

**CPU 효율이 모든 장면에서 좋아진 것은 아닙니다.** 같은 장면의 프로세스 CPU 평균은 3회 중앙값 기준 6.797→7.305ms/프레임(**7.5% 증가**)였고, 이벤트 0/300개 정지 장면도 증가했습니다. GPU 개선율·RAM 감소·모든 게임의 성능 향상은 주장하지 않습니다. VX Ace 원본 RGSS3와 alpha.16의 직접 성능 비교는 이번 표에 포함하지 않았습니다.

측정 환경은 Windows 11 빌드 26300·Ryzen 7 7700입니다. 게임 창의 전경 유지, 동일 논리 결과, 실제 로드 DLL 해시와 원본 파일 보존을 모두 확인했습니다. 공개 DLL SHA-256은 `d5ba97ab8249be1c9aa4baccdbec74cd60f5c2e4f6c10c6418da0763c4bd0da7`입니다. [측정 조건·3쌍 수치·해시](docs/benchmarks/alpha16-vs-rgss.json)에서 원본 값과 계산을 확인할 수 있습니다. 감소율은 `(원본−alpha.16)÷원본×100`이며 반올림 전 값으로 계산했습니다. 이 표는 DLL 비교이며 배포 템플릿의 추가 스크립트 최적화 효과는 합산하지 않았습니다.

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

저장소의 `template-xp/`에는 배포용으로 제공된 기본 게임 프로젝트가 있습니다. 원본 RGSS DLL과 개인 세이브는 포함하지 않습니다. 다른 게임을 변환하려면 사용 권한이 있는 원본 프로젝트를 별도로 준비해야 합니다. 기존 RGSSFramePacing 보조 DLL 구현과 실행기 시작 패치는 포함하지 않습니다.

## 준비 사항

검증 환경은 Windows 11 x64입니다. 결과물은 **Win32(x86)** DLL이며, 64비트 실행기용이 아닙니다.

| 도구 | 용도 |
|---|---|
| Visual Studio 2022 C++ 빌드 도구 | x86/x64 C++ 구성 요소와 Windows SDK 필요 |
| CMake 3.24 이상 | 네이티브 런타임 구성·빌드 |
| Python 3.12 | 빌드 보조, 프로젝트 변환 및 검사 |
| Rust 1.94.0 (`x86_64-pc-windows-msvc`) | `tools/studio/`의 Lunetile 도구 빌드. `rust-toolchain.toml`로 고정 |
| Ruby 3.1 이상 | Ruby 소스 빌드용 부트스트랩 실행기. 검증에는 MSYS2 Ruby 3.4.10 사용 |
| PowerShell, `tar.exe` | 빌드 스크립트 실행과 소스 압축 해제. 통신 검사의 테스트 인증서 생성에는 PowerShell 7 (`pwsh`) 필요 |

`python`, `cmake.exe`, `tar.exe`를 PATH에서 실행할 수 있어야 합니다. DLL과 `rgssxp-ruby.exe`, Lunetile 도구는 C++ 런타임을 정적으로 링크하므로 실행할 때 Visual C++ 런타임을 설치하지 않아도 됩니다. 최초 빌드에는 고정된 의존 소스를 다운로드할 네트워크 연결이 필요합니다. 부트스트랩 Ruby는 빌드 도구로만 사용하며 게임 실행에 별도로 필요하지 않습니다.

## 게임 프로젝트 다운로드와 자동 릴리스

| 엔진 | 원본 템플릿 | 실행용 ZIP | 진단 ZIP |
| --- | --- | --- | --- |
| XP | `template-xp/` | `lunetile-template-xp-windows-x86.zip` | `lunetile-template-xp-diagnostics.zip` |
| VX Ace | `template-vxa/` | `lunetile-template-vxa-windows-x86.zip` | `lunetile-template-vxa-diagnostics.zip` |

[alpha.18 Release](https://github.com/deran2016/lunetile/releases/tag/v0.1.0-alpha.18)에서 위 표의 엔진에 맞는 게임 ZIP과 `SHA256SUMS.txt`를 받습니다. 새 폴더에 풀고 **`Game.exe`를 실행**하세요. 이미 변환된 프로젝트와 새 DLL이 들어 있으므로 Python·별도 Ruby 설치나 수동 변환이 필요하지 않습니다. 변경 내용은 [alpha.18 설명](docs/releases/v0.1.0-alpha.18.md)(XP 에디터 저장 후 자동 복원), [alpha.17 설명](docs/releases/v0.1.0-alpha.17.md)(사용자 스크립트 호환)과 [alpha.16 설명](docs/releases/v0.1.0-alpha.16.md)(조작·자동 저장)을 참고하세요.

RPG Maker XP 편집기에서 변환본을 저장하면 `Game.ini`가 `Library=RGSS104E.dll`로 바뀝니다. 새 변환기로 변환한 XP 프로젝트는 첫 스크립트(`Game_Temp`) 앞의 진입 코드가 원본 엔진 실행을 감지해 `Library=Lunetile.dll`로 복원하고 같은 인자(`debug`·`btest`)로 `Game.exe`를 한 번 다시 실행합니다. 이전 변환본은 `lunetile-xp-editor-fix.zip`의 `LunetileEditorFix.rb`를 스크립트 편집기 맨 위 새 항목에 붙여 넣으세요.

기존 변환본의 런타임만 갱신하려면 백업 후 `lunetile-xp-speed-fix.zip` 또는 `lunetile-vxa-speed-fix.zip`의 해당 DLL을 교체합니다. **새 조작·자동 저장·복구 기능 전체는 DLL 교체만으로 설치되지 않습니다.** 최신 변환기로 원본을 새 폴더에 변환하고 같은 엔진의 저장을 별도 복사해 확인하세요. [업데이트 안내](docs/CONTROLS_SAVES.md#기존-변환본-업데이트)

브라우저만 시험하려면 [alpha.15 오프라인 예제](docs/releases/v0.1.0-alpha.15.md)를 사용할 수 있습니다. 자체 HTML을 사용해 인터넷·RTP 없이 실행되며, Microsoft Visual C++ x86·WebView2 Evergreen Runtime은 필요합니다. API는 [브라우저 안내](docs/BROWSER.md)를 참고하세요.

**필수 설치:** Windows 11 x64 확인 환경, **XP Standard RTP 또는 VX Ace RTP**. 템플릿의 Graphics·Audio 폴더는 비어 있으며 설치된 RTP를 사용합니다. RTP는 ZIP에 포함하지 않습니다. 영문 Windows의 XP 실행기는 영문 경로에 압축을 푸세요. 기존 ANSI 실행기는 시스템 코드페이지로 표현할 수 없는 경로를 읽지 못합니다.

- 원본 `template-xp/`는 보존하고 별도 복사본만 변환합니다.
- 개인 세이브·로그·원본 RGSS DLL은 배포하지 않습니다. 새 저장은 XP `Saves/RGSSXP/`, VX Ace `Saves/LunetileVXA/`에 생성됩니다.
- 게임 ZIP에는 프로젝트 파일·새 DLL·짧은 실행 안내·라이선스 고지만 포함합니다. 시작 맵은 원본의 지형과 시작 위치를 유지하며 **40×23칸(1280×736픽셀)**으로 확장됩니다.
- 검증 결과·DLL 정보·변환 및 맵 확장 기록·파일별 해시·의존성 정보와 Ruby 패치는 별도 **`lunetile-template-xp-diagnostics.zip`**에 있습니다. 게임 실행에는 필요하지 않습니다. 개발 문서와 과거 기록은 이 저장소에서 제공합니다.
- `SHA256SUMS.txt`에는 XP·VX Ace 실행/진단 ZIP 및 XP·VX Ace 편집기 복구 ZIP의 해시가 있습니다. 템플릿 파일에 엔진의 MIT 라이선스가 새로 적용되는 것은 아닙니다.
- `Get-FileHash lunetile-template-xp-windows-x86.zip -Algorithm SHA256`으로 다운로드 해시를 비교할 수 있습니다.

[Windows build and release](https://github.com/deran2016/lunetile/actions/workflows/release.yml)는 `main` 푸시 또는 수동 실행 시 빌드·검사·템플릿 변환 후 ZIP을 아티팩트로 보관합니다. **새 `v*` 태그 푸시 시 같은 결과를 GitHub 사전 릴리스로 자동 게시**합니다.

이미 게시된 태그를 덮어쓰지 않습니다. 수동 실행은 릴리스를 게시하지 않습니다. 별도 PAT 없이 게시 작업에서만 자동 `GITHUB_TOKEN`의 `contents: write` 권한을 사용합니다.

CI는 Python 검사, Ruby x86 검사, DLL ABI, 실행기 연결·640×480/1280×720 렌더링·창 동작 검사, FHD/QHD/4K 배율 계산과 템플릿 변환·맵 데이터 확장·배포 파일 분리를 확인합니다. 전체 게임 완주·렌더링·오디오 인수 검증은 포함하지 않으며 해당 빌드의 범위는 진단 ZIP의 `verification.json`에 기록됩니다.

## 빌드

저장소 루트에서 실행합니다. `BOOTSTRAP_RUBY_EXE`는 설치한 Ruby 실행 파일의 실제 경로로 바꿉니다.

```powershell
python -m pip install -r requirements-dev.txt
powershell -NoProfile -File scripts/build_runtime.ps1 -BaseRuby "BOOTSTRAP_RUBY_EXE"
```

빌드 스크립트는 Ruby·zlib·libogg·libvorbis 소스 압축 파일을 고정 URL에서 받고 SHA-256을 확인합니다. 캐시도 해시가 일치할 때만 재사용합니다. Ruby에는 검토된 MSVC x86 atomic 패치를 적용하고 JIT를 비활성화합니다.

| 출력 | 용도 |
|---|---|
| `build/runtime-native/bin/Release/Lunetile.dll` | 게임 실행용 자체 엔진 |
| `build/runtime-native/bin/Release/LunetileVXA.dll` | VX Ace 전용 자체 엔진 |
| `build/runtime-native/bin/Release/rgssxp-ruby.exe` | 변환 시 Ruby 구문 검사. 게임 실행에는 불필요 |
| `build/runtime-deps/` | 의존 소스와 다운로드 캐시 |
| `build/runtime-ruby-x86/` | Ruby 빌드 결과와 검사 기록 |

Lunetile 도구는 런타임을 빌드한 뒤 만듭니다. 빌드할 때 `build/runtime-native/bin/Release/`의 `Lunetile.dll`·`rgssxp-ruby.exe`를 exe 안에 넣으므로, 런타임을 다시 빌드하면 도구도 다시 빌드하세요.

```powershell
cargo test --locked --manifest-path tools/studio/Cargo.toml
cargo build --locked --release --manifest-path tools/studio/Cargo.toml -p lunetile -p lunetile-studio
```

| 출력 | 용도 |
|---|---|
| `tools/studio/target/release/lunetile-studio.exe` | 그림 화면 도구. 릴리스에서는 `Lunetile-Tools.exe` |
| `tools/studio/target/release/lunetile.exe` | 같은 기능의 명령줄 도구(`migrate`·`check`·`sync`·`package`). CI와 템플릿 패키징에 사용 |

버전·해시는 `src/runtime/ruby.lock.json`, `src/runtime/dependencies.lock.json`에 고정되어 있습니다. 자세한 구성은 [외부 라이브러리 안내](docs/RUNTIME_THIRD_PARTY.md)를 참고하세요.

## 프로젝트 변환과 실행

### 0. 사용자 스크립트 미리 검사하기

아래 명령의 `lunetile`은 [빌드](#빌드)에서 만든 `tools/studio/target/release/lunetile.exe`입니다. Lunetile 도구 화면도 같은 기능을 사용합니다.

변환 전에 `lunetile check`로 스크립트 문제를 확인할 수 있습니다. 프로젝트와 스크립트 파일은 바꾸지 않습니다. 기본 스크립트는 이름과 검토된 원본 해시로 구분하고, 나머지 스크립트는 런타임과 같은 Ruby 4(`rgssxp-ruby.exe`)로 분석합니다.

```powershell
lunetile check "LOCAL_ORIGINAL_PROJECT"
```

결과는 `089_8_direction_movement.rb:4: info [legacy-call] ...` 형식입니다. 파일 이름은 `lunetile sync export`가 만드는 파일과 같습니다. 마지막 줄에는 변환기가 이 프로젝트를 그대로 받는지, `--custom-scripts`가 필요한지, 거부하는지를 보여 줍니다. 오류가 있으면 종료 코드 1을 반환하고, `--json`으로 결과를 JSON으로 받을 수 있습니다. 변환한 프로젝트를 지정하면 `migration/manifest.json`의 변환 결과를 기본 스크립트로 인정합니다.

| 수준 | 검사 항목 |
|---|---|
| error | Ruby 4 구문 오류(`when x:`·`if x:` 형식, `rescue` 밖 `retry`에는 수정 방법 표시), `Fixnum`·`Bignum`, `jcode`·`kconv`·`nkf` require, UTF-8이 아닌 스크립트 |
| warning | 수정된 기본 스크립트(변환 거부), `$KCODE`, `?a` 문자 리터럴, `str[n].chr`, 인자 없는 `.type`, 와이드 화면·120Hz 보정 메서드 덮어쓰기, `Graphics.frame_count`·`frame_rate` 사용 |
| info | 런타임이 자동 수리하는 `foo (a, b)` 호출, alias로 감싼 보정 메서드 재정의, 그 밖의 require |

정적 검사이므로 warning은 실제 문제가 아닐 수 있습니다. 반대로 `Hash#index`, `String#each`, 정수 키 Hash의 순회 순서 차이처럼 값의 종류를 알아야 하는 문제는 찾지 못합니다. 실행 결과는 변환 후 `rgssxp.log`에서 함께 확인하세요. Ruby 빌드 없이 기본·사용자 스크립트 구분만 보려면 `--no-ruby`를 지정합니다.

### 1. 원본을 보존하고 새 복사본 만들기

`LOCAL_ORIGINAL_PROJECT`는 원본 프로젝트 폴더, `NEW_PROJECT`는 **아직 존재하지 않는 출력 폴더**로 바꿉니다. 원본에 DLL이나 스크립트를 직접 덮어쓰지 마세요.

```powershell
python -B scripts/migrate_project.py "LOCAL_ORIGINAL_PROJECT" "NEW_PROJECT"
```

XP 프로젝트는 같은 옵션으로 `lunetile migrate "LOCAL_ORIGINAL_PROJECT" "NEW_PROJECT"`를 써도 됩니다. 두 변환기는 같은 입력에서 바이트 단위로 같은 결과를 만듭니다(`tests/test_studio_parity.py`). 출력 폴더를 생략하면 원본 옆 `원본이름 (Lunetile)`에 만듭니다.

엔진은 기본적으로 자동 판별하며 `--engine xp` 또는 `--engine vxa`로 명시할 수 있습니다. 프로젝트 파일·INI·검토된 실행기의 식별이 충돌하면 중단합니다. VX Ace에서는 기본 DLL 경로가 `LunetileVXA.dll`로 선택됩니다.

기본 빌드 결과를 자동으로 사용합니다. 다른 결과물을 쓰려면 `--dll`과 `--ruby`로 경로를 지정합니다.

비ASCII 프로젝트 데이터에는 실제 원본 인코딩을 `--data-encoding`으로 명시합니다. BOM 없는 `Game.ini`에도 비ASCII 문자가 있으면 `--ini-encoding`을 지정합니다. 두 옵션은 각각 `UTF-8`, `CP949`, `CP932`를 지원합니다. 다음은 데이터와 INI가 모두 CP949인 경우입니다.

```powershell
python -B scripts/migrate_project.py "LOCAL_ORIGINAL_PROJECT" "NEW_PROJECT" --data-encoding CP949 --ini-encoding CP949
```

변환기는 확인된 원본 `Game.exe` 해시와 엔진별 검토된 기본 스크립트만 허용합니다. 검토되지 않은 사용자 스크립트나 이벤트 Ruby 코드가 있으면 위치를 보고하고 중단합니다. 스크립트 ID·이름·순서, 변경 내용과 파일 해시는 출력의 `migration/manifest.json`에 기록합니다.

XP 프로젝트의 사용자 스크립트(메시지·이동·오버레이 등)는 `--custom-scripts`로 유지할 수 있습니다. 기본 스크립트는 그대로 해시 검사하며, 마지막 기본 스크립트와 `Main` 사이에 둔 사용자 스크립트만 바이트 그대로 복사합니다. 사용자 스크립트는 기본 메서드를 덮어써 1280×720·120Hz 보정을 우회하므로 `--widescreen`·`--high-refresh`와 함께 쓸 수 없습니다.

```powershell
python -B scripts/migrate_project.py "LOCAL_ORIGINAL_PROJECT" "NEW_PROJECT" --custom-scripts
```

런타임은 Ruby 1.8에서 허용되던 `$game_map.valid? (x, y)`처럼 괄호 앞에 공백이 있는 다중 인자 호출을 Ruby 4 구문 오류가 난 줄에서만 공백을 제거해 실행하고, 수정한 줄을 `rgssxp.log`에 남깁니다. 원본 `Scripts.rxdata`는 바꾸지 않습니다. 와이드 화면·120Hz 프로젝트에 나중에 사용자 스크립트를 추가하면, 보정되지 않은 기본 메서드 재정의와 3배 빠르게 흐르는 프레임 카운터 경고를 같은 로그에 기록합니다.

이전에 알려진 보조 DLL 연결은 `src/runtime/legacy_pacing.json`의 고정 인식 정보와 정확히 일치할 때만 제거합니다. 이 파일은 이전 연결 식별용이며 보조 DLL 구현은 포함하지 않습니다.

### 2. 변환한 프로젝트 실행하기

출력 폴더의 `Game.exe`를 실행합니다. 원본 실행기와 게임 리소스는 변환 복사본에서 사용합니다.

세이브는 다음과 같이 분리됩니다.

| 경로 | 역할 |
|---|---|
| 원본 프로젝트의 슬롯 파일 | 원본 그대로 보존 |
| 변환 복사본의 `Saves/Import/` | 원본 슬롯 파일을 가져와 읽기만 수행 |
| XP `Saves/RGSSXP/` · VX Ace `Saves/LunetileVXA/` | 엔진별 버전 표식이 있는 새 형식으로 저장 |

원본에 이미 `Saves/` 폴더가 있으면 형식 혼합을 막기 위해 변환을 중단합니다. 새 저장을 원본 엔진에서 읽는 역호환은 지원하지 않습니다. 원복하려면 보존한 원본 프로젝트를 실행하고, 변환 복사본의 새 저장은 별도로 보관하세요.

### 3. 외부 편집기로 스크립트 편집하기

RPG Maker XP 스크립트 편집기 대신 VS Code 같은 편집기와 git으로 스크립트를 관리할 수 있습니다. `lunetile sync export`는 `Scripts.rxdata`의 각 스크립트를 순서 번호가 붙은 UTF-8 `.rb` 파일로 내보내고, ID·이름·순서·해시를 `_scripts.json`에 기록합니다. 프로젝트 폴더를 지정하면 `Game.ini`의 `Scripts=` 경로를 따릅니다.

```powershell
lunetile sync export "PROJECT" "PROJECT_SCRIPTS"
lunetile sync import "PROJECT_SCRIPTS" "PROJECT"
```

`.rb` 파일 내용은 그대로 편집합니다. 스크립트 추가·삭제·순서 변경·이름 변경은 `_scripts.json`의 `scripts` 목록에서 합니다. 새 항목에는 `name`과 `file`만 적으면 ID가 생성됩니다. 내용이 바뀌지 않은 스크립트는 원래 압축 바이트를 유지하므로, 아무것도 고치지 않고 가져오면 파일이 바이트 단위로 동일하게 남습니다. 가져오기 전 파일은 `Scripts.rxdata.bak`으로 보관합니다(`--no-backup`으로 생략).

RPG Maker XP는 열려 있는 동안 메모리의 스크립트로 `Scripts.rxdata`를 다시 저장합니다. 그래서 `import`는 `RPGXP.exe`가 실행 중이면 중단합니다. 내보낸 뒤 에디터에서 `Scripts.rxdata`가 바뀌었으면 `import`가, 내보낸 파일을 고친 뒤 아직 가져오지 않았으면 `export`가 중단합니다. 다른 쪽 변경을 버리려면 `--force`를 지정합니다. 스크립트가 CP949·CP932로 저장된 프로젝트는 `export`에 `--encoding CP949` 또는 `--encoding CP932`를 지정합니다. 내보낸 파일은 UTF-8로 변환되고, 가져올 때 원래 인코딩으로 되돌립니다.

### 4. 플레이어용 ZIP 만들기

변환한 XP 프로젝트는 `lunetile package`로 배포 ZIP을 만들 수 있습니다. 프로젝트는 바꾸지 않습니다.

```powershell
lunetile package "NEW_PROJECT" "MyGame-1.0.zip"
```

ZIP에는 `Game.exe`, `Game.ini`, `Lunetile.dll`, `Game.rgssad`(있으면), `Data/*.rxdata`, `Graphics`·`Audio`의 그래픽·음악 파일, `Fonts`의 글꼴, `LICENSE`와 `licenses/` 고지, 생성한 `README.txt`가 들어갑니다. `Saves/`, `rgssxp.log`, `migration/`, `.bak` 백업, 저장 중 임시 파일, `Game.rxproj`, 그 밖의 파일은 넣지 않고 이유를 보고합니다. 더 넣을 파일이나 폴더는 `--include PATH`로 지정합니다. ZIP 안의 최상위 폴더 이름은 ZIP 이름을 따르며 `--name`으로 바꿀 수 있습니다. 같은 입력과 이름이면 같은 바이트의 ZIP이 만들어집니다(`SOURCE_DATE_EPOCH`로 파일 시각 지정 가능).

데이터와 스크립트가 쓰는 그래픽·음악은 런타임과 같은 순서로 찾습니다. 프로젝트(`Game.rgssad` 포함)를 먼저 보고, 다음으로 `Game.ini`의 `RTP1`~`RTP3`에 지정한 RTP를 봅니다.

| 결과 | 의미 |
|---|---|
| error: not found | 프로젝트와 RTP 어디에도 없음. 플레이 중 오류가 납니다 |
| warning: RTP only | RTP에만 있음. 플레이어 PC에도 같은 RTP가 설치되어 있어야 합니다 |
| note: not named | 데이터·스크립트 문자열에 이름이 없는 파일. 스크립트가 이름을 계산해 쓸 수 있으므로 지우지 않고 보고만 합니다 |

검사 대상은 데이터베이스·타일셋·시스템 설정·맵 BGM과 이벤트 그래픽, 이벤트 명령(그림 표시, BGM·BGS·ME·SE 재생, 윈도우 스킨, 트랜지션, 파노라마·포그·배틀백 변경, 액터 그래픽 변경, 이동 경로의 그래픽 변경·SE)입니다. 스크립트는 `RPG::Cache.picture("이름")`, `"Graphics/…"`, `"Audio/…"`처럼 문자열로 적힌 이름만 찾습니다. 전체 결과는 ZIP 옆 `<ZIP 이름>.report.json`에 기록합니다. `--strict`를 지정하면 찾지 못한 리소스가 있을 때 종료 코드 1을 반환합니다. `--no-assets`는 Ruby 없이 묶기만 합니다. `Game.rgssad`를 새로 만들거나 암호화하지 않으며, 기존 archive는 그대로 넣습니다.

## 와이드 화면

Release ZIP은 1280×720 맵·메뉴·메시지·전투 배치를 적용한 template입니다. 작은 맵은 중앙에 표시하고, 타이틀·전투 배경은 비율을 유지해 채웁니다. 글자·캐릭터의 기본 픽셀 크기는 유지합니다.

다른 기본 프로젝트를 변환하려면 `migrate_project.py`에 `--widescreen`을 추가하세요. 생략하면 기존 배치를 유지합니다. `Game.ini`의 `[Lunetile] Width=1280`, `Height=720`이 내부 화면 크기를 지정합니다. 창 크기 조절과 전체 화면은 화면 비율을 유지하며, 남는 출력 공간은 검게 표시합니다.

스크립트에서는 `Graphics.width`, `Graphics.height`, `Graphics.resize_screen(width, height)`를 사용할 수 있습니다. 크기 변경 후 기존 UI는 자동 재배치되지 않으므로 장면 사이에서 변경하고 화면 객체를 다시 생성하세요. 사용자 정의 UI 플러그인은 별도 수정이 필요합니다. 설정·API·검증 범위는 [와이드 화면 안내](docs/WIDESCREEN.md)를 참고하세요.

## 60/120FPS 화면 출력

배포판에서는 메뉴 끝의 **화면 설정**에서 40/60/120FPS를 선택할 수 있습니다. 기본은 60FPS이며 게임 로직은 120Hz로 유지합니다. 이동·점프·이벤트 대기·타이머·전투 효과의 실제 진행 시간은 기존 40Hz 기준에 맞춥니다. 설정은 `Saves/Lunetile/display.ini`에 저장되어 재실행 후에도 적용됩니다.

다른 기본 프로젝트에는 변환 옵션 `--high-refresh`를 사용하세요. 와이드 화면과 함께 적용하려면 `--widescreen --high-refresh`를 지정합니다. 옵션이 없는 프로젝트는 기존 타이밍을 유지합니다. XP 고주기 저장은 버전 2이며 기존 버전 1·원본 가져오기 저장을 읽을 수 있지만, 새 저장을 이전 런타임에서 읽을 수는 없습니다. VX Ace는 [별도 저장 형식·경로](docs/VXA.md)를 사용합니다.

`Graphics.logic_rate`는 120, `Graphics.frame_count`는 120Hz 갱신 횟수입니다. `Graphics.render_rate = 120`으로 출력만 변경할 수 있습니다. 고주기 프로필의 `Graphics.frame_rate`는 120으로 고정됩니다. [고주기 화면 안내](docs/HIGH_REFRESH.md)에 API·변환·저장·검증 범위가 정리되어 있습니다. 실제 출력 FPS는 모니터 주사율과 처리 성능에 따라 달라집니다.

## 검사

### 외부 게임 없이 실행하는 검사

Python 개발 의존성을 설치한 뒤 실행합니다.

```powershell
python -X utf8 -B -m unittest discover -s tests -v
```

빌드된 DLL의 PE 형식, x86 대상, 필수 export와 의존성을 확인합니다.

```powershell
python -B scripts/inspect_runtime.py build/runtime-native/bin/Release/Lunetile.dll
```

### 원본 파일이 필요한 검사

아래 자리표시자를 실제 파일·폴더 경로로 바꿉니다. 출력에는 기존 결과와 겹치지 않는 새 폴더를 사용하세요.

```powershell
python -B scripts/test_runtime.py "LOCAL_ORIGINAL_GAME_EXE" build/runtime-native/bin/Release/Lunetile.dll build/launcher-smoke
python -B scripts/verify_runtime.py "LOCAL_ORIGINAL_PROJECT" "LOCAL_ORIGINAL_DLL" "LOCAL_ORIGINAL_SAVE" build/verification
```

실행기·원본 비교 검사는 명시적으로 제공한 외부 파일을 읽고, 실행용 복사본과 로그를 `build/` 아래에 만듭니다. 통합 검사 통과가 임의 게임의 완주나 호환성을 인증하지는 않습니다. 세부 도구의 인자는 `--help`로 확인할 수 있습니다.

오디오 형식 비교에는 별도 `ffmpeg`가 필요합니다. Frida 진단과 ETW 추적은 선택 사항입니다. ETW 추출기는 `tools/etw/etw_build.ps1`로 빌드하며, WPR 캡처에는 별도 도구와 관리자 승인이 필요합니다. 기본 빌드·검사는 WPR 캡처나 시스템 설정 변경을 수행하지 않습니다.

### 검증 기록과 한계

[검증 기록](docs/VALIDATION.md)과 [alpha.16 설명](docs/releases/v0.1.0-alpha.16.md)은 실제 실행기·ABI·데이터 보존, 타이틀/맵/메뉴/전투·저장 재시작, 창·F12, 출력 주기·통신·웹 패널과 조작·저장 검사의 범위를 설명합니다. 해당 Release 진단 ZIP에서 사용한 DLL 해시와 검사 결과를 확인하세요.

분리 전 DLL의 기본 게임 완주·내구성·성능 측정은 별도 이력입니다. 이 README의 alpha.16 직접 비교 외에 과거 결과를 최신 DLL의 재검증으로 취급하지 않습니다. 각 문서의 DLL SHA-256과 검증 범위를 확인하세요.

- 원본 XP DLL의 전체 66개 함수, 편집기, 임의 플러그인 및 구형 Ruby 네이티브 확장의 호환성은 보장하지 않습니다.
- 64비트 실행기와 사용자 정의 스크립트·플러그인의 고주기 시간 변환은 지원 범위에 포함하지 않습니다.
- XP 아카이브는 RGSSAD v1, VX Ace는 RGSS3A v3를 지원하며 RGSS2는 대상이 아닙니다.
- 물리 게임패드와 실제 고배율·여러 모니터 간 DPI 변경은 검증하지 않았습니다. 현재 모니터의 창 동작과 합성 DPI 메시지는 검사합니다.
- 원본 GDI 경로의 프레임별 GPU 비용 비교는 미확정입니다. 일부 조건에서는 CPU 실행 시간이 증가했으므로 전반적인 성능 향상을 보장하지 않습니다.

## REST·TCP 통신

게임 스크립트에서 비동기 REST/JSON과 TCP/TLS 클라이언트를 사용할 수 있습니다. 서버 주소를 지정해 API를 호출하기 전에는 접속하지 않습니다. TCP는 TLS가 기본이며 별도 Ruby·OpenSSL 설치는 필요하지 않습니다.

```ruby
@request = Lunetile::HTTP.request(:post, "https://game.example.com/api/status", json: {"player" => 1})
# 이후 장면 update에서 @request.done? 확인 후 @request.response 또는 @request.error 사용
@connection = Lunetile::TCP.connect("game.example.com", 4433) # 비동기 TCP/TLS 연결
```

통신 구현과 Ruby API 래퍼는 DLL에 내장되며 별도 통신 `.rb` 파일을 배포하지 않습니다. 요청 취소, HTTP 상태·헤더·본문, TCP 송수신과 길이 접두사 JSON 예제는 [통신 API](docs/NETWORKING.md)를 참고하세요. 요청·연결 객체는 저장 파일에 넣지 않습니다. Windows Rust 서버·파일 DB·온라인 XP 클라이언트의 기능·실행·검증은 [example 안내](example/README.md), [설계](example/DESIGN.md), [실행 기록](example/VALIDATION.md)에 정리합니다.

## 문제 해결

| 증상 | 확인할 내용 |
|---|---|
| `BaseRuby` 관련 오류 | Ruby 3.1 이상 실행 파일의 실제 경로와 실행 가능 여부 |
| MSVC 또는 CMake 구성 실패 | VS2022 x86/x64 C++ 도구, Windows SDK, CMake 설치 여부 |
| 소스 SHA-256 불일치 | 다운로드·캐시 상태를 확인하고 lock 파일의 검증을 우회하지 않기 |
| `Output already exists` | 기존 결과를 보존하고 다른 새 출력 폴더 지정 |
| 실행기·스크립트 변환 거부 | 검증 대상 해시·기본 스크립트인지 확인. 사용자 코드는 별도 검토 필요 |
| 비ASCII 텍스트 변환 거부 | 원본 데이터와 INI의 실제 인코딩을 각각 지정 |
| 기존 `Saves/` 폴더로 변환 거부 | 저장 형식을 먼저 확인. 폴더를 무작정 삭제하지 않기 |

## 저장소 구조와 문서

```text
template-xp/   배포용 XP 원본 프로젝트 (변환 전)
template-vxa/  배포용 VX Ace 원본 프로젝트 (변환 전)
src/runtime/   C++·Ruby 엔진, ABI 정의, 의존성 lock 및 패치
src/template_scripts/  배포 템플릿용 기본 스크립트 최적화
scripts/       빌드·변환·검사·성능 측정 도구
tests/         Python 테스트, Ruby 검증 시나리오, 네이티브 측정 도구
example/       온라인 XP 클라이언트·Windows Rust 서버 예제
tools/studio/  Lunetile 도구(그림 화면·명령줄, Rust)
tools/etw/     ETW 추출기
docs/          현재 검증 결과와 외부 라이브러리 안내
docs/history/  분리 전 구현·인수·항목별 검증 기록
licenses/      외부 라이브러리 라이선스 고지
```

| 문서 | 내용 |
|---|---|
| [독립 저장소 검증](docs/VALIDATION.md) | 새 빌드의 실제 검사 결과와 미검증 범위 |
| [구현 상태](docs/history/RUNTIME_STATUS.md) · [인수 기록](docs/history/RUNTIME_ACCEPTANCE.md) | 분리 전 기능별 구현·검증 이력 |
| [성능](docs/history/RUNTIME_PERFORMANCE.md) · [원본 GPU 조사](docs/history/RUNTIME_ORIGINAL_GPU.md) | 측정 조건, 수치와 비교 한계 |
| [오디오](docs/history/RUNTIME_AUDIO.md) · [색상](docs/history/RUNTIME_COLOR.md) | 출력 검증 기록 |
| [텍스트](docs/history/RUNTIME_TEXT.md) · [파일 입출력](docs/history/RUNTIME_FILE_IO.md) | 인코딩과 파일 처리 |
| [리셋](docs/history/RUNTIME_RESET.md) · [처리 순서](docs/history/RUNTIME_ORDER.md) | F12 및 정수 ID 테이블 호환 처리 |
| [외부 구성 요소](docs/RUNTIME_THIRD_PARTY.md) | 고정 의존성, 라이선스와 배포 범위 |
| [REST·TCP 통신](docs/NETWORKING.md) | 비동기 HTTP/JSON·TCP/TLS API와 서버 프로토콜 예제 |
| [웹 패널](docs/BROWSER.md) · [UIInput](docs/UI_INPUT.md) | WebView2·마우스·텍스트·IME API |
| [조작·저장](docs/CONTROLS_SAVES.md) · [검증 실행](docs/VERIFICATION.md) | 개인 설정·복구·개발용 검사 명령 |
| [표시·문자](docs/CLIENT_PERFORMANCE.md) · [타일](docs/TILE_CLIENT_PERFORMANCE.md) · [제출·합성](docs/SUBMIT_TEXT_PERFORMANCE.md) · [기본 스크립트](docs/STOCK_SCRIPT_PERFORMANCE.md) | 구현 이력. 이전 Lunetile 대비 측정은 원본 RGSS 직접 비교와 구분 |

## 기여하기

기여 절차와 코드 규칙은 [AGENTS.md](AGENTS.md)를 확인하세요. 버그 제보에는 실행 환경, 재현 순서, 사용한 DLL의 SHA-256과 오류 내용을 포함해 주세요. 렌더링 문제에는 권리상 공유 가능한 화면을 첨부하면 도움이 됩니다.

PR에는 변경 이유, 영향 범위와 수행한 검사를 적어 주세요. 승인된 `template-xp/`·`template-vxa/` 입력 외의 게임 원본·에셋·세이브·비밀 키는 첨부하거나 커밋하지 마세요. 원본 RGSS DLL과 개인 파일은 제외하며, 호환성 변경에는 해당 동작을 검증하는 회귀 검사를 포함합니다.

## 라이선스

자체 코드는 [MIT 라이선스](LICENSE)입니다. Ruby·내장 JSON·zlib·libogg·libvorbis·libtheora 등 외부 구성 요소는 각각의 라이선스를 따르며, 버전은 [의존성 안내](docs/RUNTIME_THIRD_PARTY.md), 고지 원문은 `licenses/`에서 확인하세요. Windows API는 Windows SDK를 통해 사용합니다.

승인된 두 템플릿 입력을 제외한 빌드 결과, 게임 데이터·에셋·세이브, 원시 추적과 덤프는 `.gitignore`로 제외합니다. 게임 실행기와 리소스의 사용·배포 권한은 별도이며 엔진의 MIT가 새로 적용되지 않습니다.
