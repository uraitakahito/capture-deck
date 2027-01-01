//! WACZ の中身を読む道（`/wacz/<archive の id>/<op>`）。capture-ledger に署名付きの URL をもらい、WACZ を検証する
//! daemon（wacz-validator）に渡して、答えを返す。
//!
//! ```text
//! POST /wacz/<id>/validate?locale=&profile=          → daemon の POST /validate
//! GET  /wacz/<id>/lines?path=&from=&count=           → POST /lines
//! GET  /wacz/<id>/line?path=&n=                      → POST /line
//! GET  /wacz/<id>/records?path=&from=&count=         → POST /records
//! GET  /wacz/<id>/record?path=&offset=&length=       → POST /record
//! GET  /wacz/<id>/record/body?path=&offset=&length=  → POST /record/body（byte）
//! ```
//!
//! **署名付きの URL を、ここから外へ出さない。** 答えにも、誤りの文にも、記録にも載せない: 期限の内なら、URL を持つ者は
//! 誰でも読めるので、載せると、権限で閉じた意味が消える。持っておかず、頼みのたびに取り直す。daemon の答え（誤りの
//! 答えも）に、渡した URL の字が混ざっていたら、消してから返す（daemon も、誤りの文から query を剥がすが、それだけに
//! 頼らない）。
//!
//! 順に意味が在る: 先に capture-ledger へ訊くので、**見てよい archive でなければ、daemon まで行かない**。絞るのは、権限を
//! 持っている側。daemon には、鍵でなく URL を渡すので、daemon は何も持たない。
//!
//! 決まりは、capture-workbench の `src/wacz.mjs` と同じ。違える所:
//!
//! - id は UUID の形だけ・数は 0 以上の整数だけ（`count`・`length` は 1 以上）。
//! - 検証を頼む POST は、この画面のページからの物だけを受ける（`Origin` を見る）。
//! - **daemon の答えの型を、ここでも見る。** WACZ の中身は、撮った相手の site の物で、書いた人を信じられない。本文の道
//!   （`record/body`）は、絵の型（[`RASTER`]）の答えだけを通し、いつも `Content-Security-Policy: sandbox` を付ける。
//!   ほかの道の答えは、いつも JSON として返す。daemon も同じ絞りを持つが、daemon のバージョンや宛先が替わっても、この画面の
//!   origin で、撮った中身が文書や script として開かれないようにする。
use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, header};
use axum::response::Response;
use capture_deck_core::screen::is_uuid;
use http_body_util::Full;
use percent_encoding::percent_decode_str;

use crate::App;
use crate::auth::flow::Secret;
use crate::outbound::Http;
use crate::relay::{self, Outgoing, PASS_BYTES};
use crate::signin::session_of;

/// 検証の報告の言語。daemon が辞書を持つ言語のうち、画面が持つ物。
pub const LOCALES: [&str; 2] = ["ja", "en"];
/// 検証の profile。`spec` は仕様が求める事、`browserhive` は、その上に BrowserHive の WACZ の profile が求める事。
pub const PROFILES: [&str; 2] = ["spec", "browserhive"];
/// 本文の道（`record/body`）が通す、絵の型。**SVG は入れない**（script を持てる）。
pub const RASTER: [&str; 5] = [
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "image/avif",
];
/// JSON の数として、ずれずに運べる上限（2^53 - 1）。
const MAX_NUMBER: u64 = 9_007_199_254_740_991;
/// WACZ の中の path の長さの上限。
const MAX_PATH: usize = 4096;
/// capture-ledger が返す、署名付きの URL の答えの上限。
const SIGNED_LIMIT: usize = 64 * 1024;

/// daemon の答えの頭が届くまでに待つ長さ。大きい WACZ の検証は、分の単位でかかる。
pub const VALIDATOR_PATIENCE: std::time::Duration = std::time::Duration::from_secs(600);

