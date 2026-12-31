//! capture-ledger への中継（`/api/*`）と、書く道の門。
//!
//! capture-ledger は CORS を返さないので、ブラウザから直には叩けない。同じ origin にするために、ここを通す。
//! **ここに、画面の理屈は置かない**: 起点の URL も、方針も、権限も、決めるのは capture-ledger。ここは、形を絞り、
//! その人の token を付けて渡し、答えをそのまま返すだけ。
//!
//! 決まりは、capture-workbench の `src/server.mjs`・`src/lib.mjs` と同じ:
//!
//! - token は、その人のセッションの物。**ブラウザへは渡さない**。付けて送る先は、設定の capture-ledger だけ。
//! - 時計で測らず、401 で取り直す（期限切れも、IdP の鍵の替わりも、401 が同じ形で言う）。取り直しは 1 度だけ。
//! - 書く道は、決まった形の POST だけ（[`routes::is_write_route`]）で、この画面のページからの JSON だけを受ける
//!   （[`write_refusal`]）。中身は検査しない。
//! - 読む道は GET だけ。ほかの method を GET として通すと、書けたように見える。包んだ WACZ の道だけは HEAD も通す。
//! - 上流へ運ぶ見出しは、`Idempotency-Key`（`POST /api/crawls` だけ）と `Accept-Language`（`ja`・`en` ちょうどの時だけ）。
//!   ほかは運ばない（cookie も）。
//! - 上流の答えから通す見出しは、決まった物だけ（[`PASS_TEXT`]・[`PASS_BYTES`]）。
//! - 読む道の行き先の形を絞る（[`routes::is_read_target`]。`..` と `%` を持つ行き先を、上流へ送らずに断る。
//!   capture-workbench も、v0.80.1 から同じ形で断る）。
//!
//! 違える所:
//!
//! - 答えを、どの道でも byte のまま流す（字として読み直さない。見出しの絞りは、道の種類で分ける）。
//! - 受けない method を断る時の `Allow` に、その行き先が受ける method を並べる（capture-workbench は、いつも `GET`）。
//! - 字の道の答えに、いつも `Cache-Control: no-store` を付ける（[`pass_text`]。capture-workbench は付けない）。
//! - byte の道（絵）に、決めた形でない query が付いていたら断る（capture-workbench は、字の道として流す）。
//! - 再生の確かめで比べた絵の道（[`routes::is_fidelity_picture_route`]）を持つ（capture-workbench には無い）。
//!   その道の形なのに、id や種類が決めた形でない行き先は、字の道として流さずに断る。
pub mod routes;

use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use http_body_util::Full;

use crate::App;
use crate::auth::flow::Secret;
use crate::auth::{Auth, Renewal};
use crate::outbound::{Failure, Http};
use crate::signin::session_of;

/// 書く道が受ける本文の上限。capture-ledger の `POST /api/crawls` の上限と同じ 1 MiB（片方だけを変えると、
/// ここが通すのに capture-ledger が 413、の形になる）。画面は `/healthz` の `writeLimit` で知る。
pub const WRITE_LIMIT: usize = 1024 * 1024;

/// capture-ledger の答えの頭（状態と見出し）が届くまでに待つ長さ。直し方や要約を Claude に訊く道は、数十秒かかる。
/// 本文は、流して返すので、ここでは待たない。
pub const LEDGER_PATIENCE: std::time::Duration = std::time::Duration::from_secs(300);

// 画面が、書く頼みに待つ長さの上限（[`capture_deck_core::patience`]）は、中継が 1 つの頼みに掛けうる、いちばん長い時間
// より長い（画面が先に諦めると、「届いたか分からない」と言った後に、ここが書いてしまう）。いちばん長いのは、
// [`to_ledger`] の: capture-ledger へ 1 度 ＋ 401 の後の token の取り直し（IdP へ、行き先の読みと、取り直しの 2 度）＋
// 送り直し。検証（[`crate::wacz`]）は、その後に、daemon を待つ。
const _: () = {
    let ledger =
        2.0 * LEDGER_PATIENCE.as_secs_f64() + 2.0 * crate::auth::idp::PATIENCE.as_secs_f64();
    assert!(capture_deck_core::patience::WRITE > ledger);
    assert!(
        capture_deck_core::patience::VALIDATE
            > ledger + crate::wacz::VALIDATOR_PATIENCE.as_secs_f64()
    );
};

/// 字の答えの道で、上流の答えから通す見出し。この道の答えには、いつも `Cache-Control: no-store` を付ける（[`pass_text`]）。
pub const PASS_TEXT: [HeaderName; 2] = [header::CONTENT_TYPE, header::X_CONTENT_TYPE_OPTIONS];

