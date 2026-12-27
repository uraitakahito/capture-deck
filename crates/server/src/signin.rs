//! サインインの道: `/login`（IdP のサインインの画面へ回す）・`/callback`（IdP から戻る）・`/logout`。
//!
//! どれも GET で、**ブラウザがページを開く時の要求だけ**を受ける（[`is_navigation`]。ブラウザが付ける見出しが無い
//! 要求は、断る）。IdP から戻る道は GET の行き先の移しなので、書く道の門（Origin と JSON）は掛けられない。代わりに、
//! state と PKCE が、よそのページが作った戻りを断り、ページを開く要求だけに絞る事が、よそのページに裏で叩かせる道を塞ぐ。
use axum::extract::{RawQuery, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use capture_deck_core::screen::is_back_path;
use percent_encoding::percent_decode_str;

use crate::auth::http::{SESSION_COOKIE, cookie_value, encode, session_cookie};
use crate::auth::idp::IdpError;
use crate::auth::{Auth, SignInError};
use crate::{App, refusal};

/// ブラウザが、ページを開くために送った要求か（address bar・link・行き先の移し）。
///
/// 見るのは、ブラウザが自分で付ける見出し（ページの script は、付けることも外すこともできない）:
/// - `Sec-Fetch-Dest` が `document`（絵・script・`fetch`・枠の中は、別の値）
/// - `Sec-Fetch-Mode` が `navigate`
/// - `Sec-Purpose`・`Purpose` が無い（先読み・先に描く要求でない）
/// - `Upgrade` が無い（WebSocket をつなぐ要求でない）
///
/// **見出しが無い要求は、断る。** Chrome は、WebSocket をつなぐ時の要求（`GET` と `Upgrade: websocket`）に `Sec-Fetch-*` を
/// 付けない（手元の Chrome で見た）。無い物を通すと、ページの `new WebSocket('ws://127.0.0.1:<port>/login')` が、裏で
/// 幾つでも届く。`Sec-Fetch-*` を付けないブラウザ（Safari 16.3 まで）と、見出しを付けない道具では、サインインできない
/// （画面が WebGL2 を要るので、古いブラウザは、もともと使えない。道具は、この 2 つの見出しを付ければ通る）。
///
/// 絞る訳: サインインの途中は数に上限が在り、超えると古い物から捨てる（[`crate::auth::flow::MAX_PENDING`]）。よその
/// site のページ（や、127.0.0.1 の別の port で開いたページ）が、裏で `/login` を並べて叩かせられると、名乗っている最中の人の
/// 途中を追い出せる。`/logout` も、裏で叩かせられると、黙ってサインアウトさせられる。
///
/// 残る事: ページを開く要求そのものは、見分けられない。人が押して開いた別の窓を、よそのページが `/login` へ何度も
/// 移す事（1 度の押しが要り、窓が見える）と、`/logout` への link を踏ませる事は、ここでは止まらない。害は、サインインの
/// やり直しまで。
pub fn is_navigation(headers: &HeaderMap) -> bool {
    let is = |name: &str, want: &str| {
        headers
            .get(name)
            .is_some_and(|value| value.as_bytes() == want.as_bytes())
    };
    let hidden = ["sec-purpose", "purpose", "upgrade"]
        .iter()
        .any(|name| headers.contains_key(*name));
    is("sec-fetch-dest", "document") && is("sec-fetch-mode", "navigate") && !hidden
}

/// サインインへ回す URL。`href`（今の path と query）が戻してよい先なら、`?back=` に 1 つの値として載せる。
pub fn login_href(href: &str) -> String {
    if is_back_path(href) {
        format!("/login?back={}", encode(href))
    } else {
        "/login".to_owned()
    }
}

/// この要求のセッションの id（cookie）。
pub fn session_of(headers: &HeaderMap) -> Option<&str> {
    let cookie = headers.get(header::COOKIE)?.to_str().ok()?;
    cookie_value(Some(cookie), SESSION_COOKIE)
}

/// `query`（`a=1&b=2`）から、`name` の初めの値を、符号を解いて読む（`+` は空白）。読めない符号は、無いのと同じ。
fn param(query: Option<&str>, name: &str) -> Option<String> {
    let (_, value) = query?
        .split('&')
        .map(|pair| pair.split_once('=').unwrap_or((pair, "")))
        .find(|(key, _)| *key == name)?;
    let value = value.replace('+', " ");
    let decoded = percent_decode_str(&value).decode_utf8().ok()?;
    Some(decoded.into_owned())
}

/// ブラウザに直に出る文（画面の script を通らない）。言語を選ぶ画面が無いので、英語と日本語を並べる。
fn plain(status: StatusCode, text: String) -> Response {
    let marks = [
        (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
        (header::CACHE_CONTROL, "no-store"),
    ];
    (status, marks, text).into_response()
}

/// `location` へ回す（302）。`cookie` が在れば、`Set-Cookie` に書く。
pub(crate) fn redirect(location: &str, cookie: Option<String>) -> Response {
    // 行き先は、検査を通った字（戻り先）か、IdP の URL。header に書けない字なら、入口へ回す。
    let location =
        HeaderValue::from_str(location).unwrap_or_else(|_| HeaderValue::from_static("/"));
    let mut response = (
        StatusCode::FOUND,
        [(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))],
    )
        .into_response();
    response.headers_mut().insert(header::LOCATION, location);
    if let Some(cookie) = cookie.and_then(|cookie| HeaderValue::from_str(&cookie).ok()) {
        response.headers_mut().insert(header::SET_COOKIE, cookie);
    }
    response
}

/// ページを開く要求でなければ、断る答え。
fn not_navigation(headers: &HeaderMap, path: &'static str) -> Option<Response> {
    if is_navigation(headers) {
        return None;
    }
    tracing::info!(reason = "not a navigation", path, "refused");
    Some(refusal(StatusCode::FORBIDDEN, "navigation only"))
}

/// サインインの設定が無い時の答え。
fn not_configured() -> Response {
    plain(
        StatusCode::SERVICE_UNAVAILABLE,
        "Sign-in is not configured: set DECK_OIDC_ISSUER and DECK_OIDC_CLIENT_ID\n\
         サインインの設定が無い: DECK_OIDC_ISSUER と DECK_OIDC_CLIENT_ID を書く\n"
            .to_owned(),
    )
}

/// IdP と話せなかった時の答え。
fn idp_failed(error: &IdpError) -> Response {
    plain(
        StatusCode::BAD_GATEWAY,
        format!("Cannot talk to the IdP / IdP と話せません: {error}\n"),
    )
}

/// `GET /login?back=<画面の path>`: IdP のサインインの画面へ回す。
pub(crate) async fn login(
    State(app): State<App>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Response {
    if let Some(refused) = not_navigation(&headers, "/login") {
        return refused;
    }
    let Some(auth) = &app.auth else {
        return not_configured();
    };
    let back = param(query.as_deref(), "back");
    match auth.begin_login(back.as_deref()).await {
        Ok(location) => redirect(&location, None),
        Err(error) => {
            tracing::warn!("/login: {error}");
            idp_failed(&error)
        }
    }
}

/// `GET /callback?code=…&state=…`: IdP から戻った。code を token に替え、セッションの cookie を書いて、戻り先へ回す。
pub(crate) async fn callback(
    State(app): State<App>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Response {
    if let Some(refused) = not_navigation(&headers, "/callback") {
        return refused;
    }
    let Some(auth) = &app.auth else {
        return not_configured();
    };
    let code = param(query.as_deref(), "code");
    let state = param(query.as_deref(), "state");
    match auth.finish_login(code.as_deref(), state.as_deref()).await {
        Ok(done) => {
            // このブラウザの前のセッションは、もう使わない（置き場に残さない）。
            if let Some(old) = session_of(&headers) {
                auth.logout(old).await;
            }
            redirect(
                &done.back,
                Some(session_cookie(done.session.expose(), None)),
            )
        }
        Err(error) => {
            tracing::warn!("/callback: {error}");
            let status = match &error {
                SignInError::Idp(idp) if !idp.is_refusal() => StatusCode::BAD_GATEWAY,
                _ => StatusCode::BAD_REQUEST,
            };
            plain(
                status,
                format!(
                    "Could not sign in / サインインできませんでした: {error}\n\
                     Start again / やり直す: /login\n"
                ),
            )
        }
    }
}

/// `GET /logout`: セッションと cookie を消し、IdP の logout の行き先へ回す（IdP が自分のサインインを消して、`/login` へ戻す）。
///
/// セッションの有る無しに依らず回す（起こし直した後の、古い cookie のブラウザも IdP から出す）。IdP の logout の行き先を
/// 作れない・discovery に届かない時は、入口へ回す。その時は、IdP のサインインが残る（form 無しで入り直す）ので、訳を記録に残す。
pub(crate) async fn logout(State(app): State<App>, headers: HeaderMap) -> Response {
    if let Some(refused) = not_navigation(&headers, "/logout") {
        return refused;
    }
    let gone = Some(session_cookie("", Some(0)));
    let Some(auth) = &app.auth else {
        return redirect("/", gone);
    };
    if let Some(session) = session_of(&headers) {
        auth.logout(session).await;
    }
    signed_out(auth, gone).await
}

async fn signed_out(auth: &Auth, gone: Option<String>) -> Response {
    match auth.logout_url().await {
        Ok(Some(location)) => redirect(&location, gone),
        Ok(None) => {
            tracing::warn!(
                "/logout: the IdP's authorization_endpoint is not …/oauth2/authorize; the IdP sign-in stays"
            );
            redirect("/", gone)
        }
        Err(error) => {
            tracing::warn!("/logout: {error}; the IdP sign-in stays");
            redirect("/", gone)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        pairs
            .iter()
            .map(|(name, value)| {
                (
                    header::HeaderName::from_static(name),
                    HeaderValue::from_static(value),
                )
            })
            .collect()
    }

    const NAVIGATE: [(&str, &str); 2] = [
        ("sec-fetch-dest", "document"),
        ("sec-fetch-mode", "navigate"),
    ];

    #[test]
    fn ページを開く要求は通す() {
        for site in ["none", "same-site", "same-origin", "cross-site"] {
            // address bar・bookmark／IdP から戻る行き先の移し（別の port は、同じ site）／この画面の中の link／よその site の link。
            let mut pairs = NAVIGATE.to_vec();
            pairs.push(("sec-fetch-site", site));
            assert!(is_navigation(&headers(&pairs)), "{site}");
        }
        let mut pairs = NAVIGATE.to_vec();
        pairs.push(("sec-fetch-user", "?1"));
        assert!(is_navigation(&headers(&pairs)));
    }

    #[test]
    fn 裏で叩く形の要求は断る() {
        for pairs in [
            &[("sec-fetch-dest", "image"), ("sec-fetch-mode", "no-cors")][..],
            &[("sec-fetch-dest", "script"), ("sec-fetch-mode", "no-cors")],
            &[("sec-fetch-dest", "empty"), ("sec-fetch-mode", "cors")],
            &[("sec-fetch-dest", "empty"), ("sec-fetch-mode", "no-cors")],
            &[("sec-fetch-dest", "iframe"), ("sec-fetch-mode", "navigate")],
            &[("sec-fetch-dest", "embed"), ("sec-fetch-mode", "navigate")],
            &[("sec-fetch-dest", "document"), ("sec-fetch-mode", "cors")],
            &[
                ("sec-fetch-dest", "Document"),
                ("sec-fetch-mode", "navigate"),
            ],
            &[("sec-fetch-dest", ""), ("sec-fetch-mode", "navigate")],
            // Firefox・Safari の WebSocket。
            &[
                ("sec-fetch-dest", "empty"),
                ("sec-fetch-mode", "websocket"),
                ("upgrade", "websocket"),
            ],
            // 先読み・先に描く要求。
            &[NAVIGATE[0], NAVIGATE[1], ("sec-purpose", "prefetch")],
            &[
                NAVIGATE[0],
                NAVIGATE[1],
                ("sec-purpose", "prefetch;prerender"),
            ],
            &[NAVIGATE[0], NAVIGATE[1], ("purpose", "prefetch")],
            &[NAVIGATE[0], NAVIGATE[1], ("upgrade", "websocket")],
        ] {
            assert!(!is_navigation(&headers(pairs)), "{pairs:?}");
        }
    }

    #[test]
    fn ブラウザの見出しが無い要求は断る() {
        for pairs in [
            // 見出しを付けない道具・古いブラウザ。
            &[][..],
            // Chrome の WebSocket（`Sec-Fetch-*` が付かない）。
            &[
                ("upgrade", "websocket"),
                ("origin", "http://evil.example"),
                ("sec-websocket-version", "13"),
            ],
            &[("origin", "http://evil.example")],
            // 片方だけ。
            &[("sec-fetch-dest", "document")],
            &[("sec-fetch-mode", "navigate")],
        ] {
            assert!(!is_navigation(&headers(pairs)), "{pairs:?}");
        }
    }

    #[test]
    fn サインインへ回す_url_は_戻り先を_1_つの値にして載せる() {
        assert_eq!(login_href("/crawls"), "/login?back=%2Fcrawls");
        assert_eq!(
            login_href("/crawls?view=table&q=%E6%97%A5"),
            "/login?back=%2Fcrawls%3Fview%3Dtable%26q%3D%25E6%2597%25A5"
        );
        assert_eq!(login_href("/"), "/login?back=%2F");
        // 戻してよい先でなければ、載せない。
        for href in [
            "//evil.example/",
            "/logout",
            "/crawls\\x",
            &format!("/crawls?q={}", "a".repeat(3000)),
        ] {
            assert_eq!(login_href(href), "/login", "{href}");
        }
    }

    #[test]
    fn query_の値を_符号を解いて読む() {
        let query = Some("a=1&back=%2Fcrawls%3Fview%3Dtable&state=s+1&back=second&flag");
        assert_eq!(param(query, "back").as_deref(), Some("/crawls?view=table"));
        assert_eq!(param(query, "state").as_deref(), Some("s 1"));
        assert_eq!(param(query, "flag").as_deref(), Some(""));
        assert_eq!(param(query, "none"), None);
        assert_eq!(param(None, "back"), None);
        // 読めない符号（UTF-8 でない）は、無いのと同じ。
        assert_eq!(param(Some("back=%FF"), "back"), None);
        // 往復: 載せた戻り先を、同じ字に読み戻す。
        let href = "/crawls?view=table&q=%E6%97%A5";
        let sent = login_href(href);
        assert_eq!(
            param(sent.split_once('?').map(|(_, query)| query), "back").as_deref(),
            Some(href)
        );
    }

    #[test]
    fn セッションの_id_を_cookie_から読む() {
        assert_eq!(
            session_of(&headers(&[("cookie", "a=1; deck_session=abc")])),
            Some("abc")
        );
        assert_eq!(
            session_of(&headers(&[("cookie", "workbench_session=abc")])),
            None
        );
        assert_eq!(session_of(&headers(&[])), None);
    }
}