/// WACZ を検証する daemon。**鍵を持たない**（読むのは、capture-ledger が署名した URL だけ）。
#[derive(Clone, Debug)]
pub struct Validator {
    /// daemon の origin（`http://127.0.0.1:7180`。末尾の `/` は無い）。
    pub origin: String,
    /// 送る手（HTTP の client）。
    pub http: Http,
}

/// daemon へ行く道の名。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Validate,
    Lines,
    Line,
    Records,
    Record,
    RecordBody,
}

impl Op {
    /// どの道も。
    pub const ALL: [Self; 6] = [
        Self::Validate,
        Self::Lines,
        Self::Line,
        Self::Records,
        Self::Record,
        Self::RecordBody,
    ];

    /// 道の名（`/wacz/<id>/` の後ろ。daemon の path も同じ）。
    pub fn name(self) -> &'static str {
        match self {
            Self::Validate => "validate",
            Self::Lines => "lines",
            Self::Line => "line",
            Self::Records => "records",
            Self::Record => "record",
            Self::RecordBody => "record/body",
        }
    }

    /// この道が受ける method。検証は、daemon を働かせるので POST。ほかは読むだけなので GET（`<img src>` も GET）。
    pub fn method(self) -> Method {
        if self == Self::Validate {
            Method::POST
        } else {
            Method::GET
        }
    }
}

/// 読んだ道。
#[derive(Debug, PartialEq, Eq)]
pub struct Route<'a> {
    /// archive の id（UUID の形）。
    pub archive: &'a str,
    pub op: Op,
    /// `?` より後ろ（無ければ空）。
    pub query: &'a str,
}

/// `/wacz/<id>/<op>?…` を読む。合わなければ `None`。
pub fn parse(target: &str) -> Option<Route<'_>> {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let (archive, name) = path.strip_prefix("/wacz/")?.split_once('/')?;
    let op = Op::ALL.into_iter().find(|op| op.name() == name)?;
    is_uuid(archive).then_some(Route { archive, op, query })
}

/// 引数の誤り（400 で返す）。句と、値の名。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BadParam {
    /// 要る引数が無い・数でない。
    Required(&'static str),
    UnknownLocale(String),
    UnknownProfile(String),
}

/// `query` を、符号を解いて、名と値の並びにする（`+` は空白。読めない符号の組は捨てる）。
fn pairs(query: &str) -> Vec<(String, String)> {
    let decode = |text: &str| {
        percent_decode_str(&text.replace('+', " "))
            .decode_utf8()
            .ok()
            .map(std::borrow::Cow::into_owned)
    };
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .filter_map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            Some((decode(name)?, decode(value)?))
        })
        .collect()
}

/// 道ごとに、daemon へ渡す引数（読む元を除く）を組む。**署名をもらう前に検査する**（引数が壊れているのに、capture-ledger へ
/// 行かない）。
pub fn params_for(
    op: Op,
    query: &str,
) -> Result<serde_json::Map<String, serde_json::Value>, BadParam> {
    let given = pairs(query);
    // 同じ名が 2 つ在れば、初めの物。空の値は、無いのと同じ。
    let text = |name: &str| {
        given
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
            .filter(|value| !value.is_empty())
    };
    let path = || {
        text("path")
            .filter(|path| path.len() <= MAX_PATH)
            .map(serde_json::Value::from)
            .ok_or(BadParam::Required("path"))
    };
    // `least` 以上の整数だけ（符号・小数・指数・空白の付いた形は、数として受けない）。
    let number_from = |name: &'static str, least: u64| {
        text(name)
            .filter(|digits| digits.len() <= 16 && digits.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|digits| digits.parse::<u64>().ok())
            .filter(|number| (least..=MAX_NUMBER).contains(number))
            .map(serde_json::Value::from)
            .ok_or(BadParam::Required(name))
    };
    let number = |name: &'static str| number_from(name, 0);
    // 数える引数（行の数・byte の長さ）は、1 以上（daemon が、0 を断る）。
    let amount = |name: &'static str| number_from(name, 1);
    let mut params = serde_json::Map::new();
    match op {
        Op::Validate => {
            // 報告の文は、daemon が言語ごとに持つ。画面が言語を送らなければ日本語。知らない言語は、黙って別の言語に
            // 倒さずに断る。
            let locale = text("locale").unwrap_or("ja");
            if !LOCALES.contains(&locale) {
                return Err(BadParam::UnknownLocale(locale.to_owned()));
            }
            params.insert("locale".to_owned(), locale.into());
            // profile は、送られた時だけ渡す（送らなければ、daemon の既定）。
            if let Some(profile) = text("profile") {
                if !PROFILES.contains(&profile) {
                    return Err(BadParam::UnknownProfile(profile.to_owned()));
                }
                params.insert("profile".to_owned(), profile.into());
            }
        }
        Op::Lines | Op::Records => {
            params.insert("path".to_owned(), path()?);
            params.insert("from".to_owned(), number("from")?);
            params.insert("count".to_owned(), amount("count")?);
        }
        Op::Line => {
            params.insert("path".to_owned(), path()?);
            params.insert("n".to_owned(), number("n")?);
        }
        Op::Record | Op::RecordBody => {
            params.insert("path".to_owned(), path()?);
            params.insert("offset".to_owned(), number("offset")?);
            params.insert("length".to_owned(), amount("length")?);
        }
    }
    Ok(params)
}

