//! 人の名乗りの芯 —— IdP のサインイン（authorization code と PKCE）の途中と、その token を持つセッション。
//!
//! 入出力の無い芯（[`flow`]・[`http`]。時計と乱数は、呼ぶ側が渡す）と、IdP と話す所（[`idp`]）と、その 2 つを束ねる
//! まとめ役（[`service`]）。道（`/login`・`/callback`・`/logout`）は [`crate::signin`] に在り、まとめ役を呼ぶだけ。
//! 手本は capture-workbench の `src/auth.mjs`。同じ決まりを写し、変えた所は下の表のとおり。
//!
//! | 決まり | capture-workbench | ここ |
//! |---|---|---|
//! | state | 16 byte の乱数・1 度だけ・10 分 | 同じ（[`flow::Pending`]） |
//! | PKCE | verifier は 32 byte の乱数・challenge は S256 | 同じ（[`flow::Pkce`]） |
//! | 戻り先 | 画面の path だけ。ほかは `/` | 同じ（`capture_deck_core::screen::is_back_path`） |
//! | セッションの id | 24 byte の乱数 | 同じ |
//! | セッションの置き場 | メモリと、dev だけ file | 同じ（[`store`]。file は、設定 `DECK_SESSION_FILE` で場所を渡した時だけ。発行元は、いつも、この機械の中の IdP なので、「dev だけ」の見分けは要らない。相対の path と、サインインの設定が無いのに場所が書いてある時は、黙ってメモリだけにせず、起きる時に断る。読む前に、ふつうの file で、持ち主のほかに権限が無い事を見る。起きた時に捨てた行が在れば、すぐ書き直す） |
//! | セッションの寿命と数 | 期限も上限も無い | サインインから 30 日・[`flow::MAX_SESSIONS`] 個まで（手元の 1 人の道具なので、ブラウザ数個と、サインアウトせずに閉じた分を見込んだ数。超えたら、サインインの古い物から捨てる） |
//! | サインインの途中の数 | 上限が無い | [`flow::MAX_PENDING`] 個まで（超えたら、古い物から捨てる）。捨てる形でも、よそのページに追い出させないために、下の行で絞る |
//! | サインインの道を叩ける要求 | GET なら、どれも | ブラウザがページを開く時の要求だけ（[`crate::signin::is_navigation`]）。絵・script・`fetch`・枠の中・先読み・WebSocket の形と、ブラウザの見出し（`Sec-Fetch-Dest`・`Sec-Fetch-Mode`）の無い要求は断り、HEAD も受けない |
//! | 新しくサインインした時の、前のセッション | 残る | そのブラウザの前のセッション（cookie の物）を消す |
//! | cookie の名 | `workbench_session` | [`http::SESSION_COOKIE`]（127.0.0.1 の cookie は port をまたいで届くので、名を分ける） |
//! | IdP の行き先 | どこでも | この機械の中の http だけ（発行元も、discovery の言う行き先も。host は `127.0.0.1` か `[::1]` の字だけで、`localhost` も受けない。[`crate::outbound`]） |
//! | IdP の答えに待つ長さと大きさ | 上限が無い | [`idp::PATIENCE`] と 256 KiB |
//! | IdP が断った時の誤りの文 | 答えの本文の頭 200 字を載せる | 状態の番号と、誤りの名（`invalid_grant` の形の時だけ）を載せる |
//! | 取り直しで IdP に届かない時 | 誤りを投げる（セッションは残る） | セッションを残し、届かないと答える（[`Renewal::Unavailable`]） |
//! | 取り直しを IdP の側の誤り（5xx）や、待たせる答え（408・429）が断った時 | セッションを消す | セッションを残す（消すのは、IdP が 400・401・403 で断った時だけ） |
//! | 並んだ取り直し（並んだ要求が、そろって 401 を受けた時） | 並べて IdP に訊く（IdP が refresh token を入れ替える時、断られた方がセッションを消す） | 1 つずつ走らせ、前の取り直しが新しい token を置いていれば、IdP に訊かない |
//! | discovery の言う発行元 | 見ない | 設定の発行元と違えば断る |
//!
//! ## 写した試験
//!
//! capture-workbench の `test/auth.test.mjs` を写した。入出力の無い所に当たる物は `flow.rs`・`http.rs` の試験に、
//! IdP と話す物（code を token に替える・取り直す・discovery・IdP からも出る URL）は `tests/auth.rs` に在る（偽の IdP を
//! 127.0.0.1 の空いた port に立てて、本物の HTTP で話す）。セッションを file に置く試験は、`store.rs` の試験と、
//! `tests/auth.rs` の「起こし直しても、サインインが切れない」に在る。
pub mod flow;
pub mod http;
pub mod idp;
pub mod service;
pub mod store;

pub use service::{Auth, Renewal, Restored, SignInError, SignedIn};
