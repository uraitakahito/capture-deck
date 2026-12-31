# セットアップと起動

## 前提条件

- Rust（バージョンは、リポジトリの `rust-toolchain.toml` で指定しています。`wasm32-unknown-unknown` ターゲットも、同じファイルで指定しています）
- `curl`・`tar`・`gzip`（画面を build する script が、`wasm-bindgen` の CLI を取るのに使います）

## ブラウザ

画面は、1 枚の canvas に、WebGPU か WebGL2 で描きます。**どちらも使えないブラウザでは、画面は起動せず、「画面を起こせません」と、訳を出します。**

| ブラウザ | 試験で見た事 |
|---|---|
| Chrome（Chromium） | 試験では、GPU を使わずに WebGL2 を描かせる起動オプションを付けて、起動する・描ける。起動オプションを付けない Chrome が、GPU の無い機械で描けるかは、試験していない |
| Firefox | WebGL2 が使えれば、起動する・描ける（GPU の在る機械。GPU が無くても、GPU を使わずに WebGL を描く形なら）。**Firefox が WebGL を止めている所（GPU の無い機械の、画面の無い起動のしかたなど）では、起動しない** |
| Safari | 同じ engine（WebKit）の試験用の build で、起動する・描ける。Safari そのものでは、試験していない |

音（[設定](settings.md)）は、ブラウザが、人が画面を押す前の音を止めるので、音を入れた URL で開いた直後は、画面を 1 度押すか、キーを打つまで、鳴りません。

## 起動する

repo の根で打ちます。

```sh
ci/build-web.sh                         # 画面を WebAssembly にする
cargo run --release -p capture-deck     # http://127.0.0.1:7090/ で待ち受ける
```

ブラウザで `http://127.0.0.1:7090/` を開きます。サインインの設定をしていなければ、作り物のデータの画面が開きます。

## 環境変数

| 名 | 何を決めるか | 既定 |
|---|---|---|
| `DECK_LISTEN` | 待ち受ける所（`127.0.0.1:<port>`）。127.0.0.1 のほかでは、起動しません | `127.0.0.1:7090` |
| `DECK_OIDC_ISSUER` | サインインに使う IdP の、発行元の URL（この機械の中の http だけ） | 無し |
| `DECK_OIDC_CLIENT_ID` | IdP に登録した client の ID（secret は、ありません） | 無し |
| `DECK_SESSION_FILE` | セッションを写す file（絶対の path）。書くと、server を起動し直しても、サインインが切れません。**サインインの設定（上の 2 つ）と一緒に書きます**（相対の path・サインインの設定が無い時は、server が起動しません） | 無し（メモリだけ） |
| `DECK_LEDGER_URL` | capture-ledger の場所（この機械の中の http の origin だけ） | `http://127.0.0.1:7070` |
| `DECK_VALIDATOR_URL` | WACZ を検証する daemon の場所（この機械の中の http の origin だけ） | `http://127.0.0.1:7180` |

## サインイン

`DECK_OIDC_ISSUER` と `DECK_OIDC_CLIENT_ID` を、両方書くと、サインインが有効になり、画面は、サインインした人にだけ配ります。片方だけでは、起動しません。両方書かなければ、サインイン無しで動きます（作り物のデータ）。

IdP に登録する戻り先は、次の 2 つです。

| 何の戻り先か | URL |
|---|---|
| サインインの後 | `http://127.0.0.1:<port>/callback` |
| サインアウトの後 | `http://127.0.0.1:<port>/login` |

サインインが有効な時、画面が訊く `/api/*` は、server が、その人の token を付けて、capture-ledger へ中継します。**token は、ブラウザへ渡しません。**

### サインインして、使えるようになるまで

認証（誰なのか）と、認可（何をしてよいか）は、別の所が受け持ちます。

- **認証**: IdP が、本人を確かめます。capture-deck の server は、IdP から受け取った token を持ち、ブラウザには、セッション ID の cookie だけを渡します。
- **認可**: capture-ledger が、token を検証して、見てよい物と、してよい操作を決めます。capture-deck は、権限を決めません。

<figure data-archify="sign-in"></figure>

図: OpenID Connect の認可コードフロー（PKCE 付き）でサインインし、`/api/*` を使うまで。実線はリクエスト、破線は応答とリダイレクト、赤は、期限の切れた token への 401。

access token の期限が切れたら、server が、refresh token で新しい token を受け取り、同じリクエストを 1 度だけ送り直します。IdP が断ったら、そのセッションを消し、画面は、サインインからやり直します。

## セッションの file

セッション（サインインした人の token）は、server のメモリに持ちます。`DECK_SESSION_FILE` を書くと、その file にも写します。

> **この file には、cookie の値と token が載ります。** 権限は 0600 です。開かない・写さない・repo の中に置かない、を守ってください。

## 作り物のデータで見る

サインインの設定をせずに起動すると、capture-ledger が無くても、3 つの見せ方と、表の画面を開けます。ページが多い時の描きを見るには、`/crawls?view=deck&sample=1500` のように、`sample=<数>` を付けて開きます（5000 まで）。
