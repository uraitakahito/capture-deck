//! server の道と守りの層を、待ち受けずに router を直に呼んで見る。
use axum::body::Body;
use axum::http::{Method, Request, Response, StatusCode, header};
use capture_deck::{CSP, Config, VERSION, app};
use http_body_util::BodyExt;
use tower::ServiceExt;

/// 試験の port。
const PORT: u16 = 7090;
/// この server 宛ての `Host`。
const HOST: &str = "127.0.0.1:7090";

/// `method` と `path` の要求を、`headers` を付けて送る。
async fn send(method: Method, path: &str, headers: &[(&str, &str)]) -> Response<Body> {
    let mut request = Request::builder().method(method).uri(path);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let request = request.body(Body::empty()).expect("要求を組める");
    let config = Config {
        port: PORT,
        auth: None,
        ledger: None,
        validator: None,
    };
    app(&config)
        .oneshot(request)
        .await
        .expect("router は誤りを返さない")
}

/// この server 宛ての GET。
async fn get(path: &str) -> Response<Body> {
    send(Method::GET, path, &[("host", HOST)]).await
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

fn header_of<'a>(response: &'a Response<Body>, name: &str) -> &'a str {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
}

#[tokio::test]
async fn healthz_は_バージョンと画面の種類を返す() {
    let response = get("/healthz").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_of(&response, "content-type"),
        "application/json; charset=utf-8"
    );
    let body: serde_json::Value = serde_json::from_str(&text(response).await).expect("JSON");
    assert_eq!(body["ok"], true);
    assert_eq!(body["version"], VERSION);
    // 試験の build は、画面を build していなければ代わりの物を埋め込む。CI の job web は、build した物を
    // 埋め込んだ事を、環境変数 DECK_EXPECT_WEB で確かめさせる。
    match std::env::var("DECK_EXPECT_WEB") {
        Ok(want) => assert_eq!(body["web"], want.as_str()),
        Err(_) => assert!(matches!(
            body["web"].as_str(),
            Some("built" | "placeholder")
        )),
    }
}

#[tokio::test]
async fn 外の_host_は_どの道でも断る() {
    for path in ["/healthz", "/", "/crawls", "/static/boot.js", "/no/such"] {
        for host in [
            "evil.example",
            "evil.example:7090",
            "127.0.0.1:7080",
            "127.0.0.1",
            "localhost:17090",
        ] {
            let response = send(Method::GET, path, &[("host", host)]).await;
            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{host} {path}");
            assert_eq!(header_of(&response, "x-content-type-options"), "nosniff");
            assert_eq!(
                text(response).await,
                r#"{"error":"not the deck host"}"#,
                "{host} {path}"
            );
        }
    }
}

