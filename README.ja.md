# <img src="assets/icon.png" width="32" alt=""> Kanade

Windows のタスクバーの中で動く軽量なメディアウィジェットです。
Rust と [GPUI](https://gpui.rs)、[GPUI Kit](https://gpui-kit.com) で作られ、WebView は使いません。

[English](README.md) · [한국어](README.ko.md)

<img src="docs/widget.png" width="340" alt="曲を再生中のウィジェット">

<img src="docs/settings.png" width="600" alt="設定ウィンドウ">

## 機能

- アートワーク、タイトル、アーティストと、シャッフル、前へ、再生、次へ、リピートのボタンを表示します。
- 再生バーのクリックやドラッグで再生位置を変更できます。
- Windows のメディアコントロールに対応したアプリならすべて動作します。Apple Music、Spotify、Cider、foobar2000 のほか、Chrome、Edge、Firefox で再生する YouTube にも対応します。
- 同期歌詞は元の 2 行の中に表示するので、タスクバーは厚くなりません。音節のタイミングがある曲は、音節ごとに色が満ちていき、マウスを重ねるまではボタンの場所まで歌詞が使います。
- タスクバーの色に合わせるので、もとからあったように見えます。
- タスクバーと一緒に隠れ、全画面アプリを遮らず、タスクバーのボタンに場所を譲ります。
- 表示する項目と順序、幅、位置、色、文字サイズなどを変更できます。
- 日本語、英語、韓国語と、ライト/ダークテーマに対応します。

再生中のアプリが対応していないボタンは薄く表示され、シャッフルとリピートは隠れます。Apple Music とブラウザはこの 2 つを提供していません。

## 動作環境

Windows 11、または横向きタスクバーの Windows 10 1903 以降。

## 使い方

`kanade.exe` を実行します。ウィジェットを右クリックすると、設定を開いたり、追従するアプリを選んだりできます。ウィジェットが非表示のときは、もう一度実行すると設定が開きます。

設定は `%APPDATA%\Kanade\settings.json` に保存されます。

## プライバシー

歌詞をオンにしない限り、通信は行いません。オンにすると、次の順に探します。

1. Apple Music では、アプリがこの PC に保存済みの歌詞を使います。どの曲のファイルかを調べるため、カタログ番号を Apple に送信します。公開されていないキャッシュなので、アプリの更新で使えなくなることがあります。
2. GitHub の [AMLL TTML DB](https://github.com/amll-dev/amll-ttml-db) から、索引と見つかった曲のファイルをダウンロードします。
3. [LRCLIB](https://lrclib.net) に曲名とアーティスト名を送信します。この歌詞は行単位です。

## ビルド

[rustup](https://rustup.rs) と Visual Studio C++ Build Tools をインストールして実行します。

```sh
cargo build --release
```

## ライセンス

[MIT](LICENSE)。アイコンは [Phosphor](https://phosphoricons.com)（MIT）です。
