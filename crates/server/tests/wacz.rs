//! WACZ の中身を読む道（`/wacz/*`）を、router を直に呼んで見る。capture-ledger・検証の daemon・IdP は、偽物を
//! 127.0.0.1 の空いた port に立てる。
//!
//! 見るのは、順（署名付きの URL をもらってから daemon に渡す。見てよい archive でなければ daemon まで行かない）と、
//! 署名付きの URL が、どの答えにも出ない事。
mod common;

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, Response, StatusCode};
use capture_deck::outbound::Http;
use capture_deck::relay::Ledger;
use capture_deck::wacz::Validator;
use capture_deck::{Config, app};
use common::{Fake, FakeLedger, Reply, query_of};
use http_body_util::BodyExt;
use tower::ServiceExt;

const PORT: u16 = 7090;
const HOST: &str = "127.0.0.1:7090";
const ORIGIN: &str = "http://127.0.0.1:7090";
const ID: &str = "5b0c0003-6a1e-4000-8000-000000000003";
/// 偽の capture-ledger が返す、署名付きの URL（作り物）。
const SIGNED: &str = "http://127.0.0.1:8333/bucket/a.wacz?X-Amz-Signature=SIGNED-HIDDEN-0123456789&X-Amz-Expires=300";

struct Desk {
    deck: Router,
    ledger: FakeLedger,
    validator: FakeLedger,
    cookie: String,
}

impl Desk {
    async fn start() -> Self {
        let idp = Fake::start().await;
        let ledger = FakeLedger::start().await;
        let validator = FakeLedger::start().await;
        ledger.reply(Reply::json(
            StatusCode::OK,
            &serde_json::json!({ "url": SIGNED }),
        ));
        let deck = app(&Config {
            port: PORT,
            auth: Some(Arc::new(idp.auth())),
            ledger: Some(Ledger {
                origin: ledger.origin.clone(),
                http: Http::new(Duration::from_secs(5)),
            }),
            validator: Some(Validator {
                origin: validator.origin.clone(),
                http: Http::new(Duration::from_secs(5)),
            }),
        });
        let cookie = sign_in(&deck).await;
        Self {
            deck,
            ledger,
            validator,
            cookie,
        }
    }

    async fn ask(&self, method: Method, target: &str, headers: &[(&str, &str)]) -> Response<Body> {
        let mut all = vec![("cookie", self.cookie.as_str())];
        all.extend_from_slice(headers);
        send(&self.deck, method, target, &all).await
    }

    async fn get(&self, target: &str) -> Response<Body> {
        self.ask(Method::GET, target, &[]).await
    }

    /// この画面のページからの POST。
    async fn post(&self, target: &str) -> Response<Body> {
        self.ask(Method::POST, target, &[("origin", ORIGIN)]).await
    }
}

async fn send(
    deck: &Router,
    method: Method,
    target: &str,
    headers: &[(&str, &str)],
) -> Response<Body> {
    let mut request = Request::builder()
        .method(method)
        .uri(target)
        .header("host", HOST);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let request = request.body(Body::empty()).expect("要求を組める");
    deck.clone()
        .oneshot(request)
        .await
        .expect("router は誤りを返さない")
}

async fn sign_in(deck: &Router) -> String {
    let navigate = [
        ("sec-fetch-dest", "document"),
        ("sec-fetch-mode", "navigate"),
    ];
    let to_idp = send(deck, Method::GET, "/login", &navigate).await;
    let state = query_of(header_of(&to_idp, "location").expect("IdP へ回す"))["state"].clone();
    let back = send(
        deck,
        Method::GET,
        &format!("/callback?code=c&state={state}"),
        &navigate,
    )
    .await;
    let cookie = header_of(&back, "set-cookie").expect("Set-Cookie が在る");
    cookie.split(';').next().expect("cookie の頭").to_owned()
}

fn header_of<'a>(response: &'a Response<Body>, name: &str) -> Option<&'a str> {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
}

async fn bytes(response: Response<Body>) -> Vec<u8> {
    response
        .into_body()
        .collect()
        .await
        .expect("本文を読める")
        .to_bytes()
        .to_vec()
}

async fn json(response: Response<Body>) -> serde_json::Value {
    serde_json::from_slice(&bytes(response).await).expect("JSON")
}

/// 答えの見出しと本文の字（署名付きの URL が出ていないかを見るため）。
async fn shown(response: Response<Body>) -> String {
    let headers = format!("{:?}", response.headers());
    format!(
        "{headers}\n{}",
        String::from_utf8_lossy(&bytes(response).await)
    )
}