fn bad_param(error: &BadParam) -> Response {
    let body = match error {
        BadParam::Required(name) => {
            serde_json::json!({ "error": "parameter required", "params": { "name": name } })
        }
        BadParam::UnknownLocale(locale) => {
            serde_json::json!({ "error": "unknown locale", "params": { "locale": locale } })
        }
        BadParam::UnknownProfile(profile) => {
            serde_json::json!({ "error": "unknown profile", "params": { "profile": profile } })
        }
    };
    relay::told(StatusCode::BAD_REQUEST, &body)
}

/// この画面のページからの要求か（`Origin` が、この server の `Host` と同じ）。検証を頼む POST に掛ける: よそのページの
/// form が、利用者のブラウザから daemon を働かせるのを止める。
fn from_own_page(headers: &HeaderMap) -> bool {
    let value = |name| {
        headers
            .get(name)
            .and_then(|value: &HeaderValue| value.to_str().ok())
    };
    match (value(header::HOST), value(header::ORIGIN)) {
        (Some(host), Some(origin)) => origin == format!("http://{host}"),
        _ => false,
    }
}

/// `/wacz/*`。
pub(crate) async fn read(State(app): State<App>, request: Request<Body>) -> Response {
    let (parts, _) = request.into_parts();
    let target = relay::target_of(&parts.uri);
    let Some(route) = parse(target) else {
        return relay::told(
            StatusCode::NOT_FOUND,
            &serde_json::json!({ "error": "not found" }),
        );
    };
    let expected = route.op.method();
    if parts.method != expected {
        let mut response = relay::told(
            StatusCode::METHOD_NOT_ALLOWED,
            &serde_json::json!({ "error": if expected == Method::POST { "POST only" } else { "GET only" } }),
        );
        if let Ok(allow) = HeaderValue::from_str(expected.as_str()) {
            response.headers_mut().insert(header::ALLOW, allow);
        }
        return response;
    }
    if expected == Method::POST && !from_own_page(&parts.headers) {
        tracing::info!(reason = "not from a deck page", path = %parts.uri.path(), "refused");
        return relay::told(
            StatusCode::FORBIDDEN,
            &serde_json::json!({ "error": "not from a deck page" }),
        );
    }
    // 壊れた引数は、署名をもらう前に 400。
    let params = match params_for(route.op, route.query) {
        Ok(params) => params,
        Err(error) => return bad_param(&error),
    };
    let (Some(ledger), Some(validator), Some(auth)) = (&app.ledger, &app.validator, &app.auth)
    else {
        return relay::not_signed_in("not signed in");
    };
    let Some(session) = session_of(&parts.headers) else {
        return relay::not_signed_in("not signed in");
    };

    // 1. capture-ledger に、署名付きの URL をもらう（その人の token で。見てよい archive でなければ、ここで断られる）。
    let ask = Outgoing {
        method: Method::POST,
        target: format!("/api/archives/{}/url", route.archive),
        body: None,
        language: relay::spoken_language(&parts.headers),
        idempotency: None,
    };
    let signed = match relay::to_ledger(ledger, auth, session, &ask).await {
        Ok(signed) => signed,
        Err(refused) => return refused,
    };
    if !signed.status().is_success() {
        // 通った答えでなければ、capture-ledger の答えをそのまま返し、daemon は呼ばない。
        return relay::pass_text(signed, false);
    }
    let Some(url) = signed_url(signed).await else {
        return relay::told(
            StatusCode::BAD_GATEWAY,
            &serde_json::json!({ "error": "ledger answered no signed url" }),
        );
    };

    // 2. daemon に、URL と引数を渡す。
    let mut body = params;
    body.insert(
        "source".to_owned(),
        serde_json::json!({ "kind": "uri", "uri": url.expose() }),
    );
    let call = Request::builder()
        .method(Method::POST)
        .uri(format!("{}/{}", validator.origin, route.op.name()))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Full::new(Bytes::from(
            serde_json::Value::Object(body).to_string(),
        )));
    let Ok(call) = call else {
        return relay::told(
            StatusCode::BAD_GATEWAY,
            &serde_json::json!({ "error": "bad request" }),
        );
    };
    match validator.http.open(call).await {
        Ok(answer) => answer_for(route.op, answer, &url).await,
        // 何が居ないかを言う。訳は、つなぎの誤りの文（要求の本文は入らないので、署名付きの URL は載らない）。
        Err(failure) => relay::told(
            StatusCode::BAD_GATEWAY,
            &serde_json::json!({
                "error": "validator unreachable",
                "params": { "url": validator.origin, "cause": failure.to_string() },
            }),
        ),
    }
}

