//! サインインの道（`/login`・`/callback`・`/logout`）と、画面をサインインした人にだけ配る事を、router を直に呼んで見る。
//! IdP は、偽物を 127.0.0.1 の空いた port に立てる。
mod common;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, Response, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use capture_deck::auth::flow::MAX_PENDING;
use capture_deck::{Config, app};
use common::{Fake, query_of};
use http_body_util::BodyExt;
use tower::ServiceExt;

/// 試験の port（偽の IdP に登録した戻り先 `common::REDIRECT` と同じ）。
const PORT: u16 = 7090;
const HOST: &str = "127.0.0.1:7090";
/// ブラウザが、ページを開く時に付ける見出し。
const NAVIGATE: [(&str, &str); 2] = [
    ("sec-fetch-dest", "document"),
    ("sec-fetch-mode", "navigate"),
];
/// よそのページの `<img>` が付ける見出し。
const IMAGE: [(&str, &str); 3] = [
    ("sec-fetch-dest", "image"),
    ("sec-fetch-mode", "no-cors"),
    ("sec-fetch-site", "cross-site"),
];
/// よそのページの `new WebSocket(…)` が、Chrome で付ける見出し（`Sec-Fetch-*` は付かない。手元の Chrome で見た形）。
const WEBSOCKET: [(&str, &str); 3] = [
    ("upgrade", "websocket"),
    ("origin", "http://evil.example"),
    ("sec-websocket-version", "13"),
];

/// サインインの設定の在る server（偽の IdP とつないだ物）。
fn deck(fake: &Fake) -> Router {
    app(&Config {
        port: PORT,
        auth: Some(Arc::new(fake.auth())),
        ledger: None,
        validator: None,
    })
}

/// サインインの設定の無い server。
fn open_deck() -> Router {
    app(&Config {
        port: PORT,
        auth: None,
        ledger: None,
        validator: None,
    })
}

async fn send(
    deck: &Router,
    method: Method,
    path: &str,
    headers: &[(&str, &str)],
) -> Response<Body> {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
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

/// ブラウザがページを開く形の GET。
async fn open(deck: &Router, path: &str, cookie: Option<&str>) -> Response<Body> {
    let mut headers = NAVIGATE.to_vec();
    if let Some(cookie) = cookie {
        headers.push(("cookie", cookie));
    }
    send(deck, Method::GET, path, &headers).await
}

async fn text(response: Response<Body>) -> String {
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("本文を読める")
        .to_bytes();
    String::from_utf8(bytes.to_vec()).expect("本文は UTF-8")
}

fn header_of<'a>(response: &'a Response<Body>, name: &str) -> Option<&'a str> {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
}

fn location(response: &Response<Body>) -> &str {
    header_of(response, "location").expect("Location が在る")
}

/// `/login` を開いて、IdP へ回す URL から state を取り出す。
async fn begin(deck: &Router, path: &str) -> String {
    let response = open(deck, path, None).await;
    assert_eq!(response.status(), StatusCode::FOUND);
    query_of(location(&response))["state"].clone()
}

/// サインインを終えて、セッションの cookie（`deck_session=<id>`）を返す。
async fn sign_in(deck: &Router) -> String {
    let state = begin(deck, "/login").await;
    let response = open(
        deck,
        &format!("/callback?code=the-code&state={state}"),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::FOUND);
    let cookie = header_of(&response, "set-cookie").expect("Set-Cookie が在る");
    cookie.split(';').next().expect("cookie の頭").to_owned()
}

/// 名と組織を持つ、access token の形の字（署名は作り物）。
fn jwt(claims: &serde_json::Value) -> String {
    format!("h.{}.s", URL_SAFE_NO_PAD.encode(claims.to_string()))
}

async fn healthz(deck: &Router, cookie: Option<&str>) -> serde_json::Value {
    let headers: Vec<(&str, &str)> = cookie
        .map(|cookie| ("cookie", cookie))
        .into_iter()
        .collect();
    let response = send(deck, Method::GET, "/healthz", &headers).await;
    assert_eq!(response.status(), StatusCode::OK);
    serde_json::from_str(&text(response).await).expect("JSON")
}