#[tokio::test]
async fn 署名付きの_url_をもらってから_daemon_に渡し_答えを返す() {
    let desk = Desk::start().await;
    desk.validator.reply(Reply::json(
        StatusCode::OK,
        &serde_json::json!({ "lines": ["a", "b"] }),
    ));
    let response = desk
        .get(&format!(
            "/wacz/{ID}/lines?path=indexes%2Findex.cdx&from=0&count=2"
        ))
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        json(response).await,
        serde_json::json!({ "lines": ["a", "b"] })
    );

    // 1. capture-ledger には、その人の token で、署名を頼む。
    let asked = desk.ledger.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "POST");
    assert_eq!(asked[0].target, format!("/api/archives/{ID}/url"));
    assert_eq!(asked[0].header("authorization"), Some("Bearer access-1"));
    assert_eq!(asked[0].body, "");

    // 2. daemon には、URL と引数を渡す。token も cookie も渡さない。
    let called = desk.validator.asked();
    assert_eq!(called.len(), 1);
    assert_eq!(called[0].method, "POST");
    assert_eq!(called[0].target, "/lines");
    assert_eq!(called[0].header("content-type"), Some("application/json"));
    assert_eq!(called[0].header("authorization"), None);
    assert_eq!(called[0].header("cookie"), None);
    let body: serde_json::Value = serde_json::from_str(&called[0].body).expect("JSON");
    assert_eq!(
        body,
        serde_json::json!({
            "source": { "kind": "uri", "uri": SIGNED },
            "path": "indexes/index.cdx",
            "from": 0,
            "count": 2,
        })
    );
}

#[tokio::test]
async fn どの道も_daemon_の同じ名の道へ渡す() {
    let desk = Desk::start().await;
    for (target, path, want) in [
        (
            format!("/wacz/{ID}/line?path=a&n=3"),
            "/line",
            serde_json::json!({ "path": "a", "n": 3 }),
        ),
        (
            format!("/wacz/{ID}/records?path=a&from=1&count=2"),
            "/records",
            serde_json::json!({ "path": "a", "from": 1, "count": 2 }),
        ),
        (
            format!("/wacz/{ID}/record?path=a&offset=10&length=20"),
            "/record",
            serde_json::json!({ "path": "a", "offset": 10, "length": 20 }),
        ),
        (
            format!("/wacz/{ID}/record/body?path=a&offset=10&length=20"),
            "/record/body",
            serde_json::json!({ "path": "a", "offset": 10, "length": 20 }),
        ),
    ] {
        // 本文の道は、絵の型の答えだけを通すので、偽の daemon に絵を返させる。ほかの道は JSON。
        desk.validator.reply(if path == "/record/body" {
            Reply {
                status: StatusCode::OK,
                headers: vec![("content-type", "image/png".to_owned())],
                body: vec![0x89, 0x50, 0x4e, 0x47],
            }
        } else {
            Reply::json(StatusCode::OK, &serde_json::json!({ "ok": true }))
        });
        assert_eq!(desk.get(&target).await.status(), StatusCode::OK, "{target}");
        let called = desk
            .validator
            .asked()
            .last()
            .expect("daemon を呼んだ")
            .clone();
        assert_eq!(called.target, path);
        let mut body: serde_json::Value = serde_json::from_str(&called.body).expect("JSON");
        assert_eq!(body["source"]["uri"], SIGNED);
        body.as_object_mut().expect("object").remove("source");
        assert_eq!(body, want, "{target}");
    }

    // 検証は POST で、言語と profile を渡す。
    let response = desk
        .post(&format!(
            "/wacz/{ID}/validate?locale=en&profile=browserhive"
        ))
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    let called = desk
        .validator
        .asked()
        .last()
        .expect("daemon を呼んだ")
        .clone();
    assert_eq!(called.target, "/validate");
    let body: serde_json::Value = serde_json::from_str(&called.body).expect("JSON");
    assert_eq!(body["locale"], "en");
    assert_eq!(body["profile"], "browserhive");
    // 署名は、頼みのたびに取り直す（持っておかない）。
    assert_eq!(desk.ledger.asked().len(), 5);
}

