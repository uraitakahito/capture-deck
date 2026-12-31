# capture-deck

Web Capture を開発するときに手元で開く画面。capture-ledger のクロールを、3 つの見せ方（表・ダッシュボード・3D）で見る。Rust と WebAssembly で動き、egui で描く。

A screen you open locally while developing Web Capture. It shows capture-ledger's crawls in three views (table, deck, space). It runs on Rust and WebAssembly and is drawn with egui.

## セットアップと起動 / Run

```sh
ci/build-web.sh                         # 画面を WebAssembly にする
cargo run --release -p capture-deck     # http://127.0.0.1:7090/ で待ち受ける
```

サインインの設定をしなければ、作り物のデータで開く。

Without sign-in settings, it opens with sample data.

## 説明書 / Manual

- 使い方・設定・開発のしかた / Usage, settings and development: [日本語](https://uraitakahito.github.io/capture-deck/) / [English](https://uraitakahito.github.io/capture-deck/en/)
- バージョンごとに変えた事 / Changes: [CHANGELOG.md](CHANGELOG.md)

## License

[Unlicense](LICENSE)
