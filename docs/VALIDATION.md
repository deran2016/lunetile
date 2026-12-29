# 독립 저장소 분리 검증

## 2026-12-29 alpha.20 준비: 장치 복구·스트리밍·스크립트 호환·VX Ace 도구 (로컬, 커밋·게시 전)

변경 내용은 [alpha.20 릴리스 설명](releases/v0.1.0-alpha.20.md)에 있습니다. 아래 결과는 모두 다음 파일로 얻었습니다. 화면 확인만 예외이며 그 절에 적었습니다.

| 파일 | SHA-256 |
|---|---|
| `Lunetile.dll` | `a58d7b72d2f49567ed3187d5193c90a071f452a0ca986765a4e5dd0943cd2178` |
| `LunetileVXA.dll` | `294e5f1098cc35f6b460b79b4d8cbccad9393b823819442e5afd66ce413cf61d` |
| `rgssxp-ruby.exe` | `7b656d41538360c99c0452e6b433e12af573be64471ad2ece629478e8f7f2ae1` |
| `lunetile-studio.exe` | `1a184a23b46e211350a4e2a1e59f70c6177e7ba890c1143844fe60d032714d45` |
| `lunetile.exe` | `da203bdd4abddbd732ccdec65302e51d6b05d7136c0ae5d8cc9d40c067e7f239` |

### 자동 검사

| 명령 | 결과 |
|---|---|
| `scripts/build_runtime.ps1` | 성공 |
| `scripts/inspect_runtime.py` (XP·`--engine vxa`·`--engine helper`) | 통과 |
| `cargo +1.94.0 test --locked --manifest-path tools/studio/Cargo.toml` | 37 passed |
| `cargo +1.94.0 clippy … --all-targets -- -D warnings` | 경고 없음 |
| `scripts/verify_runtime.py build/alpha20-release-2 --mode release` | PASS, 505초, 게임 프로세스 117개. Python 단위 테스트 308개(건너뜀 없음), 흉내 낸 장치 손실, 소프트웨어 렌더러, VX Ace 매체·영상, 통신, 브라우저 포함. MMO 배포본 검사는 선택 항목이라 실행하지 않음 |
| `scripts/test_runtime_audio.py` | 통과. 긴 음악 스트리밍 포함 |
| `scripts/test_runtime_vxa.py … --stock` | 통과 |
| `scripts/test_converted_games.py` | 통과. 사용자 스크립트와 이벤트 Ruby가 있는 XP·VX Ace 게임을 원래 설정과 와이드·120Hz로 변환해 실행 |
| `scripts/test_runtime_order.py` | 원본 DLL과 순서 230개, 이벤트 33개 일치 |
| `scripts/test_runtime_graphics.py`, `test_runtime_graphics_extended.py` | 통과 |
| `scripts/test_example_server.py` | 90 passed |
| `scripts/collect_rust_notices.py --check` | 최신 |
| `cargo audit` 0.23.0 (도구·예제 서버) | `zbus`를 올린 뒤 취약점 0건. 관리 중단·철회 경고 5건은 GUI 라이브러리에 남아 있음 |

### 표시 성능

`scripts/benchmark_runtime_client.py … --baseline build/alpha19-baseline --profile render`로 alpha.19 DLL과 번갈아 세 번씩 쟀습니다. 120Hz에서 프레임당 CPU 시간(`total_ms` 평균)의 중앙값입니다.

| 엔진 | 장면 | alpha.19 | alpha.20 | 비율 |
|---|---|---|---|---|
| XP | 정지 | 0.405ms | 0.402ms | 0.99 |
| XP | 이동 | 0.408ms | 0.398ms | 0.98 |
| VX Ace | 정지 | 0.519ms | 0.523ms | 1.01 |
| VX Ace | 이동 | 0.522ms | 0.531ms | 1.02 |

GPU 시간 평균은 0.75~1.00배, 프레임당 할당 수는 같습니다. CPU p99는 1.00~1.08배로 흔들렸습니다. 표시 속도는 모든 120Hz 측정에서 119.9FPS 이상이었습니다. 화면에 실제로 나온 시점은 재지 않았습니다.

### 실패했다가 고친 검사

- 이 PC의 도구 세션에서 런타임 빌드가 `'verconf.bat'` 오류로 멈췄습니다. 그 세션에만 있던 환경 변수 `NoDefaultCurrentDirectoryInExePath`가 원인이며, 빌드 프로세스에서 빼면 성공합니다. 저장소의 빌드 스크립트는 바꾸지 않았습니다.
- VX Ace 타일맵을 지워도 `flash_data`용 비트맵이 남았습니다. 함께 지우도록 고치고 검사를 추가했습니다.
- `cargo audit`가 `zbus` 5.19.0의 `RUSTSEC-2026-0724`를 알렸습니다. Linux에서만 쓰는 의존성이라 Windows 도구에는 들어가지 않습니다. `Cargo.lock`에서 `zbus` 5.19.1과 `zbus_macros` 5.19.2로 올렸습니다.
- `test_runtime_order.py`에 변환한 게임을 넣어 한 번 실패했습니다. 이 검사는 원본 프로젝트를 받으므로 `template-xp` 복사본으로 다시 실행했습니다.

### 도구 화면

실제 창에서는 `zbus`를 올리기 전 빌드로 사용자 스크립트와 이벤트 코드가 있는 XP 게임의 검사 화면까지만 봤습니다. 동의하기 전에는 [바꾸기]가 꺼져 있었습니다. 나머지는 창 없이 화면을 그리고 단추 위치를 눌러 보는 테스트 `both_engines_convert_and_recover_by_clicking`으로 두 엔진에서 확인했습니다. 코드 위치 펼치기, 동의, 와이드·120Hz 경고, 변환, [설정 다시 맞추기], 영어 전환이 들어 있습니다. 이 테스트는 [게임 해 보기], [폴더 열기], [친구에게 보낼 파일 만들기]를 누르지 않습니다.

### 확인하지 않은 것

- 실제 드라이버 재시작으로 생기는 장치 손실
- 다른 PC와 실제 사용자 게임의 장시간 플레이
- GitHub Actions에서의 실행

## 2026-12-20 alpha.19 준비: 안정성·호환성·도구·CI (로컬, 커밋·게시 전)

변경 내용은 [alpha.19 릴리스 설명](releases/v0.1.0-alpha.19.md)에 있습니다. 아래 결과는 모두 다음 파일로 얻었습니다.

| 파일 | SHA-256 |
|---|---|
| `Lunetile.dll` | `43df64950cde3afb21c2686d9e7a0e831ab7bae941ff804ee0eab4c972f315b3` |
| `LunetileVXA.dll` | `e74deac993a50522046e305961e0a9ee06362deceb9edd8fda0a59ac33f07813` |
| `rgssxp-ruby.exe` | `c97d425f184553de4011ead84717b8e40de2538b730c7c793f0e4a53f633a001` |
| `lunetile-studio.exe` | `19fba5bfe27ef36086604c2b4fe16f98634113a65b2bdb8e2ca466ff2cf2d4e8` |
| `lunetile.exe` | `a5c027742457066bcee47415771562b09f28af5c90516b9ed79eb53cef084f85` |

### 자동 검사

| 명령 | 결과 |
|---|---|
| `scripts/build_runtime.ps1` | 성공 |
| `scripts/inspect_runtime.py` (XP·`--engine vxa`·`--engine helper`) | 통과 |
| `cargo +1.94.0 test --locked --manifest-path tools/studio/Cargo.toml` | 32 passed |
| `cargo +1.94.0 clippy … --all-targets -- -D warnings` | 경고 없음 |
| Python 단위 테스트 전체(네 묶음 동시 실행) | 287 tests OK, 건너뜀 없음 |
| `scripts/verify_runtime.py build/alpha19-release --mode release` | PASS, 390초, 게임 프로세스 102개. VX Ace 매체·영상 중 F12/종료, XP·VX Ace 통신 포함. MMO 배포본 검사와 장시간 성능 비교는 선택 항목이라 실행하지 않음 |
| `scripts/test_runtime_audio.py` | 통과 |
| `scripts/test_runtime_vxa.py … --stock` | 통과 |
| `scripts/test_runtime_order.py` | 원본 DLL과 230개 비교 일치 |
| `scripts/test_example_server.py` | 90 passed |
| `scripts/collect_rust_notices.py --check` | 최신 |
| `cargo audit` 0.23.0 (도구·예제 서버) | 취약점 0건. 관리 중단 알림(`ttf-parser`, `zbus_names`, `zvariant`)과 철회된 `owned_ttf_parser` 경고는 GUI 라이브러리에 남아 있음 |

`tests/runtime_compat_expected.txt`는 원본 `RGSS104E.dll`에서 기록한 값이며, `Win32API`·글꼴·Hash 동작 65개 항목이 일치합니다.

### 실패했다가 고친 검사

예제 서버의 `progression` 테스트가 여섯 번 중 여섯 번 다른 위치에서 `액세스가 거부되었습니다`(오류 5)로 실패했습니다. 계측으로 저장 파일의 마지막 교체(`MoveFileExW`)가 원인임을 확인했습니다. 다른 프로그램이 새 파일을 잠깐 여는 동안 교체하면 바로 실패했고, 운영 중인 서버에서도 저장 실패가 될 수 있었습니다. 약 0.5초 안에서 다시 시도하도록 고친 뒤 같은 테스트가 10회 연속 통과했습니다. 어떤 프로그램이 파일을 열었는지는 확인하지 않았습니다.

### 화면 확인

`template-xp` 복사본으로 그림 화면 도구를 실행해 창을 캡처하고 버튼을 눌렀습니다. 클릭은 창 메시지로 보냈습니다.

- `Game.rgssad`만 있는 게임: "바꿀 준비가 됐어요!"
- 이벤트 스크립트가 있는 게임: 맵·이벤트·페이지·명령 번호 네 곳을 표시
- RPG Maker XP가 `Game.ini`를 되돌린 변환본: [설정 다시 맞추기] 후 `Lunetile.dll`로 복구
- DLL이 다른 변환본: [Lunetile 바꾸기] 후 새 DLL로 교체하고 이전 파일을 `migration/runtime-backup/`에 보관
- [친구에게 보낼 파일 만들기] → 제외 목록에서 `manual.pdf` 선택 → 다시 만든 ZIP에 포함. 시험에서 바탕화면에 생긴 파일은 지웠습니다.

스크립트 오류 창과 `print` 대화 상자는 같은 소스의 이전 빌드에서 직접 확인했습니다.

### 확인하지 않은 것

- 새 GitHub Actions 작업(`checks.yml`, `audit.yml`)과 바뀐 `release.yml`은 로컬에서 문법과 정책만 검사했습니다. GitHub에서 실행하지 않았으며, `main`의 이전 빌드 실패 원인도 확정하지 못했습니다.
- 그래픽 장치가 멈췄을 때의 오류 경로는 실제 장치 손실로 시험하지 않았습니다.
- 실제 사용자 게임의 장시간 플레이와 다른 PC에서의 실행은 확인하지 않았습니다.

