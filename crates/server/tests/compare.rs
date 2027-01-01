//! 比べの試験: 同じ要求を、capture-workbench の server（Node）と、この server の両方へ送り、答えと、上流へ運んだ物を比べる。
//!
//! この server のサインインと中継は、capture-workbench の決まりを写した物。写し損ねと、後からのずれを、実物どうしを
//! 並べて見つける。**この試験の束が送る要求の中で、違ってよいのは、わざと違える所だけ**（下の `わざと違える所` の試験に、
//! 1 つずつ書く）。束が送らない形の違い（`/healthz` の形・新しいサインインで前のセッションを消す事・サインインして
//! いない時の `/`・本文の道の型の守り、など）は、ここでは見えない。違える訳は、`src/auth/mod.rs`・`src/relay/mod.rs`・
//! `src/wacz.rs` の頭の注と、画面の path の物は `capture_deck_core::screen::Screen` の注に書く。
//!
//! capture-workbench の checkout の場所を、環境変数 `DECK_COMPARE_WORKBENCH` で渡す（`node` が要る。相対の path は、
//! この repo の根から解く）。無ければ、この試験は何もしない。CI は、バージョンを決めて取った checkout を渡し、`DECK_EXPECT_COMPARE=1` で、流れた事を確かめさせる。
//!
//! 両方の server に、同じ形の偽物（IdP・capture-ledger・検証の daemon）を 1 組ずつ付ける。
mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::http::{Method, Request, StatusCode};
use capture_deck::auth::Auth;
use capture_deck::auth::idp::{Idp, PATIENCE};
use capture_deck::outbound::Http;
use capture_deck::relay::Ledger;
use capture_deck::wacz::Validator;
use capture_deck::{Config, app};
use common::{Asked, CLIENT, Fake, FakeLedger, Reply, query_of};
use http_body_util::Full;

const ID: &str = "5b0c0003-6a1e-4000-8000-000000000003";
/// 偽の capture-ledger が返す、署名付きの URL（作り物）。
const SIGNED: &str = "http://127.0.0.1:8333/bucket/a.wacz?X-Amz-Signature=SIGNED-HIDDEN";
/// ブラウザが、ページを開く時に付ける見出し。
const NAVIGATE: [(&str, &str); 2] = [
    ("sec-fetch-dest", "document"),
    ("sec-fetch-mode", "navigate"),
];

/// 止める時に、子の process も止める。
struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// 比べる server 1 つと、その偽の上流。
struct Side {
    name: &'static str,
    /// `http://127.0.0.1:<port>`。
    base: String,
    /// サインイン済みの cookie（`<名>=<id>`）。
    cookie: String,
    idp: Fake,
    ledger: FakeLedger,
    validator: FakeLedger,
    http: Http,
    _process: Option<Killed>,
}

/// 運びの見出し（つなぎ方で決まる物。中継の決まりではない）。見出しの名の集まりを比べる時に、除く。
const TRANSPORT: [&str; 7] = [
    "host",
    "connection",
    "keep-alive",
    "content-length",
    "transfer-encoding",
    "date",
    "vary",
];
/// 答えの見出しのうち、この server の守りの層が、いつも付ける物（capture-workbench は、上流が付けた時だけ通すか、
/// 付けない）。わざと違える所なので、名の集まりの比べから除く。
const ALWAYS_STAMPED: [&str; 3] = ["x-content-type-options", "referrer-policy", "cache-control"];
/// 上流への要求に、HTTP の client の lib（Node の fetch）が自分で付ける見出し。中継が運んだ物ではないので、除く。
const ADDED_BY_CLIENT: [&str; 5] = [
    "user-agent",
    "accept",
    "accept-encoding",
    "accept-language",
    "sec-fetch-mode",
];

/// 受けた答えのうち、比べる所。
#[derive(Debug, PartialEq, Eq)]
struct Got {
    status: StatusCode,
    content_type: Option<String>,
    /// 見出しの名の集まり（[`TRANSPORT`] と [`ALWAYS_STAMPED`] を除く）。片方だけが、上流の `Set-Cookie`・`Location`
    /// などを通すようになったら、ここで違いになる。
    headers: BTreeSet<String>,
    body: Vec<u8>,
}

impl Got {
    fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).unwrap_or(serde_json::Value::Null)
    }
}

/// 要求に付ける物。
#[derive(Clone, Copy, Default)]
struct With<'a> {
    /// サインイン済みの cookie を付けるか。
    cookie: bool,
    /// この server のページからの要求として、`Origin` を付けるか。
    origin: bool,
    headers: &'a [(&'a str, &'a str)],
    body: &'a str,
}

