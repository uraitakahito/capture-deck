//! 殻（上の帯と、見せ方の切り替え）と、3 つの見せ方の骨を、部品を名で引いて見る。
#![cfg(not(target_arch = "wasm32"))]

use capture_deck_app::{Answer, App, Ask, Effect, Lang, Refusal, theme};
use capture_deck_core::view::View;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

/// 作り物のデータである事の知らせ。
const SAMPLE_NOTE: &str = "作り物のデータ（まだ capture-ledger につないでいない）";

/// 画面を、試験の枠に載せる。日本語の字は試験の font に無いので、幅は見ない。
fn harness(app: App) -> Harness<'static, App> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .allow_missing_glyphs()
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    // 卓と空間は、動く絵のために描き直しを頼み続ける。決まった回数だけ描く。
    harness.run_steps(3);
    harness
}

fn opened(path: &str, search: &str) -> Harness<'static, App> {
    harness(App::new(Lang::Ja, path, search))
}

#[test]
fn 入口は_卓で開き_名と切り替えを出す() {
    let harness = opened("/", "");
    assert_eq!(harness.state().view(), View::Deck);
    harness.get_by_label("CAPTURE//DECK");
    harness.get_by_label("表");
    harness.get_by_label("卓");
    harness.get_by_label("空間");
    harness.get_by_label(SAMPLE_NOTE);
}

#[test]
fn 卓は_列と計器とコマンドの行を出す() {
    let harness = opened("/crawls", "?view=deck");
    harness.get_by_label("QUEUE");
    harness.get_by_label("GAUGES");
    harness.get_by_label("deck>");
    // 走っているクロールの様子（見出し）。
    harness.get_by_label("走行中");
    harness.get_by_label("取れたページ");
    // クロールの列には、host だけを出す。
    harness.get_by_label("news.example.jp");
    harness.get_by_label("docs.example.org");
}

#[test]
fn 表は_一覧と_選んだクロールの様子を出す() {
    let mut harness = opened("/crawls", "?view=table");
    harness.get_by_label("DETAIL / 7c1e0a42");
    harness.get_by_label("docs.example.org/guide/");
    harness.get_by_label("取れなかったページ");
    harness.get_by_label(SAMPLE_NOTE);

    // 行の id を押すと、右の枠がそのクロールに替わる。
    harness.get_by_label("7c1e09f1").click();
    harness.run_steps(3);
    harness.get_by_label("DETAIL / 7c1e09f1");
    assert!(harness.query_by_label("DETAIL / 7c1e0a42").is_none());
    // 走っていないクロールには、ページの並びを出さない。
    assert!(harness.query_by_label("取れなかったページ").is_none());
}

#[test]
fn 空間は_四隅の札を出す() {
    let harness = opened("/crawls", "?view=space");
    harness.get_by_label("CRAWL 7c1e0a42");
    harness.get_by_label("news.example.jp");
    harness.get_by_label(SAMPLE_NOTE);
}

#[test]
fn url_の引数の見せ方で開く() {
    for (search, view, mark) in [
        ("?view=table", View::Table, "DETAIL / 7c1e0a42"),
        ("?view=deck", View::Deck, "GAUGES"),
        ("?view=space", View::Space, "CRAWL 7c1e0a42"),
        // 知らない名は、既定の見せ方で開く。
        ("?view=4d", View::Deck, "GAUGES"),
    ] {
        let harness = opened("/crawls", search);
        assert_eq!(harness.state().view(), view, "{search}");
        harness.get_by_label(mark);
    }
}

#[test]
fn 切り替えを押すと_見せ方が替わり_url_を書き替える頼みを積む() {
    let mut harness = opened("/crawls", "");
    assert_eq!(harness.state_mut().take_effects(), []);

    harness.get_by_label("表").click();
    harness.run_steps(3);
    assert_eq!(harness.state().view(), View::Table);
    harness.get_by_label("DETAIL / 7c1e0a42");
    assert_eq!(
        harness.state_mut().take_effects(),
        [Effect::Url("/crawls?view=table".to_owned())]
    );

    harness.get_by_label("空間").click();
    harness.run_steps(3);
    assert_eq!(harness.state().view(), View::Space);
    assert_eq!(
        harness.state_mut().take_effects(),
        [Effect::Url("/crawls?view=space".to_owned())]
    );
}

#[test]
fn 見せ方の色の組を_初めの絵から当てる() {
    for (search, view) in [
        ("?view=table", View::Table),
        ("?view=deck", View::Deck),
        ("?view=space", View::Space),
    ] {
        let harness = opened("/crawls", search);
        let visuals = harness.ctx.global_style().visuals.clone();
        let palette = theme::of(view);
        assert_eq!(visuals.panel_fill, palette.bg, "{search}");
        assert_eq!(visuals.override_text_color, Some(palette.fg), "{search}");
    }
}