## 2026-12-05 Lunetile 도구 (Rust 단일 exe)

`tools/studio/`에 XP 변환·스크립트 검사·스크립트 동기화·배포 ZIP 만들기를 Rust로 옮겼습니다. 그림 화면 도구 `lunetile-studio.exe`(릴리스 이름 `Lunetile-Tools.exe`)와 명령줄 도구 `lunetile.exe`는 정적 CRT로 빌드했고, 둘 다 `VCRUNTIME140`·`MSVCP140`·`api-ms-win-crt-*`를 import하지 않습니다. `sync_scripts.py`·`check_scripts.py`·`package_game.py`는 지웠고, 해당 테스트는 `lunetile` CLI를 대상으로 바꿨습니다. VX Ace 변환과 런타임 검증 스크립트가 쓰는 `migrate_project.py`는 기준 구현으로 남겼습니다. 두 exe에는 버전 정보(제품 `Lunetile`, 회사 `Lunetile project`)와 manifest(`asInvoker`, Windows 10/11, PerMonitorV2, Common Controls 6)를 넣었습니다. 서명하지 않은 exe를 백신이 덜 의심하게 하려는 것이며, 코드 서명은 아직 없습니다. 이 PC는 Microsoft Defender가 꺼져 있어(AhnLab V3 사용) Defender 판정은 확인하지 않았습니다.

| 명령 | 결과 |
|---|---|
| `cargo test --locked --manifest-path tools/studio/Cargo.toml` | 23 passed |
| `cargo build --locked --release --manifest-path tools/studio/Cargo.toml -p lunetile -p lunetile-studio` | 성공 |
| `py -3.13 -X utf8 -B -m unittest discover -s tests` | 266 tests OK |
| `tests/test_studio_parity.py` | template-xp 기본·`--widescreen`·`--high-refresh`·둘 다·`--custom-scripts` 변환 결과 트리 전체가 Python과 바이트 단위로 같음, 거부 사례 메시지 같음 |

삭제 전 같은 비교로 검사 보고서 JSON, 스크립트 내보내기·가져오기 결과, 배포 ZIP 바이트와 보고서도 Python과 같음을 확인했습니다.

| 파일 | SHA-256 |
|---|---|
| `lunetile-studio.exe` | `897da48b54bf98b33a7cca63057a5504eef76204424fafb5cd2c29f18ab0a223` |
| `lunetile.exe` | `be0c7a0322f150aae68781ff3f8e51c36619774f2424a71fb9eec734bf611779` |
| 내장한 `Lunetile.dll` | `ea2d6b78ef0ba8fd98a40d65e3a2319614aa2565b89d2f6a93148549b3847373` |
| 내장한 `rgssxp-ruby.exe` | `59a04d7eb75a5ee77db88572254f5ad2166fb516f5739e258d9a2bc6a22e38a5` |

수동 확인: 그림 화면에서 template-xp 복사본을 열어 검사(초록) → 바꾸기 → 완료 화면까지 진행했습니다. [친구에게 보낼 파일 만들기]는 실제 바탕화면에 파일을 만들므로 화면에서는 누르지 않았고, ZIP 결과는 위 비교로만 확인했습니다. VC++ 재배포 패키지가 없는 PC, Windows Sandbox, 전체 `package_template.py` 실행(CI에서 수행)은 아직 확인하지 않았습니다.

## 2026-12-05 정적 CRT: Visual C++ x86 런타임 설치 불필요

`Lunetile.dll`·`LunetileVXA.dll`·`rgssxp-ruby.exe`를 정적 MSVC CRT(`/MT`)로 빌드합니다. 변환한 게임을 하는 사람과 앞으로 나올 GUI 도구 모두 Microsoft Visual C++ x86 재배포 패키지를 설치할 필요가 없습니다.

- CMake: `CMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded`(하위 프로젝트도 `CMP0091` NEW)와 런타임·zlib·libogg·libvorbis·theora 대상별 `MSVC_RUNTIME_LIBRARY`. 생성된 vcxproj 96개 항목이 모두 `MultiThreaded`입니다. 세 출력물은 `msvcrt.lib`·`msvcprt.lib`·`vcruntime.lib`·`ucrt.lib`를 제외하고 `/WX:4098,4217,4286`로 링크합니다. DLL CRT로 빌드된 객체가 섞이면 링크가 실패합니다. 별도 `/MD` 객체로 확인한 결과 `LNK4217` 다음 `LNK1218`로 실패했습니다(옵션이 없으면 경고만 내고 성공).
- Ruby: `scripts/build_runtime_ruby.ps1`이 `RUNTIMEFLAG=-MT`로 빌드하고 `runtime-crt.txt`를 기록합니다. CRT 표시가 다르면 이전 빌드 폴더를 지우고 다시 빌드합니다. 정적 라이브러리 지시문은 `/DEFAULTLIB:LIBCMT`만 사용합니다.
- Ruby 패치 `msvc32-static-crt-pioinfo`(`win32/win32.c`, `ruby.lock.json`에 원본·수정 해시 기록): Ruby는 `ucrtbase.dll`의 `_isatty`를 분석해 `__pioinfo`를 찾습니다. 정적 CRT에서는 이 표가 모듈 자신의 파일 표와 달라 파일 기술자가 어긋납니다. `_DLL`이 없을 때는 링커 별칭으로 정적 UCRT의 `___pioinfo`를 직접 사용합니다. `package_runtime.py`는 각 패치를 `ruby-<id>.patch`로 내보냅니다.
- `scripts/inspect_runtime.py`: `VCRUNTIME140*`·`MSVCP140*`·`api-ms-win-crt-*` import가 있으면 실패합니다. `--engine helper`로 `rgssxp-ruby.exe`도 검사합니다. `package_runtime.py`는 helper를 검사하고, `xp_entry.rb`를 포함하며, README에서 Visual C++ 런타임 요구 사항을 뺐습니다.

자동 검사:

```powershell
powershell -NoProfile -File scripts/build_runtime.ps1 -BaseRuby "C:\msys64\usr\bin\ruby.exe"   # Ruby 3.4.10 x86_64-cygwin bootstrap
python -B scripts/inspect_runtime.py build/runtime-native/bin/Release/Lunetile.dll
python -B scripts/inspect_runtime.py build/runtime-native/bin/Release/LunetileVXA.dll --engine vxa
python -B scripts/inspect_runtime.py build/runtime-native/bin/Release/rgssxp-ruby.exe --engine helper
py -3.13 -X utf8 -B -m unittest discover -s tests -v
py -3.13 -X utf8 -B scripts/verify_ci.py build/ci-static-crt-20261205
```

- 세 바이너리 모두 검사 통과. DLL import는 시스템 DLL(`KERNEL32`·`USER32`·`d3d11`·`XAudio2_9`·`MFPlat` 등)만 있고 helper는 `USER32`·`ADVAPI32`·`SHELL32`·`WS2_32`·`imagehlp`·`bcrypt`·`KERNEL32`만 있습니다. 이전 `/MD` DLL `6014a986…`은 새 검사에서 `MSVCP140.dll`·`VCRUNTIME140.dll`·`api-ms-win-crt-*`로 거부됩니다.
- Python 3.13 단위 검사 263개 통과(새 `tests/test_static_crt.py` 8개: 이름 판정, 합성 PE32 import 표, x86 확인, 패치 잠금·왕복·모호 문맥, 실제 빌드 import). `verify_ci.py` 통과: unit·interpreter·display-geometry·launcher·network.
- helper에서 `IO.pipe`, 파일 쓰기·크기, `NUL` 열기·`tty?`, `IO.popen`, `4.0.7|4|CP949|Windows-31J` 확인.
- XP DLL `ea2d6b78ef0b…` (SHA-256 `EA2D6B78EF0BA8FD98A40D65E3A2319614AA2565B89D2F6A93148549B3847373`), VXA DLL `B219921819A7323AE841663ECA9CE4352AA005C9718E926E01FB7E441B1EE52A`, `rgssxp-ruby.exe` `59A04D7EB75A5EE77DB88572254F5AD2166FB516F5739E258D9A2BC6A22E38A5`.

실제 실행: `migrate_project.py template-xp build/static-crt-template-20261205`(90개 스크립트 검증) 후 변환본 `Game.exe`를 시작했습니다. 타이틀 화면이 그려졌고 10초 넘게 실행되었습니다. 프로세스에는 `Lunetile.dll`이 로드되었고 `vcruntime140*`·`msvcp140*`는 없었습니다(`ucrtbase.dll`은 Windows 구성 요소로 로드됨). `rgssxp.log`는 Ruby 초기화만 기록했습니다. Visual C++ 재배포 패키지를 제거한 PC, VX Ace 변환본, 키 입력 플레이, 저장·불러오기는 확인하지 않았습니다. 이 PC에는 재배포 패키지가 설치되어 있어 실행 성공만으로 설치 불필요가 증명되지는 않습니다. 근거는 import 검사와 로드된 모듈 목록입니다.

## 2026-11-18 XP 편집기 저장 후 Library 자동 복원

RPG Maker XP 편집기는 저장할 때 `Game.ini`를 `Library=RGSS104E.dll`로 바꾸고 원본 DLL을 복사합니다. VX Ace의 `vxa_entry.rb`와 같은 방식으로 XP 진입 코드 `src/runtime/xp_entry.rb`를 추가했습니다.

- 변환기는 진입 코드를 첫 기본 스크립트 `Game_Temp` 앞에 넣습니다. `Game_Temp`는 어떤 변환 규칙도 받지 않아 원본 Ruby 1.8이 그대로 해석할 수 있고, 뒤의 변환된 스크립트보다 먼저 실행됩니다. 진입 코드는 Ruby 1.8 문법만 사용합니다.
- 원본 엔진에서만(`RGSSXP` 미정의) `GetModuleFileNameW`로 실행 파일 경로를 얻어 같은 이름의 INI에 `WritePrivateProfileStringW`로 `Library=Lunetile.dll`을 쓰고, 다시 읽어 일치할 때만 `ShellExecuteW`로 `debug`·`btest` 인자를 유지해 재실행합니다. 불일치 시 재실행 반복 대신 오류를 냅니다.
- 이전 변환본용 `lunetile-xp-editor-fix.zip`(진입 코드와 안내문)을 릴리스 자산에 추가했습니다. 맨 위에 수동 추가한 항목은 사용자 스크립트 감사 대상에서 제외합니다.
- 검사: `tests/test_xp_editor_fix.py` 5개(Win32API 대역으로 일반·debug·btest·Lunetile 무동작·DLL 없음·쓰기 실패·재확인 불일치·실행 실패, Ruby 1.9 문법 금지, 변환 주입, 감사 제외, ZIP 구성). Python 단위 검사 224개 통과, `verify_runtime.py --mode quick --all` 통과(159.54초, 35개 프로세스).
- 실제 원본 실행: template-xp 변환본에 로컬 `RGSS104E.dll`을 두고 `Library=RGSS104E.dll`로 바꾼 뒤 `Game.exe`, `Game.exe debug`, `Game.exe btest`를 실행했습니다. 세 경우 모두 `Game.ini`가 `Library=Lunetile.dll`로 복원되고, 원래 프로세스는 종료 코드 0으로 끝났으며, 같은 인자로 재실행된 프로세스가 `Lunetile.dll`을 로드했습니다. btest 재실행본은 템플릿에 전투 테스트 데이터가 없어 곧 종료되며, Lunetile로 직접 실행해도 같습니다.
- XP DLL `6014a986f5a5…` (SHA-256 `6014A986F5A5605449443C7B090E129F8601D37267C81F24616B6DB3E679220B`).