impl Side {
    async fn raw(
        &self,
        method: Method,
        target: &str,
        with: With<'_>,
    ) -> (Got, axum::http::HeaderMap) {
        let mut request = Request::builder()
            .method(method)
            .uri(format!("{}{target}", self.base));
        if with.cookie {
            request = request.header("cookie", &self.cookie);
        }
        if with.origin {
            request = request.header("origin", &self.base);
        }
        for (name, value) in with.headers {
            request = request.header(*name, *value);
        }
        let request = request
            .body(Full::new(Bytes::from(with.body.to_owned())))
            .expect("要求を組める");
        let answer = self
            .http
            .send(request, 8 * 1024 * 1024)
            .await
            .unwrap_or_else(|failure| panic!("{}: {target}: {failure}", self.name));
        let header = |name: &str| {
            answer
                .headers
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned)
        };
        let got = Got {
            status: answer.status,
            content_type: header("content-type"),
            headers: answer
                .headers
                .keys()
                .map(|name| name.as_str().to_owned())
                .filter(|name| {
                    !TRANSPORT.contains(&name.as_str()) && !ALWAYS_STAMPED.contains(&name.as_str())
                })
                .collect(),
            body: answer.body.to_vec(),
        };
        (got, answer.headers)
    }

    async fn ask(&self, method: Method, target: &str, with: With<'_>) -> Got {
        self.raw(method, target, with).await.0
    }

    /// サインイン済みの人の GET。
    async fn get(&self, target: &str) -> Got {
        let with = With {
            cookie: true,
            ..With::default()
        };
        self.ask(Method::GET, target, with).await
    }

    /// サインインして、cookie を覚える。
    async fn sign_in(&mut self) {
        let with = With {
            headers: &NAVIGATE,
            ..With::default()
        };
        let (to_idp, headers) = self.raw(Method::GET, "/login", with).await;
        assert_eq!(to_idp.status, StatusCode::FOUND, "{}: /login", self.name);
        let location = headers["location"].to_str().expect("Location").to_owned();
        let state = query_of(&location)["state"].clone();
        let (back, headers) = self
            .raw(
                Method::GET,
                &format!("/callback?code=c&state={state}"),
                with,
            )
            .await;
        assert_eq!(back.status, StatusCode::FOUND, "{}: /callback", self.name);
        let cookie = headers["set-cookie"].to_str().expect("Set-Cookie");
        self.cookie = cookie.split(';').next().expect("cookie の頭").to_owned();
    }

    /// 偽の capture-ledger に届いた、最後の要求。
    fn last(&self) -> Asked {
        self.ledger.asked().last().expect("届いた要求").clone()
    }
}

/// 上流へ運んだ要求のうち、比べる所（method・行き先・token・型・鍵・言語・cookie・本文）。
fn carried(asked: &Asked) -> serde_json::Value {
    // Node の fetch は、言語を言わない要求に `accept-language: *` を付ける。運んだ言語としては数えない。
    let language = asked
        .header("accept-language")
        .filter(|value| *value != "*");
    // 運んだ見出しの名の集まり（運びの見出しと、client の lib が自分で付ける物を除く）。片方だけが、ブラウザの見出し
    // （cookie・origin など）を上流へ運ぶようになったら、ここで違いになる。
    let names: BTreeSet<&str> = asked
        .headers
        .keys()
        .map(String::as_str)
        .filter(|name| !TRANSPORT.contains(name) && !ADDED_BY_CLIENT.contains(name))
        .collect();
    serde_json::json!({
        "method": asked.method,
        "target": asked.target,
        "authorization": asked.header("authorization"),
        "content-type": asked.header("content-type"),
        "idempotency-key": asked.header("idempotency-key"),
        "accept-language": language,
        "cookie": asked.header("cookie"),
        "names": names,
        "body": asked.body,
    })
}

/// 待ち受けていない port を 1 つ取る（取って、すぐ放す）。
async fn free_port() -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("取れる");
    listener.local_addr().expect("取れた所").port()
}

async fn fakes() -> (Fake, FakeLedger, FakeLedger) {
    (
        Fake::start().await,
        FakeLedger::start().await,
        FakeLedger::start().await,
    )
}

/// この server を、127.0.0.1 の空いた port に起こす。
async fn deck() -> Side {
    let (idp, ledger, validator) = fakes().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("取れる");
    let port = listener.local_addr().expect("取れた所").port();
    let base = format!("http://127.0.0.1:{port}");
    let auth = Idp::new(
        &idp.issuer,
        CLIENT,
        &format!("{base}/callback"),
        Http::new(PATIENCE),
    )
    .map(Auth::new)
    .expect("loopback の発行元");
    let upstream = || Http::new(Duration::from_secs(10));
    let routes = app(&Config {
        port,
        auth: Some(Arc::new(auth)),
        ledger: Some(Ledger {
            origin: ledger.origin.clone(),
            http: upstream(),
        }),
        validator: Some(Validator {
            origin: validator.origin.clone(),
            http: upstream(),
        }),
    });
    tokio::spawn(async move {
        axum::serve(listener, routes).await.expect("server が動く");
    });
    Side {
        name: "capture-deck",
        base,
        cookie: String::new(),
        idp,
        ledger,
        validator,
        http: upstream(),
        _process: None,
    }
}