#[tokio::test]
async fn byte_の答えは_daemon_の印ごと_そのまま返す() {
    let desk = Desk::start().await;
    let image = vec![0x89, 0x50, 0x4e, 0x47, 0xff, 0xfe, 0x00, 0x80];
    desk.validator.reply(Reply {
        status: StatusCode::OK,
        headers: vec![
            ("content-type", "image/png".to_owned()),
            ("content-length", image.len().to_string()),
            ("x-content-type-options", "nosniff".to_owned()),
            ("content-security-policy", "sandbox".to_owned()),
            ("cache-control", "private, max-age=300".to_owned()),
            ("x-internal", "hidden".to_owned()),
        ],
        body: image.clone(),
    });
    let response = desk
        .get(&format!("/wacz/{ID}/record/body?path=a&offset=0&length=8"))
        .await;
    assert_eq!(header_of(&response, "content-type"), Some("image/png"));
    assert_eq!(
        header_of(&response, "content-security-policy"),
        Some("sandbox")
    );
    assert_eq!(
        header_of(&response, "cache-control"),
        Some("private, max-age=300")
    );
    assert_eq!(header_of(&response, "x-internal"), None);
    assert_eq!(bytes(response).await, image);
}

#[tokio::test]
async fn 見てよい_archive_でなければ_daemon_まで行かない() {
    let desk = Desk::start().await;
    for status in [
        StatusCode::NOT_FOUND,
        StatusCode::FORBIDDEN,
        StatusCode::INTERNAL_SERVER_ERROR,
    ] {
        desk.ledger.reply(Reply::json(
            status,
            &serde_json::json!({ "error": "no such archive" }),
        ));
        let response = desk
            .get(&format!("/wacz/{ID}/lines?path=a&from=0&count=1"))
            .await;
        // capture-ledger の答えを、そのまま返す。
        assert_eq!(response.status(), status);
        assert_eq!(json(response).await["error"], "no such archive");
    }
    // 通った答えでも、URL が無ければ、daemon を呼ばない。
    for body in [
        serde_json::json!({}),
        serde_json::json!({ "url": "" }),
        serde_json::json!({ "url": 1 }),
        serde_json::json!([]),
    ] {
        desk.ledger.reply(Reply::json(StatusCode::OK, &body));
        let response = desk
            .get(&format!("/wacz/{ID}/lines?path=a&from=0&count=1"))
            .await;
        assert_eq!(response.status(), StatusCode::BAD_GATEWAY, "{body}");
    }
    assert!(desk.validator.asked().is_empty());
}

#[tokio::test]
async fn 壊れた引数は_署名をもらう前に断る() {
    let desk = Desk::start().await;
    for (target, error, param) in [
        (
            format!("/wacz/{ID}/lines?from=0&count=1"),
            "parameter required",
            ("name", "path"),
        ),
        (
            format!("/wacz/{ID}/lines?path=a&from=x&count=1"),
            "parameter required",
            ("name", "from"),
        ),
        (
            format!("/wacz/{ID}/line?path=a&n=-1"),
            "parameter required",
            ("name", "n"),
        ),
        (
            format!("/wacz/{ID}/record?path=a&offset=0"),
            "parameter required",
            ("name", "length"),
        ),
    ] {
        let response = desk.get(&target).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{target}");
        let body = json(response).await;
        assert_eq!(body["error"], error, "{target}");
        assert_eq!(body["params"][param.0], param.1, "{target}");
    }
    let response = desk.post(&format!("/wacz/{ID}/validate?locale=fr")).await;
    assert_eq!(json(response).await["error"], "unknown locale");
    let response = desk
        .post(&format!("/wacz/{ID}/validate?profile=strict"))
        .await;
    assert_eq!(json(response).await["error"], "unknown profile");
    assert!(desk.ledger.asked().is_empty());
    assert!(desk.validator.asked().is_empty());
}

