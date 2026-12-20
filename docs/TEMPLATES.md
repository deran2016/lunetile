# 배포 템플릿

릴리스의 템플릿 ZIP은 이미 변환된 기본 게임 프로젝트입니다. 새 게임을 시작하거나 Lunetile을 바로 실행해 볼 때 사용합니다.

| 엔진 | 원본 템플릿 | 실행용 ZIP | 진단 ZIP |
| --- | --- | --- | --- |
| XP | `template-xp/` | `lunetile-template-xp-windows-x86.zip` | `lunetile-template-xp-diagnostics.zip` |
| VX Ace | `template-vxa/` | `lunetile-template-vxa-windows-x86.zip` | `lunetile-template-vxa-diagnostics.zip` |

[릴리스 페이지](https://github.com/deran2016/lunetile/releases)에서 엔진에 맞는 ZIP을 받아 새 폴더에 풀고 **`Game.exe`를 실행**합니다. Python·Ruby 설치나 수동 변환은 필요하지 않습니다.

**필수 설치:** Windows 11 x64 확인 환경, **XP Standard RTP 또는 VX Ace RTP**. 템플릿의 Graphics·Audio 폴더는 비어 있으며 설치된 RTP를 사용합니다. RTP는 ZIP에 포함하지 않습니다. 영문 Windows의 XP 실행기는 영문 경로에 압축을 푸세요. 기존 ANSI 실행기는 시스템 코드페이지로 표현할 수 없는 경로를 읽지 못합니다.

- 원본 `template-xp/`는 보존하고 별도 복사본만 변환합니다.
- 개인 세이브·로그·원본 RGSS DLL은 배포하지 않습니다. 새 저장은 XP `Saves/RGSSXP/`, VX Ace `Saves/LunetileVXA/`에 생성됩니다.
- 게임 ZIP에는 프로젝트 파일·새 DLL·짧은 실행 안내·라이선스 고지만 포함합니다. 시작 맵은 원본의 지형과 시작 위치를 유지하며 **40×23칸(1280×736픽셀)**으로 확장됩니다.
- 검증 결과·DLL 정보·변환 및 맵 확장 기록·파일별 해시·의존성 정보와 Ruby 패치는 별도 **`lunetile-template-xp-diagnostics.zip`**에 있습니다. 게임 실행에는 필요하지 않습니다. 개발 문서와 과거 기록은 이 저장소에서 제공합니다.
- `SHA256SUMS.txt`에는 XP·VX Ace 실행/진단 ZIP 및 XP·VX Ace 편집기 복구 ZIP의 해시가 있습니다. 템플릿 파일에 엔진의 MIT 라이선스가 새로 적용되는 것은 아닙니다.
- `Get-FileHash lunetile-template-xp-windows-x86.zip -Algorithm SHA256`으로 다운로드 해시를 비교할 수 있습니다.

## 화면과 출력

1280×720 맵·메뉴·메시지·전투 배치를 적용했습니다. 작은 맵은 중앙에 표시하고, 타이틀·전투 배경은 비율을 유지해 채웁니다. 메뉴 끝의 **화면 설정**에서 40/60/120FPS를 선택할 수 있습니다. 기본은 60FPS이며 게임 로직은 120Hz로 유지합니다. 이동·대기·타이머의 실제 진행 시간은 기존과 같습니다. 설정은 `Saves/Lunetile/display.ini`에 저장합니다.

자신의 프로젝트에 적용하는 방법과 API는 [와이드 화면](WIDESCREEN.md)과 [고주기 화면](HIGH_REFRESH.md)을 참고하세요.

## 편집기 저장과 업데이트

RPG Maker XP 편집기에서 변환본을 저장하면 `Game.ini`가 `Library=RGSS104E.dll`로 바뀝니다. 새 변환기로 변환한 XP 프로젝트는 첫 스크립트(`Game_Temp`) 앞의 진입 코드가 원본 엔진 실행을 감지해 `Library=Lunetile.dll`로 복원하고 같은 인자(`debug`·`btest`)로 `Game.exe`를 한 번 다시 실행합니다. 이전 변환본은 `lunetile-xp-editor-fix.zip`의 `LunetileEditorFix.rb`를 스크립트 편집기 맨 위 새 항목에 붙여 넣으세요.

XP 변환본의 런타임은 [Lunetile 도구](TOOLS.md#런타임-업데이트-lunetile-update)로 업데이트할 수 있습니다. 직접 바꾸려면 백업한 다음 `lunetile-xp-speed-fix.zip` 또는 `lunetile-vxa-speed-fix.zip`의 DLL로 교체합니다. **새 조작·자동 저장·복구 기능 전체는 DLL 교체만으로 설치되지 않습니다.** 최신 변환기로 원본을 새 폴더에 변환하고 같은 엔진의 저장을 별도 복사해 확인하세요. [업데이트 안내](CONTROLS_SAVES.md#기존-변환본-업데이트)

브라우저만 시험하려면 [alpha.15 오프라인 예제](releases/v0.1.0-alpha.15.md)를 사용할 수 있습니다. 자체 HTML을 사용해 인터넷·RTP 없이 실행되며, Microsoft Visual C++ x86·WebView2 Evergreen Runtime은 필요합니다. API는 [브라우저 안내](BROWSER.md)를 참고하세요.
