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
