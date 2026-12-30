# TraceLog

**PC에서 보낸 하루를 한 장의 그림으로 남기는 Windows 앱이에요.** 마우스가 지나간 길, 타자 리듬, 쓴 앱을 조용히 모아 두었다가 열어 볼 때 그림으로 그려요.

[소개 페이지](https://taruboy.github.io/tracelog/) | [내려받기](https://github.com/Taruboy/tracelog/releases/latest)

![PC를 쓰는 동안 움직임이 선으로 남고, 한 시간씩 칸에 모였다가 하루 포스터 한 장이 되는 모습](docs/images/intro.gif)

## 할 수 있는 일

| | |
| --- | --- |
| **한 시간씩 크게 보기**<br>칸을 누르면 크게 열려요. 아래 막대에서 언제 어떤 앱을 썼는지 볼 수 있어요. | ![한 시간을 크게 열고 앱 막대를 훑어보는 모습](docs/images/hour.gif) |
| **앱 하나만 골라 보기**<br>앱 이름을 누르면 그 앱에서 움직인 길만 남아요. | ![Chrome과 Code를 차례로 골라 보는 모습](docs/images/apps.gif) |

하루를 포스터 한 장으로 겹쳐 보고 PNG로 저장할 수도 있어요. 화면용(16:10, 4800x3000)과 인쇄용(A3, 300dpi)이 있고, 밝은 종이와 어두운 화면 중에 골라요.

이 문서의 그림은 모두 만들어 낸 예시 기록이에요.

## 그림 읽는 법

| 모양 | 뜻 |
| --- | --- |
| 선 | 마우스가 지나간 길. 천천히 움직일수록 굵어요. |
| 점과 고리 | 왼쪽 클릭 |
| 십자 | 오른쪽 클릭 |
| 나란한 빗금 | 스크롤 |
| 흩어진 점 | 몰아서 타자를 친 자리 |
| 빈 원 | 오래 머문 자리. 오래 머물수록 커요. |

색은 그때 쓰던 앱의 아이콘에서 가져와요. 많이 쓴 앱끼리 색이 비슷하면 하나를 다른 색으로 바꿔요.

## 설치하기

Windows 10과 11(64비트)에서 쓸 수 있어요. 관리자 권한은 필요 없고, 앱 화면은 한국어예요.

1. [최신 버전](https://github.com/Taruboy/tracelog/releases/latest)에서 `setup.exe`로 끝나는 파일을 받아 실행해요.
2. "Windows의 PC 보호" 창이 뜨면 **추가 정보**를 누르고 **실행**을 눌러요. 아직 코드 서명을 하지 않아서 나오는 창이에요.
3. 평소처럼 PC를 써요. 작업 표시줄 오른쪽의 TraceLog 아이콘을 마우스 오른쪽 버튼으로 누르고 **오늘의 로그 보기**를 고르면 그림이 열려요.

같은 메뉴에서 Windows를 켤 때 자동으로 실행하게 할 수 있어요. 지울 때는 Windows 설정의 앱 목록에서 제거해요. 쌓인 기록까지 지울지는 그때 따로 물어봐요.

## 개인정보

| 기록해요 | 기록하지 않아요 |
| --- | --- |
| 마우스가 지나간 자리, 클릭, 스크롤 | 입력한 글자와 그 순서 |
| 3초마다 구역별로 센 타자 수(왼쪽 글자, 오른쪽 글자, 스페이스와 엔터 등) | 창 제목과 웹 주소 |
| 쓴 앱의 실행 파일 이름, 아이콘 색, 쓴 시각 | 화면에 보이는 내용 |

기록을 인터넷으로 보내는 기능이 없어요. 계정도 필요 없어요.

미리 알아 두세요.

- 기록은 `%LOCALAPPDATA%\TraceLog\data`에 암호화하지 않고 저장해요. 같은 PC에서 이 폴더를 열 수 있는 사람은 어떤 앱을 언제 썼는지 볼 수 있어요.
- 오래된 기록을 저절로 지우지 않아요. 날짜별 폴더를 지우면 그날 기록이 사라져요.
- 관리자 권한으로 실행한 앱을 쓰는 동안의 움직임은 기록되지 않을 수 있어요.
- 커서를 숨기고 좁은 곳에 가두는 게임은 조준한 방향을 선으로 그려요. 커서를 화면 전체에 두는 게임은 구별하지 못해 화면 가장자리가 진하게 나올 수 있어요.

## 가볍게 만들기

기록하는 앱과 그림을 그리는 앱을 나눴어요. 평소에는 작은 수집기만 켜져 있고, 그림은 열어 볼 때만 그려요.

| | 개발한 PC에서 잰 값 |
| --- | --- |
| 수집기가 쓰는 메모리 (작업 관리자 기준) | 약 1.3MB |
| 1000Hz 마우스를 계속 움직일 때 CPU | 전체의 0.03% |

PC마다 다를 수 있어요. `scripts/measure.ps1`로 직접 재 볼 수 있어요.

## 직접 빌드하기

- [Rust](https://rustup.rs/) (안정 버전)
- Visual Studio Build Tools의 "C++를 사용한 데스크톱 개발"
- [NSIS 3](https://nsis.sourceforge.io/): 설치 파일을 만들 때만 필요해요.

```powershell
git clone https://github.com/Taruboy/tracelog.git
cd tracelog
cargo build --release
```

`target/release`에 `tracelog.exe`와 `tracelog-viewer.exe`가 생겨요.

| 명령 | 하는 일 |
| --- | --- |
| `cargo test` | Rust 테스트 |
| `node --test crates/viewer/tests/*.test.mjs` | 화면 테스트 (Node.js 22 이상) |
| `cargo run --release --example mock -- target/mock 2026-12-28` | 예시 하루 기록 만들기 |
| `target/release/tracelog-viewer --data-dir target/mock` | 예시 기록 열기 |
| `powershell -ExecutionPolicy Bypass -File scripts/build-installer.ps1` | 설치 파일 만들기 |

### 코드 구조

| 위치 | 내용 |
| --- | --- |
| `crates/daemon/` | 수집기. 입력과 앱 전환을 받아 저장해요 (Rust, Windows API) |
| `crates/viewer/` | 뷰어 (Tauri 2, 번들러 없는 HTML/CSS/JS) |
| `crates/core/` | 저장 형식, 하루 집계 (Rust) |
| `site/` | 소개 페이지 |
| `docs/` | 기획서와 결정 기록 |

## 라이선스

[MIT](LICENSE). 함께 들어 있는 글꼴(JetBrains Mono, Pretendard, Inter)은 [SIL Open Font License](site/fonts/Pretendard-LICENSE.txt)를 따라요.