#[tokio::test]
async fn 道ごとの_method_だけを受け_検証は_この画面のページからだけ() {
    let desk = Desk::start().await;
    let lines = format!("/wacz/{ID}/lines?path=a&from=0&count=1");
    let validate = format!("/wacz/{ID}/validate");
    for method in [Method::POST, Method::PUT, Method::DELETE, Method::HEAD] {
        let response = desk
            .ask(method.clone(), &lines, &[("origin", ORIGIN)])
            .await;
        assert_eq!(
            response.status(),
            StatusCode::METHOD_NOT_ALLOWED,
            "{method}"
        );
        assert_eq!(header_of(&response, "allow"), Some("GET"), "{method}");
    }
    for method in [Method::GET, Method::PUT, Method::HEAD] {
        let response = desk
            .ask(method.clone(), &validate, &[("origin", ORIGIN)])
            .await;
        assert_eq!(
            response.status(),
            StatusCode::METHOD_NOT_ALLOWED,
            "{method}"
        );
        assert_eq!(header_of(&response, "allow"), Some("POST"), "{method}");
    }
    // よそのページの form は、検証を頼めない。
    for origin in [
        None,
        Some("http://evil.example"),
        Some("http://127.0.0.1:7080"),
        Some("null"),
    ] {
        let headers: Vec<(&str, &str)> = origin
            .map(|origin| ("origin", origin))
            .into_iter()
            .collect();
        let response = desk.ask(Method::POST, &validate, &headers).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{origin:?}");
        assert_eq!(json(response).await["error"], "not from a deck page");
    }
    assert!(desk.ledger.asked().is_empty());
    assert!(desk.validator.asked().is_empty());
}

