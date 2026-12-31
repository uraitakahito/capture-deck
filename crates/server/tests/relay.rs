//! capture-ledger への中継（`/api/*`）と、書く道の門を、router を直に呼んで見る。capture-ledger と IdP は、偽物を
//! 127.0.0.1 の空いた port に立てる。
//!
//! 見るのは、道の振り分け（どの method・どの形を通すか）、token の扱い（付けて送る・ブラウザへ出さない・401 で 1 度だけ
//! 取り直す）、運ぶ見出しと通す見出しの絞り。
mod common;

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, Response, StatusCode};
use capture_deck::outbound::Http;
use capture_deck::relay::{Ledger, WRITE_LIMIT};
use capture_deck::{Config, app};
use common::{Asked, Fake, FakeLedger, Reply, query_of};
use http_body_util::BodyExt;
use tower::ServiceExt;

const PORT: u16 = 7090;
const HOST: &str = "127.0.0.1:7090";
const ORIGIN: &str = "http://127.0.0.1:7090";
const UUID: &str = "5b0c0003-6a1e-4000-8000-000000000003";

/// 偽の IdP と偽の capture-ledger につないだ server と、サインイン済みの cookie。
struct Desk {
    deck: Router,
    idp: Fake,
    ledger: FakeLedger,
    cookie: String,
}

impl Desk {
    async fn start() -> Self {
        let idp = Fake::start().await;
        let ledger = FakeLedger::start().await;
        let deck = app(&Config {
            port: PORT,
            auth: Some(Arc::new(idp.auth())),
            ledger: Some(Ledger {
                origin: ledger.origin.clone(),
                http: Http::new(Duration::from_secs(5)),
            }),
            validator: None,
        });
        let cookie = sign_in(&deck).await;
        Self {
            deck,
            idp,
            ledger,
            cookie,
        }
    }