#[tokio::test]
async fn サインインの設定が無ければ_画面は誰にでも配り_login_は設定が無いと言う() {
    let deck = open_deck();
    for path in ["/", "/crawls"] {
        assert_eq!(
            open(&deck, path, None).await.status(),
            StatusCode::OK,
            "{path}"
        );
    }
    let body = healthz(&deck, None).await;
    assert_eq!(body["signIn"], "off");
    assert_eq!(body["signedIn"], serde_json::Value::Null);

    for path in ["/login", "/callback?code=c&state=s"] {
        let response = open(&deck, path, None).await;
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE, "{path}");
        assert!(text(response).await.contains("DECK_OIDC_ISSUER"));
    }
    // サインアウトは、cookie を消して入口へ回すだけ。
    let response = open(&deck, "/logout", Some("deck_session=old")).await;
    assert_eq!(response.status(), StatusCode::FOUND);
    assert_eq!(location(&response), "/");
    assert!(
        header_of(&response, "set-cookie")
            .expect("Set-Cookie")
            .ends_with("Max-Age=0")
    );
}

#[tokio::test]
async fn サインインしていなければ_画面は_login_へ回し_戻り先を載せる() {
    let fake = Fake::start().await;
    let deck = deck(&fake);
    for (path, want) in [
        ("/", "/login?back=%2F"),
        ("/crawls", "/login?back=%2Fcrawls"),
        ("/crawls?view=table", "/login?back=%2Fcrawls%3Fview%3Dtable"),
        ("/start", "/login?back=%2Fstart"),
        (
            "/archives/5b0c0003-6a1e-4000-8000-000000000003",
            "/login?back=%2Farchives%2F5b0c0003-6a1e-4000-8000-000000000003",
        ),
        (
            "/check/5b0c0003-6a1e-4000-8000-000000000003/browserhive",
            "/login?back=%2Fcheck%2F5b0c0003-6a1e-4000-8000-000000000003%2Fbrowserhive",
        ),
        // 検索の語（符号にした字と `+`）も、そのまま戻り先に載る。
        (
            "/search?q=%E5%A4%A9%E6%B0%97+a",
            "/login?back=%2Fsearch%3Fq%3D%25E5%25A4%25A9%25E6%25B0%2597%2Ba",
        ),
        ("/exemptions/42", "/login?back=%2Fexemptions%2F42"),
        (
            "/links/5b0c0003-6a1e-4000-8000-000000000003/42",
            "/login?back=%2Flinks%2F5b0c0003-6a1e-4000-8000-000000000003%2F42",
        ),
    ] {
        let response = open(&deck, path, None).await;
        assert_eq!(response.status(), StatusCode::FOUND, "{path}");
        assert_eq!(location(&response), want, "{path}");
        assert_eq!(header_of(&response, "cache-control"), Some("no-store"));
    }
    // 知らないセッションの cookie も、サインインしていないのと同じ。
    let response = open(&deck, "/crawls", Some("deck_session=made-up")).await;
    assert_eq!(response.status(), StatusCode::FOUND);
    // 画面が読む物と、画面でない path は、今までどおり。
    assert_eq!(
        open(&deck, "/static/boot.js", None).await.status(),
        StatusCode::OK
    );
    assert_eq!(
        open(&deck, "/no/such", None).await.status(),
        StatusCode::NOT_FOUND
    );
    let body = healthz(&deck, None).await;
    assert_eq!(body["signIn"], "on");
    assert_eq!(body["signedIn"], serde_json::Value::Null);
    // ここまで、IdP には何も訊いていない。
    assert_eq!(fake.reads(), 0);
}