/// byte の答えの道（絵・包んだ WACZ）で、上流の答えから通す見出し。上流が付けた印（`nosniff`・`sandbox`・
/// `cache-control`）と、落とす file の名を、そのまま通す。
pub const PASS_BYTES: [HeaderName; 6] = [
    header::CONTENT_TYPE,
    header::CONTENT_LENGTH,
    header::X_CONTENT_TYPE_OPTIONS,
    header::CONTENT_SECURITY_POLICY,
    header::CACHE_CONTROL,
    header::CONTENT_DISPOSITION,
];

/// 中継の先。
#[derive(Clone, Debug)]
pub struct Ledger {
    /// capture-ledger の origin（`http://127.0.0.1:7070`。末尾の `/` は無い）。
    pub origin: String,
    /// 送る手（HTTP の client）。
    pub http: Http,
}

/// 断る答え。本文は `{"error": "<句>", …}`（句は決まった字。画面が、自分の言語の文にする）。
pub(crate) fn told(status: StatusCode, body: &serde_json::Value) -> Response {
    let marks = [
        (header::CONTENT_TYPE, "application/json; charset=utf-8"),
        (header::CACHE_CONTROL, "no-store"),
    ];
    (status, marks, body.to_string()).into_response()
}

/// サインインしていない（セッションが無い・取り直せない）。画面は `login` を見て、サインインへ回る。
pub(crate) fn not_signed_in(phrase: &'static str) -> Response {
    told(
        StatusCode::UNAUTHORIZED,
        &serde_json::json!({ "error": phrase, "login": "/login" }),
    )
}

/// この行き先が受けない method を断る答え。`Allow` に、この行き先が受ける method を並べる。
fn method_refused(target: &str) -> Response {
    let allow = if routes::is_write_route(target) {
        "GET, POST"
    } else if routes::is_pack_route(target) {
        "GET, HEAD"
    } else {
        "GET"
    };
    let mut response = told(
        StatusCode::METHOD_NOT_ALLOWED,
        &serde_json::json!({ "error": "method not allowed" }),
    );
    response
        .headers_mut()
        .insert(header::ALLOW, HeaderValue::from_static(allow));
    response
}

/// 本文を読めなかった訳が、大きさの上限か。
fn too_large(error: &axum::Error) -> bool {
    let mut source = std::error::Error::source(error);
    while let Some(inner) = source {
        if inner.is::<http_body_util::LengthLimitError>() {
            return true;
        }
        source = inner.source();
    }
    false
}

/// 書く道の門。この画面のページからの JSON だけを通す。断るなら、状態と句を返す。
///
/// - `Origin` を見るのは、よその site のページに、利用者のブラウザから POST させる手（CSRF）のため。
/// - JSON に限るのは、form が、先の問い合わせ（preflight）無しで送れる形（`text/plain` など）を締め出すため。
///
/// `Host` は、守りの層がもう見ている（[`crate::guard::host_allowed`]）。ここでは、`Origin` がその `Host` と同じ事を見る。
pub fn write_refusal(headers: &HeaderMap) -> Option<(StatusCode, &'static str)> {
    let value = |name: HeaderName| headers.get(name).and_then(|value| value.to_str().ok());
    let host = value(header::HOST)?;
    if value(header::ORIGIN) != Some(format!("http://{host}").as_str()) {
        return Some((StatusCode::FORBIDDEN, "not from a deck page"));
    }
    let kind = value(header::CONTENT_TYPE).unwrap_or("");
    if kind.split(';').next().unwrap_or("").trim() != "application/json" {
        return Some((StatusCode::UNSUPPORTED_MEDIA_TYPE, "json only"));
    }
    None
}

/// 上流へ運ぶ、頼みの言語。画面は、いまの画面の言語を `Accept-Language: ja` か `en` の形で付けて頼む。**値がちょうど
/// その 2 つのどちらかの時だけ運ぶ**（ブラウザが自分で付ける `ja,en-US;q=0.9` などは、ブラウザの設定で、画面の言語とは
/// 違いうる）。
pub(crate) fn spoken_language(headers: &HeaderMap) -> Option<HeaderValue> {
    let value = headers.get(header::ACCEPT_LANGUAGE)?;
    matches!(value.as_bytes(), b"ja" | b"en").then(|| value.clone())
}

/// 上流へ送る要求 1 つ（401 の後に、同じ物を送り直せる形）。
pub(crate) struct Outgoing {
    pub(crate) method: Method,
    pub(crate) target: String,
    pub(crate) body: Option<Bytes>,
    pub(crate) language: Option<HeaderValue>,
    pub(crate) idempotency: Option<HeaderValue>,
}