/// daemon の答えを、道の種類に合う型の時だけ、ブラウザへ返す。
///
/// - 本文の道の、通った答え: 絵の型（[`RASTER`]）だけ。ほかの型は 502（撮った中身を、文書や script として開かせない）。
///   `Content-Security-Policy: sandbox` を、daemon が付けていなくても付ける。
/// - ほかの答え（JSON の道・誤りの答え）: いつも JSON として返す（daemon が別の型を言っても、その型では返さない）。
///   本文を読み、署名付きの URL の字が混ざっていれば、消してから返す（[`scrub`]）。`Cache-Control` は、いつも
///   `no-store`（daemon の本文の道は、自分で `no-store` を付けて返す）。
async fn answer_for(op: Op, answer: Response<Body>, url: &Secret) -> Response {
    let kind = answer
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|value| {
            value
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase()
        });
    if op == Op::RecordBody && answer.status().is_success() {
        if !kind.is_some_and(|kind| RASTER.contains(&kind.as_str())) {
            return relay::told(
                StatusCode::BAD_GATEWAY,
                &serde_json::json!({ "error": "not a raster image" }),
            );
        }
        let mut response = relay::pass(answer, &PASS_BYTES, false);
        response.headers_mut().insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("sandbox"),
        );
        return response;
    }
    // JSON の道と、誤りの答え: 本文を読み、署名付きの URL の字が混ざっていれば消してから返す。
    let (parts, body) = answer.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, JSON_LIMIT).await else {
        return relay::told(
            StatusCode::BAD_GATEWAY,
            &serde_json::json!({ "error": "validator answer too large" }),
        );
    };
    let json = kind.is_some_and(|kind| kind == "application/json");
    let kept = |name: HeaderName| parts.headers.get(&name).cloned();
    let content_type = kept(header::CONTENT_TYPE)
        .filter(|_| json)
        .unwrap_or(HeaderValue::from_static("application/json; charset=utf-8"));
    // 権限で閉じた archive の中身を、ブラウザの cache に残さない（daemon が何と言っても。中継の字の道と同じ決め）。
    let cache = HeaderValue::from_static("no-store");
    let mut response = Response::new(Body::from(scrub(&bytes, url.expose())));
    *response.status_mut() = parts.status;
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, content_type);
    response.headers_mut().insert(header::CACHE_CONTROL, cache);
    response
}