#[tokio::test]
async fn サインインして_戻り先へ戻り_画面と名乗りが出る() {
    let fake = Fake::start().await;
    let access = jwt(&serde_json::json!({ "username": "alice", "cognito:groups": ["acme"] }));
    fake.answer(
        StatusCode::OK,
        &serde_json::json!({ "access_token": access, "refresh_token": "refresh-HIDDEN" }),
    );
    let deck = deck(&fake);

    // 画面 → /login（戻り先つき）→ IdP の画面。
    let gate = open(&deck, "/crawls?view=table", None).await;
    let to_idp = open(&deck, location(&gate), None).await;
    assert_eq!(to_idp.status(), StatusCode::FOUND);
    let authorize = location(&to_idp).to_owned();
    assert!(
        authorize.starts_with(&format!("{}/cognito-idp/oauth2/authorize?", fake.base)),
        "{authorize}"
    );
    // 戻り先は、IdP へ送らない。
    assert!(!authorize.contains("crawls"), "{authorize}");
    let state = query_of(&authorize)["state"].clone();

    // IdP → /callback → 戻り先。
    let back = open(
        &deck,
        &format!("/callback?code=the-code&state={state}"),
        None,
    )
    .await;
    assert_eq!(back.status(), StatusCode::FOUND);
    assert_eq!(location(&back), "/crawls?view=table");
    assert_eq!(header_of(&back, "cache-control"), Some("no-store"));
    let set = header_of(&back, "set-cookie")
        .expect("Set-Cookie")
        .to_owned();
    let (cookie, marks) = set.split_once(';').expect("印が続く");
    assert!(
        cookie.starts_with("deck_session=") && cookie.len() > "deck_session=".len() + 20,
        "{cookie}"
    );
    assert_eq!(marks, " Path=/; HttpOnly; SameSite=Lax");
    assert_eq!(fake.seen()[0]["code"], "the-code");

    // cookie を付ければ、画面が出て、名乗りが読める。
    let page = open(&deck, "/crawls?view=table", Some(cookie)).await;
    assert_eq!(page.status(), StatusCode::OK);
    assert!(
        header_of(&page, "content-type")
            .expect("型")
            .starts_with("text/html")
    );
    let body = healthz(&deck, Some(cookie)).await;
    assert_eq!(
        body["signedIn"],
        serde_json::json!({ "user": "alice", "groups": ["acme"] })
    );

    // token の字は、どの答えにも出ない（cookie に書くのは、セッションの id だけ）。
    for shown in [set.as_str(), &body.to_string(), &text(page).await] {
        assert!(
            !shown.contains(&access) && !shown.contains("refresh-HIDDEN"),
            "{shown}"
        );
    }
}

#[tokio::test]
async fn 戻り先が画面の_path_でなければ_入口へ戻す() {
    let fake = Fake::start().await;
    let deck = deck(&fake);
    for back in [
        "%2F%2Fevil.example%2F",
        "https%3A%2F%2Fevil.example%2F",
        "%2Flogout",
        "%2Fcrawls%0D%0Ax",
        "%2Fcrawls%5Cx",
    ] {
        let state = begin(&deck, &format!("/login?back={back}")).await;
        let response = open(&deck, &format!("/callback?code=c&state={state}"), None).await;
        assert_eq!(location(&response), "/", "{back}");
    }
}

#[tokio::test]
async fn 知らない_state_の戻りは断り_cookie_を書かない() {
    let fake = Fake::start().await;
    let deck = deck(&fake);
    let state = begin(&deck, "/login").await;
    for path in [
        "/callback?code=c&state=made-up",
        "/callback?code=c",
        "/callback",
    ] {
        let response = open(&deck, path, None).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{path}");
        assert!(header_of(&response, "set-cookie").is_none());
        assert!(text(response).await.contains("unknown state"));
    }
    assert!(fake.seen().is_empty());
    // code の無い戻りは、その state を使い切る。
    let response = open(&deck, &format!("/callback?state={state}"), None).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let response = open(&deck, &format!("/callback?code=c&state={state}"), None).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(fake.seen().is_empty());
}

