//! サインインのまとめ役（`capture_deck::auth::Auth`）を、偽の IdP と本物の HTTP で話させて見る。
//!
//! 偽の IdP は、127.0.0.1 の空いた port に立てる（discovery と token の行き先に答え、token の行き先への頼みを控える）。
//! 見るのは、よそのページが作った戻りを断るか（state）、code を替える時に PKCE の verifier を正しく渡すか、取り直しを
//! 断られたらセッションを消すか、token の字が誤りの文に出ないか。本物の IdP（dev の Floci）での往復は、dev の一式の上で見る。
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{Request, StatusCode};
use axum::routing::{get, post};
use capture_deck::auth::flow::{Pkce, Secret};
use capture_deck::auth::idp::{Idp, IdpError, PATIENCE};
use capture_deck::auth::{Auth, Renewal, SignInError};
use capture_deck::outbound::{Failure, Http};
use http_body_util::Full;
use percent_encoding::percent_decode_str;
use tokio::sync::Notify;

const CLIENT: &str = "web-client";
const REDIRECT: &str = "http://127.0.0.1:7090/callback";

/// 偽の IdP の、次の答え。
#[derive(Default)]
struct Script {
    /// token の行き先の答え（無ければ、`access-1` と `refresh-1` を出す）。
    token: Option<(StatusCode, String)>,
    /// discovery の答えの状態（無ければ 200）。
    discovery_status: Option<StatusCode>,
    /// discovery の名乗る発行元（無ければ、偽の IdP の物）。
    issuer: Option<String>,
    /// discovery の言う authorize の行き先（無ければ、偽の IdP の物）。
    authorize: Option<String>,
    /// discovery の言う token の行き先（無ければ、偽の IdP の物）。
    token_endpoint: Option<String>,
    /// 在れば、token の行き先は、合図が来るまで答えない。
    hold: Option<Arc<Notify>>,
}

#[derive(Default)]
struct Shared {
    base: Mutex<String>,
    script: Mutex<Script>,
    /// token の行き先に届いた頼み（form の中身）。
    seen: Mutex<Vec<HashMap<String, String>>>,
    /// discovery を読まれた数。
    reads: AtomicUsize,
}

/// 偽の IdP。
struct Fake {
    base: String,
    issuer: String,
    shared: Arc<Shared>,
}

impl Fake {
    async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("空いた port を取れる");
        let base = format!("http://{}", listener.local_addr().expect("取れた所"));
        let shared = Arc::new(Shared::default());
        *shared.base.lock().unwrap() = base.clone();
        let routes = Router::new()
            .route("/pool/.well-known/openid-configuration", get(discovery))
            .route("/cognito-idp/oauth2/token", post(token))
            .with_state(shared.clone());
        tokio::spawn(async move {
            axum::serve(listener, routes)
                .await
                .expect("偽の IdP が動く");
        });
        Self {
            issuer: format!("{base}/pool"),
            base,
            shared,
        }
    }

    fn script(&self, change: impl FnOnce(&mut Script)) {
        change(&mut self.shared.script.lock().unwrap());
    }

    fn answer(&self, status: StatusCode, body: &serde_json::Value) {
        self.script(|script| script.token = Some((status, body.to_string())));
    }

    fn seen(&self) -> Vec<HashMap<String, String>> {
        self.shared.seen.lock().unwrap().clone()
    }

    fn reads(&self) -> usize {
        self.shared.reads.load(Ordering::SeqCst)
    }

    fn auth(&self) -> Auth {
        self.auth_with(PATIENCE)
    }

    fn auth_with(&self, patience: Duration) -> Auth {
        Auth::new(
            Idp::new(&self.issuer, CLIENT, REDIRECT, Http::new(patience))
                .expect("loopback の発行元"),
        )
    }

    /// token の行き先に、`count` 個めの頼みが届くまで待つ。
    async fn seen_at_least(&self, count: usize) {
        for _ in 0..400 {
            if self.seen().len() >= count {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("token の行き先に、頼みが {count} 個届かない");
    }
}

async fn discovery(State(shared): State<Arc<Shared>>) -> (StatusCode, String) {
    shared.reads.fetch_add(1, Ordering::SeqCst);
    let base = shared.base.lock().unwrap().clone();
    let script = shared.script.lock().unwrap();
    let body = serde_json::json!({
        "issuer": script.issuer.clone().unwrap_or_else(|| format!("{base}/pool")),
        "authorization_endpoint": script
            .authorize
            .clone()
            .unwrap_or_else(|| format!("{base}/cognito-idp/oauth2/authorize")),
        "token_endpoint": script
            .token_endpoint
            .clone()
            .unwrap_or_else(|| format!("{base}/cognito-idp/oauth2/token")),
    });
    (
        script.discovery_status.unwrap_or(StatusCode::OK),
        body.to_string(),
    )
}

async fn token(State(shared): State<Arc<Shared>>, body: String) -> (StatusCode, String) {
    shared.seen.lock().unwrap().push(pairs(&body));
    let hold = shared.script.lock().unwrap().hold.clone();
    if let Some(hold) = hold {
        hold.notified().await;
    }
    shared
        .script
        .lock()
        .unwrap()
        .token
        .clone()
        .unwrap_or_else(|| {
            let body =
                serde_json::json!({ "access_token": "access-1", "refresh_token": "refresh-1" });
            (StatusCode::OK, body.to_string())
        })
}

/// `a=1&b=2` を、符号を解いて引ける形にする。
fn pairs(query: &str) -> HashMap<String, String> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(name, value)| {
            let value = percent_decode_str(value).decode_utf8().expect("UTF-8");
            (name.to_owned(), value.into_owned())
        })
        .collect()
}