/// capture-workbench の server（`dir` の checkout）を、Node で起こす。
///
/// 空いた port を取ってから node に渡すまでの間に、並んで走る別の試験が、同じ port を取りうる。取られたら、node は
/// 終わるので、port を取り直して起こし直す。待ち受けたのが、自分の起こした server かは、`/healthz` の印で見る
/// （[`started`]）。
async fn workbench(dir: &Path) -> Side {
    let (idp, ledger, validator) = fakes().await;
    let http = Http::new(Duration::from_secs(10));
    for _ in 0..5 {
        let port = free_port().await;
        let base = format!("http://127.0.0.1:{port}");
        let mut process = Killed(
            Command::new("node")
                .arg(dir.join("src/server.mjs"))
                .env("WORKBENCH_PORT", port.to_string())
                .env("WORKBENCH_LEDGER_URL", &ledger.origin)
                .env("WORKBENCH_VALIDATOR_URL", &validator.origin)
                .env("WORKBENCH_OIDC_ISSUER", &idp.issuer)
                .env("WORKBENCH_OIDC_CLIENT_ID", CLIENT)
                // 印: `/healthz` が `windmillOrigin` として返す値に、この試験だけの値（偽の capture-ledger の origin）を渡す。
                .env("WORKBENCH_WINDMILL_URL", &ledger.origin)
                // セッションは、メモリだけ（file に置かせない）。
                .env_remove("WORKBENCH_SESSION_FILE")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::inherit())
                .spawn()
                .expect("node で capture-workbench を起こせる"),
        );
        if started(&http, &base, &ledger.origin, &mut process).await {
            return Side {
                name: "capture-workbench",
                base,
                cookie: String::new(),
                idp,
                ledger,
                validator,
                http,
                _process: Some(process),
            };
        }
    }
    panic!("capture-workbench を、5 度起こしても待ち受けない");
}