RPG Maker XP 편집기에서 직접 저장·테스트 플레이하는 과정은 자동화하지 않았습니다. 원본 DLL은 로컬 검사에만 사용했고 저장소·배포물에 포함하지 않습니다.

## 2026-11-18 XP 사용자 스크립트 호환 (alpha.16 제보)

alpha.16에서 변환 후 사용자 스크립트를 다시 넣은 XP 프로젝트(1280×720·stock120)가 두 원인으로 멈췄습니다. 8방향 이동 스크립트의 Ruby 1.8 호출 `$game_map.valid? (x, y)`는 Ruby 4 구문 오류였고, AMS가 저장 끝에 붙이는 `$ams` Marshal 객체는 `Comfort.validate_xp`가 `Trailing XP save data`로 거부했습니다.

- 런타임: 구문 오류가 난 줄에서만 괄호 앞 공백을 제거해 다시 평가하고 `rgssxp.log`에 기록합니다. 저장 검증은 기본 12개 객체 뒤 최대 32개의 완전한 Marshal 객체를 허용합니다. 와이드 화면·stock120에서 사용자 스크립트가 보정된 기본 메서드를 별칭 없이 재정의하면 메서드별 경고를 남깁니다.
- 변환기: `--custom-scripts`는 마지막 기본 스크립트와 `Main` 사이 사용자 스크립트를 바이트 그대로 복사하고, 런타임 구문 보정 후 컴파일되는지 검사합니다. `--widescreen`·`--high-refresh`와 함께 쓸 수 없습니다.
- XP DLL `a44e065f5c644c4a…` (SHA-256 `A44E065F5C644C4ABC7011148146F2C952ABFC85C3149344780178A06316948B`). Python 3.13 단위 검사 219개(새 `tests/test_custom_scripts.py` 7개 포함) 통과, `scripts/test_runtime_comfort.py` XP/VXA 통과(AMS형 추가 객체 저장·자동 저장·복구 포함).
- 제보 프로젝트 3(변환 후 스크립트 추가) 복사본에 새 DLL을 넣고 Main 앞 자동 탐침으로 확인: 부팅, 8방향 `passable?`, AMS 메시지 창, 수동 저장·불러오기, 자동 저장·복구 시 `$ams` 유지. 제보 프로젝트 1은 기본 `Spriteset_Map`(파노라마 `/4`)이 수정되어 변환기가 거부하며, 해당 항목만 기본으로 되돌린 복사본은 `--custom-scripts` 변환·부팅에 성공했습니다.

후속 수정: AMS 메시지가 보이지 않고 창이 오른쪽으로 밀렸습니다. Ruby로 구현한 `Window`·`Sprite`·`Plane`·`Viewport`·`Tilemap`이 `@x`·`@y`·`@opacity` 등을 내부 상태로 써서, 같은 이름을 쓰는 사용자 하위 클래스와 충돌했기 때문입니다. 원본 RGSS는 이 상태를 네이티브에 둡니다. 내부 변수를 `@__` 접두사로 옮기고(XP·VXA), `tests/runtime_display_commands.rb`에 하위 클래스 회귀 검사를 추가했습니다. XP DLL `b51563c06b8b…`, `verify_runtime.py --mode quick --all` 통과(161.72초, 35개 프로세스), Python 219개 통과. 변환본 실행 추적에서 창 x가 0으로 유지되고 `테스트` 문자가 그려지는 것을 확인했습니다.

실제 키 입력 플레이, 화면 배치, 사용자 스크립트의 120Hz 진행 속도는 확인하지 않았습니다. AMS의 `\Z[n]`·`\Color[n]`·`\T[...]`는 자기 문자열을 `gsub` 블록 안에서 바꿔 원본 RGSS에서도 `string modified` 오류가 나므로 변경하지 않았습니다.

## 2026-10-26 XP·VXA 검증 시간 단축

런타임 소스·DLL을 유지하고 공통 검증기의 기본값을 `quick`으로 바꿨습니다. `release`는 실제 저장/재시작·F12·창·관련 브라우저/MMO·새 ZIP 실행을 추가하며, 개선율 증명용 기존 정밀 비교는 `performance`에 남겼습니다. [명령·재사용 정책·실측 결과](VERIFICATION.md)를 참고하세요.

- 동일 PC, 빌드 제외 전체 시간: 두 엔진/브라우저 포함 quick **148.297초**, 격리 MMO까지 포함한 release **286.235초**. 각각 3분/5분 목표 충족. 전체 게임 실행은 27/85개이며 GUI/GPU 검사는 순차 실행했습니다.
- 후보 출력 측정 구간은 **52.003초·10개 프로세스**. 같은 DLL을 사용했던 기존 정밀 비교의 1,000.017초·44개 프로세스와 검증 강도는 다릅니다. 40/60FPS도 각 3초 별도 확인했습니다.
- 최종 Python 200개, 두 엔진 ABI·결정적 검사·순수 로직·실행·저장 재시작·F12·창/전체 화면, 브라우저, 격리 MMO 두 클라이언트, ZIP CRC/새 폴더 실행 통과. ABI/결정적 결과 4건의 실제 재사용은 게임 실행 0회로 확인했습니다.
- 짧은 동일 DLL 실행의 런타임 해시 계산 55→3회. XP `a299b69c138a…`/VXA `5bc7df0691e4…`, 런타임 소스, 원본·개인 파일 178개와 기존 네 인자 상세 검증기의 원시 바이트를 보존했습니다.
- 초기 fixture/포커스 실패와 JSON 환경 비교 실패를 보존하고 최종 합격과 구분했습니다. 로컬 진단은 `build/validation-delivery-20261026/summary.json`에 있습니다.

새 정밀 성능 비교·원격 CI 실행·푸시/릴리스는 하지 않았습니다. 태그 CI 재사용은 오프라인 성공/거부 fixture로 검사했습니다. 짧은 합격은 장시간 안정성·정밀 개선율·물리 화면 FPS를 보증하지 않습니다. 아래는 이전 검증 기록입니다.

## 2026-10-25 XP·VXA 게임 내부 브라우저

WebView2 패널을 공통 내장했습니다. Ruby `Lunetile::Browser`로 HTTP/HTTPS·프로젝트 `Web/` HTML을 표시하고 위치/크기/포커스/수명을 제어합니다. 게임 진행을 유지하면서 브라우저 포커스 중 게임 입력을 차단합니다. [API·성능 수치·검증 범위](BROWSER.md)를 참고하세요.

- 최종 XP `a299b69c138a…`, VXA `5bc7df0691e4…`; 기존 이름·x86 exports/ordinal·저장 형식 유지.
- 동일 스크립트·전경 HWND 44회 비교: 미사용 전체 평균 최대 +0.19%/p95 -0.45%, 120 설정 후보 최소 119.933FPS/로직 119.997–120.000Hz/누락 최대 0.0556%. 열린 자체 HTML과 40/60 설정 포함.
- Python 177개, XP/VXA 원본 실행기 브라우저 조작/수명/프로필 분리/오류 분기, 기존 게임·저장 재실행·속도·창/전체 화면 및 격리 MMO 두 클라이언트 회귀 통과. 실제 입력 수정 전 첫 실패와 중단·대체 실행을 보존.
- 원본·개인 파일 178개 해시 유지. 로컬 전달 폴더 `build/browser-delivery-final-20261025/`; 엔진별 오프라인 예제·진단·DLL·SHA-256 제공. 원격 게시 없음.

검사는 소유한 게임 창의 논리/확정 Unicode 입력과 합성 DPI 메시지 기준입니다. 실제 IME 조합·혼합 DPI 모니터·물리 표시 FPS·임의 사이트/장기 내구성은 확인하지 않았습니다. 아래는 이전 검증 기록입니다.

## 2026-10-25 XP·VXA 배포 템플릿 기본 스크립트

현재 DLL(XP `2e4093fb…`, VXA `6b57754d…`)을 기준·후보·최종 패키지에서 동일하게 사용했습니다. 원본 템플릿과 일반 변환기/MMO 패키지는 유지하고, 템플릿 패키저의 Main 앞에 캐릭터 표시·이동/이벤트 좌표 조회/VXA 저장 미리보기 보조 코드만 추가합니다. [구현·완료 기준·상세 결과](STOCK_SCRIPT_PERFORMANCE.md)를 참고하세요.

- 정식 CPU 200회 워밍업·1,500회×3쌍: 300/1,000개 정지 캐릭터 평균 XP 약 40%, VXA 40–45%, 할당 XP 약 80%/VXA 46% 감소. 분산 조회 평균 약 91–99%, 자율 이동 평균 약 57–94% 감소. 밀집/이동·효과/작은 부하 조건도 통과.
- VXA 300이벤트/16슬롯 창 생성 290.180→130.543ms(55.0% 감소), 전체 본문 검증 읽기 32→16회. 정상·빈·손상·Import·파일 교체·예외 정리 검사 통과.
- 실제 기본 맵 정지/이동 30초×3쌍 및 40/60FPS 각 10초 통과. 후보 120 설정 최소 출력 XP 119.933FPS/VXA 119.864FPS, 최대 누락 0.0556%/0.1111%, 로직 약 120Hz. 전체 처리 평균·p95 퇴행 없음. 출력은 Present 제출이며 물리 스캔아웃이 아닙니다.
- Python 172개, 상태 엔진별 51건과 전체 화면 픽셀 XP 15건/VXA 16건 동등성, 경계/루프/강제 이동·Script 우회·속도·저장/새 프로세스 불러오기·창/전체 화면·x86/exports·격리 MMO 두 클라이언트 검사 통과.
- 최종 ZIP 새 폴더 압축 해제 후 원본 실행기의 타이틀/맵/메뉴/F12/종료 확인. 원본 RGSS DLL 없음, 실제 동일 DLL 로드와 입력 파일 보존 확인. XP 90개/VXA 126개 ID·이름·순서 유지, 비 Main 89/125개 원시 바이트 동일. 원본·개인 파일 178개 및 네이티브/일반 변환 소스 75개 해시 유지.

초기 성능 미달과 fixture 실패를 보존해 최종 결과와 구분했습니다. 결과는 `build/stock-script-delivery-20261025/`의 전체 템플릿/진단 ZIP이며 DLL 교체 ZIP·기존 게임 패치·원격 푸시/릴리스는 만들지 않았습니다. 임의 플러그인·물리 IME/스캔아웃·장기 내구성은 검증하지 않았습니다. 아래는 이전 네이티브 최적화의 기록입니다.

