# capture-deck

Web Capture を開発するときに手元で開く画面。Rust と WebAssembly で動き、egui で描く。サインインして、capture-ledger のクロールを、3 つの見せ方（表・卓・空間）で見る。アーカイブと、その検証・検索・robots.txt の例外・定期実行と、回ごとの前回からの変化・同じ URL の取り込みの履歴と、2 本の差分・クロールごとのリンクの構成・登録済みの capture scripts の本文は、表で見る。使い方は、[説明書](https://uraitakahito.github.io/capture-deck/)（`docs/`）に、版ごとに変えた事は、[CHANGELOG.md](CHANGELOG.md) に書く。

A screen you open locally while developing Web Capture. It runs on Rust and WebAssembly and is drawn with egui. After signing in, it shows capture-ledger's crawls in three views (table, deck, space); archives, their validation, search, robots.txt exemptions, schedules with each run's changes since the previous run, the history of a URL with the diff between two captures, each crawl's link structure, and the source of the registered capture scripts open in the table view. The [manual](https://uraitakahito.github.io/capture-deck/en/) (`docs/`) explains how to use it, and [CHANGELOG.md](CHANGELOG.md) lists what changed in each version.

## 作り / Layout

| 所 | 中身 |
|---|---|
| `crates/server` | 画面を配る server（`capture-deck-server`）。127.0.0.1 だけで待ち受ける |
| `crates/app` | 画面（egui）。WebAssembly にして、server が配る |
| `crates/core` | server と画面の両方が使う型と計算（画面の path・見せ方） |
| `ci/` | build と検査の script |

## 動かす / Run

```sh
ci/build-web.sh                         # 画面を WebAssembly にする
cargo run --release -p capture-deck     # http://127.0.0.1:7090/ で待ち受ける
```

待ち受ける所は環境変数 `DECK_LISTEN`（`127.0.0.1:<port>`）で替えられる。127.0.0.1 のほかでは起きない。

サインインは、環境変数 `DECK_OIDC_ISSUER`（IdP の発行元の URL。この機械の中の http だけ）と `DECK_OIDC_CLIENT_ID`（IdP に登録した client の ID。secret は無い）を両方書くと有効になり、画面は、サインインした人にだけ配る。IdP に登録する戻り先は `http://127.0.0.1:<port>/callback`、サインアウトの後の戻り先は `http://127.0.0.1:<port>/login`。両方書かなければ、サインイン無しで動く（片方だけでは起きない）。

セッション（サインインした人の token）は、server のメモリに持つので、server を起こし直すと、サインインし直しになる。環境変数 `DECK_SESSION_FILE`（絶対の path）を書くと、セッションをその file にも写し、起こし直しても切れない（手元の開発の環境のための物）。**この file には、cookie の値と token が載る**（権限は 0600。開かない・写さない・repo の中に置かない）。相対の path と、サインインの設定が無い時は、起きない。

サインインが有効な時、`/api/*` は capture-ledger へ中継する（その人の token を付ける。token はブラウザへ渡さない）。中継の先は環境変数 `DECK_LEDGER_URL`（既定 `http://127.0.0.1:7070`。この機械の中の http の origin だけ）。`/wacz/*` は、capture-ledger に署名付きの URL をもらい、WACZ を検証する daemon（`DECK_VALIDATOR_URL`。既定 `http://127.0.0.1:7180`）に渡す。

## 確かめる / Check

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
ci/check-hygiene.sh                     # 入れてはいけない字（home の path・mail・鍵）と、秘密の走査
```

ページが多い時の描きを見るには、サインイン無しで起こして、`/crawls?view=deck&sample=1500` を開く（作り物のデータのページが、その数になる。5000 まで）。画面は、1 回の描きにかかった時間の平均（ミリ秒）を、`<body>` の `data-frame-ms` に書く。

比べの試験（`crates/server/tests/compare.rs`）は、capture-workbench の server と、この server に同じ要求を送って、答えを比べる。capture-workbench の checkout の場所を渡した時だけ流れる（`node` が要る。相対の path は、この repo の根から解く）。

```sh
DECK_COMPARE_WORKBENCH=../capture-workbench cargo test --locked -p capture-deck --test compare
```

同じ変数で、画面の決め（クロールの様子の分けと数の字・新しいクロールの本文と確かめの問い合わせ・アーカイブの絞りの条件・検証の結論と並べ方・検索の語の読み書きと答えの読み方・例外の並べ方と権限の出し分け・予定の帯と読み直しの間・リンクの構成の内訳と木の畳み方・変化の目次と差分の行・URL の履歴の行の印と 2 本の選び・Capture scripts の URL と既定の版・WACZ の中身の木と印とレコードの種別・経緯の軸と帯と要求の並べ方・クロールの規則の判断の数と robots.txt の行の印・新しいクロールの、走らせる capture scripts の顔ぶれと順と変数・型の誤りと直し方の読み方）を、capture-workbench の画面の関数（`public/format.js`・`start.js`・`archives.js`・`check.js`・`search.js`・`exemptions.js`・`schedules.js`・`links.js`・`changes.js`・`history.js`・`reading.js`・`wacz-view.js`・`timeline.js`・`decisions.js`・`robots.js`）と並べる試験（`crates/core/tests/workbench_parity.rs`）も流れる。

ブラウザの試験（`e2e/`。Playwright）は、画面を、本物のブラウザ（Chromium・Firefox・WebKit）で起こして、ブラウザごとに違いうる所（起きる・3 つの見せ方を描ける・表の画面を開ける・キーが届く・console に誤りが無い）を見て、1 回の描きの時間を記録に残す。server は、サインインの設定なしで起こすので、画面は作り物のデータを出す（capture-ledger は要らない）。WebKit は、Safari と同じ engine だが、Safari そのものではない。GPU の無い所（CI の runner など）では、GPU を使わない描き方に成るので、量った時間は、実機の速さではない。

```sh
ci/build-web.sh                          # 画面を WebAssembly にする
cargo build --locked -p capture-deck     # その画面を埋め込んだ server（e2e が起こす）
cd e2e && pnpm install --frozen-lockfile && pnpm exec playwright install chromium firefox webkit
pnpm test                                # 1 つの engine だけなら pnpm test --project firefox
```

説明書（`docs/`。mdBook。日本語は `docs/src/`、英語は `docs/en/`）は、`ci/docs-build.sh` で作る（`mdbook` が要る。章の揃い・link・絵の重さ・英語の本に残った日本語も見る）。版の tag（`v*`）を push すると、GitHub Pages に出る。**画面の写しは、作り物のデータの画面だけ**（サインインの設定の無い server で撮る。`docs/src/development.md` の「画面の写し」）。

依存を足す・上げる時は、`ci/licenses.sh` で第三者の許しの文の一覧（`licenses/web.third-party.txt`）も作り直す（cargo-about 0.9.3 が要る。CI の `licenses` が、ずれを見張る）。

この repo は public。秘密・手元の path・本物のデータの写しを入れない。

## License

[Unlicense](LICENSE)
