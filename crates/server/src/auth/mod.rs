//! 人の名乗りの芯 —— IdP のサインイン（authorization code と PKCE）の途中と、その token を持つセッション。
//!
//! ここには、入出力の無い物だけを置く（時計と乱数は、呼ぶ側が渡す）。IdP と話す所・道への継ぎは、まだ無い。
//! 手本は capture-workbench の `src/auth.mjs`。同じ決まりを写し、変えた所は下の表のとおり。
//!
//! | 決まり | capture-workbench | ここ |
//! |---|---|---|
//! | state | 16 byte の乱数・1 度だけ・10 分 | 同じ（[`flow::Pending`]） |
//! | PKCE | verifier は 32 byte の乱数・challenge は S256 | 同じ（[`flow::Pkce`]） |
//! | 戻り先 | 画面の path だけ。ほかは `/` | 同じ（`capture_deck_core::screen::is_back_path`） |
//! | セッションの id | 24 byte の乱数 | 同じ |
//! | セッションの置き場 | メモリと、dev だけ file | メモリだけ（file は持たない） |
//! | セッションの寿命と数 | 期限も上限も無い | サインインから 30 日・[`flow::MAX_SESSIONS`] 個まで |
//! | サインインの途中の数 | 上限が無い | [`flow::MAX_PENDING`] 個まで |
//! | cookie の名 | `workbench_session` | [`http::SESSION_COOKIE`]（127.0.0.1 の cookie は port をまたいで届くので、名を分ける） |
//!
//! ## 写した試験
//!
//! capture-workbench の `test/auth.test.mjs` のうち、入出力の無い所に当たる物を、ここに写した（題は `flow.rs`・
//! `http.rs` の試験の名）。IdP と話す試験（code を token に替える・取り直す・discovery）は、IdP と話す所と一緒に写す。
//! セッションを file に置く試験は、file を持たないので写さない。
pub mod flow;
pub mod http;
