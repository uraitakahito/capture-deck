//! 試験の道具: 偽の IdP。127.0.0.1 の空いた port に立てる（discovery と token の行き先に答え、token の行き先への頼みを
//! 控える）。試験の file ごとに、使う物が違うので、使わない物の警告は止める。
#![allow(dead_code)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use capture_deck::auth::Auth;
use capture_deck::auth::idp::{Idp, PATIENCE};
use capture_deck::outbound::Http;
use percent_encoding::percent_decode_str;
use tokio::sync::Notify;

pub const CLIENT: &str = "web-client";
pub const REDIRECT: &str = "http://127.0.0.1:7090/callback";

/// 偽の IdP の、次の答え。
#[derive(Default)]
pub struct Script {
    /// token の行き先の答え（無ければ、`access-1` と `refresh-1` を出す）。
    pub token: Option<(StatusCode, String)>,
    /// discovery の答えの状態（無ければ 200）。
    pub discovery_status: Option<StatusCode>,
    /// discovery の名乗る発行元（無ければ、偽の IdP の物）。
    pub issuer: Option<String>,
    /// discovery の言う authorize の行き先（無ければ、偽の IdP の物）。
    pub authorize: Option<String>,
    /// discovery の言う token の行き先（無ければ、偽の IdP の物）。
    pub token_endpoint: Option<String>,
    /// 在れば、token の行き先は、合図が来るまで答えない。
    pub hold: Option<Arc<Notify>>,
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
pub struct Fake {
    pub base: String,
    pub issuer: String,
    shared: Arc<Shared>,
}

impl Fake {
    pub async fn start() -> Self {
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

    pub fn script(&self, change: impl FnOnce(&mut Script)) {
        change(&mut self.shared.script.lock().unwrap());
    }

    pub fn answer(&self, status: StatusCode, body: &serde_json::Value) {
        self.script(|script| script.token = Some((status, body.to_string())));
    }

    pub fn seen(&self) -> Vec<HashMap<String, String>> {
        self.shared.seen.lock().unwrap().clone()
    }

    pub fn reads(&self) -> usize {
        self.shared.reads.load(Ordering::SeqCst)
    }

    pub fn auth(&self) -> Auth {
        self.auth_with(PATIENCE)
    }

    pub fn auth_with(&self, patience: Duration) -> Auth {
        Auth::new(
            Idp::new(&self.issuer, CLIENT, REDIRECT, Http::new(patience))
                .expect("loopback の発行元"),
        )
    }

    /// token の行き先に、`count` 個めの頼みが届くまで待つ。
    pub async fn seen_at_least(&self, count: usize) {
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
pub fn pairs(query: &str) -> HashMap<String, String> {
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
pub fn query_of(url: &str) -> HashMap<String, String> {
    pairs(url.split_once('?').expect("query が在る").1)
}

/// 偽の capture-ledger に届いた要求 1 つ。
#[derive(Clone, Debug)]
pub struct Asked {
    pub method: String,
    /// path と、付いていれば `?…`（届いた字のまま）。
    pub target: String,
    pub headers: HashMap<String, String>,
    pub body: String,
}

impl Asked {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
}

/// 偽の capture-ledger の答え。
#[derive(Clone)]
pub struct Reply {
    pub status: StatusCode,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn json(status: StatusCode, body: &serde_json::Value) -> Self {
        Self {
            status,
            headers: vec![("content-type", "application/json; charset=utf-8".to_owned())],
            body: body.to_string().into_bytes(),
        }
    }
}

#[derive(Default)]
struct LedgerShared {
    asked: Mutex<Vec<Asked>>,
    /// 次の答え（無ければ、200 の `{"ok":true}`）。
    reply: Mutex<Option<Reply>>,
    /// この token（`Bearer` の後ろ）の要求には、401 で答える。
    stale: Mutex<Option<String>>,
}

/// 偽の capture-ledger。127.0.0.1 の空いた port に立て、どの道にも答え、届いた要求を控える。
pub struct FakeLedger {
    pub origin: String,
    shared: Arc<LedgerShared>,
}

impl FakeLedger {
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("空いた port を取れる");
        let origin = format!("http://{}", listener.local_addr().expect("取れた所"));
        let shared = Arc::new(LedgerShared::default());
        let routes = Router::new().fallback(ledger).with_state(shared.clone());
        tokio::spawn(async move {
            axum::serve(listener, routes)
                .await
                .expect("偽の capture-ledger が動く");
        });
        Self { origin, shared }
    }

    pub fn reply(&self, reply: Reply) {
        *self.shared.reply.lock().unwrap() = Some(reply);
    }

    /// `access` の token の要求には、401 で答える（期限切れ・鍵の替わりの形）。
    pub fn reject(&self, access: &str) {
        *self.shared.stale.lock().unwrap() = Some(access.to_owned());
    }

    pub fn asked(&self) -> Vec<Asked> {
        self.shared.asked.lock().unwrap().clone()
    }
}

async fn ledger(
    State(shared): State<Arc<LedgerShared>>,
    request: axum::http::Request<axum::body::Body>,
) -> axum::response::Response {
    let (parts, body) = request.into_parts();
    let body = axum::body::to_bytes(body, 8 * 1024 * 1024)
        .await
        .expect("本文を読める");
    let headers: HashMap<String, String> = parts
        .headers
        .iter()
        .map(|(name, value)| {
            (
                name.as_str().to_owned(),
                value.to_str().unwrap_or("").to_owned(),
            )
        })
        .collect();
    let target = parts.uri.path_and_query().map_or_else(
        || parts.uri.path().to_owned(),
        |target| target.as_str().to_owned(),
    );
    let bearer = headers.get("authorization").cloned().unwrap_or_default();
    shared.asked.lock().unwrap().push(Asked {
        method: parts.method.to_string(),
        target,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    });
    let stale = shared.stale.lock().unwrap().clone();
    let reply = if stale.is_some_and(|stale| bearer == format!("Bearer {stale}")) {
        Reply::json(
            StatusCode::UNAUTHORIZED,
            &serde_json::json!({ "error": "token expired" }),
        )
    } else {
        shared
            .reply
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| Reply::json(StatusCode::OK, &serde_json::json!({ "ok": true })))
    };
    let mut response = axum::response::Response::new(axum::body::Body::from(reply.body));
    *response.status_mut() = reply.status;
    for (name, value) in reply.headers {
        response.headers_mut().insert(
            axum::http::HeaderName::from_static(name),
            axum::http::HeaderValue::from_str(&value).expect("見出しに書ける"),
        );
    }
    response
}