## 2026-10-25 XP 타일 제출 배치 / XP·VXA 문자 합성

최종 XP SHA-256은 `2e4093fb47a681b96399a09b5ce2d86544421a3cc89a6d4aa4b4d842af85cab1`, VXA는 `6b57754d6149eac9942963a81ec4293bd830e550b2fc0a754df3458251360bad`입니다. 비교 기준은 XP `70657997…`, VXA `5ed9896b…`이며 해당 소스/미추적 파일도 먼저 보존했습니다. 자세한 구현·기준·실패 이력·최종 수치는 [SUBMIT_TEXT_PERFORMANCE.md](SUBMIT_TEXT_PERFORMANCE.md)에 있습니다.

- XP 정지/이동 타일 Draw 984→1회, Present 전 평균 약 88%, 생성+해석+제출 평균 약 37–39% 감소.
- 반복 문자 평균 XP 34.2%, VXA 47.1%, VXA 반복 할당 71.9% 감소. 고유/압축/효과 없는 문자 평균·p95 조건 통과.
- 정지/이동 각 30초×3쌍 교대 비교 및 40/60FPS 각 10초 검사 통과. 최종 120FPS 후보 구간 출력/로직 최소 119.996, 누락 0%. VXA 정지 p95 +4.80%로 허용치 5% 이내이나 여유가 작습니다.
- Python 167개, 네이티브 보조 3개, XP/VXA 실행·저장/새 프로세스 불러오기·속도·F12·기본/와이드 창 크기/전체 화면·x86/모든 exports 이름과 ordinal 검사 통과.
- XP 기존 타일 38건+추가 혼합 배치 6건, VXA 224건, 문자 엔진별 301건 전체 픽셀 비교 통과. 사용자 훅·GC 압축·부분 업로드·LRU/버퍼 제한 검사 포함.
- 격리 MMO 네이티브 두 클라이언트 이동/전투/재접속과 GUI 두 클라이언트 한글 확정 입력/채팅·드래그·전투 통과. 원본/개인 파일 178개 해시 유지.

중간 후보의 성능 실패는 보존했으며 최종 후보와 구분합니다. 실제 물리 IME 조합·스캔아웃·장기 내구성·모든 PC/플러그인 호환성은 검증하지 않았습니다. 원격 푸시·릴리스·CI 실행은 하지 않았습니다. 결과 폴더는 `build/submit-text-delivery-20261025/`입니다. 아래 과거 기록은 당시 DLL에 대한 증거입니다.

### 교체 ZIP 실행 확인

새 폴더에 alpha.14 전체 템플릿 ZIP을 압축 해제하고 이번 교체 ZIP의 DLL만 적용했습니다. 두 엔진에서 원본 RGSS DLL 없이 타이틀→맵→메뉴→F12 타이틀 복귀→정상 종료를 확인했습니다. 엔진별 프로젝트 입력 29개의 해시는 DLL 교체 전후 같았습니다. 타이틀/맵/메뉴/리셋 캡처 8장을 직접 검토했습니다. 캡처의 색상 표현은 이전 검증본과 같았으며 원본 RGSS와의 색상 일치 인증은 아닙니다. 원본/개인 파일 178개 해시를 전달 직전에도 다시 확인했습니다.

교체 ZIP 두 개의 DLL은 성능/회귀 검사에 사용한 해시와 정확히 같습니다. 모든 ZIP CRC와 소스 해시 목록을 검증했습니다. 진단 ZIP에는 전후 해시, 세 성능 보고서, 픽셀/배치/사용자 훅 결과, LRU/업로드 검사 결과, 압축 해제 실행 결과와 중간 실패 보고서 5개를 포함합니다. 원본 RGSS DLL·프로젝트 데이터·개인 저장·로그·프로필은 포함하지 않습니다. 최종 런타임/게임 및 MMO 스크립트·서버·프로토콜은 측정 이후 변경하지 않았고 원격 게시도 하지 않았습니다.

## XP 타일 캐시·VXA 타일 해석 경량화 (2026-10-25, 로컬 미게시)

alpha.14 `cba5c888`를 다시 빌드한 두 DLL과 후보를 같은 PC에서 번갈아 정지/이동 각각 30초×3쌍 비교했습니다. 엔진별 완료 기준과 일반 표시 객체/반복 무효화의 퇴행 기준을 모두 통과했습니다. [구현·전체 수치·해시](TILE_CLIENT_PERFORMANCE.md)를 참고하세요.

| 장면 | 생성+해석 평균 이전→후보 | 전체 평균 이전→후보 | 할당/출력 이전→후보 |
|---|---:|---:|---:|
| XP 정지 | 4.195→0.307ms | 4.419→0.546ms | 6,329→561 |
| XP 이동 | 4.224→0.306ms | 4.451→0.543ms | 6,335→567 |
| VXA 정지 | 0.575→0.394ms | 0.687→0.478ms | 678→688 |
| VXA 이동 | 0.575→0.414ms | 0.690→0.496ms | 737→747 |

VXA 해석은 정지 50.9%/이동 45.9% 감소했습니다. 타일 중간 예약 공간은 629,760→141,696바이트(77.5% 감소), 실제 사용량은 36바이트였습니다. 120 설정 최소 출력은 XP 119.998FPS/VXA 119.997FPS, 로직 119–121Hz, 누락 0%였습니다. 40/60 설정에서도 정지/이동 각각 10초의 출력과 로직 조건을 통과했습니다. 전체 p95와 할당 조건도 통과했습니다. GPU는 CPU 합계에 포함하지 않았고 제출 시간에는 Present 대기가 포함됩니다.

실제 수행한 검사는 다음과 같습니다.

- Python 164개와 네이티브 표시 기하/방향/텍스트 입력 검사 통과.
- XP 원본 실행기 28개 시나리오 및 보강 타일 시나리오 통과. 독립 alpha.14 생성기와 38건 전체 픽셀 비교, 48형상×7슬롯, 애니메이션/단일 행, 음수/작은 맵 반복, 우선순위/플래시 깊이 1000 충돌과 Sprite 순서를 확인.
- XP 동일값 쓰기/단일 셀/새 행·열/오버플로/공유 Table/복사·크기·교체/사용자 훅/Bitmap 교체·수정·해제·회수/GC 압축/반환 배열 보존과 32MiB/100,000개 경계를 확인. XP F12 후 옛 캐시와 배치는 사용할 수 없고 새 타일이 출력됨을 확인.
- VXA 기존 기하 25,600건씩(기준/네이티브)과 전체 픽셀 224건(15+200+교대 텍스처/혼합 9건), A1–E/테이블/그림자/상층/클리핑/전환, 변경·해제·GC·F12 및 인스턴스 0/1/1024/1025/4096/4097/100,000 경계 통과.
- 두 엔진의 x86와 모든 export 이름/ordinal이 기준 DLL과 동일함을 확인. 저장 왕복과 별도 프로세스 불러오기, 이동·대기·타이머 속도, 기본/1280×720 창 크기 변경·최대화·복원·전체 화면과 표시 픽셀 검사 통과.
- Ruby 렌더링 훅에서 명령 배열을 변경하고 GC 압축을 실행하는 검사 통과. 해제된 Bitmap은 전체 해석이 끝난 뒤 GPU 제출 전에 오류 처리하며 출력 시퀀스가 늘지 않음을 확인.
- 현재 MMO 패키지의 별도 복사본에서 로컬 TCP 6개 시나리오와 실제 XP 클라이언트 2개의 이동·전투·재접속 검사, 별도 2개 GUI 창의 한글 확정 입력·상대 채팅·창 드래그·전투 검사 통과. 이동 최초 실패는 발생하지 않았으며 재시도로 바꾸지 않음.
- 원본 템플릿·개인 저장·MMO 프로필·기존 example 문서 변경을 포함한 178개 입력 파일의 전후 해시 동일.

원격 CI/푸시/릴리스는 실행하지 않았습니다. GUI 입력은 격리 창의 논리 입력과 WM_CHAR 확정 한글이며 물리 IME 조합 검증이 아닙니다. 물리 스캔아웃·장기 내구성·모든 플러그인/PC의 120FPS는 인증하지 않습니다. 새 ZIP의 CRC/동일 DLL 및 압축 해제 실행 결과는 로컬 전달 폴더의 진단 자료에 함께 기록합니다.

### 교체 ZIP 실행 확인

새 폴더에 alpha.14의 전체 템플릿 ZIP을 풀고 교체 ZIP에서 DLL만 적용한 뒤 원본 실행기로 타이틀→맵→메뉴→F12 타이틀 복귀→정상 종료를 두 엔진 모두 확인했습니다. XP 29개/VXA 29개 프로젝트 입력 파일의 해시가 DLL 교체 전후 같고 원본 RGSS DLL은 없었습니다. 창 캡처를 직접 검토했습니다. 초기 GetDC(window)의 색상 집합 비교로 메뉴 전환을 확인하지 못한 로그는 남겼고, 최종 검사는 전경 포커스/순서 있는 실제 화면 픽셀/창 캡처로 확인했습니다. 런타임 코드는 이 검사 중 변경하지 않았습니다.

## XP·VXA 공용 표시 객체·문자 경로 (2026-10-25)

기준은 변경 전 HEAD `1659097593a7dff4af7b983260cf9a3369e9acd0`를 다시 빌드한 DLL입니다. 원본 템플릿·저장·MMO 프로필과 서버/프로토콜/클라이언트 스크립트 패키지를 변경하지 않습니다. 구현과 재현 명령은 [CLIENT_PERFORMANCE.md](CLIENT_PERFORMANCE.md)를 참고하세요.

| CPU 격리 부하 | 이전 평균 | 후보 평균 | 감소 |
|---|---:|---:|---:|
| XP 1,000 Sprite / 1 viewport | 6.887ms | 1.681ms | 75.6% |
| XP 1,000 Sprite / 32 viewports | 9.123ms | 1.762ms | 80.7% |
| VXA 1,000 Sprite / 1 viewport | 7.122ms | 1.799ms | 74.7% |
| VXA 1,000 Sprite / 32 viewports | 9.328ms | 1.903ms | 79.6% |
| XP 반복 문자열 | 0.195ms | 0.034ms | 82.7% |
| VXA 반복 문자열 / 기본 테두리 | 1.006ms | 0.190ms | 81.1% |