#[tokio::test]
async fn サインインしていなければ_401_で_どこにも送らない() {
    let desk = Desk::start().await;
    let response = send(
        &desk.deck,
        Method::GET,
        &format!("/wacz/{ID}/lines?path=a&from=0&count=1"),
        &[],
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let body = json(response).await;
    assert_eq!(body["error"], "not signed in");
    assert_eq!(body["login"], "/login");
    assert!(desk.ledger.asked().is_empty());
    assert!(desk.validator.asked().is_empty());
}

#[tokio::test]
async fn 道でない形は_404_よその_host_宛ては_403() {
    let desk = Desk::start().await;
    for target in [
        "/wacz/".to_owned(),
        format!("/wacz/{ID}"),
        format!("/wacz/{ID}/unknown"),
        format!("/wacz/{ID}/lines/"),
        "/wacz/ABC/lines?path=a&from=0&count=1".to_owned(),
        "/wacz/a%2Fb/lines?path=a&from=0&count=1".to_owned(),
    ] {
        let response = desk.get(&target).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{target}");
    }
    let request = Request::builder()
        .uri(format!("/wacz/{ID}/lines?path=a&from=0&count=1"))
        .header("host", "evil.example:7090")
        .header("cookie", &desk.cookie)
        .body(Body::empty())
        .expect("要求を組める");
    let response = desk.deck.clone().oneshot(request).await.expect("router");
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(desk.ledger.asked().is_empty());
}

#[tokio::test]
async fn 署名付きの_url_は_どの答えにも出ない() {
    let desk = Desk::start().await;
    let lines = format!("/wacz/{ID}/lines?path=a&from=0&count=1");

    // 通った答え・daemon の誤りの答え。
    for status in [
        StatusCode::OK,
        StatusCode::UNPROCESSABLE_ENTITY,
        StatusCode::INTERNAL_SERVER_ERROR,
    ] {
        desk.validator
            .reply(Reply::json(status, &serde_json::json!({ "error": "boom" })));
        let text = shown(desk.get(&lines).await).await;
        assert!(
            !text.contains("SIGNED-HIDDEN") && !text.contains("X-Amz"),
            "{status}: {text}"
        );
    }

    // daemon に届かない時（待ち受けていない port）。何が居ないかは言うが、URL は言わない。
    let idp = Fake::start().await;
    let ledger = FakeLedger::start().await;
    ledger.reply(Reply::json(
        StatusCode::OK,
        &serde_json::json!({ "url": SIGNED }),
    ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("取れる");
    let closed = format!("http://{}", listener.local_addr().expect("取れた所"));
    drop(listener);
    let deck = app(&Config {
        port: PORT,
        auth: Some(Arc::new(idp.auth())),
        ledger: Some(Ledger {
            origin: ledger.origin.clone(),
            http: Http::new(Duration::from_secs(5)),
        }),
        validator: Some(Validator {
            origin: closed.clone(),
            http: Http::new(Duration::from_secs(5)),
        }),
    });
    let cookie = sign_in(&deck).await;
    let response = send(&deck, Method::GET, &lines, &[("cookie", &cookie)]).await;
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    let text = shown(response).await;
    assert!(
        text.contains("validator unreachable") && text.contains(&closed),
        "{text}"
    );
    assert!(
        !text.contains("SIGNED-HIDDEN") && !text.contains("X-Amz") && !text.contains("access-1"),
        "{text}"
    );
}

#[tokio::test]
async fn 本文の道は_絵の型の答えだけを通し_いつも_sandbox_を付ける() {
    let desk = Desk::start().await;
    let body_route = format!("/wacz/{ID}/record/body?path=a&offset=0&length=8");
    let reply = |kind: &str| Reply {
        status: StatusCode::OK,
        headers: vec![("content-type", kind.to_owned())],
        body: b"<svg onload=alert(1)><script>alert(1)</script>".to_vec(),
    };
    // 絵の型なら通す。daemon が sandbox を付けていなくても、ここで付ける。
    for kind in [
        "image/png",
        "image/jpeg",
        "image/gif",
        "image/webp",
        "image/avif",
        "IMAGE/PNG; x=1",
    ] {
        desk.validator.reply(reply(kind));
        let response = desk.get(&body_route).await;
        assert_eq!(response.status(), StatusCode::OK, "{kind}");
        assert_eq!(
            header_of(&response, "content-security-policy"),
            Some("sandbox"),
            "{kind}"
        );
        assert_eq!(
            header_of(&response, "x-content-type-options"),
            Some("nosniff"),
            "{kind}"
        );
    }
    // 撮った中身を、文書や script として開ける型は、通さない。
    for kind in [
        "text/html",
        "text/html; charset=utf-8",
        "image/svg+xml",
        "application/xhtml+xml",
        "text/xml",
        "application/javascript",
        "text/javascript",
        "application/json",
        "application/octet-stream",
    ] {
        desk.validator.reply(reply(kind));
        let response = desk.get(&body_route).await;
        assert_eq!(response.status(), StatusCode::BAD_GATEWAY, "{kind}");
        assert_eq!(
            header_of(&response, "content-type"),
            Some("application/json; charset=utf-8"),
            "{kind}"
        );
        let text = String::from_utf8_lossy(&bytes(response).await).into_owned();
        assert!(
            !text.contains("<script>") && text.contains("not a raster image"),
            "{kind}: {text}"
        );
    }
    // 型を言わない答えも、通さない。
    desk.validator.reply(Reply {
        status: StatusCode::OK,
        headers: Vec::new(),
        body: b"<script>alert(1)</script>".to_vec(),
    });
    assert_eq!(
        desk.get(&body_route).await.status(),
        StatusCode::BAD_GATEWAY
    );
}

#[tokio::test]
async fn json_の道と誤りの答えは_daemon_が何と言っても_json_として返す() {
    let desk = Desk::start().await;
    for (status, target) in [
        (
            StatusCode::OK,
            format!("/wacz/{ID}/lines?path=a&from=0&count=1"),
        ),
        (
            StatusCode::OK,
            format!("/wacz/{ID}/record?path=a&offset=0&length=1"),
        ),
        // 本文の道の、誤りの答え（daemon が、絵でない中身を断った時など）。
        (
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            format!("/wacz/{ID}/record/body?path=a&offset=0&length=1"),
        ),
    ] {
        for kind in ["text/html", "image/svg+xml", "text/plain"] {
            desk.validator.reply(Reply {
                status,
                headers: vec![
                    ("content-type", kind.to_owned()),
                    ("content-security-policy", "script-src *".to_owned()),
                ],
                body: b"<script>alert(1)</script>".to_vec(),
            });
            let response = desk.get(&target).await;
            assert_eq!(response.status(), status, "{target} {kind}");
            assert_eq!(
                header_of(&response, "content-type"),
                Some("application/json; charset=utf-8"),
                "{target} {kind}"
            );
            assert_eq!(
                header_of(&response, "content-security-policy"),
                None,
                "{target} {kind}"
            );
            assert_eq!(
                header_of(&response, "x-content-type-options"),
                Some("nosniff"),
                "{target} {kind}"
            );
        }
    }
    // JSON の答えは、型をそのまま通す。
    desk.validator.reply(Reply::json(
        StatusCode::OK,
        &serde_json::json!({ "lines": [] }),
    ));
    let response = desk
        .get(&format!("/wacz/{ID}/lines?path=a&from=0&count=1"))
        .await;
    assert_eq!(
        header_of(&response, "content-type"),
        Some("application/json; charset=utf-8")
    );
}

#[tokio::test]
async fn json_の答えが上限を越えたら_通さず_絵でない本文とは_別の文で断る() {
    let desk = Desk::start().await;
    // JSON の答え（ここでは、レコード 1 本）は、32 MiB まで。ちょうどなら、通す。
    const LIMIT: usize = 32 * 1024 * 1024;
    let record = format!("/wacz/{ID}/record?path=a&offset=0&length=1");
    let answer = |size: usize| {
        let mut body = b"{\"x\":\"".to_vec();
        body.resize(size - 2, b'a');
        body.extend_from_slice(b"\"}");
        Reply {
            status: StatusCode::OK,
            headers: vec![("content-type", "application/json".to_owned())],
            body,
        }
    };
    desk.validator.reply(answer(LIMIT));
    let response = desk.get(&record).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(bytes(response).await.len(), LIMIT);
    // 1 byte でも越えたら、502 で断る（レコードの長さには、上限を置かないので、ここで断る）。
    desk.validator.reply(answer(LIMIT + 1));
    let response = desk.get(&record).await;
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(json(response).await["error"], "validator answer too large");
    // 絵の本文の道で、絵でない型の答えは、別の文で断る。
    desk.validator.reply(Reply {
        status: StatusCode::OK,
        headers: vec![("content-type", "text/html".to_owned())],
        body: b"<html></html>".to_vec(),
    });
    let response = desk
        .get(&format!("/wacz/{ID}/record/body?path=a&offset=0&length=1"))
        .await;
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(json(response).await["error"], "not a raster image");
}

#[tokio::test]
async fn daemon_の答えに署名付きの_url_が混ざっていても_消してから返す() {
    let desk = Desk::start().await;
    let lines = format!("/wacz/{ID}/lines?path=a&from=0&count=1");
    let escaped = SIGNED.replace('&', "\\u0026");
    let slashed = SIGNED.replace('/', "\\/");
    for (status, body) in [
        // daemon が、誤りの文に、渡された URL をそのまま書いた。
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!(r#"{{"code":"fetchFailed","message":"cannot read {SIGNED}"}}"#),
        ),
        // JSON の中で、& や / が書き替わった形。
        (
            StatusCode::BAD_GATEWAY,
            format!(r#"{{"message":"cannot read {escaped}"}}"#),
        ),
        (
            StatusCode::BAD_GATEWAY,
            format!(r#"{{"message":"cannot read {slashed}"}}"#),
        ),
        // 通った答えの中。
        (
            StatusCode::OK,
            format!(r#"{{"lines":["a"],"source":"{SIGNED}"}}"#),
        ),
        // 署名の値だけ（store の誤りの答えが、値を書き返した形）。
        (StatusCode::BAD_GATEWAY, r#"{"message":"upstream said <SignatureProvided>SIGNED-HIDDEN-0123456789</SignatureProvided>"}"#.to_owned()),
        // query だけ。
        (
            StatusCode::BAD_REQUEST,
            r#"{"message":"bad query X-Amz-Signature=SIGNED-HIDDEN-0123456789&X-Amz-Expires=300"}"#.to_owned(),
        ),
    ] {
        desk.validator.reply(Reply {
            status,
            headers: vec![("content-type", "application/json".to_owned())],
            body: body.into_bytes(),
        });
        let response = desk.get(&lines).await;
        assert_eq!(response.status(), status);
        let text = shown(response).await;
        assert!(
            !text.contains("SIGNED-HIDDEN") && !text.contains("X-Amz"),
            "{status}: {text}"
        );
        assert!(text.contains("(signed URL)"), "{status}: {text}");
    }
}

#[tokio::test]
async fn json_の答えは_ブラウザの_cache_に残さない() {
    let desk = Desk::start().await;
    let lines = format!("/wacz/{ID}/lines?path=a&from=0&count=1");
    // daemon が何も言わなければ、no-store。
    desk.validator.reply(Reply::json(
        StatusCode::OK,
        &serde_json::json!({ "lines": ["a"] }),
    ));
    let response = desk.get(&lines).await;
    assert_eq!(header_of(&response, "cache-control"), Some("no-store"));
    assert_eq!(json(response).await, serde_json::json!({ "lines": ["a"] }));
    // daemon が別の決めを言っていても、no-store。
    desk.validator.reply(Reply {
        status: StatusCode::OK,
        headers: vec![
            ("content-type", "application/json".to_owned()),
            ("cache-control", "public, max-age=60".to_owned()),
        ],
        body: b"{}".to_vec(),
    });
    assert_eq!(
        header_of(&desk.get(&lines).await, "cache-control"),
        Some("no-store")
    );
    // capture-ledger が断った時の答えも、no-store。
    desk.ledger.reply(Reply::json(
        StatusCode::NOT_FOUND,
        &serde_json::json!({ "error": "no such archive" }),
    ));
    assert_eq!(
        header_of(&desk.get(&lines).await, "cache-control"),
        Some("no-store")
    );
}
