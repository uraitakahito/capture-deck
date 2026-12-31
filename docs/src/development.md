# 開発

## 作り

| 所 | 中身 |
|---|---|
| `crates/server` | 画面を配る server（`capture-deck-server`）。127.0.0.1 だけで待ち受け、サインインと、capture-ledger への中継を持つ |
| `crates/app` | 画面（egui）。WebAssembly にして、server が配る |
| `crates/core` | server と画面の両方が使う、型と計算（画面の path・見せ方・読んだ答えの形） |
| `e2e/` | 本物のブラウザで見る試験（Playwright） |
| `ci/` | build と検査の script |
| `docs/` | この本 |

## 確かめる

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
ci/check-hygiene.sh        # 入れてはいけない字（home の path・mail・鍵）と、秘密の走査
```

画面の描きは、`crates/app` の試験（egui_kittest）が、部品を名で引いて見ます。ブラウザは、要りません。

### capture-workbench と比べる試験

capture-deck は、capture-workbench の画面を作り直した物です。同じ要求への server の答えと、画面の決め（数の字・並べ方・URL の形）を、capture-workbench の code と並べる試験が在ります。capture-workbench の checkout の場所を渡した時だけ、流れます（`node` が要ります）。

```sh
DECK_COMPARE_WORKBENCH=../capture-workbench cargo test --locked -p capture-deck --test compare
```

### ブラウザの試験

`e2e/` の試験は、画面を、Chromium・Firefox・WebKit で開いて、ブラウザごとに違いうる所（起動する・3 つの見せ方を描ける・表の画面を開ける・キーが届く・console に誤りが無い）を見ます。server は、サインインの設定なしで起動するので、capture-ledger は要りません。

```sh
ci/build-web.sh                          # 画面を WebAssembly にする
cargo build --locked -p capture-deck     # その画面を埋め込んだ server（e2e が起動する）
cd e2e && pnpm install --frozen-lockfile && pnpm exec playwright install chromium firefox webkit
pnpm test                                # 1 つの engine だけなら pnpm test --project firefox
```

試験は、1 回の描きにかかった時間（画面が、`<body>` の `data-frame-ms` に書く）と、描く道（WebGPU か WebGL2）を、記録に残します。

> WebKit は、Safari と同じ engine ですが、Safari そのものではありません。GPU の無い所（CI の runner など）では、GPU を使わない描き方に成るので、量った時間は、実機の速さではありません。

## 依存を足す・上げる

画面（WebAssembly）に入る、第三者の crate と font の、許しの文の一覧（`licenses/web.third-party.txt`）を、作り直します。上の帯の右の端の「ライセンス」（サインインしている時は、名の選びの中）が、この一覧を開きます。

```sh
ci/licenses.sh             # cargo-about が要る。CI の job licenses が、ずれを見張る
```

## この本を直す

章は、日本語を `docs/src/` に、英語を `docs/en/` に、同じ file の名で書きます。片方だけを直さないでください。

```sh
ci/docs-build.sh           # mdbook が要る（バージョンは .github/workflows/docs.yml の env）
```

この script は、本を作る前と後に、次を見ます。

- 2 冊の章の file の名が、揃っているか
- 章の中の相対の link が、同じ冊の中の、在る file を指すか
- 本の中の絵が、重すぎないか（1 枚 150 KiB・合わせて 1 MiB まで）
- 図の SVG が、元の file と揃っているか
- mdbook が、警告や誤りを出さないか
- 英語の本に、日本語が残っていないか

本は、バージョンの tag（`v*`）を push した時に、GitHub Pages に出ます。

「CHANGELOG」のページは、本を作る時に、repo の根の `CHANGELOG.md` を取り込みます。変えた事は、そちらにだけ書きます。link は、本でも開けるように、`https://` から書きます。英語のページは、GitHub の `CHANGELOG.md` への link だけです。

### 図

図は、[Archify](https://github.com/tt-a1i/archify) で描いた SVG です。描くのには、[roster](https://github.com/uraitakahito/roster) の `roster figure` を使います。`docs/figures/` に、1 つの図につき、次の 3 つを置きます。英語の図は、名の後ろに `-en` を付けます。

| file | 何か |
|---|---|
| `<名>.draft` | 下書き。人が書いて直すのは、これだけ |
| `<名>.json` | 下書きから作った、Archify の入力 |
| `<名>.svg` | 描いた図。本に埋まる |

章には、`<figure data-archify="<名>"></figure>` を 1 行で書きます。`ci/docs-build.sh` が、そこに SVG を埋めます。やりとりの図は、埋める時に、左右の空きを切って文の幅まで広げ、区切りの枠を箱の外まで広げます（`ci/docs-figures.pl`）。図を直す時は、日本語と英語の下書きを両方直し、それぞれ描き直して、3 つとも commit します。

```sh
roster figure setup                                  # 初めの 1 度だけ（Archify を取ってくる）
roster figure draft docs/figures/sign-in.draft       # .json を作る
roster figure svg docs/figures/sign-in.draft --out docs/figures/sign-in.svg
```

SVG は、元の file の hash を持っています。描き直し忘れると、`ci/docs-build.sh` が落ちます。本を作るだけなら、Archify も roster も要りません。

### 画面の写し

**写しは、作り物のデータの画面だけを撮ります。** サインインの設定をしていない server で開いた画面は、capture-ledger に訊かず、example の host の作り物しか出せません。サインインした画面（本物のクロール・人の名・組織の名が出ます）は、撮りません。

1. サインインの設定（`DECK_OIDC_*`・`DECK_SESSION_FILE`）を外して、server を起動する
2. 画面に「作り物のデータ」の注が出ている事を見る。注を出さない画面（アーカイブの一覧と、アーカイブ 1 つの画面）は、先にクロールの一覧で注を見てから、同じ server のまま開いて撮る
3. 撮った絵を、置く前に、1 枚ずつ見る
4. WebP に縮めて、`docs/src/images/` と `docs/en/images/` に置く

この repo は public です。秘密・手元の path・本物のデータの写しを、入れないでください。