- CPU 비교: 두 엔진에서 0/100/300/1,000 Sprite × 1/8/32 뷰포트 및 반복/고유 문자열을 각각 3쌍 번갈아 실행했습니다. 300/1,000 Sprite의 모든 조합에서 평균 25%·할당 30% 감소 및 p95 증가 5% 이하 기준을 통과했습니다. 1,000 Sprite의 할당은 약 76–79% 감소했습니다. 고유 문자열 XP 평균은 4.0%, p95는 7.6% 증가하여 증가 10% 이하 기준을 통과했습니다. VXA 고유 문자열은 테두리와 본문이 같은 마스크를 공유하여 평균 63.8% 감소했습니다. 근거: `build/runtime-shared-guard-micro/summary.json`. 합성 부하의 개선율을 실제 게임 전체의 개선율로 해석하지 않습니다.
- 실제 출력 프레임 할당: 생성→네이티브 해석→D3D 제출을 매번 수행한 별도 12개 조합에서도 30% 감소 기준을 통과했습니다. 300 Sprite는 프레임당 1,524–1,803→366–583개, 1,000 Sprite는 5,024–5,303→1,066–1,283개였습니다. 두 엔진의 1/8/32 뷰포트 결과가 같으며 생성 단계만의 측정과 구분합니다. 근거: `build/runtime-shared-guard-output-allocation/summary.json`.
- 기본 맵: 두 엔진 각각 1280×720, 정지/왕복 이동 각 30초×3쌍과 후보 40/60FPS 각 10초를 실행했습니다(총 32개 실행). 후보 120 설정의 최소 출력은 XP 119.967FPS, VXA 119.997FPS였고 로직은 119–121Hz, 최대 누락률은 XP 0.0278%, VXA 0%였습니다. 40/60 설정도 목표 출력과 약 120Hz 로직을 유지했습니다. 근거: `build/runtime-shared-guard-render/summary.json`. 생성/해석/제출은 동일 프레임에서 합산하고 GPU는 유효한 고유 시퀀스만 별도로 집계했습니다. 모니터 명목 설정은 280Hz이며, FPS는 성공한 DXGI Present 제출 수입니다. 물리적 스캔아웃은 측정하지 않았습니다.
- 정확성: 두 엔진 각각 이전 DLL과 글자 전체 픽셀/측정 크기 45건, 기존 표시 경로와 명령/전체 픽셀 3건이 일치했습니다. 한글/영문/일본어·NUL·대체 글꼴·굵기/기울임·색/투명도·압축/클리핑/정렬·VXA 테두리/그림자를 포함합니다. 동일 z/y 순서, 숨김/해제, 뷰포트 동일성/소속 변경, 사용자 quad/subclass/singleton 훅, GC 압축과 이전 명령 배열 보존도 통과했습니다. 네이티브 객체 검사 헬퍼는 nil/true/false/정수/심볼 즉시 값을 객체 헤더 접근 전에 거부하며 해당 회귀도 포함했습니다. VXA의 기존 형상 비교 각 25,600건과 타일 전체 픽셀 224건, 캐시 변경/경계/배치/전환 회귀도 유지했습니다.
- 캐시/업로드: 128개 및 4MiB LRU, 긴 문자열/큰 마스크 우회, 키 변경, Bitmap 회수, F12·DPI·환경 메시지·프로젝트 글꼴 등록 변경을 통과했습니다. 바이트 예산 부하의 캐시는 3,949,297바이트였으며 고유 문자열 1,000개 뒤 GDI 핸들은 두 엔진 모두 15→15였습니다. 640×480의 전체 1,228,800바이트 대신 작은 글자 추가는 1,144바이트, VXA 테두리/그림자는 1,440/1,288바이트만 업로드했습니다. 전체 clear는 전체 업로드를 유지했습니다.
- 메모리 단회 진단: 300 Sprite/32 뷰포트와 고유 문자열 300개 후 캐시는 XP 550,656바이트, VXA 654,336바이트였습니다. 후보의 마지막 프로세스 private 메모리는 기준보다 각각 약 432KiB/840KiB 높았습니다. Ruby/드라이버 할당자를 포함하는 스냅샷이며 RAM 감소를 주장하지 않습니다. GC·할당·working set 원시 결과는 `build/runtime-shared-guard-regression/memory/summary.json`에 있습니다.
- 실행 회귀: Python 160개, Ruby GC/Marshal/Fiber, 화면 기하·방향/텍스트 입력 네이티브 프로브, 두 DLL PE32/x86/exports가 통과했습니다. XP 실행기 25개 검사(`build/runtime-shared-guard-regression/xp/summary.json`), VXA 기본/와이드·타이틀/메뉴/전투·저장/프로세스 재시작·F12·40/60/120FPS 이동 검사(`build/runtime-shared-guard-regression/vxa/summary.json`)와 창 크기/최대화/전체 화면 표시 픽셀 검사가 통과했습니다.
- MMO: 원본 계정·프로필을 제외한 복사본에서 첫 네트워크/두 실제 XP 클라이언트 검사에 통과했습니다. 이동·상대 복제·한글 채팅·재접속·저장 지속을 확인했으며 기존 간헐적 대각선 이동 오류는 발생하지 않았습니다. GUI 두 창에서는 한글 확정 문자 입력·상대 수신·창 드래그·전투 피해를 확인했습니다. 확정 문자는 WM_CHAR로 주입했으며 물리 키보드 IME 조합 검증과 구분합니다. 원시 근거: `build/runtime-shared-guard-regression/mmo-native/summary.json`, `build/runtime-shared-guard-regression/mmo-gui/gui-summary.json`.
- 검사 도구 수정 기록: 첫 환경 메시지 검사는 바뀌는 active HWND를 다시 조회했고, 첫 GUI 열거는 숨겨진 보조 창도 선택했습니다. 최초 실패를 `build/runtime-shared-regression/`에 보존했습니다. 소유 게임 창을 고정/필터한 뒤 동일 DLL로 전체 회귀를 다시 통과했습니다. MMO 이동 실패를 재시도 성공으로 대체한 기록은 없습니다.

| DLL | 기준 SHA-256 | 후보 SHA-256 |
|---|---|---|
| XP | `9383c96c2b687e13e71ac65eea6567473247e81a843bd2a9034b72669973001e` | `72ccc1cf5c775fc1a3558122f6629be580ffdb6c01d0f79d8a5574874d52d65d` |
| VXA | `d27edf99433bb47ce7641bb6e8fafc4456afde35dfa786f1a5d66e7f44cf753b` | `6ad4492f9c11b99045c88280c6a984121a550bfa355c6e5b60432b2e9ffe3382` |

배포: `build/client-performance-release-20261025-final/`의 두 DLL, `lunetile-xp-speed-fix.zip`, `lunetile-vxa-speed-fix.zip`, 공용 진단 ZIP과 `SHA256SUMS.txt`입니다. ZIP CRC·DLL 해시·Data/Saves/INI 미포함을 확인했습니다. 별도 변환본에 압축 해제 후 데이터·INI 해시를 보존했고, 원본 RGSS DLL 없이 타이틀→새 게임 맵→정상 종료를 확인했습니다. XP 첫 2초 캡처는 준비 전 검은 화면이었으며, 같은 프로젝트를 변경하지 않고 10초 대기한 실행에서 타이틀/맵을 확인했습니다. 첫 캡처도 보존했습니다. 원본 템플릿·개인 저장·MMO 계정/프로필 등 보호 대상 176개 파일의 해시가 일치합니다. 임의 플러그인·모든 PC의 120FPS, 장시간 내구성, 물리적 스캔아웃·IME 조합은 보장 범위 밖입니다. 이 절은 게시 전 로컬 검증 기록이며, 전체 템플릿과 GitHub 게시 자산은 [alpha.14 릴리스 설명](releases/v0.1.0-alpha.14.md)에 정리합니다.

## VX Ace 타일 D3D 제출 배치 (2026-10-20)

- 기존 VXA 네이티브 타일 조각에 32바이트 화면 사각형/UV 인스턴스를 적용했습니다. 프레임당 한 번 WRITE_DISCARD로 업로드하고 같은 Bitmap·클리핑·블렌드의 연속 조각만 DrawInstanced로 묶습니다. 하층/상층 명령과 일반 그리기·뷰포트 경계를 넘지 않으며 텍스처 재정렬은 하지 않습니다. 일반 그리기에는 기존 셰이더와 입력 레이아웃을 복원합니다. XP의 Draw 경로·공개 API·DLL exports·저장 형식은 유지합니다.
- CPU/GPU 인스턴스 저장소는 각각 최대 100,000×32바이트입니다. 기본 맵에서는 각각 131,072바이트를 사용했고 F12에 사용량을 초기화하며 종료에 해제합니다. F12 검사에서 rgss_main의 Ruby 재시작 경로가 네이티브 그래픽 초기화를 생략함을 발견해 연결하고 전체 회귀를 다시 통과했습니다.
- 기준 DLL과 변경 전 소스 해시: `build/vxa-d3d-baseline/`. 최종 성능 결과: `build/vxa-d3d-performance/summary.json`, 프로필 `tile-d3d`. 같은 PC의 표시된 창에서 이전/새 DLL을 번갈아 실행하고 워밍업 후 정지·왕복 이동 각각 30초×3회 측정했습니다. 생성＋해석＋제출은 프레임별로 합산했으며 GPU 시간은 더하지 않았습니다.

| 120FPS 설정, 3회 평균 | 이전→새 제출 구간 | 제출 시간 감소 | 이전→새 생성＋해석＋제출 | 합계 시간 감소 | 이전→새 Ruby 할당/출력 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 정지 | 0.569→0.109ms | 80.8% | 1.124→0.658ms | 41.5% | 519.16→522.16 (+0.58%) |
| 이동 | 0.562→0.111ms | 80.2% | 1.110→0.656ms | 40.9% | 578.19→581.19 (+0.52%) |

