# 변경 기록

버전마다 사용자에게 보이는 변화만 적습니다. 자세한 설명은 각 릴리스 문서에 있습니다.

## v0.1.0-alpha.20 (2026-12-30)

[릴리스 설명](docs/releases/v0.1.0-alpha.20.md)

- 추가: `Lunetile-Tools.exe`와 `lunetile`의 모든 기능이 RPG Maker VX Ace 게임도 처리
- 추가: 이벤트 안에 Ruby 코드가 있는 게임을 확인 후 변환(`--event-scripts`)
- 추가: 사용자 스크립트가 있는 게임에서 와이드 화면·120Hz 선택, VX Ace 게임의 `--custom-scripts`. 살펴볼 곳은 `migration/script-report.txt`에 기록
- 추가: 그래픽 장치가 끊기면 다시 연결해 게임을 계속하고, 쓸 수 있는 GPU가 없으면 소프트웨어 렌더러로 시작
- 추가: VX Ace `Tilemap#flash_data`
- 변경: 긴 음악은 재생하면서 디코딩. 약 12분이 넘는 음악에서 나던 오류가 없어짐
- 수정: 뷰포트 안의 가산·감산 합성과 뷰포트 색조가 배경에도 원본처럼 적용됨
- 수정: XP `RPG::Sprite`의 메서드 이름과 인자, 데이터 클래스의 초깃값을 원본에 맞춤

## v0.1.0-alpha.19 (2026-12-20)

[릴리스 설명](docs/releases/v0.1.0-alpha.19.md)

- 추가: 설치 없이 쓰는 `Lunetile-Tools.exe`(그림 화면)와 명령줄 `lunetile`의 검사·변환·스크립트 편집·업데이트·배포 ZIP
- 추가: 게임이 오류로 멈추면 스크립트 위치와 기록 파일 경로를 보여 주는 오류 창. XP `print`·`p`, VX Ace `msgbox`도 창으로 표시
- 변경: Visual C++ 런타임을 설치하지 않아도 됨
- 수정: 소리 출력 장치가 없거나 사라져도 게임이 계속됨. 헤더가 어긋난 WAV를 재생
- 수정: 사용자 스크립트 호환(`Win32API`, 글꼴 이름 배열, `File.exists?`·`Fixnum` 등 Ruby에서 없어진 이름, 정수 키 Hash 순회)
- 수정: 예제 서버에서 다른 프로그램이 저장 파일을 잠깐 열고 있으면 저장이 실패하던 문제
- 보안: 도구와 예제 서버의 `serde_json`을 취약점이 고쳐진 1.0.157로 갱신

## v0.1.0-alpha.18 (2026-11-18)

XP 편집기에서 저장한 뒤에도 Lunetile로 실행되도록 `Game.ini`를 자동 복원합니다. [릴리스 설명](docs/releases/v0.1.0-alpha.18.md)

## v0.1.0-alpha.17 (2026-11-18)

XP 사용자 스크립트(메시지·이동·오버레이) 호환성을 고치고 변환기에 `--custom-scripts`를 추가했습니다. [릴리스 설명](docs/releases/v0.1.0-alpha.17.md)

## v0.1.0-alpha.16 (2026-10-26)

조작 설정, 패드 진동, 별도 자동 저장과 백업 복구를 추가했습니다. [릴리스 설명](docs/releases/v0.1.0-alpha.16.md)

## v0.1.0-alpha.15 (2026-10-25)

XP·VX Ace 공용 WebView2 브라우저 패널을 추가했습니다. [릴리스 설명](docs/releases/v0.1.0-alpha.15.md)

## v0.1.0-alpha.14 (2026-10-25)

표시 객체 순회·정렬과 문자 출력 비용을 줄였습니다. [릴리스 설명](docs/releases/v0.1.0-alpha.14.md)

## v0.1.0-alpha.13 (2026-10-21)

VX Ace 기본 템플릿의 타일 렌더링 비용을 줄였습니다. [릴리스 설명](docs/releases/v0.1.0-alpha.13.md)

이전 버전은 [GitHub 릴리스](https://github.com/deran2016/lunetile/releases)를 참고하세요.