/// JSON の答え（行・レコード・検証の報告・誤り）の本文の上限。越える答えは、通さない（502 の `validator answer too
/// large`。絵の本文の道の断り `not a raster image` とは、別の文）。
///
/// 1 レコードを読む道（`record`）の `length` には、上限を置かない: 画面は、索引の言う範囲（offset と length）の
/// まま訊く（圧縮した 1 かたまりなので、短く切ると、読めない）。答えを小さく保つのは、daemon の仕事 —— 行の窓は
/// 1 行 2 KiB・500 行まで、1 行を丸ごと読む道は 4 MiB まで、レコードの字の本文は頭だけ（`truncated`）、字でない
/// 本文は大きさだけを返す。だから、ふつうの答えは、この上限に遠い。越えるのは、daemon が約束を外した時で、
/// その時は、ここで断る。
const JSON_LIMIT: usize = 32 * 1024 * 1024;

/// 署名付きの URL の字を消した跡に置く字。
const HIDDEN: &[u8] = b"(signed URL)";

/// `body` から、署名付きの URL（`url`）の字を消す。
///
/// 探す物: URL の全体・`?` より後ろの全体・**query の欄の値 1 つずつ**（署名そのものは、`X-Amz-Signature` の値。store の
/// 誤りの答えは、値だけを書き返す事が在る。欄を並べ替えた形も、値で当たる）。どれも、16 字より短い物は探さない（ほかの
/// 字に当たる）。それぞれを、そのままの形・`%` の符号を解いた形・JSON の中で書き替わりうる形（`&` → `\u0026`・
/// `/` → `\/`）で探す。
fn scrub(body: &[u8], url: &str) -> Vec<u8> {
    let query = url.split_once('?').map_or("", |(_, query)| query);
    let values = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(_, value)| value);
    let mut needles: Vec<String> = Vec::new();
    for text in [url, query].into_iter().chain(values) {
        let decoded = percent_decode_str(text).decode_utf8_lossy().into_owned();
        for form in [text.to_owned(), decoded] {
            if form.len() < 16 {
                continue;
            }
            needles.push(form.replace('&', "\\u0026"));
            needles.push(form.replace('/', "\\/"));
            needles.push(form.replace('&', "\\u0026").replace('/', "\\/"));
            needles.push(form);
        }
    }
    // 長い物から消す（全体を消す前に、その一部だけを消さない）。
    needles.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    needles.dedup();
    let mut out = body.to_vec();
    for needle in &needles {
        out = replace(out, needle.as_bytes(), HIDDEN);
    }
    out
}

/// `haystack` の中の `needle` を、みな `with` に替える。**無ければ、写さずに、そのまま返す**（探す字は、URL の
/// 欄の数だけ在る。長い答えを、当たらない字の数だけ、写さない）。
fn replace(haystack: Vec<u8>, needle: &[u8], with: &[u8]) -> Vec<u8> {
    let Some(first) = find(&haystack, needle, 0) else {
        return haystack;
    };
    let mut out = Vec::with_capacity(haystack.len());
    let (mut copied, mut found) = (0, Some(first));
    while let Some(at) = found {
        out.extend_from_slice(&haystack[copied..at]);
        out.extend_from_slice(with);
        copied = at + needle.len();
        found = find(&haystack, needle, copied);
    }
    out.extend_from_slice(&haystack[copied..]);
    out
}

/// `haystack` の `from` から後ろで、`needle` が始まる、初めの位置。
fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    let first = *needle.first()?;
    let last = haystack.len().checked_sub(needle.len())?;
    let mut at = from;
    while at <= last {
        // 頭の 1 byte が合う所まで、飛ぶ。
        at += haystack[at..=last].iter().position(|byte| *byte == first)?;
        if haystack[at..].starts_with(needle) {
            return Some(at);
        }
        at += 1;
    }
    None
}