- 기본 맵의 타일 Draw는 프레임당 3,936개 조각을 각각 그리던 경로에서 1회로 감소했습니다(99.975%). 새 경로의 일반 Draw 20회, 상수 Map 21회, 인스턴스 Map 1회도 계측했습니다. Ruby 할당 수는 진단 코드의 배열·시간 값 수집을 포함합니다.
- 120FPS 측정 6회 모두 출력·로직 119.997–119.999FPS/Hz, 출력 누락 0회였습니다. 합계 p95는 0.927–0.961ms이며 모든 이전/새 반복 쌍에서 개선됐습니다. 정지/이동에서 가장 큰 p95 비율도 각각 0.657/0.678이었습니다. 제출 30%·합계 10% 감소, p95 증가 ≤5%, Draw 90% 감소, 할당 증가 ≤5%와 FPS/로직/누락 기준을 모두 통과했습니다.
- 출력 40/60FPS의 정지·이동 각 10초 검사도 약 39.996–39.998/59.996–59.997FPS, 약 120Hz 로직, 누락 0회였습니다. 별도 실제 맵 이동·대기·타이머 회귀도 통과했습니다.
- 텍스처가 거의 매 타일마다 교대하는 맵은 이전/새 DLL 각각 10초×3회 측정했습니다. 984개 조각이 983개 Draw여서 배치 효과가 거의 없습니다. 전체 평균은 0.552→0.555ms(+0.60%), 제출 구간은 +4.59%였고, 모든 반복 쌍의 합계 p95는 개선돼 퇴행 허용 한도 5%를 통과했습니다. 이 경로의 GPU 평균은 약 0.483→0.494ms로 소폭 증가했습니다. 모든 맵의 GPU 비용 감소를 주장하지 않습니다.
- 기본 맵 GPU 구간의 평균은 정지 0.688→0.442ms, 이동 0.692→0.446ms였습니다. 유효한 고유 GPU 시퀀스만 집계했으며 각 30초 실행에 3,600개 표본이 있습니다. GPU 계측은 비동기이며 물리적 스캔아웃·GPU 전체 사용률은 아닙니다. 모니터 설정은 280Hz였고 FPS는 성공한 DXGI Present 제출 수입니다.
- 기존 직접/네이티브 형상 각각 25,600건 및 전체 화면 픽셀 215건을 유지했습니다. 반투명 타일·그림자 중첩, 교대 텍스처, 하층/상층 사이 Sprite, 세 블렌드 모드, 회전·미러·색조·클리핑·여러 뷰포트의 추가 9건도 일치했습니다(총 224건). 전환 효과 실행도 통과했습니다.
- 인스턴스 0·1·1,024·1,025·4,096·4,097·100,000개, 버퍼 성장/재사용, 확장 100,001개 거부, 배치 경계와 Bitmap 교체·수정·해제/GC, 기존 Table·캐시 변경 회귀, F12·해상도 변경을 통과했습니다. 기본/와이드 창 크기·최대화·복원·전체 화면과 실제 표시 픽셀 검사도 통과했습니다.
- 최종 VXA 전체 실행·저장/프로세스 재시작 회귀: `build/vxa-d3d-native-verification-final/summary.json`. XP 실행기 22개 회귀: `build/xp-d3d-native-verification/summary.json`. 창 검사: `build/vxa-d3d-window-verification/summary.json`. Python 85개, Ruby 인터프리터·GC/Marshal/Fiber, 화면 기하, 두 DLL PE32/x86/exports와 diff 공백 검사도 통과했습니다.
- VXA DLL SHA-256: `0fa038ff862fd4c73147bbbcb42a480f3467f3836cd3862e314a5cabb397b3f6`. 비교 DLL: `e36ebcb4f41da0841390d3a530aeb093d140054d4721602f5b20f8b30be422de`.
- XP DLL SHA-256: `c718e38cc88017359be91f67fcdcdfb03235ae5e7c926d0439b8133d730b6f0d`.
- 배포 파일: `build/vxa-d3d-release/`의 DLL·DLL 교체 ZIP·전체 VXA ZIP·진단 ZIP입니다. CRC·해시·게임/패치 DLL 동일성과 원본 DLL·저장·로그 제외를 확인했습니다. 새 폴더에 풀어 수정 없이 타이틀→새 게임 맵→정상 종료를 실행하고 화면을 검토했습니다. 원본 RGSS DLL은 포함/로드되지 않았습니다. 진단에는 전후 소스 해시 목록·성능·픽셀·메모리·실행 기록을 포함하며 ZIP/DLL 해시는 `SHA256SUMS.txt`에 있습니다.
- 원본 템플릿·저장은 보존했고 원격 게시하지 않았습니다. 일반 스프라이트 목록·문자·이벤트 로직 최적화, 장시간 내구성, 물리적 스캔아웃과 모든 PC/플러그인의 120FPS는 이번 검증 범위 밖입니다.

## VX Ace 타일 순회 캐시·네이티브 명령 경로 (2026-10-20)

- VXA 전용 Table에 인스턴스 식별자·변경 세대·최근 64건의 변경 기록을 추가했습니다. 실제 int16 저장값이 달라질 때만 기록하고 복사·크기 변경은 전체 무효화합니다. Marshal 바이트와 공개 API는 유지합니다. XP Table과 타일 경로는 그대로 사용합니다.
- Tilemap의 네이티브 순환 캐시는 표시 범위만 보관합니다. 픽셀 스크롤은 위치만 바꾸고 타일 경계 이동은 새 행·열만 읽습니다. 셀 변경·테이블 가장자리 의존 셀·기록 초과·플래그 변경을 처리하며 A1 애니메이션은 맵 재조회 없이 형상만 갱신합니다.
- 캐시는 숫자 형상과 슬롯만 저장합니다. 현재 Bitmap을 하층·상층 배치에서 해석하며 Bitmap/GPU 포인터를 영구 보관하지 않습니다. 확장 후 100,000개 명령 제한, 캐시당 32MiB 제한과 Ruby GC 메모리 보고를 적용했습니다. 비표준 Table/readers·Bitmap 및 지원하지 않는 데이터 조건은 Ruby 경로로 돌아갑니다. D3D 호출 배치·문자·일반 스프라이트 목록 최적화는 포함하지 않았습니다.
- 비교 DLL은 직전 최적화본을 `build/vxa-cache-baseline/`에 별도 보존했습니다. 원본 데이터 복사본을 배포본과 같은 40×23 맵으로 확장하고, 같은 PC에서 이전/새 DLL을 번갈아 정지·왕복 이동 각각 30초×3회 실행했습니다. 워밍업 후 프레임별 생성＋해석 시간을 합산했으며 할당 수는 진단 코드도 포함한 Ruby 총 할당 증가량/출력 프레임입니다.

| 120FPS 설정, 3회 평균 | 이전 생성＋해석 | 새 생성＋해석 | 시간 감소 | 이전→새 Ruby 할당/출력 | 할당 감소 | 이전→새 GC 시간/30초 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 정지 | 2.738ms | 0.560ms | 79.6% | 4,415→517 | 88.3% | 1,891→36ms |
| 이동 | 2.745ms | 0.558ms | 79.7% | 4,474→576 | 87.1% | 1,578→42ms |

- 6회 모두 출력·로직 119.997–119.999FPS/Hz, 출력 누락 0회였습니다. 생성 p95는 0.470–0.537ms, 생성＋해석 p95는 0.750–0.837ms입니다. CPU 시간 30%·할당 50% 감소와 출력 ≥118FPS·로직 119–121Hz·누락 ≤2% 기준을 모두 통과했습니다. 결과: `build/vxa-cache-performance/summary.json`.
- 40/60FPS 정지·이동 각 10초도 출력 약 39.997–39.999/59.998FPS, 로직 약 120Hz, 누락 0회였습니다. 실제 맵의 11.25칸 이동은 기본 60Hz와 출력 40/60/120FPS에서 모두 약 3.000–3.001초였습니다.
- 기본 맵 캐시: 984셀, 1,162,560바이트(약 1.11MiB). 전체 실행의 맵 읽기는 초기 984셀뿐이며 A1 단계 변경은 형상만 재생성했습니다. 별도 5×4 표시 범위 검사에서 정지·픽셀 스크롤 재조회 0셀, 새 열 4셀, 새 행 5셀, 일반 셀 변경 1셀을 확인했습니다.
- 기존 경로 기준 직접 형상 25,600건, 네이티브 배치 형상 25,600건, 합성 화면 15건 및 모든 타일 ID·플래그·애니메이션을 배치한 모자이크 전체 화면 200건의 픽셀 비교를 통과했습니다. A1–A5/B–E, 그림자·테이블 가장자리·상층·스크롤·루프를 포함합니다.
- 실시간 셀·플래그 변경, Table 교체·복사·크기 변경·Marshal 왕복, 변경 기록 초과, 공유 Table의 여러 Tilemap, 비트맵 교체·수정·해제와 GC, F12·뷰포트/해상도 변경, 잘못된 배치·명령 수·메모리 제한 거부를 통과했습니다. 상세 결과는 네이티브 검증의 `tilemap_parity`, `native_cache`에 있습니다.
- 최종 VXA 전체 실행·저장/프로세스 재시작 회귀: `build/vxa-cache-final-native-verification/summary.json`. XP 실행기 22개 회귀: `build/xp-cache-final-native-verification/summary.json`. Python 83개, Ruby 인터프리터·GC/Marshal/Fiber, 화면 기하, 두 DLL PE32/x86/exports 검사 및 `git diff --check`를 통과했습니다.
- 기본/와이드 창의 크기 변경·최대화·복원·전체 화면과 실제 표시 픽셀 검사를 통과했습니다: `build/vxa-cache-window-verification/summary.json`. 모니터의 당시 설정은 280Hz였습니다. FPS는 성공한 DXGI Present 제출 수이며 물리적 스캔아웃·프레임 중복은 계측하지 않았습니다.
- VXA DLL SHA-256: `e36ebcb4f41da0841390d3a530aeb093d140054d4721602f5b20f8b30be422de`. 비교 DLL: `cbe488b3c58156c381d2cc711236946e2f1168055574f46d90f03bf12574a8f6`.
- XP DLL SHA-256: `c71ecd84aba6a4f7a64fc9a40ed9ee4cfbcec444718dd877c6e86e8679874f4c`. XP에는 네이티브 타일 캐시를 적용하지 않았습니다.
- 배포 파일: `build/vxa-cache-release/`. DLL 교체·전체 게임·진단 ZIP의 CRC와 해시, 게임/패치 DLL 동일성, 원본 DLL·저장·로그 제외를 확인했습니다. 전체 ZIP을 새 폴더에 풀어 수정 없이 Game.exe 실행→타이틀→새 게임 맵→정상 종료를 확인하고 캡처도 검토했습니다. 원본 RGSS DLL은 포함/로드되지 않았습니다. 기록: `extracted-launch.json`, `SHA256SUMS.txt`.
- 원본 템플릿·저장 파일은 보존했습니다. 성능 결과는 제공된 기본 템플릿과 이 PC에 한정하며 대규모 플러그인 맵·모든 PC의 120FPS·장시간 내구성을 인증하지 않습니다. 이번 배포물은 로컬에서 생성했으며 원격 게시하지 않았습니다.

## VX Ace 렌더링 병목 해소 (2026-10-20)

- 타일 형상을 비트맵 참조 없는 숫자 좌표로 캐시하고 VXA 전용 네이티브 함수에서 기존 22개 필드의 명령을 조립합니다. 반복 좌표·크기 조회와 빈 타일 처리를 줄였습니다. 맵·플래그·비트맵 변경은 다음 렌더링에 반영되며 A1 애니메이션 캐시는 단계마다 갱신됩니다.
- 추가 병목은 빈 32×32 패럴랙스 Plane의 반복 그리기였습니다. 전체 알파가 0인 비트맵을 생략하고 픽셀 변경 시 투명 여부 캐시를 무효화합니다. 출력 슬롯은 틱에 여유가 있을 때 최대 1ms 기다리며, 늦어진 로직의 출력 생략 보호는 유지합니다.
- `Graphics.__timings`의 기존 필드는 유지합니다. 내부 `Graphics.__render_parts`로 명령 해석과 D3D 제출 시간을 분리하며 GPU 시간은 비동기 값입니다.
- 기존 경로와 형상 25,600건·합성 화면 15건의 전체 픽셀 비교 통과. A1–A5/B–E, 테이블·그림자·상층 순서·스크롤·루프·애니메이션·실시간 변경·비트맵 교체/수정/해제·뷰포트 크기 변경을 포함합니다. Plane은 세 블렌드 모드에서 기존 경로와 표시 픽셀을 비교했습니다. HWND에 게시한 F12 키 메시지로 캐시 소유자와 비트맵이 폐기되고 재생성되는 것도 확인했습니다.
- VXA 기본/와이드·맵·메뉴·전투·저장·새 프로세스 불러오기·이동 시간 검사 통과: `build/vxa-render-final-verification/summary.json`. XP 전체 실행 회귀 통과: `build/xp-render-final-verification/summary.json`.
- 합성 화면 픽셀 비교는 160×128 전체 프레임과 크기 변경 후 192×128 전체 프레임에서도 재확인했습니다: `build/vxa-render-full-frame-parity/`. 진단 ZIP의 `full-frame-tilemap.json`에 현재 DLL 해시와 결과를 포함했습니다.
- 창을 표시하고 포커스 일시정지만 해제했습니다. 원본 데이터 복사본을 배포본과 같은 40×23 맵으로 확장해 alpha.12와 수정본을 순차 실행했습니다. 정지·연속 왕복 이동 각각 30초×3회, 출력 40/60FPS 각각 정지·이동 10초를 측정했습니다. 현재 모니터 설정은 280Hz입니다.

