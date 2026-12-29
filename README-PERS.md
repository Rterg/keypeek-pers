# KeyPeek-Pers

[KeyPeek](https://github.com/srwi/keypeek)을 개인용으로 포크한 것이다. 각인이 없는 Charybdis 4x6 키보드를 누워서 쓸 때, 지금 켜진 레이어와 각 키의 기능을 화면 위 투명 오버레이로 항상 볼 수 있게 한다.

원본 KeyPeek의 설명은 [README.md](README.md)에 그대로 있다. 이 문서는 포크에서 추가한 것만 다룬다.

## 추가된 기능

| 기능 | 설명 |
| --- | --- |
| 상시 표시 | 실행 직후부터 오버레이가 보이고, 기본 레이어에서도 유지된다. 원본의 "레이어가 바뀔 때만 뜨는 팝업" 방식도 설정에서 고를 수 있다. |
| 표시 토글 단축키 | 전역 단축키로 오버레이를 숨기거나 다시 보인다. 기본값은 `F13`(키보드 펌웨어의 토글 키). 설정 창에서 단축키 칸을 누른 뒤 원하는 키를 누르면 바뀌고, 바꾼 값은 저장된다. |
| 포인터 위치로 이동 | `F14`를 누르면 오버레이의 가운데가 마우스 포인터 위치로 온다. 누르고 있으면 포인터를 따라다니고, 떼면 그 자리에 저장된다. 다른 모니터로도 옮겨지고, 숨겨져 있었다면 다시 보인다. 키보드에서는 Code 레이어의 `Q`(한/영을 누른 채 `Q`)이다. |
| 자동 연결 | 마지막으로 연결한 키보드를 기억해 시작할 때 바로 연결한다. 키보드가 아직 꺼져 있으면 5초마다 다시 찾아서, 켜지는 대로 연결한다. |
| 트랙볼 모드 | 트랙볼 자리에 지금 모드(Pointer / Scroll / Precision)를 보여 준다. 레이어별 모드는 설정에서 정한다. 기본값은 레이어 1 = Scroll. |
| 트랙볼 속도 | 설정 창의 **Trackball Speed**에서 포인터(CPI), 스크롤(%), 느린 모드(%) 속도를 바꾼다. 바로 적용되고 키보드에 저장된다. 트랙볼 모듈이 든 펌웨어에 연결했을 때만 보인다. |
| 느린 모드 | 레이어 전환 키를 짧게 누르면 레이어가 바뀌고, 누르고 있으면 트랙볼이 느려진다. 누르는 동안 트랙볼 자리에 `Precision`(스크롤 레이어에서는 `Slow scroll`)이 나온다. |
| 한/영 표시 | 지금 입력 중인 창의 한/영 상태를 좌우 스위치로 보여 준다. 테두리 있는 판이 왼쪽이면 `A`(영어), 오른쪽이면 `한`이다. 게임처럼 상태를 알 수 없는 창에서는 판이 사라지고 점선 테두리와 `?`가 나온다. |
| 배터리 | 한/영 표시의 왼쪽과 오른쪽에 그쪽 반쪽의 배터리를 그림과 숫자로 보여 준다. 설정한 값 이하로 내려가면 빗금 무늬가 되고 숫자에 `!`가 붙는다. 값을 모르는 쪽은 점선으로 나오고, 둘 다 모르면 숨는다. |
| 조합키 표시 | 가운데에 위에서부터 Caps, Shift, Ctrl, Alt, Win이 키보드의 줄에 맞춰 세로로 있다. 누르고 있거나 켜져 있으면 오른쪽으로 밀려 나오면서 밝은 판으로 바뀐다. |
| 시작 안내 | 키보드를 찾거나 연결하는 동안(블루투스는 13초쯤 걸린다) 오버레이 자리에 진행 상황과 지난 시간을 보여 준다. 키보드를 찾지 못하면 20초 뒤 안내만 사라지고 찾기는 계속한다. |
| 위치와 투명도 | 설정 창이 열려 있는 동안 오버레이를 끌어서 옮길 수 있고, 위치는 저장된다. 투명도 슬라이더와 모니터 선택이 있다. |
| 가상 Charybdis | 키보드 없이 개발하고 확인하기 위한 가상 키보드. 펌웨어 저장소의 키맵과 키 배치 파일을 직접 읽는다. |

## 쓰는 방법

1. `target\release\keypeek.exe`를 실행한다. 처음에는 설정 창이 뜬다.
2. Device에서 키보드를 고르고 Connect를 누른다. 다음 실행부터는 자동으로 연결된다.
3. 설정 창을 닫으면 오버레이만 남는다. 오버레이는 마우스 클릭을 통과시킨다.
4. 설정 창은 작업 표시줄 오른쪽 트레이의 KeyPeek 아이콘으로 다시 연다.

추가 설정은 설정 창의 **KeyPeek-Pers** 묶음에 있다.

### 게임 위에 표시하기

오버레이는 일반 창 위에 그려지는 "항상 위" 창이다. **전용 전체화면(Exclusive Fullscreen) 게임 위에는 Windows의 제약으로 표시할 수 없다.** 게임의 화면 모드를 **테두리 없는 창(Borderless Windowed)** 으로 바꿔서 쓴다.

### 키보드 펌웨어

레이어와 배터리 정보는 키보드가 보내 줘야 알 수 있다. 짝이 되는 펌웨어 저장소(`zmk-for-charybdis`의 `pers` 브랜치)에 다음이 들어 있다.

- KeyPeek용 모듈 두 개(`zmk-raw-hid`, `zmk-keypeek-layer-notifier`): 레이어와 키 눌림을 보낸다.
- 배터리 모듈(`modules/keypeek-pers-battery`): 양쪽 배터리를 보낸다. 패킷 형식은 그 폴더의 README에 있다.
- 트랙볼 모듈(`modules/keypeek-pers-trackball`): 트랙볼 속도를 조절하고, 느린 모드 키(`&to_slow`)를 제공한다.

펌웨어를 올린 뒤에는 Windows에서 블루투스 페어링을 한 번 지우고 다시 연결해야 새 통신 채널이 열린다.

## 빌드

Rust가 설치된 Windows에서:

```powershell
cargo build --release        # 실행 파일: target\release\keypeek.exe
cargo test --workspace --exclude keypeek-web
```

`cargo test`만 실행하면 일부만 돈다. 위 명령으로 전체를 돌린다.

## 키보드 없이 확인하기 (가상 Charybdis)

가상 키보드는 `..\zmk-for-charybdis\config` 폴더가 있으면 기기 목록에 **Virtual Charybdis**로 나타난다. 연결하면 설정 창에 **Virtual Keyboard** 패널이 생기고, 거기서 레이어를 바꾸거나 키를 누르거나 배터리 값을 넣을 수 있다.

개발할 때 쓰는 환경 변수:

| 환경 변수 | 뜻 |
| --- | --- |
| `KEYPEEK_PERS_AUTOCONNECT=virtual` | 시작하자마자 가상 키보드에 연결한다. |
| `KEYPEEK_PERS_ZMK_CONFIG=<폴더>` | 가상 키보드가 읽을 ZMK config 폴더를 바꾼다. |
| `KEYPEEK_PERS_VIRTUAL_LAYERS=2` | 연결 직후 켜 둘 레이어(비트마스크, 2 = 레이어 1). |
| `KEYPEEK_PERS_VIRTUAL_BATTERY=92,15` | 연결 직후의 배터리 값(오른쪽, 왼쪽). |
| `KEYPEEK_PERS_SHOW_SETTINGS=1` | 시작할 때 자동으로 연결해도 설정 창을 열어 둔다. |
| `KEYPEEK_PERS_CONFIG=<파일>` | `pers.ini` 위치를 바꾼다. 실제 설정을 건드리지 않고 시험할 때 쓴다. |

## 설정 파일

추가 설정은 원본 설정(`settings.ini`)과 같은 폴더의 `pers.ini`에 따로 저장된다. Windows에서는 `%APPDATA%\srwi\KeyPeek\config\pers.ini`이다. 설정 창에 없는 값 하나는 여기서 직접 고친다.

- `trackball_position=11.75,5.25`: 트랙볼 표시의 중심 위치. 단위는 키 한 칸이고, 오버레이의 왼쪽 위 모서리가 기준이다.

## 원본 업데이트 받기

추가 코드는 새 파일에 모아 두었고, 원본 파일은 몇 줄씩만 고쳤다. 그래서 원본의 새 버전을 비교적 쉽게 합칠 수 있다.

```powershell
git fetch upstream
git merge upstream/master    # pers 브랜치에서 실행
```

충돌이 난다면 아래 파일일 가능성이 높다. 각 파일에서 `pers`라는 단어가 들어간 줄만 살리면 된다.

| 원본 파일 | 고친 내용 |
| --- | --- |
| `crates/keypeek-protocol/src/protocols/mod.rs` | 가상 키보드용 연결 종류 추가, 배터리·트랙볼 패킷 가로채기 한 줄 |
| `crates/keypeek-protocol/src/firmware/mod.rs` | 가상 키보드 등록 |
| `crates/keypeek-protocol/src/firmware/zmk/driver.rs` | 연결 직후 배터리·트랙볼 값 요청 두 줄, 트랙볼 속도 전송 한 줄 |
| `crates/keypeek-protocol/src/firmware/zmk/presenter.rs` | 느린 모드 키를 레이어 키 모양으로 표시 |
| `crates/keypeek-protocol/src/application/session.rs` | 상시 표시 중에는 키 신호마다 다시 그리기 한 줄 |
| `crates/keypeek-protocol/src/lib.rs`, `crates/keypeek-presentation/src/lib.rs`, `crates/keypeek-desktop/src/lib.rs` | `pers` 모듈 선언 |
| `crates/keypeek-presentation/src/overlay_window/desktop.rs` | 표시 판정, 위치, 투명도, 상태 표시 연결 |
| `crates/keypeek-presentation/src/overlay_window/ui_settings.rs` | 설정 창에 패널 두 개 추가 |
| `crates/keypeek-desktop/src/eframe_host.rs` | 단축키, 입력 상태, 모니터, 자동 연결 서비스 시작 |
| `crates/keypeek-desktop/Cargo.toml` | Windows API 기능 두 개 추가 |

새로 추가한 폴더는 `crates/keypeek-protocol/src/firmware/virtual_kbd/`, `crates/keypeek-protocol/src/pers/`, `crates/keypeek-presentation/src/pers/`, `crates/keypeek-desktop/src/pers/`이다.

## 알려진 한계

- 한/영 상태는 Windows가 알려 주는 값을 0.2초 간격으로 읽는다. 일부 게임과 관리자 권한으로 실행한 프로그램에서는 읽을 수 없어 `IME ?`가 된다.
- 실행하면 오버레이 창이 잠깐 입력 포커스를 가져간다. 다른 창을 한 번 누르면 돌아간다.
- 추가 기능은 Windows 기준이다. 단축키, 한/영, 조합키, 모니터 선택은 다른 운영체제에서 동작하지 않는다.
- 라이선스는 원본과 같은 GPL-3.0이다.
