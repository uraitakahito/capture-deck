# 変えた事

版ごとに、変えた事を書く。出す前の物は「Unreleased」に書き、出す時に節の名を版に替える。

## Unreleased

## 0.2.0

段 1（サインインと中継）。サインインして、capture-ledger の本物のクロールの一覧を出す所まで。ページ（リンクの構成）は、まだ読まない（卓と空間の図は、本物のクロールでは空）。サインインの設定が無ければ、今までどおり、作り物のデータで動く。

- サインインの芯: PKCE・state・戻り先の検査・セッションの置き場（メモリ。30 日と数の上限）・セッションの cookie・IdP へ回す URL。capture-workbench の決まりを写した。
- IdP と話す所: discovery を読む・code を token に替える・refresh token で取り直す・IdP からも出る URL。送る先は、この機械の中の http だけ。
- サインインの道: `/login`・`/callback`・`/logout`。設定（`DECK_OIDC_ISSUER`・`DECK_OIDC_CLIENT_ID`）が在れば、画面は、サインインした人にだけ配る。無ければ、今までどおり誰にでも配る。`/healthz` に、設定の有る無し（`signIn`）と、この要求の人（`signedIn`）を足した。
- capture-ledger への中継（`/api/*`）: サインインした人の token を付けて運び、答えをそのまま返す。401 で 1 度だけ取り直す。書く道は、決まった形の POST だけで、この画面のページからの JSON だけを受ける（1 MiB まで）。中継の先は `DECK_LEDGER_URL`（既定 `http://127.0.0.1:7070`。この機械の中の http だけ）。
- WACZ の中身を読む道（`/wacz/<id>/<op>`。検証・行・レコード・レコードの本文の 6 つ）: capture-ledger に署名付きの URL をもらい、WACZ を検証する daemon（`DECK_VALIDATOR_URL`。既定 `http://127.0.0.1:7180`）に渡して、答えを返す。署名付きの URL は、外へ出さない（検証の daemon の答えに混ざっていても、消してから返す）。
- 中継の字の道と、WACZ の JSON の答えに、`Cache-Control: no-store` を付ける。
- 画面が、server に訊く: 起きた時に `/healthz` を訊き、サインインしていれば、名と組織を上の帯に出し、capture-ledger のクロールの一覧（`/api/crawls`）を読んで、作り物のデータと入れ替える。サインインの設定が無い server では、今までどおり作り物のデータを出す。ページ（リンクの構成）は、まだ読まない。
- 比べの試験を足した: capture-workbench の server（版を決めて取る）と、この server に同じ要求を送り、答えと、上流へ運んだ物を比べる。違ってよいのは、わざと違える所だけ。

## 0.1.0

段 0（骨と量り）。動くのは、作り物のデータで 3 つの見せ方を開く所まで。サインインと capture-ledger への中継は、まだ無い。

- repo の骨を置いた: Rust の workspace（server・core・app）、CI（test・web・hygiene・advisories）、public の repo の守り（止める字の検査と秘密の走査）。
- server（capture-deck-server）: 127.0.0.1 だけで待ち受け（既定は 7090 番）、自分宛ての `Host` の要求だけを受けて、画面と `/healthz` を返す。サインインと中継は、まだ無い。
- 画面: 上の帯に名と、3 つの見せ方（表・卓・空間）の切り替え。見せ方ごとに色の組が替わり、URL の `?view=` に残る。
- 3 つの見せ方の骨を、作り物のデータ（example の host）で描く: 表（クロールの一覧と、選んだクロールの様子）・卓（クロールの列・深さの輪・計器・コマンドの行）・空間（リンクの構成を 3D に置いて回す）。本物のデータには、まだつないでいない。
- にじむ光の試し: 卓と空間の、済んだページの点の下に、光の粒を GPU で足し重ねて描く（ブラウザの時だけ）。
- 画面に入っている第三者の crate と font の、許しの文の一覧を、上の帯の「ライセンス」から開ける（`/static/licenses.txt`。`ci/licenses.sh` が作り、CI がずれを見張る）。