/// URL の `?` より後を、引ける形にする。
fn query_of(url: &str) -> HashMap<String, String> {
    pairs(url.split_once('?').expect("query が在る").1)
}

/// サインインを始めて、state を取り出す。
async fn begin(auth: &Auth, back: Option<&str>) -> (String, HashMap<String, String>) {
    let url = auth
        .begin_login(back)
        .await
        .expect("サインインを始められる");
    let query = query_of(&url);
    (url, query)
}

/// サインインを終えて、セッションの id を返す。
async fn sign_in(auth: &Auth) -> String {
    let (_, query) = begin(auth, None).await;
    let done = auth
        .finish_login(Some("the-code"), query.get("state").map(String::as_str))
        .await
        .expect("サインインできる");
    done.session.expose().to_owned()
}

/// 今の access token が通らなかった、として取り直す。
async fn refresh(auth: &Auth, session: &str) -> Renewal {
    let stale = auth.tokens(session).map(|tokens| tokens.access);
    auth.refresh(session, &stale.unwrap_or_else(|| Secret::new("none")))
        .await
}

fn access(auth: &Auth, session: &str) -> Option<String> {
    auth.tokens(session)
        .map(|tokens| tokens.access.expose().to_owned())
}

#[tokio::test]
async fn サインインの画面の_url_に_client_戻り先_state_s256_の_challenge_を載せる() {
    let fake = Fake::start().await;
    let (url, query) = begin(&fake.auth(), None).await;
    assert_eq!(
        url.split_once('?').unwrap().0,
        format!("{}/cognito-idp/oauth2/authorize", fake.base)
    );
    assert_eq!(query["response_type"], "code");
    assert_eq!(query["client_id"], CLIENT);
    assert_eq!(query["redirect_uri"], REDIRECT);
    assert_eq!(query["scope"], "openid");
    assert_eq!(query["code_challenge_method"], "S256");
    assert!(!query["state"].is_empty());
    assert!(!query["code_challenge"].is_empty());
}

#[tokio::test]
async fn 戻ってきた_code_を_覚えた_verifier_で替え_セッションを作る() {
    let fake = Fake::start().await;
    let auth = fake.auth();
    let (_, query) = begin(&auth, None).await;
    let done = auth
        .finish_login(Some("the-code"), Some(&query["state"]))
        .await
        .expect("サインインできる");
    let seen = fake.seen();
    assert_eq!(seen.len(), 1);
    let sent = &seen[0];
    assert_eq!(sent["grant_type"], "authorization_code");
    assert_eq!(sent["code"], "the-code");
    assert_eq!(sent["client_id"], CLIENT);
    assert_eq!(sent["redirect_uri"], REDIRECT);
    // verifier は、URL に載せた challenge の元でなければならない。
    assert_eq!(
        Pkce::from_verifier(sent["code_verifier"].clone()).challenge,
        query["code_challenge"]
    );
    assert_eq!(
        access(&auth, done.session.expose()).as_deref(),
        Some("access-1")
    );
    // セッションの id は、Debug に出ない。
    assert!(!format!("{done:?}").contains(done.session.expose()));
    assert_eq!(done.back, "/");
}

