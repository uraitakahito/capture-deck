//! capture-deck の server。画面を配る。
//!
//! 段 0 の骨: 画面（HTML と、それが読む物）と `/healthz` だけを持つ。サインイン・capture-ledger への中継・書く道は、
//! 次の段で足す。どの道の前にも、守りの層（`guard`）を掛ける。
pub mod auth;
pub mod config;
mod guard;
pub mod outbound;
mod web;

use axum::Router;
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use tower_http::compression::CompressionLayer;

/// この server の版（`Cargo.toml` の workspace の版）。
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

/// 守りの層の設定。
#[derive(Clone, Debug)]
pub struct Config {
    /// 待ち受けている port。`Host` を、これと照らす。
    pub port: u16,
}

/// 動かす Router。
pub fn app(config: &Config) -> Router {
    let routes = Router::new().route("/healthz", get(healthz)).fallback(page);
    protect(routes, config)
}

/// `routes` に、守りの層を掛ける。
pub fn protect(routes: Router, config: &Config) -> Router {
    routes
        // `Accept-Encoding: gzip` の問いに gzip で返す。守りの層より内に置く（守りの層が断る答えは縮めない）。
        .layer(CompressionLayer::new())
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

/// `GET /healthz`: この server が生きているかと、埋め込んだ画面の種類。
async fn healthz() -> Response {
    json(
        StatusCode::OK,
        &serde_json::json!({
            "ok": true,
            "version": VERSION,
            "web": web::KIND,
        }),
    )
}

/// ほかの道: 画面と、画面が読む物。どれでもなければ 404。
async fn page(uri: Uri, headers: HeaderMap) -> Response {
    web::serve(uri.path(), &headers).unwrap_or_else(|| refusal(StatusCode::NOT_FOUND, "not found"))
}
