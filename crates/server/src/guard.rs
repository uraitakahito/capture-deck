//! 守りの層。どの道の前にも、外から順に掛ける（[`crate::protect`]）:
//!
//! 1. [`stamp`]: どの答えにも、型の推し量りを止める header などを付ける（断った答えにも付く）。
//! 2. [`guard`]: `Host` で断り、読む method（`GET`・`HEAD`）のほかを断る。`HEAD` は `GET` と同じに答え、本文を捨てる
//!    （サインインの道は、`GET` だけ。中継の道 `/api/…` と `/wacz/…` の method は、道が自分で決める）。
//!
//! `Host` で断った要求は、記録に 1 行残す（問い合わせごとの行は出さない）。
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;

use crate::refusal;

/// この server 宛ての要求だけを受ける。
/// - `Host` が `127.0.0.1:<port>` か `localhost:<port>`（`port` は待ち受けている port）でなければ断る。よその site が、
///   自分の名前をこの機械に向け直して届ける要求（DNS rebinding）は、`Host` がその site の名になるので、ここで止まる。
///   どの道でも見る（読む道だけでも、開いたままのブラウザを通して中身が読まれる）。
/// - 読む method（`GET`・`HEAD`）のほかを断る。サインインの道は `GET` だけ。中継の道（`/api/…`）と、WACZ の中身を読む道
///   （`/wacz/…`）の method は、ここでは見ずに、道が自分で決める（`crate::relay`・`crate::wacz`）。
///
/// `HEAD` は `GET` にして通し、答えの本文を捨てる（状態と header は `GET` と同じ）。
pub async fn guard(State(port): State<u16>, mut request: Request, next: Next) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok());
    if !host.is_some_and(|host| host_allowed(host, port)) {
        tracing::info!(
            reason = "host",
            method = %request.method(),
            path = %request.uri().path(),
            host = host.unwrap_or(""),
            "refused"
        );
        return refusal(StatusCode::FORBIDDEN, "not the deck host");
    }
    // 中継の道（`/api/…`）と、WACZ の中身を読む道（`/wacz/…`）の method は、道が自分で決める（書く道の POST・包んだ WACZ の
    // HEAD は、そのまま上流へ運ぶ。検証を頼む道は POST）。
    let path = request.uri().path();
    if path.starts_with("/api/") || path.starts_with("/wacz/") {
        return next.run(request).await;
    }
    // サインインの道は、GET だけ。HEAD を GET として通すと、本文を捨てるだけの要求が、サインインの途中を作り、
    // 戻ってきた state を使い切り、サインアウトさせる。
    let sign_in = matches!(request.uri().path(), "/login" | "/callback" | "/logout");
    let allowed = match *request.method() {
        Method::GET => true,
        Method::HEAD => !sign_in,
        _ => false,
    };
    if !allowed {
        let allow = if sign_in { "GET" } else { "GET, HEAD" };
        let mut response = refusal(StatusCode::METHOD_NOT_ALLOWED, "GET only");
        response
            .headers_mut()
            .insert(header::ALLOW, HeaderValue::from_static(allow));
        return response;
    }
    if request.method() != Method::HEAD {
        return next.run(request).await;
    }
    *request.method_mut() = Method::GET;
    // 本文は捨てるので、縮めさせない（縮めると、捨てる本文を縮める手間が掛かり、長さも分からなくなる）。
    request.headers_mut().remove(header::ACCEPT_ENCODING);
    let (mut parts, body) = next.run(request).await.into_parts();
    // 本文を捨てる前に、大きさが決まっていれば Content-Length を付ける（付けずに捨てると、外の層が空の本文の 0 を付ける）。
    if !parts.headers.contains_key(header::CONTENT_LENGTH)
        && let Some(len) = http_body::Body::size_hint(&body).exact()
    {
        parts
            .headers
            .insert(header::CONTENT_LENGTH, HeaderValue::from(len));
    }
    Response::from_parts(parts, Body::empty())
}

/// `Host` が、この server の host と port か。字のまま比べる（大文字・末尾の `.`・別の port は、どれも合わない）。
pub fn host_allowed(host: &str, port: u16) -> bool {
    host.strip_prefix("127.0.0.1:")
        .or_else(|| host.strip_prefix("localhost:"))
        .is_some_and(|rest| rest == port.to_string())
}

/// どの答えにも、型の推し量りを止める header と、referrer を送らせない header を付け、HTML の答えには CSP（`csp`）を付ける。
pub async fn stamp(State(csp): State<HeaderValue>, request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    let html = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("text/html"));
    if html {
        headers.insert(header::CONTENT_SECURITY_POLICY, csp);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::host_allowed;

    #[test]
    fn 自分の_host_と_port_だけを受ける() {
        assert!(host_allowed("127.0.0.1:7090", 7090));
        assert!(host_allowed("localhost:7090", 7090));
    }

    #[test]
    fn ほかの名と_ほかの_port_は_受けない() {
        for host in [
            "",
            "127.0.0.1",
            "localhost",
            "127.0.0.1:7080",
            "localhost:70900",
            "127.0.0.1:07090",
            "LOCALHOST:7090",
            "localhost.:7090",
            "evil.example:7090",
            "127.0.0.1.evil.example:7090",
            "[::1]:7090",
            "127.0.0.1:7090 ",
        ] {
            assert!(!host_allowed(host, 7090), "{host:?}");
        }
    }
}