#[test]
fn 切り替えると_色の組も替わる() {
    let mut harness = opened("/crawls", "?view=deck");
    harness.get_by_label("空間").click();
    harness.run_steps(3);
    let fill = harness.ctx.global_style().visuals.panel_fill;
    assert_eq!(fill, theme::of(View::Space).bg);
}

#[test]
fn ライセンスの_link_は_許しの文の一覧を_新しいタブで開く頼みを積む() {
    let mut harness = opened("/crawls", "?view=table");
    harness.get_by_label("ライセンス").click();
    harness.run_steps(3);
    assert_eq!(
        harness.state_mut().take_effects(),
        [Effect::Open("/static/licenses.txt".to_owned())]
    );
}

#[test]
fn 同じ見せ方を押しても_何も頼まない() {
    let mut harness = opened("/crawls", "?view=deck");
    harness.get_by_label("卓").click();
    harness.run_steps(3);
    assert_eq!(harness.state().view(), View::Deck);
    assert_eq!(harness.state_mut().take_effects(), []);
}

#[test]
fn 英語では_英語の字を出す() {
    let harness = harness(App::new(Lang::En, "/", "?view=table"));
    harness.get_by_label("Table");
    harness.get_by_label("Deck");
    harness.get_by_label("Space");
    harness.get_by_label("Sample data (not connected to capture-ledger yet)");
    harness.get_by_label("Pages that failed");
}

#[test]
fn 知らない_path_は_画面が無いと知らせる() {
    let harness = opened("/no/such", "");
    harness.get_by_label("この URL の画面はありません。");
    assert_eq!(harness.state().status()["screen"], "lost");
}

#[test]
fn 様子は_画面と見せ方の名を持つ() {
    let harness = opened("/crawls", "?view=table");
    let status = harness.state().status();
    assert_eq!(status["screen"], "crawls");
    assert_eq!(status["view"], "table");
}

/// サインインしている人の `/healthz` の答え。
const SIGNED_IN: &str = r#"{"ok":true,"signIn":"on","signedIn":{"user":"alice","groups":["acme"]},"writeLimit":1048576}"#;

/// capture-ledger のクロールの一覧の答え（作り物。画面が読まない欄も持つ）。
fn crawls_json(count: usize) -> String {
    let crawls: Vec<_> = (0..count)
        .map(|at| {
            serde_json::json!({
                "crawlId": format!("{at:08x}-6a1e-4000-8000-000000000003"),
                "seeds": [format!("https://example.com/site-{at}/")],
                "state": if at == 0 { "running" } else { "succeeded" },
                "maxDepth": 2,
                "pagesCaptured": 10 + at,
                "pagesFailed": 0,
                "pagesDiscovered": 40,
                "startedAt": "2026-12-27T00:13:05.123Z",
                "requestedByName": "alice",
            })
        })
        .collect();
    serde_json::json!({ "crawls": crawls }).to_string()
}

#[test]
fn サインインの設定が無い_server_では_作り物のデータのまま() {
    let mut app = App::new(Lang::Ja, "/crawls", "");
    assert_eq!(app.status()["session"], "checking");
    app.tell(Answer::Health(Ok(
        r#"{"ok":true,"signIn":"off","signedIn":null}"#.to_owned(),
    )));
    assert_eq!(app.take_effects(), []);
    assert_eq!(app.status()["session"], "off");
    assert_eq!(app.status()["data"], "sample");
    harness(app).get_by_label(SAMPLE_NOTE);
}