#[tokio::test]
async fn 知らない_state_の戻りは断り_idp_に_code_を送らない() {
    let fake = Fake::start().await;
    let auth = fake.auth();
    begin(&auth, None).await;
    for state in [Some("made-up-state"), Some(""), None] {
        let done = auth.finish_login(Some("the-code"), state).await;
        assert_eq!(done, Err(SignInError::UnknownState), "{state:?}");
    }
    assert!(fake.seen().is_empty());
}

#[tokio::test]
async fn 同じ_state_の_2_度目の戻りは断る() {
    let fake = Fake::start().await;
    let auth = fake.auth();
    let (_, query) = begin(&auth, None).await;
    assert!(
        auth.finish_login(Some("c1"), Some(&query["state"]))
            .await
            .is_ok()
    );
    assert_eq!(
        auth.finish_login(Some("c2"), Some(&query["state"])).await,
        Err(SignInError::UnknownState)
    );
    assert_eq!(fake.seen().len(), 1);
}

#[tokio::test]
async fn 戻りに_code_が無ければ断り_その_state_は使い切る() {
    let fake = Fake::start().await;
    let auth = fake.auth();
    for code in [None, Some("")] {
        let (_, query) = begin(&auth, None).await;
        let state = Some(query["state"].as_str());
        assert_eq!(
            auth.finish_login(code, state).await,
            Err(SignInError::NoCode)
        );
        assert_eq!(
            auth.finish_login(Some("c"), state).await,
            Err(SignInError::UnknownState)
        );
    }
    assert!(fake.seen().is_empty());
}

#[tokio::test]
async fn idp_が_code_を断れば_セッションを作らない() {
    let fake = Fake::start().await;
    fake.answer(
        StatusCode::BAD_REQUEST,
        &serde_json::json!({ "error": "invalid_grant" }),
    );
    let auth = fake.auth();
    let (_, query) = begin(&auth, None).await;
    let done = auth.finish_login(Some("bad"), Some(&query["state"])).await;
    let error = done.expect_err("断られる");
    assert_eq!(
        error,
        SignInError::Idp(IdpError::Refused {
            status: StatusCode::BAD_REQUEST,
            code: Some("invalid_grant".to_owned()),
        })
    );
    assert!(error.to_string().contains("invalid_grant"), "{error}");
}

#[tokio::test]
async fn refresh_token_で取り直す_断られたらセッションを消す() {
    let fake = Fake::start().await;
    let auth = fake.auth();
    let session = sign_in(&auth).await;

    fake.answer(
        StatusCode::OK,
        &serde_json::json!({ "access_token": "access-2" }),
    );
    assert_eq!(refresh(&auth, &session).await, Renewal::Renewed);
    assert_eq!(access(&auth, &session).as_deref(), Some("access-2"));
    // refresh token が来なければ、前の物を使い続ける。
    let kept = auth.tokens(&session).and_then(|tokens| tokens.refresh);
    assert_eq!(kept.as_ref().map(Secret::expose), Some("refresh-1"));
    let seen = fake.seen();
    let last = seen.last().expect("取り直しの頼み");
    assert_eq!(last["grant_type"], "refresh_token");
    assert_eq!(last["refresh_token"], "refresh-1");
    assert_eq!(last["client_id"], CLIENT);

    fake.answer(
        StatusCode::BAD_REQUEST,
        &serde_json::json!({ "error": "invalid_grant" }),
    );
    assert_eq!(refresh(&auth, &session).await, Renewal::SignedOut);
    assert_eq!(auth.tokens(&session), None);
}

#[tokio::test]
async fn 取り直しで_idp_の側が誤れば_セッションを残す() {
    let fake = Fake::start().await;
    let auth = fake.auth();
    let session = sign_in(&auth).await;
    fake.answer(
        StatusCode::INTERNAL_SERVER_ERROR,
        &serde_json::json!({ "error": "server_error" }),
    );
    assert_eq!(refresh(&auth, &session).await, Renewal::Unavailable);
    assert_eq!(access(&auth, &session).as_deref(), Some("access-1"));
    // IdP が戻れば、また取り直せる。
    fake.answer(
        StatusCode::OK,
        &serde_json::json!({ "access_token": "access-2" }),
    );
    assert_eq!(refresh(&auth, &session).await, Renewal::Renewed);
}

