# Lunetile 도구 안내

RPG Maker XP와 VX Ace 게임을 바꾸고 관리하는 도구는 두 가지이며 같은 코드를 사용합니다.

| 도구 | 쓰는 사람 | 받는 곳 |
|---|---|---|
| `Lunetile-Tools.exe` | 화면에서 눌러 쓰는 사람 | [릴리스](https://github.com/deran2016/lunetile/releases) (alpha.19부터) |
| `lunetile.exe` | 명령줄·자동화 | [직접 빌드](BUILDING.md#lunetile-도구) (`tools/studio/target/release/lunetile.exe`) |

VX Ace는 alpha.20부터 지원합니다. 아래 설명은 따로 적지 않으면 두 엔진에 모두 해당하며, `Lunetile.dll`은 VX Ace에서 `LunetileVXA.dll`입니다. 엔진 내부의 차이는 [VX Ace 안내](VXA.md)에 있습니다.

## 그림 화면 도구

**`Lunetile-Tools.exe`** 하나로 RPG Maker XP·VX Ace 게임을 Lunetile 게임으로 바꿉니다. Python·Ruby·Visual C++ 런타임을 설치하지 않아도 됩니다. [릴리스 페이지](https://github.com/deran2016/lunetile/releases)에서 받아 더블클릭하세요. alpha.19부터 제공합니다.

1. **게임 폴더를 창에 끌어다 놓습니다.** `Game.exe`가 있는 폴더입니다. [폴더 고르기]를 눌러도 되고, 폴더를 exe 아이콘에 끌어다 놓아도 됩니다.
2. **신호등을 확인합니다.** 초록은 바로 바꿀 수 있고, 노랑은 직접 넣은 스크립트가 있어 그대로 옮긴다는 뜻입니다. 빨강은 이유를 쉬운 문장으로 보여 줍니다. [자세히 보기]에는 도와줄 사람이 볼 기술 정보가 있습니다.
3. 글자 방식이 여러 가지로 읽히는 게임이면 **글자가 제대로 보이는 쪽을 누릅니다.**
4. 이벤트 안에 Ruby 코드가 있는 게임이면 **코드가 있는 곳을 확인하고 체크 상자를 누릅니다.** 바꾸는 동안에는 실행하지 않지만 게임을 하면 실행되므로, 직접 만들었거나 믿을 수 있는 게임일 때만 옮기세요.
5. **[바꾸기]를 누릅니다.** 원래 게임은 그대로 두고, 옆에 `게임이름 (Lunetile)` 폴더를 새로 만듭니다.
6. **[게임 해 보기]**로 바로 실행하거나, **[친구에게 보낼 파일 만들기]**로 바탕화면에 ZIP을 만듭니다. 플레이어 PC에 RTP가 필요하면 함께 알려 줍니다.

[고급 설정]에서 와이드 화면(1280×720)과 120Hz를 켤 수 있습니다. 직접 넣은 스크립트나 이벤트 코드의 화면 위치와 시간은 자동으로 맞출 수 없으므로, 메뉴가 어긋나거나 움직임이 빨라지면 두 설정을 끄고 다시 바꾸세요. 이미 바꾼 게임을 넣으면 실행·ZIP 만들기 화면으로 바로 가고, 스크립트를 `.rb` 파일로 꺼내 고친 뒤 다시 넣을 수 있습니다. 화면 오른쪽 위에서 영어로 바꿀 수 있습니다.

**Windows의 보호 경고:** 아직 코드 서명이 없어 처음 실행할 때 "Windows의 PC 보호" 창이 뜰 수 있습니다. [추가 정보]를 누른 뒤 [실행]을 누르세요. 받은 파일이 맞는지는 `SHA256SUMS.txt`와 `Get-FileHash Lunetile-Tools.exe -Algorithm SHA256` 결과를 비교해 확인할 수 있습니다. 백신이 파일을 막거나 지우면 해시가 맞는지 먼저 확인한 뒤 백신 회사에 오탐으로 신고하세요(Microsoft Defender는 [파일 제출](https://www.microsoft.com/wdsi/filesubmission) 페이지). 도구는 변환에 쓰는 `rgssxp-ruby.exe`와 Lunetile DLL 두 개를 `%LOCALAPPDATA%\Lunetile\tools`에 꺼내 실행하므로, 일부 백신이 이 동작을 의심할 수 있습니다.

도구는 실행할 때 내장한 DLL과 검사 도우미를 `%LOCALAPPDATA%\Lunetile\tools\`에 풀어 해시를 확인한 뒤 사용합니다.

### 이미 바꾼 게임을 다시 열었을 때

- 게임에 든 `Lunetile.dll`이 도구에 들어 있는 것과 다르면 **[Lunetile 바꾸기]**가 나옵니다. 이전 DLL은 `migration/runtime-backup/`에 보관합니다.
- RPG Maker에서 저장해 `Game.ini`가 원본 엔진을 가리키면 **[설정 다시 맞추기]**가 나옵니다.
- ZIP을 만든 뒤 **[넣지 않은 파일 보기]**에서 빠진 파일을 확인하고, 필요한 파일을 골라 다시 만들 수 있습니다.

## 스크립트 미리 검사: `lunetile check`

변환 전에 `lunetile check`로 스크립트 문제를 확인할 수 있습니다. 프로젝트와 스크립트 파일은 바꾸지 않습니다. 기본 스크립트는 이름과 검토된 원본 해시로 구분하고, 나머지 스크립트는 런타임과 같은 Ruby 4(`rgssxp-ruby.exe`)로 분석합니다.

```powershell
lunetile check "LOCAL_ORIGINAL_PROJECT"
```

결과는 `089_8_direction_movement.rb:4: info [legacy-call] ...` 형식입니다. 파일 이름은 `lunetile sync export`가 만드는 파일과 같습니다. 마지막 줄에는 변환기가 이 프로젝트를 그대로 받는지, `--custom-scripts`가 필요한지, 거부하는지를 보여 줍니다. 스크립트만 검사하므로 이벤트 안의 Ruby 코드는 `migrate`에서 확인합니다. 오류가 있으면 종료 코드 1을 반환하고, `--json`으로 결과를 JSON으로 받을 수 있습니다. 변환한 프로젝트를 지정하면 `migration/manifest.json`의 변환 결과를 기본 스크립트로 인정합니다.

| 수준 | 검사 항목 |
|---|---|
| error | Ruby 4 구문 오류(`when x:`·`if x:` 형식, `rescue` 밖 `retry`에는 수정 방법 표시), `jcode`·`kconv`·`nkf` require, UTF-8이 아닌 스크립트 |
| warning | 수정된 기본 스크립트(변환 거부), `$KCODE`, `?a` 문자 리터럴, `str[n].chr`, 인자 없는 `.type`, 와이드 화면·120Hz 보정 메서드 덮어쓰기, `Graphics.frame_count`·`frame_rate` 사용 |
| info | 런타임이 자동 수리하는 `foo (a, b)` 호출, 런타임이 되살리는 `Fixnum`·`Bignum`, alias로 감싼 보정 메서드 재정의, 그 밖의 require |

VX Ace 스크립트에는 Ruby 1.8에서만 뜻이 다른 항목(`?a`, `str[n].chr` 등)을 보고하지 않습니다.

정적 검사이므로 warning은 실제 문제가 아닐 수 있습니다. 반대로 `"문자열"[0]`의 결과 차이처럼 값의 종류를 알아야 하는 문제는 찾지 못합니다. 실행 결과는 변환 후 `rgssxp.log`에서 함께 확인하세요. Ruby 빌드 없이 기본·사용자 스크립트 구분만 보려면 `--no-ruby`를 지정합니다.

스크립트가 `Game.rgssad`·`Game.rgss3a` 안에만 있는 게임도 검사할 수 있습니다.

## 프로젝트 변환: `lunetile migrate`

`LOCAL_ORIGINAL_PROJECT`는 원본 프로젝트 폴더, `NEW_PROJECT`는 **아직 존재하지 않는 출력 폴더**로 바꿉니다. 원본에 DLL이나 스크립트를 직접 덮어쓰지 마세요.

```powershell
lunetile migrate "LOCAL_ORIGINAL_PROJECT" "NEW_PROJECT"
```

출력 폴더를 생략하면 원본 옆 `원본이름 (Lunetile)`에 만듭니다. 같은 옵션으로 `python -B scripts/migrate_project.py "LOCAL_ORIGINAL_PROJECT" "NEW_PROJECT"`를 써도 됩니다. 두 변환기는 같은 입력에서 바이트 단위로 같은 결과를 만듭니다(`tests/test_studio_parity.py`).

엔진은 자동으로 판별합니다. `migrate_project.py`에서는 `--engine xp` 또는 `--engine vxa`로 명시할 수 있습니다. 프로젝트 파일·INI·검토된 실행기의 식별이 충돌하면 중단합니다. VX Ace에서는 기본 DLL 경로가 `LunetileVXA.dll`로 선택됩니다.

기본 빌드 결과를 자동으로 사용합니다. 다른 결과물을 쓰려면 `--dll`과 `--ruby`로 경로를 지정합니다.

비ASCII 프로젝트 데이터에는 실제 원본 인코딩을 `--data-encoding`으로 명시합니다. BOM 없는 `Game.ini`에도 비ASCII 문자가 있으면 `--ini-encoding`을 지정합니다. 두 옵션은 각각 `UTF-8`, `CP949`, `CP932`를 지원합니다. VX Ace 데이터에는 인코딩이 함께 저장되어 있어 `--data-encoding`은 `UTF-8`만 받습니다. 다음은 데이터와 INI가 모두 CP949인 경우입니다.

```powershell
lunetile migrate "LOCAL_ORIGINAL_PROJECT" "NEW_PROJECT" --data-encoding CP949 --ini-encoding CP949
```

변환기는 확인된 원본 `Game.exe` 해시와 엔진별 검토된 기본 스크립트만 허용합니다. 검토되지 않은 사용자 스크립트나 이벤트 Ruby 코드가 있으면 위치를 보고하고 중단합니다. 이벤트의 스크립트 명령은 `Map001.rxdata event 7 page 1 command 2 (Script)`처럼 맵·이벤트·페이지·명령 번호로 모두 보여 줍니다. 스크립트 ID·이름·순서, 변경 내용과 파일 해시는 출력의 `migration/manifest.json`에 기록합니다.

### 사용자 스크립트: `--custom-scripts`

사용자 스크립트(메시지·이동·오버레이 등)를 바이트 그대로 복사합니다. 기본 스크립트는 그대로 해시 검사합니다. 사용자 스크립트를 둘 수 있는 자리는 다음과 같습니다.

- XP: 마지막 기본 스크립트와 `Main` 사이
- VX Ace: `▼ Materials`와 `▼ Main Process` 사이

### 이벤트 안의 Ruby 코드: `--event-scripts`

스크립트 명령, 조건 분기, 이동 경로의 스크립트와 VX Ace의 변수 조작에 적힌 Ruby 코드를 그대로 둡니다. 변환기는 이 코드를 **실행하지 않고** Ruby 4로 읽을 수 있는지만 검사합니다. 읽지 못하는 코드가 있으면 위치와 줄 번호를 모두 보여 주고 중단합니다. 게임을 실행하면 코드도 실행되므로 믿을 수 있는 게임에만 사용하세요. XP에서는 아래의 Ruby 1.8 호출 구문 수리를 이벤트 코드에도 적용합니다.

```powershell
lunetile migrate "LOCAL_ORIGINAL_PROJECT" "NEW_PROJECT" --custom-scripts --event-scripts
```

두 옵션은 `--widescreen`·`--high-refresh`와 함께 쓸 수 있습니다. 다만 화면 배치와 시간은 기본 스크립트만 보정합니다. 사용자 코드에 적힌 좌표와 프레임 수는 바꾸지 않으므로 메뉴가 어긋나거나 동작이 빨라질 수 있습니다. 보정한 메서드를 덮어쓰는 곳과 프레임을 세는 곳 등 검사 결과는 `migration/script-report.txt`와 `migration/manifest.json`에 기록합니다. 문제가 있으면 두 화면 옵션 없이 다시 변환하세요.

런타임은 Ruby 1.8에서 허용되던 `$game_map.valid? (x, y)`처럼 괄호 앞에 공백이 있는 다중 인자 호출을 Ruby 4 구문 오류가 난 줄에서만 공백을 제거해 실행하고, 수정한 줄을 `rgssxp.log`에 남깁니다. 원본 `Scripts.rxdata`는 바꾸지 않습니다. 와이드 화면·120Hz 프로젝트에 나중에 사용자 스크립트를 추가하면, 보정되지 않은 기본 메서드 재정의와 3배 빠르게 흐르는 프레임 카운터 경고를 같은 로그에 기록합니다.

RPG Maker가 남긴 `Data/Scripts_backup.rxdata`·`Scripts_backup.rvdata2` 같은 스크립트 백업은 검사 대상에서 빼고 그대로 복사합니다.

이전에 알려진 보조 DLL 연결은 `src/runtime/legacy_pacing.json`의 고정 인식 정보와 정확히 일치할 때만 제거합니다. 이 파일은 이전 연결 식별용이며 보조 DLL 구현은 포함하지 않습니다.

### 변환한 프로젝트와 저장

출력 폴더의 `Game.exe`를 실행합니다. 원본 실행기와 게임 리소스는 변환 복사본에서 사용합니다.

세이브는 다음과 같이 분리됩니다.

| 경로 | 역할 |
|---|---|
| 원본 프로젝트의 슬롯 파일 | 원본 그대로 보존 |
| 변환 복사본의 `Saves/Import/` | 원본 슬롯 파일을 가져와 읽기만 수행 |
| XP `Saves/RGSSXP/` · VX Ace `Saves/LunetileVXA/` | 엔진별 버전 표식이 있는 새 형식으로 저장 |

원본에 이미 `Saves/` 폴더가 있으면 형식 혼합을 막기 위해 변환을 중단합니다. 새 저장을 원본 엔진에서 읽는 역호환은 지원하지 않습니다. 원복하려면 보존한 원본 프로젝트를 실행하고, 변환 복사본의 새 저장은 별도로 보관하세요.

## 런타임 업데이트: `lunetile update`

새 버전의 Lunetile DLL을 이미 변환한 프로젝트에 적용합니다.

```powershell
lunetile update "NEW_PROJECT"
```

이전 DLL을 `migration/runtime-backup/`에 복사한 다음 교체하고, `migration/manifest.json`에 새 해시와 업데이트 기록을 남깁니다. RPG Maker가 저장하면서 `Game.ini`의 `Library`를 원본 DLL로 바꿔 놓았다면 함께 되돌립니다. 다른 DLL을 쓰려면 `--dll`을 지정합니다. 변환기가 게임 스크립트에 넣는 기능(화면 설정, 자동 저장 등)은 DLL 교체로 추가되지 않습니다. 그 기능이 필요하면 원본을 새 폴더에 다시 변환하세요.

## 외부 편집기로 스크립트 편집: `lunetile sync`

RPG Maker 스크립트 편집기 대신 VS Code 같은 편집기와 git으로 스크립트를 관리할 수 있습니다. `lunetile sync export`는 `Scripts.rxdata`(VX Ace는 `Scripts.rvdata2`)의 각 스크립트를 순서 번호가 붙은 UTF-8 `.rb` 파일로 내보내고, ID·이름·순서·해시를 `_scripts.json`에 기록합니다. 프로젝트 폴더를 지정하면 `Game.ini`의 `Scripts=` 경로를 따릅니다.

```powershell
lunetile sync export "PROJECT" "PROJECT_SCRIPTS"
lunetile sync import "PROJECT_SCRIPTS" "PROJECT"
```

`.rb` 파일 내용은 그대로 편집합니다. 스크립트 추가·삭제·순서 변경·이름 변경은 `_scripts.json`의 `scripts` 목록에서 합니다. 새 항목에는 `name`과 `file`만 적으면 ID가 생성됩니다. 내용이 바뀌지 않은 스크립트는 원래 압축 바이트를 유지하므로, 아무것도 고치지 않고 가져오면 파일이 바이트 단위로 동일하게 남습니다. 가져오기 전 파일은 `Scripts.rxdata.bak`으로 보관합니다(`--no-backup`으로 생략).

RPG Maker는 열려 있는 동안 메모리의 스크립트로 `Scripts.rxdata`를 다시 저장합니다. 그래서 `import`는 해당 엔진의 편집기(`RPGXP.exe`·`RPGVXAce.exe`)가 실행 중이면 중단합니다. 내보낸 뒤 에디터에서 `Scripts.rxdata`가 바뀌었으면 `import`가, 내보낸 파일을 고친 뒤 아직 가져오지 않았으면 `export`가 중단합니다. 다른 쪽 변경을 버리려면 `--force`를 지정합니다. 스크립트가 CP949·CP932로 저장된 프로젝트는 `export`에 `--encoding CP949` 또는 `--encoding CP932`를 지정합니다. 내보낸 파일은 UTF-8로 변환되고, 가져올 때 원래 인코딩으로 되돌립니다.

## 플레이어용 ZIP: `lunetile package`

변환한 프로젝트는 `lunetile package`로 배포 ZIP을 만들 수 있습니다. 프로젝트는 바꾸지 않습니다.

```powershell
lunetile package "NEW_PROJECT" "MyGame-1.0.zip"
```

ZIP에는 `Game.exe`, `Game.ini`, `Lunetile.dll`, `Game.rgssad`(있으면), `Data/*.rxdata`, `Graphics`·`Audio`의 그래픽·음악 파일, `Fonts`의 글꼴, `LICENSE`와 `licenses/` 고지, 생성한 `README.txt`가 들어갑니다. VX Ace에서는 `LunetileVXA.dll`, `Game.rgss3a`, `Data/*.rvdata2`와 `Movies`의 `.ogv`를 넣고, 편집기가 만든 `System/RGSS301.dll`은 뺍니다. `Saves/`, `rgssxp.log`, `migration/`, `.bak` 백업, 저장 중 임시 파일, `Game.rxproj`, 그 밖의 파일은 넣지 않고 이유를 보고합니다. 더 넣을 파일이나 폴더는 `--include PATH`로 지정합니다. 그림 화면에서는 빠진 파일 목록에서 골라 넣을 수 있습니다. ZIP 안의 최상위 폴더 이름은 ZIP 이름을 따르며 `--name`으로 바꿀 수 있습니다. 같은 입력과 이름이면 같은 바이트의 ZIP이 만들어집니다(`SOURCE_DATE_EPOCH`로 파일 시각 지정 가능).

데이터와 스크립트가 쓰는 그래픽·음악은 런타임과 같은 순서로 찾습니다. 프로젝트(`Game.rgssad` 포함)를 먼저 보고, 다음으로 `Game.ini`의 `RTP1`~`RTP3`(VX Ace는 `RTP`)에 지정한 RTP를 봅니다.

| 결과 | 의미 |
|---|---|
| error: not found | 프로젝트와 RTP 어디에도 없음. 플레이 중 오류가 납니다 |
| warning: RTP only | RTP에만 있음. 플레이어 PC에도 같은 RTP가 설치되어 있어야 합니다 |
| note: not named | 데이터·스크립트 문자열에 이름이 없는 파일. 스크립트가 이름을 계산해 쓸 수 있으므로 지우지 않고 보고만 합니다 |

검사 대상은 데이터베이스·타일셋·시스템 설정·맵 BGM과 이벤트 그래픽, 이벤트 명령(그림 표시, BGM·BGS·ME·SE 재생, 윈도우 스킨, 트랜지션, 파노라마·포그·배틀백 변경, 액터 그래픽 변경, 이동 경로의 그래픽 변경·SE)입니다. VX Ace에서는 얼굴·원경·전투 배경 두 장·타이틀 두 장·탈것·영상도 포함합니다. 스크립트는 `RPG::Cache.picture("이름")`(VX Ace는 `Cache.picture("이름")`), `"Graphics/…"`, `"Audio/…"`처럼 문자열로 적힌 이름만 찾습니다. 전체 결과는 ZIP 옆 `<ZIP 이름>.report.json`에 기록합니다. `--strict`를 지정하면 찾지 못한 리소스가 있을 때 종료 코드 1을 반환합니다. `--no-assets`는 Ruby 없이 묶기만 합니다. `Game.rgssad`를 새로 만들거나 암호화하지 않으며, 기존 archive는 그대로 넣습니다.

## 문제 해결

| 증상 | 확인할 내용 |
|---|---|
| 게임이 오류 창을 띄우고 끝남 | 창에 나온 스크립트 위치와 게임 폴더의 `rgssxp.log`. 이전 실행 기록은 `rgssxp.previous.log` |
| `Output already exists` | 기존 결과를 보존하고 다른 새 출력 폴더 지정 |
| 실행기·스크립트 변환 거부 | 확인된 원본 실행기와 기본 스크립트인지 확인. 사용자 코드는 별도 검토 필요 |
| 이벤트의 Ruby 코드로 변환 거부 | 보고된 위치의 코드를 확인하고, 믿을 수 있으면 `--event-scripts` 지정 |
| `event scripts cannot run on Ruby 4` | 보고된 위치의 코드를 RPG Maker에서 고친 뒤 다시 변환 |
| 변환 후 메뉴가 어긋나거나 움직임이 빠름 | `migration/script-report.txt`를 확인하고 `--widescreen`·`--high-refresh` 없이 다시 변환 |
| 비ASCII 텍스트 변환 거부 | 원본 데이터와 INI의 실제 인코딩을 각각 지정 |
| 기존 `Saves/` 폴더로 변환 거부 | 저장 형식을 먼저 확인. 폴더를 무작정 삭제하지 않기 |
