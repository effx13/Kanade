# <img src="assets/icon.png" width="32" alt=""> Kanade

Windows 작업 표시줄 안에서 동작하는 가벼운 미디어 위젯입니다.
Rust와 [GPUI](https://gpui.rs), [GPUI Kit](https://gpui-kit.com)으로 만들었고 웹뷰를 쓰지 않습니다.

[English](README.md) · [日本語](README.ja.md)

<img src="docs/widget.png" width="340" alt="노래를 재생 중인 위젯">

<img src="docs/settings.png" width="600" alt="설정 창">

## 기능

- 앨범 아트, 제목, 아티스트와 셔플, 이전, 재생, 다음, 반복 버튼을 보여 줍니다.
- 재생 바를 클릭하거나 끌어서 재생 위치를 바꿉니다.
- Windows 미디어 컨트롤을 지원하는 앱이면 모두 동작합니다. Apple Music, Spotify, Cider, foobar2000은 물론 Chrome, Edge, Firefox에서 재생하는 YouTube도 됩니다.
- 실시간 가사를 기존 두 줄 안에 표시하므로 작업 표시줄이 두꺼워지지 않습니다. 음절 타이밍이 있는 곡은 음절마다 차오르고, 마우스를 올리기 전까지는 버튼 자리까지 가사가 씁니다.
- 작업 표시줄의 색을 따라가므로 원래 있던 것처럼 보입니다.
- 작업 표시줄과 함께 숨고 나타나며, 전체 화면 앱을 가리지 않고, 작업 표시줄 버튼에 자리를 내줍니다.
- 표시할 항목과 순서, 너비, 위치, 색, 글자 크기 등을 바꿀 수 있습니다.
- 한국어, 영어, 일본어와 라이트/다크 테마를 지원합니다.

재생 중인 앱이 지원하지 않는 버튼은 흐리게 표시되고, 셔플과 반복은 숨겨집니다. Apple Music과 브라우저는 두 기능을 제공하지 않습니다.

## 요구 사항

Windows 11 또는 Windows 10 1903 이상, 가로 작업 표시줄.

## 사용법

`kanade.exe`를 실행하세요. 위젯을 오른쪽 클릭하면 설정을 열거나 따라갈 앱을 고를 수 있습니다. 위젯이 숨겨져 있으면 한 번 더 실행해 설정을 여세요.

설정은 `%APPDATA%\Kanade\settings.json`에 저장되며, 파일을 직접 고쳐도 바로 적용됩니다.

## 개인정보

가사를 켜지 않으면 네트워크를 전혀 쓰지 않습니다. 가사를 켜면 다음 순서로 찾습니다.

1. Apple Music은 앱이 이 PC에 이미 받아 둔 가사를 씁니다. 어느 곡의 파일인지 알기 위해 카탈로그 번호를 Apple에 보냅니다. 공식 문서에 없는 캐시라서 앱이 업데이트되면 동작하지 않을 수 있습니다.
2. GitHub의 [AMLL TTML DB](https://github.com/amll-dev/amll-ttml-db)에서 색인과 찾은 곡의 파일을 내려받습니다.
3. [LRCLIB](https://lrclib.net)로 곡 제목과 아티스트를 보냅니다. 이 가사는 줄 단위입니다.

## 빌드

[rustup](https://rustup.rs)과 Visual Studio C++ 빌드 도구를 설치한 뒤 실행하세요.

```sh
cargo build --release
```

## 라이선스

[MIT](LICENSE). 아이콘은 [Phosphor](https://phosphoricons.com)(MIT)를 씁니다.