/// 起こした server が待ち受けるまで待つ。`/healthz` の `windmillOrigin` が `mark`（この試験だけの値）と同じなら、自分の
/// 起こした server が答えている。process が終わった（port を取られた、など）・15 秒の内に答えない時は `false`。
/// 同じ port で別の server（並んで走る別の試験の物）が答えていても、印が違うので、取り違えない。
async fn started(http: &Http, base: &str, mark: &str, process: &mut Killed) -> bool {
    for _ in 0..150 {
        if !matches!(process.0.try_wait(), Ok(None)) {
            return false;
        }
        let request = Request::builder()
            .uri(format!("{base}/healthz"))
            .body(Full::new(Bytes::new()))
            .expect("要求を組める");
        if let Ok(answer) = http.send(request, 64 * 1024).await {
            let body: serde_json::Value =
                serde_json::from_slice(&answer.body).unwrap_or(serde_json::Value::Null);
            if body["windmillOrigin"] == mark {
                return true;
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    false
}

/// capture-workbench の checkout の場所。渡されていなければ `None`（CI では、渡されていなければ落とす）。
///
/// 相対の path は、この repo の根から解く: cargo は、結合の試験を package の folder（`crates/server`）で起こすので、
/// そのままだと、そこから解かれて、別の所を指す。server の file が無ければ、その path を言って落とす。
fn workbench_dir() -> Option<PathBuf> {
    let given = match std::env::var("DECK_COMPARE_WORKBENCH") {
        Ok(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => {
            assert!(
                std::env::var("DECK_EXPECT_COMPARE").is_err(),
                "DECK_EXPECT_COMPARE が在るのに、DECK_COMPARE_WORKBENCH（capture-workbench の checkout）が無い"
            );
            eprintln!("比べの試験は流さない: DECK_COMPARE_WORKBENCH が無い");
            return None;
        }
    };
    let dir = if given.is_absolute() {
        given
    } else {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(given)
    };
    let entry = dir.join("src/server.mjs");
    assert!(
        entry.is_file(),
        "DECK_COMPARE_WORKBENCH に、capture-workbench の server が無い: {}",
        entry.display()
    );
    Some(dir)
}

/// 両方の server を起こし、サインインする。
async fn both() -> Option<(Side, Side)> {
    let dir = workbench_dir()?;
    let (mut workbench, mut deck) = (workbench(&dir).await, deck().await);
    workbench.sign_in().await;
    deck.sign_in().await;
    Some((workbench, deck))
}

/// 両方に同じ要求を送り、答えが同じ事を見て、その答えを返す。
async fn same(sides: &(Side, Side), method: Method, target: &str, with: With<'_>) -> Got {
    let workbench = sides.0.ask(method.clone(), target, with).await;
    let deck = sides.1.ask(method.clone(), target, with).await;
    assert_eq!(deck, workbench, "{method} {target}: 答えが違う");
    deck
}

/// 両方の偽の capture-ledger に、同じ答えを返させる。
fn reply(sides: &(Side, Side), reply: &Reply) {
    sides.0.ledger.reply(reply.clone());
    sides.1.ledger.reply(reply.clone());
}

/// 両方が、上流へ同じ物を運んだ事を見る。
fn same_carried(sides: &(Side, Side), about: &str) -> serde_json::Value {
    let (workbench, deck) = (carried(&sides.0.last()), carried(&sides.1.last()));
    assert_eq!(deck, workbench, "{about}: 上流へ運んだ物が違う");
    deck
}

const PAGE: With<'static> = With {
    cookie: true,
    origin: true,
    headers: &[("content-type", "application/json")],
    body: r#"{"seed":"https://example.com/"}"#,
};

#[tokio::test]
async fn 読む道は_同じ答えを返し_上流へ同じ物を運ぶ() {
    let Some(sides) = both().await else { return };
    reply(
        &sides,
        &Reply {
            status: StatusCode::OK,
            headers: vec![
                ("content-type", "application/json; charset=utf-8".to_owned()),
                ("set-cookie", "ledger=1".to_owned()),
                ("x-internal", "hidden".to_owned()),
            ],
            body: br#"{"crawls":[{"crawlId":"a"}]}"#.to_vec(),
        },
    );
    let signed_in = With {
        cookie: true,
        ..With::default()
    };
    let got = same(&sides, Method::GET, "/api/crawls?state=running", signed_in).await;
    assert_eq!(got.status, StatusCode::OK);
    // 答えの見出しは、型だけ（上流の Set-Cookie も、知らない見出しも、どちらも通さない）。
    assert_eq!(got.headers, BTreeSet::from(["content-type".to_owned()]));
    let carried = same_carried(&sides, "GET /api/crawls");
    assert_eq!(carried["authorization"], "Bearer access-1");
    assert_eq!(carried["cookie"], serde_json::Value::Null);
    // 上流へ運ぶ見出しは、token だけ（ブラウザの見出しを、どちらも運ばない）。
    assert_eq!(carried["names"], serde_json::json!(["authorization"]));

    // 頼みの言語は、ちょうど ja か en の時だけ運ぶ。
    for (sent, forwarded) in [
        ("ja", Some("ja")),
        ("en", Some("en")),
        ("ja,en-US;q=0.9", None),
    ] {
        let with = With {
            cookie: true,
            headers: &[("accept-language", sent)],
            ..With::default()
        };
        same(&sides, Method::GET, "/api/crawls", with).await;
        let carried = same_carried(&sides, sent);
        assert_eq!(
            carried["accept-language"],
            serde_json::json!(forwarded),
            "{sent}"
        );
    }

    // 上流の誤りの答えは、そのまま。
    reply(
        &sides,
        &Reply::json(
            StatusCode::NOT_FOUND,
            &serde_json::json!({ "error": "no such crawl" }),
        ),
    );
    let got = same(&sides, Method::GET, &format!("/api/crawls/{ID}"), signed_in).await;
    assert_eq!(got.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn 書く道は_同じ門を通し_上流へ同じ物を運ぶ() {
    let Some(sides) = both().await else { return };
    // クロールを始める: 鍵と言語を運ぶ。
    let with = With {
        headers: &[
            ("content-type", "application/json"),
            ("idempotency-key", "key-1"),
            ("accept-language", "en"),
        ],
        ..PAGE
    };
    let got = same(&sides, Method::POST, "/api/crawls", with).await;
    assert_eq!(got.status, StatusCode::OK);
    let carried = same_carried(&sides, "POST /api/crawls");
    assert_eq!(carried["idempotency-key"], "key-1");
    assert_eq!(carried["body"], PAGE.body);
    // 運ぶ見出しは、token・本文の型・鍵（と、別に比べている言語）だけ。`Origin` も cookie も運ばない。
    assert_eq!(
        carried["names"],
        serde_json::json!(["authorization", "content-type", "idempotency-key"])
    );

    // ほかの書く道: 鍵は運ばない。
    for target in [
        "/api/schedules".to_owned(),
        format!("/api/schedules/{ID}/pause"),
        format!("/api/crawls/{ID}/failed"),
        format!("/api/crawls/{ID}/inline/my-script/fix"),
        "/api/capture-scripts/check".to_owned(),
        "/api/robots-exemptions".to_owned(),
        "/api/robots-exemptions/12/revoke".to_owned(),
        format!("/api/archives/{ID}/changes/summary"),
    ] {
        let with = With {
            headers: &[
                ("content-type", "application/json"),
                ("idempotency-key", "key-2"),
            ],
            ..PAGE
        };
        let got = same(&sides, Method::POST, &target, with).await;
        assert_eq!(got.status, StatusCode::OK, "{target}");
        let carried = same_carried(&sides, &target);
        assert_eq!(
            carried["idempotency-key"],
            serde_json::Value::Null,
            "{target}"
        );
    }

    // 本文の上限。
    let large = format!("\"{}\"", "a".repeat(1024 * 1024));
    let with = With {
        body: &large,
        ..PAGE
    };
    let got = same(&sides, Method::POST, "/api/crawls", with).await;
    assert_eq!(got.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(got.json()["params"]["limit"], 1024 * 1024);
}

#[tokio::test]
async fn 断る要求は_同じ状態で断り_上流へ送らない() {
    let Some(sides) = both().await else { return };
    let before = (sides.0.ledger.asked().len(), sides.1.ledger.asked().len());
    let status = |workbench: &Got, deck: &Got, about: &str| {
        assert_eq!(deck.status, workbench.status, "{about}");
        deck.status
    };

    // 書く道の門: よそのページ・JSON でない本文。断る句は、画面の名だけが違う。
    for (origin, kind, want) in [
        (None, "application/json", StatusCode::FORBIDDEN),
        (
            Some("http://evil.example"),
            "application/json",
            StatusCode::FORBIDDEN,
        ),
        (Some("null"), "application/json", StatusCode::FORBIDDEN),
    ] {
        let mut headers = vec![("content-type", kind)];
        headers.extend(origin.map(|origin| ("origin", origin)));
        let with = With {
            cookie: true,
            headers: &headers,
            body: "{}",
            ..With::default()
        };
        let (workbench, deck) = (
            sides.0.ask(Method::POST, "/api/crawls", with).await,
            sides.1.ask(Method::POST, "/api/crawls", with).await,
        );
        assert_eq!(status(&workbench, &deck, "門"), want, "{origin:?}");
        assert_eq!(workbench.json()["error"], "not from a workbench page");
        assert_eq!(deck.json()["error"], "not from a deck page");
    }
    let with = With {
        headers: &[("content-type", "text/plain")],
        ..PAGE
    };
    let got = same(&sides, Method::POST, "/api/crawls", with).await;
    assert_eq!(got.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(got.json()["error"], "json only");

    // 書く道でない形の POST・読む道のほかの method は、405。
    for (method, target) in [
        (Method::POST, format!("/api/crawls/{ID}/pages")),
        (Method::POST, format!("/api/archives/{ID}/url")),
        (Method::POST, "/api/crawls/".to_owned()),
        (Method::PUT, format!("/api/crawls/{ID}")),
        (Method::DELETE, format!("/api/crawls/{ID}")),
        (Method::HEAD, format!("/api/crawls/{ID}")),
    ] {
        let (workbench, deck) = (
            sides.0.ask(method.clone(), &target, PAGE).await,
            sides.1.ask(method.clone(), &target, PAGE).await,
        );
        let about = format!("{method} {target}");
        assert_eq!(
            status(&workbench, &deck, &about),
            StatusCode::METHOD_NOT_ALLOWED,
            "{about}"
        );
    }

    // サインインしていない: 401 と、サインインの先。
    for target in ["/api/crawls", "/api/me"] {
        let (workbench, deck) = (
            sides.0.ask(Method::GET, target, With::default()).await,
            sides.1.ask(Method::GET, target, With::default()).await,
        );
        assert_eq!(status(&workbench, &deck, target), StatusCode::UNAUTHORIZED);
        for got in [&workbench, &deck] {
            assert_eq!(got.json()["error"], "not signed in");
            assert_eq!(got.json()["login"], "/login");
        }
    }

    // 読む道の行き先に `..`（符号にした物も）: どちらも、上流へ送らずに、同じ答えで断る（capture-workbench は v0.80.1 から。
    // その前は、畳んで上流へ送っていた）。
    let signed_in = With {
        cookie: true,
        ..With::default()
    };
    for target in ["/api/crawls/../../healthz", "/api/crawls/%2e%2e/healthz"] {
        let got = same(&sides, Method::GET, target, signed_in).await;
        assert_eq!(got.status, StatusCode::BAD_REQUEST, "{target}");
        assert_eq!(got.json()["error"], "bad path", "{target}");
    }

    // よその Host 宛て。
    let with = With {
        cookie: true,
        headers: &[("host", "evil.example")],
        ..With::default()
    };
    let (workbench, deck) = (
        sides.0.ask(Method::GET, "/api/crawls", with).await,
        sides.1.ask(Method::GET, "/api/crawls", with).await,
    );
    assert_eq!(status(&workbench, &deck, "Host"), StatusCode::FORBIDDEN);

    assert_eq!(
        (sides.0.ledger.asked().len(), sides.1.ledger.asked().len()),
        before
    );
}

#[tokio::test]
async fn byte_の道は_同じ_byte_と印を返す() {
    let Some(sides) = both().await else { return };
    let image = vec![0x52, 0x49, 0x46, 0x46, 0xff, 0xfe, 0x00, 0x80];
    reply(
        &sides,
        &Reply {
            status: StatusCode::OK,
            headers: vec![
                ("content-type", "image/webp".to_owned()),
                ("content-length", image.len().to_string()),
                ("content-security-policy", "sandbox".to_owned()),
                ("cache-control", "private, max-age=3600".to_owned()),
            ],
            body: image.clone(),
        },
    );
    let signed_in = With {
        cookie: true,
        ..With::default()
    };
    let shot = format!("/api/archives/{ID}/screenshots/after-load");
    let (workbench, workbench_headers) = sides.0.raw(Method::GET, &shot, signed_in).await;
    let (deck, deck_headers) = sides.1.raw(Method::GET, &shot, signed_in).await;
    assert_eq!(deck, workbench);
    assert_eq!(deck.body, image);
    for name in ["content-security-policy", "cache-control", "content-length"] {
        assert_eq!(
            deck_headers.get(name),
            workbench_headers.get(name),
            "{name}"
        );
        assert!(deck_headers.contains_key(name), "{name}");
    }

    // 包んだ WACZ の道は、HEAD も運ぶ。
    reply(
        &sides,
        &Reply {
            status: StatusCode::OK,
            headers: vec![
                ("content-type", "application/wacz".to_owned()),
                (
                    "content-disposition",
                    "attachment; filename=\"crawl.multi.wacz\"".to_owned(),
                ),
            ],
            body: Vec::new(),
        },
    );
    let pack = format!("/api/crawls/{ID}/replay-bundle/wacz?rev=3");
    let (workbench, workbench_headers) = sides.0.raw(Method::HEAD, &pack, signed_in).await;
    let (deck, deck_headers) = sides.1.raw(Method::HEAD, &pack, signed_in).await;
    assert_eq!(deck.status, workbench.status);
    assert_eq!(deck.status, StatusCode::OK);
    assert_eq!(
        deck_headers.get("content-disposition"),
        workbench_headers.get("content-disposition")
    );
    let carried = same_carried(&sides, "HEAD 包んだ WACZ");
    assert_eq!(carried["method"], "HEAD");
}

#[tokio::test]
async fn 上流が_401_なら_どちらも_1_度だけ取り直して送り直す() {
    let Some(sides) = both().await else { return };
    for side in [&sides.0, &sides.1] {
        side.ledger.reject("access-1");
        side.idp.answer(
            StatusCode::OK,
            &serde_json::json!({ "access_token": "access-2" }),
        );
    }
    let signed_in = With {
        cookie: true,
        ..With::default()
    };
    let got = same(&sides, Method::GET, "/api/crawls", signed_in).await;
    assert_eq!(got.status, StatusCode::OK);
    let bearers = |side: &Side| -> Vec<Option<String>> {
        side.ledger
            .asked()
            .iter()
            .map(|asked| asked.header("authorization").map(str::to_owned))
            .collect()
    };
    assert_eq!(bearers(&sides.1), bearers(&sides.0));
    assert_eq!(
        bearers(&sides.1),
        [
            Some("Bearer access-1".to_owned()),
            Some("Bearer access-2".to_owned())
        ]
    );

    // 取り直しを IdP が断れば、どちらも「サインインの期限切れ」。
    for side in [&sides.0, &sides.1] {
        side.ledger.reject("access-2");
        side.idp.answer(
            StatusCode::BAD_REQUEST,
            &serde_json::json!({ "error": "invalid_grant" }),
        );
    }
    let (workbench, deck) = (
        sides.0.ask(Method::GET, "/api/crawls", signed_in).await,
        sides.1.ask(Method::GET, "/api/crawls", signed_in).await,
    );
    assert_eq!(deck.status, workbench.status);
    assert_eq!(deck.status, StatusCode::UNAUTHORIZED);
    for got in [&workbench, &deck] {
        assert_eq!(got.json()["error"], "sign-in expired");
        assert_eq!(got.json()["login"], "/login");
    }
}

#[tokio::test]
async fn wacz_の道は_同じ順で_同じ物を渡す() {
    let Some(sides) = both().await else { return };
    reply(
        &sides,
        &Reply::json(StatusCode::OK, &serde_json::json!({ "url": SIGNED })),
    );
    let page = With {
        cookie: true,
        origin: true,
        ..With::default()
    };
    for (method, target, path) in [
        (
            Method::GET,
            format!("/wacz/{ID}/lines?path=indexes%2Findex.cdx&from=0&count=50"),
            "/lines",
        ),
        (Method::GET, format!("/wacz/{ID}/line?path=a&n=3"), "/line"),
        (
            Method::GET,
            format!("/wacz/{ID}/records?path=a&from=1&count=2"),
            "/records",
        ),
        (
            Method::GET,
            format!("/wacz/{ID}/record?path=a&offset=10&length=20"),
            "/record",
        ),
        (
            Method::POST,
            format!("/wacz/{ID}/validate?locale=en&profile=browserhive"),
            "/validate",
        ),
        (Method::POST, format!("/wacz/{ID}/validate"), "/validate"),
    ] {
        let got = same(&sides, method.clone(), &target, page).await;
        assert_eq!(got.status, StatusCode::OK, "{target}");
        // capture-ledger には、署名を頼む。
        let asked = same_carried(&sides, &target);
        assert_eq!(asked["method"], "POST", "{target}");
        assert_eq!(
            asked["target"],
            format!("/api/archives/{ID}/url"),
            "{target}"
        );
        // 検証の daemon には、同じ道へ、同じ中身を渡す。
        let called = |side: &Side| {
            let called = side
                .validator
                .asked()
                .last()
                .expect("daemon を呼んだ")
                .clone();
            let body: serde_json::Value = serde_json::from_str(&called.body).expect("JSON");
            (called.method, called.target, body)
        };
        assert_eq!(called(&sides.1), called(&sides.0), "{target}");
        assert_eq!(called(&sides.1).1, path, "{target}");
        assert_eq!(called(&sides.1).2["source"]["uri"], SIGNED, "{target}");
    }

    // 壊れた引数は、どちらも、署名をもらう前に 400（同じ句と、同じ名）。
    let before = (sides.0.ledger.asked().len(), sides.1.ledger.asked().len());
    for (method, target) in [
        (Method::GET, format!("/wacz/{ID}/lines?from=0&count=1")),
        (Method::GET, format!("/wacz/{ID}/line?path=a")),
        (Method::POST, format!("/wacz/{ID}/validate?locale=fr")),
        (Method::POST, format!("/wacz/{ID}/validate?profile=strict")),
    ] {
        let (workbench, deck) = (
            sides.0.ask(method.clone(), &target, page).await,
            sides.1.ask(method.clone(), &target, page).await,
        );
        assert_eq!(deck.status, workbench.status, "{target}");
        assert_eq!(deck.status, StatusCode::BAD_REQUEST, "{target}");
        assert_eq!(deck.json(), workbench.json(), "{target}");
    }
    assert_eq!(
        (sides.0.ledger.asked().len(), sides.1.ledger.asked().len()),
        before
    );

    // 見てよい archive でなければ、どちらも daemon まで行かない。
    reply(
        &sides,
        &Reply::json(
            StatusCode::NOT_FOUND,
            &serde_json::json!({ "error": "not found" }),
        ),
    );
    let called = (
        sides.0.validator.asked().len(),
        sides.1.validator.asked().len(),
    );
    let got = same(
        &sides,
        Method::GET,
        &format!("/wacz/{ID}/line?path=a&n=1"),
        page,
    )
    .await;
    assert_eq!(got.status, StatusCode::NOT_FOUND);
    assert_eq!(
        (
            sides.0.validator.asked().len(),
            sides.1.validator.asked().len()
        ),
        called
    );
}

/// わざと違える所のうち、この試験の束で届く物。capture-workbench の今の動きと、この server の動きを、並べて書く
/// （どちらかが変わると、ここで落ちる）。束で届かない物は、file の頭の注のとおり。
#[tokio::test]
async fn わざと違える所() {
    let Some(sides) = both().await else { return };
    let (workbench, deck) = (&sides.0, &sides.1);
    let signed_in = With {
        cookie: true,
        ..With::default()
    };

    // 1. cookie の名（127.0.0.1 の cookie は port をまたいで届くので、分ける）。
    assert!(
        workbench.cookie.starts_with("workbench_session="),
        "{}",
        workbench.cookie
    );
    assert!(deck.cookie.starts_with("deck_session="), "{}", deck.cookie);

    // 2. サインインの道を、裏で叩く形の要求（絵）: workbench は受け、この server は断る。
    let image = With {
        headers: &[("sec-fetch-dest", "image"), ("sec-fetch-mode", "no-cors")],
        ..With::default()
    };
    assert_eq!(
        workbench.ask(Method::GET, "/login", image).await.status,
        StatusCode::FOUND
    );
    assert_eq!(
        deck.ask(Method::GET, "/login", image).await.status,
        StatusCode::FORBIDDEN
    );
    // ブラウザの見出しの無い要求も、この server は断る。
    assert_eq!(
        workbench
            .ask(Method::GET, "/login", With::default())
            .await
            .status,
        StatusCode::FOUND
    );
    assert_eq!(
        deck.ask(Method::GET, "/login", With::default())
            .await
            .status,
        StatusCode::FORBIDDEN
    );

    // 3. 検証を頼む POST: workbench は `Origin` を見ず、この server は、自分のページからの物だけを受ける。
    for side in [workbench, deck] {
        side.ledger.reply(Reply::json(
            StatusCode::OK,
            &serde_json::json!({ "url": SIGNED }),
        ));
    }
    let validate = format!("/wacz/{ID}/validate");
    assert_eq!(
        workbench
            .ask(Method::POST, &validate, signed_in)
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(
        deck.ask(Method::POST, &validate, signed_in).await.status,
        StatusCode::FORBIDDEN
    );

    // 4. 断る時の `Allow`: workbench はいつも GET、この server は、その行き先が受ける method。
    let (_, workbench_headers) = workbench.raw(Method::PUT, "/api/crawls", PAGE).await;
    let (_, deck_headers) = deck.raw(Method::PUT, "/api/crawls", PAGE).await;
    assert_eq!(workbench_headers["allow"], "GET");
    assert_eq!(deck_headers["allow"], "GET, POST");

    // 5. 字の答えの `Cache-Control`: workbench は付けず、この server は、いつも `no-store`（権限で閉じた中身を、
    //    ブラウザの cache に残さない）。
    let (_, workbench_headers) = workbench.raw(Method::GET, "/api/crawls", signed_in).await;
    let (_, deck_headers) = deck.raw(Method::GET, "/api/crawls", signed_in).await;
    assert!(workbench_headers.get("cache-control").is_none());
    assert_eq!(deck_headers["cache-control"], "no-store");

    // 6. byte の道（絵）に、決めた形でない query: workbench は字の道として流し（上流の `sandbox` の印が落ちる）、
    //    この server は断る。
    let odd_shot = format!("/api/archives/{ID}/screenshots/after-load?v=1");
    assert_eq!(workbench.get(&odd_shot).await.status, StatusCode::OK);
    assert_eq!(deck.get(&odd_shot).await.status, StatusCode::BAD_REQUEST);

    // 7. WACZ の道の数: workbench は、負の数も 0 も、検証の daemon へ渡す。この server は、署名をもらう前に断る。
    for target in [
        format!("/wacz/{ID}/line?path=a&n=-1"),
        format!("/wacz/{ID}/lines?path=a&from=0&count=0"),
    ] {
        assert_eq!(
            workbench.get(&target).await.status,
            StatusCode::OK,
            "{target}"
        );
        assert_eq!(
            deck.get(&target).await.status,
            StatusCode::BAD_REQUEST,
            "{target}"
        );
    }

    // 8. 画面の path: capture-workbench は、頭の語が画面の物なら、どの path にも画面を返す（画面の中で、読めない id を
    //    断る）。この server は、画面が読める形の path にだけ返す（id は、英数字と `-`）。
    let page = With {
        cookie: true,
        headers: &NAVIGATE,
        ..With::default()
    };
    assert_eq!(
        workbench.ask(Method::GET, "/crawls/a.b", page).await.status,
        StatusCode::OK
    );
    assert_eq!(
        deck.ask(Method::GET, "/crawls/a.b", page).await.status,
        StatusCode::NOT_FOUND
    );

    // 9. 取り直しで、IdP の側が誤った時（5xx）: workbench はセッションを消す（次も 401）。この server は 502 で答え、
    //    セッションを残す（IdP が戻れば、続けられる）。セッションを壊すので、最後に見る。
    for side in [workbench, deck] {
        side.ledger.reply(Reply::json(
            StatusCode::OK,
            &serde_json::json!({ "ok": true }),
        ));
        side.ledger.reject("access-1");
        side.idp.answer(
            StatusCode::INTERNAL_SERVER_ERROR,
            &serde_json::json!({ "error": "server_error" }),
        );
    }
    assert_eq!(
        workbench.get("/api/crawls").await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        deck.get("/api/crawls").await.status,
        StatusCode::BAD_GATEWAY
    );
    for side in [workbench, deck] {
        side.idp.answer(
            StatusCode::OK,
            &serde_json::json!({ "access_token": "access-2" }),
        );
    }
    assert_eq!(
        workbench.get("/api/crawls").await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(deck.get("/api/crawls").await.status, StatusCode::OK);
}