#[tokio::test]
async fn 取り直しを待たせる答えでは_セッションを残す() {
    let fake = Fake::start().await;
    let auth = fake.auth();
    let session = sign_in(&auth).await;
    for status in [StatusCode::TOO_MANY_REQUESTS, StatusCode::REQUEST_TIMEOUT] {
        fake.answer(status, &serde_json::json!({ "error": "slow_down" }));
        assert_eq!(
            refresh(&auth, &session).await,
            Renewal::Unavailable,
            "{status}"
        );
        assert_eq!(access(&auth, &session).as_deref(), Some("access-1"));
    }
}

#[tokio::test]
async fn 並んだ取り直しは_1_つずつ走り_2_つ目は_idp_に訊かない() {
    // IdP が refresh token を入れ替える形: 同じ古い refresh token の 2 つ目の頼みは、断られる。
    let fake = Fake::start().await;
    let auth = Arc::new(fake.auth());
    let session = sign_in(&auth).await;
    let stale = auth.tokens(&session).expect("サインイン済み").access;

    // 1 つ目を、IdP の答えの手前で待たせる。
    let hold = Arc::new(Notify::new());
    fake.script(|script| script.hold = Some(hold.clone()));
    fake.answer(
        StatusCode::OK,
        &serde_json::json!({ "access_token": "access-2", "refresh_token": "refresh-2" }),
    );
    let spawn = || {
        let (auth, session, stale) = (auth.clone(), session.clone(), stale.clone());
        tokio::spawn(async move { auth.refresh(&session, &stale).await })
    };
    let first = spawn();
    fake.seen_at_least(2).await;
    // 2 つ目は、1 つ目が終わるのを待つ（IdP には、まだ届かない）。
    let second = spawn();
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(fake.seen().len(), 2);

    // 2 つ目が IdP に届いたら断られる、という形にしてから、1 つ目の答えを放す。
    fake.script(|script| script.hold = None);
    hold.notify_one();
    assert_eq!(first.await.expect("1 つ目が終わる"), Renewal::Renewed);
    fake.answer(
        StatusCode::BAD_REQUEST,
        &serde_json::json!({ "error": "invalid_grant" }),
    );

    // 2 つ目は、新しい token が置かれているのを見て、IdP に訊かずに済ませる。セッションは残る。
    assert_eq!(second.await.expect("2 つ目が終わる"), Renewal::Renewed);
    assert_eq!(fake.seen().len(), 2);
    assert_eq!(access(&auth, &session).as_deref(), Some("access-2"));
}

#[tokio::test]
async fn セッションの無い取り直しは_idp_に訊かない() {
    let fake = Fake::start().await;
    let auth = fake.auth();
    assert_eq!(refresh(&auth, "nobody").await, Renewal::SignedOut);
    assert!(fake.seen().is_empty());
}

#[tokio::test]
async fn refresh_token_の無いセッションの取り直しは_idp_に訊かずに消す() {
    let fake = Fake::start().await;
    fake.answer(
        StatusCode::OK,
        &serde_json::json!({ "access_token": "access-1" }),
    );
    let auth = fake.auth();
    let session = sign_in(&auth).await;
    assert_eq!(refresh(&auth, &session).await, Renewal::SignedOut);
    assert_eq!(auth.tokens(&session), None);
    assert_eq!(fake.seen().len(), 1);
}

#[tokio::test]
async fn サインアウトでセッションが消える() {
    let fake = Fake::start().await;
    let auth = fake.auth();
    let session = sign_in(&auth).await;
    auth.logout(&session);
    assert_eq!(auth.tokens(&session), None);
}

#[tokio::test]
async fn 取り直しの答えを待つ間にサインアウトしたら_セッションを戻さない() {
    let fake = Fake::start().await;
    let auth = Arc::new(fake.auth());
    let session = sign_in(&auth).await;

    let hold = Arc::new(Notify::new());
    fake.script(|script| script.hold = Some(hold.clone()));
    fake.answer(
        StatusCode::OK,
        &serde_json::json!({ "access_token": "access-2" }),
    );
    let waiting = tokio::spawn({
        let (auth, session) = (auth.clone(), session.clone());
        async move { refresh(&auth, &session).await }
    });
    fake.seen_at_least(2).await;
    auth.logout(&session);
    hold.notify_one();

    assert_eq!(waiting.await.expect("取り直しが終わる"), Renewal::SignedOut);
    assert_eq!(auth.tokens(&session), None);
}