/// capture-ledger の答え（`{"url": "…"}`）から、署名付きの URL を読む。読めなければ `None`。
async fn signed_url(signed: Response<Body>) -> Option<Secret> {
    let bytes = axum::body::to_bytes(signed.into_body(), SIGNED_LIMIT)
        .await
        .ok()?;
    let body: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let url = body.get("url")?.as_str().filter(|url| !url.is_empty())?;
    Some(Secret::new(url))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "5b0c0003-6a1e-4000-8000-000000000003";

    #[test]
    fn 道を読む() {
        for op in Op::ALL {
            let target = format!("/wacz/{ID}/{}?path=a&n=1", op.name());
            let want = Route {
                archive: ID,
                op,
                query: "path=a&n=1",
            };
            assert_eq!(parse(&target), Some(want), "{target}");
        }
        assert_eq!(
            parse(&format!("/wacz/{ID}/lines")).map(|route| route.query),
            Some("")
        );
        // id は、UUID の形だけ（capture-ledger も、UUID だけを受ける）。
        assert_eq!(parse("/wacz/abc/validate"), None);
    }

    #[test]
    fn 道でない形は読まない() {
        let long = format!("/wacz/{}/lines", "a".repeat(65));
        for target in [
            "/wacz/",
            "/wacz/x",
            "/wacz//lines",
            "/wacz/ABC/lines",
            "/wacz/..%2f/lines",
            "/wacz/../lines",
            "/wacz/a%2Fb/lines",
            "/wacz/5b0c0003-6a1e-4000-8000-000000000003/unknown",
            "/wacz/5b0c0003-6a1e-4000-8000-000000000003/lines/",
            "/wacz/5b0c0003-6a1e-4000-8000-000000000003/record/body/x",
            "/wacz/5b0c0003-6a1e-4000-8000-000000000003/Record",
            "/wacz/5b0c0003-6a1e-4000-8000-000000000003",
            "/wacz/5b0c0003/lines",
            "/wacz/5B0C0003-6A1E-4000-8000-000000000003/lines",
            "/api/wacz/abc/lines",
            long.as_str(),
            "",
        ] {
            assert_eq!(parse(target), None, "{target}");
        }
    }

    #[test]
    fn 検証の道だけ_post() {
        for op in Op::ALL {
            let want = if op == Op::Validate {
                Method::POST
            } else {
                Method::GET
            };
            assert_eq!(op.method(), want, "{op:?}");
        }
    }

    fn json(op: Op, query: &str) -> Result<serde_json::Value, BadParam> {
        params_for(op, query).map(serde_json::Value::Object)
    }

    #[test]
    fn 道ごとの引数を組む() {
        use serde_json::json as want;
        assert_eq!(json(Op::Validate, "").unwrap(), want!({ "locale": "ja" }));
        assert_eq!(
            json(Op::Validate, "locale=en").unwrap(),
            want!({ "locale": "en" })
        );
        assert_eq!(
            json(Op::Validate, "locale=ja&profile=browserhive").unwrap(),
            want!({ "locale": "ja", "profile": "browserhive" })
        );
        assert_eq!(
            json(Op::Lines, "path=indexes%2Findex.cdx&from=0&count=50").unwrap(),
            want!({ "path": "indexes/index.cdx", "from": 0, "count": 50 })
        );
        assert_eq!(
            json(Op::Records, "path=archive/data.warc.gz&from=10&count=5").unwrap(),
            want!({ "path": "archive/data.warc.gz", "from": 10, "count": 5 })
        );
        assert_eq!(
            json(Op::Line, "path=a+b.txt&n=3").unwrap(),
            want!({ "path": "a b.txt", "n": 3 })
        );
        for op in [Op::Record, Op::RecordBody] {
            assert_eq!(
                json(op, "path=a.warc&offset=9007199254740991&length=1").unwrap(),
                want!({ "path": "a.warc", "offset": 9_007_199_254_740_991_u64, "length": 1 })
            );
        }
        // 知らない引数は運ばない。同じ名が 2 つ在れば、初めの物。
        assert_eq!(
            json(Op::Line, "path=a&n=1&n=2&source=x&uri=http://evil.example/").unwrap(),
            want!({ "path": "a", "n": 1 })
        );
    }

    #[test]
    fn 足りない引数と_数でない引数は断る() {
        let required = |name| Err(BadParam::Required(name));
        assert_eq!(json(Op::Lines, "from=0&count=1"), required("path"));
        assert_eq!(json(Op::Lines, "path=&from=0&count=1"), required("path"));
        assert_eq!(json(Op::Lines, "path=a&count=1"), required("from"));
        assert_eq!(json(Op::Lines, "path=a&from=0"), required("count"));
        assert_eq!(json(Op::Line, "path=a"), required("n"));
        assert_eq!(json(Op::Record, "path=a&offset=0"), required("length"));
        let long = format!("path={}&n=1", "a".repeat(MAX_PATH + 1));
        assert_eq!(json(Op::Line, &long), required("path"));
        for n in [
            "",
            "-1",
            "+1",
            "1.5",
            "1e3",
            "0x10",
            " 1",
            "abc",
            "NaN",
            "9007199254740992",
            "99999999999999999",
        ] {
            assert_eq!(
                json(Op::Line, &format!("path=a&n={n}")),
                required("n"),
                "{n:?}"
            );
        }
    }

    #[test]
    fn 知らない言語と_profile_は断る() {
        assert_eq!(
            json(Op::Validate, "locale=fr"),
            Err(BadParam::UnknownLocale("fr".to_owned()))
        );
        assert_eq!(
            json(Op::Validate, "profile=strict"),
            Err(BadParam::UnknownProfile("strict".to_owned()))
        );
    }

    #[test]
    fn 数える引数は_1_以上_始まりと位置は_0_から() {
        let required = |name| Err(BadParam::Required(name));
        assert_eq!(json(Op::Lines, "path=a&from=0&count=0"), required("count"));
        assert_eq!(
            json(Op::Records, "path=a&from=0&count=0"),
            required("count")
        );
        assert_eq!(
            json(Op::Record, "path=a&offset=0&length=0"),
            required("length")
        );
        assert!(json(Op::Record, "path=a&offset=0&length=1").is_ok());
        assert!(json(Op::Line, "path=a&n=0").is_ok());
    }

    #[test]
    fn 答えの本文から_署名付きの_url_の字を消す() {
        let url = "http://127.0.0.1:8333/bucket/a.wacz?X-Amz-Signature=abcdef0123456789&X-Amz-Expires=300";
        let query = "X-Amz-Signature=abcdef0123456789&X-Amz-Expires=300";
        let escaped = url.replace('&', "\\u0026");
        let slashed = url.replace('/', "\\/");
        for body in [
            format!(r#"{{"message":"cannot read {url}"}}"#),
            format!(r#"{{"message":"cannot read {escaped}"}}"#),
            format!(r#"{{"message":"cannot read {slashed}"}}"#),
            format!(r#"{{"message":"bad query {query} (twice: {query})"}}"#),
            format!("{url}{url}"),
        ] {
            let out = String::from_utf8(scrub(body.as_bytes(), url)).unwrap();
            assert!(
                !out.contains("abcdef0123456789") && !out.contains("X-Amz"),
                "{out}"
            );
            assert!(out.contains("(signed URL)"), "{out}");
        }
        // URL の無い本文は、そのまま。UTF-8 でない byte も、そのまま。
        assert_eq!(
            scrub(br#"{"lines":["a","b"]}"#, url),
            br#"{"lines":["a","b"]}"#
        );
        assert_eq!(scrub(&[0xff, 0xfe, b'a'], url), [0xff, 0xfe, b'a']);
        // 短い URL（query が無い・短い）は、全体だけを探す。
        let short = "http://127.0.0.1:8333/a?x=1";
        assert_eq!(
            scrub(b"see http://127.0.0.1:8333/a?x=1 and x=1", short),
            b"see (signed URL) and x=1"
        );
    }

    #[test]
    fn 署名の値だけ_欄の並べ替え_符号を解いた形も消す() {
        let signature = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let credential = "AKIAEXAMPLE%2F20261227%2Fus-east-1%2Fs3%2Faws4_request";
        let url = format!(
            "http://127.0.0.1:8333/bucket/a.wacz?X-Amz-Credential={credential}&X-Amz-Expires=300&X-Amz-Signature={signature}"
        );
        for body in [
            // store の誤りの答えが、署名の値だけを書き返した形。
            format!("<Error><SignatureProvided>{signature}</SignatureProvided></Error>"),
            // 欄を並べ替えた形。
            format!("X-Amz-Signature={signature}&X-Amz-Credential={credential}"),
            // 符号を解いた形（そのままと、JSON の中で / が書き替わった形）。
            "credential AKIAEXAMPLE/20261227/us-east-1/s3/aws4_request".to_owned(),
            r"credential AKIAEXAMPLE\/20261227\/us-east-1\/s3\/aws4_request".to_owned(),
        ] {
            let out = String::from_utf8(scrub(body.as_bytes(), &url)).unwrap();
            assert!(
                !out.contains(signature) && !out.contains("AKIAEXAMPLE"),
                "{out}"
            );
            assert!(out.contains("(signed URL)"), "{out}");
        }
        // 短い値（期限の秒）は、探さない。
        assert_eq!(
            scrub(b"expires in 300 seconds", &url),
            b"expires in 300 seconds"
        );
    }

    #[test]
    fn 長い答えと_欄の多い_url_でも_みな消し_ほかの字は_そのまま残す() {
        // 欄が 7 つ在る URL（S3 の署名付きの URL の形。作り物）。
        let signature = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let credential = "AKIAEXAMPLE%2F20261230%2Fus-east-1%2Fs3%2Faws4_request";
        let query = format!(
            "X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Credential={credential}&X-Amz-Date=20261230T000000Z&X-Amz-Expires=300&X-Amz-SignedHeaders=host&X-Amz-Signature={signature}&x-id=GetObject"
        );
        let url = format!("http://127.0.0.1:8333/bucket/a.wacz?{query}");
        // 1 行を丸ごと読む道の上限（4 MiB）ほどの答えの、あちこちに、URL のいろいろな形を置く。
        let filler = "a".repeat(700 * 1024);
        let forms = [
            url.clone(),
            query.clone(),
            signature.to_owned(),
            "AKIAEXAMPLE/20261230/us-east-1/s3/aws4_request".to_owned(),
            url.replace('&', "\\u0026"),
            url.replace('/', "\\/"),
        ];
        let mut body = String::new();
        let mut want = String::new();
        for form in &forms {
            body.push_str(&format!("{filler}[[{form}]]"));
            want.push_str(&format!("{filler}[[(signed URL)]]"));
        }
        body.push_str(&filler);
        want.push_str(&filler);
        assert!(body.len() > 4 * 1024 * 1024);
        let out = String::from_utf8(scrub(body.as_bytes(), &url)).unwrap();
        // 秘密の字は、どれも残らず、ほかの字は、1 字も変わらない。
        assert!(
            out == want,
            "消した後の字が、違う（長さ {} と {}）",
            out.len(),
            want.len()
        );
        // 探す字の頭の byte だけが、何度も出る答え（当たりは無い）も、そのまま。
        let near =
            "http://127.0.0.1:8333/bucket/a.wacz?X-Amz-Algorithm=AWS4-HMAC-SHA25".repeat(1000);
        assert_eq!(scrub(near.as_bytes(), &url), near.as_bytes());
        // 探す字が、終わりで切れている答えも、そのまま。終わりに在る物は、消す。
        let cut = &signature[..signature.len() - 1];
        assert_eq!(scrub(cut.as_bytes(), &url), cut.as_bytes());
        assert_eq!(
            scrub(format!("x{signature}").as_bytes(), &url),
            b"x(signed URL)"
        );
    }
}