#[test]
fn サインインしていれば_名を出し_クロールの一覧を訊いて_本物に替える() {
    let mut app = App::new(Lang::Ja, "/crawls", "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    assert_eq!(app.take_effects(), [Effect::Ask(Ask::Crawls)]);
    assert_eq!(app.status()["session"], "in");
    // 一覧が届くまでは、作り物のデータ。
    assert_eq!(app.status()["data"], "sample");

    app.tell(Answer::Crawls(Ok(crawls_json(3))));
    assert_eq!(app.take_effects(), []);
    assert_eq!(app.status()["data"], "live");
    assert_eq!(app.status()["crawls"], "3");

    let harness = harness(app);
    harness.get_by_label("alice");
    harness.get_by_label("acme");
    harness.get_by_label("サインアウト");
    harness.get_by_label("capture-ledger のクロール 3 件（ページは、まだ読んでいない）");
    harness.get_by_label("DETAIL / 00000000");
    assert!(harness.query_by_label(SAMPLE_NOTE).is_none());
}

#[test]
fn 本物のデータは_どの見せ方でも描ける_クロールが_0_件でも() {
    for count in [0, 1, 40] {
        for search in ["?view=table", "?view=deck", "?view=space"] {
            let mut app = App::new(Lang::Ja, "/crawls", search);
            app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
            app.tell(Answer::Crawls(Ok(crawls_json(count))));
            let harness = harness(app);
            assert_eq!(
                harness.state().status()["crawls"],
                count.to_string(),
                "{search}"
            );
            harness.get_by_label(&format!(
                "capture-ledger のクロール {count} 件（ページは、まだ読んでいない）"
            ));
        }
    }
}

#[test]
fn サインアウトを押すと_logout_へ移る頼みを積む() {
    let mut app = App::new(Lang::Ja, "/crawls", "");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.take_effects();
    let mut harness = harness(app);
    harness.get_by_label("サインアウト").click();
    harness.run_steps(3);
    assert_eq!(
        harness.state_mut().take_effects(),
        [Effect::Go("/logout".to_owned())]
    );
}

/// server が、セッションが無い・取り直せない時に返す断り（`login` の欄を持つ）。
fn signed_out() -> Refusal {
    Refusal::Status {
        status: 401,
        body: r#"{"error":"sign-in expired","login":"/login"}"#.to_owned(),
    }
}

#[test]
fn サインインが切れていれば_今の画面を戻り先にして_サインインへ移る() {
    // 設定は在るのに、誰でもない（セッションが切れた）。
    let mut app = App::new(Lang::Ja, "/crawls", "?view=table");
    app.tell(Answer::Health(Ok(
        r#"{"ok":true,"signIn":"on","signedIn":null}"#.to_owned(),
    )));
    let go = [Effect::Go(
        "/login?back=%2Fcrawls%3Fview%3Dtable".to_owned(),
    )];
    assert_eq!(app.take_effects(), go);

    // 一覧を訊いたら、server が「サインインへ」と言った。
    let mut app = App::new(Lang::Ja, "/crawls", "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.take_effects();
    app.tell(Answer::Crawls(Err(signed_out())));
    assert_eq!(app.take_effects(), go);

    // 1 度のページの読み込みで、移るのは 1 度まで。2 度目は、移らずに訳を出す。
    app.tell(Answer::Crawls(Err(signed_out())));
    assert_eq!(app.take_effects(), []);
    harness(app).get_by_label("サインインが切れた");
}

#[test]
fn capture_ledger_自身の_401_では_サインインへ移らず_訳を出す() {
    // 取り直した token も断られた（capture-ledger が、この画面の client を受けない設定、など）。本文に login が無い。
    // ここでサインインへ移ると、IdP はサインイン済みなので、人の手無しに回り続ける。
    let mut app = App::new(Lang::Ja, "/crawls", "");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.take_effects();
    app.tell(Answer::Crawls(Err(Refusal::Status {
        status: 401,
        body: r#"{"error":"unauthenticated"}"#.to_owned(),
    })));
    assert_eq!(app.take_effects(), []);
    assert_eq!(app.status()["session"], "in");
    assert_eq!(app.status()["data"], "sample");
    harness(app).get_by_label("server が 401 で答えた");
}

#[test]
fn server_に訊けない時は_訳を出し_前のデータを残す() {
    let mut app = App::new(Lang::Ja, "/crawls", "");
    app.tell(Answer::Health(Err(Refusal::Unreachable)));
    assert_eq!(app.take_effects(), []);
    assert_eq!(app.status()["session"], "unknown");
    harness(app).get_by_label("server に届かない");

    let mut app = App::new(Lang::Ja, "/crawls", "");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(2))));
    app.tell(Answer::Crawls(Err(Refusal::Status {
        status: 502,
        body: r#"{"error":"ledger unreachable"}"#.to_owned(),
    })));
    assert_eq!(app.status()["data"], "live");
    assert_eq!(app.status()["crawls"], "2");
    harness(app).get_by_label("server が 502 で答えた");

    // 読めない答え（どの欄かを言う）。
    let mut app = App::new(Lang::Ja, "/crawls", "");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(
        r#"{"crawls":[{"crawlId":7}]}"#.to_owned()
    )));
    assert_eq!(app.status()["data"], "sample");
    harness(app).get_by_label("server の答えを読めない（crawls[0].crawlId）");

    // /healthz を読めない時も、様子は「分からない」になる（確かめ中のまま残らない）。
    let mut app = App::new(Lang::Ja, "/crawls", "");
    app.tell(Answer::Health(Ok("<html>".to_owned())));
    assert_eq!(app.status()["session"], "unknown");
    harness(app).get_by_label("server の答えを読めない（healthz）");
}
