# 빌드와 검사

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

## 런타임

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

버전·해시는 `src/runtime/ruby.lock.json`, `src/runtime/dependencies.lock.json`에 고정되어 있습니다. 자세한 구성은 [외부 라이브러리 안내](RUNTIME_THIRD_PARTY.md)를 참고하세요.

## Lunetile 도구

Lunetile 도구는 런타임을 빌드한 뒤 만듭니다. 빌드할 때 `build/runtime-native/bin/Release/`의 `Lunetile.dll`·`LunetileVXA.dll`·`rgssxp-ruby.exe`를 exe 안에 넣으므로, 런타임을 다시 빌드하면 도구도 다시 빌드하세요.

```powershell
cargo +1.94.0 test --locked --manifest-path tools/studio/Cargo.toml
cargo +1.94.0 build --locked --release --manifest-path tools/studio/Cargo.toml -p lunetile -p lunetile-studio
```

| 출력 | 용도 |
|---|---|
| `tools/studio/target/release/lunetile-studio.exe` | 그림 화면 도구. 릴리스에서는 `Lunetile-Tools.exe` |
| `tools/studio/target/release/lunetile.exe` | 같은 기능의 명령줄 도구(`migrate`·`check`·`sync`·`package`·`update`). CI와 템플릿 패키징에 사용 |

저장소 루트에서 실행하면 `tools/studio/rust-toolchain.toml`이 적용되지 않으므로 `+1.94.0`을 적습니다. `Cargo.lock`을 바꾸면 `python -X utf8 -B scripts/collect_rust_notices.py`로 라이선스 고지(`tools/studio/THIRD-PARTY.txt`)를 다시 만듭니다.

## 검사

Python 개발 의존성을 설치한 뒤 실행합니다.

```powershell
python -X utf8 -B -m unittest discover -s tests -v
```

빌드된 DLL의 PE 형식, x86 대상, 필수 export와 의존성을 확인합니다.

```powershell
python -B scripts/inspect_runtime.py build/runtime-native/bin/Release/Lunetile.dll
```

예제 서버는 개인 데이터가 없는 시험용 DB를 새 폴더에 만들어 검사합니다. `example/server/data/`는 읽거나 바꾸지 않습니다.

```powershell
python -X utf8 -B scripts/test_example_server.py build/example-server-test
```

### 런타임 종합 검사

```powershell
python -X utf8 -B scripts/verify_runtime.py build/check-new
python -X utf8 -B scripts/verify_runtime.py build/check-release --mode release
```

빠른 모드는 마지막 릴리스 태그 이후 바뀐 영역을 검사합니다. 모드별 범위와 결과 재사용 조건은 [검증 실행 안내](VERIFICATION.md)를 참고하세요.

### 원본 파일이 필요한 검사

아래 자리표시자를 실제 파일·폴더 경로로 바꿉니다. 출력에는 기존 결과와 겹치지 않는 새 폴더를 사용하세요.

```powershell
python -B scripts/test_runtime.py "LOCAL_ORIGINAL_GAME_EXE" build/runtime-native/bin/Release/Lunetile.dll build/launcher-smoke
python -B scripts/verify_runtime.py "LOCAL_ORIGINAL_PROJECT" "LOCAL_ORIGINAL_DLL" "LOCAL_ORIGINAL_SAVE" build/verification
```

실행기·원본 비교 검사는 명시적으로 제공한 외부 파일을 읽고, 실행용 복사본과 로그를 `build/` 아래에 만듭니다. 통합 검사 통과가 임의 게임의 완주나 호환성을 인증하지는 않습니다. 세부 도구의 인자는 `--help`로 확인할 수 있습니다.

오디오 형식 비교에는 별도 `ffmpeg`가 필요합니다. Frida 진단과 ETW 추적은 선택 사항입니다. ETW 추출기는 `tools/etw/etw_build.ps1`로 빌드하며, WPR 캡처에는 별도 도구와 관리자 승인이 필요합니다. 기본 빌드·검사는 WPR 캡처나 시스템 설정 변경을 수행하지 않습니다.

## CI와 릴리스

| 워크플로 | 실행 시점 | 내용 |
|---|---|---|
| `checks.yml` | PR, `main` 푸시 | clippy, crate 고지, 예제 서버 테스트. PR에서는 런타임·도구 빌드와 단위 검사도 실행 |
| `release.yml` | `main` 푸시, `v*` 태그, 수동 | 전체 빌드·검사·패키징. 태그에서 사전 릴리스 게시 |
| `audit.yml` | 매주, `Cargo.lock` 변경 | `cargo audit`로 알려진 취약점 검사 |

PR 검사에는 비밀 값과 쓰기 권한을 주지 않습니다. `release.yml`은 빌드 캐시를 저장만 하고 사용하지 않습니다. 캐시는 PR 검사에서만 사용합니다. CI는 허용 목록(`scripts/verify_ci.py`의 `ALLOWED_SKIPS`)에 없는 건너뛴 테스트를 실패로 처리합니다.

[Windows build and release](https://github.com/deran2016/lunetile/actions/workflows/release.yml)는 `main` 푸시 또는 수동 실행 시 빌드·검사·템플릿 변환 후 ZIP을 아티팩트로 보관합니다. **새 `v*` 태그 푸시 시 같은 결과를 GitHub 사전 릴리스로 자동 게시**합니다.

이미 게시된 태그를 덮어쓰지 않습니다. 수동 실행은 릴리스를 게시하지 않습니다. 릴리스 설명은 `docs/releases/<태그>.md`를 그대로 사용하며, 파일이 없으면 빌드 전에 실패합니다. 별도 PAT 없이 게시 작업에서만 자동 `GITHUB_TOKEN`의 `contents: write` 권한을 사용합니다.

CI는 Python 검사, Ruby x86 검사, DLL ABI, 실행기 연결·640×480/1280×720 렌더링·창 동작 검사, FHD/QHD/4K 배율 계산과 템플릿 변환·맵 데이터 확장·배포 파일 분리를 확인합니다. 전체 게임 완주·렌더링·오디오 인수 검증은 포함하지 않으며 해당 빌드의 범위는 진단 ZIP의 `verification.json`에 기록됩니다.

## 저장소 구조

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

## 문제 해결

| 증상 | 확인할 내용 |
|---|---|
| `BaseRuby` 관련 오류 | Ruby 3.1 이상 실행 파일의 실제 경로와 실행 가능 여부 |
| MSVC 또는 CMake 구성 실패 | VS2022 x86/x64 C++ 도구, Windows SDK, CMake 설치 여부 |
| 소스 SHA-256 불일치 | 다운로드·캐시 상태를 확인하고 lock 파일의 검증을 우회하지 않기 |
| 다운로드 실패 | 네트워크 오류는 자동으로 몇 번 다시 시도함. 계속 실패하면 표시된 URL에 접속할 수 있는지 확인 |