| 120FPS 설정 | alpha.12 출력 FPS | 수정본 출력 FPS | 수정본 명령 생성 p95 | 수정본 누락 |
| --- | ---: | ---: | ---: | ---: |
| 정지 (3회) | 42.941–43.296 | 119.997–119.998 | 2.661–2.732ms | 0 |
| 이동 (3회) | 42.309–43.244 | 119.997–119.998 | 2.673–2.721ms | 0 |

- 120FPS 완료 기준(출력 ≥118FPS, 로직 119–121Hz, 누락 ≤2%, 명령 생성 p95 ≤4ms)을 6회 모두 통과했습니다. 출력 40/60FPS는 약 39.998/59.997FPS였고 누락은 0회였습니다. 모든 측정의 로직은 약 120Hz였습니다.
- 결과: `build/vxa-render-performance-accepted/summary.json`. 앞의 두 후보는 112–115FPS/p95 4ms 초과로 탈락했으며 `build/vxa-render-performance*`에 결과를 남겼습니다. 최종 통과 판정에는 포함하지 않았습니다.
- VXA DLL SHA-256: `cbe488b3c58156c381d2cc711236946e2f1168055574f46d90f03bf12574a8f6`. 비교한 공개 alpha.12 VXA DLL: `d6f9de3bf0089e7dd2fbd99d1c1eda819eaee18543bac85fd84299e760d16be4`.
- XP DLL SHA-256: `94236ae0ab7149cc1e719df43f63c0abd05b1b00aa048c5578a26efc8c2c2a8b`.
- XP 합성 타일맵의 이동 스프라이트 0/100/300개를 각 DLL에서 10초씩 순차 비교했습니다. alpha.12 출력 약 60/60/60FPS에서 수정본 약 120/120/118FPS로, 이 비교에서 성능 퇴행은 없었습니다. 실제 이벤트 수가 아닌 합성 스프라이트 부하입니다. 결과: `build/xp-render-performance/summary.json`.
- 로컬 Python 82개, Ruby 실행기·GC/Marshal/Fiber, 화면 기하, 두 DLL x86/exports 검사 통과. VXA 기본/와이드 창 크기 변경·최대화·복원·전체 화면에서 실제 표시 픽셀도 확인했습니다: `build/vxa-render-window-verification/summary.json`.
- 배포 파일: `build/vxa-render-release/`. 게임·진단·DLL 교체용 ZIP의 CRC와 해시, 게임/패치 DLL 동일성을 검증했습니다. 전체 ZIP을 새 폴더에 풀어 수정 없이 Game.exe 실행→타이틀→Enter로 새 게임 맵→정상 종료를 확인했습니다. 원본 RGSS DLL은 포함/로드되지 않았고 타이틀·맵 캡처를 검토했습니다. 기록: `extracted-launch.json`, `SHA256SUMS.txt`.
- 출력 FPS는 성공한 DXGI Present 제출 수입니다. 물리적 스캔아웃·프레임 중복 여부는 계측하지 않았으며, 임의 플러그인·모든 게임·다른 PC의 120FPS를 인증하지 않습니다. CI의 정확성 회귀와 이 PC의 하드웨어 성능 검사는 별도입니다.

## VX Ace 120Hz 이동 속도 지연 수정

- 원인: 렌더링이 로직 한 프레임의 시간 예산을 넘겨도 다음 화면을 계속 그려 120Hz 갱신 자체가 지연됐습니다. 프레임 수만 비교하던 이동 검사는 실제 시간 증가를 검출하지 못했습니다.
- 수정: 120Hz 모드에서 로직 기한보다 한 틱 이상 늦으면 해당 출력 프레임을 건너뛰고 로직을 따라잡습니다. XP/VXA 공용 처리이며 기존 기본 속도 모드는 변경하지 않습니다.
- 실제 VXA 맵에서 11.25칸 이동: 수정 전 120Hz/120FPS는 8.323초, 수정 후 기본 60Hz는 3.000초, 120Hz의 출력 40/60/120FPS는 각각 3.016/3.015/3.018초였습니다. 측정 중 창은 표시되며 테스트의 포커스 일시정지만 해제했습니다.
- 새 `runtime_render_timing.rb`는 프레임 그리기에 20ms 지연을 넣고 실제 시간당 로직 갱신을 확인합니다. `runtime_vxa_movement.rb`는 실제 Scene_Map의 연속 이동 거리와 경과 시간을 함께 검사합니다.
- VXA DLL SHA-256: `a5d45a6db1e9ffe74f47c6977a8f2d36df0686aff1742bbf2bcb62dc2c8b64bf`. XP DLL SHA-256: `2099e1239cccbda43b7ff4f5455d44b358ff8c882755dbb64dac3daf3a4a7f66`.
- VXA 상세 결과: `build/vxa-motion-fixed-verification/summary.json`. 렌더링 부하가 높을 때 실제 화면 출력 FPS는 선택한 값보다 낮아질 수 있습니다. 이 수정은 게임 속도를 유지하며, 실제 120FPS 출력이나 렌더러 처리량 향상을 보장하지 않습니다.
- Python 78개, VXA PE/ABI 검사, VXA 전체 실행·저장 회귀, XP 실행기 전체 회귀(`build/xp-motion-fixed-final`) 통과. 게임 데이터와 저장 파일을 포함하지 않는 DLL 교체용 패치 ZIP의 바이트 및 CRC도 확인했습니다.

## VX Ace 편집기 저장 후 런타임 복구 검증

- 설치된 VX Ace 편집기로 검증 복사본의 rvproj2를 직접 열고 Ctrl+S를 수행했습니다. Library를 System\RGSS301.dll로 바꾸면서 해당 DLL도 원본으로 덮어쓰는 것을 확인했습니다. DLL 복사만 하는 이전 로컬 패치는 폐기했고 게시하지 않습니다.
- Main 앞의 Ruby 1.9 호환 진입 코드가 원본 런타임을 감지하면 Library를 LunetileVXA.dll로 복원하고 Game.exe를 한 번 재실행한 후 종료합니다. 원본 DLL과 게임 실행기는 변경하지 않습니다.
- 실제 편집기 저장→Game.exe 실행을 두 차례 반복했습니다. 타이틀과 새 게임 맵을 확인했고, 재실행 후 게임 프로세스가 하나이며 LunetileVXA.dll만 로드한 것을 모듈 목록으로 확인했습니다. 1280×720과 stock120 설정도 편집기 저장 후 보존됩니다. 로컬 기록: build/vxa-editor-ui-validation.json.
- 기존 alpha.9 사용자는 복구 ZIP의 스크립트를 Main 바로 위에 삽입합니다. 데이터/저장 파일이나 DLL을 덮어쓰는 패치가 아닙니다. 새 전체 템플릿은 Main에 이 코드가 포함되어 있습니다.
- Python 78개 검사 통과: 진입 코드의 누락 DLL·INI 쓰기 실패·실행 실패·test/btest 인자, 복구 ZIP 내용과 원본 보존을 포함합니다.

## 2026-10-20 VX Ace 네이티브 구현 검증

- `LunetileVXA.dll` SHA-256: `677d2f1f882fb9bc1ee325e95ff170facd64631c50f0c765625682cca818c7df`.
- 제공된 Unicode `Game.exe`로 독립 DLL 로드, 544×416/60Hz, 1280×720/120Hz 및 출력 40/60/120FPS 스케줄러, 한글 경로를 검사했습니다. 원본 RGSS301 DLL이 로드되지 않았는지 모듈 목록도 확인했습니다.
- `scripts/test_runtime_vxa.py OUTPUT --stock`: 실제 SceneManager의 타이틀→새 게임→맵→메뉴→맵, 전투 공격→승리·보상→맵, 저장 헤더·16번 슬롯·손상 저장 거부·원본 저장 가져오기·새 프로세스 복원을 검사합니다. 이동 1칸은 60Hz에서 16회, 120Hz에서 32회 갱신하며 타이머 시간도 유지됩니다.
- GPU 화면 읽기로 맵·전투의 검정 화면을 거부합니다. 이 검사에서 무인자 `Color.new`의 불투명 초기값 문제를 발견해 투명 검정으로 수정했습니다. 실제 타이틀·맵·메뉴·전투 캡처도 검토했습니다.
- `scripts/test_runtime_vxa_media.py build/vxa-media-final`: PCM/MIDI 위치·재생 시작 위치·ME 일시정지/재개·루프, 유음/무음 OGV 재생 시간·화면 색상 61종, 누락·손상·잘린 영상 거부 통과.
- `scripts/test_runtime_vxa_lifecycle.py build/vxa-lifecycle-final`: 게임과 동영상 중 F12 및 종료, 오류 후 자원 재사용 통과.
- `scripts/test_runtime_vxa_window.py build/vxa-window-final`: 기본/와이드 창의 크기 변경·최대화·복원·전체 화면·논리 해상도 유지와 실제 표시 픽셀 검사 통과. 자체 시험 창에만 Win32 메시지를 보냈으며 물리 키보드 검사는 아닙니다.
- 같은 변경의 XP 실행기 회귀(`build/xp-vxa-regression-1`)와 XP 오디오 회귀(`build/vxa-media-xp-audio-regression`)도 통과했습니다.
- 최종 `build/vxa-release-verification`에서는 스킬·상태·장비 교체·상점 구매·이름 입력·메시지/선택지 Fiber와 밀리초 기준 페이드 시간도 검사했습니다. 120Hz에서 페이드 시간을 중복 보정하던 문제를 수정했습니다.
- 최종 배포물은 `build/vxa-release-final/`에 있습니다. 게임 ZIP의 30개 파일 해시를 확인하고, 압축을 푼 원본 `Game.exe`를 수정 없이 실행해 타이틀 표시·새 DLL 로드·원본 DLL 부재·정상 종료를 확인했습니다. ZIP 해시는 같은 폴더의 `SHA256SUMS.txt`에 기록했습니다.