#[tokio::test]
async fn idp_からも出る_url_は_client_と_登録した戻り先だけを載せる() {
    let fake = Fake::start().await;
    let url = fake.auth().logout_url().await.expect("discovery を読める");
    assert_eq!(
        url,
        Some(format!(
            "{}/cognito-idp/logout?client_id=web-client&logout_uri=http%3A%2F%2F127.0.0.1%3A7090%2Flogin",
            fake.base
        ))
    );
}

#[tokio::test]
async fn discovery_は_初めに要る時に_1_度だけ読む() {
    let fake = Fake::start().await;
    let auth = fake.auth();
    assert_eq!(fake.reads(), 0);
    // サインインを 1 度もしていなくても、サインアウトの URL のために読みに行く。
    assert!(auth.logout_url().await.expect("読める").is_some());
    assert_eq!(fake.reads(), 1);
    begin(&auth, None).await;
    sign_in(&auth).await;
    assert_eq!(fake.reads(), 1);
}

#[tokio::test]
async fn discovery_を読めなかった時は覚えず_次にまた読む() {
    let fake = Fake::start().await;
    let auth = fake.auth();
    fake.script(|script| script.discovery_status = Some(StatusCode::INTERNAL_SERVER_ERROR));
    assert_eq!(
        auth.begin_login(None).await,
        Err(IdpError::Discovery(StatusCode::INTERNAL_SERVER_ERROR))
    );
    fake.script(|script| script.discovery_status = None);
    assert!(auth.begin_login(None).await.is_ok());
    assert_eq!(fake.reads(), 2);
}

#[tokio::test]
async fn discovery_の言う発行元が_設定と違えば断る() {
    let fake = Fake::start().await;
    // IdP が、別のプール（作り直した後の物）を名乗る。設定の発行元は、前のまま。
    fake.script(|script| script.issuer = Some(format!("{}/another-pool", fake.base)));
    let auth = fake.auth();
    assert_eq!(auth.begin_login(None).await, Err(IdpError::IssuerMismatch));
    // 末尾の `/` の有る無しは、同じ発行元。
    fake.script(|script| script.issuer = Some(format!("{}/", fake.issuer)));
    assert!(auth.begin_login(None).await.is_ok());
}

#[tokio::test]
async fn logout_の行き先を作れなければ無し_discovery_に届かなければ誤り() {
    let fake = Fake::start().await;
    fake.script(|script| script.authorize = Some(format!("{}/authorize", fake.base)));
    assert_eq!(fake.auth().logout_url().await, Ok(None));

    // 待ち受けていない port（取って、すぐ放す）。
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("取れる");
    let closed = format!("http://{}/pool", listener.local_addr().expect("取れた所"));
    drop(listener);
    let down =
        Auth::new(Idp::new(&closed, CLIENT, REDIRECT, Http::new(PATIENCE)).expect("loopback"));
    assert!(matches!(
        down.logout_url().await,
        Err(IdpError::Unavailable(Failure::Unreachable(_)))
    ));
    assert!(matches!(
        down.begin_login(None).await,
        Err(IdpError::Unavailable(Failure::Unreachable(_)))
    ));
}

#[tokio::test]
async fn discovery_の言う行き先が_この機械の外なら断る() {
    let fake = Fake::start().await;
    fake.script(|script| {
        script.token_endpoint = Some("http://192.168.1.10:4566/oauth2/token".to_owned())
    });
    assert_eq!(
        fake.auth().begin_login(None).await,
        Err(IdpError::NotLoopback("token_endpoint"))
    );
    fake.script(|script| {
        script.token_endpoint = None;
        script.authorize = Some("https://idp.example/oauth2/authorize".to_owned());
    });
    assert_eq!(
        fake.auth().begin_login(None).await,
        Err(IdpError::NotLoopback("authorization_endpoint"))
    ); // authorize の行き先が query や fragment を持つ形は、読めない物として断る（この server が `?…` を付けるので）。
    for odd in [
        "/cognito-idp/oauth2/authorize?x=1",
        "/cognito-idp/oauth2/authorize#x",
    ] {
        fake.script(|script| script.authorize = Some(format!("{}{odd}", fake.base)));
        assert_eq!(
            fake.auth().begin_login(None).await,
            Err(IdpError::Shape("discovery")),
            "{odd}"
        );
    }
}