impl Outgoing {
    fn request(&self, origin: &str, access: &Secret) -> Option<Request<Full<Bytes>>> {
        let mut request = Request::builder()
            .method(self.method.clone())
            .uri(format!("{origin}{}", self.target))
            .header(header::AUTHORIZATION, format!("Bearer {}", access.expose()));
        if self.body.is_some() {
            request = request.header(header::CONTENT_TYPE, "application/json");
        }
        if let Some(language) = &self.language {
            request = request.header(header::ACCEPT_LANGUAGE, language);
        }
        if let Some(key) = &self.idempotency {
            request = request.header("idempotency-key", key);
        }
        request
            .body(Full::new(self.body.clone().unwrap_or_default()))
            .ok()
    }
}

/// capture-ledger に届かなかった時の答え。**何が居ないかを言う**（届かないのか、宛先が違うのかを、画面の文が言える
/// ように、宛先と訳を載せる。どちらも秘密ではない）。
fn unreachable(ledger: &Ledger, failure: &Failure) -> Response {
    told(
        StatusCode::BAD_GATEWAY,
        &serde_json::json!({
            "error": "ledger unreachable",
            "params": { "url": ledger.origin, "cause": failure.to_string() },
        }),
    )
}

/// その人の token を付けて、capture-ledger へ送る。401 なら、1 度だけ取り直して送り直す。
pub(crate) async fn to_ledger(
    ledger: &Ledger,
    auth: &Auth,
    session: &str,
    outgoing: &Outgoing,
) -> Result<Response<Body>, Response> {
    let Some(tokens) = auth.tokens(session) else {
        return Err(not_signed_in("not signed in"));
    };
    let send = |access: Secret| async move {
        let Some(request) = outgoing.request(&ledger.origin, &access) else {
            return Err(told(
                StatusCode::BAD_REQUEST,
                &serde_json::json!({ "error": "bad request" }),
            ));
        };
        ledger
            .http
            .open(request)
            .await
            .map_err(|failure| unreachable(ledger, &failure))
    };
    let first = send(tokens.access.clone()).await?;
    if first.status() != StatusCode::UNAUTHORIZED {
        return Ok(first);
    }
    match auth.refresh(session, &tokens.access).await {
        Renewal::Renewed => {}
        Renewal::SignedOut => return Err(not_signed_in("sign-in expired")),
        Renewal::Unavailable => {
            return Err(told(
                StatusCode::BAD_GATEWAY,
                &serde_json::json!({ "error": "idp unreachable" }),
            ));
        }
    }
    let Some(renewed) = auth.tokens(session) else {
        return Err(not_signed_in("sign-in expired"));
    };
    send(renewed.access).await
}

/// 上流の答えを、状態と、決まった見出しと、本文の byte のまま返す。
pub(crate) fn pass(upstream: Response<Body>, allowed: &[HeaderName], head: bool) -> Response {
    let (parts, body) = upstream.into_parts();
    let mut response = Response::new(if head { Body::empty() } else { body });
    *response.status_mut() = parts.status;
    for name in allowed {
        if let Some(value) = parts.headers.get(name) {
            response.headers_mut().insert(name.clone(), value.clone());
        }
    }
    response
        .headers_mut()
        .entry(header::CONTENT_TYPE)
        .or_insert(HeaderValue::from_static("application/json; charset=utf-8"));
    response
}