#[tokio::test]
async fn host_の無い要求は_断る() {
    let response = send(Method::GET, "/healthz", &[]).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn localhost_の名でも_受ける() {
    let response = send(Method::GET, "/healthz", &[("host", "localhost:7090")]).await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn 読む_method_のほかは_断る() {
    // 中継の道（`/api/…`）の method は、中継が自分で決める（`tests/relay.rs`）。
    for method in [Method::POST, Method::PUT, Method::DELETE, Method::PATCH] {
        for path in ["/healthz", "/", "/api", "/static/boot.js"] {
            let response = send(method.clone(), path, &[("host", HOST)]).await;
            assert_eq!(
                response.status(),
                StatusCode::METHOD_NOT_ALLOWED,
                "{method} {path}"
            );
            assert_eq!(header_of(&response, "allow"), "GET, HEAD");
        }
    }
}

#[tokio::test]
async fn head_は_get_と同じ頭で_本文が無い() {
    let got = get("/static/boot.js").await;
    let length = header_of(&got, "content-length").to_owned();
    assert_ne!(length, "");
    let response = send(Method::HEAD, "/static/boot.js", &[("host", HOST)]).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header_of(&response, "content-length"), length);
    assert_eq!(text(response).await, "");
}

#[tokio::test]
async fn gzip_を受ける_head_も_縮めない長さを返す() {
    let got = get("/static/capture_deck_bg.wasm").await;
    let length = header_of(&got, "content-length").to_owned();
    let response = send(
        Method::HEAD,
        "/static/capture_deck_bg.wasm",
        &[("host", HOST), ("accept-encoding", "gzip")],
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header_of(&response, "content-length"), length);
    assert_eq!(header_of(&response, "content-encoding"), "");
    assert_eq!(text(response).await, "");
}

#[tokio::test]
async fn 画面の_path_には_html_を_csp_付きで返す() {
    for path in [
        "/",
        "/crawls",
        "/crawls?view=table",
        "/crawls/5b0c0003-6a1e-4000-8000-000000000003",
        "/start",
        "/archives?url=example.com&complete=yes",
        "/archives/5b0c0003-6a1e-4000-8000-000000000003",
        "/check/5b0c0003-6a1e-4000-8000-000000000003",
        "/check/5b0c0003-6a1e-4000-8000-000000000003/browserhive",
        "/search",
        "/search?view=table&q=%E6%9D%B1%E4%BA%AC+%E5%A4%A9%E6%B0%97",
        "/exemptions",
        "/exemptions/42",
        "/schedules",
        "/links/5b0c0003-6a1e-4000-8000-000000000003",
        "/links/5b0c0003-6a1e-4000-8000-000000000003/42",
        "/changes",
        "/changes/5b0c0003-6a1e-4000-8000-000000000003",
        "/changes/5b0c0003-6a1e-4000-8000-000000000003/5b0c0003-6a1e-4000-8000-000000000004",
        "/history/https%3A%2F%2Fexample.com%2Fa%20b%2F%E6%97%A5%E6%9C%AC%3Fq%3D1",
        "/history/https%3A%2F%2Fexample.com%2F/5b0c0003-6a1e-4000-8000-000000000003",
        "/history/https%3A%2F%2Fexample.com%2F/5b0c0003-6a1e-4000-8000-000000000003/5b0c0003-6a1e-4000-8000-000000000004",
        "/capture-scripts",
        "/capture-scripts/autoscroll@2~c9956819ff:7",
        "/capture-scripts/types/host.d.ts:12",
        "/archive/5b0c0003-6a1e-4000-8000-000000000003",
        "/archive/5b0c0003-6a1e-4000-8000-000000000003/pages%2Fpages.jsonl:12",
        "/archive/5b0c0003-6a1e-4000-8000-000000000003/archive/data.warc.gz",
        "/trace/5b0c0003-6a1e-4000-8000-000000000003/42",
    ] {
        let response = get(path).await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(
            header_of(&response, "content-type"),
            "text/html; charset=utf-8"
        );
        assert_eq!(header_of(&response, "content-security-policy"), CSP);
        assert_eq!(header_of(&response, "cache-control"), "no-store");
        assert_eq!(header_of(&response, "x-content-type-options"), "nosniff");
        assert_eq!(header_of(&response, "referrer-policy"), "no-referrer");
        let body = text(response).await;
        assert!(body.contains(r#"<canvas id="screen">"#), "{path}");
        assert!(body.contains(r#"src="/static/boot.js""#), "{path}");
    }
}

#[tokio::test]
async fn csp_は_外の物と_inline_の_script_を許さない() {
    assert!(CSP.contains("default-src 'none'"));
    assert!(CSP.contains("script-src 'self' 'wasm-unsafe-eval'"));
    assert!(CSP.contains("connect-src 'self'"));
    assert!(CSP.contains("frame-ancestors 'none'"));
    assert!(!CSP.contains("'unsafe-eval'"));
    // `style` 属性だけは許す（eframe が使う）。script には、どの形の inline も許さない。
    assert_eq!(CSP.matches("'unsafe-inline'").count(), 1);
    assert!(CSP.contains("style-src-attr 'unsafe-inline'"));
    assert!(!CSP.contains("http:") && !CSP.contains("https:") && !CSP.contains('*'));
}

#[tokio::test]
async fn 画面が読む物は_型と_etag_を付けて返す() {
    for (path, content_type) in [
        ("/static/app.css", "text/css; charset=utf-8"),
        ("/static/boot.js", "text/javascript; charset=utf-8"),
        ("/static/icon.svg", "image/svg+xml"),
        ("/static/capture_deck.js", "text/javascript; charset=utf-8"),
        ("/static/capture_deck_bg.wasm", "application/wasm"),
        ("/static/licenses.txt", "text/plain; charset=utf-8"),
        ("/sample/fidelity/capture.webp", "image/webp"),
        ("/sample/fidelity/replay.webp", "image/webp"),
        ("/sample/fidelity/diff.webp", "image/webp"),
    ] {
        let response = get(path).await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(header_of(&response, "content-type"), content_type, "{path}");
        assert_eq!(header_of(&response, "cache-control"), "no-cache", "{path}");
        let etag = header_of(&response, "etag").to_owned();
        assert!(
            etag.starts_with('"') && etag.ends_with('"'),
            "{path}: {etag}"
        );
        // HTML でない答えには、CSP を付けない。
        assert_eq!(header_of(&response, "content-security-policy"), "");

        let again = send(
            Method::GET,
            path,
            &[("host", HOST), ("if-none-match", &etag)],
        )
        .await;
        assert_eq!(again.status(), StatusCode::NOT_MODIFIED, "{path}");
        assert_eq!(text(again).await, "");
    }
}

#[tokio::test]
async fn wasm_の頭は_wasm_の印で始まる() {
    let response = get("/static/capture_deck_bg.wasm").await;
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("本文を読める")
        .to_bytes();
    assert_eq!(&bytes[..4], b"\0asm");
}

#[tokio::test]
async fn 知らない_path_は_404() {
    for path in [
        "/no/such",
        "/crawls/",
        "/crawls/a.b",
        "/crawls/a/b",
        "/start/x",
        "/archives/",
        "/check",
        "/check/5b0c0003-6a1e-4000-8000-000000000003/other",
        "/search/",
        "/search/x",
        "/exemptions/",
        "/exemptions/0",
        "/exemptions/x",
        "/exemptions/42/revoke",
        "/schedules/",
        "/schedules/x",
        "/links",
        "/links/",
        "/links/5b0c0003-6a1e-4000-8000-000000000003/x",
        "/links/5b0c0003-6a1e-4000-8000-000000000003/42/more",
        "/changes/",
        "/changes/a.b",
        "/changes/5b0c0003-6a1e-4000-8000-000000000003/a/b",
        "/history",
        "/history/",
        "/history/%zz",
        "/history/https%3A%2F%2Fexample.com%2F/a.b",
        "/history/https://example.com/",
        "/capture-scripts/",
        "/capture-scripts/a.b",
        "/capture-scripts/types/other.d.ts",
        "/archive",
        "/archive/",
        "/archive/a.b",
        "/archive/5b0c0003-6a1e-4000-8000-000000000003/",
        "/archive/5b0c0003-6a1e-4000-8000-000000000003/%zz",
        "/archive/5b0c0003-6a1e-4000-8000-000000000003/a:x",
        "/trace",
        "/trace/5b0c0003-6a1e-4000-8000-000000000003",
        "/trace/5b0c0003-6a1e-4000-8000-000000000003/x",
        "/trace/a.b/42",
        "/static/",
        "/static/no.js",
        "/static/../Cargo.toml",
        "/api",
        "/api/",
        "/login/",
        "/callback/x",
    ] {
        let response = get(path).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
        assert_eq!(text(response).await, r#"{"error":"not found"}"#, "{path}");
    }
}

#[tokio::test]
async fn gzip_を受ける問いには_縮めて返す() {
    let response = send(
        Method::GET,
        "/static/boot.js",
        &[("host", HOST), ("accept-encoding", "gzip")],
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_of(&response, header::CONTENT_ENCODING.as_str()),
        "gzip"
    );
}