#[tokio::test]
async fn idp_が断れば_400_idp_に届かなければ_502() {
    let fake = Fake::start().await;
    let deck = deck(&fake);
    fake.answer(
        StatusCode::BAD_REQUEST,
        &serde_json::json!({ "error": "invalid_grant", "error_description": "desc-HIDDEN" }),
    );
    let state = begin(&deck, "/login").await;
    let response = open(
        &deck,
        &format!("/callback?code=code-HIDDEN&state={state}"),
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(header_of(&response, "set-cookie").is_none());
    let shown = text(response).await;
    assert!(
        shown.contains("invalid_grant") && !shown.contains("HIDDEN"),
        "{shown}"
    );

    fake.answer(
        StatusCode::SERVICE_UNAVAILABLE,
        &serde_json::json!({ "error": "server_error" }),
    );
    let state = begin(&deck, "/login").await;
    let response = open(&deck, &format!("/callback?code=c&state={state}"), None).await;
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    assert!(header_of(&response, "set-cookie").is_none());

    // discovery を読めない時の /login。
    let fake = Fake::start().await;
    fake.script(|script| script.discovery_status = Some(StatusCode::INTERNAL_SERVER_ERROR));
    let response = open(&self::deck(&fake), "/login", None).await;
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
}

#[tokio::test]
async fn サインアウトで_セッションと_cookie_を消し_idp_の_logout_へ回す() {
    let fake = Fake::start().await;
    let deck = deck(&fake);
    let cookie = sign_in(&deck).await;
    assert_eq!(
        open(&deck, "/crawls", Some(&cookie)).await.status(),
        StatusCode::OK
    );

    let response = open(&deck, "/logout", Some(&cookie)).await;
    assert_eq!(response.status(), StatusCode::FOUND);
    assert_eq!(
        location(&response),
        format!(
            "{}/cognito-idp/logout?client_id=web-client&logout_uri=http%3A%2F%2F127.0.0.1%3A7090%2Flogin",
            fake.base
        )
    );
    assert_eq!(
        header_of(&response, "set-cookie"),
        Some("deck_session=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0")
    );
    // 前の cookie を持ち続けても、もう通らない。
    assert_eq!(
        open(&deck, "/crawls", Some(&cookie)).await.status(),
        StatusCode::FOUND
    );
    assert_eq!(
        healthz(&deck, Some(&cookie)).await["signedIn"],
        serde_json::Value::Null
    );

    // セッションが無くても、IdP の logout へ回す（起こし直した後の、古い cookie のブラウザ）。
    let response = open(&deck, "/logout", None).await;
    assert!(location(&response).contains("/cognito-idp/logout?"));
}

#[tokio::test]
async fn idp_の_logout_へ回せなければ_入口へ回す() {
    let fake = Fake::start().await;
    fake.script(|script| script.authorize = Some(format!("{}/authorize", fake.base)));
    let deck = deck(&fake);
    let cookie = sign_in(&deck).await;
    let response = open(&deck, "/logout", Some(&cookie)).await;
    assert_eq!(response.status(), StatusCode::FOUND);
    assert_eq!(location(&response), "/");
    assert!(
        header_of(&response, "set-cookie")
            .expect("Set-Cookie")
            .ends_with("Max-Age=0")
    );
    assert_eq!(
        open(&deck, "/crawls", Some(&cookie)).await.status(),
        StatusCode::FOUND
    );
}

#[tokio::test]
async fn 新しくサインインすると_このブラウザの前のセッションは消える() {
    let fake = Fake::start().await;
    let deck = deck(&fake);
    let first = sign_in(&deck).await;
    let state = begin(&deck, "/login").await;
    let response = open(
        &deck,
        &format!("/callback?code=c&state={state}"),
        Some(&first),
    )
    .await;
    let second = header_of(&response, "set-cookie").expect("Set-Cookie");
    let second = second.split(';').next().expect("cookie の頭").to_owned();
    assert_ne!(first, second);
    assert_eq!(
        open(&deck, "/crawls", Some(&second)).await.status(),
        StatusCode::OK
    );
    assert_eq!(
        open(&deck, "/crawls", Some(&first)).await.status(),
        StatusCode::FOUND
    );
}

#[tokio::test]
async fn サインインの道は_ページを開く要求だけを受ける() {
    let fake = Fake::start().await;
    let deck = deck(&fake);
    let cookie = sign_in(&deck).await;
    let state = begin(&deck, "/login").await;
    let callback = format!("/callback?code=c&state={state}");
    let reads = fake.reads();
    let seen = fake.seen().len();

    let hidden: [&[(&str, &str)]; 9] = [
        &IMAGE,
        &WEBSOCKET,
        // 見出しを付けない道具・`Sec-Fetch-*` を付けない古いブラウザ。
        &[],
        // Firefox・Safari の WebSocket。
        &[
            ("sec-fetch-dest", "empty"),
            ("sec-fetch-mode", "websocket"),
            ("upgrade", "websocket"),
        ],
        &[("sec-fetch-dest", "script"), ("sec-fetch-mode", "no-cors")],
        &[("sec-fetch-dest", "empty"), ("sec-fetch-mode", "cors")],
        &[("sec-fetch-dest", "iframe"), ("sec-fetch-mode", "navigate")],
        &[
            ("sec-fetch-dest", "document"),
            ("sec-fetch-mode", "navigate"),
            ("sec-purpose", "prefetch"),
        ],
        &[
            ("sec-fetch-dest", "document"),
            ("sec-fetch-mode", "navigate"),
            ("sec-purpose", "prefetch;prerender"),
        ],
    ];
    for marks in hidden {
        for path in ["/login", callback.as_str(), "/logout"] {
            let mut headers = marks.to_vec();
            headers.push(("cookie", &cookie));
            let response = send(&deck, Method::GET, path, &headers).await;
            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{path} {marks:?}");
            assert!(
                header_of(&response, "set-cookie").is_none(),
                "{path} {marks:?}"
            );
            assert!(
                header_of(&response, "location").is_none(),
                "{path} {marks:?}"
            );
        }
    }
    // 断った要求は、IdP に何も送らず、セッションも state も動かしていない。
    assert_eq!(fake.reads(), reads);
    assert_eq!(fake.seen().len(), seen);
    assert_eq!(
        open(&deck, "/crawls", Some(&cookie)).await.status(),
        StatusCode::OK
    );
    let response = open(&deck, &callback, None).await;
    assert_eq!(response.status(), StatusCode::FOUND);
}

#[tokio::test]
async fn よそのページが_login_を並べて叩かせても_名乗っている最中の人を追い出せない() {
    let fake = Fake::start().await;
    let deck = deck(&fake);
    // 人が、サインインを始めた（IdP の画面で名乗っている最中）。
    let state = begin(&deck, "/login?back=%2Fcrawls").await;

    // よそのページが、絵の形・WebSocket の形・見出しの無い形で、/login を、サインインの途中の上限より多く叩かせる。
    let shapes: [&[(&str, &str)]; 3] = [&IMAGE, &WEBSOCKET, &[]];
    for marks in shapes {
        for _ in 0..MAX_PENDING + 50 {
            let response = send(&deck, Method::GET, "/login", marks).await;
            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{marks:?}");
        }
    }
    // 断った要求は、IdP に何も訊いていない（サインインの途中を作っていない）。
    assert_eq!(fake.reads(), 1);

    // 人が IdP から戻る。途中は残っていて、サインインできる。
    let response = open(&deck, &format!("/callback?code=c&state={state}"), None).await;
    assert_eq!(response.status(), StatusCode::FOUND);
    assert_eq!(location(&response), "/crawls");
    assert!(header_of(&response, "set-cookie").is_some());
}

#[tokio::test]
async fn サインインの道は_head_を受けない() {
    let fake = Fake::start().await;
    let deck = deck(&fake);
    let cookie = sign_in(&deck).await;
    let state = begin(&deck, "/login").await;
    let callback = format!("/callback?code=c&state={state}");
    let seen = fake.seen().len();
    for path in ["/login", callback.as_str(), "/logout"] {
        for method in [Method::HEAD, Method::POST] {
            let response = send(&deck, method.clone(), path, &[("cookie", &cookie)]).await;
            assert_eq!(
                response.status(),
                StatusCode::METHOD_NOT_ALLOWED,
                "{method} {path}"
            );
            assert_eq!(
                header_of(&response, "allow"),
                Some("GET"),
                "{method} {path}"
            );
        }
    }
    // HEAD は、state を使い切らず、サインアウトもさせていない。
    assert_eq!(fake.seen().len(), seen);
    assert_eq!(
        open(&deck, "/crawls", Some(&cookie)).await.status(),
        StatusCode::OK
    );
    assert_eq!(
        open(&deck, &callback, None).await.status(),
        StatusCode::FOUND
    );
    // ほかの道の HEAD は、今までどおり。
    let response = send(&deck, Method::HEAD, "/healthz", &[]).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header_of(&response, "allow"), None);
}

#[tokio::test]
async fn サインインの道も_よその_host_宛てなら断る() {
    let fake = Fake::start().await;
    let deck = deck(&fake);
    for path in ["/login", "/callback?code=c&state=s", "/logout"] {
        let request = Request::builder()
            .uri(path)
            .header("host", "evil.example:7090")
            .body(Body::empty())
            .expect("要求を組める");
        let response = deck.clone().oneshot(request).await.expect("router");
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{path}");
    }
    assert_eq!(fake.reads(), 0);
}