    /// サインイン済みの人の要求。
    async fn ask(
        &self,
        method: Method,
        target: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> Response<Body> {
        let mut all = vec![("cookie", self.cookie.as_str())];
        all.extend_from_slice(headers);
        send(&self.deck, method, target, &all, body).await
    }

    async fn get(&self, target: &str) -> Response<Body> {
        self.ask(Method::GET, target, &[], "").await
    }

    /// この画面のページからの、JSON の POST。
    async fn post(&self, target: &str, body: &str) -> Response<Body> {
        let headers = [("origin", ORIGIN), ("content-type", "application/json")];
        self.ask(Method::POST, target, &headers, body).await
    }

    /// 偽の capture-ledger に届いた、最後の要求。
    fn last(&self) -> Asked {
        self.ledger.asked().last().expect("届いた要求").clone()
    }
}

async fn send(
    deck: &Router,
    method: Method,
    target: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> Response<Body> {
    let mut request = Request::builder()
        .method(method)
        .uri(target)
        .header("host", HOST);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let request = request
        .body(Body::from(body.to_owned()))
        .expect("要求を組める");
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
    let to_idp = send(deck, Method::GET, "/login", &navigate, "").await;
    let state = query_of(header_of(&to_idp, "location").expect("IdP へ回す"))["state"].clone();
    let back = send(
        deck,
        Method::GET,
        &format!("/callback?code=c&state={state}"),
        &navigate,
        "",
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

#[tokio::test]
async fn 読む道は_その人の_token_を付けて運び_答えをそのまま返す() {
    let desk = Desk::start().await;
    desk.ledger.reply(Reply {
        status: StatusCode::OK,
        headers: vec![
            ("content-type", "application/json; charset=utf-8".to_owned()),
            ("x-content-type-options", "nosniff".to_owned()),
            ("set-cookie", "ledger=1".to_owned()),
            ("cache-control", "max-age=60".to_owned()),
            ("x-internal", "hidden".to_owned()),
        ],
        body: br#"{"crawls":[{"id":"a"}]}"#.to_vec(),
    });
    let response = desk.get("/api/crawls?limit=50&state=running").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_of(&response, "content-type"),
        Some("application/json; charset=utf-8")
    );
    // 上流の見出しは、決まった物だけを通す。
    // 上流の Cache-Control は通さず、いつも no-store を付ける（権限で閉じた中身を、ブラウザの cache に残さない）。
    assert_eq!(header_of(&response, "cache-control"), Some("no-store"));
    for name in ["set-cookie", "x-internal"] {
        assert_eq!(header_of(&response, name), None, "{name}");
    }
    assert_eq!(bytes(response).await, br#"{"crawls":[{"id":"a"}]}"#);

    let asked = desk.last();
    assert_eq!(asked.method, "GET");
    assert_eq!(asked.target, "/api/crawls?limit=50&state=running");
    assert_eq!(asked.header("authorization"), Some("Bearer access-1"));
    // ブラウザの見出しは運ばない（cookie も）。
    for name in [
        "cookie",
        "origin",
        "accept-language",
        "idempotency-key",
        "content-type",
    ] {
        assert_eq!(asked.header(name), None, "{name}");
    }
}

#[tokio::test]
async fn 上流の状態と_型の無い答えも_そのまま返す() {
    let desk = Desk::start().await;
    desk.ledger.reply(Reply::json(
        StatusCode::NOT_FOUND,
        &serde_json::json!({ "error": "no such crawl" }),
    ));
    let response = desk.get(&format!("/api/crawls/{UUID}")).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(json(response).await["error"], "no such crawl");

    desk.ledger.reply(Reply {
        status: StatusCode::OK,
        headers: Vec::new(),
        body: b"{}".to_vec(),
    });
    let response = desk.get("/api/me").await;
    assert_eq!(
        header_of(&response, "content-type"),
        Some("application/json; charset=utf-8")
    );
}

#[tokio::test]
async fn サインインしていなければ_401_で_login_を言い_上流へは送らない() {
    let desk = Desk::start().await;
    for cookie in [
        None,
        Some("deck_session=made-up"),
        Some("workbench_session=x"),
    ] {
        let headers: Vec<(&str, &str)> = cookie
            .map(|cookie| ("cookie", cookie))
            .into_iter()
            .collect();
        let response = send(&desk.deck, Method::GET, "/api/crawls", &headers, "").await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{cookie:?}");
        let body = json(response).await;
        assert_eq!(body["error"], "not signed in");
        assert_eq!(body["login"], "/login");
    }
    assert!(desk.ledger.asked().is_empty());

    // サインインの設定の無い server は、中継しない。
    let open = app(&Config {
        port: PORT,
        auth: None,
        ledger: None,
        validator: None,
    });
    let response = send(&open, Method::GET, "/api/crawls", &[], "").await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn 上流が_401_なら_1_度だけ取り直して送り直す() {
    let desk = Desk::start().await;
    desk.ledger.reject("access-1");
    desk.idp.answer(
        StatusCode::OK,
        &serde_json::json!({ "access_token": "access-2" }),
    );
    let response = desk.get("/api/crawls").await;
    assert_eq!(response.status(), StatusCode::OK);
    let asked = desk.ledger.asked();
    let bearers: Vec<_> = asked
        .iter()
        .map(|asked| asked.header("authorization"))
        .collect();
    assert_eq!(bearers, [Some("Bearer access-1"), Some("Bearer access-2")]);
    assert_eq!(
        desk.idp.seen().last().expect("取り直し")["grant_type"],
        "refresh_token"
    );

    // 書く道も、同じ本文で送り直す。
    desk.ledger.reject("access-2");
    desk.idp.answer(
        StatusCode::OK,
        &serde_json::json!({ "access_token": "access-3" }),
    );
    let response = desk
        .post("/api/crawls", r#"{"seed":"https://example.com/"}"#)
        .await;
    assert_eq!(response.status(), StatusCode::OK);
    let asked = desk.ledger.asked();
    let (first, second) = (&asked[asked.len() - 2], &asked[asked.len() - 1]);
    assert_eq!(first.header("authorization"), Some("Bearer access-2"));
    assert_eq!(second.header("authorization"), Some("Bearer access-3"));
    assert_eq!(first.body, second.body);
    assert_eq!(second.body, r#"{"seed":"https://example.com/"}"#);

    // 取り直した token も 401 なら、その 401 を返す（もう 1 度は取り直さない）。
    desk.ledger.reject("access-4");
    desk.idp.answer(
        StatusCode::OK,
        &serde_json::json!({ "access_token": "access-4" }),
    );
    desk.ledger
        .reply(Reply::json(StatusCode::OK, &serde_json::json!({})));
    desk.ledger.reject("access-3");
    let before = desk.ledger.asked().len();
    desk.idp.answer(
        StatusCode::OK,
        &serde_json::json!({ "access_token": "access-3" }),
    );
    let response = desk.get("/api/crawls").await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(desk.ledger.asked().len(), before + 2);
}

#[tokio::test]
async fn 取り直しを_idp_が断れば_サインインの期限切れと言い_セッションを消す() {
    let desk = Desk::start().await;
    desk.ledger.reject("access-1");
    desk.idp.answer(
        StatusCode::BAD_REQUEST,
        &serde_json::json!({ "error": "invalid_grant" }),
    );
    let response = desk.get("/api/crawls").await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let body = json(response).await;
    assert_eq!(body["error"], "sign-in expired");
    assert_eq!(body["login"], "/login");
    // 次の要求は、サインインしていない。
    assert_eq!(
        json(desk.get("/api/crawls").await).await["error"],
        "not signed in"
    );
}

#[tokio::test]
async fn 取り直しで_idp_の側が誤れば_502_で_セッションは残る() {
    let desk = Desk::start().await;
    desk.ledger.reject("access-1");
    desk.idp.answer(
        StatusCode::INTERNAL_SERVER_ERROR,
        &serde_json::json!({ "error": "server_error" }),
    );
    let response = desk.get("/api/crawls").await;
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(json(response).await["error"], "idp unreachable");
    // IdP が戻れば、続けられる。
    desk.idp.answer(
        StatusCode::OK,
        &serde_json::json!({ "access_token": "access-2" }),
    );
    assert_eq!(desk.get("/api/crawls").await.status(), StatusCode::OK);
}

#[tokio::test]
async fn capture_ledger_に届かなければ_502_で_何が居ないかを言う() {
    let idp = Fake::start().await;
    // 待ち受けていない port（取って、すぐ放す）。
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("取れる");
    let closed = format!("http://{}", listener.local_addr().expect("取れた所"));
    drop(listener);
    let deck = app(&Config {
        port: PORT,
        auth: Some(Arc::new(idp.auth())),
        ledger: Some(Ledger {
            origin: closed.clone(),
            http: Http::new(Duration::from_secs(5)),
        }),
        validator: None,
    });
    let cookie = sign_in(&deck).await;
    let response = send(
        &deck,
        Method::GET,
        "/api/crawls",
        &[("cookie", &cookie)],
        "",
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    let body = json(response).await;
    assert_eq!(body["error"], "ledger unreachable");
    assert_eq!(body["params"]["url"], closed);
    assert!(!body.to_string().contains("access-1"), "{body}");
}

#[tokio::test]
async fn 書く道は_決まった形の_post_だけを運ぶ() {
    let desk = Desk::start().await;
    let body = r#"{"a":1}"#;
    for target in [
        "/api/crawls".to_owned(),
        format!("/api/crawls/{UUID}/inline/my-script/fix"),
        "/api/capture-scripts/check".to_owned(),
        "/api/schedules".to_owned(),
        format!("/api/schedules/{UUID}/pause"),
        format!("/api/crawls/{UUID}/failed"),
        format!("/api/archives/{UUID}/changes/summary"),
        "/api/robots-exemptions".to_owned(),
        "/api/robots-exemptions/12/revoke".to_owned(),
    ] {
        let response = desk.post(&target, body).await;
        assert_eq!(response.status(), StatusCode::OK, "{target}");
        let asked = desk.last();
        assert_eq!(
            (asked.method.as_str(), asked.target.as_str()),
            ("POST", target.as_str())
        );
        assert_eq!(asked.body, body);
        assert_eq!(asked.header("content-type"), Some("application/json"));
        assert_eq!(asked.header("authorization"), Some("Bearer access-1"));
    }

    // 書く道でない形の POST は、405（capture-ledger が受ける道でも、この画面は運ばない）。
    let before = desk.ledger.asked().len();
    for target in [
        format!("/api/crawls/{UUID}/pages"),
        format!("/api/crawls/{UUID}/replay-bundle"),
        format!("/api/archives/{UUID}/url"),
        "/api/crawls/".to_owned(),
        "/api/crawls?x=1".to_owned(),
        "/api/crawls/../schedules".to_owned(),
        format!("/api/schedules/{UUID}/destroy"),
        "/api/sink/x/y".to_owned(),
    ] {
        let response = desk.post(&target, body).await;
        assert_eq!(
            response.status(),
            StatusCode::METHOD_NOT_ALLOWED,
            "{target}"
        );
        assert_eq!(header_of(&response, "allow"), Some("GET"), "{target}");
    }
    assert_eq!(desk.ledger.asked().len(), before);
}

#[tokio::test]
async fn 書く道の門は_よそのページと_json_でない本文を断る() {
    let desk = Desk::start().await;
    let json_type = ("content-type", "application/json");
    for (headers, status, phrase) in [
        (
            vec![json_type],
            StatusCode::FORBIDDEN,
            "not from a deck page",
        ),
        (
            vec![("origin", "http://evil.example"), json_type],
            StatusCode::FORBIDDEN,
            "not from a deck page",
        ),
        (
            vec![("origin", "http://127.0.0.1:7080"), json_type],
            StatusCode::FORBIDDEN,
            "not from a deck page",
        ),
        (
            vec![("origin", "null"), json_type],
            StatusCode::FORBIDDEN,
            "not from a deck page",
        ),
        (
            vec![("origin", ORIGIN)],
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "json only",
        ),
        (
            vec![("origin", ORIGIN), ("content-type", "text/plain")],
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "json only",
        ),
        (
            vec![
                ("origin", ORIGIN),
                ("content-type", "application/x-www-form-urlencoded"),
            ],
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "json only",
        ),
    ] {
        let response = desk.ask(Method::POST, "/api/crawls", &headers, "{}").await;
        assert_eq!(response.status(), status, "{headers:?}");
        assert_eq!(json(response).await["error"], phrase, "{headers:?}");
    }
    assert!(desk.ledger.asked().is_empty());
}

#[tokio::test]
async fn 書く道の本文は_上限まで() {
    let desk = Desk::start().await;
    let fits = format!("\"{}\"", "a".repeat(WRITE_LIMIT - 2));
    assert_eq!(fits.len(), WRITE_LIMIT);
    assert_eq!(
        desk.post("/api/crawls", &fits).await.status(),
        StatusCode::OK
    );
    assert_eq!(desk.last().body.len(), WRITE_LIMIT);

    let before = desk.ledger.asked().len();
    let response = desk.post("/api/crawls", &format!("{fits} ")).await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let body = json(response).await;
    assert_eq!(body["error"], "body too large");
    assert_eq!(body["params"]["limit"], WRITE_LIMIT);
    assert_eq!(desk.ledger.asked().len(), before);
}

#[tokio::test]
async fn 運ぶ見出しは_始める時の鍵と_頼みの言語だけ() {
    let desk = Desk::start().await;
    let page = [("origin", ORIGIN), ("content-type", "application/json")];
    let with = |extra: &[(&'static str, &'static str)]| [&page[..], extra].concat();

    desk.ask(
        Method::POST,
        "/api/crawls",
        &with(&[("idempotency-key", "key-1"), ("accept-language", "ja")]),
        "{}",
    )
    .await;
    let asked = desk.last();
    assert_eq!(asked.header("idempotency-key"), Some("key-1"));
    assert_eq!(asked.header("accept-language"), Some("ja"));

    // 鍵は、クロールを始める道だけ。
    desk.ask(
        Method::POST,
        "/api/schedules",
        &with(&[("idempotency-key", "key-2")]),
        "{}",
    )
    .await;
    assert_eq!(desk.last().header("idempotency-key"), None);

    // 言語は、ちょうど ja か en の時だけ（ブラウザが自分で付ける形は運ばない）。
    for (sent, carried) in [("en", Some("en")), ("ja,en-US;q=0.9", None), ("fr", None)] {
        desk.ask(
            Method::GET,
            "/api/crawls",
            &[("accept-language", sent), ("idempotency-key", "key-3")],
            "",
        )
        .await;
        let asked = desk.last();
        assert_eq!(asked.header("accept-language"), carried, "{sent}");
        assert_eq!(asked.header("idempotency-key"), None);
    }

    // ほかの見出しは運ばない。
    desk.ask(
        Method::GET,
        "/api/crawls",
        &[
            ("x-forwarded-for", "203.0.113.1"),
            ("authorization", "Bearer mine"),
        ],
        "",
    )
    .await;
    let asked = desk.last();
    assert_eq!(asked.header("x-forwarded-for"), None);
    assert_eq!(asked.header("authorization"), Some("Bearer access-1"));
}

#[tokio::test]
async fn 読む道は_get_だけ_包んだ_wacz_の道だけは_head_も運ぶ() {
    let desk = Desk::start().await;
    for method in [
        Method::PUT,
        Method::DELETE,
        Method::PATCH,
        Method::POST,
        Method::HEAD,
        Method::OPTIONS,
    ] {
        let response = desk
            .ask(
                method.clone(),
                &format!("/api/crawls/{UUID}"),
                &[("origin", ORIGIN), ("content-type", "application/json")],
                "",
            )
            .await;
        assert_eq!(
            response.status(),
            StatusCode::METHOD_NOT_ALLOWED,
            "{method}"
        );
        assert_eq!(header_of(&response, "allow"), Some("GET"), "{method}");
    }
    assert!(desk.ledger.asked().is_empty());

    let pack = format!("/api/crawls/{UUID}/replay-bundle/wacz?rev=3");
    desk.ledger.reply(Reply {
        status: StatusCode::OK,
        headers: vec![
            ("content-type", "application/wacz".to_owned()),
            ("content-length", "4".to_owned()),
            (
                "content-disposition",
                "attachment; filename=\"crawl.multi.wacz\"".to_owned(),
            ),
        ],
        body: b"PK\x03\x04".to_vec(),
    });
    let response = desk.ask(Method::HEAD, &pack, &[], "").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_of(&response, "content-disposition"),
        Some("attachment; filename=\"crawl.multi.wacz\"")
    );
    assert!(bytes(response).await.is_empty());
    assert_eq!(desk.last().method, "HEAD");
    assert_eq!(desk.last().target, pack);
}

#[tokio::test]
async fn byte_の道は_上流の印ごと_byte_のまま返す() {
    let desk = Desk::start().await;
    // UTF-8 として読めない byte を含む絵。
    let image = vec![0x52, 0x49, 0x46, 0x46, 0xff, 0xfe, 0x00, 0x80, 0xc3, 0x28];
    desk.ledger.reply(Reply {
        status: StatusCode::OK,
        headers: vec![
            ("content-type", "image/webp".to_owned()),
            ("content-length", image.len().to_string()),
            ("x-content-type-options", "nosniff".to_owned()),
            ("content-security-policy", "sandbox".to_owned()),
            ("cache-control", "private, max-age=3600".to_owned()),
            ("x-internal", "hidden".to_owned()),
        ],
        body: image.clone(),
    });
    // 節目の絵と、再生の確かめで比べた絵。
    for shot in [
        format!("/api/archives/{UUID}/screenshots/after-load"),
        format!("/api/archives/{UUID}/fidelity/{UUID}/images/replay"),
    ] {
        let response = desk
            .ask(Method::GET, &shot, &[("accept-encoding", "gzip")], "")
            .await;
        assert_eq!(response.status(), StatusCode::OK, "{shot}");
        assert_eq!(header_of(&response, "content-type"), Some("image/webp"));
        assert_eq!(
            header_of(&response, "x-content-type-options"),
            Some("nosniff")
        );
        assert_eq!(
            header_of(&response, "content-security-policy"),
            Some("sandbox")
        );
        assert_eq!(
            header_of(&response, "cache-control"),
            Some("private, max-age=3600")
        );
        assert_eq!(header_of(&response, "content-length"), Some("10"));
        assert_eq!(header_of(&response, "content-encoding"), None);
        assert_eq!(header_of(&response, "x-internal"), None);
        assert_eq!(bytes(response).await, image);
        assert_eq!(desk.last().target, shot);
    }

    // 字の道でも、byte は置き換えない（読み直さない）。印は通さない。
    let response = desk
        .get(&format!("/api/crawls/{UUID}/robots-txt/{}", "a".repeat(64)))
        .await;
    assert_eq!(header_of(&response, "content-security-policy"), None);
    assert_eq!(header_of(&response, "cache-control"), Some("no-store"));
    assert_eq!(bytes(response).await, image);
}

#[tokio::test]
async fn 中継の答えは縮めない_画面が読む物は縮める() {
    let desk = Desk::start().await;
    desk.ledger.reply(Reply::json(
        StatusCode::OK,
        &serde_json::json!({ "text": "a".repeat(4096) }),
    ));
    let response = desk
        .ask(
            Method::GET,
            "/api/crawls",
            &[("accept-encoding", "gzip")],
            "",
        )
        .await;
    assert_eq!(header_of(&response, "content-encoding"), None);
    let response = desk
        .ask(
            Method::GET,
            "/static/boot.js",
            &[("accept-encoding", "gzip")],
            "",
        )
        .await;
    assert_eq!(header_of(&response, "content-encoding"), Some("gzip"));
}

#[tokio::test]
async fn 別の道へ化ける形の行き先は_上流へ送らない() {
    let desk = Desk::start().await;
    for target in [
        "/api/crawls/..",
        "/api/crawls/../../healthz",
        "/api/%2e%2e/healthz",
        "/api/crawls%2f..%2fsink",
        "/api/crawls//pages",
        "/api/crawls/",
        "/api/crawls;x=1",
    ] {
        let response = desk.get(target).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{target}");
        assert_eq!(json(response).await["error"], "bad path", "{target}");
    }
    assert!(desk.ledger.asked().is_empty());
}

#[tokio::test]
async fn 中継も_よその_host_宛てなら断り_token_は_どの答えにも出ない() {
    let desk = Desk::start().await;
    let request = Request::builder()
        .uri("/api/crawls")
        .header("host", "evil.example:7090")
        .header("cookie", &desk.cookie)
        .body(Body::empty())
        .expect("要求を組める");
    let response = desk.deck.clone().oneshot(request).await.expect("router");
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(desk.ledger.asked().is_empty());

    // 通る答え・断る答え・上流の誤りの答えのどれにも、access token と refresh token の字は出ない。
    desk.ledger.reply(Reply::json(
        StatusCode::INTERNAL_SERVER_ERROR,
        &serde_json::json!({ "error": "boom" }),
    ));
    for response in [
        desk.get("/api/crawls").await,
        desk.get("/api/crawls/..").await,
        desk.post("/api/nope", "{}").await,
        send(
            &desk.deck,
            Method::GET,
            "/healthz",
            &[("cookie", &desk.cookie)],
            "",
        )
        .await,
    ] {
        let headers = format!("{:?}", response.headers());
        let body = String::from_utf8_lossy(&bytes(response).await).into_owned();
        for shown in [headers, body] {
            assert!(
                !shown.contains("access-1") && !shown.contains("refresh-1"),
                "{shown}"
            );
        }
    }
}

#[tokio::test]
async fn healthz_は_書く道の本文の上限を言う() {
    let desk = Desk::start().await;
    let response = send(&desk.deck, Method::GET, "/healthz", &[], "").await;
    assert_eq!(json(response).await["writeLimit"], WRITE_LIMIT);
}

#[tokio::test]
async fn 断る時の_allow_は_その行き先が受ける_method_を言う() {
    let desk = Desk::start().await;
    let page = [("origin", ORIGIN), ("content-type", "application/json")];
    for (method, target, allow) in [
        (Method::PUT, "/api/crawls".to_owned(), "GET, POST"),
        (
            Method::DELETE,
            format!("/api/schedules/{UUID}/pause"),
            "GET, POST",
        ),
        (
            Method::POST,
            format!("/api/crawls/{UUID}/replay-bundle/wacz"),
            "GET, HEAD",
        ),
        (Method::PATCH, format!("/api/crawls/{UUID}"), "GET"),
    ] {
        let response = desk.ask(method.clone(), &target, &page, "").await;
        assert_eq!(
            response.status(),
            StatusCode::METHOD_NOT_ALLOWED,
            "{method} {target}"
        );
        assert_eq!(
            header_of(&response, "allow"),
            Some(allow),
            "{method} {target}"
        );
    }
    assert!(desk.ledger.asked().is_empty());
}

#[tokio::test]
async fn サインインの設定だけが無い_server_は_中継しない() {
    // 実際の起動で起こりうる形: 中継の先は既定で在るが、サインインの設定が無い。
    let ledger = FakeLedger::start().await;
    let deck = app(&Config {
        port: PORT,
        auth: None,
        ledger: Some(Ledger {
            origin: ledger.origin.clone(),
            http: Http::new(Duration::from_secs(5)),
        }),
        validator: None,
    });
    let page = [
        ("origin", ORIGIN),
        ("content-type", "application/json"),
        ("cookie", "deck_session=made-up"),
    ];
    for (method, target) in [(Method::GET, "/api/crawls"), (Method::POST, "/api/crawls")] {
        let response = send(&deck, method.clone(), target, &page, "{}").await;
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "{method} {target}"
        );
        assert_eq!(json(response).await["error"], "not signed in");
    }
    assert!(ledger.asked().is_empty());
}

#[tokio::test]
async fn byte_の道の_決めた形でない行き先は_字の道として流さずに断る() {
    let desk = Desk::start().await;
    for target in [
        format!("/api/archives/{UUID}/screenshots/after-load?v=1"),
        format!("/api/archives/{UUID}/fidelity/{UUID}/images/diff?v=1"),
        format!("/api/archives/{UUID}/fidelity/{UUID}/images/heatmap"),
        format!(
            "/api/archives/{}/fidelity/{UUID}/images/diff",
            UUID.to_uppercase()
        ),
        format!("/api/crawls/{UUID}/replay-bundle/wacz?rev=1&x=2"),
        format!("/api/crawls/{UUID}/replay-bundle/wacz?x=1"),
    ] {
        let response = desk.get(&target).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{target}");
        assert_eq!(json(response).await["error"], "bad path", "{target}");
    }
    assert!(desk.ledger.asked().is_empty());
}