#[tokio::test]
async fn サインインの後に_覚えた戻り先へ戻す_戻り先は_idp_へ送らない() {
    let fake = Fake::start().await;
    let auth = fake.auth();
    for back in ["/crawls", "/crawls?view=table", "/?q=%E6%97%A5%E6%9C%AC"] {
        let (url, query) = begin(&auth, Some(back)).await;
        assert!(!url.contains("crawls") && !url.contains("%E6"), "{url}");
        let done = auth.finish_login(Some("c"), Some(&query["state"])).await;
        assert_eq!(done.expect("サインインできる").back, back);
    }
    assert!(
        fake.seen()
            .iter()
            .all(|sent| !sent.values().any(|value| value.contains("crawls")))
    );
}

#[tokio::test]
async fn 戻り先が画面の_path_でなければ_捨てて_根に戻す() {
    let fake = Fake::start().await;
    let auth = fake.auth();
    for back in [
        "",
        "//evil.example/",
        "https://evil.example/",
        "/logout",
        "/crawls\r\nx",
        "/crawls?q=日本",
    ] {
        let (_, query) = begin(&auth, Some(back)).await;
        let done = auth.finish_login(Some("c"), Some(&query["state"])).await;
        assert_eq!(done.expect("サインインできる").back, "/", "{back:?}");
    }
}

#[tokio::test]
async fn idp_の答えの字は_誤りの文に出ない() {
    let fake = Fake::start().await;
    let auth = fake.auth();

    // 断りの答えに、誤りの名の形でない字と、token に見える字が入っている。
    fake.answer(
        StatusCode::BAD_REQUEST,
        &serde_json::json!({ "error": "eyJ.hidden/1", "error_description": "refresh-HIDDEN-2", "access_token": "access-HIDDEN-3" }),
    );
    let (_, query) = begin(&auth, None).await;
    let error = auth
        .finish_login(Some("code-HIDDEN-4"), Some(&query["state"]))
        .await
        .expect_err("断られる");
    // 通った答えだが、access token が無い（refresh token だけ）。
    fake.answer(
        StatusCode::OK,
        &serde_json::json!({ "refresh_token": "refresh-HIDDEN-5" }),
    );
    let (_, query) = begin(&auth, None).await;
    let shape = auth
        .finish_login(Some("code-HIDDEN-6"), Some(&query["state"]))
        .await
        .expect_err("読めない");
    assert_eq!(shape, SignInError::Idp(IdpError::Shape("token answer")));

    for shown in [
        error.to_string(),
        format!("{error:?}"),
        shape.to_string(),
        format!("{shape:?}"),
    ] {
        assert!(
            !shown.contains("HIDDEN") && !shown.contains("eyJ"),
            "{shown}"
        );
    }
    // セッションの token も、Debug に出ない。
    fake.answer(StatusCode::OK, &serde_json::json!({ "access_token": "access-HIDDEN-7", "refresh_token": "refresh-HIDDEN-8" }));
    let session = sign_in(&auth).await;
    let shown = format!("{:?}", auth.tokens(&session));
    assert!(!shown.contains("HIDDEN"), "{shown}");
}

#[tokio::test]
async fn 大きすぎる答えと_遅い答えは_受けない() {
    let fake = Fake::start().await;
    let auth = fake.auth_with(Duration::from_millis(300));

    fake.answer(
        StatusCode::OK,
        &serde_json::json!({ "access_token": "a".repeat(300 * 1024) }),
    );
    let (_, query) = begin(&auth, None).await;
    assert_eq!(
        auth.finish_login(Some("c"), Some(&query["state"])).await,
        Err(SignInError::Idp(IdpError::Unavailable(Failure::TooLarge)))
    );

    // 合図を送らないので、token の行き先は答えない。
    fake.script(|script| script.hold = Some(Arc::new(Notify::new())));
    let (_, query) = begin(&auth, None).await;
    assert_eq!(
        auth.finish_login(Some("c"), Some(&query["state"])).await,
        Err(SignInError::Idp(IdpError::Unavailable(Failure::TooSlow)))
    );
}

#[tokio::test]
async fn 外へ送る口は_この機械の外へ送らない() {
    let http = Http::new(PATIENCE);
    for url in [
        "http://192.168.1.10:4566/p",
        "https://127.0.0.1:4566/p",
        "http://idp.example/",
    ] {
        let request = Request::builder()
            .uri(url)
            .header("authorization", "Bearer access-HIDDEN")
            .body(Full::new(Bytes::new()))
            .expect("要求を組める");
        let sent = http.send(request, 1024).await;
        assert_eq!(sent.err(), Some(Failure::NotLoopback), "{url}");
    }
}