보고서는 로컬 `build/`에 있으며 배포 진단 ZIP에는 해당 DLL과 일치하는 검증 요약을 포함합니다.
전체 게임 완주, 원본과의 픽셀/음향 단위 일치, 장시간 성능·물리 모니터의 120Hz 출력, 임의 사용자 플러그인은 인증하지 않습니다.

## 2026-10-20 VX Ace 변환·패키지 검사

- `python -X utf8 -B -m unittest discover -s tests -q`: 75개 통과. VX Ace 변환·패키지 10개와 기존 XP 회귀 검사를 포함합니다.
- 제공된 `template-vxa`의 126개 스크립트를 왕복 처리했으며, 변경하지 않은 항목의 바이트·문자열 메타데이터·참조 번호가 보존됩니다. 이름·순서·소스 SHA-256이 다르면 변환을 거부합니다.
- 실제 Ruby 4.0.7 x86으로 기본 데이터 15개를 검사했습니다. 잘못된 Marshal 끝부분, 아카이브 범위·중복·경로·겹침과 엔진 식별 충돌에 대한 거부 검사를 통과했습니다.
- `python -X utf8 -B scripts/migrate_project.py template-vxa build/vxa-migration-check --engine vxa --widescreen --high-refresh`: 변환 성공. Main 한 항목에만 호환 코드를 추가하고 126개 구문 검사 및 데이터 검사를 통과했습니다.
- 시작 맵 17×13×4를 40×23×4로 확장하는 검사는 기존 모든 타일·이벤트와 시작 위치 `(8,6)` 및 System 파일 바이트 보존을 확인했습니다.
- 패키지 검사는 원본 RGSS DLL·개인 저장·로그의 제외, 원본 입력 불변, 검증 보고서와 DLL 해시 불일치 거부, ZIP 내부 바이트 검증을 확인했습니다.
- 이 절의 변환·정적 검사는 플레이 완료의 증거가 아닙니다. 현재 DLL의 네이티브 실행 결과는 생성된 `verification-vxa.json`을 기준으로 확인하며 과거 XP 결과와 구분합니다. 사용법과 한계는 [VXA.md](VXA.md)에 있습니다.

## 2026-10-19 통신 API 추가 검사

- 로컬 DLL SHA-256: `d4d4182ff8856a3df8447bed63da40aa139d231037aa2ec78e54d1d6f3be55c4`. 공개 CI 빌드의 해시는 각 Release 진단 ZIP의 `verification.json`을 기준으로 확인합니다.
- `python -X utf8 -B scripts/verify_ci.py build/network-final-verification`: Python 65개, Ruby 인터프리터, PE/ABI·실제 실행기·창·해상도·타이밍·저장 회귀, 통신 검사 통과.
- 로컬 fixture와 실제 Game.exe에서 1280×720/120Hz의 통신 확인 70개, 640×480/40Hz의 68개 통과. 고주기 프로필에서 40/60/120FPS 출력 중 지연 응답을 기다려도 게임 갱신을 지속했습니다.
- REST 메서드·헤더·JSON·바이너리, 4xx/5xx, 취소·제한 시간·크기 제한·gzip 확장 제한·자동 리다이렉트 미사용, TCP IPv4/IPv6·순서·분할 수신·큐 포화·서버 종료·DNS 실패, TLS 인증서 거부와 협상 실패를 검사했습니다.
- 각 실행에서 F12 처리 경로를 3회 반복하고, GC와 종료 후 남은 통신 작업이 `[0, 0]`임을 확인했습니다. 테스트 토큰은 런타임 로그에 포함되지 않았습니다.
- 로컬 인증서 저장소를 변경하지 않고 Ruby 공식 사이트에 읽기 요청을 보내 HTTPS `200`, TCP/TLS를 통한 `HTTP/1.1 200 OK`를 확인했습니다. CI에서는 일회용 테스트 CA로 TLS 성공·만료·호스트명 불일치를 추가 검증하도록 구성했습니다.
- 게임 묶음은 기존과 같은 29개 파일로 생성했습니다. 실제 실행기에서 타이틀·맵·메뉴·화면 설정·저장/불러오기·전투 시나리오를 주입된 논리 입력으로 통과했습니다. 개인 저장·테스트 인증서·키·서버 파일은 게임 ZIP에 넣지 않습니다.
- 실제 운영 서버와 장시간 연결·장시간 플레이는 검사하지 않았습니다. 아래의 분리 당시 결과와 구분하세요.

검사일: 2026-10-18. 이 문서는 새 저장소에서 실제 수행한 검사만 기록합니다.
엔진 동작·실행기 ABI·640×480·40Hz·저장 형식의 변경은 없습니다.

## 새 빌드

- DLL SHA-256: 3e44070efb5c963c000f967d5e1f1016574fbb1129a40818e7ba5e7e1932be2c
- Ruby: 4.0.7, i686-mswin32, 실제 인터프리터 출력 i386-mswin32_140, 포인터 4바이트.
- 환경: Windows 11 10.0.26300, MSVC 2022 19.44.35226 / 도구 14.44.35207, Python 3.12.10.
- Ruby 소스 및 zlib/libogg/libvorbis 압축 파일은 lock 파일의 SHA-256과 일치하는 캐시만 재사용했습니다.
- Ruby 정적 라이브러리, x86 구성 헤더, CMake 프로젝트, DLL을 새 저장소의 build 아래에서 새로 만들었습니다. 이전 폴더의 라이브러리·gate·생성 설정은 복사하지 않았습니다.
- gate의 소스·설정·정적 라이브러리 경로가 모두 새 저장소 내부임을 확인했습니다. 생성된 CMake/MSBuild 텍스트 설정에서 이전 작업 폴더 참조는 0개입니다.
- Ruby MSVC x86 atomic 경계 검사, GC·Marshal·인코딩 인터프리터 검사를 통과했습니다. JIT는 비활성화합니다.
- 빌드는 성공했으나 upstream CMake 지원 버전과 C/C++ 형 변환·미사용 인자 등의 경고는 남아 있습니다.

| 검사 | 실제 결과 |
|---|---|
| Python | 40개 통과. 기존 시작 패치 전용 검사 1개 제외 |
| PE/ABI | PE32, x86. 필수 5개 함수의 이름·ordinal 일치, forwarded export 없음 |
| DLL 의존성 | 원본 RGSS·보조 DLL·외부 Ruby DLL import 없음. Windows·VC 런타임 사용 |
| 실제 실행기 연결 | 명시적 외부 원본 Game.exe로 새 DLL 실행, 13개 경로 통과 |
| 연결 검사 내용 | normal/debug/btest, 데이터형·저장·한글 경로, 입력 오류, UTF-8/CP949/CP932, Win32API, Ruby 예외 및 exit, at_exit/finalize |
| 독립 실행 | 실행 복사본에 원본 RGSS·보조 DLL 없음. 실행 중 모듈 해시로 새 DLL 확인, 이름을 바꾼 원본 모듈도 없음 |
| 변환 | 90개 스크립트 재파싱·Ruby 4 구문 검사, 8개 변경 |
| 보존 | ID·이름·순서 일치. 비대상 82개 엔트리의 압축 바이트와 엔트리 원시 바이트 완전 일치 |
| 덮어쓰기 차단 | 동일 출력으로 다시 변환 시 실패하고 완성된 복사본의 전체 파일 해시 유지 |
| 이전 연결 해제 | 보조 구현 파일 없이 고정 메타데이터 SHA-256과 변형/거부 검사로 검증 |
| 원본 보존 | 복사한 원본 소스 입력 208개의 해시 유지, 변환에 사용한 프로젝트 입력 해시 유지 |
| 엔진 변경 없음 | runtime 소스/설정 및 CMake 40개 파일의 해시가 분리 전과 동일 |
| ETW 도구 | 새 경로의 VS2022로 독립 빌드. 인자 오류·잘못된 PID·없는 추적 파일 4개 거부 경로 확인. 새 캡처는 하지 않음 |
| 라이선스 | MIT와 외부 고지 7개 포함. 외부 고지 원문이 고정 아카이브의 파일과 동일 |

실행기는 필수 RGSS 함수 5개 이외에 정적 Ruby의 내부 심볼 5개도 노출합니다.
이 내부 심볼은 RGSS 호환 API로 지원하지 않습니다.

재현 명령은 루트 README에 있습니다. 기본 40개 검사는 외부 게임 없이 실행됩니다.
실행기·프로젝트 변환 검사는 원본 파일을 명시적 외부 인자로만 읽고 build에 실행용 복사본을 생성했습니다.
공개 소스에는 원본·변환 데이터·로그·빌드 결과를 넣지 않습니다.

로컬 상세 기록은 build/independent-unit-tests.log, build/independent-pe.json,
build/independent-separation-check.json, build/independent-smoke/summary.json,
build/independent-project/migration/manifest.json, build/independent-etw-check.json에 있습니다.
이 경로들은 Git에서 제외되므로 GitHub에는 존재하지 않습니다.

## 분리 전 검증과의 구분

`history/`의 RUNTIME_ACCEPTANCE.md, RUNTIME_STATUS.md, 성능·오디오·색상 등의 문서는 분리 전의 검증 이력을 보존합니다.
당시 인수된 DLL SHA-256은 3868eeceb9fbba5ffc2509cf371e54240db726645dd64145ca4ef5b7f7fffd41입니다.
그 해시의 23개 회귀 관문, 기본 검증 게임 자동/실제 키 완주, 30분·100왕복,
세 쌍 CPU/대기 측정은 이번 새 빌드에서 다시 수행한 결과가 아닙니다.
과거 문서의 41개 Python 검사는 분리 전 구성에 대한 수치이고 이 저장소는 시작 패치 검사를 제외한 40개입니다.

원본 GDI 경로의 프레임별 GPU 비용 비교는 미확정이며, 일부 시나리오에서 CPU 실행 시간은 증가했습니다.
GPU 개선율이나 모든 게임의 성능 향상을 주장하지 않습니다.
기존 원시 추적·화면 캡처·세이브·디컴파일 결과는 포함하지 않습니다.

이번 분리는 소스와 배포 준비 작업입니다. 새 빌드에서 장시간 내구성·실제 키 완주·성능 반복 비교를 다시 하지 않았습니다.
사용자 지시에 따라 Windows 배율 검사도 수행하지 않았습니다. 임의 플러그인·게임의 호환성 인증 범위를 확대하지 않습니다.

## 공개 준비

기존 RPGXP 작업 폴더와 Git 이력은 보존하며 새 폴더에는 독립 최초 이력만 만듭니다.
기존 보조 DLL 구현·시작 패치·이벤트 인덱스 구현은 제외했습니다.
자체 엔진·빌드/변환/검증 도구·테스트·문서·라이선스만 공개 대상으로 점검합니다.
build와 비공개 형식은 .gitignore로 제외합니다. GitHub 저장소 생성·remote 등록·업로드·push는 수행하지 않습니다.
