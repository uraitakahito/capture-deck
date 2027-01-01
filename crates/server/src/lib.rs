//! capture-deck の server。画面を配り、人をサインインさせ、capture-ledger の API を中継する。
//!
//! 持つ道: 画面（HTML と、それが読む物）・`/healthz`・サインインの道（`/login`・`/callback`・`/logout`。[`signin`]）・
//! capture-ledger への中継（`/api/*`。[`relay`]）・WACZ の中身を読む道（`/wacz/*`。[`wacz`]）。どの道の前にも、
//! 守りの層（`guard`）を掛ける。
//!
//! サインインの設定（[`config`]）が在れば、画面は、サインインした人にだけ配る（していなければ、`/login` へ回す）。
//! 無ければ、今までどおり誰にでも配る。
pub mod auth;
pub mod config;
mod guard;
pub mod outbound;
pub mod relay;
pub mod signin;
pub mod wacz;
mod web;

use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use capture_deck_core::screen::Screen;
use tower_http::compression::CompressionLayer;

use crate::auth::Auth;
use crate::auth::http::{Who, who_of};

/// この server のバージョン（`Cargo.toml` の workspace のバージョン）。
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 画面（HTML）の答えに付ける Content-Security-Policy。どの画面も同じ値にする: 画面は 1 枚の HTML の中で移るので、初めに
/// 開いた時の値が、読み直すまで効き続ける。
///
/// - 読んでよい物は、この server の物だけ（`'self'`）。外の script・style・絵・接続は断る。
/// - `'wasm-unsafe-eval'`: 画面は WebAssembly で配るので、wasm を組んで動かすことだけを許す。
/// - `style-src-attr 'unsafe-inline'`: 要素の `style` 属性だけを許す（`<style>` は断る）。egui の Web 版（eframe）が、
///   canvas の上に置く見えない要素の位置を `style` 属性に書く。
/// - ほかの site の枠の中には出さず（`frame-ancestors`）、form も送らせない。
pub const CSP: &str = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; \
style-src-attr 'unsafe-inline'; img-src 'self'; connect-src 'self'; frame-ancestors 'none'; \
base-uri 'none'; form-action 'none'";

/// server の設定。
#[derive(Clone)]
pub struct Config {
    /// 待ち受けている port。`Host` を、これと照らす。
    pub port: u16,
    /// サインインのまとめ役。無ければ、サインイン無しで動く。
    pub auth: Option<Arc<Auth>>,
    /// 中継の先（capture-ledger）。無ければ、中継しない（`/api/*` は、サインインしていないのと同じに答える）。
    pub ledger: Option<relay::Ledger>,
    /// WACZ を検証する daemon。無ければ、WACZ の中身を読む道（`/wacz/*`）は、サインインしていないのと同じに答える。
    pub validator: Option<wacz::Validator>,
}

/// 道が持つ物。
#[derive(Clone)]
pub(crate) struct App {
    pub(crate) auth: Option<Arc<Auth>>,
    pub(crate) ledger: Option<relay::Ledger>,
    pub(crate) validator: Option<wacz::Validator>,
}

/// 動かす Router。
pub fn app(config: &Config) -> Router {
    let app = App {
        auth: config.auth.clone(),
        ledger: config.ledger.clone(),
        validator: config.validator.clone(),
    };
    // 画面と、画面が読む物は、`Accept-Encoding: gzip` の問いに gzip で返す。**中継の答えは縮めない**: 包んだ WACZ は
    // 数 GB の zip で、縮める手間が掛かるだけで、長さ（`Content-Length`）も失う。
    let pages = Router::new()
        .fallback(page)
        .with_state(app.clone())
        .layer(CompressionLayer::new());
    let routes = Router::new()
        .route("/healthz", get(healthz))
        .route("/login", get(signin::login))
        .route("/callback", get(signin::callback))
        .route("/logout", get(signin::logout))
        .route("/api/{*rest}", any(relay::api))
        .route("/wacz/{*rest}", any(wacz::read))
        .with_state(app)
        .merge(pages);
    protect(routes, config)
}

/// `routes` に、守りの層を掛ける。
pub fn protect(routes: Router, config: &Config) -> Router {
    routes
        .layer(middleware::from_fn_with_state(config.port, guard::guard))
        // 一番外に置く。guard が断った答えにも付く。
        .layer(middleware::from_fn_with_state(
            HeaderValue::from_static(CSP),
            guard::stamp,
        ))
}

/// 断る答え。本文は `{"error": "<句>"}`（句は決まった字。画面が、自分の言語の文にする）。
pub(crate) fn refusal(status: StatusCode, error: &'static str) -> Response {
    json(status, &serde_json::json!({ "error": error }))
}

fn json(status: StatusCode, body: &serde_json::Value) -> Response {
    (
        status,
        [
            (header::CONTENT_TYPE, "application/json; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body.to_string(),
    )
        .into_response()
}

/// `GET /healthz`: この server が生きているか・埋め込んだ画面の種類・サインインの設定が在るか（`signIn`）・この要求の人
/// （`signedIn`。サインインしていなければ `null`）。**token は返さない**（返すのは、名と組織だけ）。
async fn healthz(State(app): State<App>, headers: HeaderMap) -> Response {
    let who = signed_in(&app, &headers);
    json(
        StatusCode::OK,
        &serde_json::json!({
            "ok": true,
            "version": VERSION,
            "web": web::KIND,
            "signIn": if app.auth.is_some() { "on" } else { "off" },
            // 書く道の本文の上限。画面は、超える本文を、送る前に止める。
            "writeLimit": relay::WRITE_LIMIT,
            "signedIn": who.map(|who| serde_json::json!({ "user": who.user, "groups": who.groups })),
        }),
    )
}

/// この要求の人（サインインしていなければ `None`）。
fn signed_in(app: &App, headers: &HeaderMap) -> Option<Who> {
    let tokens = app.auth.as_ref()?.tokens(signin::session_of(headers)?)?;
    Some(who_of(tokens.access.expose()))
}

/// ほかの道: 画面と、画面が読む物。どれでもなければ 404。
///
/// 画面（HTML）は、サインインの設定が在れば、サインインした人にだけ配る。していなければ、今の path を戻り先に付けて
/// `/login` へ回す。画面が読む物（`/static/…`）は、誰にでも配る（中身は、この repo に在る公開の物だけ）。
async fn page(State(app): State<App>, uri: Uri, headers: HeaderMap) -> Response {
    let gated = app.auth.is_some() && Screen::parse(uri.path()).is_some();
    if gated && signed_in(&app, &headers).is_none() {
        let href = uri
            .path_and_query()
            .map_or(uri.path(), |href| href.as_str());
        return signin::redirect(&signin::login_href(href), None);
    }
    web::serve(uri.path(), &headers).unwrap_or_else(|| refusal(StatusCode::NOT_FOUND, "not found"))
}