/// 字の道の答えを返す: [`pass`] に [`PASS_TEXT`] を当て、`Cache-Control: no-store` を付ける（上流の `Cache-Control` は
/// 通さないので、印の無いまま返すと、権限で閉じた中身が、ブラウザの cache に残りうる）。
pub(crate) fn pass_text(upstream: Response<Body>, head: bool) -> Response {
    let mut response = pass(upstream, &PASS_TEXT, head);
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// `/api/*`: capture-ledger へ中継する。
pub(crate) async fn api(State(app): State<App>, request: Request<Body>) -> Response {
    let (parts, body) = request.into_parts();
    let target = target_of(&parts.uri);
    let write = parts.method == Method::POST && routes::is_write_route(target);
    let head = parts.method == Method::HEAD && routes::is_pack_route(target);
    if !write && !head && parts.method != Method::GET {
        return method_refused(target);
    }
    if write && let Some((status, phrase)) = write_refusal(&parts.headers) {
        tracing::info!(reason = phrase, path = %parts.uri.path(), "refused");
        return told(status, &serde_json::json!({ "error": phrase }));
    }
    if !write && (!routes::is_read_target(target) || routes::is_misshapen_bytes_target(target)) {
        return told(
            StatusCode::BAD_REQUEST,
            &serde_json::json!({ "error": "bad path" }),
        );
    }
    let (Some(ledger), Some(auth)) = (&app.ledger, &app.auth) else {
        return not_signed_in("not signed in");
    };
    let Some(session) = session_of(&parts.headers) else {
        return not_signed_in("not signed in");
    };
    let body = if write {
        match axum::body::to_bytes(body, WRITE_LIMIT).await {
            Ok(bytes) => Some(bytes),
            Err(error) if too_large(&error) => {
                return told(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    &serde_json::json!({ "error": "body too large", "params": { "limit": WRITE_LIMIT } }),
                );
            }
            // 途中で切れた・区切りが壊れている。
            Err(_) => {
                return told(
                    StatusCode::BAD_REQUEST,
                    &serde_json::json!({ "error": "bad body" }),
                );
            }
        }
    } else {
        None
    };
    let outgoing = Outgoing {
        method: parts.method.clone(),
        target: target.to_owned(),
        body,
        language: spoken_language(&parts.headers),
        idempotency: (write && target == "/api/crawls")
            .then(|| parts.headers.get("idempotency-key").cloned())
            .flatten(),
    };
    match to_ledger(ledger, auth, session, &outgoing).await {
        Ok(upstream) => {
            if routes::is_bytes_route(target) {
                pass(upstream, &PASS_BYTES, head)
            } else {
                pass_text(upstream, head)
            }
        }
        Err(refused) => refused,
    }
}

/// 要求の行き先の字そのまま（path と、付いていれば `?…`）。
pub(crate) fn target_of(uri: &Uri) -> &str {
    uri.path_and_query()
        .map_or_else(|| uri.path(), |target| target.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        pairs
            .iter()
            .map(|(name, value)| {
                (
                    HeaderName::from_static(name),
                    HeaderValue::from_static(value),
                )
            })
            .collect()
    }

    #[test]
    fn 書く道の門は_この画面のページからの_json_だけを通す() {
        let ok = [
            ("host", "127.0.0.1:7090"),
            ("origin", "http://127.0.0.1:7090"),
            ("content-type", "application/json"),
        ];
        assert_eq!(write_refusal(&headers(&ok)), None);
        let charset = [
            ok[0],
            ok[1],
            ("content-type", "application/json; charset=utf-8"),
        ];
        assert_eq!(write_refusal(&headers(&charset)), None);
        let localhost = [
            ("host", "localhost:7090"),
            ("origin", "http://localhost:7090"),
            ok[2],
        ];
        assert_eq!(write_refusal(&headers(&localhost)), None);
    }

    #[test]
    fn 書く道の門は_よその_origin_を断る() {
        let not_page = Some((StatusCode::FORBIDDEN, "not from a deck page"));
        for origin in [
            None,
            Some("http://evil.example"),
            Some("http://127.0.0.1:7080"),
            Some("http://localhost:7090"),
            Some("https://127.0.0.1:7090"),
            Some("http://127.0.0.1:7090/"),
            Some("null"),
        ] {
            let mut pairs = vec![
                ("host", "127.0.0.1:7090"),
                ("content-type", "application/json"),
            ];
            if let Some(origin) = origin {
                pairs.push(("origin", origin));
            }
            assert_eq!(write_refusal(&headers(&pairs)), not_page, "{origin:?}");
        }
    }

    #[test]
    fn 書く道の門は_json_でない本文を断る() {
        let json_only = Some((StatusCode::UNSUPPORTED_MEDIA_TYPE, "json only"));
        for kind in [
            None,
            Some("text/plain"),
            Some("application/x-www-form-urlencoded"),
            Some("multipart/form-data; boundary=x"),
            Some("application/jsonx"),
            Some("text/plain; application/json"),
        ] {
            let mut pairs = vec![
                ("host", "127.0.0.1:7090"),
                ("origin", "http://127.0.0.1:7090"),
            ];
            if let Some(kind) = kind {
                pairs.push(("content-type", kind));
            }
            assert_eq!(write_refusal(&headers(&pairs)), json_only, "{kind:?}");
        }
    }

    #[test]
    fn 頼みの言語は_ちょうど_ja_か_en_の時だけ運ぶ() {
        for (sent, carried) in [
            ("ja", true),
            ("en", true),
            ("ja,en-US;q=0.9", false),
            ("en-US", false),
            ("JA", false),
            ("fr", false),
            ("", false),
        ] {
            let got = spoken_language(&headers(&[("accept-language", sent)]));
            assert_eq!(got.is_some(), carried, "{sent:?}");
        }
        assert!(spoken_language(&headers(&[])).is_none());
    }
}
