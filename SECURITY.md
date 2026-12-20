# 보안

## 지원 버전

실험 단계이므로 가장 최근 릴리스만 고칩니다. 이전 버전에는 수정을 따로 넣지 않습니다.

## 취약점 알리기

공개 이슈에 공격 방법이나 조작된 파일을 올리지 마세요. 저장소의 **Security** 탭에서 **Report a vulnerability**로 비공개로 알려 주세요. 그 버튼이 보이지 않으면 자세한 내용 없이 "보안 문제를 비공개로 알리고 싶다"는 이슈만 만들어 주세요.

다음 내용이 있으면 확인이 빨라집니다.

- 릴리스 버전과 `Lunetile.dll`·`LunetileVXA.dll`·`Lunetile-Tools.exe`의 SHA-256
- 문제가 생기는 입력(게임 데이터, 스크립트, 저장 파일, 네트워크 응답)과 재현 순서
- 예상되는 영향

## 범위

| 대상 | 예 |
|---|---|
| 런타임 | 이미지·소리·암호화 아카이브·저장 파일 처리, HTTP·TCP 클라이언트, 웹 패널의 격리 |
| Lunetile 도구 | 프로젝트 폴더 밖의 파일을 읽거나 바꾸는 문제, 조작된 프로젝트로 인한 코드 실행 |
| 예제 서버 | 인증, 저장, 요청 처리 |

게임 스크립트는 설계상 사용자의 권한으로 실행되는 Ruby 코드입니다. 믿을 수 없는 게임을 실행하면 그 게임이 파일을 읽고 쓸 수 있습니다. 이는 원본 엔진과 같으며 취약점으로 보지 않습니다.

## Security (English)

Only the latest release receives fixes. Please report vulnerabilities privately with **Report a vulnerability** on the repository's **Security** tab rather than in a public issue, and include the release version, file SHA-256 and steps to reproduce. Game scripts run as normal Ruby code with the player's permissions by design, as they do in the original engine.
