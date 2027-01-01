//! 殻（上の帯と、見せ方の切り替え）と、3 つの見せ方の骨を、部品を名で引いて見る。
#![cfg(not(target_arch = "wasm32"))]

use capture_deck_app::{
    Answer, App, Ask, Bitmap, CHECK_DELAY, CRAWLS_PACE_BUSY, CRAWLS_PACE_IDLE, Calendar, Effect,
    FIDELITY_PACE, FIDELITY_TRIES, LINKS_PACE, Lang, ROWS_PAGE, Refusal, Topic, Unopened, theme,
};
use capture_deck_core::archives::{Complete, Conditions};
use capture_deck_core::command::{Form, Preset};
use capture_deck_core::effect::{LIT_SECONDS, PULSE_PACE};
use capture_deck_core::schedules::Action;
use capture_deck_core::screen::Profile;
use capture_deck_core::sound::Sound;
use capture_deck_core::view::View;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

/// 積んだ頼みを、取り出す。**予定の、間を置いた読み（[`Topic::Schedules`]）は、除く**: サインインしている間は、どの画面
/// でも、時計が、予定を読む（定期実行の帯と、タブの数のため）。ほかの物を見る試験は、それを数えない。予定の読みを見る試験は、
/// [`schedule_asks`] を使う。アーカイブの画面が、一緒に読む、再生の確かめ
/// （[`Topic::FidelityStatus`]・[`Topic::Fidelity`]）も、同じ訳で除く（見る試験は [`fidelity_asks`]・[`compared_asks`]）。
fn taken(app: &mut App) -> Vec<Effect> {
    app.take_effects()
        .into_iter()
        .filter(|effect| {
            !matches!(
                effect,
                Effect::Ask(Ask::Read {
                    topic: Topic::Schedules | Topic::FidelityStatus | Topic::Fidelity,
                    ..
                })
            )
        })
        .collect()
}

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
    harness.get_by_label("ダッシュボード");
    harness.get_by_label("3D");
    harness.get_by_label(SAMPLE_NOTE);
}

#[test]
fn 卓は_列と計器とコマンドの行を出す() {
    let harness = opened("/crawls", "?view=deck");
    harness.get_by_label("QUEUE");
    harness.get_by_label("GAUGES / 7c1e0a42");
    harness.get_by_label("FEED");
    harness.get_by_label("出来事は、まだ無い");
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

    // 行の id を押すと、下の枠がそのクロールに替わる。
    harness.get_by_label("7c1e09f1").click();
    harness.run_steps(3);
    harness.get_by_label("DETAIL / 7c1e09f1");
    assert!(harness.query_by_label("DETAIL / 7c1e0a42").is_none());
    // 走っていないクロールには、ページの並びを出さない。
    assert!(harness.query_by_label("取れなかったページ").is_none());
}

#[test]
fn 表の済んだクロールは_色の字でなく_印と字で出す() {
    let mut harness = opened("/crawls", "?view=table");
    // 作り物のデータの一覧: 済んだ物（完走 4 つ・このページだけ 1 つ）の頭に、印が 1 つずつ。走行中・完走・取れずあり・
    // 失敗（気を付ける・落ちた）には、印を付けない。様子の欄は走っているクロールなので、印は無い。
    assert_eq!(harness.query_all_by_label("●").count(), 5);
    // 印は、状態の字と別のラベル（字のラベルで引ける）。
    harness.get_by_label("このページだけ");
    harness.get_by_label("完走・取れずあり");
    harness.get_by_label("失敗");

    // 済んだクロールを選ぶと、様子の欄の状態の字にも、印が付く。
    harness.get_by_label("7c1e09f1").click();
    harness.run_steps(3);
    assert_eq!(harness.query_all_by_label("●").count(), 6);
}

#[test]
fn 進みの棒の字は_棒の外のラベルに出す() {
    // 走っているクロールの様子（32 / 121）。字は棒の上に描かず、棒の右のラベルにする（塗りの上でも、塗っていない所の
    // 上でも、字が消えない）。
    let harness = opened("/crawls", "?view=table");
    // 同じ字は、一覧の「ページ」の列にも出る。棒の字も、ふつうのラベル（棒に名を付けた物でない）である事を見る。
    let roles: Vec<_> = harness
        .query_all_by_label("32 / 121")
        .map(|node| node.accesskit_node().role())
        .collect();
    assert_eq!(
        roles,
        [egui::accesskit::Role::Label, egui::accesskit::Role::Label]
    );
    // 棒は、字の名を持たない。
    let bar = harness.get_by_role(egui::accesskit::Role::ProgressIndicator);
    assert_eq!(bar.accesskit_node().label(), None);
}

#[test]
fn 進みの棒は_数が長くても_字が欄に収まり_棒も残る() {
    // 作り物のデータの数（32 / 121）より長い数。字は右から置き、残りの幅を棒にするので、字が長いほど棒が短くなる。
    // 字の右の端と棒の左の端が、短い数の時と同じ所（様子の欄の内の端）に留まり（欄の外へ押し出されない）、棒と
    // 字が重ならず、棒の長さが読める幅で残る事を見る。
    // 同じ字は、上の一覧の「ページ」の列にも出るので、棒と同じ高さの物を選ぶ。
    let beside = |harness: &Harness<'static, App>, said: &str| {
        let bar = harness
            .get_by_role(egui::accesskit::Role::ProgressIndicator)
            .rect();
        let label = harness
            .query_all_by_label(said)
            .map(|node| node.rect())
            .find(|rect| (rect.center().y - bar.center().y).abs() < bar.height())
            .unwrap_or_else(|| panic!("{said}: 棒の右に字が無い"));
        (bar, label)
    };
    let (short_bar, short_label) = beside(&opened("/crawls", "?view=table"), "32 / 121");
    for (captured, failed, discovered, said) in [
        (1200, 4, 5430, "1204 / 5430"),
        (123_456, 0, 654_321, "123456 / 654321"),
    ] {
        let mut app = App::new(Lang::Ja, "/crawls", "?view=table");
        app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
        let crawls = serde_json::json!({ "crawls": [{
            "crawlId": "00000000-6a1e-4000-8000-000000000003",
            "seeds": ["https://site-0.example.com/"],
            "state": "running",
            "maxDepth": 2,
            "pagesCaptured": captured,
            "pagesFailed": failed,
            "pagesDiscovered": discovered,
            "startedAt": "2026-12-27T00:13:05.123Z",
            "requestedByName": "bob",
        }]});
        app.tell(Answer::Crawls(Ok(crawls.to_string())));
        let (bar, label) = beside(&harness(app), said);
        assert!(
            (label.max.x - short_label.max.x).abs() <= 0.5,
            "{said}: 字が欄の右へ押し出された: {label:?} / {short_label:?}"
        );
        assert!(
            (bar.min.x - short_bar.min.x).abs() <= 0.5,
            "{said}: 棒の左の端が動いた（字が左へはみ出した）: {bar:?} / {short_bar:?}"
        );
        assert!(
            bar.max.x <= label.min.x,
            "{said}: 棒と字が重なった: {bar:?} / {label:?}"
        );
        assert!(bar.width() >= 100.0, "{said}: 棒が潰れた: {bar:?}");
    }
}

#[test]
fn 空間は_四隅のカードを出す() {
    let harness = opened("/crawls", "?view=space");
    harness.get_by_label("CRAWL 7c1e0a42");
    harness.get_by_label("news.example.jp");
    harness.get_by_label(SAMPLE_NOTE);
}

#[test]
fn url_の引数の見せ方で開く() {
    for (search, view, mark) in [
        ("?view=table", View::Table, "DETAIL / 7c1e0a42"),
        ("?view=deck", View::Deck, "GAUGES / 7c1e0a42"),
        ("?view=space", View::Space, "CRAWL 7c1e0a42"),
        // 知らない名は、既定の見せ方で開く。
        ("?view=4d", View::Deck, "GAUGES / 7c1e0a42"),
    ] {
        let harness = opened("/crawls", search);
        assert_eq!(harness.state().view(), view, "{search}");
        harness.get_by_label(mark);
    }
}

#[test]
fn 切り替えを押すと_見せ方が替わり_url_を書き替える頼みを積む() {
    let mut harness = opened("/crawls", "");
    assert_eq!(taken(harness.state_mut()), []);

    harness.get_by_label("表").click();
    harness.run_steps(3);
    assert_eq!(harness.state().view(), View::Table);
    harness.get_by_label("DETAIL / 7c1e0a42");
    assert_eq!(
        taken(harness.state_mut()),
        [Effect::Url("/crawls?view=table".to_owned())]
    );

    harness.get_by_label("3D").click();
    harness.run_steps(3);
    assert_eq!(harness.state().view(), View::Space);
    assert_eq!(
        taken(harness.state_mut()),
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
    harness.get_by_label("3D").click();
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
        taken(harness.state_mut()),
        [Effect::Open("/static/licenses.txt".to_owned())]
    );
}

#[test]
fn 同じ見せ方を押しても_何も頼まない() {
    let mut harness = opened("/crawls", "?view=deck");
    harness.get_by_label("ダッシュボード").click();
    harness.run_steps(3);
    assert_eq!(harness.state().view(), View::Deck);
    assert_eq!(taken(harness.state_mut()), []);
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
                "seeds": [format!("https://site-{at}.example.com/")],
                "state": if at == 0 { "running" } else { "succeeded" },
                "maxDepth": 2,
                "pagesCaptured": 10 + at,
                "pagesFailed": 0,
                "pagesDiscovered": 40,
                "startedAt": "2026-12-27T00:13:05.123Z",
                // 始めた人は、サインインしている人（alice）と、別の名にする（表の一覧にも、名が出る）。
                "requestedByName": "bob",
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
    assert_eq!(taken(&mut app), []);
    assert_eq!(app.status()["session"], "off");
    assert_eq!(app.status()["data"], "sample");
    harness(app).get_by_label(SAMPLE_NOTE);
}

#[test]
fn サインインしていれば_名を出し_クロールの一覧を訊いて_本物に替える() {
    let mut app = App::new(Lang::Ja, "/crawls", "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    assert_eq!(
        taken(&mut app),
        [Effect::Ask(Ask::Crawls), Effect::Ask(Ask::Me)]
    );
    assert_eq!(app.status()["session"], "in");
    // 一覧が届くまでは、作り物のデータ。
    assert_eq!(app.status()["data"], "sample");

    app.tell(Answer::Crawls(Ok(crawls_json(3))));
    assert_eq!(taken(&mut app), []);
    assert_eq!(app.status()["data"], "live");
    assert_eq!(app.status()["crawls"], "3");

    let mut harness = harness(app);
    // 名乗りは、右の端の 1 つの選び。開くと、組と、サインアウトが在る。
    assert!(harness.query_by_label("サインアウト").is_none());
    harness.get_by_label("alice ▾").click();
    harness.run_steps(3);
    harness.get_by_label("acme");
    harness.get_by_label("サインアウト");
    harness.get_by_label("ライセンス");
    harness.get_by_label("capture-ledger のクロール 3 件");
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
            harness.get_by_label(&format!("capture-ledger のクロール {count} 件"));
        }
    }
}

#[test]
fn サインアウトを押すと_logout_へ移る頼みを積む() {
    let mut app = App::new(Lang::Ja, "/crawls", "");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    taken(&mut app);
    let mut harness = harness(app);
    harness.get_by_label("alice ▾").click();
    harness.run_steps(3);
    harness.get_by_label("サインアウト").click();
    harness.run_steps(3);
    assert_eq!(
        taken(harness.state_mut()),
        [Effect::Go("/logout".to_owned())]
    );
    // 選びは、押した後に閉じる。
    assert!(harness.query_by_label("サインアウト").is_none());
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
    assert_eq!(taken(&mut app), go);

    // 一覧を訊いたら、server が「サインインへ」と言った。
    let mut app = App::new(Lang::Ja, "/crawls", "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    taken(&mut app);
    app.tell(Answer::Crawls(Err(signed_out())));
    assert_eq!(taken(&mut app), go);

    // 1 度のページの読み込みで、移るのは 1 度まで。2 度目は、移らずに訳を出す。
    app.tell(Answer::Crawls(Err(signed_out())));
    assert_eq!(taken(&mut app), []);
    harness(app).get_by_label("サインインが切れた");
}

#[test]
fn capture_ledger_自身の_401_では_サインインへ移らず_訳を出す() {
    // 取り直した token も断られた（capture-ledger が、この画面の client を受けない設定、など）。本文に login が無い。
    // ここでサインインへ移ると、IdP はサインイン済みなので、人の手無しに回り続ける。
    let mut app = App::new(Lang::Ja, "/crawls", "");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    taken(&mut app);
    app.tell(Answer::Crawls(Err(Refusal::Status {
        status: 401,
        body: r#"{"error":"unauthenticated"}"#.to_owned(),
    })));
    assert_eq!(taken(&mut app), []);
    assert_eq!(app.status()["session"], "in");
    assert_eq!(app.status()["data"], "sample");
    harness(app).get_by_label("server が 401 で答えた");
}

#[test]
fn server_に訊けない時は_訳を出し_前のデータを残す() {
    let mut app = App::new(Lang::Ja, "/crawls", "");
    app.tell(Answer::Health(Err(Refusal::Unreachable)));
    assert_eq!(taken(&mut app), []);
    assert_eq!(app.status()["session"], "unknown");
    harness(app).get_by_label("server に届かない（か、答えが来ない）");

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

/// [`crawls_json`] の、`at` 番目のクロールの id の全体。
fn crawl_key(at: usize) -> String {
    format!("{at:08x}-6a1e-4000-8000-000000000003")
}

/// capture-ledger のリンクの構成の答え（作り物）。起点と、その下に `children` 枚。
fn links_json(children: usize) -> String {
    let mut pages = vec![serde_json::json!({
        "id": "p0", "parent": null, "depth": 0, "url": "https://example.com/", "state": "captured", "reason": null,
    })];
    for at in 0..children {
        pages.push(serde_json::json!({
            "id": format!("p{}", at + 1),
            "parent": "p0",
            "depth": 1,
            "url": format!("https://example.com/page-{at}"),
            "state": if at % 2 == 0 { "captured" } else { "pending" },
            "reason": null,
        }));
    }
    serde_json::json!({ "pages": pages, "cross": [], "summary": null }).to_string()
}

/// サインインして、クロールの一覧（`count` 件。頭が走っている）を受けた画面。積んだ頼みは、取り出してある。
fn watching(count: usize) -> App {
    let mut app = App::new(Lang::Ja, "/crawls", "?view=deck");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(count))));
    taken(&mut app);
    app
}

/// クロールの一覧の答えの、`at` 番目のクロールを、終わった物にする。
fn ended(json: &str, at: usize) -> String {
    let mut body: serde_json::Value = serde_json::from_str(json).unwrap();
    body["crawls"][at]["state"] = serde_json::json!("succeeded");
    body["crawls"][at]["stopReason"] = serde_json::json!("completed");
    body.to_string()
}

#[test]
fn サインインしていない間は_訊き直さない() {
    // 確かめ中・サインインの設定が無い・server に訊けない。
    let mut app = App::new(Lang::Ja, "/crawls", "");
    assert_eq!(app.tick(100.0), None);
    app.tell(Answer::Health(Ok(
        r#"{"ok":true,"signIn":"off","signedIn":null}"#.to_owned(),
    )));
    assert_eq!(app.tick(200.0), None);
    assert_eq!(taken(&mut app), []);

    // サインインへ移る所。
    let mut app = watching(1);
    app.tell(Answer::Crawls(Err(signed_out())));
    taken(&mut app);
    assert_eq!(app.tick(300.0), None);
    assert_eq!(taken(&mut app), []);
}

#[test]
fn クロールの一覧は_走っている物が在れば_2_秒_無ければ_30_秒で訊き直す() {
    // 頭が走っている。
    let mut app = watching(2);
    let links = Effect::Ask(Ask::Links(crawl_key(0)));
    // 初めの時: 見ているクロールのリンクの構成を訊く。一覧は、まだ間が空いていない。
    assert_eq!(app.tick(0.5), Some(CRAWLS_PACE_BUSY - 0.5));
    assert_eq!(taken(&mut app), std::slice::from_ref(&links));
    assert_eq!(app.tick(1.9), Some(CRAWLS_PACE_BUSY - 1.9));
    assert_eq!(taken(&mut app), []);
    // 2 秒たった: 一覧を訊く。答えを待つ間は、重ねて訊かない。
    // （ここから先の時計の答えには、予定の読みが起こす時（答えを待つ長さの上限）も混ざる。クロールの一覧の時が、
    // いちばん早い所だけ、時計の答えを比べ、ほかは、訊いた頼みで見る。）
    app.tick(2.0);
    assert_eq!(taken(&mut app), [Effect::Ask(Ask::Crawls)]);
    app.tick(9.0);
    assert_eq!(taken(&mut app), []);

    // 走っている物が無くなった: 次は、訊いてから 30 秒の後。
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(2), 0))));
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(links_json(2)),
    });
    app.tick(9.0);
    // （この時、リンクの構成も、終わりの形を取るために、もう 1 度だけ訊いている。下の試験で見る。）
    assert_eq!(taken(&mut app), [links]);
    assert_eq!(app.tick(31.9), Some(2.0 + CRAWLS_PACE_IDLE - 31.9));
    assert_eq!(taken(&mut app), []);
    app.tick(32.0);
    assert_eq!(taken(&mut app), [Effect::Ask(Ask::Crawls)]);

    // 訊けなかった時も、間を置いて訊き直す（走っている物は無いので、30 秒の後）。
    app.tell(Answer::Crawls(Err(Refusal::Unreachable)));
    app.tick(61.9);
    assert_eq!(taken(&mut app), []);
    app.tick(62.0);
    assert_eq!(taken(&mut app), [Effect::Ask(Ask::Crawls)]);
}

#[test]
fn リンクの構成は_走っている間は_5_秒で訊き直し_終わったら_もう_1_度だけ訊く() {
    let mut app = watching(1);
    let links = [Effect::Ask(Ask::Links(crawl_key(0)))];
    app.tick(1.0);
    assert_eq!(taken(&mut app), links);
    assert_eq!(app.status()["pages"], "0");
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(links_json(4)),
    });
    assert_eq!(app.status()["pages"], "5");

    // 走っている間: 前に訊いてから 5 秒の後。
    app.tick(1.0 + LINKS_PACE - 0.1);
    assert!(!taken(&mut app).contains(&links[0]));
    app.tick(1.0 + LINKS_PACE);
    assert!(taken(&mut app).contains(&links[0]));
    // 答えを待つ間は、重ねて訊かない。
    app.tick(1.0 + LINKS_PACE * 3.0);
    assert!(!taken(&mut app).contains(&links[0]));
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(links_json(6)),
    });
    assert_eq!(app.status()["pages"], "7");

    // クロールが終わった: 走っていた時に訊いた形のままなので、もう 1 度だけ訊く。
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
    assert_eq!(app.status()["pages"], "7");
    app.tick(100.0);
    assert!(taken(&mut app).contains(&links[0]));
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(links_json(8)),
    });
    assert_eq!(app.status()["pages"], "9");
    // 終わった後の形を読めた: もう訊かない。
    for now in [200.0, 300.0, 400.0] {
        app.tick(now);
        assert!(!taken(&mut app).contains(&links[0]), "{now}");
        app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
    }
}

#[test]
fn 見るクロールが替わったら_前のページを捨て_新しいクロールを訊く_前の答えは捨てる() {
    let mut app = watching(1);
    app.tick(1.0);
    taken(&mut app);
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(links_json(4)),
    });
    assert_eq!(app.status()["pages"], "5");

    // 新しいクロールが、一覧の頭に来た（id が違う）。
    let mut body: serde_json::Value = serde_json::from_str(&crawls_json(1)).unwrap();
    let newer = "aaaaaaaa-6a1e-4000-8000-000000000003";
    body["crawls"][0]["crawlId"] = serde_json::json!(newer);
    app.tell(Answer::Crawls(Ok(body.to_string())));
    assert_eq!(app.status()["pages"], "0");
    // 新しいクロールを、間を待たずに、すぐ訊く。
    app.tick(1.5);
    assert_eq!(taken(&mut app), [Effect::Ask(Ask::Links(newer.to_owned()))]);
    // 前のクロールの答えが、後から届いた: 捨てる。
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(links_json(9)),
    });
    assert_eq!(app.status()["pages"], "0");
    app.tell(Answer::Links {
        crawl: newer.to_owned(),
        result: Ok(links_json(2)),
    });
    assert_eq!(app.status()["pages"], "3");
    harness(app).get_by_label("capture-ledger のクロール 1 件・見ているクロールのページ 3 枚");
}

#[test]
fn リンクの構成を訊けない時は_訳を出し_前のページを残して_訊き直す() {
    let mut app = watching(1);
    let links = Effect::Ask(Ask::Links(crawl_key(0)));
    app.tick(1.0);
    taken(&mut app);
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(links_json(4)),
    });
    app.tick(1.0 + LINKS_PACE);
    taken(&mut app);
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(r#"{"pages":[{"id":"p0"}]}"#.to_owned()),
    });
    assert_eq!(app.status()["pages"], "5");
    app.tick(1.0 + LINKS_PACE * 2.0);
    assert!(taken(&mut app).contains(&links));
    // サインインが切れた、と server が言えば、サインインへ移る。
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Err(signed_out()),
    });
    assert_eq!(
        taken(&mut app),
        [Effect::Go("/login?back=%2Fcrawls%3Fview%3Ddeck".to_owned())]
    );
    harness(app);

    // 読めない答えの訳は、上の帯に出る。
    let mut app = watching(1);
    app.tick(1.0);
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(r#"{"pages":[{"id":"p0"}]}"#.to_owned()),
    });
    harness(app).get_by_label("server の答えを読めない（links.pages[0].depth）");
}

#[test]
fn 訊けない形の_id_のクロールは_リンクの構成を訊かない() {
    let mut app = App::new(Lang::Ja, "/crawls", "?view=deck");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    let mut body: serde_json::Value = serde_json::from_str(&crawls_json(1)).unwrap();
    body["crawls"][0]["crawlId"] = serde_json::json!("../../healthz");
    app.tell(Answer::Crawls(Ok(body.to_string())));
    taken(&mut app);
    app.tick(1.0);
    assert_eq!(taken(&mut app), []);
}

#[test]
fn 本物のページは_卓と空間に描ける_千を超えても() {
    // リンクの構成を描くのは、卓と空間（表は、ページの表を、別に読む）。
    for search in ["?view=deck", "?view=space"] {
        let mut app = App::new(Lang::Ja, "/crawls", search);
        app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
        app.tell(Answer::Crawls(Ok(crawls_json(3))));
        app.tick(1.0);
        app.tell(Answer::Links {
            crawl: crawl_key(0),
            result: Ok(links_json(1500)),
        });
        let harness = harness(app);
        assert_eq!(harness.state().status()["pages"], "1501", "{search}");
    }
}

#[test]
fn 終わった後の形を読めるまでは_リンクの構成を訊き直す() {
    let mut app = watching(1);
    let links = Effect::Ask(Ask::Links(crawl_key(0)));
    app.tick(1.0);
    taken(&mut app);
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(links_json(4)),
    });
    // クロールが終わった。終わった後の形を訊いたが、届かなかった。
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
    app.tick(10.0);
    assert!(taken(&mut app).contains(&links));
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Err(Refusal::Unreachable),
    });
    // 走っていた時のページは残る。間を置いて、また訊く（続けて読めない間は、間を 2 倍ずつ延ばす）。
    assert_eq!(app.status()["pages"], "5");
    app.tick(10.0 + LINKS_PACE * 2.0 - 0.1);
    assert!(!taken(&mut app).contains(&links));
    app.tick(10.0 + LINKS_PACE * 2.0);
    assert!(taken(&mut app).contains(&links));
    // 次は、読めない答え。また訊く。
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok("<html>".to_owned()),
    });
    app.tick(20.0 + LINKS_PACE * 4.0 - 0.1);
    assert!(!taken(&mut app).contains(&links));
    app.tick(20.0 + LINKS_PACE * 4.0);
    assert!(taken(&mut app).contains(&links));
    // 読めた: もう訊かない。
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(links_json(8)),
    });
    assert_eq!(app.status()["pages"], "9");
    for now in [100.0, 200.0] {
        app.tick(now);
        assert!(!taken(&mut app).contains(&links), "{now}");
    }

    // 初めから終わっているクロールも、読めるまで訊き直し、読めたら止める。
    let mut app = App::new(Lang::Ja, "/crawls", "?view=deck");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
    taken(&mut app);
    app.tick(1.0);
    assert!(taken(&mut app).contains(&links));
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Err(Refusal::Unreachable),
    });
    app.tick(1.0 + LINKS_PACE * 2.0);
    assert!(taken(&mut app).contains(&links));
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(links_json(2)),
    });
    app.tick(50.0);
    assert!(!taken(&mut app).contains(&links));

    // 走っている間の失敗は、数えない: 走っている間に何度読めなくても、終わった後の初めの間は、5 秒のまま。
    let mut app = watching(1);
    let mut now = 1.0;
    app.tick(now);
    assert!(taken(&mut app).contains(&links));
    for _ in 0..4 {
        app.tell(Answer::Links {
            crawl: crawl_key(0),
            result: Err(Refusal::Unreachable),
        });
        now += LINKS_PACE;
        app.tick(now);
        assert!(taken(&mut app).contains(&links), "{now}");
    }
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Err(Refusal::Unreachable),
    });
    app.tick(now + LINKS_PACE - 0.1);
    assert!(!taken(&mut app).contains(&links));
    app.tick(now + LINKS_PACE);
    assert!(taken(&mut app).contains(&links));

    // ずっと読めないクロールには、間を 2 倍ずつ、80 秒まで延ばして訊く（5 秒おきに訊き続けない）。
    let mut app = App::new(Lang::Ja, "/crawls", "?view=deck");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
    let mut now = 1.0;
    app.tick(now);
    assert!(taken(&mut app).contains(&links));
    for wait in [10.0, 20.0, 40.0, 80.0, 80.0, 80.0] {
        app.tell(Answer::Links {
            crawl: crawl_key(0),
            result: Err(Refusal::Unreachable),
        });
        app.tick(now + wait - 0.1);
        assert!(!taken(&mut app).contains(&links), "{wait}");
        now += wait;
        app.tick(now);
        assert!(taken(&mut app).contains(&links), "{wait}");
    }
}

#[test]
fn 訊けなかった訳は_訊いた物ごとに持ち_片方が通っても消さない() {
    const LINKS_TROUBLE: &str = "server が 502 で答えた";
    let refused = || Refusal::Status {
        status: 502,
        body: r#"{"error":"ledger unreachable"}"#.to_owned(),
    };
    let told = |answers: Vec<Answer>| {
        let mut app = watching(1);
        app.tick(1.0);
        app.tell(Answer::Links {
            crawl: crawl_key(0),
            result: Err(refused()),
        });
        for answer in answers {
            app.tell(answer);
        }
        harness(app)
    };
    // リンクの構成を訊けなかった訳は、一覧の読みが通っても、残る。
    told(vec![Answer::Crawls(Ok(crawls_json(1)))]).get_by_label(LINKS_TROUBLE);
    // 一覧も訊けなければ、一覧の訳を先に出す。一覧が通れば、リンクの構成の訳に戻る。
    let unreachable = Answer::Crawls(Err(Refusal::Unreachable));
    told(vec![unreachable.clone()]).get_by_label("server に届かない（か、答えが来ない）");
    told(vec![unreachable, Answer::Crawls(Ok(crawls_json(1)))]).get_by_label(LINKS_TROUBLE);

    // リンクの構成が読めたら、消える。
    let mut app = watching(1);
    app.tick(1.0);
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Err(refused()),
    });
    app.tick(1.0 + LINKS_PACE);
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(links_json(2)),
    });
    assert!(harness(app).query_by_label(LINKS_TROUBLE).is_none());
}

#[test]
fn 卓の列で押すと_見るクロールが替わり_そのクロールのページを訊く() {
    let mut app = watching(3);
    app.tick(1.0);
    taken(&mut app);
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(links_json(4)),
    });
    assert_eq!(app.status()["watched"], "00000000");
    let mut harness = harness(app);
    harness.get_by_label("GAUGES / 00000000");
    taken(harness.state_mut());

    harness.get_by_label("site-2.example.com").click();
    harness.run_steps(3);
    harness.get_by_label("GAUGES / 00000002");
    assert_eq!(harness.state().status()["watched"], "00000002");
    // 前のクロールのページは捨て、選んだクロールのページを訊く。
    assert_eq!(harness.state().status()["pages"], "0");
    // 選んだクロールを URL に書き（履歴は増やさない）、そのクロールのページを訊く。
    assert_eq!(
        taken(harness.state_mut()),
        [
            Effect::Url(format!("/crawls/{}?view=deck", crawl_key(2))),
            Effect::Ask(Ask::Links(crawl_key(2)))
        ]
    );

    // 一覧を読み直しても、選んだクロールを見続ける（新しいクロールが頭に来ても）。
    let mut body: serde_json::Value = serde_json::from_str(&crawls_json(3)).unwrap();
    let mut newer = body["crawls"][0].clone();
    newer["crawlId"] = serde_json::json!("aaaaaaaa-6a1e-4000-8000-000000000003");
    body["crawls"].as_array_mut().unwrap().insert(0, newer);
    let app = harness.state_mut();
    app.tell(Answer::Crawls(Ok(body.to_string())));
    assert_eq!(app.status()["crawls"], "4");
    assert_eq!(app.status()["watched"], "00000002");
    app.tell(Answer::Links {
        crawl: crawl_key(2),
        result: Ok(links_json(7)),
    });
    assert_eq!(app.status()["pages"], "8");
}

#[test]
fn 表の行で選んだクロールは_卓でも見ているクロールになる() {
    let mut harness = harness({
        let mut app = App::new(Lang::Ja, "/crawls", "?view=table");
        app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
        app.tell(Answer::Crawls(Ok(crawls_json(3))));
        app
    });
    harness.get_by_label("DETAIL / 00000000");
    harness.get_by_label("00000001").click();
    harness.run_steps(3);
    harness.get_by_label("DETAIL / 00000001");
    harness.get_by_label("ダッシュボード").click();
    harness.run_steps(3);
    harness.get_by_label("GAUGES / 00000001");
}

/// 効果の様子（灯っている数・脈を打つ物が在るか）。
fn fx(app: &App) -> (String, String) {
    let status = app.status();
    (status["lit"].clone(), status["pulse"].clone())
}

/// 見ているクロール（頭）の、ページの構成の答え。
fn links_answer(children: usize) -> Answer {
    Answer::Links {
        crawl: crawl_key(0),
        result: Ok(links_json(children)),
    }
}

#[test]
fn 読み直しで決まったページと_動いたクロールが_灯って_落ち着く() {
    let mut app = watching(2);
    app.tick(1.0);
    app.tell(links_answer(4));
    // 初めて読んだページは、灯さない。走っているクロールが在るので、脈を打つ（決めた間でだけ、描き直す）。
    assert_eq!(fx(&app), ("0".to_owned(), "on".to_owned()));
    assert_eq!(app.effect_wait(1.0), Some(PULSE_PACE));
    // 結末が決まったページ（取れた 1 枚）が灯る。新しい待ちの 1 枚は、灯さない。
    app.tick(63.0);
    app.tell(links_answer(6));
    assert_eq!(fx(&app).0, "1");
    // 灯る時刻は、次に描く時の時刻（答えを受けた時に持っていた、前の時刻ではない）。灯っている間は、続けて描く。
    assert_eq!(app.effect_wait(70.0), Some(0.0));
    assert_eq!(app.effect_wait(70.0 + LIT_SECONDS - 0.01), Some(0.0));
    // 落ち着いたら、脈の間に戻る。
    assert_eq!(app.effect_wait(70.0 + LIT_SECONDS), Some(PULSE_PACE));
    assert_eq!(fx(&app).0, "0");
    // クロールが終わった: そのクロールが灯り、走っている物が無くなったので、脈は止まる。
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(2), 0))));
    assert_eq!(fx(&app), ("1".to_owned(), "off".to_owned()));
    assert_eq!(app.effect_wait(80.0), Some(0.0));
    // 落ち着いた後は、描き直しを頼まない。
    assert_eq!(app.effect_wait(80.0 + LIT_SECONDS), None);
    // 変わっていなければ、灯さない。
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(2), 0))));
    app.tell(links_answer(6));
    assert_eq!(fx(&app).0, "0");
    assert_eq!(app.effect_wait(90.0), None);
}

#[test]
fn 動きを切ると_灯さず_脈も打たない() {
    // URL の motion=off で開いた画面。
    let mut app = App::new(Lang::Ja, "/crawls", "?view=deck&motion=off");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(2))));
    app.tick(1.0);
    app.tell(links_answer(4));
    app.tick(63.0);
    app.tell(links_answer(6));
    assert_eq!(fx(&app), ("0".to_owned(), "off".to_owned()));
    assert_eq!(app.effect_wait(70.0), None);

    // 灯っている間に、上の帯で切ると、消える。入れ直しても、戻らない。
    let mut app = watching(2);
    app.tick(1.0);
    app.tell(links_answer(4));
    app.tick(63.0);
    app.tell(links_answer(6));
    assert_eq!(fx(&app), ("1".to_owned(), "on".to_owned()));
    let mut shown = harness(app);
    shown.get_by_label("動き").click();
    shown.run_steps(3);
    assert_eq!(fx(shown.state()), ("0".to_owned(), "off".to_owned()));
    shown.get_by_label("動き").click();
    shown.run_steps(3);
    assert_eq!(fx(shown.state()), ("0".to_owned(), "on".to_owned()));
}

#[test]
fn 脈は_クロールを出す画面でだけ打ち_灯っている物は_どの見せ方でも描ける() {
    // 表: クロールの画面では打つ。アーカイブの画面では、打たない（走っているクロールが在っても）。
    assert_eq!(fx(&table_live(1)).1, "on");
    let mut app = App::new(Lang::Ja, "/archives", "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(1))));
    assert_eq!(fx(&app).1, "off");
    assert_eq!(app.effect_wait(5.0), None);
    // 走っているクロールが無ければ、打たない。
    let mut app = watching(1);
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
    assert_eq!(fx(&app).1, "off");

    // ページとクロールが灯っている間に、卓・空間・表を描く。
    let mut app = watching(2);
    app.tick(1.0);
    app.tell(links_answer(4));
    app.tick(63.0);
    app.tell(links_answer(6));
    let mut more = serde_json::from_str::<serde_json::Value>(&crawls_json(2)).unwrap();
    more["crawls"][0]["pagesCaptured"] = serde_json::json!(11);
    app.tell(Answer::Crawls(Ok(more.to_string())));
    assert_eq!(fx(&app).0, "2");
    let mut shown = harness(app);
    shown.get_by_label("GAUGES / 00000000");
    for view in ["3D", "表"] {
        shown.get_by_label(view).click();
        shown.run_steps(3);
    }
    shown.get_by_label("DETAIL / 00000000");
}

/// 1 回の描きを 1/60 秒にした、試験の枠（短い効果を、途中で見る。いつもの枠は、1 回が 1/4 秒）。
fn fine(app: App) -> Harness<'static, App> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .with_step_dt(1.0 / 60.0)
        .allow_missing_glyphs()
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    harness.run_steps(3);
    harness
}

/// 効果の様子（移りが走っているか・選びの効果が出ている物）。
fn moves(shown: &Harness<'static, App>) -> (String, String) {
    let status = shown.state().status();
    (status["sweep"].clone(), status["chosen"].clone())
}

#[test]
fn 場面を替えると_移りが_1_度走り_選ぶと_選びの効果が出る() {
    let (on, off, none) = ("on".to_owned(), "off".to_owned(), String::new());
    let mut shown = fine(watching(2));
    // 初めの描きでは、走らない。
    assert_eq!(moves(&shown), (off.clone(), none.clone()));
    // 見せ方を替えると、走る。0.3 秒で、終わる。
    shown.get_by_label("3D").click();
    shown.run_steps(3);
    assert_eq!(moves(&shown).0, on);
    shown.run_steps(30);
    assert_eq!(moves(&shown).0, off);
    // 走り終えたら、効果のための描き直しは、頼まない（脈の間に戻る）。
    let now = 100.0;
    assert_eq!(shown.state_mut().effect_wait(now), Some(PULSE_PACE));
    // 表の中で、画面を移っても、走る。
    shown.get_by_label("表").click();
    shown.run_steps(40);
    shown.get_by_label("アーカイブ").click();
    shown.run_steps(3);
    assert_eq!(moves(&shown).0, on);
    shown.run_steps(40);
    shown.get_by_label("クロール").click();
    shown.run_steps(40);
    assert_eq!(moves(&shown), (off.clone(), none.clone()));
    // クロールを選ぶと、選びの効果が出る（同じ画面なので、移りは走らない）。1.2 秒で、落ち着く。
    shown.get_by_label("00000001").click();
    shown.run_steps(3);
    assert_eq!(moves(&shown), (off.clone(), "crawl".to_owned()));
    shown.run_steps(90);
    assert_eq!(moves(&shown), (off.clone(), none.clone()));

    // 動きを切ると、移りも、選びの効果も、出ない。
    shown.get_by_label("動き").click();
    shown.run_steps(3);
    shown.get_by_label("00000000").click();
    shown.run_steps(3);
    shown.get_by_label("ダッシュボード").click();
    shown.run_steps(3);
    assert_eq!(moves(&shown), (off, none));
    assert_eq!(shown.state_mut().effect_wait(200.0), None);
}

#[test]
fn 起動の演出は_始めた時だけ_1_度出て_押すと終わる() {
    let boot = |shown: &Harness<'static, App>| shown.state().status()["boot"].clone();
    // 外の層が始めなければ、出ない（ほかの試験は、この形）。
    let shown = fine(App::new(Lang::Ja, "/", ""));
    assert_eq!(boot(&shown), "idle");

    // 始めると、出る。1.4 秒で、終わる。終わるまで、続けて描く。
    let mut app = App::new(Lang::Ja, "/", "");
    app.start_boot();
    assert_eq!(app.status()["boot"], "pending");
    let mut shown = fine(app);
    assert_eq!(boot(&shown), "running");
    // 演出の下に、画面は、もう在る（演出は、絵として重ねるだけで、部品ではない）。
    assert_eq!(shown.query_all_by_label("CAPTURE//DECK").count(), 1);
    shown.run_steps(90);
    assert_eq!(boot(&shown), "done");
    // 2 度は、出ない。
    shown.state_mut().start_boot();
    shown.run_steps(3);
    assert_eq!(boot(&shown), "done");

    // 押すと、すぐ終わる。その押しは、演出が受け止めて、下の画面へは渡さない（見せ方は、替わらない）。演出が
    // 終わった後の押しは、届く。
    let mut app = App::new(Lang::Ja, "/", "");
    app.start_boot();
    let mut shown = fine(app);
    assert_eq!(boot(&shown), "running");
    shown.get_by_label("3D").click();
    shown.run_steps(3);
    assert_eq!(boot(&shown), "done");
    assert_eq!(shown.state().view(), View::Deck);
    shown.get_by_label("3D").click();
    shown.run_steps(3);
    assert_eq!(shown.state().view(), View::Space);

    // URL の boot=off と、動きを切っている時（端末の「動きを減らす」）は、出ない。
    let mut app = App::new(Lang::Ja, "/", "?boot=off");
    app.start_boot();
    assert_eq!(app.status()["boot"], "idle");
    let mut app = App::new(Lang::Ja, "/", "");
    app.set_reduced_motion(true);
    app.start_boot();
    let shown = fine(app);
    assert_eq!(boot(&shown), "done");
}

/// 積んだ頼みのうち、鳴らす音。
fn sounds(app: &mut App) -> Vec<Sound> {
    taken(app)
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Sound(sound) => Some(sound),
            _ => None,
        })
        .collect()
}

/// サインインして、クロールの一覧（`count` 件。頭が走っている）を受けた、音を入れた卓。
fn sounding(count: usize) -> App {
    let mut app = App::new(Lang::Ja, "/crawls", "?view=deck&sound=on");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(count))));
    app
}

#[test]
fn 音は_初めは鳴らさず_入れると_出来事ごとに_1_度だけ鳴らす() {
    // 初めは、鳴らさない: 見せ方を替えても、クロールが終わっても、音の頼みを出さない。
    let mut app = watching(2);
    assert_eq!(app.status()["sound"], "off");
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(2), 0))));
    let mut shown = fine(app);
    shown.get_by_label("3D").click();
    shown.run_steps(3);
    assert_eq!(sounds(shown.state_mut()), []);

    // 入れて開いた（URL の sound=on）。初めて読んだ一覧では、鳴らさない（もう終わっているクロールが在っても）。
    let mut app = sounding(2);
    assert_eq!(app.status()["sound"], "on");
    assert_eq!(sounds(&mut app), []);
    // 走っていたクロールが終わった: 1 度だけ鳴らす。同じ答えが、もう 1 度来ても、鳴らさない。
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(2), 0))));
    assert_eq!(sounds(&mut app), [Sound::Ended]);
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(2), 0))));
    assert_eq!(sounds(&mut app), []);
    // 失敗して終わった時は、別の音。
    let mut app = sounding(2);
    let mut failed: serde_json::Value = serde_json::from_str(&crawls_json(2)).unwrap();
    failed["crawls"][0]["state"] = serde_json::json!("failed");
    sounds(&mut app);
    app.tell(Answer::Crawls(Ok(failed.to_string())));
    assert_eq!(sounds(&mut app), [Sound::Failed]);

    // 見せ方を替えた・クロールを選んだ。初めの描きでは、鳴らさない。
    let mut shown = fine(sounding(2));
    assert_eq!(sounds(shown.state_mut()), []);
    shown.get_by_label("表").click();
    shown.run_steps(3);
    assert_eq!(sounds(shown.state_mut()), [Sound::Switch]);
    shown.get_by_label("00000001").click();
    shown.run_steps(3);
    assert_eq!(sounds(shown.state_mut()), [Sound::Choose]);
    // 動きを切っても、音は、別に鳴る（切り替えは、別々）。
    shown.get_by_label("動き").click();
    shown.run_steps(3);
    shown.get_by_label("ダッシュボード").click();
    shown.run_steps(3);
    assert_eq!(sounds(shown.state_mut()), [Sound::Switch]);

    // クロールを始める頼みの答え: 始まった・断られた。
    let mut app = sounding(1);
    sounds(&mut app);
    app.tell(Answer::Started(Ok(r#"{"crawlId":"x"}"#.to_owned())));
    assert_eq!(sounds(&mut app), [Sound::Started]);
    app.tell(Answer::Started(Err(Refusal::Unreachable)));
    assert_eq!(sounds(&mut app), [Sound::Refused]);
}

#[test]
fn 始めたクロールの画面へ移る時は_始まった音だけを鳴らす() {
    // 表の「新しいクロール」から始めて、通った: 始めたクロールの画面へ移る。場面は替わるが、替えの音は、重ねない。
    let mut app = App::new(Lang::Ja, "/start", "?view=table&sound=on");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(1))));
    app.set_key_seed("seed".to_owned());
    app.tell(Answer::Me(Ok(
        r#"{"subject":"alice","canSubmit":true}"#.to_owned()
    )));
    app.fill(form_of("https://example.com/", false));
    app.press_start();
    let mut shown = fine(app);
    assert_eq!(sounds(shown.state_mut()), []);
    shown.state_mut().tell(Answer::Started(Ok(
        serde_json::json!({ "crawlId": STARTED }).to_string(),
    )));
    shown.run_steps(3);
    assert_eq!(shown.state().status()["screen"], "crawl");
    assert_eq!(sounds(shown.state_mut()), [Sound::Started]);
    // その後に、人が画面を替えれば、替えの音は鳴る（印は、答えの回だけ効く）。
    shown.get_by_label("アーカイブ").click();
    shown.run_steps(3);
    assert_eq!(sounds(shown.state_mut()), [Sound::Switch]);
}

#[test]
fn 音の切り替えは_決めた時だけ_url_に書く() {
    let mut shown = fine(App::new(Lang::Ja, "/crawls", "?view=space"));
    taken(shown.state_mut());
    // 入れる: URL に書き、確かめの音を 1 つ鳴らす。
    shown.get_by_label("音").click();
    shown.run_steps(3);
    assert_eq!(shown.state().status()["sound"], "on");
    assert_eq!(
        taken(shown.state_mut()),
        [
            Effect::Url("/crawls?view=space&sound=on".to_owned()),
            Effect::Sound(Sound::Choose)
        ]
    );
    // 切る: 初めの形に戻るので、URL から消える。音は、鳴らさない。
    shown.get_by_label("音").click();
    shown.run_steps(3);
    assert_eq!(shown.state().status()["sound"], "off");
    assert_eq!(
        taken(shown.state_mut()),
        [Effect::Url("/crawls?view=space".to_owned())]
    );
    // URL の sound=off は、鳴らさない。知らない字も、鳴らさない。
    for search in ["?view=deck&sound=off", "?view=deck&sound=loud"] {
        assert_eq!(
            App::new(Lang::Ja, "/crawls", search).status()["sound"],
            "off"
        );
    }
}

#[test]
fn 読み直しで変わった事が_出来事の流れに出る() {
    let mut app = watching(2);
    app.tick(1.0);
    // 初めて読んだ一覧とページは、出来事にしない（みな、前から在った物）。
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(links_json(4)),
    });
    assert_eq!(app.status()["events"], "0");

    // ページが増えた: 新しい待ち 1 枚と、取れた 1 枚。
    app.tick(63.0);
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(links_json(6)),
    });
    assert_eq!(app.status()["events"], "2");
    // クロールが終わった。
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(2), 0))));
    assert_eq!(app.status()["events"], "3");
    // 変わっていなければ、増えない。
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(2), 0))));
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(links_json(6)),
    });
    assert_eq!(app.status()["events"], "3");

    let harness = harness(app);
    harness.get_by_label("ページを見つけた +1");
    harness.get_by_label("取れた example.com/page-4");
    harness.get_by_label("00000000 完走");
    // 時刻は、画面が起きてからの分と秒。
    assert_eq!(harness.query_all_by_label("+01:03").count(), 3);
    assert!(harness.query_by_label("出来事は、まだ無い").is_none());
}

#[test]
fn 出来事の流れは_上限までを溜める() {
    let mut app = watching(1);
    app.tick(1.0);
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(links_json(0)),
    });
    // 毎回、取れたページと新しい待ちが 1 枚ずつ増える（出来事が 2 つずつ）。
    for round in 1..=250u32 {
        let now = 1.0 + LINKS_PACE * f64::from(round);
        app.tick(now);
        app.tell(Answer::Links {
            crawl: crawl_key(0),
            result: Ok(links_json(round as usize * 2)),
        });
    }
    assert_eq!(app.status()["events"], "200");
    harness(app);
}

#[test]
fn 作り物のページの数を_url_の引数で増やせる() {
    for search in ["?view=deck&sample=1500", "?view=space&sample=1500"] {
        let harness = opened("/crawls", search);
        assert_eq!(harness.state().status()["pages"], "1500", "{search}");
        assert_eq!(harness.state().status()["data"], "sample");
        harness.get_by_label(SAMPLE_NOTE);
    }
    // 数でない・無い時は、いつもの作り物。
    let usual = opened("/crawls", "?view=deck").state().status()["pages"].clone();
    assert_eq!(
        opened("/crawls", "?view=deck&sample=many").state().status()["pages"],
        usual
    );
    let mut harness = opened("/crawls", "?view=table&sample=1500");
    harness.get_by_label("DETAIL / 7c1e0a42");
    // ほかのクロールを選んで、頭に戻っても、同じ数のページに戻る。
    harness.get_by_label("7c1e09f1").click();
    harness.run_steps(3);
    assert_eq!(harness.state().status()["pages"], "0");
    harness.get_by_label("7c1e0a42").click();
    harness.run_steps(3);
    assert_eq!(harness.state().status()["pages"], "1500");
}

#[test]
fn 起点が_2_つ以上のクロールも_卓と空間に描ける() {
    let two_roots = serde_json::json!({
        "pages": [
            { "id": "a", "parent": null, "depth": 0, "url": "https://example.com/", "state": "captured", "reason": null },
            { "id": "b", "parent": null, "depth": 0, "url": "https://example.org/", "state": "failed", "reason": null },
            { "id": "c", "parent": "a", "depth": 1, "url": "https://example.com/c", "state": "captured", "reason": null },
            { "id": "d", "parent": "b", "depth": 1, "url": "https://example.org/d", "state": "skipped", "reason": "robots" },
        ],
    })
    .to_string();
    for search in ["?view=deck", "?view=space"] {
        let mut app = App::new(Lang::Ja, "/crawls", search);
        app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
        app.tell(Answer::Crawls(Ok(crawls_json(1))));
        app.tick(1.0);
        app.tell(Answer::Links {
            crawl: crawl_key(0),
            result: Ok(two_roots.clone()),
        });
        let harness = harness(app);
        assert_eq!(harness.state().status()["pages"], "4", "{search}");
    }
    // 起点だけのクロール（輪が無い）も、描ける。
    let mut app = App::new(Lang::Ja, "/crawls", "?view=deck");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(1))));
    app.tick(1.0);
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(links_json(0)),
    });
    assert_eq!(harness(app).state().status()["pages"], "1");
}

/// 始めたクロールの id（[`crawls_json`] の物とは違う）。
const STARTED: &str = "cccccccc-6a1e-4000-8000-000000000003";

/// サインインして、鍵の種を持ち、始めてよいと分かっている画面。
fn ready() -> App {
    let mut app = watching(1);
    app.set_key_seed("seed".to_owned());
    app.tell(Answer::Me(Ok(
        r#"{"subject":"alice","canSubmit":true}"#.to_owned()
    )));
    app
}

/// 積んだ頼みのうち、クロールを始める要求（本文と鍵）。
fn starts(app: &mut App) -> Vec<(String, String)> {
    taken(app)
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Start { body, key } => Some((body, key)),
            _ => None,
        })
        .collect()
}

#[test]
fn コマンドの行で_クロールを始める() {
    let mut app = ready();
    app.run("crawl https://example.com/docs/ --depth 1");
    assert_eq!(
        starts(&mut app),
        [(
            r#"{"maxDepth":1,"seeds":["https://example.com/docs/"]}"#.to_owned(),
            "seed-1".to_owned()
        )]
    );
    assert_eq!(app.status()["start"], "sending");

    // 始めた: 知らせを出し、行を空にし、一覧をすぐ訊き直す。
    app.tell(Answer::Started(Ok(
        serde_json::json!({ "crawlId": STARTED }).to_string(),
    )));
    assert_eq!(app.status()["start"], "idle");
    // 始めたクロールを、URL にも書く。
    assert_eq!(
        taken(&mut app),
        [Effect::Url(format!("/crawls/{STARTED}?view=deck"))]
    );
    assert_eq!(app.status()["screen"], "crawl");
    app.tick(0.1);
    assert!(taken(&mut app).contains(&Effect::Ask(Ask::Crawls)));
    // 始めたクロールが一覧に現れたら、それを見る（頭でなくても）。
    let mut body: serde_json::Value = serde_json::from_str(&crawls_json(2)).unwrap();
    body["crawls"][1]["crawlId"] = serde_json::json!(STARTED);
    app.tell(Answer::Crawls(Ok(body.to_string())));
    assert_eq!(app.status()["watched"], "cccccccc");
    let harness = harness(app);
    harness.get_by_label("クロール cccccccc を始めた");
    harness.get_by_label("GAUGES / cccccccc");
}

#[test]
fn 答えを待つ間は_もう_1_度送らない() {
    let mut app = ready();
    app.run("crawl https://example.com/");
    assert_eq!(starts(&mut app).len(), 1);
    // 待つ間に、同じ行でも、違う行でも、送らない。
    app.run("crawl https://example.com/");
    app.run("crawl https://example.org/");
    assert_eq!(starts(&mut app), []);
    assert_eq!(app.status()["start"], "sending");
    // 画面でも、行は打てない。
    let mut harness = harness(app);
    harness.get_by_label("クロールを始める要求を、送っている…");
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    assert_eq!(starts(harness.state_mut()), []);
}

#[test]
fn 届いたか分からない時は_同じ本文を_同じ鍵で送り直す() {
    let mut app = ready();
    let line = "crawl https://example.com/ --pages 5";
    app.run(line);
    let first = starts(&mut app);
    assert_eq!(first[0].1, "seed-1");
    // 届かない: 行は残る。もう 1 度送ると、同じ本文・同じ鍵。
    app.tell(Answer::Started(Err(Refusal::Unreachable)));
    app.run(line);
    assert_eq!(starts(&mut app), first);
    // 5xx も同じ。
    app.tell(Answer::Started(Err(Refusal::Status {
        status: 502,
        body: r#"{"error":"ledger unreachable"}"#.to_owned(),
    })));
    app.run(line);
    assert_eq!(starts(&mut app), first);
    // 本文を変えたら、新しい鍵。
    app.tell(Answer::Started(Err(Refusal::Unreachable)));
    app.run("crawl https://example.com/ --pages 6");
    let second = starts(&mut app);
    assert_eq!(second[0].1, "seed-2");
    assert_ne!(second[0].0, first[0].0);

    // 確かな答え（断り）の後は、同じ本文でも、新しい鍵。
    app.tell(Answer::Started(Err(Refusal::Status {
        status: 400,
        body: r#"{"error":"seed is not allowed"}"#.to_owned(),
    })));
    app.run("crawl https://example.com/ --pages 6");
    assert_eq!(
        starts(&mut app)[0],
        (second[0].0.clone(), "seed-3".to_owned())
    );
    // 始めた後も、新しい鍵（同じ行をもう 1 度打てば、新しい要求）。
    app.tell(Answer::Started(Ok(
        serde_json::json!({ "crawlId": STARTED }).to_string(),
    )));
    app.run("crawl https://example.com/ --pages 6");
    assert_eq!(starts(&mut app)[0].1, "seed-4");
}

#[test]
fn 始める要求の答えを_知らせに出す() {
    let said = |answer: Result<String, Refusal>| {
        let mut app = ready();
        app.run("crawl https://example.com/");
        taken(&mut app);
        app.tell(Answer::Started(answer));
        app
    };
    let refused = |status, body: &str| {
        Err(Refusal::Status {
            status,
            body: body.to_owned(),
        })
    };
    harness(said(refused(
        409,
        r#"{"error":"a crawl is running","crawlId":"dddddddd-6a1e-4000-8000-000000000003"}"#,
    )))
    .get_by_label("始めなかった: 別のクロール dddddddd が走っている（走るのは 1 本ずつ）");
    harness(said(refused(400, r#"{"error":"seed is not allowed"}"#)))
        .get_by_label("始めなかった（400）: seed is not allowed");
    harness(said(refused(403, "<html>"))).get_by_label("始めなかった（403）");
    harness(said(refused(503, "{}"))).get_by_label(
        "始まったか分からない（server が 503 で答えた）。このまま Enter で送り直せる（同じ鍵で送るので、二重には始まらない）",
    );
    harness(said(Err(Refusal::Unreachable))).get_by_label(
        "始まったか分からない（server に届かない（か、答えが来ない））。このまま Enter で送り直せる（同じ鍵で送るので、二重には始まらない）",
    );
    // サインインが切れた、と server が言えば、サインインへ移る。行の上の知らせも、訳に替わる（「送っている」のまま
    // 残らない）。2 度目は、移らない。
    let mut app = said(Err(signed_out()));
    assert_eq!(
        taken(&mut app),
        [Effect::Go("/login?back=%2Fcrawls%3Fview%3Ddeck".to_owned())]
    );
    app.run("crawl https://example.com/");
    taken(&mut app);
    app.tell(Answer::Started(Err(signed_out())));
    assert_eq!(taken(&mut app), []);
    assert_eq!(app.status()["start"], "idle");
    let harness = harness(app);
    assert_eq!(harness.query_all_by_label("サインインが切れた").count(), 2);
    assert!(
        harness
            .query_by_label("クロールを始める要求を、送っている…")
            .is_none()
    );
}

#[test]
fn 読めない命令と_始められない時は_訳を出して_送らない() {
    // 読めない命令。
    let mut app = ready();
    app.run("crawl example.com");
    app.run("fly https://example.com/");
    app.run("");
    assert_eq!(starts(&mut app), []);
    app.run("crawl https://example.com/ --depth 99");
    assert_eq!(starts(&mut app), []);
    harness(app).get_by_label(
        "--depth の数が、範囲の外か、数でない: 「99」（--depth は 0〜10、--pages は 1〜10000）",
    );

    // 誰として見ているかを、まだ確かめている。
    let mut app = App::new(Lang::Ja, "/crawls", "?view=deck");
    app.set_key_seed("seed".to_owned());
    app.run("crawl https://example.com/");
    assert_eq!(starts(&mut app), []);
    harness(app).get_by_label("サインインを確かめられていないので、始められない");

    // server に、サインインの設定が無い（作り物のデータ）。
    let mut app = App::new(Lang::Ja, "/crawls", "?view=deck");
    app.set_key_seed("seed".to_owned());
    app.tell(Answer::Health(Ok(
        r#"{"ok":true,"signIn":"off","signedIn":null}"#.to_owned(),
    )));
    app.run("crawl https://example.com/");
    assert_eq!(starts(&mut app), []);
    harness(app)
        .get_by_label("サインインしていないので、始められない（見えているのは、作り物のデータ）");

    // 始める権限が無い。
    let mut app = watching(1);
    app.set_key_seed("seed".to_owned());
    app.tell(Answer::Me(Ok(r#"{"canSubmit":false}"#.to_owned())));
    app.run("crawl https://example.com/");
    assert_eq!(starts(&mut app), []);
    harness(app).get_by_label("このアカウントは、クロールを始められない（組織の権限が無い）");

    // 鍵の種が無い。
    let mut app = watching(1);
    app.run("crawl https://example.com/");
    assert_eq!(starts(&mut app), []);
    harness(app).get_by_label("鍵を作れないので、始められない（ブラウザが、乱数を出せない）");

    // 始めてよいかを訊けなかった時は、送ってみる（断るのは、capture-ledger）。
    let mut app = watching(1);
    app.set_key_seed("seed".to_owned());
    app.tell(Answer::Me(Err(Refusal::Unreachable)));
    app.run("crawl https://example.com/");
    assert_eq!(starts(&mut app).len(), 1);
}

#[test]
fn コマンドの行に打って_enter_を押すと_送る() {
    // help は、使い方を出す（送らない）。
    let mut app = ready();
    app.run("help");
    assert_eq!(starts(&mut app), []);
    harness(app).get_by_label(
        "使い方: crawl <URL>… [--depth 0〜10] [--pages 1〜10000] [--follow|--capture|--skip <当てる物>]… [--user-agent \"<字>\"]（--depth 0 は、このページだけ。規則は、書いた順に当てる。書かない物は、capture-ledger の既定）",
    );

    let mut harness = harness(ready());
    taken(harness.state_mut());
    let line = egui::accesskit::Role::TextInput;
    harness.get_by_role(line).focus();
    harness.run_steps(2);
    harness
        .get_by_role(line)
        .type_text("crawl https://example.com/ --depth 0");
    harness.run_steps(3);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    assert_eq!(
        starts(harness.state_mut()),
        [(
            r#"{"maxDepth":0,"seeds":["https://example.com/"]}"#.to_owned(),
            "seed-1".to_owned()
        )]
    );
    // 答えを待つ間は、行は字を受けない（送った直後の 1 回も）。
    harness.get_by_role(line).type_text("x");
    harness.run_steps(3);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    assert_eq!(starts(harness.state_mut()), []);
    // 答えを受けたら、行に戻って、続けて打てる（前の行は、空になっている）。
    harness.state_mut().tell(Answer::Started(Ok(
        serde_json::json!({ "crawlId": STARTED }).to_string(),
    )));
    harness.run_steps(3);
    harness
        .get_by_role(line)
        .type_text("crawl https://example.org/");
    harness.run_steps(3);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    assert_eq!(
        starts(harness.state_mut()),
        [(
            r#"{"seeds":["https://example.org/"]}"#.to_owned(),
            "seed-2".to_owned()
        )]
    );
}

#[test]
fn 卓の計器と列の数は_capture_ledger_の数と合う() {
    // 走っているクロール: 取れた 123・取れず 7・見つけた 456（リンクの記録が在るので、起点 1 つを足して、待ちは 327）。
    let mut body: serde_json::Value = serde_json::from_str(&crawls_json(2)).unwrap();
    for (name, value) in [
        ("pagesCaptured", serde_json::json!(123)),
        ("pagesFailed", serde_json::json!(7)),
        ("pagesDiscovered", serde_json::json!(456)),
        ("linksRecorded", serde_json::json!(true)),
    ] {
        body["crawls"][0][name] = value;
    }
    // 終わったクロール: 取れた 89。
    body["crawls"][1]["pagesCaptured"] = serde_json::json!(89);
    let mut app = App::new(Lang::Ja, "/crawls", "?view=deck");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(body.to_string())));
    let harness = harness(app);
    // 計器（見ているクロール＝頭の、走っているクロール）。
    for number in ["123", "7", "327", "456"] {
        harness.get_by_label(number);
    }
    // 列: 走っている物は「済んだ数 / 全部」、終わった物は、取れた数。
    harness.get_by_label("走行中 · 130/457");
    harness.get_by_label("止まった · 89");
}

#[test]
fn url_の_path_で_画面を開く_表だけの画面は_表で開く() {
    let id = crawl_key(1);
    for (path, screen, view) in [
        ("/crawls".to_owned(), "crawls", "deck"),
        (format!("/crawls/{id}"), "crawl", "deck"),
        ("/start".to_owned(), "start", "table"),
        ("/archives".to_owned(), "archives", "table"),
        (format!("/archives/{id}"), "archive", "table"),
        (format!("/check/{id}"), "check", "table"),
        (format!("/check/{id}/browserhive"), "check", "table"),
    ] {
        // 卓を選んだ URL でも、表だけが持つ画面は、表で開く。
        let harness = opened(&path, "?view=deck");
        let status = harness.state().status();
        assert_eq!(status["screen"], screen, "{path}");
        assert_eq!(status["view"], view, "{path}");
        match screen {
            // 新しいクロールは、欄と、始めるボタンを出す。
            "start" => {
                harness.get_by_label("クロールを始める");
            }
            // アーカイブは、絞りの欄を出す。アーカイブ 1 つは、一覧へ戻る link を出す。
            "archives" => {
                harness.get_by_label("絞る");
            }
            "archive" => {
                harness.get_by_label("← アーカイブの一覧へ");
            }
            // 検証は、profile の切り替えと、検証し直すボタンを出す。
            "check" => {
                harness.get_by_label("検証し直す");
            }
            _ => {}
        }
        if view == "table" {
            harness.get_by_label("新しいクロール");
        }
    }
    // id の形でない path は、画面が無い。
    assert_eq!(opened("/crawls/a.b", "").state().status()["screen"], "lost");
}

#[test]
fn 表のタブで_画面を移り_url_を進める() {
    let mut harness = opened("/crawls", "?view=table");
    harness.get_by_label("アーカイブ").click();
    harness.run_steps(3);
    assert_eq!(harness.state().status()["screen"], "archives");
    assert_eq!(
        taken(harness.state_mut()),
        [Effect::Visit("/archives?view=table".to_owned())]
    );
    harness.get_by_label("新しいクロール").click();
    harness.run_steps(3);
    assert_eq!(harness.state().status()["screen"], "start");
    harness.get_by_label("クロール").click();
    harness.run_steps(3);
    assert_eq!(harness.state().status()["screen"], "crawls");
    assert_eq!(
        taken(harness.state_mut()),
        [
            Effect::Visit("/start?view=table".to_owned()),
            Effect::Visit("/crawls?view=table".to_owned())
        ]
    );
    // 今の画面のタブを押しても、移らない。
    harness.get_by_label("クロール").click();
    harness.run_steps(3);
    assert_eq!(taken(harness.state_mut()), []);

    // 表だけが持つ画面で、卓を選ぶと、クロールの一覧へ移る（卓が持つ画面）。
    let mut harness = opened("/start", "?view=table");
    harness.get_by_label("ダッシュボード").click();
    harness.run_steps(3);
    let status = harness.state().status();
    assert_eq!(
        (status["screen"].as_str(), status["view"].as_str()),
        ("crawls", "deck")
    );
    assert_eq!(
        taken(harness.state_mut()),
        [Effect::Visit("/crawls?view=deck".to_owned())]
    );
}

#[test]
fn ブラウザの戻るで_url_が替わったら_その画面を開く() {
    let mut app = App::new(Lang::Ja, "/crawls", "?view=deck");
    app.open("/archives", "?view=table");
    assert_eq!(app.status()["screen"], "archives");
    assert_eq!(app.status()["view"], "table");
    // URL は、もう替わっているので、頼みは積まない。
    assert_eq!(taken(&mut app), []);
    app.open("/crawls", "?view=space");
    assert_eq!(app.status()["screen"], "crawls");
    assert_eq!(app.status()["view"], "space");
    // 見せ方を言わない URL は、今の見せ方のまま。
    app.open("/crawls", "");
    assert_eq!(app.status()["view"], "space");
    app.open("/no/such", "");
    assert_eq!(app.status()["screen"], "lost");

    // サインインへ移る時の戻り先は、今の画面。
    app.open("/archives", "?view=table");
    app.tell(Answer::Health(Ok(
        r#"{"ok":true,"signIn":"on","signedIn":null}"#.to_owned(),
    )));
    assert_eq!(
        taken(&mut app),
        [Effect::Go(
            "/login?back=%2Farchives%3Fview%3Dtable".to_owned()
        )]
    );
}

#[test]
fn クロール_1_つの_url_で開くと_そのクロールを見る() {
    let mut app = App::new(Lang::Ja, &format!("/crawls/{}", crawl_key(1)), "?view=deck");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(3))));
    assert_eq!(app.status()["screen"], "crawl");
    assert_eq!(app.status()["watched"], "00000001");
    // そのクロールのページを訊く。
    taken(&mut app);
    app.tick(1.0);
    assert_eq!(taken(&mut app), [Effect::Ask(Ask::Links(crawl_key(1)))]);
    // 一覧に無い id の URL は、いちばん新しいクロールを見る（一覧に現れたら、そのクロール）。
    let mut app = App::new(Lang::Ja, "/crawls/ffffffff-6a1e-4000-8000-000000000003", "");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(2))));
    assert_eq!(app.status()["watched"], "00000000");
}

#[test]
fn クロール_1_つの_url_を開いて_見せ方を切り替えても_同じクロールを見る() {
    let key = crawl_key(1);
    let mut app = App::new(Lang::Ja, &format!("/crawls/{key}"), "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(3))));
    let mut harness = harness(app);
    harness.get_by_label("DETAIL / 00000001");
    taken(harness.state_mut());

    // 卓へ: 同じクロールの計器。URL は、同じ path のまま、見せ方だけが替わる。
    harness.get_by_label("ダッシュボード").click();
    harness.run_steps(3);
    harness.get_by_label("GAUGES / 00000001");
    assert!(taken(harness.state_mut()).contains(&Effect::Url(format!("/crawls/{key}?view=deck"))));
    // 空間へ。
    harness.get_by_label("3D").click();
    harness.run_steps(3);
    harness.get_by_label("CRAWL 00000001");
    // 表へ戻っても、同じクロール。
    harness.get_by_label("表").click();
    harness.run_steps(3);
    harness.get_by_label("DETAIL / 00000001");
    assert!(taken(harness.state_mut()).contains(&Effect::Url(format!("/crawls/{key}?view=table"))));
    assert_eq!(harness.state().status()["screen"], "crawl");
}

#[test]
fn 表だけの画面を_卓の_url_で開いても_タブで移った先は_表のまま() {
    // /start?view=deck は、表で開く。そこからクロールのタブで移っても、卓へ飛ばない。
    let mut harness = opened("/start", "?view=deck");
    assert_eq!(harness.state().view(), View::Table);
    harness.get_by_label("クロール").click();
    harness.run_steps(3);
    let status = harness.state().status();
    assert_eq!(
        (status["screen"].as_str(), status["view"].as_str()),
        ("crawls", "table")
    );
    assert_eq!(
        taken(harness.state_mut()),
        [Effect::Visit("/crawls?view=table".to_owned())]
    );
}

#[test]
fn タブで移っても_url_と見るクロールは合う() {
    // クロールを選んで、アーカイブへ移り、クロールへ戻る: 選んだクロールのまま、URL も、そのクロール。
    let mut harness = opened("/crawls", "?view=table");
    harness.get_by_label("7c1e09f1").click();
    harness.run_steps(3);
    harness.get_by_label("アーカイブ").click();
    harness.run_steps(3);
    taken(harness.state_mut());
    harness.get_by_label("クロール").click();
    harness.run_steps(3);
    assert_eq!(
        taken(harness.state_mut()),
        [Effect::Visit("/crawls/7c1e09f1?view=table".to_owned())]
    );
    assert_eq!(harness.state().status()["screen"], "crawl");
    harness.get_by_label("DETAIL / 7c1e09f1");

    // クロールの一覧の URL（選んでいない形）を開いたら、選びを解く（いちばん新しいクロールを見る）。
    harness.state_mut().open("/crawls", "?view=table");
    harness.run_steps(3);
    harness.get_by_label("DETAIL / 7c1e0a42");
    assert_eq!(harness.state().status()["watched"], "7c1e0a42");
}

#[test]
fn url_に書けない_id_のクロールを選んだら_一覧の_url_に戻す() {
    let mut body: serde_json::Value = serde_json::from_str(&crawls_json(3)).unwrap();
    body["crawls"][2]["crawlId"] = serde_json::json!("x.y/z");
    let mut app = App::new(Lang::Ja, "/crawls", "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(body.to_string())));
    let mut harness = harness(app);
    harness.get_by_label("00000001").click();
    harness.run_steps(3);
    assert_eq!(harness.state().status()["screen"], "crawl");
    taken(harness.state_mut());
    // id が URL に書ける形でないクロール: 見るクロールは替わるが、URL は、前のクロールを指さない。
    harness.get_by_label("x.y/z").click();
    harness.run_steps(3);
    assert_eq!(harness.state().status()["watched"], "x.y/z");
    assert_eq!(harness.state().status()["screen"], "crawls");
    assert!(taken(harness.state_mut()).contains(&Effect::Url("/crawls?view=table".to_owned())));
}

#[test]
fn url_を書き直しても_作り物の数の引数は残す() {
    let mut harness = opened("/crawls", "?view=table&sample=300");
    assert_eq!(harness.state().status()["pages"], "300");
    harness.get_by_label("7c1e09f1").click();
    harness.run_steps(3);
    harness.get_by_label("ダッシュボード").click();
    harness.run_steps(3);
    harness.get_by_label("表").click();
    harness.run_steps(3);
    harness.get_by_label("アーカイブ").click();
    harness.run_steps(3);
    assert_eq!(
        taken(harness.state_mut()),
        [
            Effect::Url("/crawls/7c1e09f1?view=table&sample=300".to_owned()),
            Effect::Url("/crawls/7c1e09f1?view=deck&sample=300".to_owned()),
            Effect::Url("/crawls/7c1e09f1?view=table&sample=300".to_owned()),
            Effect::Visit("/archives?view=table&sample=300".to_owned()),
        ]
    );
}

/// capture-ledger の、クロール 1 つの答え（作り物）。
fn detail_json(at: usize) -> String {
    serde_json::json!({
        "crawlId": crawl_key(at),
        "seeds": ["https://example.com/"],
        "error": null,
        "maxPages": 30,
        "rules": [{ "follow": "scope:site" }],
    })
    .to_string()
}

/// capture-ledger の、ページの表の答え（作り物）。`from` 以上 `to` 未満の番号の行と、続きの印。
fn rows_json(from: usize, to: usize, next: Option<&str>) -> String {
    let pages: Vec<_> = (from..to)
        .map(|at| {
            let captured = at % 3 != 2;
            serde_json::json!({
                "id": at.to_string(),
                "url": format!("https://example.com/page-{at}"),
                "depth": 1,
                "state": if captured { "captured" } else { "failed" },
                "reason": if captured { serde_json::Value::Null } else { serde_json::json!("timeout") },
                "archiveId": if captured {
                    serde_json::json!(format!("{at:08x}-0a0a-4000-8000-00000000000a"))
                } else {
                    serde_json::Value::Null
                },
                "capturedAt": if captured { serde_json::json!("2026-12-27T00:13:05.123Z") } else { serde_json::Value::Null },
                "logCounts": null,
            })
        })
        .collect();
    serde_json::json!({ "pages": pages, "next": next }).to_string()
}

/// 表で、本物のクロールの一覧（`count` 件）を見ている画面。積んだ頼みは、取り出してある。
fn table_live(count: usize) -> App {
    let mut app = App::new(Lang::Ja, "/crawls", "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(count))));
    taken(&mut app);
    app
}

/// 開いているクロールへの頼み（詳細と、ページの表の頭）。頼みの番号は、[`plain`] と同じ 0 にしてある。
fn opening(at: usize) -> [Effect; 2] {
    [
        Effect::Ask(Ask::Crawl {
            crawl: crawl_key(at),
            turn: 0,
        }),
        Effect::Ask(Ask::Rows {
            crawl: crawl_key(at),
            after: None,
            turn: 0,
        }),
    ]
}

/// 頼みの番号を 0 にした形（何を訊いたかだけを比べる。番号は、古い答えを捨てる試験で見る）。
fn plain(effects: Vec<Effect>) -> Vec<Effect> {
    effects
        .into_iter()
        .map(|effect| match effect {
            Effect::Ask(Ask::Crawl { crawl, .. }) => Effect::Ask(Ask::Crawl { crawl, turn: 0 }),
            Effect::Ask(Ask::Rows { crawl, after, .. }) => Effect::Ask(Ask::Rows {
                crawl,
                after,
                turn: 0,
            }),
            other => other,
        })
        .collect()
}

/// 今の頼みの番号。
fn turn(app: &App) -> u32 {
    app.status()["turn"].parse().expect("頼みの番号")
}

/// 開いているクロールの詳細の答えを、今の頼みの番号で渡す。
fn tell_crawl(app: &mut App, at: usize, result: Result<String, Refusal>) {
    let turn = turn(app);
    app.tell(Answer::Crawl {
        crawl: crawl_key(at),
        turn,
        result,
    });
}

/// ページの表の答えを、今の頼みの番号で渡す。
fn tell_rows(app: &mut App, at: usize, result: Result<String, Refusal>) {
    let turn = turn(app);
    app.tell(Answer::Rows {
        crawl: crawl_key(at),
        turn,
        result,
    });
}

/// 積んだ頼みのうち、ページの表への頼み（描く間に、時が進んで積まれる、ほかの読み直しは見ない）。
fn rows_asks(app: &mut App) -> Vec<Effect> {
    plain(taken(app))
        .into_iter()
        .filter(|effect| matches!(effect, Effect::Ask(Ask::Rows { .. })))
        .collect()
}

fn rows_after(at: usize, after: &str) -> Effect {
    Effect::Ask(Ask::Rows {
        crawl: crawl_key(at),
        after: Some(after.to_owned()),
        turn: 0,
    })
}

#[test]
fn 表でクロールを開くと_詳細とページの表を読んで出す() {
    let mut app = table_live(2);
    // 表では、リンクの構成でなく、開いているクロールの詳細と、ページの表を訊く。
    app.tick(1.0);
    assert_eq!(plain(taken(&mut app)), opening(0));
    assert_eq!(app.status()["rows"], "0");
    tell_crawl(&mut app, 0, Ok(detail_json(0)));
    tell_rows(&mut app, 0, Ok(rows_json(0, ROWS_PAGE, Some("100"))));
    assert_eq!(app.status()["rows"], "100");
    // 今の時刻を渡すと、かかった時間が出る（始めてから 12.3 秒）。
    app.set_wall(1_798_330_397_423);

    let mut harness = harness(app);
    harness.get_by_label("ページの数の上限 30");
    harness.get_by_label("follow: scope:site");
    harness.get_by_label("https://example.com/page-0");
    assert_eq!(harness.query_all_by_label("12s").count(), 2);
    taken(harness.state_mut());

    // 続きを読む: 続きの印を付けて訊き、後ろに足す。
    harness.get_by_label("続きを読む").click();
    harness.run_steps(3);
    assert_eq!(rows_asks(harness.state_mut()), [rows_after(0, "100")]);
    tell_rows(harness.state_mut(), 0, Ok(rows_json(100, 150, None)));
    harness.run_steps(3);
    assert_eq!(harness.state().status()["rows"], "150");
    // 続きが無ければ、ボタンは出ない。
    assert!(harness.query_by_label("続きを読む").is_none());

    // 行の link から、そのアーカイブと、検証へ移る。
    harness
        .get_all_by_label("検証")
        .next()
        .expect("検証の link")
        .click();
    harness.run_steps(3);
    assert_eq!(harness.state().status()["screen"], "check");
    assert!(plain(taken(harness.state_mut())).contains(&Effect::Visit(
        "/check/00000000-0a0a-4000-8000-00000000000a?view=table".to_owned()
    )));
}

#[test]
fn 走っている間は_開いているクロールを読み直し_出している行の数だけ読む() {
    let mut app = table_live(1);
    app.tick(1.0);
    taken(&mut app);
    tell_crawl(&mut app, 0, Ok(detail_json(0)));
    tell_rows(&mut app, 0, Ok(rows_json(0, 100, Some("100"))));
    // 5 秒たつまでは、訊かない。
    app.tick(1.0 + LINKS_PACE - 0.1);
    assert!(!plain(taken(&mut app)).contains(&opening(0)[0]));
    // 5 秒たった: 詳細と、ページの表を頭から。
    app.tick(1.0 + LINKS_PACE);
    let asked = plain(taken(&mut app));
    assert!(asked.contains(&opening(0)[0]) && asked.contains(&opening(0)[1]));
    // 答えを待つ間は、重ねて訊かない。読み直している途中も、前の行を出したまま。
    app.tick(1.0 + LINKS_PACE * 3.0);
    assert!(!plain(taken(&mut app)).contains(&opening(0)[0]));
    assert_eq!(app.status()["rows"], "100");
    tell_crawl(&mut app, 0, Ok(detail_json(0)));
    // 頭の 100 行で、出していた数に足りたので、続きは訊かない。
    tell_rows(&mut app, 0, Ok(rows_json(0, 100, Some("100"))));
    assert_eq!(plain(taken(&mut app)), []);
    assert_eq!(app.status()["rows"], "100");
}

#[test]
fn 終わったクロールは_読めたら読み直さず_読めなければ訊き直す() {
    let mut app = App::new(Lang::Ja, "/crawls", "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
    taken(&mut app);
    app.tick(1.0);
    assert_eq!(plain(taken(&mut app)), opening(0));
    // ページの表を読めなかった: 訳を出し、間を延ばして訊き直す（終わった後に、続けて読めない時は、5 秒の 2 倍ずつ）。
    let refused = || {
        Err(Refusal::Status {
            status: 502,
            body: "{}".to_owned(),
        })
    };
    tell_crawl(&mut app, 0, Ok(detail_json(0)));
    tell_rows(&mut app, 0, refused());
    app.tick(1.0 + LINKS_PACE);
    assert!(!plain(taken(&mut app)).contains(&opening(0)[0]));
    app.tick(1.0 + LINKS_PACE * 2.0);
    let asked = plain(taken(&mut app));
    assert!(asked.contains(&opening(0)[0]) && asked.contains(&opening(0)[1]));
    // また読めない（詳細も、ページも）: 1 回と数えて、次は、4 倍の間。
    tell_crawl(&mut app, 0, refused());
    tell_rows(&mut app, 0, refused());
    let again = 1.0 + LINKS_PACE * 2.0;
    app.tick(again + LINKS_PACE * 3.0);
    assert!(!plain(taken(&mut app)).contains(&opening(0)[0]));
    app.tick(again + LINKS_PACE * 4.0);
    let asked = plain(taken(&mut app));
    assert!(asked.contains(&opening(0)[0]) && asked.contains(&opening(0)[1]));
    tell_crawl(&mut app, 0, Ok(detail_json(0)));
    tell_rows(&mut app, 0, Ok(rows_json(0, 3, None)));
    assert_eq!(app.status()["rows"], "3");
    // 読めた: もう訊かない。
    for now in [100.0, 200.0] {
        app.tick(now);
        assert!(!plain(taken(&mut app)).contains(&opening(0)[0]), "{now}");
    }
    // サインインが切れた、と server が言えば、サインインへ移る。
    let mut app = table_live(1);
    app.tick(1.0);
    taken(&mut app);
    tell_rows(&mut app, 0, Err(signed_out()));
    assert_eq!(
        plain(taken(&mut app)),
        [Effect::Go(
            "/login?back=%2Fcrawls%3Fview%3Dtable".to_owned()
        )]
    );
}

#[test]
fn クロールを替えて戻っても_前の頼みの答えは捨てて_表は頭から() {
    // 終わったクロールを開いて、頭の 100 行を読み、「続きを読む」を押した。
    let mut app = App::new(Lang::Ja, "/crawls", "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(2), 0))));
    app.tick(1.0);
    tell_crawl(&mut app, 0, Ok(detail_json(0)));
    tell_rows(&mut app, 0, Ok(rows_json(0, 100, Some("100"))));
    let mut harness = harness(app);
    harness.get_by_label("続きを読む").click();
    harness.run_steps(3);
    let before = turn(harness.state());
    // 続きの答えが届く前に、別のクロールを開いて、すぐ戻る。
    for at in [1, 0] {
        harness
            .state_mut()
            .open(&format!("/crawls/{}", crawl_key(at)), "?view=table");
        harness.run_steps(3);
    }
    let app = harness.state_mut();
    assert_eq!(app.status()["rows"], "0");
    assert!(turn(app) > before);
    // 遅れて届いた、前の頼みの「続き」の答え（100 行目から）は、捨てる（頭の答えとして受けない）。
    app.tell(Answer::Rows {
        crawl: crawl_key(0),
        turn: before,
        result: Ok(rows_json(100, 200, None)),
    });
    assert_eq!(app.status()["rows"], "0");
    // 前の頼みの詳細の答えも、捨てる（今の頼みの答えを待ち続ける）。
    app.tell(Answer::Crawl {
        crawl: crawl_key(0),
        turn: before,
        result: Err(Refusal::Unreachable),
    });
    // 今の頼みの答えを受ける。
    tell_crawl(app, 0, Ok(detail_json(0)));
    tell_rows(app, 0, Ok(rows_json(0, 100, Some("100"))));
    assert_eq!(app.status()["rows"], "100");
    harness.run_steps(3);
    harness.get_by_label("https://example.com/page-0");
    harness.get_by_label("ページの数の上限 30");
}

#[test]
fn 開くクロールを替えたら_前の物を捨てて訊き_前の答えは捨てる() {
    let mut harness = harness({
        let mut app = table_live(3);
        app.tick(1.0);
        tell_crawl(&mut app, 0, Ok(detail_json(0)));
        tell_rows(&mut app, 0, Ok(rows_json(0, 5, None)));
        taken(&mut app);
        app
    });
    assert_eq!(harness.state().status()["rows"], "5");
    harness.get_by_label("00000002").click();
    harness.run_steps(3);
    // 前のクロールの行は捨て、選んだクロールを訊く。
    assert_eq!(harness.state().status()["rows"], "0");
    let asked = plain(taken(harness.state_mut()));
    assert!(asked.contains(&opening(2)[0]) && asked.contains(&opening(2)[1]));
    // 前のクロールの答えが、後から届いても、捨てる。
    tell_rows(harness.state_mut(), 0, Ok(rows_json(0, 9, None)));
    assert_eq!(harness.state().status()["rows"], "0");
    tell_rows(harness.state_mut(), 2, Ok(rows_json(0, 2, None)));
    assert_eq!(harness.state().status()["rows"], "2");
    // 卓・空間を見ている間は、ページの表を訊かない（リンクの構成を訊く）。
    let mut app = watching(1);
    app.tick(1.0);
    assert_eq!(
        plain(taken(&mut app)),
        [Effect::Ask(Ask::Links(crawl_key(0)))]
    );
}

#[test]
fn 読み直しで_出している行が多ければ_続きも読んでから入れ替える() {
    let mut app = table_live(1);
    app.tick(1.0);
    taken(&mut app);
    tell_rows(&mut app, 0, Ok(rows_json(0, 100, Some("100"))));
    tell_crawl(&mut app, 0, Ok(detail_json(0)));
    // 続きを読んで、150 行を出している。
    let mut harness = harness(app);
    harness.get_by_label("続きを読む").click();
    harness.run_steps(3);
    taken(harness.state_mut());
    tell_rows(harness.state_mut(), 0, Ok(rows_json(100, 150, Some("150"))));
    let app = harness.state_mut();
    assert_eq!(app.status()["rows"], "150");
    // 読み直し: 頭の 100 行では足りないので、続きも訊く。読み終えるまで、前の 150 行を出したまま。
    app.tick(100.0);
    taken(app);
    tell_rows(app, 0, Ok(rows_json(0, 100, Some("100"))));
    assert_eq!(plain(taken(app)), [rows_after(0, "100")]);
    assert_eq!(app.status()["rows"], "150");
    tell_rows(app, 0, Ok(rows_json(100, 160, Some("160"))));
    assert_eq!(plain(taken(app)), []);
    assert_eq!(app.status()["rows"], "160");
}

/// 表の「新しいクロール」を開いた画面（サインインして、鍵の種を持ち、始めてよいと分かっている）。
fn ready_to_start() -> App {
    let mut app = App::new(Lang::Ja, "/start", "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(1))));
    app.set_key_seed("seed".to_owned());
    app.tell(Answer::Me(Ok(
        r#"{"subject":"alice","canSubmit":true}"#.to_owned()
    )));
    taken(&mut app);
    app
}

/// 起点 1 つの欄。
fn form_of(seeds: &str, follow: bool) -> Form {
    Form {
        seeds: seeds.to_owned(),
        follow,
        ..Form::default()
    }
}

/// 確かめの行き先（起点 `https://example.com/`・同じホストを辿る）。
const CHECK_TARGET: &str =
    "/api/crawl-rules/check?seed=https%3A%2F%2Fexample.com%2F&rule=follow%3Asame-host";

#[test]
fn 新しいクロールの欄から_クロールを始めて_そのクロールの画面へ移る() {
    let mut app = ready_to_start();
    app.fill(form_of("https://example.com/", false));
    app.press_start();
    assert_eq!(
        starts(&mut app),
        [(
            r#"{"maxDepth":0,"seeds":["https://example.com/"]}"#.to_owned(),
            "seed-1".to_owned()
        )]
    );
    assert_eq!(app.status()["start"], "sending");
    // 答えを待つ間は、もう 1 度押しても、送らない。
    app.press_start();
    assert_eq!(starts(&mut app), []);

    // 始めた: 始めたクロールの画面へ移る（履歴を増やす）。起点の欄は、空にする。
    app.tell(Answer::Started(Ok(
        serde_json::json!({ "crawlId": STARTED }).to_string(),
    )));
    assert_eq!(
        taken(&mut app),
        [Effect::Visit(format!("/crawls/{STARTED}?view=table"))]
    );
    assert_eq!(app.status()["screen"], "crawl");
    app.open("/start", "?view=table");
    app.press_start();
    assert_eq!(starts(&mut app), []);
    harness(app).get_by_label("起点の URL を、1 つ以上書く");
}

#[test]
fn 乱数を記録する_の印を入れて始めると_本文に入り_詳細に_記録したと出る() {
    let app = ready_to_start();
    let mut shown = harness(app);
    shown
        .state_mut()
        .fill(form_of("https://example.com/", false));
    shown.run_steps(3);
    // 印を入れる（巻く枠の下に在るので、そこまで巻いてから押す）。
    shown.get_by_label("乱数を記録する").scroll_to_me();
    shown.run_steps(3);
    shown.get_by_label("乱数を記録する").click();
    shown.run_steps(3);
    shown.state_mut().press_start();
    assert_eq!(
        starts(shown.state_mut()),
        [(
            r#"{"maxDepth":0,"recordRandom":true,"seeds":["https://example.com/"]}"#.to_owned(),
            "seed-1".to_owned()
        )]
    );

    // クロールの詳細: 乱数を記録するクロールには、そう出す。そうでないクロールには、出さない。
    for (recorded, count) in [(true, 1), (false, 0)] {
        let mut app = table_live(1);
        app.tick(1.0);
        let mut detail: serde_json::Value = serde_json::from_str(&detail_json(0)).unwrap();
        detail["recordRandom"] = serde_json::json!(recorded);
        tell_crawl(&mut app, 0, Ok(detail.to_string()));
        tell_rows(&mut app, 0, Ok(rows_json(0, 3, None)));
        let shown = harness(app);
        assert_eq!(shown.query_all_by_label("乱数を記録した").count(), count);
    }
}

#[test]
fn 辿る時は_型の規則と_書いた上限を送る() {
    let mut app = ready_to_start();
    app.fill(Form {
        seeds: "https://example.com/\nhttps://example.org/".to_owned(),
        follow: true,
        rows: Preset::SiteAndOneHop.rows(),
        max_depth: "2".to_owned(),
        max_pages: "40".to_owned(),
        ..Form::default()
    });
    app.press_start();
    assert_eq!(
        starts(&mut app),
        [(
            r#"{"maxDepth":2,"maxPages":40,"rules":[{"follow":"same-site"},{"capture":"any"}],"seeds":["https://example.com/","https://example.org/"]}"#
                .to_owned(),
            "seed-1".to_owned()
        )]
    );
}

#[test]
fn 欄を読めない時は_送らずに_訳を出す() {
    let mut app = ready_to_start();
    let mut form = form_of("https://example.com/", true);
    form.max_depth = "99".to_owned();
    app.fill(form);
    app.press_start();
    assert_eq!(starts(&mut app), []);
    assert_eq!(app.status()["start"], "idle");
    harness(app).get_by_label("最大の深さは、0〜10 の数で書く: 「99」");
}

#[test]
fn 走っているクロールが在る時と_届いたか分からない時の扱いは_コマンドの行と同じ() {
    let mut app = ready_to_start();
    app.fill(form_of("https://example.com/", false));
    app.press_start();
    assert_eq!(starts(&mut app).len(), 1);
    // 届いたか分からない（5xx）: 同じ欄でもう 1 度押せば、同じ鍵で送り直す。
    app.tell(Answer::Started(Err(Refusal::Status {
        status: 502,
        body: String::new(),
    })));
    assert_eq!(app.status()["screen"], "start");
    app.press_start();
    assert_eq!(starts(&mut app)[0].1, "seed-1");
    // 走っているクロールが在る（409）: 訳を出し、控えを捨てる（欄は残す）。次は、新しい鍵。
    app.tell(Answer::Started(Err(Refusal::Status {
        status: 409,
        body: serde_json::json!({ "error": "busy", "crawlId": STARTED }).to_string(),
    })));
    assert_eq!(app.status()["screen"], "start");
    app.press_start();
    assert_eq!(starts(&mut app)[0].1, "seed-2");
}

#[test]
fn 始める権限が無い人は_始めるボタンを押せない() {
    let mut app = ready_to_start();
    app.tell(Answer::Me(Ok(
        r#"{"subject":"alice","canSubmit":false}"#.to_owned()
    )));
    app.fill(form_of("https://example.com/", false));
    let mut harness = harness(app);
    harness.get_by_label("クロールを始める").click();
    harness.run_steps(3);
    assert_eq!(starts(harness.state_mut()), []);
}

#[test]
fn 起点が空の時と_確かめが始められないと言う時は_始めるボタンを押せない() {
    // 「クロールを始める」を押して、積まれた、始める要求の数。
    let pressed = |app: App| {
        let mut harness = harness(app);
        harness.get_by_label("クロールを始める").click();
        harness.run_steps(3);
        starts(harness.state_mut()).len()
    };
    // 辿る欄を書いて、確かめの答えを受けた画面。
    let checked = |result: Result<String, Refusal>| {
        let mut app = ready_to_start();
        app.tick(10.0);
        app.fill(form_of("https://example.com/", true));
        app.tick(10.0 + CHECK_DELAY);
        app.tell(Answer::Check {
            target: CHECK_TARGET.to_owned(),
            result,
        });
        app
    };
    // 起点が空。
    assert_eq!(pressed(ready_to_start()), 0);
    // 辿るのに、確かめが「始められない」と答えた。
    let refused = r#"{"ok":false,"seeds":[{"url":"https://example.com/","valid":true,"followed":false}],"rules":[]}"#;
    assert_eq!(pressed(checked(Ok(refused.to_owned()))), 0);
    // 確かめが通れば、押せる。
    let fine = r#"{"ok":true,"seeds":[{"url":"https://example.com/","valid":true,"followed":true}],"rules":[]}"#;
    assert_eq!(pressed(checked(Ok(fine.to_owned()))), 1);
    // 確かめられなかった時は、止めない（始める時に、capture-ledger が言う）。
    assert_eq!(pressed(checked(Err(Refusal::Unreachable))), 1);
}

#[test]
fn 始めるボタンを押すと_欄の中身を送る() {
    let mut app = ready_to_start();
    app.fill(form_of("https://example.com/", false));
    let mut harness = harness(app);
    // 欄の名と、選ぶ物が出ている。
    harness.get_by_label("このページだけ");
    harness.get_by_label("リンクを辿る");
    harness.get_by_label("クロールを始める").click();
    harness.run_steps(3);
    assert_eq!(
        starts(harness.state_mut()),
        [(
            r#"{"maxDepth":0,"seeds":["https://example.com/"]}"#.to_owned(),
            "seed-1".to_owned()
        )]
    );
}

#[test]
fn 辿る欄を書いたら_少し待ってから_起点と規則を確かめる() {
    let mut app = ready_to_start();
    app.tick(10.0);
    taken(&mut app);
    // 辿らない時は、確かめない。
    app.fill(form_of("https://example.com/", false));
    assert_eq!(app.status()["check"], "none");
    // 辿る: 打ち終えるのを待ってから、1 度だけ訊く。
    app.fill(form_of("https://example.com/", true));
    assert_eq!(app.status()["check"], "asking");
    app.tick(10.0 + CHECK_DELAY / 2.0);
    assert!(!taken(&mut app).contains(&Effect::Ask(Ask::Check(CHECK_TARGET.to_owned()))));
    app.tick(10.0 + CHECK_DELAY);
    assert!(taken(&mut app).contains(&Effect::Ask(Ask::Check(CHECK_TARGET.to_owned()))));
    app.tick(10.0 + CHECK_DELAY * 3.0);
    assert!(
        !taken(&mut app)
            .iter()
            .any(|effect| matches!(effect, Effect::Ask(Ask::Check(_))))
    );

    // 答え: 通る。
    app.tell(Answer::Check {
        target: CHECK_TARGET.to_owned(),
        result: Ok(serde_json::json!({
            "ok": true,
            "seeds": [{ "url": "https://example.com/", "valid": true, "site": "example.com", "followed": true }],
            "rules": [],
        })
        .to_string()),
    });
    assert_eq!(app.status()["check"], "ok");
    harness(app).get_by_label("起点と規則は、通る（サイト: example.com）");
}

#[test]
fn 欄を替えたら_確かめ直し_前の答えは捨てる() {
    let mut app = ready_to_start();
    app.tick(10.0);
    app.fill(form_of("https://example.com/", true));
    app.tick(10.0 + CHECK_DELAY);
    taken(&mut app);
    // 答えが届く前に、欄を替えた。
    let mut form = form_of("https://example.com/", true);
    form.rows = Preset::Any.rows();
    app.fill(form);
    assert_eq!(app.status()["check"], "asking");
    // 前の行き先の答えは、捨てる。
    app.tell(Answer::Check {
        target: CHECK_TARGET.to_owned(),
        result: Ok(r#"{"ok":true,"seeds":[],"rules":[]}"#.to_owned()),
    });
    assert_eq!(app.status()["check"], "asking");
    app.tick(11.0);
    let target = "/api/crawl-rules/check?seed=https%3A%2F%2Fexample.com%2F&rule=follow%3Aany";
    assert!(taken(&mut app).contains(&Effect::Ask(Ask::Check(target.to_owned()))));
    // 断られる形: 訳を出す。
    app.tell(Answer::Check {
        target: target.to_owned(),
        result: Ok(serde_json::json!({
            "ok": false,
            "seeds": [{ "url": "https://example.com/", "valid": true, "site": "example.com", "followed": false }],
            "rules": [],
        })
        .to_string()),
    });
    assert_eq!(app.status()["check"], "bad");
    let harness = harness(app);
    harness.get_by_label("起点が、辿る規則に当たらない: https://example.com/");
    harness.get_by_label("このままでは、capture-ledger が断る");
}

#[test]
fn 確かめられない時も_始める事は止めない() {
    let mut app = ready_to_start();
    app.tick(10.0);
    app.fill(form_of("https://example.com/", true));
    app.tick(10.0 + CHECK_DELAY);
    taken(&mut app);
    app.tell(Answer::Check {
        target: CHECK_TARGET.to_owned(),
        result: Err(Refusal::Status {
            status: 502,
            body: String::new(),
        }),
    });
    assert_eq!(app.status()["check"], "failed");
    app.press_start();
    assert_eq!(starts(&mut app).len(), 1);

    // 起点が多すぎて、行き先が長すぎる時は、訊かずに、訳を出す。
    let mut app = ready_to_start();
    app.tick(10.0);
    let seeds: Vec<String> = (0..400)
        .map(|at| format!("https://example.com/a/long/path/{at}"))
        .collect();
    app.fill(form_of(&seeds.join("\n"), true));
    assert_eq!(app.status()["check"], "too-long");
    app.tick(20.0);
    assert!(
        !taken(&mut app)
            .iter()
            .any(|effect| matches!(effect, Effect::Ask(Ask::Check(_))))
    );
}

#[test]
fn サインインしていない時は_確かめず_始めずに_訳を出す() {
    let mut app = App::new(Lang::Ja, "/start", "?view=table");
    app.tell(Answer::Health(Ok(
        r#"{"ok":true,"signIn":"off","signedIn":null}"#.to_owned(),
    )));
    app.fill(form_of("https://example.com/", true));
    assert_eq!(app.status()["check"], "none");
    app.press_start();
    assert_eq!(starts(&mut app), []);
}

/// capture-ledger の、アーカイブの一覧の答え（作り物）。`from` 番から `to` 番の前まで。`next` は、続きの印の id。
fn archives_json(from: usize, to: usize, next: Option<&str>) -> String {
    let archives: Vec<_> = (from..to).map(archive_item).collect();
    let next =
        next.map(|id| serde_json::json!({ "before": "2026-12-20T01:02:03.456Z", "beforeId": id }));
    serde_json::json!({ "archives": archives, "next": next }).to_string()
}

fn archive_key(at: usize) -> String {
    format!("{at:08x}-7b2f-4000-8000-000000000004")
}

fn archive_item(at: usize) -> serde_json::Value {
    serde_json::json!({
        "id": archive_key(at),
        "taskId": format!("task-{at}"),
        "sourceUrl": format!("https://example.com/archived-{at}"),
        "labels": ["docs"],
        "waczComplete": if at == 1 { serde_json::Value::Null } else { serde_json::json!(at != 2) },
        "capturedAt": "2026-12-27T00:13:05.123Z",
        "objectKey": format!("archives/{at}.wacz"),
        "screenshot": if at == 0 { serde_json::json!({ "stage": "after-load", "bytes": 4096 }) } else { serde_json::Value::Null },
    })
}

/// 表の「アーカイブ」を開いた画面（サインインして、始めてよいと分かっている）。走っているクロールは無い（読み直しの
/// 間は、30 秒）。
fn archives_open(search: &str) -> App {
    let mut app = App::new(Lang::Ja, "/archives", search);
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
    app.tell(Answer::Me(Ok(
        r#"{"subject":"alice","canSubmit":true}"#.to_owned()
    )));
    taken(&mut app);
    app
}

/// 積んだ頼みのうち、アーカイブへの頼み（一覧と、1 つ）。
fn archive_asks(app: &mut App) -> Vec<Effect> {
    taken(app)
        .into_iter()
        .filter(|effect| matches!(effect, Effect::Ask(Ask::Archives(_) | Ask::Archive(_))))
        .collect()
}

fn asks_archives(target: &str) -> Effect {
    Effect::Ask(Ask::Archives(target.to_owned()))
}

#[test]
fn アーカイブを開くと_一覧を訊いて出し_続きを読める() {
    let mut app = archives_open("?view=table");
    app.tick(1.0);
    assert_eq!(archive_asks(&mut app), [asks_archives("/api/archives")]);
    // 答えを待つ間は、もう 1 度訊かない。
    app.tick(2.0);
    assert_eq!(archive_asks(&mut app), []);
    app.tell(Answer::Archives {
        target: "/api/archives".to_owned(),
        result: Ok(archives_json(0, 50, Some(&archive_key(49)))),
    });
    assert_eq!(app.status()["archives"], "50");

    let mut harness = harness(app);
    harness.get_by_label("https://example.com/archived-0");
    // 完全かが分からない行（null）は「−」。不完全とは別。
    assert_eq!(harness.query_all_by_label("不完全").count(), 1);
    taken(harness.state_mut());
    // 続きを読む: 続きの印を付けて訊き、後ろに足す（重なった行は、1 つにする）。
    harness.get_by_label("続きを読む").click();
    harness.run_steps(3);
    let more = format!(
        "/api/archives?before=2026-12-20T01%3A02%3A03.456Z&beforeId={}",
        archive_key(49)
    );
    assert_eq!(archive_asks(harness.state_mut()), [asks_archives(&more)]);
    harness.state_mut().tell(Answer::Archives {
        target: more,
        result: Ok(archives_json(49, 70, None)),
    });
    assert_eq!(harness.state().status()["archives"], "70");
    harness.run_steps(3);
    // 続きが無くなったら、ボタンを出さない。
    assert!(harness.query_by_label("続きを読む").is_none());

    // 読み直す: 頭を読み直す。続きで読んだ行と、頭から押し出された行は、残す（新しい頭が 3 行でも、70 行のまま）。
    harness.get_by_label("読み直す").click();
    harness.run_steps(3);
    assert_eq!(
        archive_asks(harness.state_mut()),
        [asks_archives("/api/archives")]
    );
    harness.state_mut().tell(Answer::Archives {
        target: "/api/archives".to_owned(),
        result: Ok(archives_json(0, 3, Some(&archive_key(2)))),
    });
    assert_eq!(harness.state().status()["archives"], "70");
    harness.run_steps(3);
    // 続きの印は、続きの答えの物のまま（頭の答えの印に、戻さない）。
    assert!(harness.query_by_label("続きを読む").is_none());
}

#[test]
fn アーカイブの頭は_間を置いて読み直し_新しい行を頭に足す() {
    let mut app = archives_open("?view=table");
    app.tick(1.0);
    taken(&mut app);
    app.tell(Answer::Archives {
        target: "/api/archives".to_owned(),
        result: Ok(archives_json(1, 3, None)),
    });
    // 間（走っているクロールが無ければ 30 秒）が過ぎるまでは、訊かない。
    app.tick(1.0 + CRAWLS_PACE_IDLE - 0.1);
    assert_eq!(archive_asks(&mut app), []);
    app.tick(1.0 + CRAWLS_PACE_IDLE);
    assert_eq!(archive_asks(&mut app), [asks_archives("/api/archives")]);
    // 新しいアーカイブ（0 番）が、頭に入った。
    app.tell(Answer::Archives {
        target: "/api/archives".to_owned(),
        result: Ok(archives_json(0, 3, None)),
    });
    assert_eq!(app.status()["archives"], "3");
    // ほかの画面に居る間は、読み直さない。
    app.open("/crawls", "?view=table");
    app.tick(500.0);
    assert_eq!(archive_asks(&mut app), []);
}

#[test]
fn url_の条件で絞り_capture_ledger_へ_その条件で訊く() {
    let mut app =
        archives_open("?view=table&url=example.com&since=2026-12-01&until=2026-12-27&complete=no");
    app.tick(1.0);
    // 「まで」は、次の日の 0 時（含まない）。暦を渡さなければ、UTC。
    let target = "/api/archives?url=example.com&since=2026-12-01T00%3A00%3A00.000Z&until=2026-12-28T00%3A00%3A00.000Z&complete=no";
    assert_eq!(archive_asks(&mut app), [asks_archives(target)]);
    app.tell(Answer::Archives {
        target: target.to_owned(),
        result: Ok(archives_json(0, 0, None)),
    });
    let harness = harness(app);
    harness.get_by_label("条件に当たるアーカイブは無い");
    harness.get_by_label("条件を消す");
}

#[test]
fn 絞ると_url_を進め_前の行を捨てて訊き直し_前の答えは捨てる() {
    let mut app = archives_open("?view=table");
    app.tick(1.0);
    taken(&mut app);
    // 答えが届く前に、絞った。
    app.filter(Conditions {
        url: "  example.org ".to_owned(),
        complete: Some(Complete::Yes),
        ..Conditions::default()
    });
    assert_eq!(
        taken(&mut app),
        [Effect::Visit(
            "/archives?view=table&url=example.org&complete=yes".to_owned()
        )]
    );
    app.tell(Answer::Archives {
        target: "/api/archives".to_owned(),
        result: Ok(archives_json(0, 5, None)),
    });
    assert_eq!(app.status()["archives"], "0");
    app.tick(2.0);
    let target = "/api/archives?url=example.org&complete=yes";
    assert_eq!(archive_asks(&mut app), [asks_archives(target)]);
    app.tell(Answer::Archives {
        target: target.to_owned(),
        result: Ok(archives_json(0, 2, None)),
    });
    assert_eq!(app.status()["archives"], "2");

    // 同じ条件でもう 1 度絞っても、URL は進めない（読み直すだけ）。
    app.filter(Conditions {
        url: "example.org".to_owned(),
        complete: Some(Complete::Yes),
        ..Conditions::default()
    });
    assert_eq!(taken(&mut app), []);
    app.tick(3.0);
    assert_eq!(archive_asks(&mut app), [asks_archives(target)]);

    // 「戻る」で、条件の無い URL に戻ったら、条件を解いて訊き直す。
    app.open("/archives", "?view=table");
    app.tick(4.0);
    assert_eq!(archive_asks(&mut app), [asks_archives("/api/archives")]);
}

#[test]
fn 読めない日の欄では_絞らずに_訳を出す() {
    let mut app = archives_open("?view=table");
    app.tick(1.0);
    taken(&mut app);
    app.filter(Conditions {
        since: "2026-02-30".to_owned(),
        ..Conditions::default()
    });
    assert_eq!(taken(&mut app), []);
    harness(app).get_by_label("日は、YYYY-MM-DD の形で、暦に在る日を書く: 「2026-02-30」");
}

#[test]
fn アーカイブの一覧を訊けない時は_訳を出し_前の行を残す() {
    let mut app = archives_open("?view=table");
    app.tick(1.0);
    app.tell(Answer::Archives {
        target: "/api/archives".to_owned(),
        result: Ok(archives_json(0, 4, None)),
    });
    let mut harness = harness(app);
    harness.get_by_label("読み直す").click();
    harness.run_steps(3);
    harness.state_mut().tell(Answer::Archives {
        target: "/api/archives".to_owned(),
        result: Err(Refusal::Status {
            status: 502,
            body: String::new(),
        }),
    });
    harness.run_steps(3);
    assert_eq!(harness.state().status()["archives"], "4");
    harness.get_by_label("server が 502 で答えた");
}

#[test]
fn アーカイブ_1_つを開くと_訊いて出し_絵と検証へ行ける() {
    let id = archive_key(0);
    let mut app = App::new(Lang::Ja, &format!("/archives/{id}"), "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(1))));
    taken(&mut app);
    app.tick(1.0);
    assert_eq!(
        archive_asks(&mut app),
        [Effect::Ask(Ask::Archive(id.clone()))]
    );
    app.tell(Answer::Archive {
        id: id.clone(),
        result: Ok(serde_json::json!({ "archive": archive_item(0) }).to_string()),
    });

    let mut harness = harness(app);
    harness.get_by_label("ARCHIVE / 00000000");
    harness.get_by_label("https://example.com/archived-0");
    harness.get_by_label("archives/0.wacz");
    taken(harness.state_mut());
    // 絵は、新しいタブで開く。
    harness.get_by_label("絵を新しいタブで開く").click();
    harness.run_steps(3);
    assert!(taken(harness.state_mut()).contains(&Effect::Open(format!(
        "/api/archives/{id}/screenshots/after-load"
    ))));
    // 検証の画面へ移る。
    harness.get_by_label("検証する").click();
    harness.run_steps(3);
    assert!(taken(harness.state_mut()).contains(&Effect::Visit(format!("/check/{id}?view=table"))));
    assert_eq!(harness.state().status()["screen"], "check");
}

#[test]
fn 一覧から開いたアーカイブは_答えの前に_読めている行を出し_一覧へ戻ると条件を保つ() {
    let mut app = archives_open("?view=table&complete=yes");
    app.tick(1.0);
    app.tell(Answer::Archives {
        target: "/api/archives?complete=yes".to_owned(),
        result: Ok(archives_json(3, 4, None)),
    });
    let mut harness = harness(app);
    taken(harness.state_mut());
    harness.get_by_label("開く").click();
    harness.run_steps(3);
    let id = archive_key(3);
    let effects = taken(harness.state_mut());
    assert!(effects.contains(&Effect::Visit(format!("/archives/{id}?view=table"))));
    assert!(effects.contains(&Effect::Ask(Ask::Archive(id.clone()))));
    // 訊いた答えが届く前に、一覧で読めた行を出す。
    harness.get_by_label("https://example.com/archived-3");
    // 一覧へ戻ると、条件の付いた URL へ戻り、頭から読み直す。
    harness.get_by_label("← アーカイブの一覧へ").click();
    harness.run_steps(3);
    let effects = taken(harness.state_mut());
    assert!(effects.contains(&Effect::Visit(
        "/archives?view=table&complete=yes".to_owned()
    )));
    assert!(effects.contains(&asks_archives("/api/archives?complete=yes")));
}

#[test]
fn クロールを始められない人には_絞りと続きを出さず_url_の条件も送らない() {
    // 絞りの付いた URL（人から送られた link）を開いた。始められるかは、まだ分かっていない。
    let mut app = App::new(Lang::Ja, "/archives", "?view=table&complete=no");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
    taken(&mut app);
    app.tick(1.0);
    assert_eq!(
        archive_asks(&mut app),
        [asks_archives("/api/archives?complete=no")]
    );
    // 始められない人と分かった: capture-ledger は、その人が絞ると、空で答える。条件を外して、読み直す。
    app.tell(Answer::Me(Ok(
        r#"{"subject":"alice","canSubmit":false}"#.to_owned()
    )));
    app.tick(2.0);
    assert_eq!(archive_asks(&mut app), [asks_archives("/api/archives")]);
    // 条件を付けた方の答え（空）が、後から届いても、受けない。
    app.tell(Answer::Archives {
        target: "/api/archives?complete=no".to_owned(),
        result: Ok(archives_json(0, 0, None)),
    });
    app.tell(Answer::Archives {
        target: "/api/archives".to_owned(),
        result: Ok(archives_json(0, 50, Some(&archive_key(49)))),
    });
    assert_eq!(app.status()["archives"], "50");
    let mut harness = harness(app);
    assert!(harness.query_by_label("絞る").is_none());
    assert!(harness.query_by_label("続きを読む").is_none());
    harness.get_by_label("この URL の絞りの条件は、使っていない");
    // 読み直しも、条件を付けない。
    taken(harness.state_mut());
    harness.get_by_label("読み直す").click();
    harness.run_steps(3);
    assert_eq!(
        archive_asks(harness.state_mut()),
        [asks_archives("/api/archives")]
    );
}

#[test]
fn 撮らなかった絵と_傷の在る絵には_開くボタンを出さず_訳を出す() {
    let id = archive_key(0);
    for (shot, said) in [
        (
            serde_json::json!({ "stage": "after-load", "skipped": "too-large", "bytes": 9 }),
            "絵は、撮らなかった（too-large）",
        ),
        (
            serde_json::json!({ "stage": "after-load", "problem": "digest mismatch" }),
            "絵に、傷が在る（digest mismatch）",
        ),
    ] {
        let mut app = App::new(Lang::Ja, &format!("/archives/{id}"), "?view=table");
        app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
        app.tell(Answer::Crawls(Ok(crawls_json(1))));
        app.tick(1.0);
        let mut item = archive_item(0);
        item["screenshot"] = shot;
        app.tell(Answer::Archive {
            id: id.clone(),
            result: Ok(serde_json::json!({ "archive": item }).to_string()),
        });
        let harness = harness(app);
        harness.get_by_label(said);
        assert!(harness.query_by_label("絵を新しいタブで開く").is_none());
    }
}

#[test]
fn サインインの戻り先に_絞りの条件を残す() {
    let mut app = archives_open("?view=table&complete=unknown");
    app.tick(1.0);
    taken(&mut app);
    app.tell(Answer::Archives {
        target: "/api/archives?complete=unknown".to_owned(),
        result: Err(signed_out()),
    });
    assert_eq!(
        taken(&mut app),
        [Effect::Go(
            "/login?back=%2Farchives%3Fview%3Dtable%26complete%3Dunknown".to_owned()
        )]
    );
}

/// 検証の報告（作り物）。`rules` は、rule の名と結果。落ちた rule には、指摘を 1 件付ける。
fn report_json(profile: &str, rules: &[(&str, &str)]) -> String {
    let rules: Vec<_> = rules
        .iter()
        .map(|(name, outcome)| {
            serde_json::json!({
                "rule": name,
                "outcome": outcome,
                "counts": { "error": u8::from(*outcome == "failed"), "warning": u8::from(*outcome == "warned"), "info": 0 },
                "conformance": "MUST",
                "description": format!("{name} の説明"),
                "docs": [{ "label": "WACZ 1.1.1", "url": "https://example.com/wacz" }],
                "reason": if *outcome == "skipped" { serde_json::json!("profile-version") } else { serde_json::Value::Null },
                "range": if *outcome == "skipped" { serde_json::json!(">=1.11.0") } else { serde_json::Value::Null },
            })
        })
        .collect();
    serde_json::json!({
        "validatorVersion": "0.63.0",
        "profile": { "name": profile },
        "summary": { "passed": 0, "failed": 0, "warnings": 0, "info": 0, "durationMs": 41.6 },
        "issues": [{
            "rule": "cdxj/offsets", "severity": "error", "message": "位置が合わない",
            "location": { "entry": "indexes/index.cdx", "line": 3, "offset": 120 },
            "specUrl": "https://example.com/spec#cdxj",
        }],
        "entries": [
            { "path": "datapackage.json", "present": true, "uncompressedSize": 812, "issues": [] },
            { "path": "pages/pages.jsonl", "present": false, "issues": [] },
        ],
        "rules": rules,
        "stats": { "warcRecordCount": 12, "warcArchiveBytes": 3456, "hosts": ["example.com", "example.org"] },
    })
    .to_string()
}

/// 表の「検証」を開いた画面（サインインしている）。`tail` は、path の終わり（profile。既定なら空）。
fn check_open(tail: &str) -> App {
    let mut app = App::new(
        Lang::Ja,
        &format!("/check/{}{tail}", archive_key(0)),
        "?view=table",
    );
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(1))));
    taken(&mut app);
    app
}

/// 積んだ頼みのうち、検証の頼み（profile）。
fn validates(app: &mut App) -> Vec<Profile> {
    taken(app)
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Validate { archive, profile } => {
                assert_eq!(archive, archive_key(0));
                Some(profile)
            }
            _ => None,
        })
        .collect()
}

fn validated(profile: Profile, result: Result<String, Refusal>) -> Answer {
    Answer::Validated {
        archive: archive_key(0),
        profile,
        result,
    }
}

#[test]
fn 検証の画面を開くと_検証を頼み_結論と_rule_を出す() {
    let mut app = check_open("");
    app.tick(1.0);
    assert_eq!(validates(&mut app), [Profile::Spec]);
    assert_eq!(app.status()["validation"], "asking");
    // 答えを待つ間は、もう 1 度頼まない。
    app.tick(2.0);
    assert_eq!(validates(&mut app), []);
    let rules = [
        ("package/files", "passed"),
        ("cdxj/offsets", "failed"),
        ("package/datapackage", "warned"),
        ("browserhive/profile", "skipped"),
    ];
    app.tell(validated(Profile::Spec, Ok(report_json("spec", &rules))));
    assert_eq!(app.status()["validation"], "report");

    let mut harness = harness(app);
    harness.get_by_label("CHECK / 00000000");
    // 結論は、rule で数える（落ちた rule が 1 本）。
    harness.get_by_label("落ちた rule 1");
    harness.get_by_label("wacz-validator 0.63.0 · profile spec · 42 ms · レコード 12 · host 2");
    for part in [
        "✕ 落ちた 1",
        "! 警告 1",
        "✓ 通った 1",
        "– 見なかった 1",
        "rule 4 本",
    ] {
        harness.get_by_label(part);
    }
    // 落ちた rule は、最初から開いていて、指摘と、その場所を出す。
    harness.get_by_label("位置が合わない");
    harness.get_by_label("indexes/index.cdx:3 @120");
    harness.get_by_label("cdxj/offsets の説明");
    // 通った rule は、閉じている。
    assert!(harness.query_by_label("package/files の説明").is_none());
    // 仕様の節は、新しいタブで開く。
    taken(harness.state_mut());
    harness.get_by_label("仕様 ↗").click();
    harness.run_steps(3);
    assert!(
        taken(harness.state_mut())
            .contains(&Effect::Open("https://example.com/spec#cdxj".to_owned()))
    );
}

#[test]
fn profile_を切り替えると_その_profile_で頼み_戻ると_覚えた答えを出す() {
    let mut app = check_open("");
    app.tick(1.0);
    app.tell(validated(
        Profile::Spec,
        Ok(report_json("spec", &[("package/files", "passed")])),
    ));
    let mut harness = harness(app);
    harness.get_by_label("問題なし");
    taken(harness.state_mut());

    harness.get_by_label("browserhive").click();
    harness.run_steps(3);
    let effects = taken(harness.state_mut());
    assert!(effects.contains(&Effect::Visit(format!(
        "/check/{}/browserhive?view=table",
        archive_key(0)
    ))));
    assert!(effects.contains(&Effect::Validate {
        archive: archive_key(0),
        profile: Profile::Browserhive
    }));
    // 前の profile の答えが、後から届いても、受けない。
    harness.state_mut().tell(validated(
        Profile::Spec,
        Ok(report_json("spec", &[("package/files", "failed")])),
    ));
    assert_eq!(harness.state().status()["validation"], "asking");
    harness.state_mut().tell(validated(
        Profile::Browserhive,
        Ok(report_json(
            "browserhive",
            &[("browserhive/profile", "warned")],
        )),
    ));
    harness.run_steps(3);
    harness.get_by_label("警告の rule 1");

    // 元の profile へ戻ると、覚えた答えを出す（頼み直さない）。
    harness.get_by_label("spec").click();
    harness.run_steps(3);
    assert_eq!(validates(harness.state_mut()), []);
    harness.get_by_label("問題なし");
    // 「検証し直す」で、頼み直す。
    harness.get_by_label("検証し直す").click();
    harness.run_steps(3);
    assert_eq!(validates(harness.state_mut()), [Profile::Spec]);
}

#[test]
fn url_の_profile_で検証を頼む() {
    let mut app = check_open("/browserhive");
    app.tick(1.0);
    assert_eq!(validates(&mut app), [Profile::Browserhive]);
}

#[test]
fn 検証できない時は_訳を出し_検証し直せる() {
    let mut app = check_open("");
    app.tick(1.0);
    taken(&mut app);
    // 検証器の言った訳を、添える。
    app.tell(validated(
        Profile::Spec,
        Err(Refusal::Status {
            status: 400,
            body: r#"{"code":"openFailed","message":"cannot open the source"}"#.to_owned(),
        }),
    ));
    assert_eq!(app.status()["validation"], "failed");
    let mut harness = harness(app);
    harness.get_by_label("検証できなかった（400）: cannot open the source");
    harness.get_by_label("検証し直す").click();
    harness.run_steps(3);
    assert_eq!(validates(harness.state_mut()), [Profile::Spec]);
    harness
        .state_mut()
        .tell(validated(Profile::Spec, Err(Refusal::Unreachable)));
    harness.run_steps(3);
    harness.get_by_label("server に届かない（か、答えが来ない）");
    // サインインが切れた、と server が言えば、サインインへ移る。
    let mut app = check_open("");
    app.tick(1.0);
    taken(&mut app);
    app.tell(validated(Profile::Spec, Err(signed_out())));
    assert_eq!(
        taken(&mut app),
        [Effect::Go(format!(
            "/login?back=%2Fcheck%2F{}%3Fview%3Dtable",
            archive_key(0)
        ))]
    );
}

#[test]
fn 古い検証器の報告と_知らない結果の_rule_を_問題なしと言わない() {
    let mut stale: serde_json::Value =
        serde_json::from_str(&report_json("spec", &[("package/files", "passed")])).unwrap();
    stale.as_object_mut().unwrap().remove("rules");
    let mut app = check_open("");
    app.tick(1.0);
    app.tell(validated(Profile::Spec, Ok(stale.to_string())));
    harness(app).get_by_label("検証器が古い");

    let mut app = check_open("");
    app.tick(1.0);
    let rules = [("package/files", "passed"), ("package/new", "brand-new")];
    app.tell(validated(Profile::Spec, Ok(report_json("spec", &rules))));
    let harness = harness(app);
    harness.get_by_label("警告の rule 1");
    harness.get_by_label("? 知らない結果 1");
}

/// 日本時間（UTC+9）の 0 時（端末の暦の代わり）。
fn tokyo_midnight(day: &str, after: i64) -> Option<String> {
    capture_deck_core::archives::utc_midnight(day, after - 1)
        .map(|stamp| stamp.replace("T00:", "T15:"))
}

#[test]
fn 日の境と時刻は_渡した端末の暦で() {
    let calendar = Calendar {
        midnight: tokyo_midnight,
        offset: |_| 540,
    };
    // クロールの一覧の「始めた時刻」。
    let mut app = table_live(1);
    app.set_calendar(calendar);
    harness(app).get_by_label("12-27 09:13+09:00");
    // アーカイブの絞りの日の境（「から」の日の 0 時から、「まで」の日の次の日の 0 時の前まで）と、撮った時刻。
    let mut app = archives_open("?view=table&since=2026-12-27&until=2026-12-27");
    app.set_calendar(calendar);
    app.tick(1.0);
    let target =
        "/api/archives?since=2026-12-26T15%3A00%3A00.000Z&until=2026-12-27T15%3A00%3A00.000Z";
    assert_eq!(archive_asks(&mut app), [asks_archives(target)]);
    app.tell(Answer::Archives {
        target: target.to_owned(),
        result: Ok(archives_json(0, 1, None)),
    });
    harness(app).get_by_label("12-27 09:13+09:00");
}

/// [`harness`] の別の名（試験の中で、`harness` という名の変数を持っている時に呼ぶ）。
fn harness_of(app: App) -> Harness<'static, App> {
    harness(app)
}

#[test]
fn 動きの設定は_url_と端末の好みで決まり_上の帯で切り替える() {
    // 既定は、動きを出す。上の帯で切ると、URL に書く。
    let mut harness = opened("/crawls", "?view=space");
    assert_eq!(harness.state().status()["motion"], "on");
    harness.get_by_label("動き").click();
    harness.run_steps(3);
    assert_eq!(harness.state().status()["motion"], "off");
    assert_eq!(
        taken(harness.state_mut()),
        [Effect::Url("/crawls?view=space&motion=off".to_owned())]
    );
    // もう 1 度押すと、端末の好みと同じに戻るので、URL から消える。
    harness.get_by_label("動き").click();
    harness.run_steps(3);
    assert_eq!(harness.state().status()["motion"], "on");
    assert_eq!(
        taken(harness.state_mut()),
        [Effect::Url("/crawls?view=space".to_owned())]
    );

    // URL の motion=off で開く。画面を移っても、残す。
    let mut moving = opened("/crawls", "?view=table&motion=off");
    assert_eq!(moving.state().status()["motion"], "off");
    moving.get_by_label("アーカイブ").click();
    moving.run_steps(3);
    assert_eq!(
        taken(moving.state_mut()),
        [Effect::Visit("/archives?view=table&motion=off".to_owned())]
    );

    // 端末の好みが「動きを減らす」: 初めから切れている。入れると、URL に motion=on と書く。
    let mut app = App::new(Lang::Ja, "/crawls", "?view=deck");
    app.set_reduced_motion(true);
    assert_eq!(app.status()["motion"], "off");
    let mut reduced = harness_of(app);
    reduced.get_by_label("動き").click();
    reduced.run_steps(3);
    assert_eq!(reduced.state().status()["motion"], "on");
    assert_eq!(
        taken(reduced.state_mut()),
        [Effect::Url("/crawls?view=deck&motion=on".to_owned())]
    );
    // 端末の好みより、URL が勝つ。
    let mut app = App::new(Lang::Ja, "/crawls", "?view=deck&motion=on");
    app.set_reduced_motion(true);
    assert_eq!(app.status()["motion"], "on");
}

#[test]
fn 空間のページは_キーだけでも選べる() {
    let mut harness = opened("/crawls", "?view=space&motion=off");
    let picked = |harness: &Harness<'static, App>| harness.state().status()["picked"].clone();
    let press = |harness: &mut Harness<'static, App>, key| {
        harness.key_press(key);
        harness.run_steps(2);
        picked(harness)
    };
    assert_eq!(picked(&harness), "");
    // N で、頭のページ。もう 1 度で、次のページ。P で、前へ戻る。
    let first = press(&mut harness, egui::Key::N);
    assert!(!first.is_empty());
    let second = press(&mut harness, egui::Key::N);
    assert_ne!(second, first);
    assert_eq!(press(&mut harness, egui::Key::P), first);
    // 頭から戻ると、終わりへ回り、そこから進むと、頭へ戻る。
    let last = press(&mut harness, egui::Key::P);
    assert_ne!(last, first);
    assert_eq!(press(&mut harness, egui::Key::N), first);
    // Esc で、選びを解く。選んでいない時の P は、終わりのページ。
    assert_eq!(press(&mut harness, egui::Key::Escape), "");
    assert_eq!(press(&mut harness, egui::Key::P), last);
    // 修飾キーを押している時（ブラウザの短縮の操作）は、選びを替えない。
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::N);
    harness.run_steps(2);
    assert_eq!(picked(&harness), last);

    // 動きを出している時は、キーで選んだ時も、選びの効果が出る（押して選んだ時と同じ）。
    let mut harness = fine(App::new(Lang::Ja, "/crawls", "?view=space"));
    assert_eq!(harness.state().status()["chosen"], "");
    harness.key_press(egui::Key::N);
    harness.run_steps(3);
    assert_eq!(harness.state().status()["chosen"], "page");
}

#[test]
fn 空間のカメラは_指を置かなくても_キーで動かせ_寄りは限りで止まる() {
    // 動きを切って開く（自動の回りで、角が替わらないように）。指は、どこにも置いていない。
    let mut harness = opened("/crawls", "?view=space&motion=off");
    assert_eq!(harness.state().status()["camera"], "0.60 0.42 1.00");
    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(2);
    assert_eq!(harness.state().status()["camera"], "0.72 0.42 1.00");
    harness.key_press(egui::Key::ArrowUp);
    harness.run_steps(2);
    assert_eq!(harness.state().status()["camera"], "0.72 0.50 1.00");
    // 寄り続けても、点を包む球の外で止まる。引き続けても、限りで止まる。
    for _ in 0..12 {
        harness.key_press(egui::Key::Plus);
        harness.run_steps(2);
    }
    assert_eq!(harness.state().status()["camera"], "0.72 0.50 0.40");
    for _ in 0..24 {
        harness.key_press(egui::Key::Minus);
        harness.run_steps(2);
    }
    assert_eq!(harness.state().status()["camera"], "0.72 0.50 2.50");
    // 0 で、初めの向きと寄りに戻す。
    harness.key_press(egui::Key::Num0);
    harness.run_steps(2);
    assert_eq!(harness.state().status()["camera"], "0.60 0.42 1.00");
}

#[test]
fn 動きを切ると_空間は_描き直しを頼み続けない() {
    // 切っている時は、描き直しの頼みが収まる。
    assert!(
        opened("/crawls", "?view=space&motion=off")
            .try_run()
            .is_ok()
    );
    // 出している時は、回り続けるので、収まらない。
    assert!(opened("/crawls", "?view=space").try_run().is_err());
}

/// `at` を 1 度押す（押して、離す）。
fn press_at(harness: &Harness<'static, App>, at: egui::Pos2) {
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
}

#[test]
fn 空間で_二度押しでカメラを戻しても_選びは残る() {
    let camera = |harness: &Harness<'static, App>| harness.state().status()["camera"].clone();
    let picked = |harness: &Harness<'static, App>| harness.state().status()["picked"].clone();
    // 試験の枠は、入力 1 つごとに 1 回描き、1 回で時を進める。二度押しの間（0.3 秒）に 2 度の押しが収まるように、
    // 1 回で進む時を、短くする（0.05 秒）。
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .with_step_dt(0.05)
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, app: &mut App| app.ui(ui),
            App::new(Lang::Ja, "/crawls", "?view=space&motion=off&pick=3"),
        );
    harness.run_steps(3);
    let chosen = picked(&harness);
    assert!(!chosen.is_empty());
    // 点の無い所（上の真ん中。起点より上には、点が無い）。
    let empty = egui::pos2(640.0, 150.0);
    harness.hover_at(empty);
    harness.run_steps(1);

    // 回してから、二度押す: 1 度目で解けた選びが、2 度目で戻り、カメラも戻る。
    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(2);
    assert_eq!(camera(&harness), "0.72 0.42 1.00");
    press_at(&harness, empty);
    harness.run_steps(1);
    assert_eq!(picked(&harness), "");
    assert_eq!(camera(&harness), "0.72 0.42 1.00");
    press_at(&harness, empty);
    harness.run_steps(1);
    assert_eq!(camera(&harness), "0.60 0.42 1.00");
    assert_eq!(picked(&harness), chosen);

    // 間を空けて（1 秒）、1 度だけ押せば、選びは解ける（カメラは、替わらない）。
    harness.run_steps(20);
    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(2);
    press_at(&harness, empty);
    harness.run_steps(20);
    assert_eq!(camera(&harness), "0.72 0.42 1.00");
    assert_eq!(picked(&harness), "");
}

#[test]
fn 空間の選びの効果は_点を押して選んだ時だけ出て_二度押しで戻した時は出ない() {
    let picked = |harness: &Harness<'static, App>| harness.state().status()["picked"].clone();
    let chosen = |harness: &Harness<'static, App>| harness.state().status()["chosen"].clone();
    // 動きを出して開く（選びの効果は、動きを切ると出ない）。1 回で進む時は、短くする（0.05 秒）。
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .with_step_dt(0.05)
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, app: &mut App| app.ui(ui),
            App::new(Lang::Ja, "/crawls", "?view=space&pick=3"),
        );
    harness.run_steps(3);
    let before = picked(&harness);
    assert!(!before.is_empty());
    assert_eq!(chosen(&harness), "");
    // 点の無い所を、二度押す: 1 度目で解けた選びが、2 度目で戻る。選びの効果は、出ない。
    let empty = egui::pos2(640.0, 150.0);
    harness.hover_at(empty);
    harness.run_steps(1);
    press_at(&harness, empty);
    harness.run_steps(1);
    assert_eq!(
        (picked(&harness), chosen(&harness)),
        (String::new(), String::new())
    );
    press_at(&harness, empty);
    harness.run_steps(1);
    assert_eq!(
        (picked(&harness), chosen(&harness)),
        (before, String::new())
    );

    // 点を押して選ぶと、出る（点の場所は、枠の中を、間を置いて押して探す。間を空けるので、二度押しには成らない）。
    harness.run_steps(20);
    let mut found = false;
    'grid: for y in (200..700).step_by(40) {
        for x in (250..1050).step_by(40) {
            let at = egui::pos2(x as f32, y as f32);
            harness.hover_at(at);
            harness.run_steps(1);
            let was = picked(&harness);
            press_at(&harness, at);
            harness.run_steps(4);
            if !picked(&harness).is_empty() && picked(&harness) != was {
                found = true;
                break 'grid;
            }
        }
    }
    assert!(found, "押して選べる点が、見つからない");
    assert_eq!(chosen(&harness), "page");
}

#[test]
fn 空間で_ページを選ぶと_カードに出し_解ける() {
    let mut app = App::new(Lang::Ja, "/crawls", "?view=space&motion=off");
    // 選んでいない時は、ページのカードは出ない。
    assert_eq!(app.status()["picked"], "");
    app.pick_page(3);
    let picked = app.status()["picked"].clone();
    assert!(!picked.is_empty());
    let mut harness = harness(app);
    harness.get_by_label("PAGE");
    // 選びを解く。
    harness.get_by_label("選びを解く").click();
    harness.run_steps(3);
    assert_eq!(harness.state().status()["picked"], "");
    assert!(harness.query_by_label("PAGE").is_none());
    // 無いページは、選ばない。
    harness.state_mut().pick_page(100_000);
    assert_eq!(harness.state().status()["picked"], ""); // URL の pick=<数> で、作り物のデータのページを選んだ形で開ける（写しのため）。
    let picked_by_url = App::new(Lang::Ja, "/crawls", "?view=space&motion=off&pick=3");
    assert_eq!(picked_by_url.status()["picked"], picked);
}

#[test]
fn url_の_pick_は_画面を開いた後の_見るクロールのページで選ぶ() {
    let search = "?view=space&motion=off&pick=3";
    let head = capture_deck_core::sample::crawls()[0].key.clone();
    let other = capture_deck_core::sample::crawls()[1].key.clone();
    let other_id = capture_deck_core::sample::crawls()[1].id.clone();
    let by_list = App::new(Lang::Ja, "/crawls", search).status()["picked"].clone();
    assert!(!by_list.is_empty());
    // 頭のクロールを名指しても、同じページを選ぶ（作り物のページは、頭のクロールの物）。
    let named_head = App::new(Lang::Ja, &format!("/crawls/{head}"), search);
    assert_eq!(named_head.status()["picked"], by_list);
    // ほかのクロールを名指したら、選ばない（作り物のデータでは、そのクロールにページが無い。前は、替える前の、
    // 頭のクロールのページを選んだままだった）。
    let named_other = App::new(Lang::Ja, &format!("/crawls/{other}"), search);
    assert_eq!(named_other.status()["watched"], other_id);
    assert_eq!(named_other.status()["picked"], "");
    // 一覧に無い id を名指したら、選ばない（見ているのは一覧の頭だが、URL の言うクロールのページではない）。
    let unknown = App::new(Lang::Ja, "/crawls/unknown", search);
    assert_eq!(
        unknown.status()["watched"],
        capture_deck_core::sample::crawls()[0].id
    );
    assert_eq!(unknown.status()["picked"], "");
    // ページを描かない画面（表だけが持つ画面）では、選ばない。
    for path in ["/archives", "/start"] {
        assert_eq!(App::new(Lang::Ja, path, search).status()["picked"], "");
    }
}

#[test]
fn 空間で_クロールを前後へ替え_表で開ける() {
    let mut harness = opened("/crawls", "?view=space&motion=off");
    assert_eq!(harness.state().status()["watched"], "7c1e0a42");
    // いちばん新しいクロールを見ている: 古い方へ替える。選んだクロールを、URL に書く。
    harness.get_by_label("古い方 ▶").click();
    harness.run_steps(3);
    assert_eq!(harness.state().status()["watched"], "7c1e09f1");
    assert_eq!(
        taken(harness.state_mut()),
        [Effect::Url(
            "/crawls/7c1e09f1?view=space&motion=off".to_owned()
        )]
    );
    // 新しい方へ戻す。
    harness.get_by_label("◀ 新しい方").click();
    harness.run_steps(3);
    assert_eq!(harness.state().status()["watched"], "7c1e0a42");
    taken(harness.state_mut());
    // 「表で開く」: 同じクロールのまま、見せ方を表に替える。
    harness.get_by_label("表で開く").click();
    harness.run_steps(3);
    let status = harness.state().status();
    assert_eq!(
        (status["view"].as_str(), status["watched"].as_str()),
        ("table", "7c1e0a42")
    );
    assert_eq!(
        taken(harness.state_mut()),
        [Effect::Url(
            "/crawls/7c1e0a42?view=table&motion=off".to_owned()
        )]
    );
}

#[test]
fn 木に無い辺を読んで_数を出し_クロールを替えたら捨てる() {
    // 作り物のデータにも、木に無い辺が在る。
    let sample = App::new(Lang::Ja, "/crawls", "?view=space&motion=off");
    assert_ne!(sample.status()["cross"], "0");

    // 本物: リンクの構成の答えの cross を読む（並べ替えた後の番号にする）。
    let mut app = watching(2);
    app.tick(1.0);
    assert_eq!(app.status()["cross"], "0");
    let mut body: serde_json::Value = serde_json::from_str(&links_json(4)).unwrap();
    let ids: Vec<serde_json::Value> = body["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|page| page["id"].clone())
        .collect();
    // 子どうしの辺 2 本（向き違い）と、親子の辺（木の辺なので、落ちる）。
    body["cross"] = serde_json::json!([[ids[1], ids[2]], [ids[2], ids[1]], [ids[1], ids[0]],]);
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(body.to_string()),
    });
    assert_eq!(app.status()["pages"], "5");
    assert_eq!(app.status()["cross"], "2");
    // 空間のカードに、数を出す。
    app.open("/crawls", "?view=space&motion=off");
    let mut harness = harness(app);
    harness.get_by_label("木に無い辺 2（破線。親子の間は除く）");
    // 見るクロールを替えたら、前のクロールの辺は、捨てる。
    harness.get_by_label("古い方 ▶").click();
    harness.run_steps(3);
    assert_eq!(harness.state().status()["cross"], "0");
}

/// capture-ledger の検索の答え（作り物）。偶数の行は写しの行、奇数の行は文書の行。
fn search_json(count: usize) -> String {
    let hits: Vec<_> = (0..count)
        .map(|at| {
            serde_json::json!({
                "archiveId": archive_key(at),
                "stage": if at % 2 == 0 { serde_json::json!("after-load") } else { serde_json::Value::Null },
                "url": format!("https://example.com/found-{at}"),
                "title": format!("Found {at}"),
                "objectKey": format!("archives/{at}.wacz"),
                "capturedAt": "2026-12-27T00:13:05.123Z",
                "textTruncated": at == 2,
                "textWithheld": serde_json::Value::Null,
                "highlight": [format!("before <em>mark-{at}</em> after <b>bold-{at}</b>")],
            })
        })
        .collect();
    serde_json::json!({ "hits": hits, "total": count }).to_string()
}

/// 表の「検索」を開いた画面（サインインしている）。
fn search_open(search: &str) -> App {
    let mut app = App::new(Lang::Ja, "/search", search);
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
    app.tell(Answer::Me(Ok(
        r#"{"subject":"alice","canSubmit":true}"#.to_owned()
    )));
    taken(&mut app);
    app
}

/// 積んだ頼みのうち、検索への頼み（番号と、行き先）。
fn search_asks(app: &mut App) -> Vec<(u32, String)> {
    taken(app)
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Ask(Ask::Read {
                topic: Topic::Search,
                turn,
                target,
            }) => Some((turn, target)),
            _ => None,
        })
        .collect()
}

/// 検索の、`turn` 番の頼みへの答え。
fn search_answer(turn: u32, result: Result<String, Refusal>) -> Answer {
    Answer::Read {
        topic: Topic::Search,
        turn,
        result,
    }
}

#[test]
fn 検索を_語の付いた_url_で開くと_訊いて_当たりを出す() {
    let mut app = search_open("?view=table&q=mark+0");
    assert_eq!(app.status()["screen"], "search");
    app.tick(1.0);
    let asks = search_asks(&mut app);
    assert_eq!(asks.len(), 1);
    assert_eq!(asks[0].1, "/api/search?q=mark+0");
    assert_eq!(app.status()["search"], "asking");
    // 答えを待つ間は、もう 1 度訊かない。
    app.tick(2.0);
    assert_eq!(search_asks(&mut app), []);
    app.tell(search_answer(asks[0].0, Ok(search_json(3))));
    assert_eq!(app.status()["search"], "3");
    // 間を置いても、訊き直さない（訊くのは、押した時と、URL で開いた時だけ）。
    app.tick(1000.0);
    assert_eq!(search_asks(&mut app), []);

    let mut harness = harness(app);
    harness.get_by_label("「mark 0」の当たり: 3 件");
    harness.get_by_label("Found 0");
    harness.get_by_label("https://example.com/found-1");
    // 断片は、印だけを分けて出す。ほかの tag は、字のまま。
    harness.get_by_label("mark-0");
    harness.get_by_label_contains("<b>bold-0</b>");
    // 文書の行（時点の名が無い）は「文書」。途中までを索引に入れた行は、そう言う。
    assert_eq!(harness.query_all_by_label("文書").count(), 1);
    assert_eq!(
        harness
            .query_all_by_label("本文は、途中までを索引に入れている")
            .count(),
        1
    );
    // 同じ語でも、押せば訊き直す（索引は、後から増える）。URL は、進めない。
    taken(harness.state_mut());
    harness.get_by_label("検索する").click();
    harness.run_steps(3);
    let effects = taken(harness.state_mut());
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, Effect::Visit(_))),
        "{effects:?}"
    );
    let again: Vec<u32> = effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Ask(Ask::Read { turn, target, .. }) if target == "/api/search?q=mark+0" => {
                Some(*turn)
            }
            _ => None,
        })
        .collect();
    assert_eq!(again.len(), 1, "{effects:?}");
    // 当たりの行から、アーカイブの画面へ移れる。
    harness
        .state_mut()
        .tell(search_answer(again[0], Ok(search_json(1))));
    harness.run_steps(3);
    harness.get_by_label("アーカイブを開く").click();
    harness.run_steps(3);
    assert_eq!(harness.state().status()["screen"], "archive");
}

#[test]
fn 検索の欄に打って押すと_url_を進めて_訊く() {
    let mut harness = harness(search_open("?view=table"));
    // 語が無い間は、訊かない。
    assert_eq!(search_asks(harness.state_mut()), []);
    assert_eq!(harness.state().status()["search"], "none");
    let line = egui::accesskit::Role::TextInput;
    harness.get_by_role(line).focus();
    harness.run_steps(2);
    harness.get_by_role(line).type_text(" typed words ");
    harness.run_steps(3);
    harness.get_by_label("検索する").click();
    harness.run_steps(3);
    let effects = taken(harness.state_mut());
    // 前後の空白は落とす。語は、URL の `?q=` に書く。
    assert!(
        effects.contains(&Effect::Visit(
            "/search?view=table&q=typed+words".to_owned()
        )),
        "{effects:?}"
    );
    assert!(
        effects.iter().any(|effect| matches!(
            effect,
            Effect::Ask(Ask::Read { topic: Topic::Search, target, .. }) if target == "/api/search?q=typed+words"
        )),
        "{effects:?}"
    );
    // 空白だけを押したら、当たりを消して、訊かない。
    harness.state_mut().search("   ");
    harness.run_steps(3);
    assert_eq!(search_asks(harness.state_mut()), []);
    assert_eq!(harness.state().status()["search"], "none");
}

#[test]
fn 検索の答えは_いちばん新しい頼みの物だけを出す() {
    let mut app = search_open("?view=table&q=first");
    app.tick(1.0);
    let first = search_asks(&mut app);
    assert_eq!(first.len(), 1);
    // 答えを待つ間に、語を替えて押す: URL が進み、新しい語を訊く。
    app.search("second");
    assert_eq!(
        taken(&mut app),
        [Effect::Visit("/search?view=table&q=second".to_owned())]
    );
    app.tick(2.0);
    let second = search_asks(&mut app);
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].1, "/api/search?q=second");
    assert_ne!(first[0].0, second[0].0);
    // 逆の順で届く: 新しい方が先。古い方は、後から届いても、出さない。
    app.tell(search_answer(second[0].0, Ok(search_json(2))));
    assert_eq!(app.status()["search"], "2");
    app.tell(search_answer(first[0].0, Ok(search_json(5))));
    assert_eq!(app.status()["search"], "2");

    // 行き先が同じ 2 つの頼み（同じ語を、続けて 2 度押した）でも、古い方の答えは、受けない。
    app.search("second");
    app.tick(3.0);
    let third = search_asks(&mut app);
    app.search("second");
    app.tick(4.0);
    let fourth = search_asks(&mut app);
    assert_eq!(third[0].1, fourth[0].1);
    assert_ne!(third[0].0, fourth[0].0);
    app.tell(search_answer(fourth[0].0, Ok(search_json(1))));
    assert_eq!(app.status()["search"], "1");
    app.tell(search_answer(third[0].0, Ok(search_json(4))));
    assert_eq!(app.status()["search"], "1");
    // 同じ答えが 2 度届いても、変わらない。
    app.tell(search_answer(fourth[0].0, Ok(search_json(3))));
    assert_eq!(app.status()["search"], "1");
}

#[test]
fn 検索の_url_へ戻っただけでは_訊き直さず_語が替われば訊く() {
    let mut app = search_open("?view=table&q=first");
    app.tick(1.0);
    let first = search_asks(&mut app);
    app.tell(search_answer(first[0].0, Ok(search_json(2))));
    // ブラウザの「戻る」「進む」で、同じ語の URL が来ても、訊き直さない。
    app.open("/search", "?view=table&q=first");
    app.tick(2.0);
    assert_eq!(search_asks(&mut app), []);
    assert_eq!(app.status()["search"], "2");
    // 語の違う URL が来たら、前の当たりを捨てて、訊く。
    app.open("/search", "?view=table&q=%E5%A4%A9%E6%B0%97");
    assert_eq!(app.status()["search"], "asking");
    app.tick(3.0);
    let second = search_asks(&mut app);
    assert_eq!(second[0].1, "/api/search?q=%E5%A4%A9%E6%B0%97");
    app.tell(search_answer(second[0].0, Ok(search_json(1))));

    // タブで、ほかの画面へ移って戻っても、語と当たりは残り、訊き直さない。URL にも、語が載る。
    let mut harness = harness(app);
    taken(harness.state_mut());
    harness.get_by_label("アーカイブ").click();
    harness.run_steps(3);
    assert_eq!(harness.state().status()["screen"], "archives");
    taken(harness.state_mut());
    harness.get_by_label("検索").click();
    harness.run_steps(3);
    let effects = taken(harness.state_mut());
    assert_eq!(
        effects,
        [Effect::Visit(
            "/search?view=table&q=%E5%A4%A9%E6%B0%97".to_owned()
        )]
    );
    assert_eq!(harness.state().status()["search"], "1");
    harness.get_by_label("「天気」の当たり: 1 件");
}

#[test]
fn 検索を断られたら_訳を出し_サインインが切れていれば_語ごと戻る() {
    let refused = |status: u16, body: &str| {
        let mut app = search_open("?view=table&q=x");
        app.tick(1.0);
        let asks = search_asks(&mut app);
        app.tell(search_answer(
            asks[0].0,
            Err(Refusal::Status {
                status,
                body: body.to_owned(),
            }),
        ));
        app
    };
    // 503: 検索の索引が答えない。capture-ledger の言う文を、添える。
    let app = refused(
        503,
        r#"{"error":"search unavailable","message":"OpenSearch did not answer"}"#,
    );
    assert_eq!(app.status()["search"], "failed");
    harness(app).get_by_label("検索の索引が、答えない — OpenSearch did not answer");
    // 404: この capture-ledger に、検索の道が無い。
    let app = refused(404, r#"{"message":"Route GET:/api/search not found"}"#);
    harness(app)
        .get_by_label("この capture-ledger には、検索が無い — Route GET:/api/search not found");
    // ほかの断りは、いつもの訳。
    harness(refused(500, "{}")).get_by_label("server が 500 で答えた");
    // 読めない答えは、どの欄かを言う。
    let mut app = search_open("?view=table&q=x");
    app.tick(1.0);
    let asks = search_asks(&mut app);
    app.tell(search_answer(asks[0].0, Ok(r#"{"total":1}"#.to_owned())));
    harness(app).get_by_label("server の答えを読めない（search.hits）");
    // サインインが切れていたら、サインインへ移り、戻り先に、語を載せる。
    let mut app = refused(401, r#"{"error":"sign in","login":"/login"}"#);
    assert_eq!(
        taken(&mut app),
        [Effect::Go(
            "/login?back=%2Fsearch%3Fview%3Dtable%26q%3Dx".to_owned()
        )]
    );
    // 届かない。
    let mut app = search_open("?view=table&q=x");
    app.tick(1.0);
    let asks = search_asks(&mut app);
    app.tell(search_answer(asks[0].0, Err(Refusal::Unreachable)));
    harness(app).get_by_label("server に届かない（か、答えが来ない）");
}

#[test]
fn 長すぎる語は_送らずに_訳を出す() {
    let mut app = search_open("?view=table");
    app.search(&"a".repeat(9000));
    taken(&mut app);
    app.tick(1.0);
    assert_eq!(search_asks(&mut app), []);
    assert_eq!(app.status()["search"], "failed");
    harness(app).get_by_label("語が長すぎて、訊けない");
}

#[test]
fn サインインの設定が無ければ_検索は_作り物の答えを_同じ読み方で出す() {
    let mut app = App::new(Lang::Ja, "/search", "?view=table&q=%E5%A4%A9%E6%B0%97");
    // server の様子が分かるまでは、訊かない（待つ）。
    app.tick(0.5);
    assert_eq!(taken(&mut app), []);
    assert_eq!(app.status()["search"], "asking");
    app.tell(Answer::Health(Ok(
        r#"{"ok":true,"signIn":"off","signedIn":null}"#.to_owned(),
    )));
    app.tick(1.0);
    // server には、訊かない。作り物の答えを読む。
    assert_eq!(taken(&mut app), []);
    assert_eq!(app.status()["session"], "off");
    assert_eq!(app.status()["search"], "4");
    let mut harness = harness(app);
    harness.get_by_label("作り物のデータ（何を訊いても、同じ作り物の当たりを出す）");
    harness.get_by_label("「天気」の当たり: 4 件");
    // 語は、断片の印の中に入っている。
    assert_eq!(harness.query_all_by_label("天気").count(), 3);
    // 押して訊き直しても、server には、訊かない。
    harness.state_mut().search("ほかの語");
    harness.run_steps(3);
    let effects = taken(harness.state_mut());
    assert_eq!(
        effects,
        [Effect::Visit(
            "/search?view=table&q=%E3%81%BB%E3%81%8B%E3%81%AE%E8%AA%9E".to_owned()
        )]
    );
    assert_eq!(harness.state().status()["search"], "4");
}

#[test]
fn server_の様子が分からない間は_検索を訊かず_探しているとも言わない() {
    // server の様子を訊いている間。
    let mut app = App::new(Lang::Ja, "/search", "?view=table&q=x");
    app.tick(1.0);
    assert_eq!(taken(&mut app), []);
    let mut checking = harness(app);
    assert!(checking.query_by_label_contains("探している").is_none());
    assert!(checking.query_by_label_contains("作り物のデータ").is_none());
    // server の様子を読めなかった: 訊かないので、「探している」を出したままにしない。
    checking
        .state_mut()
        .tell(Answer::Health(Err(Refusal::Unreachable)));
    checking.run_steps(3);
    assert_eq!(checking.state().status()["session"], "unknown");
    assert_eq!(search_asks(checking.state_mut()), []);
    assert!(checking.query_by_label_contains("探している").is_none());
    assert!(checking.query_by_label_contains("作り物のデータ").is_none());
    // 語の欄は、出ている。
    checking.get_by_label("検索する");
}

#[test]
fn 検索の当たりが無いかは_行で決め_数の字にだけ_答えの数を使う() {
    let told = |json: &str| {
        let mut app = search_open("?view=table&q=x");
        app.tick(1.0);
        let asks = search_asks(&mut app);
        app.tell(search_answer(asks[0].0, Ok(json.to_owned())));
        app
    };
    // 行が無ければ、数が何でも「無い」。
    harness(told(r#"{"hits":[],"total":3}"#)).get_by_label("「x」に当たる物は無い");
    // 行が在れば、数が 0 でも「無い」とは言わない。
    let mut body: serde_json::Value = serde_json::from_str(&search_json(2)).unwrap();
    body["total"] = serde_json::json!(0);
    let shown = harness(told(&body.to_string()));
    shown.get_by_label("「x」の当たり: 0 件");
    shown.get_by_label("Found 1");
}

#[test]
fn サインインの戻り先が長すぎる時は_語を落として_検索の画面へ戻す() {
    let signed_out = |words: &str| {
        let mut app = search_open("?view=table");
        app.search(words);
        taken(&mut app);
        app.tick(1.0);
        let asks = search_asks(&mut app);
        assert_eq!(asks.len(), 1, "訊ける長さ");
        app.tell(search_answer(
            asks[0].0,
            Err(Refusal::Status {
                status: 401,
                body: r#"{"error":"sign in","login":"/login"}"#.to_owned(),
            }),
        ));
        taken(&mut app)
    };
    // 戻り先（path と `?…`）が、ちょうど上限（2,000 字）なら、語ごと戻る。
    let head = "/search?view=table&q=";
    let fits = "a".repeat(2000 - head.len());
    assert_eq!(
        signed_out(&fits),
        [Effect::Go(format!(
            "/login?back=%2Fsearch%3Fview%3Dtable%26q%3D{fits}"
        ))]
    );
    // 1 字でも越えたら、語を落として、検索の画面へ戻す（server は、長い戻り先を捨てて、入口へ戻すので）。
    let long = format!("{fits}a");
    assert_eq!(
        signed_out(&long),
        [Effect::Go(
            "/login?back=%2Fsearch%3Fview%3Dtable".to_owned()
        )]
    );
    // 日本語の語は、符号にすると長い（1 字が 9 字）: 230 字ほどで、越える。
    assert_eq!(
        signed_out(&"語".repeat(230)),
        [Effect::Go(
            "/login?back=%2Fsearch%3Fview%3Dtable".to_owned()
        )]
    );
    // 落とすのは、画面に固有の条件だけ。人が決めた動きの設定は、残す。
    let mut app = App::new(Lang::Ja, "/search", "?view=table&motion=off");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.search(&"語".repeat(230));
    taken(&mut app);
    app.tick(1.0);
    let asks = search_asks(&mut app);
    app.tell(search_answer(
        asks[0].0,
        Err(Refusal::Status {
            status: 401,
            body: r#"{"error":"sign in","login":"/login"}"#.to_owned(),
        }),
    ));
    assert_eq!(
        taken(&mut app),
        [Effect::Go(
            "/login?back=%2Fsearch%3Fview%3Dtable%26motion%3Doff".to_owned()
        )]
    );
}

/// capture-ledger の、robots.txt の例外の 1 行（作り物）。
fn exemption_item(id: u32, state: &str, org: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id.to_string(),
        "orgId": org,
        "host": format!("host-{id}.example.com"),
        "pathPattern": "/",
        "scope": "seeds",
        "appliesTo": "human",
        "userAgent": "BrowserHive/1.0 (+https://bot.example.org/a-long-page-about-this-crawler)",
        "reason": "相手の許しを得ている",
        "dailyLimit": 12345,
        "linkLimit": 20,
        "createdBy": "user:idp/alice",
        "createdByName": "alice",
        "createdAt": "2026-12-01T00:00:00.000Z",
        "expiresAt": "2027-01-15T14:59:59.000Z",
        "revokedAt": if state == "revoked" { serde_json::json!("2026-12-22T05:00:00.000Z") } else { serde_json::Value::Null },
        "revokedBy": serde_json::Value::Null,
        "revokedByName": serde_json::Value::Null,
        "state": state,
    })
}

fn exemptions_json(rows: &[serde_json::Value]) -> String {
    serde_json::json!({ "exemptions": rows }).to_string()
}

/// 名乗りの答え: 組織 acme の例外を、見て、編集できる。
const ME_EDITOR: &str = r#"{"subject":"alice","canSubmit":true,"robotsExemptions":{"state":"ok","organizations":{"acme":{"view":true,"edit":true}}}}"#;
/// 名乗りの答え: 見られる組織が無い。
const ME_DENIED: &str = r#"{"subject":"alice","canSubmit":true,"robotsExemptions":{"state":"ok","organizations":{"acme":{"view":false,"edit":false}}}}"#;

/// `path` の画面を開いた形（サインインしていて、名乗りの答えは `me`）。
fn signed_in_at(path: &str, me: &str) -> App {
    let mut app = App::new(Lang::Ja, path, "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
    app.tell(Answer::Me(Ok(me.to_owned())));
    taken(&mut app);
    app
}

/// 積んだ頼みのうち、後から足した画面の読み（何の読みか・番号・行き先）。
fn reads(app: &mut App) -> Vec<(Topic, u32, String)> {
    taken(app)
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Ask(Ask::Read {
                topic,
                turn,
                target,
            }) => Some((topic, turn, target)),
            _ => None,
        })
        .collect()
}

/// `topic` の、`turn` 番の読みへの答え。
fn read_answer(topic: Topic, turn: u32, result: Result<String, Refusal>) -> Answer {
    Answer::Read {
        topic,
        turn,
        result,
    }
}

/// 例外の画面を開いて、一覧と、名乗りの答えの頼みを取り出す（一覧の番号・名乗りの番号）。
fn exemptions_asked(app: &mut App, at: f64) -> (u32, u32) {
    app.tick(at);
    let asked = reads(app);
    assert_eq!(
        asked
            .iter()
            .map(|(topic, _, target)| (*topic, target.as_str()))
            .collect::<Vec<_>>(),
        [
            (Topic::Exemptions, "/api/robots-exemptions"),
            (Topic::ExemptionsMe, "/api/me"),
        ]
    );
    (asked[0].1, asked[1].1)
}

#[test]
fn 例外を開くと_一覧と名乗りの答えを訊いて_状態の順に出す() {
    let mut app = signed_in_at("/exemptions/2", ME_EDITOR);
    assert_eq!(app.status()["screen"], "exemptions");
    let (list, me) = exemptions_asked(&mut app, 1.0);
    assert_eq!(app.status()["exemptions"], "asking");
    // 待つ間も、間を置いても、訊き直さない（訊くのは、開いた時だけ）。
    app.tick(1000.0);
    assert_eq!(reads(&mut app), []);
    app.tell(read_answer(
        Topic::Exemptions,
        list,
        Ok(exemptions_json(&[
            exemption_item(5, "revoked", "acme"),
            exemption_item(4, "active", "acme"),
            exemption_item(2, "expired", "acme"),
        ])),
    ));
    app.tell(read_answer(
        Topic::ExemptionsMe,
        me,
        Ok(ME_EDITOR.to_owned()),
    ));
    assert_eq!(app.status()["exemptions"], "3");

    let mut harness = harness(app);
    // URL が名指した行には、印を付ける。
    harness.get_by_label("▶ #2");
    harness.get_by_label("#4");
    harness.get_by_label("効いている");
    harness.get_by_label("期限切れ");
    harness.get_by_label("取り消し済み");
    harness.get_by_label("host-4.example.com");
    assert_eq!(harness.query_all_by_label("12,345 / 20").count(), 3);
    // 3 行と、登録の欄の選びの 1 つ。
    assert_eq!(harness.query_all_by_label("人が始めた物だけ").count(), 4);
    // 行の組織が 1 つなら、組織の列は出さない（「組織」は、登録の欄の 1 つだけ）。24 時間の数の無い capture-ledger
    // では、その列も出さない。
    assert_eq!(harness.query_all_by_label("組織").count(), 1);
    assert!(
        harness
            .query_by_label("24 時間で外した数（撮れなかった物も）")
            .is_none()
    );
    // 長い字は、切って出す（全文は、指を寄せると出る）。
    assert_eq!(
        harness
            .query_all_by_label("BrowserHive/1.0 (+https://bo…")
            .count(),
        3
    );

    // ほかの画面へ移って戻ると、開くたびに、読み直す。
    taken(harness.state_mut());
    harness.get_by_label("検索").click();
    harness.run_steps(3);
    taken(harness.state_mut());
    harness.get_by_label("例外").click();
    harness.run_steps(3);
    let effects = taken(harness.state_mut());
    assert!(
        effects.contains(&Effect::Visit("/exemptions?view=table".to_owned())),
        "{effects:?}"
    );
    let again: Vec<Topic> = effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Ask(Ask::Read { topic, .. }) => Some(*topic),
            _ => None,
        })
        .collect();
    assert_eq!(again, [Topic::Exemptions, Topic::ExemptionsMe]);
    // 読み直す間も、前に読めた表は、残す。
    harness.get_by_label("#4");
}

#[test]
fn 例外の_名指した番号が_一覧に無ければ_そう言う() {
    let mut app = signed_in_at("/exemptions/99", ME_EDITOR);
    let (list, _) = exemptions_asked(&mut app, 1.0);
    // 読める前には、言わない。
    assert!(
        harness(signed_in_at("/exemptions/99", ME_EDITOR))
            .query_by_label_contains("一覧に無い")
            .is_none()
    );
    app.tell(read_answer(
        Topic::Exemptions,
        list,
        Ok(exemptions_json(&[
            exemption_item(3, "active", "acme"),
            exemption_item(1, "active", "beta"),
        ])),
    ));
    let harness = harness(app);
    harness.get_by_label("例外 #99 は、一覧に無い（無い番号か、見られない組織の行）");
    // 行の組織が 2 つ以上なら、組織の列を出す（列の見出しと、登録の欄の 2 つ）。
    assert_eq!(harness.query_all_by_label("組織").count(), 2);
    harness.get_by_label("beta");
}

#[test]
fn 例外は_権限で_タブと表を出し分ける() {
    // 見られる組織が無いと分かったら、タブを隠す（ほかの画面で）。分かるまでは、出す。
    assert!(
        harness(signed_in_at("/crawls", ME_DENIED))
            .query_by_label("例外")
            .is_none()
    );
    harness(signed_in_at("/crawls", ME_EDITOR)).get_by_label("例外");
    let mut unknown = App::new(Lang::Ja, "/crawls", "?view=table");
    unknown.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    harness(unknown).get_by_label("例外");
    // 権限の欄の無い capture-ledger・読めなかった名乗りの答えでは、隠さない。
    harness(signed_in_at("/crawls", r#"{"canSubmit":true}"#)).get_by_label("例外");

    // 見られない人が、URL で開いた: 表の代わりに、1 行だけ。
    let mut app = signed_in_at("/exemptions", ME_DENIED);
    let (list, me) = exemptions_asked(&mut app, 1.0);
    app.tell(read_answer(
        Topic::Exemptions,
        list,
        Ok(exemptions_json(&[exemption_item(1, "active", "acme")])),
    ));
    app.tell(read_answer(
        Topic::ExemptionsMe,
        me,
        Ok(ME_DENIED.to_owned()),
    ));
    let shown = harness(app);
    shown.get_by_label("この画面を見る権限が無い（組織の管理者に頼む）");
    assert!(shown.query_by_label("#1").is_none());

    // 権限を決められなかった: 1 行で言い、表は出す。
    let mut app = signed_in_at("/exemptions", ME_EDITOR);
    let (list, me) = exemptions_asked(&mut app, 1.0);
    app.tell(read_answer(
        Topic::Exemptions,
        list,
        Ok(exemptions_json(&[exemption_item(1, "active", "acme")])),
    ));
    app.tell(read_answer(
        Topic::ExemptionsMe,
        me,
        Ok(r#"{"robotsExemptions":{"state":"overloaded"}}"#.to_owned()),
    ));
    let shown = harness(app);
    shown.get_by_label("権限のサービスが混んでいる（権限を確かめられない。少し待って、開き直す）");
    shown.get_by_label("#1");

    // 名乗りの答えを読めなかった: 権限が無いとは言わずに、訳を言う。
    let mut app = signed_in_at("/exemptions", ME_EDITOR);
    let (_, me) = exemptions_asked(&mut app, 1.0);
    app.tell(read_answer(
        Topic::ExemptionsMe,
        me,
        Err(Refusal::Status {
            status: 500,
            body: r#"{"error":"boom"}"#.to_owned(),
        }),
    ));
    harness(app).get_by_label("権限を確かめられない（500 — boom）");
}

#[test]
fn 例外の一覧を読めなければ_訳を言い_前の表は残す() {
    let mut app = signed_in_at("/exemptions", ME_EDITOR);
    let (list, _) = exemptions_asked(&mut app, 1.0);
    app.tell(read_answer(
        Topic::Exemptions,
        list,
        Ok(exemptions_json(&[exemption_item(4, "active", "acme")])),
    ));
    // 開き直した時の答えが、権限を決められなかった 503。
    app.open("/exemptions", "?view=table");
    let (list, _) = exemptions_asked(&mut app, 2.0);
    app.tell(read_answer(
        Topic::Exemptions,
        list,
        Err(Refusal::Status {
            status: 503,
            body: r#"{"error":"authorization service overloaded","code":"authzOverloaded"}"#
                .to_owned(),
        }),
    ));
    assert_eq!(app.status()["exemptions"], "failed");
    let shown = harness(app);
    shown.get_by_label(
        "robots.txt の例外を読めない: 権限のサービスが混んでいる（権限を確かめられない。少し待って、開き直す）",
    );
    shown.get_by_label("#4");

    // 道の無い capture-ledger の 404 は、そう言う。「まだ無い」とは、言わない。
    let mut app = signed_in_at("/exemptions", ME_EDITOR);
    let (list, _) = exemptions_asked(&mut app, 1.0);
    app.tell(read_answer(
        Topic::Exemptions,
        list,
        Err(Refusal::Status {
            status: 404,
            body: r#"{"message":"Route GET:/api/robots-exemptions not found","error":"Not Found"}"#
                .to_owned(),
        }),
    ));
    let shown = harness(app);
    shown.get_by_label(
        "robots.txt の例外を読めない: この capture-ledger は、robots.txt の例外を返さない",
    );
    assert!(shown.query_by_label_contains("まだ無い").is_none());

    // 行の無い 200 だけが、「まだ無い」。
    let mut app = signed_in_at("/exemptions", ME_EDITOR);
    let (list, _) = exemptions_asked(&mut app, 1.0);
    app.tell(read_answer(
        Topic::Exemptions,
        list,
        Ok(exemptions_json(&[])),
    ));
    harness(app).get_by_label("robots.txt の例外は、まだ無い");

    // サインインが切れていたら、サインインへ移り、この画面へ戻る。
    let mut app = signed_in_at("/exemptions/7", ME_EDITOR);
    let (list, _) = exemptions_asked(&mut app, 1.0);
    app.tell(read_answer(
        Topic::Exemptions,
        list,
        Err(Refusal::Status {
            status: 401,
            body: r#"{"error":"sign in","login":"/login"}"#.to_owned(),
        }),
    ));
    assert_eq!(
        taken(&mut app),
        [Effect::Go(
            "/login?back=%2Fexemptions%2F7%3Fview%3Dtable".to_owned()
        )]
    );
}

#[test]
fn サインインの設定が無ければ_例外は_作り物の答えを出す() {
    let mut app = App::new(Lang::Ja, "/exemptions/2", "?view=table");
    app.tell(Answer::Health(Ok(
        r#"{"ok":true,"signIn":"off","signedIn":null}"#.to_owned(),
    )));
    app.tick(1.0);
    assert_eq!(taken(&mut app), []);
    assert_eq!(app.status()["exemptions"], "4");
    let harness = harness(app);
    harness.get_by_label("作り物のデータ（作り物の例外を出す）");
    harness.get_by_label("▶ #2");
    harness.get_by_label("1,234");
    harness.get_by_label("24 時間で外した数（撮れなかった物も）");
}

#[test]
fn 起きた時の名乗りの答えは_例外の画面が訊いた答えを_書き替えない() {
    // 例外の画面を、じかに開く: 起きた時の頼み（番号が無い）と、画面の頼みが、同時に飛ぶ。
    let opened = || {
        let mut app = App::new(Lang::Ja, "/exemptions", "?view=table");
        app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
        let (list, me) = exemptions_asked(&mut app, 1.0);
        app.tell(read_answer(
            Topic::Exemptions,
            list,
            Ok(exemptions_json(&[exemption_item(1, "active", "acme")])),
        ));
        (app, me)
    };
    // 画面の答え（見られる）が先に届き、起きた時の答えは、後から、届かなかった。
    let (mut app, me) = opened();
    app.tell(read_answer(
        Topic::ExemptionsMe,
        me,
        Ok(ME_EDITOR.to_owned()),
    ));
    app.tell(Answer::Me(Err(Refusal::Unreachable)));
    let shown = harness(app);
    assert!(
        shown
            .query_by_label_contains("権限を確かめられない")
            .is_none()
    );
    shown.get_by_label("#1");
    // 起きた時の答え（見られない）が、画面の答えより後に届いても、タブと表は、消えない。
    let (mut app, me) = opened();
    app.tell(read_answer(
        Topic::ExemptionsMe,
        me,
        Ok(ME_EDITOR.to_owned()),
    ));
    app.tell(Answer::Me(Ok(ME_DENIED.to_owned())));
    let shown = harness(app);
    shown.get_by_label("#1");
    assert!(
        shown
            .query_by_label_contains("この画面を見る権限が無い")
            .is_none()
    );
    // 起きた時の答えが先でも、画面の答えが、後から決める。
    let (mut app, me) = opened();
    app.tell(Answer::Me(Ok(ME_EDITOR.to_owned())));
    app.tell(read_answer(
        Topic::ExemptionsMe,
        me,
        Ok(ME_DENIED.to_owned()),
    ));
    harness(app).get_by_label("この画面を見る権限が無い（組織の管理者に頼む）");
}

#[test]
fn 名乗りの答えを読めない時は_書けるとも_見られないとも言わない() {
    // 通った答えなのに、JSON の object でない（間の何かが、別の物を返した）。
    let mut app = signed_in_at("/exemptions", ME_EDITOR);
    let (list, me) = exemptions_asked(&mut app, 1.0);
    app.tell(read_answer(
        Topic::Exemptions,
        list,
        Ok(exemptions_json(&[exemption_item(1, "active", "acme")])),
    ));
    app.tell(read_answer(
        Topic::ExemptionsMe,
        me,
        Ok("<html>not json</html>".to_owned()),
    ));
    let shown = harness(app);
    shown.get_by_label("権限を確かめられない（server の答えを読めない（me））");
    shown.get_by_label("#1");
    // 名乗りの道が断った時の訳は、例外の道の話にしない（道の無い 404 でも、状態と、言われた文だけ）。
    let mut app = signed_in_at("/exemptions", ME_EDITOR);
    let (_, me) = exemptions_asked(&mut app, 1.0);
    app.tell(read_answer(
        Topic::ExemptionsMe,
        me,
        Err(Refusal::Status {
            status: 404,
            body: r#"{"message":"Route GET:/api/me not found","error":"Not Found"}"#.to_owned(),
        }),
    ));
    harness(app).get_by_label("権限を確かめられない（404 — Route GET:/api/me not found）");
}

/// 名乗りの答え: 組織 acme の例外を、見られるが、編集できない。
const ME_VIEWER: &str = r#"{"subject":"alice","canSubmit":true,"robotsExemptions":{"state":"ok","organizations":{"acme":{"view":true,"edit":false}}}}"#;

/// 例外の画面を開いて、一覧（#4 は acme の効いている行・#3 は beta の効いている行・#2 は acme の期限切れ）と、
/// 名乗りの答え `me` を読み終えた形。
fn exemptions_ready(me: &str) -> App {
    let mut app = signed_in_at("/exemptions", me);
    let (list, asked_me) = exemptions_asked(&mut app, 1.0);
    app.tell(read_answer(
        Topic::Exemptions,
        list,
        Ok(exemptions_json(&[
            exemption_item(4, "active", "acme"),
            exemption_item(3, "active", "beta"),
            exemption_item(2, "expired", "acme"),
        ])),
    ));
    app.tell(read_answer(
        Topic::ExemptionsMe,
        asked_me,
        Ok(me.to_owned()),
    ));
    app
}

/// 積んだ頼みのうち、書く頼み（何の頼みか・番号・行き先・本文）。
fn writes(app: &mut App) -> Vec<(Topic, u32, String, String)> {
    taken(app)
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Write {
                topic,
                turn,
                target,
                body,
            } => Some((topic, turn, target, body)),
            _ => None,
        })
        .collect()
}

/// `topic` の、`turn` 番の書く頼みへの答え。
fn wrote(topic: Topic, turn: u32, result: Result<String, Refusal>) -> Answer {
    Answer::Wrote {
        topic,
        turn,
        result,
    }
}

/// 登録の欄に書く字（組織 acme）。
fn exemption_fields() -> capture_deck_core::exemptions::Fields {
    capture_deck_core::exemptions::Fields {
        org: "acme".to_owned(),
        host: " www.example.com ".to_owned(),
        reason: "相手の許しを得た".to_owned(),
        expires: "2026-12-31".to_owned(),
        ..Default::default()
    }
}

fn refused_with(status: u16, body: &str) -> Result<String, Refusal> {
    Err(Refusal::Status {
        status,
        body: body.to_owned(),
    })
}

#[test]
fn 例外の登録は_欄の本文を_鍵なしで送り_待つ間は_もう送らない() {
    let mut app = exemptions_ready(ME_EDITOR);
    app.register_exemption_with(exemption_fields());
    let sent = writes(&mut app);
    assert_eq!(sent.len(), 1);
    let (topic, turn, target, body) = sent[0].clone();
    assert_eq!(topic, Topic::ExemptionRegister);
    assert_eq!(target, "/api/robots-exemptions");
    // capture-workbench が送る物と同じ本文（期限は、選んだ日の終わり。試験の暦は UTC）。
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&body).unwrap(),
        serde_json::json!({
            "orgId": "acme", "host": "www.example.com", "pathPattern": "/", "scope": "seeds",
            "appliesTo": "all", "userAgent": "BrowserHive/1.0", "reason": "相手の許しを得た",
            "expiresAt": "2026-12-31T23:59:59.000Z", "dailyLimit": 100, "linkLimit": 20,
        })
    );
    // 答えを待つ間に、もう 1 度押しても、送らない。
    app.register_exemption_with(exemption_fields());
    assert_eq!(writes(&mut app), []);
    // 画面を離れて戻っても、待っている事を、覚えている。
    app.open("/search", "?view=table");
    app.open("/exemptions", "?view=table");
    app.register_exemption_with(exemption_fields());
    assert_eq!(writes(&mut app), []);
    // 古い番号の答えは、受けない。
    app.tell(wrote(
        Topic::ExemptionRegister,
        turn - 1,
        Ok(r#"{"id":"1"}"#.to_owned()),
    ));
    app.register_exemption_with(exemption_fields());
    assert_eq!(writes(&mut app), []);

    // 登録できた: 一覧を読み直し、行ごとに変わる欄（ホスト・理由）を空にする。
    app.tell(wrote(
        Topic::ExemptionRegister,
        turn,
        Ok(r#"{"id":"9"}"#.to_owned()),
    ));
    app.tick(5.0);
    assert!(
        reads(&mut app)
            .iter()
            .any(|(topic, _, _)| *topic == Topic::Exemptions)
    );
    let mut shown = harness(app);
    shown.get_by_label("登録した（例外 #9）");
    // 答えを受けた後は、また送れる。
    taken(shown.state_mut());
    shown.get_by_label("登録する").click();
    shown.run_steps(3);
    let again = writes(shown.state_mut());
    assert_eq!(again.len(), 1);
    let body: serde_json::Value = serde_json::from_str(&again[0].3).unwrap();
    assert_eq!(body["host"], "");
    assert_eq!(body["reason"], "");
    assert_eq!(body["orgId"], "acme");
}

#[test]
fn 例外の登録を断られたら_訳と_名指した物を出す() {
    let refused = |result: Result<String, Refusal>| {
        let mut app = exemptions_ready(ME_EDITOR);
        app.register_exemption_with(exemption_fields());
        let sent = writes(&mut app);
        app.tell(wrote(Topic::ExemptionRegister, sent[0].1, result));
        app
    };
    // 400: capture-ledger の言う文。欄は、空にしない。
    let mut app = refused(refused_with(
        400,
        r#"{"error":"host must be a host name","field":"host"}"#,
    ));
    app.register_exemption_with(exemption_fields());
    assert_eq!(writes(&mut app).len(), 1, "断られた後は、また送れる");
    let app = refused(refused_with(
        400,
        r#"{"error":"host must be a host name","field":"host"}"#,
    ));
    harness(app).get_by_label("400 — host must be a host name");
    // 409: 重なった行の番号か、そのホストの効いている行の User-Agent を、後ろに添える。
    let app = refused(refused_with(
        409,
        r#"{"error":"an active robots exemption already covers this host and path pattern","id":"7"}"#,
    ));
    harness(app).get_by_label(
        "409 — an active robots exemption already covers this host and path pattern: 例外 #7",
    );
    let app = refused(refused_with(
        409,
        r#"{"error":"active robots exemptions for this host use a different user agent","userAgent":"BrowserHive/2.0"}"#,
    ));
    harness(app).get_by_label(
        "409 — active robots exemptions for this host use a different user agent: BrowserHive/2.0",
    );
    // 権限を決められなかった 503: capture-ledger が、何もせずに断った物（届いたかは、分かっている）。
    let app = refused(refused_with(
        503,
        r#"{"error":"authorization service unavailable","code":"authzUnavailable"}"#,
    ));
    harness(app).get_by_label("権限のサービスに届かない（権限を確かめられない）");

    // 届いたか分からない（届かない・ほかの 5xx）: そう言って、一覧を読み直す（鍵の無い頼みなので、送り直す前に確かめる）。
    for result in [Err(Refusal::Unreachable), refused_with(502, "{}")] {
        let mut app = refused(result);
        app.tick(5.0);
        assert!(
            reads(&mut app)
                .iter()
                .any(|(topic, _, _)| *topic == Topic::Exemptions)
        );
        assert!(
            harness(app)
                .query_by_label_contains(
                    "届いたか、分からない。一覧を読み直したので、確かめてから、送り直す"
                )
                .is_some()
        );
    }
    // 断られただけなら、一覧は読み直さない。
    let mut app = refused(refused_with(400, r#"{"error":"x","field":"reason"}"#));
    app.tick(5.0);
    assert_eq!(reads(&mut app), []);
    // サインインが切れていたら、サインインへ移る。
    let mut app = refused(refused_with(401, r#"{"error":"sign in","login":"/login"}"#));
    assert_eq!(
        taken(&mut app),
        [Effect::Go(
            "/login?back=%2Fexemptions%3Fview%3Dtable".to_owned()
        )]
    );
}

#[test]
fn 例外を書けない人と_作り物のデータでは_送らない() {
    // 見られるが、編集できない: 欄もボタンも出さず、入口から押しても、送らない。
    let mut app = exemptions_ready(ME_VIEWER);
    app.register_exemption_with(exemption_fields());
    app.ask_revoke_exemption("4");
    app.answer_revoke_exemption(true);
    assert_eq!(writes(&mut app), []);
    let shown = harness(app);
    shown.get_by_label("登録と取り消しは、編集の権限がある人だけができる");
    assert!(shown.query_by_label("登録する").is_none());
    assert!(shown.query_by_label("取り消す").is_none());

    // 編集できる組織の行だけ、取り消せる（#3 は beta の行・#2 は期限切れ）。
    let mut app = exemptions_ready(ME_EDITOR);
    for number in ["3", "2", "99"] {
        app.ask_revoke_exemption(number);
        app.answer_revoke_exemption(true);
    }
    assert_eq!(writes(&mut app), []);
    assert_eq!(harness(app).query_all_by_label("取り消す").count(), 1);

    // 名乗りの答えを読む前（権限が、まだ分からない）は、送らない。
    let mut app = App::new(Lang::Ja, "/exemptions", "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.register_exemption_with(exemption_fields());
    assert_eq!(writes(&mut app), []);

    // 作り物のデータ: 欄は出るが、送らずに、そう言う。
    let mut app = App::new(Lang::Ja, "/exemptions", "?view=table");
    app.tell(Answer::Health(Ok(
        r#"{"ok":true,"signIn":"off","signedIn":null}"#.to_owned(),
    )));
    app.tick(1.0);
    app.register_exemption_with(capture_deck_core::exemptions::Fields {
        org: "sample".to_owned(),
        ..exemption_fields()
    });
    app.ask_revoke_exemption("4");
    app.answer_revoke_exemption(true);
    assert_eq!(taken(&mut app), []);
    let shown = harness(app);
    assert_eq!(
        shown
            .query_all_by_label("作り物のデータでは、送らない（サインインの設定が無い）")
            .count(),
        2
    );
}

#[test]
fn 例外の取り消しは_確かめの窓を挟み_窓は_開いた時の相手を持つ() {
    let mut shown = harness(exemptions_ready(ME_EDITOR));
    taken(shown.state_mut());
    // 取り消せる行（#4）の「取り消す」を押すと、確かめの窓が開く。まだ、送らない。
    shown.get_by_label("取り消す").click();
    shown.run_steps(3);
    assert_eq!(writes(shown.state_mut()), []);
    shown.get_by_label_contains("例外 #4（組織 acme・host-4.example.com /）を取り消す。");
    // やめる: 窓を閉じて、送らない。
    shown.get_by_label("やめる").click();
    shown.run_steps(3);
    assert!(shown.query_by_label("取り消しを送る").is_none());
    assert_eq!(writes(shown.state_mut()), []);

    // もう 1 度開く。窓を開いている間に、後ろの一覧が読み直されて、行が替わっても、相手は #4 のまま。
    shown.get_by_label("取り消す").click();
    shown.run_steps(3);
    shown.state_mut().open("/exemptions", "?view=table");
    let (list, _) = exemptions_asked(shown.state_mut(), 50.0);
    shown.state_mut().tell(read_answer(
        Topic::Exemptions,
        list,
        Ok(exemptions_json(&[
            exemption_item(6, "active", "acme"),
            exemption_item(5, "active", "acme"),
        ])),
    ));
    shown.run_steps(3);
    shown.get_by_label_contains("例外 #4（組織 acme・host-4.example.com /）を取り消す。");
    shown.get_by_label("取り消しを送る").click();
    shown.run_steps(3);
    let sent = writes(shown.state_mut());
    assert_eq!(sent.len(), 1);
    let (topic, turn, target, body) = sent[0].clone();
    assert_eq!(topic, Topic::ExemptionRevoke);
    assert_eq!(target, "/api/robots-exemptions/4/revoke");
    assert_eq!(body, "{}");
    // 窓は閉じる。答えを待つ間は、ほかの行も、取り消しを送らない。
    assert!(shown.query_by_label("取り消しを送る").is_none());
    shown.state_mut().ask_revoke_exemption("6");
    shown.state_mut().answer_revoke_exemption(true);
    assert_eq!(writes(shown.state_mut()), []);

    // 取り消せた: そう言って、一覧を読み直す。
    shown
        .state_mut()
        .tell(wrote(Topic::ExemptionRevoke, turn, Ok("{}".to_owned())));
    shown.run_steps(3);
    shown.get_by_label("取り消した。次に送る段から効く");
    assert!(
        reads(shown.state_mut())
            .iter()
            .any(|(topic, _, _)| *topic == Topic::Exemptions)
    );
    // 断られた時は、訳を出す（もう取り消してある、など）。
    shown.state_mut().ask_revoke_exemption("6");
    shown.state_mut().answer_revoke_exemption(true);
    let sent = writes(shown.state_mut());
    assert_eq!(sent[0].2, "/api/robots-exemptions/6/revoke");
    shown.state_mut().tell(wrote(
        Topic::ExemptionRevoke,
        sent[0].1,
        refused_with(409, r#"{"error":"robots exemption is already revoked"}"#),
    ));
    shown.run_steps(3);
    shown.get_by_label("409 — robots exemption is already revoked");
}

#[test]
fn 期限の欄の既定の日は_画面を開いた時にだけ入り_空にした欄を_その場で戻さない() {
    let mut app = exemptions_ready(ME_EDITOR);
    // 2026-12-30T00:00:00Z。試験の暦は UTC で、既定の日は 30 日後。
    app.set_wall(1_798_588_800_000);
    let mut shown = harness(app);
    shown.run_steps(3);
    shown.state_mut().take_effects();
    // 開いた時に、既定の日が入っている（ほかの欄は空のまま、送る。検査は capture-ledger がする）。
    shown.get_by_label("登録する").click();
    shown.run_steps(3);
    let sent = writes(shown.state_mut());
    let body: serde_json::Value = serde_json::from_str(&sent[0].3).unwrap();
    assert_eq!(body["expiresAt"], "2027-01-29T23:59:59.000Z");
    shown.state_mut().tell(wrote(
        Topic::ExemptionRegister,
        sent[0].1,
        refused_with(400, r#"{"error":"host","field":"host"}"#),
    ));
    // 期限の欄を空にして送ると、期限の無い本文になる（描くたびに、既定の日を入れ直さない）。
    shown.run_steps(3);
    shown
        .state_mut()
        .register_exemption_with(capture_deck_core::exemptions::Fields {
            expires: String::new(),
            ..exemption_fields()
        });
    shown.run_steps(3);
    let sent = writes(shown.state_mut());
    let body: serde_json::Value = serde_json::from_str(&sent[0].3).unwrap();
    assert_eq!(body.get("expiresAt"), None);
    shown.state_mut().tell(wrote(
        Topic::ExemptionRegister,
        sent[0].1,
        refused_with(400, r#"{"error":"host","field":"host"}"#),
    ));
    // 画面を開き直すと、空の欄に、既定の日が、もう 1 度入る。
    shown.state_mut().open("/exemptions", "?view=table");
    shown.run_steps(3);
    shown.state_mut().take_effects();
    shown.get_by_label("登録する").click();
    shown.run_steps(3);
    let sent = writes(shown.state_mut());
    let body: serde_json::Value = serde_json::from_str(&sent[0].3).unwrap();
    assert_eq!(body["expiresAt"], "2027-01-29T23:59:59.000Z");
}

#[test]
fn 確かめの窓を開いた後に_権限か行の様子が変わったら_取り消しを送らない() {
    // 窓を開いたまま、名乗りの答えが読み直されて、見るだけになった。
    let mut app = exemptions_ready(ME_EDITOR);
    app.ask_revoke_exemption("4");
    app.open("/exemptions", "?view=table");
    let (list, me) = exemptions_asked(&mut app, 50.0);
    app.tell(read_answer(
        Topic::ExemptionsMe,
        me,
        Ok(ME_VIEWER.to_owned()),
    ));
    app.answer_revoke_exemption(true);
    assert_eq!(writes(&mut app), []);
    // 窓は閉じ、送らなかった訳を言う。
    let shown = harness(app);
    shown.get_by_label("例外 #4 は、もう取り消せない（権限か、行の様子が変わった）ので、送らない");
    assert!(shown.query_by_label("取り消しを送る").is_none());
    let _ = list;

    // 窓を開いたまま、一覧が読み直されて、その行が、もう取り消されていた。
    let mut app = exemptions_ready(ME_EDITOR);
    app.ask_revoke_exemption("4");
    app.open("/exemptions", "?view=table");
    let (list, _) = exemptions_asked(&mut app, 50.0);
    app.tell(read_answer(
        Topic::Exemptions,
        list,
        Ok(exemptions_json(&[exemption_item(4, "revoked", "acme")])),
    ));
    app.answer_revoke_exemption(true);
    assert_eq!(writes(&mut app), []);

    // 一覧から、その行が消えていても、組織を編集できれば、窓の相手に送る（今までどおり）。
    let mut app = exemptions_ready(ME_EDITOR);
    app.ask_revoke_exemption("4");
    app.open("/exemptions", "?view=table");
    let (list, _) = exemptions_asked(&mut app, 50.0);
    app.tell(read_answer(
        Topic::Exemptions,
        list,
        Ok(exemptions_json(&[exemption_item(3, "active", "beta")])),
    ));
    app.answer_revoke_exemption(true);
    let sent = writes(&mut app);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].2, "/api/robots-exemptions/4/revoke");
}

#[test]
fn server_の様子が分からない間は_書く頼みを送らず_そう言う() {
    let mut app = exemptions_ready(ME_EDITOR);
    app.tell(Answer::Health(Err(Refusal::Unreachable)));
    app.take_effects();
    app.register_exemption_with(exemption_fields());
    assert_eq!(writes(&mut app), []);
    harness(app).get_by_label("server の様子が分からないので、送らない");
}

/// 積んだ頼みのうち、予定の読み（頼みの番号）。
fn schedule_asks(app: &mut App) -> Vec<u32> {
    app.take_effects()
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Ask(Ask::Read {
                topic: Topic::Schedules,
                turn,
                target,
            }) => {
                assert_eq!(target, "/api/schedules");
                Some(turn)
            }
            _ => None,
        })
        .collect()
}

/// capture-ledger の予定 1 つ（作り物。回は無い）。
fn schedule_item(name: &str, health: &str) -> serde_json::Value {
    serde_json::json!({
        "id": format!("{name:0>8}-6a1e-4000-8000-000000000009"),
        "name": name,
        "cron": "0 4 * * *",
        "timezone": "Asia/Tokyo",
        "enabled": health != "paused",
        "health": health,
        "blockedBy": serde_json::Value::Null,
        "nextRunAt": "2026-12-31T19:00:00.000Z",
        "runRequestedAt": serde_json::Value::Null,
        "seeds": ["https://example.com/"],
        "maxDepth": 2,
        "scripts": [],
        "recentRuns": [],
    })
}

fn schedules_json(items: &[serde_json::Value]) -> String {
    serde_json::json!({ "schedules": items }).to_string()
}

/// 作り物の予定の一覧（予定どおり・直近の回が失敗・止めている）。core の、作り物の答えと同じ物。
fn sample_schedules() -> String {
    capture_deck_core::sample::answer("/api/schedules").expect("作り物が在る")
}

#[test]
fn サインインしている間は_どの画面でも_予定を_間を置いて読む() {
    let mut app = signed_in_at("/crawls", ME_EDITOR);
    app.tick(1.0);
    let first = schedule_asks(&mut app);
    assert_eq!(first.len(), 1);
    // 答えを待つ間は、訊き直さない。
    app.tick(10.0);
    assert!(schedule_asks(&mut app).is_empty());
    app.tell(read_answer(
        Topic::Schedules,
        first[0],
        Ok(schedules_json(&[schedule_item("a", "ok")])),
    ));
    assert_eq!(app.status()["schedules"], "1");
    // 待っている物が無ければ、前に訊いてから 30 秒の後に、読み直す（訊いたのは、1 秒の時）。
    app.tick(30.9);
    assert!(schedule_asks(&mut app).is_empty());
    app.tick(31.0);
    let second = schedule_asks(&mut app);
    assert_eq!(second.len(), 1);
    // 順番待ちの予定が在る間は、5 秒おき。時計の答え（次に何かを訊くまでの秒）にも、その時が入る。
    app.tell(read_answer(
        Topic::Schedules,
        second[0],
        Ok(schedules_json(&[schedule_item("a", "blocked")])),
    ));
    let wait = app.tick(32.0).expect("待つ時が在る");
    assert!(wait <= 4.0 + 1e-9, "{wait}");
    assert!(schedule_asks(&mut app).is_empty());
    app.tick(36.0);
    let third = schedule_asks(&mut app);
    assert_eq!(third.len(), 1);
    // 読めなかった時も、間を置いて、訊き直す。前に読めた予定は、残す。
    app.tell(read_answer(
        Topic::Schedules,
        third[0],
        Err(Refusal::Status {
            status: 500,
            body: "{}".to_owned(),
        }),
    ));
    assert_eq!(app.status()["schedules"], "failed");
    app.tick(40.9);
    assert!(schedule_asks(&mut app).is_empty());
    app.tick(41.0);
    assert_eq!(schedule_asks(&mut app).len(), 1);
    // 古い番号の答えは、受けない。
    app.tell(read_answer(
        Topic::Schedules,
        first[0],
        Ok(schedules_json(&[])),
    ));
    assert_eq!(app.status()["schedules"], "failed");
}

#[test]
fn 定期実行の画面は_予定と_直近の回を出す() {
    let mut app = signed_in_at("/schedules", ME_EDITOR);
    assert_eq!(app.status()["screen"], "schedules");
    app.tick(1.0);
    let asked = schedule_asks(&mut app);
    app.tell(read_answer(
        Topic::Schedules,
        asked[0],
        Ok(sample_schedules()),
    ));
    assert_eq!(app.status()["schedules"], "3");
    let mut shown = harness(app);
    // 予定ごとに、名・状態・次の回。
    shown.get_by_label("news-daily");
    shown.get_by_label("予定どおり");
    shown.get_by_label("shop-weekly");
    shown.get_by_label("直近の回が、失敗した");
    shown.get_by_label("docs-paused");
    shown.get_by_label("止めている");
    shown.get_by_label("まだ、回が無い");
    shown.get_by_label_contains("毎日 04:00（Asia/Tokyo） ・ 次の回 ");
    shown.get_by_label_contains("毎週月曜 05:30（Asia/Tokyo）");
    // よく使う形でない式は、式のまま。新しいバージョンが出ている script は、そう言う。
    shown.get_by_label_contains("15 */6 * * *（Asia/Tokyo）");
    shown.get_by_label_contains("autoscroll@2（新しいバージョン 3）");
    // 回の行: 結果・遅れ・欠け・理由・前回からの変化。
    assert_eq!(shown.query_all_by_label("撮れた 40").count(), 2);
    shown.get_by_label("一部失敗（撮れた 38・失敗 2）");
    shown.get_by_label("失敗");
    shown.get_by_label("欠け 2");
    shown.get_by_label("1 分遅れ");
    shown.get_by_label("the flow failed without saying why");
    shown.get_by_label("中身の変化（3 / 40 ページ）");
    shown.get_by_label("変化なし（40 ページ）");
    shown.get_by_label("初回（前の回が無い）");
    // 撮れていない予定は、定期実行の帯と、タブの数に出る。
    shown.get_by_label(
        "定期実行「shop-weekly」: 直近の回が、失敗した（the flow failed without saying why）",
    );
    shown.get_by_label("定期実行 (1)");
    // 回の id から、そのクロールの画面へ移れる。
    shown
        .get_all_by_label("00000000")
        .next()
        .expect("回の id")
        .click();
    shown.run_steps(3);
    assert_eq!(shown.state().status()["screen"], "crawl");
}

#[test]
fn 定期実行の帯は_どの画面でも出て_読めない時は_そう言う() {
    let mut app = signed_in_at("/archives", ME_EDITOR);
    app.tick(1.0);
    let asked = schedule_asks(&mut app);
    app.tell(read_answer(
        Topic::Schedules,
        asked[0],
        Ok(sample_schedules()),
    ));
    let mut shown = harness(app);
    shown.get_by_label_contains("定期実行「shop-weekly」: 直近の回が、失敗した");
    shown.get_by_label("定期実行 (1)");
    // 帯から、定期実行の画面へ移れる。
    shown.get_by_label("定期実行を開く").click();
    shown.run_steps(3);
    assert_eq!(shown.state().status()["screen"], "schedules");
    assert!(shown.query_by_label("定期実行を開く").is_none());

    // 予定を読めなかった: 帯で、そう言う（「何も起きていない」と、取り違えない）。前に読めた予定は、残す。
    let again = schedule_asks(shown.state_mut());
    assert_eq!(again.len(), 1, "画面を開いた時に、読み直す");
    shown.state_mut().tell(read_answer(
        Topic::Schedules,
        again[0],
        Err(Refusal::Status {
            status: 502,
            body: r#"{"error":"upstream"}"#.to_owned(),
        }),
    ));
    shown.run_steps(3);
    // 訳は、帯だけが言う（定期実行の画面の中で、同じ文を、もう 1 度出さない）。
    shown.get_by_label("定期実行の状態を読めない（502 — upstream）");
    shown.get_by_label("news-daily");

    // 何も起きていなければ、帯も、数も、出さない。
    let mut app = signed_in_at("/crawls", ME_EDITOR);
    app.tick(1.0);
    let asked = schedule_asks(&mut app);
    app.tell(read_answer(
        Topic::Schedules,
        asked[0],
        Ok(schedules_json(&[
            schedule_item("a", "ok"),
            schedule_item("b", "blocked"),
            schedule_item("c", "paused"),
        ])),
    ));
    let shown = harness(app);
    shown.get_by_label("定期実行");
    assert!(shown.query_by_label_contains("定期実行「").is_none());
}

#[test]
fn 作り物のデータでは_予定は_画面を開いた時にだけ読む() {
    let off = r#"{"ok":true,"signIn":"off","signedIn":null}"#;
    // ほかの画面では、読まない（帯も、出ない）。
    let mut app = App::new(Lang::Ja, "/crawls", "?view=table");
    app.tell(Answer::Health(Ok(off.to_owned())));
    app.tick(1.0);
    assert_eq!(app.status()["schedules"], "none");
    // 定期実行の画面を開いたら、作り物の予定を、1 度だけ読む（server には、訊かない）。
    let mut app = App::new(Lang::Ja, "/schedules", "?view=table");
    app.tell(Answer::Health(Ok(off.to_owned())));
    app.tick(1.0);
    app.tick(100.0);
    assert_eq!(app.take_effects(), []);
    assert_eq!(app.status()["schedules"], "3");
    let shown = harness(app);
    shown.get_by_label("作り物のデータ（作り物の予定を出す）");
    shown.get_by_label("news-daily");
    // server の様子が分からない間は、訊かず、「読んでいる」とも言わない。
    let mut app = App::new(Lang::Ja, "/schedules", "?view=table");
    app.tick(1.0);
    assert_eq!(app.take_effects(), []);
    assert!(harness(app).query_by_label_contains("読んでいる").is_none());
}

#[test]
fn 予定の答えが_15_秒来なければ_読めなかった事にして_帯を出し_間を置いて訊き直す() {
    let mut app = signed_in_at("/crawls", ME_EDITOR);
    app.tick(1.0);
    let first = schedule_asks(&mut app);
    assert_eq!(first.len(), 1);
    // 待つ間の、時計の答えは、待つ長さの上限まで（訊いたのは、1 秒の時）。
    let wait = app.tick(2.0).expect("待つ時が在る");
    assert!(wait <= 14.0 + 1e-9, "{wait}");
    app.tick(15.9);
    assert_eq!(app.status()["schedules"], "asking");
    // 15 秒を越えた: 読めなかった事にする。訊き直すのは、いつもの間（待つ物が無ければ、30 秒）の後。
    app.tick(16.0);
    assert_eq!(app.status()["schedules"], "failed");
    assert!(schedule_asks(&mut app).is_empty());
    // 遅れて届いた答えは、受けない。
    app.tell(read_answer(
        Topic::Schedules,
        first[0],
        Ok(schedules_json(&[schedule_item("a", "ok")])),
    ));
    assert_eq!(app.status()["schedules"], "failed");
    app.tick(30.9);
    assert!(schedule_asks(&mut app).is_empty());
    app.tick(31.0);
    let second = schedule_asks(&mut app);
    assert_eq!(second.len(), 1);
    // 帯が、そう言う（どの表の画面でも）。読めたら、消える。
    let mut shown = harness(app);
    shown.get_by_label("定期実行の状態を読めない（15 秒待っても、答えが来ない）");
    shown.state_mut().tell(read_answer(
        Topic::Schedules,
        second[0],
        Ok(schedules_json(&[schedule_item("a", "ok")])),
    ));
    shown.run_steps(3);
    assert!(
        shown
            .query_by_label_contains("定期実行の状態を読めない")
            .is_none()
    );
}

/// 予定の id（[`schedule_item`] が作る物）。
fn schedule_id(name: &str) -> String {
    format!("{name:0>8}-6a1e-4000-8000-000000000009")
}

/// 走ったままの回が在る予定（締められる）。塞いでいるクロールの id は `0000abcd-…`。
const STUCK_CRAWL: &str = "0000abcd-6a1e-4000-8000-000000000001";

/// `path` の画面で、予定（a: 予定どおり・p: 止めている・s: 回が走ったまま）を読み終えた形。
fn schedules_ready(path: &str) -> App {
    let mut app = signed_in_at(path, ME_EDITOR);
    app.tick(1.0);
    let asked = schedule_asks(&mut app);
    let mut stuck = schedule_item("s", "stuck");
    stuck["blockedBy"] =
        serde_json::json!({ "crawlId": STUCK_CRAWL, "startedAt": "2026-12-30T00:00:00.000Z" });
    app.tell(read_answer(
        Topic::Schedules,
        asked[0],
        Ok(schedules_json(&[
            schedule_item("a", "ok"),
            schedule_item("p", "paused"),
            stuck,
        ])),
    ));
    app
}

#[test]
fn 予定の操作は_行き先と空の本文を送り_待つ間は_もう送らない() {
    let mut app = schedules_ready("/schedules");
    app.act_on_schedule(Action::Run, &schedule_id("a"));
    let sent = writes(&mut app);
    assert_eq!(sent.len(), 1);
    let (topic, turn, target, body) = sent[0].clone();
    assert_eq!(topic, Topic::ScheduleAct);
    assert_eq!(target, format!("/api/schedules/{}/run", schedule_id("a")));
    assert_eq!(body, "{}");
    // 答えを待つ間は、ほかの操作も、送らない。画面を離れて戻っても。
    app.act_on_schedule(Action::Pause, &schedule_id("a"));
    app.open("/search", "?view=table");
    app.open("/schedules", "?view=table");
    app.act_on_schedule(Action::Repin, &schedule_id("p"));
    assert_eq!(writes(&mut app), []);
    // 一覧に無い予定は、相手にしない。
    app.act_on_schedule(Action::Run, "no-such");
    assert_eq!(writes(&mut app), []);

    // 済んだら、そう言って、予定と、クロールの一覧を、読み直す（走る物が、変わる）。
    app.tell(wrote(Topic::ScheduleAct, turn, Ok("{}".to_owned())));
    app.tick(50.0);
    let after = app.take_effects();
    assert!(after.contains(&Effect::Ask(Ask::Crawls)), "{after:?}");
    assert!(
        after.iter().any(|effect| matches!(
            effect,
            Effect::Ask(Ask::Read {
                topic: Topic::Schedules,
                ..
            })
        )),
        "{after:?}"
    );
    let mut shown = harness(app);
    shown.get_by_label("頼んだ。次の周回で始まる（走っているクロールが在れば、その後に）");
    // 止めている予定には「再開」、動いている予定には「止める」。走ったままの回が在れば、締めるボタン。
    assert_eq!(shown.query_all_by_label("いま撮る").count(), 3);
    assert_eq!(shown.query_all_by_label("止める").count(), 2);
    assert_eq!(shown.query_all_by_label("再開").count(), 1);
    shown.get_by_label("走ったままの行 0000abcd を締める");
    // ほかの操作の行き先。
    shown.state_mut().take_effects();
    shown.get_by_label("再開").click();
    shown.run_steps(3);
    let sent = writes(shown.state_mut());
    assert_eq!(
        sent[0].2,
        format!("/api/schedules/{}/resume", schedule_id("p"))
    );
}

#[test]
fn 予定を消す_締めるは_確かめの窓を挟み_窓は_開いた時の相手を持つ() {
    let mut shown = harness(schedules_ready("/schedules"));
    shown.state_mut().take_effects();
    // 消す: 窓が開く。まだ、送らない。
    shown
        .state_mut()
        .act_on_schedule(Action::Delete, &schedule_id("a"));
    shown.run_steps(3);
    assert_eq!(writes(shown.state_mut()), []);
    shown.get_by_label("予定「a」を消す。撮った回の行は、残る。");
    // やめる。
    shown.get_by_label("やめる").click();
    shown.run_steps(3);
    assert!(shown.query_by_label("消すのを送る").is_none());
    assert_eq!(writes(shown.state_mut()), []);
    // もう 1 度開き、窓を開いたまま、後ろの一覧が、別の予定に読み直されても、相手は「a」のまま。
    shown
        .state_mut()
        .act_on_schedule(Action::Delete, &schedule_id("a"));
    shown.state_mut().open("/schedules", "?view=table");
    shown.run_steps(3);
    let asked = schedule_asks(shown.state_mut());
    shown.state_mut().tell(read_answer(
        Topic::Schedules,
        asked[0],
        Ok(schedules_json(&[schedule_item("z", "ok")])),
    ));
    shown.run_steps(3);
    shown.get_by_label("予定「a」を消す。撮った回の行は、残る。");
    shown.get_by_label("消すのを送る").click();
    shown.run_steps(3);
    let sent = writes(shown.state_mut());
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].2,
        format!("/api/schedules/{}/delete", schedule_id("a"))
    );
    assert_eq!(sent[0].3, "{}");
    assert!(shown.query_by_label("消すのを送る").is_none());

    // 締める: クロールの道へ、決まった理由の句を送る。
    let mut shown = harness(schedules_ready("/schedules"));
    shown.state_mut().take_effects();
    shown
        .get_by_label("走ったままの行 0000abcd を締める")
        .click();
    shown.run_steps(3);
    assert_eq!(writes(shown.state_mut()), []);
    shown.get_by_label_contains("クロール 0000abcd を、失敗として締める（予定「s」）。");
    shown.get_by_label("締めるのを送る").click();
    shown.run_steps(3);
    let sent = writes(shown.state_mut());
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, Topic::ScheduleAct);
    assert_eq!(sent[0].2, format!("/api/crawls/{STUCK_CRAWL}/failed"));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&sent[0].3).unwrap(),
        serde_json::json!({ "reason": "closed from the schedules view" })
    );
    shown.state_mut().tell(wrote(
        Topic::ScheduleAct,
        sent[0].1,
        Ok(r#"{"closed":true}"#.to_owned()),
    ));
    shown.run_steps(3);
    shown.get_by_label("締めた");
    // もう終わっていたクロールには、capture-ledger が 200 で `closed: false` を返す。締めたと言わない。
    let s = schedule_id("s");
    shown.state_mut().take_effects();
    shown.state_mut().act_on_schedule(Action::Close, &s);
    shown.state_mut().answer_schedule_confirm(true);
    let sent = writes(shown.state_mut());
    shown.state_mut().tell(wrote(
        Topic::ScheduleAct,
        sent[0].1,
        Ok(r#"{"closed":false}"#.to_owned()),
    ));
    shown.run_steps(3);
    shown.get_by_label("締めなかった（そのクロールは、もう終わっている）");
    // 締められない予定（走ったままの回が無い）は、入口から押しても、送らない。
    shown.state_mut().take_effects();
    shown
        .state_mut()
        .act_on_schedule(Action::Close, &schedule_id("a"));
    shown.state_mut().answer_schedule_confirm(true);
    assert_eq!(writes(shown.state_mut()), []);
}

#[test]
fn 予定の操作を断られたら_訳を出し_作り物のデータでは_送らない() {
    let refused = |result: Result<String, Refusal>| {
        let mut app = schedules_ready("/schedules");
        app.act_on_schedule(Action::Pause, &schedule_id("a"));
        let sent = writes(&mut app);
        app.tell(wrote(Topic::ScheduleAct, sent[0].1, result));
        app
    };
    harness(refused(refused_with(404, r#"{"error":"not found"}"#))).get_by_label("404 — not found");
    // 届いたか分からない時は、そう言う（予定は、読み直す）。
    let mut app = refused(Err(Refusal::Unreachable));
    app.tick(50.0);
    assert_eq!(schedule_asks(&mut app).len(), 1);
    assert!(
        harness(app)
            .query_by_label_contains("届いたか、分からない")
            .is_some()
    );
    // サインインが切れていたら、サインインへ移る。
    let mut app = refused(refused_with(401, r#"{"error":"sign in","login":"/login"}"#));
    assert!(taken(&mut app).contains(&Effect::Go(
        "/login?back=%2Fschedules%3Fview%3Dtable".to_owned()
    )));
    // 作り物のデータ: ボタンは出るが、送らずに、そう言う。
    let mut app = App::new(Lang::Ja, "/schedules", "?view=table");
    app.tell(Answer::Health(Ok(
        r#"{"ok":true,"signIn":"off","signedIn":null}"#.to_owned(),
    )));
    app.tick(1.0);
    let id = "00000000-0000-4000-8000-000000000201";
    app.act_on_schedule(Action::Run, id);
    app.act_on_schedule(Action::Delete, id);
    app.answer_schedule_confirm(true);
    assert_eq!(app.take_effects(), []);
    harness(app).get_by_label("作り物のデータでは、送らない（サインインの設定が無い）");
}

/// 新しいクロールの画面で、起点を書いた形（このページだけ）。予定は、読み終えている。
fn ready_to_schedule() -> App {
    let mut app = schedules_ready("/start");
    app.fill(Form {
        seeds: "https://example.com/".to_owned(),
        ..Form::default()
    });
    taken(&mut app);
    app
}

#[test]
fn 定期にするは_始める時と同じ本文で_予定を作る() {
    let mut app = ready_to_schedule();
    app.make_schedule(" nightly ", " 0 4 * * * ");
    let sent = writes(&mut app);
    assert_eq!(sent.len(), 1);
    let (topic, turn, target, body) = sent[0].clone();
    assert_eq!(topic, Topic::ScheduleCreate);
    assert_eq!(target, "/api/schedules");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&body).unwrap(),
        serde_json::json!({
            "name": "nightly",
            "cron": "0 4 * * *",
            "request": { "maxDepth": 0, "seeds": ["https://example.com/"] },
        })
    );
    // 答えを待つ間は、もう 1 度送らない。
    app.make_schedule("nightly", "0 4 * * *");
    assert_eq!(writes(&mut app), []);
    // 作れた: 次の回を言い、名の欄を空にして、予定を読み直す。
    app.tell(wrote(
        Topic::ScheduleCreate,
        turn,
        Ok(
            r#"{"id":"x","nextRunAt":"2026-12-31T19:00:00.000Z","timezone":"Asia/Tokyo"}"#
                .to_owned(),
        ),
    ));
    app.tick(50.0);
    assert_eq!(schedule_asks(&mut app).len(), 1);
    let mut shown = harness(app);
    shown.get_by_label("予定を作った。次の回は 12-31 19:00Z");
    // 見本の式を押すと、式の欄に入る。
    shown.get_by_label("毎週月曜 04:00").click();
    shown.run_steps(3);
    shown.state_mut().take_effects();
    shown.get_by_label("この中身で、定期にする").click();
    shown.run_steps(3);
    let again = writes(shown.state_mut());
    assert_eq!(again.len(), 1);
    let body: serde_json::Value = serde_json::from_str(&again[0].3).unwrap();
    assert_eq!(body["cron"], "0 4 * * 1");
    assert_eq!(body["name"], "");
}

#[test]
fn 定期にするを断られたら_訳を出し_送れない時は_送らない() {
    let refused = |result: Result<String, Refusal>| {
        let mut app = ready_to_schedule();
        app.make_schedule("nightly", "bad");
        let sent = writes(&mut app);
        app.tell(wrote(Topic::ScheduleCreate, sent[0].1, result));
        app
    };
    harness(refused(refused_with(
        409,
        r#"{"error":"a schedule with this name already exists"}"#,
    )))
    .get_by_label("同じ名前の予定が在る。別の名前にする");
    harness(refused(refused_with(
        400,
        r#"{"error":"invalid cron","hint":"expected 5 fields"}"#,
    )))
    .get_by_label("cron の式を読めない（expected 5 fields）");
    harness(refused(refused_with(400, r#"{"error":"invalid cron"}"#)))
        .get_by_label("cron の式を読めない");
    harness(refused(refused_with(
        400,
        r#"{"error":"cron runs too often","gapMinutes":5,"minIntervalMinutes":60}"#,
    )))
    .get_by_label("間隔が短すぎる（5 分。下限は 60 分）");
    // ほかの断りは、状態と、capture-ledger の言う文。
    harness(refused(refused_with(
        400,
        r#"{"error":"seeds must be http(s) URLs"}"#,
    )))
    .get_by_label("400 — seeds must be http(s) URLs");
    // 届いたか分からない時は、そう言って、予定を読み直す（鍵の無い頼みなので、送り直す前に確かめる）。
    let mut app = refused(refused_with(502, "{}"));
    app.tick(50.0);
    assert_eq!(schedule_asks(&mut app).len(), 1);
    assert!(
        harness(app)
            .query_by_label_contains("届いたか、分からない")
            .is_some()
    );

    // 起点が無ければ、送らない（ボタンも、押せない）。
    let mut app = schedules_ready("/start");
    app.make_schedule("nightly", "0 4 * * *");
    assert_eq!(writes(&mut app), []);
    // 始められない人は、送らずに、そう言う。
    let mut app = signed_in_at("/start", r#"{"subject":"alice","canSubmit":false}"#);
    app.fill(Form {
        seeds: "https://example.com/".to_owned(),
        ..Form::default()
    });
    app.make_schedule("nightly", "0 4 * * *");
    assert_eq!(writes(&mut app), []);
    // 欄の数が読めない時は、送らずに、欄の誤りを言う。
    let mut app = ready_to_schedule();
    app.fill(Form {
        seeds: "https://example.com/".to_owned(),
        follow: true,
        max_depth: "many".to_owned(),
        ..Form::default()
    });
    app.make_schedule("nightly", "0 4 * * *");
    assert_eq!(writes(&mut app), []);
}

#[test]
fn 確かめの窓を開いたまま_ほかの操作を送っても_窓の操作を_黙って捨てない() {
    let mut shown = harness(schedules_ready("/schedules"));
    shown.state_mut().take_effects();
    // 「a」を消す窓を開いたまま、「p」を再開する。
    shown
        .state_mut()
        .act_on_schedule(Action::Delete, &schedule_id("a"));
    shown
        .state_mut()
        .act_on_schedule(Action::Resume, &schedule_id("p"));
    let resumed = writes(shown.state_mut());
    assert_eq!(resumed.len(), 1);
    shown.run_steps(3);
    // 答えを待つ間: 窓は残り、「送る」は押せない。入口から送ると答えても、送らず、窓を残す。
    shown.get_by_label("ほかの操作の答えを待っている");
    shown.state_mut().answer_schedule_confirm(true);
    assert_eq!(writes(shown.state_mut()), []);
    shown.run_steps(3);
    shown.get_by_label("予定「a」を消す。撮った回の行は、残る。");
    // 答えが届いたら、窓で送れる（相手は、開いた時の「a」のまま）。
    shown
        .state_mut()
        .tell(wrote(Topic::ScheduleAct, resumed[0].1, Ok("{}".to_owned())));
    shown.run_steps(3);
    shown.state_mut().take_effects();
    shown.get_by_label("消すのを送る").click();
    shown.run_steps(3);
    let sent = writes(shown.state_mut());
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].2,
        format!("/api/schedules/{}/delete", schedule_id("a"))
    );
}

/// リンクの構成の画面で開くクロール（[`crawls_json`] の頭のクロール）。
const LINKS_CRAWL: &str = "00000000-6a1e-4000-8000-000000000003";

/// リンクの構成の答え: 起点（1）・その子（2 と 3）・2 の子（4）。束は 2 に 1 つ。規則で落としたホストは 2 つ。
fn structure_json() -> String {
    let page = |id: &str, parent: Option<&str>, depth: u32, path: &str, state: &str| {
        serde_json::json!({
            "id": id, "parent": parent, "depth": depth,
            "url": format!("https://example.com{path}"), "title": null,
            "state": state, "reason": if state == "failed" { Some("timeout") } else { None },
        })
    };
    serde_json::json!({
        "crawlId": LINKS_CRAWL, "recorded": true,
        "summary": {
            "captured": 3, "failed": 1, "skipped": 2, "pending": 0, "maxPages": 5,
            "maxDepth": 9, "closed": 0, "skip": 7, "hosts": 2, "nofollow": 4,
        },
        "pages": [
            page("1", None, 0, "/", "captured"),
            page("2", Some("1"), 1, "/a", "captured"),
            page("3", Some("1"), 1, "/b", "failed"),
            page("4", Some("2"), 2, "/a/deep", "captured"),
        ],
        "bundles": [{ "from": "2", "outcome": "max_depth", "urls": 9 }],
        "hosts": [{ "hostname": "ads.example.net", "urls": 6 }, { "hostname": "cdn.example.org", "urls": 1 }],
        "cross": [["3", "2"]], "crossTruncated": false,
    })
    .to_string()
}

/// ページ 2 の、出入りのリンクの答え。
fn page_links_json() -> String {
    serde_json::json!({
        "in": [{ "from": "1", "text": "A へ" }, { "from": "3", "text": "" }],
        "out": [
            { "seq": 0, "url": "https://example.com/a/deep", "text": "深い所", "rule": 1, "outcome": "followed", "to": "4" },
            { "seq": 1, "url": "https://example.com/a/too-deep", "text": "", "rule": 1, "outcome": "max_depth", "to": null },
            { "seq": 2, "url": "https://ads.example.net/x", "text": "広告", "rule": 2, "outcome": "skip", "to": null },
        ],
    })
    .to_string()
}

/// リンクの構成の画面の、読みの頼み（何の読みか・番号・行き先）。
fn link_reads(app: &mut App) -> Vec<(Topic, u32, String)> {
    reads(app)
        .into_iter()
        .filter(|(topic, _, _)| matches!(topic, Topic::Links | Topic::LinksPage))
        .collect()
}

/// リンクの構成の画面を、`tail`（空か、`/<ページ>`）で開き、構成を読み終えた形。選んだページの頼みの番号も返す。
fn links_ready(tail: &str) -> (App, Option<u32>) {
    let mut app = signed_in_at(&format!("/links/{LINKS_CRAWL}{tail}"), ME_EDITOR);
    app.tick(1.0);
    let asked = link_reads(&mut app);
    assert_eq!(asked[0].0, Topic::Links);
    assert_eq!(asked[0].2, format!("/api/crawls/{LINKS_CRAWL}/links"));
    app.tell(read_answer(Topic::Links, asked[0].1, Ok(structure_json())));
    (app, asked.get(1).map(|(_, turn, _)| *turn))
}

#[test]
fn リンクの構成は_内訳と木を出し_ページを選ぶと_出入りのリンクを読む() {
    let (app, page_turn) = links_ready("");
    assert_eq!(page_turn, None);
    assert_eq!(app.status()["screen"], "links");
    assert_eq!(app.status()["links"], "4");
    let mut shown = harness(app);
    // 内訳の帯: 0 の区切りは出さず、取れなかったと見送ったは 1 つ。nofollow は、脇で言う。
    shown.get_by_label("見つけた別々の URL 27 本（起点を除く）は、どうなったか");
    for part in [
        "■ 撮った 3",
        "■ 取れず・見送り 3",
        "■ 枚数で切った 5",
        "■ 深さで切った 9",
        "■ 規則で落とした（2 個のホスト） 7",
        "ほかに nofollow で外した 4 本",
    ] {
        shown.get_by_label(part);
    }
    assert!(shown.query_by_label_contains("これから").is_none());
    // 木: 起点と同じ origin のページは、path で出す。撮れていないページは、結末と訳。束は、理由と数。
    for row in [
        "/",
        "/a",
        "/a/deep",
        "/b",
        "failed — timeout",
        "＋9 本 深さで切った",
    ] {
        shown.get_by_label(row);
    }
    shown.get_by_label("規則で落とした URL のホスト 2 個");
    // ページを選ぶ: URL を、そのページの形に書き替え（履歴は増やさない）、出入りのリンクを訊く。
    shown.state_mut().take_effects();
    shown.get_by_label("/a").click();
    shown.run_steps(3);
    let app = shown.state_mut();
    let effects = taken(app);
    assert_eq!(
        effects[0],
        Effect::Url(format!("/links/{LINKS_CRAWL}/2?view=table"))
    );
    let asked: Vec<(Topic, u32, String)> = effects
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Ask(Ask::Read {
                topic,
                turn,
                target,
            }) => Some((topic, turn, target)),
            _ => None,
        })
        .collect();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].0, Topic::LinksPage);
    assert_eq!(asked[0].2, format!("/api/crawls/{LINKS_CRAWL}/links/2"));
    app.tell(read_answer(
        Topic::LinksPage,
        asked[0].1,
        Ok(page_links_json()),
    ));
    shown.run_steps(3);
    shown.get_by_label("入ってくるリンク 2 本");
    // 出るリンクは、どうなったかごと。上限で入らなかった物は、開いて出す。
    for group in ["次の段に入れた 1", "深さで切った 1", "規則で落とした 1"] {
        shown.get_by_label(group);
    }
    shown.get_by_label("/a/too-deep");
    // 入るリンクの出どころを選ぶと、そのページへ移る（同じページを選び直しても、何もしない）。
    let app = shown.state_mut();
    app.pick_link_page("2");
    assert_eq!(taken(app), []);
    app.pick_link_page("3");
    assert_eq!(
        taken(app),
        [Effect::Url(format!("/links/{LINKS_CRAWL}/3?view=table"))]
    );
    // 構成に無いページ・形の違う字は、選ばない。
    app.pick_link_page("99");
    app.pick_link_page("../x");
    assert_eq!(taken(app), []);
    // 前のページ（2）の頼みの答えが、後から届いても、出さない。
    app.tick(3.0);
    let again = link_reads(app);
    assert_eq!(again[0].2, format!("/api/crawls/{LINKS_CRAWL}/links/3"));
    app.tell(read_answer(
        Topic::LinksPage,
        asked[0].1,
        Ok(page_links_json()),
    ));
    shown.run_steps(3);
    assert!(shown.query_by_label("入ってくるリンク 2 本").is_none());
}

#[test]
fn リンクの構成は_url_のページを選んで開き_構成に無いページは_そう言う() {
    let (mut app, page_turn) = links_ready("/4");
    let page_turn = page_turn.expect("ページの頼み");
    app.tell(read_answer(
        Topic::LinksPage,
        page_turn,
        Ok(r#"{"in":[],"out":[]}"#.to_owned()),
    ));
    let shown = harness(app);
    shown.get_by_label("入ってくるリンク: なし");
    shown.get_by_label("出ていくリンク: なし");
    // 起点は、入るリンクが無くても、起点だと言う。
    let (mut app, page_turn) = links_ready("/1");
    app.tell(read_answer(
        Topic::LinksPage,
        page_turn.expect("ページの頼み"),
        Ok(r#"{"in":[],"out":[]}"#.to_owned()),
    ));
    harness(app).get_by_label("入ってくるリンク: なし（起点）");
    // 構成に無いページ。
    let (app, _) = links_ready("/99");
    harness(app).get_by_label("ページ 99 は、このクロールの構成に無い");
    // 形の違う path は、画面にしない。
    for path in ["/links", "/links/a.b", "/links/abc/x1", "/links/abc/1/2"] {
        assert_eq!(App::new(Lang::Ja, path, "").status()["screen"], "lost");
    }
}

#[test]
fn リンクの構成は_走っているクロールの間だけ_間を置いて読み直す() {
    // 一覧の頭のクロールが、走っている。
    let mut app = App::new(Lang::Ja, &format!("/links/{LINKS_CRAWL}/2"), "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(1))));
    app.tell(Answer::Me(Ok(ME_EDITOR.to_owned())));
    app.take_effects();
    app.tick(1.0);
    let asked = link_reads(&mut app);
    assert_eq!(asked.len(), 2);
    app.tell(read_answer(Topic::Links, asked[0].1, Ok(structure_json())));
    app.tell(read_answer(
        Topic::LinksPage,
        asked[1].1,
        Ok(page_links_json()),
    ));
    // 5 秒までは、訊かない。
    app.tick(5.5);
    assert_eq!(link_reads(&mut app), []);
    app.tick(6.5);
    let again = link_reads(&mut app);
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].0, Topic::Links);
    // 読み直したら、選んだページの出入りも、読み直す（前の答えは、出したまま）。読めなかった時は、訳を出し、
    // 前に読めた構成は、残す。
    app.tell(read_answer(Topic::Links, again[0].1, Ok(structure_json())));
    app.tick(7.0);
    let page = link_reads(&mut app);
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].0, Topic::LinksPage);
    app.tick(12.0);
    let third = link_reads(&mut app);
    app.tell(read_answer(
        Topic::Links,
        third[0].1,
        Err(Refusal::Unreachable),
    ));
    assert_eq!(app.status()["links"], "failed");
    let shown = harness(app);
    assert!(
        shown
            .query_by_label_contains("リンクの構成を読めません")
            .is_some()
    );
    shown.get_by_label("/a/deep");
    shown.get_by_label("入ってくるリンク 2 本");

    // 終わったクロールは、開いた時に読むだけ。
    let (mut app, _) = links_ready("");
    app.tick(100.0);
    assert_eq!(link_reads(&mut app), []);
}

#[test]
fn リンクの構成の木は_畳める() {
    let (app, _) = links_ready("");
    let mut shown = harness(app);
    // 畳める行（子か束を持つ）は、起点と /a の 2 つ。
    assert_eq!(shown.query_all_by_label("▾").count(), 2);
    shown.get_by_label("深さ 1 より下を畳む").click();
    shown.run_steps(3);
    assert!(shown.query_by_label("/a/deep").is_none());
    assert!(shown.query_by_label("＋9 本 深さで切った").is_none());
    shown.get_by_label("＋1 枚");
    shown.get_by_label("▸").click();
    shown.run_steps(3);
    shown.get_by_label("/a/deep");
    shown.get_by_label("深さ 1 より下を畳む").click();
    shown.run_steps(3);
    shown.get_by_label("全部開く").click();
    shown.run_steps(3);
    shown.get_by_label("/a/deep");
    assert!(shown.query_by_label("▸").is_none());
}

#[test]
fn リンクの構成は_クロールを替えた後に届いた_前の答えを出さず_無いクロールは_そう言う() {
    let other = "5b0c0003-6a1e-4000-8000-000000000003";
    let mut app = signed_in_at(&format!("/links/{LINKS_CRAWL}"), ME_EDITOR);
    app.tick(1.0);
    let first = link_reads(&mut app);
    app.open(&format!("/links/{other}"), "?view=table");
    app.tick(2.0);
    let second = link_reads(&mut app);
    assert_eq!(second[0].2, format!("/api/crawls/{other}/links"));
    app.tell(read_answer(Topic::Links, first[0].1, Ok(structure_json())));
    assert_eq!(app.status()["links"], "asking");
    // そのクロールが無い。
    app.tell(read_answer(
        Topic::Links,
        second[0].1,
        refused_with(404, r#"{"error":"not found"}"#),
    ));
    assert_eq!(app.status()["links"], "failed");
    harness(app).get_by_label("リンクの構成を読めません: 見つからない（404）");
}

#[test]
fn 作り物のデータでは_作り物のリンクの構成を出す() {
    let head = capture_deck_core::sample::crawls()[0].key.clone();
    let open = |path: &str| {
        let mut app = App::new(Lang::Ja, path, "?view=table");
        app.tell(Answer::Health(Ok(
            r#"{"ok":true,"signIn":"off","signedIn":null}"#.to_owned(),
        )));
        app.tick(1.0);
        assert_eq!(app.take_effects(), []);
        app
    };
    let app = open(&format!("/links/{head}/1"));
    let pages = capture_deck_core::sample::pages().len();
    assert_eq!(app.status()["links"], pages.to_string());
    let shown = harness(app);
    shown.get_by_label("作り物のデータ（作り物の構成を出す）");
    // 選んだページ（起点）の、出入りのリンクも、作り物を読む。
    assert!(shown.query_by_label_contains("入ってくるリンク").is_some());
    shown.get_by_label("規則で落とした 3");
    shown.get_by_label("ほかに nofollow で外した 9 本");
    // ほかの作り物のクロールには、構成の作り物が無い。
    let other = capture_deck_core::sample::crawls()[1].key.clone();
    assert_eq!(open(&format!("/links/{other}")).status()["links"], "failed");
}

#[test]
fn 表のクロールの画面と_空間の選んだページから_リンクの構成へ移れる() {
    // 表: 選んだクロールのまとめの下の link。
    let mut shown = harness(signed_in_at("/crawls", ME_EDITOR));
    shown.state_mut().take_effects();
    shown.get_by_label("リンクの構成を開く").click();
    shown.run_steps(3);
    let effects = taken(shown.state_mut());
    assert!(
        effects.contains(&Effect::Visit(format!("/links/{LINKS_CRAWL}?view=table"))),
        "{effects:?}"
    );
    assert_eq!(shown.state().status()["screen"], "links");
    // リンクの構成から、表のクロールの画面へ戻れる。
    shown.get_by_label("← クロールの画面").click();
    shown.run_steps(3);
    assert_eq!(shown.state().status()["screen"], "crawl");

    // 空間: 選んだページ（本物のクロールのページ）の欄の「リンクの構成で開く」。
    let mut app = App::new(Lang::Ja, "/crawls", "?view=space&motion=off");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(1))));
    let pages = serde_json::json!({
        "pages": [
            { "id": "11", "parent": null, "depth": 0, "url": "https://example.com/", "state": "captured", "reason": null },
            { "id": "12", "parent": "11", "depth": 1, "url": "https://example.com/a", "state": "captured", "reason": null },
        ],
        "cross": [], "summary": null,
    });
    // 見ているクロールのページを訊かせてから、答える。
    app.tick(1.0);
    app.tell(Answer::Links {
        crawl: crawl_key(0),
        result: Ok(pages.to_string()),
    });
    assert_eq!(app.status()["pages"], "2");
    app.pick_page(1);
    let mut shown = harness(app);
    shown.state_mut().take_effects();
    shown.get_by_label("リンクの構成で開く").click();
    shown.run_steps(3);
    let effects = taken(shown.state_mut());
    assert!(
        effects.contains(&Effect::Visit(format!(
            "/links/{LINKS_CRAWL}/12?view=table&motion=off"
        ))),
        "{effects:?}"
    );
    // 作り物のデータのページ（鍵が、ページの id でない）には、出さない。
    let mut app = App::new(Lang::Ja, "/crawls", "?view=space&motion=off");
    app.pick_page(1);
    assert!(harness(app).query_by_label("リンクの構成で開く").is_none());
}

#[test]
fn リンクの構成は_クロールが走り終えたら_終わりの形を_もう_1_度だけ読む() {
    let mut app = App::new(Lang::Ja, &format!("/links/{LINKS_CRAWL}"), "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(1))));
    app.tell(Answer::Me(Ok(ME_EDITOR.to_owned())));
    app.take_effects();
    app.tick(1.0);
    let first = link_reads(&mut app);
    app.tell(read_answer(Topic::Links, first[0].1, Ok(structure_json())));
    // 構成を読んだ後、次の読み直し（5 秒の後）の前に、クロールが終わった（一覧が、そう言う）。
    app.tick(3.0);
    assert_eq!(link_reads(&mut app), []);
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
    app.tick(4.0);
    let last = link_reads(&mut app);
    assert_eq!(last.len(), 1);
    assert_eq!(last[0].0, Topic::Links);
    app.tell(read_answer(Topic::Links, last[0].1, Ok(structure_json())));
    // その後は、読み直さない。
    app.tick(60.0);
    assert_eq!(link_reads(&mut app), []);

    // 答えを待つ間に終わった時も、待っていた答えは、途中の物かもしれないので、読み直す（前の番号の答えは、受けない）。
    let mut app = App::new(Lang::Ja, &format!("/links/{LINKS_CRAWL}"), "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(1))));
    app.tell(Answer::Me(Ok(ME_EDITOR.to_owned())));
    app.take_effects();
    app.tick(1.0);
    let first = link_reads(&mut app);
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
    app.tick(2.0);
    let again = link_reads(&mut app);
    assert_eq!(again.len(), 1);
    app.tell(read_answer(Topic::Links, first[0].1, Ok(structure_json())));
    assert_eq!(app.status()["links"], "asking");
    app.tell(read_answer(Topic::Links, again[0].1, Ok(structure_json())));
    assert_eq!(app.status()["links"], "4");
}

#[test]
fn 規則の表は_型から埋め_行を足し_動かし_消せる() {
    let mut app = ready_to_start();
    app.fill(form_of("https://example.com/", true));
    let mut shown = harness(app);
    let rows = |shown: &Harness<'static, App>| -> Vec<String> {
        shown
            .state()
            .form()
            .rows
            .iter()
            .map(|row| format!("{}:{}", row.action, row.pattern))
            .collect()
    };
    // 初めは、既定の型の 1 行。型のボタンは、表を、その型の行で埋める。
    assert_eq!(rows(&shown), ["follow:same-host"]);
    shown
        .get_by_label("同じサイトを辿り、外へは 1 歩だけ撮る")
        .click();
    shown.run_steps(3);
    assert_eq!(rows(&shown), ["follow:same-site", "capture:any"]);
    // 落とす行は、いちばん上に入る。ふつうの行は、いちばん下に入る。
    shown
        .get_by_label("＋ 落とす行を足す（いちばん上に入る）")
        .click();
    shown.run_steps(3);
    shown.get_by_label("＋ 行を足す").click();
    shown.run_steps(3);
    assert_eq!(
        rows(&shown),
        ["skip:", "follow:same-site", "capture:any", "capture:"]
    );
    // 端の行の、端へ向かうボタンは、押せない（上へ 3 つ・下へ 3 つが押せる）。
    assert_eq!(shown.query_all_by_label("↑").count(), 4);
    // 1 行目を下へ・4 行目を消す。
    shown.query_all_by_label("↓").next().expect("下へ").click();
    shown.run_steps(3);
    shown.query_all_by_label("✕").last().expect("消す").click();
    shown.run_steps(3);
    assert_eq!(rows(&shown), ["follow:same-site", "skip:", "capture:any"]);
    // みな消すと、そう言う。本文は、空の並びを送る（断るのは、capture-ledger）。
    for _ in 0..3 {
        shown.query_all_by_label("✕").next().expect("消す").click();
        shown.run_steps(3);
    }
    shown.get_by_label("規則がありません。型から埋めるか、行を足してください。");
    shown.state_mut().take_effects();
    shown.state_mut().press_start();
    assert_eq!(
        starts(shown.state_mut())[0].0,
        r#"{"rules":[],"seeds":["https://example.com/"]}"#
    );
}

#[test]
fn 規則の行ごとに_確かめの答えを出し_user_agent_は_書いた時だけ送る() {
    let mut app = ready_to_start();
    app.tick(10.0);
    let mut form = form_of("https://example.com/", true);
    form.rows = vec![
        capture_deck_core::command::Rule::new("follow", "same-site"),
        capture_deck_core::command::Rule::new("skip", " example.com "),
        capture_deck_core::command::Rule::new("capture", "Bad Host"),
    ];
    form.user_agent = " {chrome}\n BrowserHive ".to_owned();
    app.fill(form);
    app.tick(10.0 + CHECK_DELAY);
    // 確かめの問いは、表の行の順（当てる物は、前後の空白を落とす）。
    let target = "/api/crawl-rules/check?seed=https%3A%2F%2Fexample.com%2F&rule=follow%3Asame-site&rule=skip%3Aexample.com&rule=capture%3ABad+Host";
    assert!(taken(&mut app).contains(&Effect::Ask(Ask::Check(target.to_owned()))));
    app.tell(Answer::Check {
        target: target.to_owned(),
        result: Ok(serde_json::json!({
            "ok": false,
            "seeds": [{ "url": "https://example.com/", "valid": true, "site": "example.com", "followed": true }],
            "rules": [
                { "rule": 1, "action": "follow", "kind": "scope", "pattern": "same-site" },
                { "rule": 2, "action": "skip", "kind": "domain", "pattern": "example.com", "coveredBy": 1 },
                { "rule": 3, "action": "capture", "kind": "invalid", "pattern": "Bad Host" },
            ],
        })
        .to_string()),
    });
    let mut shown = harness(app);
    shown.get_by_label("範囲");
    shown.get_by_label("1 行目に覆われて当たりません。上へ移してください");
    shown.get_by_label("読めません（小文字のホスト名・http(s) の URL・範囲の名前のどれか）");
    // 行を足した直後（答えが、前の表の物）は、印を出さない。
    shown.get_by_label("＋ 行を足す").click();
    shown.run_steps(3);
    assert!(shown.query_by_label("範囲").is_none());
    // User-Agent は、改行を空白にして、前後を落として送る。
    shown.state_mut().take_effects();
    shown.state_mut().press_start();
    let sent = starts(shown.state_mut());
    let body: serde_json::Value = serde_json::from_str(&sent[0].0).unwrap();
    assert_eq!(body["userAgent"], "{chrome} BrowserHive");
    assert_eq!(body["rules"].as_array().map(Vec::len), Some(4));

    // 「Headless を外す型を入れる」は、欄に、型の字を入れる。空の欄は、送らない。
    let mut app = ready_to_start();
    app.fill(form_of("https://example.com/", false));
    let mut shown = harness(app);
    shown.state_mut().take_effects();
    shown.state_mut().press_start();
    let body: serde_json::Value = serde_json::from_str(&starts(shown.state_mut())[0].0).unwrap();
    assert_eq!(body.get("userAgent"), None);
    shown.get_by_label("Headless を外す型を入れる").click();
    shown.run_steps(3);
    assert_eq!(shown.state().form().user_agent, "{chrome} BrowserHive");
}

#[test]
fn コマンドの行で_規則と_user_agent_を書ける() {
    let mut app = ready();
    app.run(
        r#"crawl https://example.com/ --skip ads.example.com --follow same-site --user-agent "{chrome} BrowserHive""#,
    );
    assert_eq!(
        starts(&mut app)[0].0,
        r#"{"rules":[{"skip":"ads.example.com"},{"follow":"same-site"}],"seeds":["https://example.com/"],"userAgent":"{chrome} BrowserHive"}"#
    );
    // 読めない行は、送らずに、訳を言う。
    let mut app = ready();
    app.run("crawl https://example.com/ --follow");
    assert_eq!(starts(&mut app), []);
    harness(app).get_by_label("--follow の後ろに、字が無い");
}

#[test]
fn 規則の表の_当てる物の欄は_字が読める幅を持つ() {
    // 表（Grid）の中の欄は、幅の下限を決めないと、数字ぶんの幅のまま、広がらなかった（v0.6.0）。
    let mut app = ready_to_start();
    app.fill(form_of("https://example.com/", true));
    let shown = harness(app);
    let widths: Vec<f32> = shown
        .query_all_by_role(egui::accesskit::Role::TextInput)
        .filter(|node| node.value().as_deref() == Some("same-host"))
        .map(|node| node.rect().width())
        .collect();
    assert_eq!(widths.len(), 1, "{widths:?}");
    assert!(widths[0] >= 290.0, "{widths:?}");
}

/// 変化の一覧の答え（新しい順に 2 回: 要約つき・要約が失敗）。
fn change_runs_json() -> String {
    serde_json::json!({ "runs": [
        { "crawlId": LINKS_CRAWL, "scheduleId": "5b0c0003-6a1e", "scheduleName": "毎朝", "startedAt": "2026-12-30T19:05:00.000Z",
          "scheduledFor": "2026-12-30T19:00:00.000Z", "state": "summarized", "pagesCompared": 9, "pagesChanged": 3,
          "significance": "content", "headline": "回の 1 行", "error": null, "restricted": false },
        { "crawlId": "5b0c0003-6a1e-4000-8000-000000000009", "scheduleId": "5b0c0003-6a1e", "scheduleName": null,
          "startedAt": "2026-12-29T19:00:20.000Z", "scheduledFor": "2026-12-29T19:00:00.000Z", "state": "failed",
          "pagesCompared": 9, "pagesChanged": 1, "significance": null, "headline": null, "error": "claude failed", "restricted": true },
    ] })
    .to_string()
}

/// 回 1 本の変化の答え: 違ったページ 3 つ（中身の変化・要約の無い差分・前の回に無い）と、同じページ 1 つ。
fn change_detail_json() -> String {
    let archive = |id: &str, version: &str| serde_json::json!({ "archiveId": id, "browserhiveVersion": version });
    serde_json::json!({
        "crawlId": LINKS_CRAWL, "scheduleId": "5b0c0003-6a1e", "scheduleName": "毎朝",
        "startedAt": "2026-12-30T19:05:00.000Z", "scheduledFor": "2026-12-30T19:00:00.000Z",
        "prev": { "crawlId": "c-0", "startedAt": "2026-12-29T19:00:10.000Z", "scheduledFor": null },
        "state": "summarized", "pagesCompared": 9, "pagesChanged": 3,
        "significance": "content", "headline": "回の 1 行", "error": null, "restricted": true,
        "summary": { "model": "claude-x", "promptVersion": 3, "usd": 0.0123 },
        "pages": [
            { "url": "https://example.com/plain", "state": "diffed", "added": 1, "removed": 0,
              "hunks": [[" keep", "+only diff"]], "significance": null, "headline": null, "quotes": [],
              "before": archive("a0000000-0000-4000-8000-000000000001", "35.1.2"),
              "after": archive("a0000000-0000-4000-8000-000000000002", "35.1.2") },
            { "url": "https://example.com/top", "state": "diffed", "added": 2, "removed": 1,
              "hunks": [[" same", "-old headline", "+new headline"], ["+tail line"]],
              "significance": "content", "headline": "見出しが替わった",
              "quotes": [{ "text": "new headline", "verified": true }, { "text": "not there", "verified": false }],
              "before": archive("a0000000-0000-4000-8000-000000000003", "35.1.1"),
              "after": archive("a0000000-0000-4000-8000-000000000004", "35.1.2") },
            { "url": "https://example.com/new", "state": "prev_missing", "added": 0, "removed": 0, "hunks": [],
              "significance": null, "headline": null, "quotes": [], "before": null,
              "after": archive("a0000000-0000-4000-8000-000000000005", "35.1.2") },
        ],
        "unchanged": [
            { "url": "https://example.com/about", "before": archive("a0000000-0000-4000-8000-000000000006", "35.1.2"),
              "after": archive("a0000000-0000-4000-8000-000000000007", "35.1.2") },
        ],
    })
    .to_string()
}

/// 変化の画面の、読みの頼み（何の読みか・番号・行き先）。
fn change_reads(app: &mut App) -> Vec<(Topic, u32, String)> {
    reads(app)
        .into_iter()
        .filter(|(topic, _, _)| matches!(topic, Topic::Changes | Topic::Change))
        .collect()
}

/// 回 1 本の変化を、`tail`（空か、`/<今回の WACZ の id>`）で開き、読み終えた形。
fn change_ready(tail: &str) -> App {
    let mut app = signed_in_at(&format!("/changes/{LINKS_CRAWL}{tail}"), ME_EDITOR);
    app.tick(1.0);
    let asked = change_reads(&mut app);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].0, Topic::Change);
    assert_eq!(asked[0].2, format!("/api/crawls/{LINKS_CRAWL}/changes"));
    app.tell(read_answer(
        Topic::Change,
        asked[0].1,
        Ok(change_detail_json()),
    ));
    app
}

#[test]
fn 変化の一覧は_回ごとに_時刻と変化と_claude_の_1_行を出し_回を開ける() {
    let mut app = signed_in_at("/changes", ME_EDITOR);
    assert_eq!(app.status()["screen"], "changes");
    app.tick(1.0);
    let asked = change_reads(&mut app);
    assert_eq!(asked.len(), 1);
    assert_eq!(
        (asked[0].0, asked[0].2.as_str()),
        (Topic::Changes, "/api/changes")
    );
    app.tell(read_answer(
        Topic::Changes,
        asked[0].1,
        Ok(change_runs_json()),
    ));
    assert_eq!(app.status()["changes"], "2");
    let mut shown = harness(app);
    // Claude の字の列は、証拠ではない、と言う。
    shown.get_by_label("Claude の 1 行（証拠ではない）");
    shown.get_by_label("毎朝");
    // 名の無い予定は、id の頭 8 字。1 分以上遅れた回は、本来の時刻と遅れを添える（試験の暦は UTC）。
    shown.get_by_label("5b0c0003");
    shown.get_by_label("12-30 19:05Z（本来 12-30 19:00Z・5 分遅れ）");
    shown.get_by_label("12-29 19:00Z");
    shown.get_by_label("中身の変化（3 / 9 ページ）");
    shown.get_by_label("回の 1 行");
    shown.get_by_label("（閲覧権限のない WACZ を含む回）");
    // 時刻から、その回の変化へ移る。
    shown.state_mut().take_effects();
    shown
        .get_by_label("12-30 19:05Z（本来 12-30 19:00Z・5 分遅れ）")
        .click();
    shown.run_steps(3);
    let effects = taken(shown.state_mut());
    assert!(
        effects.contains(&Effect::Visit(format!("/changes/{LINKS_CRAWL}?view=table"))),
        "{effects:?}"
    );
    assert_eq!(shown.state().status()["screen"], "change");

    // 比べた回が無い。
    let mut app = signed_in_at("/changes", ME_EDITOR);
    app.tick(1.0);
    let asked = change_reads(&mut app);
    app.tell(read_answer(
        Topic::Changes,
        asked[0].1,
        Ok(r#"{"runs":[]}"#.to_owned()),
    ));
    assert!(
        harness(app)
            .query_by_label_contains("まだ比べた回がありません")
            .is_some()
    );
}

#[test]
fn 回の変化は_目次と_1_ページの差分を出し_引用の行を示す() {
    let app = change_ready("");
    assert_eq!(app.status()["change"], "3");
    let mut shown = harness(app);
    // 頭: 予定・今回と前の回・回の変化・Claude の 1 行と要約の出どころ（証拠ではない、と言う）。
    shown.get_by_label("今回 12-30 19:05Z（本来 12-30 19:00Z・5 分遅れ） ・ 前の回 12-29 19:00Z");
    shown.get_by_label("Claude の 1 行（証拠ではない）: 回の 1 行");
    shown.get_by_label("Claude の要約（証拠ではない）・claude-x・3・$0.0123");
    shown.get_by_label("閲覧権限のない WACZ を含むページは出していません。");
    shown.get_by_label("目次（比べた 9 ページ）");
    // 名指しが無ければ、目次の先頭（中身の変化）を出す。
    shown.get_by_label("1 / 3");
    shown.get_by_label("足した行 2 ・ 消した行 1 ・ BrowserHive 35.1.1 → 35.1.2");
    shown.get_by_label("Claude の 1 行（証拠ではない）: 見出しが替わった");
    for line in ["  same", "- old headline", "+ new headline", "+ tail line"] {
        shown.get_by_label(line);
    }
    // 差分に在る引用だけ、押せる。押すと、その行を示す。
    shown.get_by_label("「not there」（差分に無い）");
    shown.get_by_label("「new headline」").click();
    shown.run_steps(3);
    shown.get_by_label("+ new headline");
    // 次のページへ（URL に、今回の WACZ の id を書く。回は、読み直さない）。
    shown.state_mut().take_effects();
    shown.get_by_label("次のページ →").click();
    shown.run_steps(3);
    let effects = taken(shown.state_mut());
    assert_eq!(
        effects,
        [Effect::Visit(format!(
            "/changes/{LINKS_CRAWL}/a0000000-0000-4000-8000-000000000002?view=table"
        ))]
    );
    shown.get_by_label("2 / 3");
    shown.get_by_label("+ only diff");
    shown.get_by_label("足した行 1 ・ 消した行 0");
    // 前の取り込みから、アーカイブの画面へ移れる。
    shown.get_by_label("前の取り込み").click();
    shown.run_steps(3);
    assert_eq!(shown.state().status()["screen"], "archive");
}

#[test]
fn 回の変化は_url_のページを開き_無いページ_同じページ_前の回に無いページを_そう言う() {
    // 前の回に無いページ。
    let shown = harness(change_ready("/a0000000-0000-4000-8000-000000000005"));
    shown.get_by_label("3 / 3");
    shown.get_by_label("前の回の WACZ が保管庫に無く、差分を作れませんでした。");
    // 同じだったページは、番号が無い。
    let shown = harness(change_ready("/a0000000-0000-4000-8000-000000000007"));
    assert!(
        shown
            .query_by_label_contains("前の回と同じ文字でした")
            .is_some()
    );
    assert!(shown.query_by_label("1 / 3").is_none());
    // 名指したページが、この回に無い: 先頭を出して、そう言う。
    let shown = harness(change_ready("/a0000000-0000-4000-8000-0000000000ff"));
    shown.get_by_label("名指したページはこの回にありません。先頭のページを出しています。");
    shown.get_by_label("1 / 3");
}

#[test]
fn 変化を読めない時は_訳を言い_定期実行の回から_その回の変化へ移れる() {
    // 変化の道が無い capture-ledger。
    let mut app = signed_in_at("/changes", ME_EDITOR);
    app.tick(1.0);
    let asked = change_reads(&mut app);
    app.tell(read_answer(
        Topic::Changes,
        asked[0].1,
        refused_with(
            404,
            r#"{"message":"Route GET:/api/changes not found","error":"Not Found"}"#,
        ),
    ));
    assert_eq!(app.status()["changes"], "failed");
    harness(app).get_by_label(
        "変化を読めません: この capture-ledger は前回からの変化を返しません（v0.93.0 より前）",
    );
    // その回が無い・見られない。
    let mut app = signed_in_at(&format!("/changes/{LINKS_CRAWL}"), ME_EDITOR);
    app.tick(1.0);
    let asked = change_reads(&mut app);
    app.tell(read_answer(
        Topic::Change,
        asked[0].1,
        refused_with(404, r#"{"error":"not found"}"#),
    ));
    harness(app).get_by_label("変化を読めません: 404 — not found");
    // 回を替えた後に届いた、前の回の答えは、出さない。
    let other = "5b0c0003-6a1e-4000-8000-000000000009";
    let mut app = signed_in_at(&format!("/changes/{LINKS_CRAWL}"), ME_EDITOR);
    app.tick(1.0);
    let first = change_reads(&mut app);
    app.open(&format!("/changes/{other}"), "?view=table");
    app.tick(2.0);
    let second = change_reads(&mut app);
    assert_eq!(second[0].2, format!("/api/crawls/{other}/changes"));
    app.tell(read_answer(
        Topic::Change,
        first[0].1,
        Ok(change_detail_json()),
    ));
    assert_eq!(app.status()["change"], "asking");

    // 作り物のデータ: 一覧と、頭の回を読める。
    let open = |path: &str| {
        let mut app = App::new(Lang::Ja, path, "?view=table");
        app.tell(Answer::Health(Ok(
            r#"{"ok":true,"signIn":"off","signedIn":null}"#.to_owned(),
        )));
        app.tick(1.0);
        app
    };
    assert_eq!(open("/changes").status()["changes"], "3");
    let sample = open("/changes/00000000-0000-4000-8000-000000000103");
    assert_eq!(sample.status()["change"], "3");
    harness(sample).get_by_label("作り物のデータ（作り物の変化を出す）");
}

#[test]
fn 変化の一覧から_同じ回を開き直すと_読み直す() {
    // 回を読めなかった。
    let mut app = signed_in_at(&format!("/changes/{LINKS_CRAWL}"), ME_EDITOR);
    app.tick(1.0);
    let first = change_reads(&mut app);
    app.tell(read_answer(
        Topic::Change,
        first[0].1,
        Err(Refusal::Unreachable),
    ));
    assert_eq!(app.status()["change"], "failed");
    // 一覧へ戻って、同じ回を開き直す: 訳を残さず、もう 1 度訊く。
    app.open("/changes", "?view=table");
    app.tick(2.0);
    let listed = change_reads(&mut app);
    assert_eq!(listed[0].0, Topic::Changes);
    app.open(&format!("/changes/{LINKS_CRAWL}"), "?view=table");
    assert_eq!(app.status()["change"], "asking");
    app.tick(3.0);
    let again = change_reads(&mut app);
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].2, format!("/api/crawls/{LINKS_CRAWL}/changes"));
    app.tell(read_answer(
        Topic::Change,
        again[0].1,
        Ok(change_detail_json()),
    ));
    assert_eq!(app.status()["change"], "3");
    // 同じ回の中で、ページを替えるだけなら、読み直さない。
    app.open(
        &format!("/changes/{LINKS_CRAWL}/a0000000-0000-4000-8000-000000000002"),
        "?view=table",
    );
    app.tick(4.0);
    assert_eq!(change_reads(&mut app), []);
    // 引用の見出しも、証拠ではない、と言う。
    harness(change_ready("")).get_by_label("Claude の引用（証拠ではない。押すと差分の行へ）:");
}

/// 履歴の画面の path（URL は `https://example.com/`）。
const HISTORY_PATH: &str = "/history/https%3A%2F%2Fexample.com%2F";

/// 履歴の行（id・文字の digest・撮り方の digest・比べられない訳・12 月の日）。
fn history_row(
    id: &str,
    text: Option<&str>,
    recipe: Option<&str>,
    reason: Option<&str>,
    day: u32,
) -> serde_json::Value {
    serde_json::json!({
        "id": id, "capturedAt": format!("2026-12-{day:02}T19:00:00.000Z"), "objectKey": "k", "crawlId": null,
        "origin": if day.is_multiple_of(2) {
            serde_json::json!({ "kind": "schedule", "scheduleId": "s", "scheduleName": "毎朝" })
        } else {
            serde_json::json!({ "kind": "manual", "scheduleId": null, "scheduleName": null })
        },
        "recipeSha256": recipe, "browserhiveVersion": "35.1.2",
        "text": text.map(|sha| serde_json::json!({ "stage": null, "sha256": sha, "chars": 10 })),
        "notComparable": reason,
    })
}

/// 履歴の一覧の答え: 新しい順に a（x）・b（比べられない）・c（x）・d（y）。`next` は、続きの字。
fn history_json(url: &str, next: Option<&str>) -> String {
    serde_json::json!({ "url": url, "next": next, "archives": [
        history_row("a", Some("x"), Some("r2"), None, 30),
        history_row("b", Some("x"), None, Some("withheld"), 29),
        history_row("c", Some("x"), Some("r2"), None, 28),
        history_row("d", Some("y"), Some("r1"), None, 27),
    ] })
    .to_string()
}

/// 2 本の差分の答え（差分あり。要約は、`summary` が真の時だけ）。
fn compared_json(summary: bool) -> String {
    serde_json::json!({
        "url": "https://example.com/", "state": "diffed", "reason": null, "sameBy": null,
        "added": 1, "removed": 1, "hunks": [[" same", "-old text", "+new text"]],
        "recipeDiffers": true, "stageDiffers": false,
        "before": { "archiveId": "d", "browserhiveVersion": "35.1.2" },
        "after": { "archiveId": "c", "browserhiveVersion": "35.1.2" },
        "summary": summary.then(|| serde_json::json!({ "model": "claude-x", "promptVersion": 3, "usd": 0.02 })),
        "significance": summary.then_some("minor"),
        "headline": summary.then_some("文が 1 つ替わった"),
        "quotes": [],
    })
    .to_string()
}

/// 履歴の画面の、読みの頼み（何の読みか・番号・行き先）。
fn history_reads(app: &mut App) -> Vec<(Topic, u32, String)> {
    reads(app)
        .into_iter()
        .filter(|(topic, _, _)| matches!(topic, Topic::History | Topic::HistoryPair))
        .collect()
}

/// 履歴を、`tail`（空か、`/<今>`・`/<前>/<今>`）で開き、一覧（続き無し）を読み終え、2 本の差分の頼みを取り出した形。
fn history_ready(tail: &str) -> (App, Vec<(Topic, u32, String)>) {
    let mut app = signed_in_at(&format!("{HISTORY_PATH}{tail}"), ME_EDITOR);
    app.tick(1.0);
    let asked = history_reads(&mut app);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].0, Topic::History);
    assert_eq!(asked[0].2, "/api/history?url=https%3A%2F%2Fexample.com%2F");
    app.tell(read_answer(
        Topic::History,
        asked[0].1,
        Ok(history_json("https://example.com/", None)),
    ));
    app.tick(2.0);
    let pair = history_reads(&mut app);
    (app, pair)
}

#[test]
fn url_の履歴は_取り込みを並べ_比べられる_2_本の差分を出す() {
    let (mut app, pair) = history_ready("");
    assert_eq!(app.status()["screen"], "history");
    assert_eq!(app.status()["history"], "4");
    // 名指しが無ければ、新しい方から、比べられる 2 本（a と c。比べられない b は、飛ばす）。
    assert_eq!(pair.len(), 1);
    assert_eq!(pair[0].0, Topic::HistoryPair);
    assert_eq!(pair[0].2, "/api/archives/a/changes?since=c");
    app.tell(read_answer(
        Topic::HistoryPair,
        pair[0].1,
        Ok(compared_json(false)),
    ));
    assert_eq!(app.status()["compared"], "diffed");
    let mut shown = harness(app);
    shown.get_by_label("取り込み 4 本");
    // 行の印: 1 つ前の比べられる行と比べる。撮り方が替わった行に、印。
    for said in [
        "比べられない（方針で文字を伏せた）",
        "変わった",
        "最初",
        "ここで替わった",
        "手で始めたクロール",
    ] {
        assert!(shown.query_all_by_label(said).count() >= 1, "{said}");
    }
    assert_eq!(shown.query_all_by_label("予定「毎朝」").count(), 2);
    shown.get_by_label("前 12-28 19:00Z → 今 12-30 19:00Z");
    shown.get_by_label("撮り方が違います");
    shown.get_by_label("+ new text");
    // 要約は、押した時だけ頼む。「今」の id は行き先に、「前」の id は本文に入る。待つ間は、もう 1 度送らない。
    shown.state_mut().take_effects();
    shown.get_by_label("Claude に要約させる").click();
    shown.run_steps(3);
    let sent = writes(shown.state_mut());
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, Topic::HistorySummary);
    assert_eq!(sent[0].2, "/api/archives/a/changes/summary");
    assert_eq!(sent[0].3, r#"{"since":"c"}"#);
    shown.get_by_label("要約させています…");
    shown.state_mut().summarize();
    assert_eq!(writes(shown.state_mut()), []);
    // 要約が付いた: 重さと、出どころ（証拠ではない、と言う）。
    shown.state_mut().tell(wrote(
        Topic::HistorySummary,
        sent[0].1,
        Ok(compared_json(true)),
    ));
    shown.run_steps(3);
    shown.get_by_label("小さい変化");
    shown.get_by_label("Claude の要約（証拠ではない）・claude-x・3・$0.0200");
    shown.get_by_label("Claude の 1 行（証拠ではない）: 文が 1 つ替わった");
    assert!(shown.query_by_label("Claude に要約させる").is_none());
}

#[test]
fn url_の履歴は_名指した_2_本を選び_選び直すと_url_が進む() {
    // 「今」だけを名指す: それより古い、最初の比べられる行が「前」。
    let (mut app, pair) = history_ready("/c");
    assert_eq!(pair[0].2, "/api/archives/c/changes?since=d");
    // 「今」を a に選び直す: 「前」（d）は、a より古いので、残る。URL が、その 2 本を名指す形に進む。
    app.pick_history("a", true);
    assert_eq!(
        taken(&mut app),
        [Effect::Visit(format!("{HISTORY_PATH}/d/a?view=table"))]
    );
    app.tick(3.0);
    let next = history_reads(&mut app);
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].2, "/api/archives/a/changes?since=d");
    // 前の 2 本の答えが、後から届いても、出さない。
    app.tell(read_answer(
        Topic::HistoryPair,
        pair[0].1,
        Ok(compared_json(false)),
    ));
    assert_eq!(app.status()["compared"], "asking");
    // 「前」に選べるのは、「今」より古い、比べられる行だけ（b は、比べられない。a は、「今」自身）。
    app.pick_history("b", false);
    app.pick_history("a", false);
    assert_eq!(taken(&mut app), []);
    app.pick_history("c", false);
    assert_eq!(
        taken(&mut app),
        [Effect::Visit(format!("{HISTORY_PATH}/c/a?view=table"))]
    );

    // 2 本を替えた後に届いた、前の 2 本の要約の答えは、受けない。
    let (mut app, pair) = history_ready("/d/a");
    assert_eq!(pair[0].2, "/api/archives/a/changes?since=d");
    app.tell(read_answer(
        Topic::HistoryPair,
        pair[0].1,
        Ok(compared_json(false)),
    ));
    app.summarize();
    let sent = writes(&mut app);
    assert_eq!(sent[0].3, r#"{"since":"d"}"#);
    app.pick_history("c", false);
    app.tick(3.0);
    let other = history_reads(&mut app);
    app.tell(read_answer(
        Topic::HistoryPair,
        other[0].1,
        Ok(compared_json(false)),
    ));
    app.tell(wrote(
        Topic::HistorySummary,
        sent[0].1,
        Ok(compared_json(true)),
    ));
    let shown = harness(app);
    assert!(shown.query_by_label_contains("Claude の要約").is_none());
    shown.get_by_label("Claude に要約させる");

    // 名指した取り込みが、この URL の履歴に無い・比べられない。
    let (app, pair) = history_ready("/zz");
    assert_eq!(pair, []);
    assert!(
        harness(app)
            .query_by_label_contains("名指した取り込みは、この URL の履歴にありません")
            .is_some()
    );
    let (app, _) = history_ready("/b");
    harness(app).get_by_label("名指した取り込みは比べられません（訳は行に出ています）。");
}

#[test]
fn url_の履歴は_比べる_2_本が見つかるまで_続きを読み足し_url_を正規の形に直す() {
    let mut app = signed_in_at("/history/HTTPS%3A%2F%2FExample.com/zz", ME_EDITOR);
    app.tick(1.0);
    let first = history_reads(&mut app);
    assert_eq!(first[0].2, "/api/history?url=HTTPS%3A%2F%2FExample.com");
    // 最初の答え: URL を、capture-ledger が正規の形に直した物に書き替える（履歴は増やさない）。名指した zz が、
    // まだ無く、続きが在るので、読み足す。
    app.tell(read_answer(
        Topic::History,
        first[0].1,
        Ok(history_json(
            "https://example.com/",
            Some("2026-12-27T19:00:00.000Z"),
        )),
    ));
    assert_eq!(
        taken(&mut app),
        [Effect::Url(format!("{HISTORY_PATH}/zz?view=table"))]
    );
    app.tick(2.0);
    let second = history_reads(&mut app);
    assert_eq!(second.len(), 1);
    assert_eq!(
        second[0].2,
        "/api/history?url=https%3A%2F%2Fexample.com%2F&before=2026-12-27T19%3A00%3A00.000Z"
    );
    // 続きに、名指した行が在った: 足して、読み足しを止め、差分を訊く。
    let more = serde_json::json!({ "url": "https://example.com/", "next": "2026-12-20T00:00:00.000Z", "archives": [
        history_row("zz", Some("z"), Some("r1"), None, 26),
        history_row("e", Some("y"), Some("r1"), None, 25),
    ] });
    app.tell(read_answer(
        Topic::History,
        second[0].1,
        Ok(more.to_string()),
    ));
    assert_eq!(app.status()["history"], "6");
    app.tick(3.0);
    let pair = history_reads(&mut app);
    assert_eq!(pair.len(), 1);
    assert_eq!(pair[0].2, "/api/archives/zz/changes?since=e");
    // 続きは、まだ在る: 「続きを読む」で、読む。
    let mut shown = harness(app);
    shown.get_by_label("取り込み 6 本を読みました（続きがあります）");
    shown.state_mut().take_effects();
    shown.get_by_label("続きを読む").click();
    shown.run_steps(3);
    let third = history_reads(shown.state_mut());
    assert_eq!(
        third[0].2,
        "/api/history?url=https%3A%2F%2Fexample.com%2F&before=2026-12-20T00%3A00%3A00.000Z"
    );
}

#[test]
fn url_の履歴は_同じ_url_で名指しだけが替わっても_読み足し_読めなかった時は_開き直すと読み直す() {
    let mut app = signed_in_at(HISTORY_PATH, ME_EDITOR);
    app.tick(1.0);
    let first = history_reads(&mut app);
    let next = "2026-12-27T19:00:00.000Z";
    app.tell(read_answer(
        Topic::History,
        first[0].1,
        Ok(history_json("https://example.com/", Some(next))),
    ));
    // 名指しが無ければ、比べられる 2 本が、読んだ中に在るので、読み足さない。
    app.tick(2.0);
    let asked = history_reads(&mut app);
    assert_eq!(
        asked.iter().map(|(topic, _, _)| *topic).collect::<Vec<_>>(),
        [Topic::HistoryPair]
    );
    // 同じ URL のまま、読んだ中に無い行（zz）を名指した path が開いた（「戻る」・手で書いた path）: 続きを読み足す。
    app.open(&format!("{HISTORY_PATH}/zz"), "?view=table");
    app.tick(3.0);
    let more: Vec<_> = history_reads(&mut app)
        .into_iter()
        .filter(|(topic, _, _)| *topic == Topic::History)
        .collect();
    assert_eq!(more.len(), 1);
    assert_eq!(
        more[0].2,
        "/api/history?url=https%3A%2F%2Fexample.com%2F&before=2026-12-27T19%3A00%3A00.000Z"
    );
    // 答えを待つ間に、もう 1 度開いても、重ねて訊かない。
    app.open(&format!("{HISTORY_PATH}/zz"), "?view=table");
    app.tick(4.0);
    assert!(
        history_reads(&mut app)
            .iter()
            .all(|(topic, _, _)| *topic != Topic::History)
    );
    // capture-ledger が、同じ続きの字を返し続けても、読み足しは止まる（名指した行は、まだ無い）。
    let same = serde_json::json!({ "url": "https://example.com/", "next": next, "archives": [
        history_row("e", Some("y"), Some("r1"), None, 25),
    ] });
    app.tell(read_answer(Topic::History, more[0].1, Ok(same.to_string())));
    assert_eq!(app.status()["history"], "5");
    app.tick(5.0);
    assert!(
        history_reads(&mut app)
            .iter()
            .all(|(topic, _, _)| *topic != Topic::History)
    );
    // 最初の読みが失敗した後は、訊き直さない。同じ URL を開き直すと、同じ読みを、もう 1 度頼む。
    let mut app = signed_in_at(HISTORY_PATH, ME_EDITOR);
    app.tick(1.0);
    let first = history_reads(&mut app);
    app.tell(read_answer(
        Topic::History,
        first[0].1,
        Err(Refusal::Unreachable),
    ));
    assert_eq!(app.status()["history"], "failed");
    app.tick(2.0);
    assert_eq!(history_reads(&mut app), []);
    app.open(HISTORY_PATH, "?view=table");
    app.tick(3.0);
    let again = history_reads(&mut app);
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].2, first[0].2);
}

#[test]
fn url_の履歴は_長い_url_の端で_訊ける長さだけ訊き_戻り先は_変化の一覧に替える() {
    let open = |url: &str| {
        let coded = capture_deck_core::history::encode_component(url);
        let mut app = signed_in_at(&format!("/history/{coded}"), ME_EDITOR);
        app.tick(1.0);
        app
    };
    // capture-ledger に訊く行き先は、8 KiB まで（日本語の 1 字は、符号にすると 9 字）。ちょうどなら、訊く。
    let fits = format!("https://example.com/{}{}", "あ".repeat(900), "a".repeat(47));
    let mut app = open(&fits);
    let asked = history_reads(&mut app);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].2.len(), 8 * 1024);
    // 1 字でも越えたら、訊かずに、そう言う（server の中継が、400 で断る長さ）。
    let mut app = open(&format!("{fits}a"));
    assert_eq!(history_reads(&mut app), []);
    assert_eq!(app.status()["history"], "failed");
    app.tick(2.0);
    assert_eq!(history_reads(&mut app), []);
    harness(app).get_by_label("履歴を読めません: URL が長すぎて、訊けない");
    // サインインが切れた時の戻り先（path と `?…`）は、2,000 字まで。ちょうどなら、履歴へ戻る。
    let signed_out = |url: &str| {
        let mut app = open(url);
        let asked = history_reads(&mut app);
        app.tell(read_answer(
            Topic::History,
            asked[0].1,
            Err(Refusal::Status {
                status: 401,
                body: r#"{"error":"sign in","login":"/login"}"#.to_owned(),
            }),
        ));
        taken(&mut app)
    };
    // 画面の path は、`/history/`（9 字）と、符号にした URL（頭の 20 字が 28 字になる）。`?view=table` は 11 字。
    let edge = format!("https://example.com/{}", "a".repeat(2000 - 9 - 28 - 11));
    let back = format!(
        "/login?back=%2Fhistory%2Fhttps%253A%252F%252Fexample.com%252F{}%3Fview%3Dtable",
        "a".repeat(2000 - 9 - 28 - 11)
    );
    assert_eq!(signed_out(&edge), [Effect::Go(back)]);
    // 1 字でも越えたら、URL の履歴を開いた元の画面（変化の一覧）へ戻す（server は、長い戻り先を捨てて、入口へ戻すので）。
    assert_eq!(
        signed_out(&format!("{edge}a")),
        [Effect::Go(
            "/login?back=%2Fchanges%3Fview%3Dtable".to_owned()
        )]
    );
}

#[test]
fn url_の履歴を読めない時_要約を頼めない時は_訳を言う() {
    let open = |result: Result<String, Refusal>| {
        let mut app = signed_in_at(HISTORY_PATH, ME_EDITOR);
        app.tick(1.0);
        let asked = history_reads(&mut app);
        app.tell(read_answer(Topic::History, asked[0].1, result));
        app
    };
    // 履歴の道が無い capture-ledger。
    harness(open(refused_with(
        404,
        r#"{"message":"Route GET:/api/history not found","error":"Not Found"}"#,
    )))
    .get_by_label(
        "履歴を読めません: この capture-ledger は URL の履歴を返しません（履歴のエンドポイントが無い古い capture-ledger）",
    );
    harness(open(refused_with(400, r#"{"error":"invalid url"}"#)))
        .get_by_label("履歴を読めません: 400 — invalid url");
    // 取り込みが 1 本も無い: 末尾の / の有無だけが違う URL を、勧める。
    let mut app = signed_in_at("/history/https%3A%2F%2Fexample.com%2Fgroup", ME_EDITOR);
    app.tick(1.0);
    let asked = history_reads(&mut app);
    app.tell(read_answer(
        Topic::History,
        asked[0].1,
        Ok(r#"{"url":"https://example.com/group","archives":[],"next":null}"#.to_owned()),
    ));
    let mut shown = harness(app);
    shown.get_by_label("この URL の取り込みは、見える所にありません。");
    shown.state_mut().take_effects();
    shown.get_by_label("https://example.com/group/").click();
    shown.run_steps(3);
    assert!(taken(shown.state_mut()).contains(&Effect::Visit(
        "/history/https%3A%2F%2Fexample.com%2Fgroup%2F?view=table".to_owned()
    )));

    // 要約の断り。
    let refused = |result: Result<String, Refusal>| {
        let (mut app, pair) = history_ready("");
        app.tell(read_answer(
            Topic::HistoryPair,
            pair[0].1,
            Ok(compared_json(false)),
        ));
        app.summarize();
        let sent = writes(&mut app);
        app.tell(wrote(Topic::HistorySummary, sent[0].1, result));
        app
    };
    harness(refused(refused_with(
        404,
        r#"{"message":"Route POST:/api/archives/a/changes/summary not found","error":"Not Found"}"#,
    )))
    .get_by_label(
        "404 — この capture-ledger では要約を使えません（Claude の鍵の無い配備）。Claude は呼んでいません",
    );
    harness(refused(refused_with(
        429,
        r#"{"error":"claude budget exhausted","spentUsd":1.25,"budgetUsd":5}"#,
    )))
    .get_by_label(
        "429 — claude budget exhausted（この月 $1.2500・上限 $5。Claude は呼んでいません）",
    );
    harness(refused(refused_with(
        422,
        r#"{"error":"nothing to summarize"}"#,
    )))
    .get_by_label("422 — nothing to summarize");
    // 作り物のデータでは、要約を頼まずに、そう言う。差分は、作り物を読む。
    let mut app = App::new(Lang::Ja, HISTORY_PATH, "?view=table");
    app.tell(Answer::Health(Ok(
        r#"{"ok":true,"signIn":"off","signedIn":null}"#.to_owned(),
    )));
    app.tick(1.0);
    app.tick(2.0);
    assert_eq!(app.status()["history"], "4");
    assert_eq!(app.status()["compared"], "same");
    app.pick_history("00000000-0000-4000-8000-000000000323", false);
    app.tick(3.0);
    assert_eq!(app.status()["compared"], "diffed");
    app.summarize();
    assert_eq!(
        app.take_effects()
            .iter()
            .filter(|effect| matches!(effect, Effect::Write { .. }))
            .count(),
        0
    );
    harness(app).get_by_label("作り物のデータでは、送らない（サインインの設定が無い）");
}

#[test]
fn 変化の画面から_url_の履歴へ移れる() {
    // 変化の一覧の上の欄に、URL を書いて開く。
    let mut app = signed_in_at("/changes", ME_EDITOR);
    app.tick(1.0);
    let asked = change_reads(&mut app);
    app.tell(read_answer(
        Topic::Changes,
        asked[0].1,
        Ok(change_runs_json()),
    ));
    let mut shown = harness(app);
    shown.get_by_label("開く");
    shown.state_mut().open_history(" https://example.com/a b ");
    assert!(taken(shown.state_mut()).contains(&Effect::Visit(
        "/history/https%3A%2F%2Fexample.com%2Fa%20b?view=table".to_owned()
    )));
    assert_eq!(shown.state().status()["screen"], "history");
    // 変化の 1 ページの見出しの「履歴」。
    let mut shown = harness(change_ready(""));
    shown.state_mut().take_effects();
    shown.get_by_label("履歴").click();
    shown.run_steps(3);
    assert!(taken(shown.state_mut()).contains(&Effect::Visit(
        "/history/https%3A%2F%2Fexample.com%2Ftop?view=table".to_owned()
    )));
}

/// 「履歴」の link が `count` 個在る事を見て、頭の 1 つを押し、その後の頼みを返す。
fn press_history(shown: &mut Harness<'static, App>, count: usize) -> Vec<Effect> {
    assert_eq!(shown.query_all_by_label("履歴").count(), count);
    taken(shown.state_mut());
    shown
        .get_all_by_label("履歴")
        .next()
        .expect("履歴の link")
        .click();
    shown.run_steps(3);
    assert_eq!(shown.state().status()["screen"], "history");
    taken(shown.state_mut())
}

#[test]
fn アーカイブ_検索の当たり_撮れたページの行から_url_の履歴へ移れる() {
    let visit = |name: &str| {
        Effect::Visit(format!(
            "/history/https%3A%2F%2Fexample.com%2F{name}?view=table"
        ))
    };
    // ページの表: 撮れたページの行（3 行のうち 2 行）にだけ、link が出る。取れなかった行には、出ない。
    let mut app = table_live(2);
    app.tick(1.0);
    tell_crawl(&mut app, 0, Ok(detail_json(0)));
    tell_rows(&mut app, 0, Ok(rows_json(0, 3, None)));
    let mut shown = harness(app);
    assert!(press_history(&mut shown, 2).contains(&visit("page-0")));

    // アーカイブの一覧: 行ごと。
    let mut app = archives_open("?view=table");
    app.tick(1.0);
    app.tell(Answer::Archives {
        target: "/api/archives".to_owned(),
        result: Ok(archives_json(0, 2, None)),
    });
    let mut shown = harness(app);
    assert!(press_history(&mut shown, 2).contains(&visit("archived-0")));

    // アーカイブ 1 つ。
    let id = archive_key(0);
    let mut app = App::new(Lang::Ja, &format!("/archives/{id}"), "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(1))));
    app.tick(1.0);
    app.tell(Answer::Archive {
        id,
        result: Ok(serde_json::json!({ "archive": archive_item(0) }).to_string()),
    });
    let mut shown = harness(app);
    assert!(press_history(&mut shown, 1).contains(&visit("archived-0")));

    // 検索の当たり: 履歴は、取り込んだ URL で引く。写しの行（`url` が、`urn:` で始まる写しの URI）は、取り込んだ URL が
    // 在れば、それで（1 行目）。無ければ、link を出さない（3 行目）。文書の行は、その行の URL で（2 行目）。
    let mut hits: serde_json::Value = serde_json::from_str(&search_json(3)).unwrap();
    for at in [0, 2] {
        hits["hits"][at]["url"] = serde_json::json!(format!(
            "urn:browserhive:snapshot:after-load:https://example.com/found-{at}"
        ));
    }
    hits["hits"][0]["sourceUrl"] = serde_json::json!("https://example.com/taken-0");
    let mut app = search_open("?view=table&q=mark+0");
    app.tick(1.0);
    let asks = search_asks(&mut app);
    app.tell(search_answer(asks[0].0, Ok(hits.to_string())));
    let mut shown = harness(app);
    assert!(press_history(&mut shown, 2).contains(&visit("taken-0")));
}

/// Capture scripts の一覧の答え: 既定で走る autoscroll（v2）・サイト用の consent（v1）・既定では走らない off（v9）。
fn scripts_json() -> String {
    serde_json::json!({ "scripts": [
        { "id": "consent", "version": 1, "sha256": "c1", "sites": ["shop.example.com"], "enabled": true },
        { "id": "autoscroll", "version": 2, "sha256": "c9956819ffea11", "sites": [], "enabled": true },
        { "id": "off", "version": 9, "sha256": "o9", "sites": [], "enabled": false },
    ] })
    .to_string()
}

/// 1 つのバージョンの答え（autoscroll の `version` のバージョン。本文は 3 行）。
fn script_json(version: u32) -> String {
    serde_json::json!({
        "id": "autoscroll", "version": version, "phase": "behavior",
        "source": "const step = 400;\nwindow.scrollBy(0, step);\n__bh.report(\"done\");\n",
        "bytes": 2695, "sha256": "c9956819ffea11", "createdAt": "2026-10-14T03:00:00.000Z",
        "archive": "source", "options": {}, "sites": [], "enabled": version == 2,
    })
    .to_string()
}

/// Capture scripts の画面の、読みの頼み（何の読みか・番号・行き先）。
fn script_reads(app: &mut App) -> Vec<(Topic, u32, String)> {
    reads(app)
        .into_iter()
        .filter(|(topic, _, _)| {
            matches!(
                topic,
                Topic::Scripts | Topic::ScriptTypes | Topic::ScriptVersions | Topic::Script
            )
        })
        .collect()
}

/// Capture scripts の画面を、`path` で開き、一覧と、受け皿の型（capture-ledger に無い）を読み終えた形。
fn scripts_ready(path: &str) -> App {
    let mut app = signed_in_at(path, ME_EDITOR);
    app.tick(1.0);
    let asked = script_reads(&mut app);
    assert_eq!(
        asked
            .iter()
            .map(|(topic, _, target)| (*topic, target.as_str()))
            .collect::<Vec<_>>()[..2],
        [
            (Topic::Scripts, "/api/capture-scripts"),
            (Topic::ScriptTypes, "/api/host-types"),
        ]
    );
    app.tell(read_answer(Topic::Scripts, asked[0].1, Ok(scripts_json())));
    app.tell(read_answer(
        Topic::ScriptTypes,
        asked[1].1,
        refused_with(404, r#"{"error":"not found"}"#),
    ));
    // バージョンの一覧を、もう訊いていれば（capture script を名指した URL）、その頼みを、戻す。
    for (topic, turn, target) in asked.into_iter().skip(2) {
        assert_eq!(topic, Topic::ScriptVersions);
        assert_eq!(target, "/api/capture-scripts/autoscroll/versions");
        app.tell(read_answer(
            Topic::ScriptVersions,
            turn,
            Ok(r#"{"id":"autoscroll","versions":[{"version":3,"enabled":false,"sha256":"a3"},{"version":2,"enabled":true,"sha256":"c9956819ffea11"}]}"#.to_owned()),
        ));
    }
    app
}

#[test]
fn capture_scripts_は_何も名指さなければ_一覧の頭を開き_バージョンと本文を読む() {
    let mut app = scripts_ready("/capture-scripts");
    assert_eq!(app.status()["screen"], "scripts");
    assert_eq!(app.status()["scripts"], "3");
    // 一覧の頭（対象サイトの無い、既定で走るバージョン）を開き、URL を、それに書き替える（履歴は増やさない）。
    app.tick(2.0);
    let effects = taken(&mut app);
    assert_eq!(
        effects[0],
        Effect::Url("/capture-scripts/autoscroll?view=table".to_owned())
    );
    let asked: Vec<(Topic, u32, String)> = effects
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Ask(Ask::Read {
                topic,
                turn,
                target,
            }) => Some((topic, turn, target)),
            _ => None,
        })
        .collect();
    assert_eq!(asked.len(), 1);
    assert_eq!(
        (asked[0].0, asked[0].2.as_str()),
        (
            Topic::ScriptVersions,
            "/api/capture-scripts/autoscroll/versions"
        )
    );
    app.tell(read_answer(
        Topic::ScriptVersions,
        asked[0].1,
        Ok(r#"{"id":"autoscroll","versions":[{"version":3,"enabled":false,"sha256":"a3"},{"version":2,"enabled":true,"sha256":"c9956819ffea11"}]}"#.to_owned()),
    ));
    // バージョンを省いた時は、一覧の行のバージョン（既定で走る v2）を読む。
    app.tick(3.0);
    let doc = script_reads(&mut app);
    assert_eq!(doc.len(), 1);
    assert_eq!(
        (doc[0].0, doc[0].2.as_str()),
        (Topic::Script, "/api/capture-scripts/autoscroll/versions/2")
    );
    app.tell(read_answer(Topic::Script, doc[0].1, Ok(script_json(2))));
    assert_eq!(app.status()["script"], "3");
    let mut shown = harness(app);
    // 左の一覧: 3 つの組と、受け皿の型（capture-ledger に無い）。
    for said in [
        "既定で走る",
        "サイト用（起点がそのサイトのとき）",
        "既定では走らない（選べば走る）",
        "書くための型",
        "host.d.ts（capture-ledger に無い）",
        "consent",
        "off",
    ] {
        shown.get_by_label(said);
    }
    // 右: 見出し・バージョンの link・事実の 1 行・既定との関係・本文（行の番号つき）。
    shown.get_by_label("autoscroll v2");
    shown.get_by_label("v2（既定）");
    shown.get_by_label("v3（無効）");
    shown.get_by_label(
        "behavior · 3 行 · 2,695 バイト · sha256 c9956819ffea… · 2026-10-14 取り込み · 設定 {}（既定のまま。値はコードの中）",
    );
    shown.get_by_label("既定で走るバージョン");
    shown.get_by_label("window.scrollBy(0, step);");
    // 行の番号を押すと、URL に、その行を書く（履歴は増やさない。読み直さない）。
    shown.state_mut().take_effects();
    shown.get_by_label("   2").click();
    shown.run_steps(3);
    assert_eq!(
        taken(shown.state_mut()),
        [Effect::Url(
            "/capture-scripts/autoscroll:2?view=table".to_owned()
        )]
    );
    // バージョンの link で、そのバージョンへ移る（履歴に残す）。
    shown.get_by_label("v3（無効）").click();
    shown.run_steps(3);
    let effects = taken(shown.state_mut());
    assert_eq!(
        effects[0],
        Effect::Visit("/capture-scripts/autoscroll@3?view=table".to_owned())
    );
}

#[test]
fn capture_scripts_は_名指したバージョンと行を開き_無いバージョン_無い_id_中身の違いを_そう言う() {
    // バージョンと行を名指す。sha256 の頭が、登録済みのバージョンと合えば、何も言わない。
    let mut app = scripts_ready("/capture-scripts/autoscroll@2~c99568:3");
    app.tick(2.0);
    let doc = script_reads(&mut app);
    assert_eq!(doc[0].2, "/api/capture-scripts/autoscroll/versions/2");
    app.tell(read_answer(Topic::Script, doc[0].1, Ok(script_json(2))));
    let shown = harness(app);
    shown.get_by_label("__bh.report(\"done\");");
    assert!(shown.query_by_label_contains("中身が違います").is_none());
    // sha256 の頭が違う（バージョンの番号が、別の中身に使い回された）: そう言って、本文は出す。
    let mut app = scripts_ready("/capture-scripts/autoscroll@2~abcdef");
    app.tick(2.0);
    let doc = script_reads(&mut app);
    app.tell(read_answer(Topic::Script, doc[0].1, Ok(script_json(2))));
    let shown = harness(app);
    assert!(
        shown
            .query_by_label_contains("このクロールが走らせた v2 とは中身が違います。クロールの記録は sha256 abcdef…、登録済みの v2 は c9956819ffea… です。")
            .is_some()
    );
    shown.get_by_label("window.scrollBy(0, step);");
    // バージョンの一覧に無いバージョン: 本文を訊かずに、そう言う。
    let mut app = scripts_ready("/capture-scripts/autoscroll@7");
    app.tick(2.0);
    assert_eq!(script_reads(&mut app), []);
    assert!(
        harness(app)
            .query_by_label_contains("v7 は登録されていません（消されています）。")
            .is_some()
    );
    // 登録の無い id。
    let mut app = signed_in_at("/capture-scripts/gone", ME_EDITOR);
    app.tick(1.0);
    let asked = script_reads(&mut app);
    assert_eq!(asked[2].2, "/api/capture-scripts/gone/versions");
    app.tell(read_answer(Topic::Scripts, asked[0].1, Ok(scripts_json())));
    app.tell(read_answer(
        Topic::ScriptVersions,
        asked[2].1,
        refused_with(404, r#"{"error":"not found"}"#),
    ));
    harness(app).get_by_label("gone は登録されていません。");
    // 形の違う path は、画面にしない。
    for path in [
        "/capture-scripts/a.b",
        "/capture-scripts/a@x",
        "/capture-scripts/types/x.d.ts",
    ] {
        assert_eq!(App::new(Lang::Ja, path, "").status()["screen"], "lost");
    }
}

#[test]
fn capture_scripts_は_始められない人が名指した_script_に_登録が無いとは言わない() {
    // capture-ledger は、見る権限が無い人（クロールを始められない人）にも、登録が無い時と同じ 404 を返す。
    let named = |me: Option<&str>| {
        let mut app = App::new(Lang::Ja, "/capture-scripts/autoscroll", "?view=table");
        app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
        app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
        if let Some(me) = me {
            app.tell(Answer::Me(Ok(me.to_owned())));
        }
        taken(&mut app);
        app.tick(1.0);
        let asked = script_reads(&mut app);
        assert_eq!(
            asked.iter().map(|(topic, _, _)| *topic).collect::<Vec<_>>(),
            [Topic::Scripts, Topic::ScriptTypes, Topic::ScriptVersions]
        );
        for (topic, turn, _) in asked {
            app.tell(read_answer(
                topic,
                turn,
                refused_with(404, r#"{"error":"not found"}"#),
            ));
        }
        harness(app)
    };
    let denied =
        "この capture script を見る権限がありません。クロールを始められる人だけが見られます。";
    let gone = "autoscroll は登録されていません。";
    // 始められない人には、権限が無いと言う。
    let shown = named(Some(r#"{"subject":"alice","canSubmit":false}"#));
    shown.get_by_label(denied);
    assert!(shown.query_by_label(gone).is_none());
    // 権限が分かるまでは、どちらも言わない。
    let shown = named(None);
    assert!(shown.query_by_label(denied).is_none());
    assert!(shown.query_by_label(gone).is_none());
    // 始められる人には、登録が無いと言う。
    let shown = named(Some(ME_EDITOR));
    shown.get_by_label(gone);
    assert!(shown.query_by_label(denied).is_none());
}

#[test]
fn capture_scripts_は_開き直すと_バージョンの一覧を読み直し_読めなかった物も読み直す() {
    let path = "/capture-scripts/autoscroll";
    let versions = "/api/capture-scripts/autoscroll/versions";
    let only = |asked: &[(Topic, u32, String)], topic: Topic| -> Vec<(u32, String)> {
        asked
            .iter()
            .filter(|(each, _, _)| *each == topic)
            .map(|(_, turn, target)| (*turn, target.clone()))
            .collect()
    };
    // 名指して開くと、一覧・受け皿の型・バージョンの一覧を、同じ回に訊く。
    let mut app = signed_in_at(path, ME_EDITOR);
    app.tick(1.0);
    let asked = script_reads(&mut app);
    let (list, types) = (
        only(&asked, Topic::Scripts),
        only(&asked, Topic::ScriptTypes),
    );
    app.tell(read_answer(Topic::Scripts, list[0].0, Ok(scripts_json())));
    app.tell(read_answer(
        Topic::ScriptTypes,
        types[0].0,
        refused_with(404, r#"{"error":"not found"}"#),
    ));
    let first = only(&asked, Topic::ScriptVersions);
    assert_eq!(first.len(), 1);
    app.tell(read_answer(
        Topic::ScriptVersions,
        first[0].0,
        Ok(r#"{"id":"autoscroll","versions":[{"version":2,"enabled":true,"sha256":"c9956819ffea11"}]}"#.to_owned()),
    ));
    app.tick(3.0);
    let doc = only(&script_reads(&mut app), Topic::Script);
    assert_eq!(doc[0].1, format!("{versions}/2"));
    app.tell(read_answer(Topic::Script, doc[0].0, Ok(script_json(2))));
    // 開いている間に、新しいバージョン（v4）が登録された。開き直すと、一覧と、バージョンの一覧を読み直す（受け皿の型は、読み直さない）。
    app.open(path, "?view=table");
    app.tick(4.0);
    let asked = script_reads(&mut app);
    assert_eq!(
        asked.iter().map(|(topic, _, _)| *topic).collect::<Vec<_>>(),
        [Topic::Scripts, Topic::ScriptVersions]
    );
    let listed = serde_json::json!({ "scripts": [
        { "id": "autoscroll", "version": 4, "sha256": "d4", "sites": [], "enabled": true },
    ] });
    app.tell(read_answer(
        Topic::Scripts,
        asked[0].1,
        Ok(listed.to_string()),
    ));
    // 一覧は、新しい既定のバージョンを言い、バージョンの一覧は、まだ古い。答えが届くまでは、「そのバージョンは登録されていない」と言わない。
    let mut shown = harness(app);
    assert!(
        shown
            .query_by_label_contains("登録されていません")
            .is_none()
    );
    shown.state_mut().tell(read_answer(
        Topic::ScriptVersions,
        asked[1].1,
        Ok(r#"{"id":"autoscroll","versions":[{"version":4,"enabled":true,"sha256":"d4"},{"version":2,"enabled":false,"sha256":"c9956819ffea11"}]}"#.to_owned()),
    ));
    shown.run_steps(3);
    let doc = only(&script_reads(shown.state_mut()), Topic::Script);
    assert_eq!(doc.len(), 1);
    assert_eq!(doc[0].1, format!("{versions}/4"));
    // 本文を読めなかった。同じ物を開き直すと、バージョンの一覧と、本文を、読み直す。
    shown.state_mut().tell(read_answer(
        Topic::Script,
        doc[0].0,
        Err(Refusal::Unreachable),
    ));
    assert_eq!(shown.state().status()["script"], "failed");
    shown.run_steps(3);
    assert_eq!(only(&script_reads(shown.state_mut()), Topic::Script), []);
    shown.state_mut().open(path, "?view=table");
    shown.run_steps(3);
    let asked = script_reads(shown.state_mut());
    assert_eq!(only(&asked, Topic::ScriptVersions).len(), 1);
    let again = only(&asked, Topic::Script);
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].1, format!("{versions}/4"));
    // バージョンの一覧を読めなかった時も、開き直すと、読み直す。
    let listing = only(&asked, Topic::ScriptVersions);
    shown.state_mut().tell(read_answer(
        Topic::ScriptVersions,
        listing[0].0,
        Err(Refusal::Unreachable),
    ));
    shown.run_steps(3);
    assert_eq!(
        only(&script_reads(shown.state_mut()), Topic::ScriptVersions),
        []
    );
    shown.state_mut().open(path, "?view=table");
    shown.run_steps(3);
    let asked = script_reads(shown.state_mut());
    assert_eq!(only(&asked, Topic::ScriptVersions).len(), 1);
    // 受け皿の型を読めなかった時は、開き直すと、読み直す（一覧からも、消えたままにしない）。
    let mut app = signed_in_at(path, ME_EDITOR);
    app.tick(1.0);
    let asked = script_reads(&mut app);
    let types = only(&asked, Topic::ScriptTypes);
    app.tell(read_answer(
        Topic::ScriptTypes,
        types[0].0,
        Err(Refusal::Unreachable),
    ));
    app.tick(2.0);
    assert_eq!(only(&script_reads(&mut app), Topic::ScriptTypes), []);
    app.open(path, "?view=table");
    app.tick(3.0);
    assert_eq!(only(&script_reads(&mut app), Topic::ScriptTypes).len(), 1);
}

#[test]
fn capture_scripts_は_受け皿の型を読み_見る権限が無い人に_登録が無いとは言わない() {
    // 受け皿の型。
    let mut app = signed_in_at("/capture-scripts/types/host.d.ts:2", ME_EDITOR);
    app.tick(1.0);
    let asked = script_reads(&mut app);
    assert_eq!(asked.len(), 2);
    app.tell(read_answer(Topic::Scripts, asked[0].1, Ok(scripts_json())));
    app.tell(read_answer(
        Topic::ScriptTypes,
        asked[1].1,
        Ok(r#"{"version":7,"sha256":"7777777777777777","bytes":120,"createdAt":"2026-10-14T03:00:00.000Z","source":"interface Host {}\ndeclare const __bh: Host;\n"}"#.to_owned()),
    ));
    let shown = harness(app);
    shown.get_by_label("host.d.ts v7");
    shown.get_by_label("2 行 · 120 バイト · sha256 777777777777… · 2026-10-14 取り込み");
    shown.get_by_label("declare const __bh: Host;");
    // クロールを始められない人: 一覧は空（古い capture-ledger は 404）。「登録が無い」とは言わず、権限が無いと言う。
    let denied = r#"{"subject":"alice","canSubmit":false}"#;
    let mut app = signed_in_at("/capture-scripts", denied);
    app.tick(1.0);
    let asked = script_reads(&mut app);
    app.tell(read_answer(
        Topic::Scripts,
        asked[0].1,
        refused_with(404, r#"{"error":"not found"}"#),
    ));
    app.tell(read_answer(
        Topic::ScriptTypes,
        asked[1].1,
        refused_with(404, r#"{"error":"not found"}"#),
    ));
    assert_eq!(app.status()["scripts"], "0");
    app.tick(2.0);
    let shown = harness(app);
    shown.get_by_label(
        "（capture scripts を見る権限がありません。クロールを始められる人だけが見られます）",
    );
    shown.get_by_label("host.d.ts（見る権限がありません）");
    // 道の無い 404 は、読めなかった事にする。
    let mut app = signed_in_at("/capture-scripts", ME_EDITOR);
    app.tick(1.0);
    let asked = script_reads(&mut app);
    app.tell(read_answer(
        Topic::Scripts,
        asked[0].1,
        refused_with(
            404,
            r#"{"message":"Route GET:/api/capture-scripts not found","error":"Not Found"}"#,
        ),
    ));
    assert_eq!(app.status()["scripts"], "failed");

    // 作り物のデータ: 一覧の頭を開いて、本文まで読む。
    let mut app = App::new(Lang::Ja, "/capture-scripts", "?view=table");
    app.tell(Answer::Health(Ok(
        r#"{"ok":true,"signIn":"off","signedIn":null}"#.to_owned(),
    )));
    for at in 1..=4 {
        app.tick(f64::from(at));
    }
    assert_eq!(app.status()["scripts"], "3");
    assert_eq!(app.status()["script"], "11");
    let shown = harness(app);
    shown.get_by_label("作り物のデータ（作り物の capture scripts を出す）");
    shown.get_by_label("autoscroll v2");
    shown.get_by_label("host.d.ts");
}

/// WACZ の中身の画面の、検証の報告（中のファイル 5 つ・指摘 1 件・warcinfo 1 件）。
fn wacz_report_json() -> String {
    serde_json::json!({
        "validatorVersion": "0.63.0",
        "profile": { "name": "spec" },
        "summary": { "durationMs": 41.6 },
        "rules": [{
            "rule": "cdxj/sorted", "outcome": "warned", "conformance": "MUST", "description": "行の並び",
            "counts": { "error": 0, "warning": 1, "info": 0 }, "docs": [],
        }],
        "issues": [{
            "rule": "cdxj/sorted", "severity": "warning", "message": "行が並んでいない",
            "location": { "entry": "indexes/index.cdx", "line": 2 },
        }],
        "entries": [
            { "path": "datapackage.json", "present": true, "uncompressedSize": 812, "compressionMethod": 8, "expectedBy": ["wacz-spec"], "issues": [] },
            { "path": "archive/data.warc.gz", "present": true, "uncompressedSize": 48213, "compressionMethod": 0, "expectedBy": ["datapackage", "wacz-spec"], "issues": [] },
            { "path": "indexes/index.cdx", "present": true, "uncompressedSize": 2048, "compressionMethod": 8, "expectedBy": ["datapackage"], "issues": [{ "rule": "cdxj/sorted", "severity": "warning" }] },
            { "path": "pages/pages.jsonl", "present": true, "uncompressedSize": 263, "compressionMethod": 8, "expectedBy": ["datapackage", "wacz-spec"], "expectedSection": "5.2.3", "issues": [] },
            { "path": "pages/extraPages.jsonl", "present": false, "expectedBy": ["datapackage"], "issues": [{ "rule": "package/files", "severity": "error" }] },
        ],
        "warcinfo": [{
            "entry": "archive/data.warc.gz", "index": 1, "date": "2026-12-01T00:00:00Z",
            "contentType": "application/warc-fields",
            "fields": [{ "name": "software", "value": "BrowserHive/35", "label": "WARC software", "ref": "https://example.com/warc#software" }],
        }],
    })
    .to_string()
}

/// 行の窓の答え（`from` 行目から `count` 行）。
fn wacz_lines_json(from: u64, count: u64, next: Option<u64>) -> String {
    let lines: Vec<_> = (from..from + count)
        .map(|n| {
            serde_json::json!({
                "n": n, "text": format!("{{\"id\":\"p{n}\"}}"), "binary": false, "bytes": 30, "cut": false,
            })
        })
        .collect();
    serde_json::json!({ "lines": lines, "next": next, "gunzipped": false }).to_string()
}

/// レコードの窓の答え（warcinfo・応答・節目の絵の 3 件）。
fn wacz_records_json(next: Option<u64>) -> String {
    serde_json::json!({
        "records": [
            { "type": "warcinfo", "indexed": false, "offset": 0, "length": 300 },
            { "type": "response", "uri": "https://example.com/", "status": 200, "mime": "text/html", "indexed": true, "offset": 300, "length": 900 },
            { "type": "resource", "uri": "urn:browserhive:screenshot:after-load:https://example.com/", "mime": "image/webp", "indexed": true, "offset": 1200, "length": 4096 },
        ],
        "next": next,
        "total": 9,
    })
    .to_string()
}

/// 表の「WACZ の中身」を開いた画面（サインインしている）。`tail` は、path の、アーカイブの id より後ろ。
fn wacz_open(tail: &str) -> App {
    let mut app = App::new(
        Lang::Ja,
        &format!("/archive/{}{tail}", archive_key(0)),
        "?view=table",
    );
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(1))));
    taken(&mut app);
    app
}

/// 検証を頼んで、報告を受けた形。
fn wacz_ready(tail: &str) -> App {
    let mut app = wacz_open(tail);
    app.tick(1.0);
    assert_eq!(validates(&mut app), [Profile::Spec]);
    app.tell(validated(Profile::Spec, Ok(wacz_report_json())));
    app
}

/// 積んだ頼みのうち、WACZ の中身の画面の読み（何の読みか・番号・行き先）。
fn wacz_reads(app: &mut App) -> Vec<(Topic, u32, String)> {
    reads(app)
        .into_iter()
        .filter(|(topic, _, _)| {
            matches!(
                topic,
                Topic::WaczLines | Topic::WaczLine | Topic::WaczRecords | Topic::WaczRecord
            )
        })
        .collect()
}

/// WACZ の中身の画面の読みが、`topic` の `target` の 1 つだけである事を確かめて、その番号を返す。
fn wacz_asked(app: &mut App, topic: Topic, target: &str) -> u32 {
    let asked = wacz_reads(app);
    wacz_only(&asked, topic, target)
}

/// 人が押した後の頼みが、URL の書き替え（`url`。履歴は増やさない）と、`topic` の `target` の読みだけである事を
/// 確かめて、読みの番号を返す（描く回が、その場で、読みも頼む）。
fn wacz_pressed(app: &mut App, url: &str, topic: Topic, target: &str) -> u32 {
    let effects = taken(app);
    assert_eq!(effects.len(), 2, "{effects:?}");
    assert_eq!(effects[0], Effect::Url(url.to_owned()));
    let asked: Vec<(Topic, u32, String)> = effects
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Ask(Ask::Read {
                topic,
                turn,
                target,
            }) => Some((topic, turn, target)),
            _ => None,
        })
        .collect();
    wacz_only(&asked, topic, target)
}

fn wacz_only(asked: &[(Topic, u32, String)], topic: Topic, target: &str) -> u32 {
    assert_eq!(
        asked
            .iter()
            .map(|(topic, _, target)| (*topic, target.as_str()))
            .collect::<Vec<_>>(),
        [(topic, target)]
    );
    asked[0].1
}

#[test]
fn wacz_の中身は_検証を頼み_木を出し_ファイルと行を押すと_読んで_url_に書く() {
    let id = archive_key(0);
    let mut app = wacz_open("");
    assert_eq!(
        (
            app.status()["screen"].as_str(),
            app.status()["view"].as_str()
        ),
        ("wacz", "table")
    );
    app.tick(1.0);
    assert_eq!(validates(&mut app), [Profile::Spec]);
    assert_eq!(app.status()["wacz"], "asking");
    // 答えを待つ間は、もう 1 度頼まない。
    app.tick(2.0);
    assert_eq!(validates(&mut app), []);
    app.tell(validated(Profile::Spec, Ok(wacz_report_json())));
    assert_eq!(app.status()["wacz"], "5");
    // ファイルを選ぶまでは、中身を訊かない。
    app.tick(3.0);
    assert_eq!(wacz_reads(&mut app), []);
    let mut shown = harness(app);
    shown.get_by_label("WACZ / 00000000");
    // 結論は、検証の画面と同じ言い方。
    shown.get_by_label("警告の rule 1");
    shown.get_by_label("wacz-validator 0.63.0 · profile spec · 42 ms");
    // 木: フォルダ・ファイル・大きさ・印（指摘・在るはずなのに無い）。
    for said in [
        "archive",
        "data.warc.gz",
        "  47.1 KiB",
        "index.cdx",
        "  ⚠",
        "extraPages.jsonl",
        "  (無い — datapackage が宣言)",
        "左の木から、ファイルを選ぶ",
    ] {
        shown.get_by_label(said);
    }
    // ファイルを押すと、URL に書き（履歴は増やさない）、行の窓を読む。
    taken(shown.state_mut());
    shown.get_by_label("pages.jsonl").click();
    shown.run_steps(3);
    let url = format!("/archive/{id}/pages%2Fpages.jsonl?view=table");
    let lines = format!("/wacz/{id}/lines?path=pages%2Fpages.jsonl&from=0&count=200");
    let turn = wacz_pressed(shown.state_mut(), &url, Topic::WaczLines, &lines);
    assert_eq!(shown.state().status()["wacz-rows"], "asking");
    shown.state_mut().tell(read_answer(
        Topic::WaczLines,
        turn,
        Ok(wacz_lines_json(0, 3, Some(200))),
    ));
    shown.run_steps(3);
    assert_eq!(shown.state().status()["wacz-rows"], "3");
    // 見出し: 名・大きさ・圧縮・なぜ要るか・指摘。
    for said in [
        "pages/pages.jsonl",
        "263 B",
        "DEFLATE",
        "datapackage が宣言、WACZ 1.1.1 §5.2.3 が要求",
        "指摘なし",
        r#"{"id":"p1"}"#,
    ] {
        shown.get_by_label(said);
    }
    // 行の番号を押すと、URL に、その行を書き、その 1 行を読む。
    shown.get_by_label("    2").click();
    shown.run_steps(3);
    let url = format!("/archive/{id}/pages%2Fpages.jsonl:1?view=table");
    let line = format!("/wacz/{id}/line?path=pages%2Fpages.jsonl&n=1");
    let turn = wacz_pressed(shown.state_mut(), &url, Topic::WaczLine, &line);
    let detail = serde_json::json!({
        "bytes": 30, "cut": false, "binary": false, "text": "{…}",
        "fields": [
            { "label": "urlkey", "value": "com,example)/", "fromJson": false },
            { "label": "filename", "value": "data.warc.gz", "fromJson": true },
            { "label": "offset", "value": "300", "fromJson": true },
            { "label": "length", "value": 900, "fromJson": true },
        ],
    });
    shown
        .state_mut()
        .tell(read_answer(Topic::WaczLine, turn, Ok(detail.to_string())));
    shown.run_steps(3);
    shown.get_by_label("2 行目 · 30 B");
    shown.get_by_label("com,example)/");
    // 索引の行の欄が、レコードの位置を言えば、そのレコードを開ける。
    shown
        .get_by_label("このレコードを開く（archive/data.warc.gz の 300 から 900 B）")
        .click();
    shown.run_steps(3);
    // URL は、替えない（レコードは、URL に書かない）。
    let record = format!("/wacz/{id}/record?path=archive%2Fdata.warc.gz&offset=300&length=900");
    let turn = wacz_asked(shown.state_mut(), Topic::WaczRecord, &record);
    let answer = serde_json::json!({
        "warc": [{ "name": "WARC-Type", "value": "response" }, { "name": "WARC-Target-URI", "value": "https://example.com/" }],
        "http": { "status": "HTTP/1.1 200 OK", "headers": [{ "name": "content-type", "value": "text/html" }] },
        "body": { "kind": "text", "content": "<h1>見出し</h1>", "truncated": true, "byteLength": 90000 },
    });
    shown
        .state_mut()
        .tell(read_answer(Topic::WaczRecord, turn, Ok(answer.to_string())));
    shown.run_steps(3);
    shown.get_by_label("レコード · archive/data.warc.gz の 300 から 900 B");
    shown.get_by_label("WARC-Type: response\nWARC-Target-URI: https://example.com/");
    shown.get_by_label("HTTP/1.1 200 OK\ncontent-type: text/html");
    shown.get_by_label("<h1>見出し</h1>");
    shown.get_by_label("…（64 KiB で切った）");
    // 「続きを読む」は、次の窓を、後ろへ足す。
    shown
        .get_by_label("続きを読む（201 行目から 200 行）")
        .click();
    shown.run_steps(3);
    let more = format!("/wacz/{id}/lines?path=pages%2Fpages.jsonl&from=200&count=200");
    let turn = wacz_asked(shown.state_mut(), Topic::WaczLines, &more);
    shown.state_mut().tell(read_answer(
        Topic::WaczLines,
        turn,
        Ok(wacz_lines_json(200, 2, None)),
    ));
    shown.run_steps(3);
    assert_eq!(shown.state().status()["wacz-rows"], "5");
    shown.get_by_label(r#"{"id":"p201"}"#);
    assert!(shown.query_by_label_contains("続きを読む").is_none());
}

#[test]
fn wacz_の_warc_の本は_レコードの一覧で開き_種別で絞り_1_本と_絵を開く() {
    let id = archive_key(0);
    let mut app = wacz_ready("/archive%2Fdata.warc.gz");
    app.tick(2.0);
    let records = format!("/wacz/{id}/records?path=archive%2Fdata.warc.gz&from=0&count=200");
    let turn = wacz_asked(&mut app, Topic::WaczRecords, &records);
    app.tell(read_answer(
        Topic::WaczRecords,
        turn,
        Ok(wacz_records_json(Some(3))),
    ));
    assert_eq!(app.status()["wacz-rows"], "3");
    let mut shown = harness(app);
    // 見出しと、その本の warcinfo（名前と値は、WARC が書いたまま。定義への link は、新しいタブで開く）。
    for said in [
        "archive/data.warc.gz",
        "STORE",
        "レコードの一覧",
        "warcinfo · 1 件目のレコード · 2026-12-01T00:00:00Z",
        "software",
        "BrowserHive/35",
    ] {
        shown.get_by_label(said);
    }
    taken(shown.state_mut());
    shown.get_by_label("WARC software ↗").click();
    shown.run_steps(3);
    assert_eq!(
        taken(shown.state_mut()),
        [Effect::Open("https://example.com/warc#software".to_owned())]
    );
    // 種別の絞り。数は、読んだ窓の中の数（続きが在れば `+`）。
    for said in [
        "すべて 3+ / 9",
        "warcinfo 1",
        "応答 1",
        "節目の絵 1",
        "▪ 索引が指す · ▫ 索引に無い",
        "https://example.com/",
        "image/webp",
    ] {
        shown.get_by_label(said);
    }
    shown.get_by_label("節目の絵 1").click();
    shown.run_steps(3);
    assert!(shown.query_by_label("https://example.com/").is_none());
    shown.get_by_label("image/webp");
    // 行の種別を押すと、そのレコードを読む。
    shown.get_by_label("節目の絵").click();
    shown.run_steps(3);
    shown.state_mut().tick(3.0);
    let record = format!("/wacz/{id}/record?path=archive%2Fdata.warc.gz&offset=1200&length=4096");
    let turn = wacz_asked(shown.state_mut(), Topic::WaczRecord, &record);
    let answer = serde_json::json!({
        "warc": [{ "name": "WARC-Type", "value": "resource" }],
        "body": { "kind": "image", "mime": "image/webp", "byteLength": 4096 },
    });
    shown
        .state_mut()
        .tell(read_answer(Topic::WaczRecord, turn, Ok(answer.to_string())));
    shown.run_steps(3);
    shown.get_by_label("レコード · archive/data.warc.gz の 1200 から 4.0 KiB");
    shown.get_by_label("image/webp · 4.0 KiB");
    // 絵は、この画面に出さず、新しいタブで開く。
    shown.get_by_label("絵を新しいタブで開く").click();
    shown.run_steps(3);
    assert_eq!(
        taken(shown.state_mut()),
        [Effect::Open(format!(
            "/wacz/{id}/record/body?path=archive%2Fdata.warc.gz&offset=1200&length=4096"
        ))]
    );
    // 絞りを解いて、続きを読む。
    shown.get_by_label("すべて 3+ / 9").click();
    shown.run_steps(3);
    shown.get_by_label("https://example.com/");
    shown
        .get_by_label("続きを読む（4 件目から 200 件・全 9 件）")
        .click();
    shown.run_steps(3);
    shown.state_mut().tick(4.0);
    let more = format!("/wacz/{id}/records?path=archive%2Fdata.warc.gz&from=3&count=200");
    let turn = wacz_asked(shown.state_mut(), Topic::WaczRecords, &more);
    shown.state_mut().tell(read_answer(
        Topic::WaczRecords,
        turn,
        Ok(wacz_records_json(None)),
    ));
    shown.run_steps(3);
    assert_eq!(shown.state().status()["wacz-rows"], "6");
    shown.get_by_label("すべて 6 / 9");
    shown.get_by_label("応答 2");
    // WARC の本は、レコードの一覧で開くので、URL が行を名指していても、行は読まない。
    let mut app = wacz_ready("/archive%2Fdata.warc.gz:3");
    app.tick(2.0);
    wacz_asked(&mut app, Topic::WaczRecords, &records);
}

#[test]
fn wacz_の中身は_覚えた検証の答えを使い_読めない時は_訳を出して_開き直すと頼み直す() {
    let id = archive_key(0);
    // 検証の画面で読めた報告（仕様の profile）が在れば、頼まずに使う。
    let mut app = check_open("");
    app.tick(1.0);
    assert_eq!(validates(&mut app), [Profile::Spec]);
    app.tell(validated(Profile::Spec, Ok(wacz_report_json())));
    app.open(&format!("/archive/{id}"), "?view=table");
    app.tick(2.0);
    assert_eq!(validates(&mut app), []);
    assert_eq!(app.status()["wacz"], "5");
    // ほかのアーカイブの答え・ほかの profile の答えは、受けない。
    let mut app = wacz_open("/pages%2Fpages.jsonl");
    app.tick(1.0);
    assert_eq!(validates(&mut app), [Profile::Spec]);
    app.tell(Answer::Validated {
        archive: archive_key(1),
        profile: Profile::Spec,
        result: Ok(wacz_report_json()),
    });
    app.tell(validated(Profile::Browserhive, Ok(wacz_report_json())));
    assert_eq!(app.status()["wacz"], "asking");
    // 検証できない時は、検証器の言った訳を出す。報告が無い間は、中身を訊かない。
    app.tell(validated(
        Profile::Spec,
        Err(Refusal::Status {
            status: 400,
            body: r#"{"code":"openFailed","message":"cannot open the source"}"#.to_owned(),
        }),
    ));
    assert_eq!(app.status()["wacz"], "failed");
    app.tick(2.0);
    assert!(!taken(&mut app).iter().any(|effect| matches!(
        effect,
        Effect::Validate { .. } | Effect::Ask(Ask::Read { .. })
    )));
    let mut shown = harness(app);
    shown.get_by_label("検証できなかった（400）: cannot open the source");
    // 開き直すと、頼み直す。
    let here = format!("/archive/{id}/pages%2Fpages.jsonl");
    shown.state_mut().open(&here, "?view=table");
    shown.state_mut().tick(3.0);
    assert_eq!(validates(shown.state_mut()), [Profile::Spec]);
    shown
        .state_mut()
        .tell(validated(Profile::Spec, Ok(wacz_report_json())));
    shown.state_mut().tick(4.0);
    let lines = format!("/wacz/{id}/lines?path=pages%2Fpages.jsonl&from=0&count=200");
    let turn = wacz_asked(shown.state_mut(), Topic::WaczLines, &lines);
    // 行を読めない時は、検証の daemon の言った訳を出す。
    shown.state_mut().tell(read_answer(
        Topic::WaczLines,
        turn,
        Err(Refusal::Status {
            status: 404,
            body: r#"{"message":"entry not found"}"#.to_owned(),
        }),
    ));
    shown.run_steps(3);
    assert_eq!(shown.state().status()["wacz-rows"], "failed");
    shown.get_by_label("読めません: 404 — entry not found");
    // ファイルを替えた後に届いた、前のファイルの答えは、受けない。
    shown.get_by_label("index.cdx").click();
    shown.run_steps(3);
    shown.state_mut().tick(5.0);
    let index = format!("/wacz/{id}/lines?path=indexes%2Findex.cdx&from=0&count=200");
    let old = wacz_asked(shown.state_mut(), Topic::WaczLines, &index);
    shown.get_by_label("datapackage.json").click();
    shown.run_steps(3);
    shown.state_mut().tick(6.0);
    let package = format!("/wacz/{id}/lines?path=datapackage.json&from=0&count=200");
    let new = wacz_asked(shown.state_mut(), Topic::WaczLines, &package);
    shown.state_mut().tell(read_answer(
        Topic::WaczLines,
        old,
        Ok(wacz_lines_json(0, 3, None)),
    ));
    assert_eq!(shown.state().status()["wacz-rows"], "asking");
    shown.state_mut().tell(read_answer(
        Topic::WaczLines,
        new,
        Ok(wacz_lines_json(0, 2, None)),
    ));
    assert_eq!(shown.state().status()["wacz-rows"], "2");
    // 指摘の在るファイルは、見出しに、その指摘を出す。
    shown.get_by_label("index.cdx").click();
    shown.run_steps(3);
    shown.get_by_label("指摘 1");
    shown.get_by_label("cdxj/sorted");
    shown.get_by_label("行が並んでいない");
    // この WACZ に無い名（報告の一覧に無い・在るはずなのに無い）は、そう言って、訊かない。
    for (tail, said) in [
        (
            "/pages%2FextraPages.jsonl",
            "この WACZ に、pages/extraPages.jsonl は在りません",
        ),
        ("/nope.txt:4", "この WACZ に、nope.txt は在りません"),
    ] {
        let mut app = wacz_ready(tail);
        app.tick(2.0);
        assert_eq!(wacz_reads(&mut app), [], "{tail}");
        harness(app).get_by_label(said);
    }
}

#[test]
fn 作り物のデータでは_作り物の_wacz_を出す() {
    let id = archive_key(0);
    let mut app = App::new(
        Lang::Ja,
        &format!("/archive/{id}/indexes%2Findex.cdx.gz:0"),
        "?view=table",
    );
    app.tell(Answer::Health(Ok(
        r#"{"ok":true,"signIn":"off","signedIn":null}"#.to_owned(),
    )));
    // server には、訊かない（検証も、頼まない）。
    app.tick(1.0);
    assert_eq!(app.take_effects(), []);
    assert_eq!(
        (
            app.status()["wacz"].as_str(),
            app.status()["wacz-rows"].as_str()
        ),
        ("6", "200")
    );
    let mut shown = harness(app);
    shown.get_by_label("作り物のデータ（どのアーカイブにも、同じ作り物の WACZ を出す）");
    shown.get_by_label("gzip 展開");
    shown.get_by_label("urlkey");
    // 索引の行から、レコードを開く。
    shown
        .get_by_label("このレコードを開く（archive/data.warc.gz の 300 から 900 B）")
        .click();
    shown.run_steps(3);
    shown.state_mut().tick(2.0);
    shown.run_steps(3);
    shown.get_by_label("レコード · archive/data.warc.gz の 300 から 900 B");
    // WARC の本は、レコードの一覧。絵のレコードは、開くボタンを出さない（作り物には、絵が無い）。
    let warc = format!("/archive/{id}/archive%2Fdata.warc.gz");
    shown.state_mut().open(&warc, "?view=table");
    shown.run_steps(3);
    assert_eq!(shown.state().status()["wacz-rows"], "9");
    shown.get_by_label("節目の絵").click();
    shown.run_steps(3);
    shown.state_mut().tick(5.0);
    shown.run_steps(3);
    shown.get_by_label("（作り物のデータには、絵が無い）");
    assert!(shown.query_by_label("絵を新しいタブで開く").is_none());
    assert!(
        shown
            .state_mut()
            .take_effects()
            .iter()
            .all(|effect| matches!(effect, Effect::Url(_)))
    );
    // 作り物の報告は、検証の画面の覚えに入れない: 検証の画面へ移っても、作り物の報告を、本物のように出さない。
    shown.get_by_label("検証の画面で見る").click();
    shown.run_steps(3);
    let status = shown.state().status();
    assert_eq!(
        (status["screen"].as_str(), status["validation"].as_str()),
        ("check", "asking")
    );
    assert!(
        !shown
            .state_mut()
            .take_effects()
            .iter()
            .any(|effect| matches!(effect, Effect::Validate { .. }))
    );
    shown.get_by_label("検証は、サインインすると頼める（作り物のデータには、報告が無い）");
    assert!(shown.query_by_label_contains("rule").is_none());
    assert!(shown.query_by_label_contains("wacz-validator").is_none());
}

#[test]
fn アーカイブと検証の画面から_wacz_の中身へ移り_検証の頼みは_分け合う() {
    let id = archive_key(0);
    // 検証の画面が、検証を頼んでいる。
    let mut shown = harness(check_open(""));
    assert_eq!(validates(shown.state_mut()), [Profile::Spec]);
    // 検証の画面から、WACZ の中身へ。同じ検証の答えを待っているので、もう 1 度は頼まない。
    shown.get_by_label("WACZ の中身を見る").click();
    shown.run_steps(3);
    let effects = taken(shown.state_mut());
    assert!(effects.contains(&Effect::Visit(format!("/archive/{id}?view=table"))));
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, Effect::Validate { .. }))
    );
    let status = shown.state().status();
    assert_eq!(
        (status["screen"].as_str(), status["wacz"].as_str()),
        ("wacz", "asking")
    );
    // 答えは、両方の画面が受ける。
    shown
        .state_mut()
        .tell(validated(Profile::Spec, Ok(wacz_report_json())));
    shown.run_steps(3);
    let status = shown.state().status();
    assert_eq!(
        (status["wacz"].as_str(), status["validation"].as_str()),
        ("5", "report")
    );
    // WACZ の中身から、検証の画面へ。
    shown.get_by_label("検証の画面で見る").click();
    shown.run_steps(3);
    let effects = taken(shown.state_mut());
    assert!(effects.contains(&Effect::Visit(format!("/check/{id}?view=table"))));
    // 検証の画面から、アーカイブ 1 つの画面へ。そこから、WACZ の中身へ（報告は、覚えているので、頼まない）。
    shown.get_by_label("← アーカイブへ").click();
    shown.run_steps(3);
    shown.state_mut().tell(Answer::Archive {
        id: id.clone(),
        result: Ok(serde_json::json!({ "archive": archive_item(0) }).to_string()),
    });
    shown.run_steps(3);
    taken(shown.state_mut());
    shown.get_by_label("WACZ の中身を見る").click();
    shown.run_steps(3);
    let effects = taken(shown.state_mut());
    assert!(effects.contains(&Effect::Visit(format!("/archive/{id}?view=table"))));
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, Effect::Validate { .. }))
    );
    assert_eq!(shown.state().status()["wacz"], "5");
    // WACZ の中身から、アーカイブへ。
    shown.get_by_label("← アーカイブへ").click();
    shown.run_steps(3);
    assert!(
        taken(shown.state_mut()).contains(&Effect::Visit(format!("/archives/{id}?view=table")))
    );
}

#[test]
fn 検証の指摘の場所から_wacz_の中身の_その行を開く() {
    let id = archive_key(0);
    let mut app = check_open("");
    app.tick(1.0);
    taken(&mut app);
    app.tell(validated(Profile::Spec, Ok(wacz_report_json())));
    let mut shown = harness(app);
    taken(shown.state_mut());
    // 場所（中のファイルと、1 始まりの行）は、WACZ の中身の画面への link。画面の行は、0 始まり。
    shown.get_by_label("indexes/index.cdx:2").click();
    shown.run_steps(3);
    let effects = taken(shown.state_mut());
    let visit = format!("/archive/{id}/indexes%2Findex.cdx:1?view=table");
    assert!(effects.contains(&Effect::Visit(visit)));
    // 報告は、覚えているので、検証は頼まず、その行の窓と、その 1 行を読む。
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, Effect::Validate { .. }))
    );
    let asked: Vec<(Topic, String)> = effects
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Ask(Ask::Read { topic, target, .. }) => Some((topic, target)),
            _ => None,
        })
        .collect();
    assert_eq!(
        asked,
        [
            (
                Topic::WaczLines,
                format!("/wacz/{id}/lines?path=indexes%2Findex.cdx&from=0&count=200")
            ),
            (
                Topic::WaczLine,
                format!("/wacz/{id}/line?path=indexes%2Findex.cdx&n=1")
            ),
        ]
    );
    assert_eq!(shown.state().status()["wacz"], "5");
}

#[test]
fn wacz_の中身は_サインインが切れたら_今の_url_へ戻し_長い_path_は_アーカイブだけに替える() {
    let id = archive_key(0);
    let signed_out_at = |tail: &str| {
        let mut app = wacz_open(tail);
        app.tick(1.0);
        taken(&mut app);
        app.tell(validated(Profile::Spec, Err(signed_out())));
        taken(&mut app)
    };
    // 今の画面（中のファイルと行）へ戻す。
    assert_eq!(
        signed_out_at("/pages%2Fpages.jsonl:12"),
        [Effect::Go(format!(
            "/login?back=%2Farchive%2F{id}%2Fpages%252Fpages.jsonl%3A12%3Fview%3Dtable"
        ))]
    );
    // 戻り先（path と `?…`）は、2,000 字まで。ちょうどなら、そのまま戻す。
    let head = format!("/archive/{id}/");
    let fits = "a".repeat(2000 - head.len() - "?view=table".len());
    assert_eq!(
        signed_out_at(&format!("/{fits}")),
        [Effect::Go(format!(
            "/login?back=%2Farchive%2F{id}%2F{fits}%3Fview%3Dtable"
        ))]
    );
    // 1 字でも越えたら、アーカイブだけを名指す形へ戻す（server は、長い戻り先を捨てて、入口へ戻すので）。
    assert_eq!(
        signed_out_at(&format!("/{fits}a")),
        [Effect::Go(format!(
            "/login?back=%2Farchive%2F{id}%3Fview%3Dtable"
        ))]
    );
}

/// 経緯の答え（段 2 つ・待ち・capture script・console・要求 4 行・節目の絵 1 枚と、残さなかった時点・失敗の時点の絵）。
fn trace_json() -> String {
    let line = |ms: u32, source: &str, level: &str, msg: &str, data: serde_json::Value| serde_json::json!({ "at": "2026-12-01T00:00:10.100Z", "ms": ms, "source": source, "level": level, "msg": msg, "data": data });
    serde_json::json!({
        "page": { "url": "https://example.com/page" },
        "archive": { "id": archive_key(0), "objectKey": "archives/0.wacz" },
        "reason": null,
        "capture": {
            "status": "timeout", "timestamp": "2026-12-01T00:00:14.000Z", "captureProcessingTimeMs": 4000,
            "failureScreenshot": true, "document": { "url": "https://example.com/doc" },
            "errorDetails": { "type": "timeout", "message": "took too long" },
            "settle": { "endedBy": "network-quiet", "waitedMs": 500, "devicePixelRatio": 1, "load": { "atMs": 100 } },
            "random": { "recorded": true, "draws": 1200 },
            "screenshots": [
                { "stage": "after-load", "url": "urn:browserhive:screenshot:after-load:https://example.com/doc", "date": "2026-12-01T00:00:11.500Z", "bytes": 4096 },
                { "stage": "after-capture-scripts", "skipped": "failed" },
            ],
        },
        "log": { "dropped": 0, "lines": [
            line(100, "browserhive", "info", "step navigate", serde_json::json!({ "step": "navigate" })),
            { "at": "x", "ms": 300, "source": "browserhive", "level": "debug", "msg": "settle, dpr=1", "dpr": 1, "data": { "step": "navigate" } },
            line(900, "page", "warn", "console text", serde_json::Value::Null),
            line(1000, "browserhive", "info", "step capture-scripts", serde_json::json!({ "step": "capture-scripts" })),
            line(1100, "browserhive", "debug", "run", serde_json::json!({ "script": "autoscroll", "index": 0 })),
            line(1500, "browserhive", "warn", "done", serde_json::json!({ "script": "autoscroll", "index": 0, "elapsedMs": 400 })),
        ] },
        "trace": { "dropped": 0,
            "counts": { "finished": 1, "redirected": 0, "failed": 1, "pending": 1, "notArchived": 1, "denied": 0, "evicted": 0 },
            "lines": [
                { "ms": 200, "durationMs": 300, "outcome": "finished", "url": "https://example.com/doc", "method": "GET",
                  "startedAt": "2026-12-01T00:00:10.200Z", "timing": { "dnsMs": 10, "waitMs": 100 },
                  "response": { "status": 200, "protocol": "h2" }, "encodedBytes": 1234 },
                { "ms": 150, "outcome": "pending", "url": "https://example.com/slow" },
                { "ms": 600, "durationMs": 900, "outcome": "failed", "url": "https://example.com/x", "error": "net::ERR_FAILED" },
                { "ms": 700, "outcome": "not-archived", "url": "https://example.com/skip" },
            ] },
    })
    .to_string()
}

/// 経緯の画面の、読みの頼み（何の読みか・行き先）。番号は、[`trace_turn`] で引く。
fn trace_reads(app: &mut App) -> Vec<(Topic, u32, String)> {
    reads(app)
        .into_iter()
        .filter(|(topic, _, _)| {
            matches!(
                topic,
                Topic::Trace | Topic::TraceIndex | Topic::TraceIndexLine | Topic::TraceFailure
            )
        })
        .collect()
}

/// 経緯の画面を開き、経緯の答えを渡し、その後の頼み（索引の窓・失敗の時点の絵）を取り出した形。
fn trace_ready(answer: String) -> (App, Vec<(Topic, u32, String)>) {
    let crawl = crawl_key(0);
    let mut app = signed_in_at(&format!("/trace/{crawl}/42"), ME_EDITOR);
    assert_eq!(app.status()["screen"], "trace");
    app.tick(1.0);
    let asked = trace_reads(&mut app);
    assert_eq!(
        asked
            .iter()
            .map(|(topic, _, target)| (*topic, target.as_str()))
            .collect::<Vec<_>>(),
        [(
            Topic::Trace,
            format!("/api/crawls/{crawl}/pages/42/trace").as_str()
        )]
    );
    assert_eq!(app.status()["trace"], "asking");
    app.tell(read_answer(Topic::Trace, asked[0].1, Ok(answer)));
    app.tick(2.0);
    let next = trace_reads(&mut app);
    (app, next)
}

#[test]
fn 経緯は_答えを時間軸に並べ_節目の絵の位置を索引から引き_絵を新しいタブで開く() {
    let (crawl, archive) = (crawl_key(0), archive_key(0));
    let (mut app, asked) = trace_ready(trace_json());
    assert_eq!(app.status()["trace"], "6/4");
    // 絵の項目が在るので、WACZ の索引を読み、失敗の時点の絵も読む。
    let index = format!("/wacz/{archive}/lines?path=indexes%2Findex.cdxj&from=0&count=500");
    let failure = format!("/api/crawls/{crawl}/pages/42/trace/failure-screenshot");
    assert_eq!(
        asked
            .iter()
            .map(|(topic, _, target)| (*topic, target.as_str()))
            .collect::<Vec<_>>(),
        [
            (Topic::TraceIndex, index.as_str()),
            (Topic::TraceFailure, failure.as_str())
        ]
    );
    // 索引の窓: 絵の行は、窓が切った長い行。頭が、絵の鍵に合うので、その行だけを、丸ごと読む。
    let head = "urn:browserhive:screenshot:after-load:https://example.com/doc 20261201000011 ";
    let window = serde_json::json!({ "lines": [
        { "n": 0, "text": "com,example)/ 20261201000010 {}", "binary": false, "bytes": 30, "cut": false },
        { "n": 1, "text": format!("{head}{{\"mime\":\"ima"), "binary": false, "bytes": 9000, "cut": true },
        { "n": 2, "text": "urn:other 2026 {", "binary": false, "bytes": 9000, "cut": true },
    ], "next": 500, "gunzipped": false });
    app.tell(read_answer(
        Topic::TraceIndex,
        asked[0].1,
        Ok(window.to_string()),
    ));
    app.tick(3.0);
    let whole = trace_reads(&mut app);
    assert_eq!(
        whole
            .iter()
            .map(|(topic, _, target)| (*topic, target.as_str()))
            .collect::<Vec<_>>(),
        [(
            Topic::TraceIndexLine,
            format!("/wacz/{archive}/line?path=indexes%2Findex.cdxj&n=1").as_str()
        )]
    );
    let fields = serde_json::json!({ "mime": "image/webp", "filename": "data.warc.gz", "offset": "2000", "length": "4096" });
    let line = serde_json::json!({ "bytes": 9000, "cut": false, "binary": false, "text": format!("{head}{fields}"), "fields": [] });
    app.tell(read_answer(
        Topic::TraceIndexLine,
        whole[0].1,
        Ok(line.to_string()),
    ));
    // 絵が、みな見つかったので、続きの窓は、読まない。
    app.tick(4.0);
    assert_eq!(trace_reads(&mut app), []);
    // 失敗の時点の絵（WebP の頭を持つ byte）。
    let webp = "UklGRgAAAABXRUJQVlA4";
    app.tell(read_answer(
        Topic::TraceFailure,
        asked[1].1,
        Ok(serde_json::json!({ "contentType": "image/webp", "base64": webp }).to_string()),
    ));
    let mut shown = harness(app);
    // 頭: 結末・全体の長さ・止まった段と訳・乱数の記録。
    for said in [
        "TRACE / 00000000 / 42",
        "https://example.com/page",
        "時間切れ",
        "全体 4.00 秒",
        "止まった段 capture-scripts（took too long）",
        "乱数を 1,200 回記録した",
    ] {
        shown.get_by_label(said);
    }
    // 時間軸の図: 行の名と、帯・印（名で引ける）。
    for said in [
        "取り込みの段",
        "待ち",
        "console",
        "navigate（0.10 秒 から 900 ms）",
        "capture-scripts（1.00 秒 から 3.00 秒）",
        "読み込みの後の待ち（0.50 秒・network-quiet で終わった）",
        "load（0.40 秒）",
        "autoscroll（1.10 秒 から 400 ms）",
        "warn（0.90 秒） console text",
        "読み終えた https://example.com/doc（0.20 秒 から 300 ms）",
        "終わらなかった https://example.com/slow（0.15 秒 から。終わりはありません）",
        "失敗した https://example.com/x（0.60 秒 から 900 ms）",
        "残さなかった https://example.com/skip（始まり 0.70 秒）",
        "節目の絵 after-load（1.50 秒）",
    ] {
        shown.get_by_label(said);
    }
    // 節目の絵と、残さなかった時点の理由。要求の数。
    for said in [
        "節目の絵 after-load",
        "4,096 バイト",
        "after-capture-scripts の絵はありません —— 撮れなかった（1 枚 2 秒の内に撮れなかったか、先の 1 枚を諦めた後で試さなかった）",
        "失敗の時点の絵",
        "image/webp · 15 バイト",
        "要求 4",
        "読み終えた 1",
        "終わらなかった 1",
        "失敗した 1",
        "残さなかった 1",
        "ログ 6",
    ] {
        shown.get_by_label(said);
    }
    // 要求の並び: 状態の字（「終わらなかった」「失敗した」「残さなかった」）と、長さの字（「900 ms」「—」）の幅が
    // 違っても、後ろの帯と URL の始まりは、行ごとに揃う。
    let starts: Vec<f32> = ["slow", "x", "skip"]
        .into_iter()
        .map(|name| {
            shown
                .get_by_label(&format!("https://example.com/{name}"))
                .rect()
                .left()
        })
        .collect();
    assert!(
        starts.iter().all(|left| (left - starts[0]).abs() < 0.5),
        "URL の始まりが揃っていない: {starts:?}"
    );
    // 絵は、この画面に出さず、新しいタブで開く。節目の絵は、server の、絵の本文の道。失敗の時点の絵は、byte。
    taken(shown.state_mut());
    shown.get_by_label("絵を新しいタブで開く").click();
    shown.run_steps(3);
    assert_eq!(
        taken(shown.state_mut()),
        [Effect::Open(format!(
            "/wacz/{archive}/record/body?path=archive%2Fdata.warc.gz&offset=2000&length=4096"
        ))]
    );
    shown
        .get_by_label("失敗の時点の絵を新しいタブで開く")
        .click();
    shown.run_steps(3);
    let opened = taken(shown.state_mut());
    let [Effect::OpenBytes { mime, bytes }] = opened.as_slice() else {
        panic!("byte を開く頼みでない: {opened:?}");
    };
    assert_eq!(
        (*mime, bytes.len(), &bytes[..4]),
        ("image/webp", 15, &b"RIFF"[..])
    );
    // 要求を選ぶと、その行の欄を出す（図の印を押しても、選べる）。
    shown.get_by_label("200").click();
    shown.run_steps(3);
    for said in [
        "0.20 秒（取り込みの始まりから）",
        "2026-12-01T00:00:10.200Z（Chromium の時計）",
        "名前を引く 10 ms · 応答を待つ 100 ms · ほか（送り出す前の待ち・BrowserHive が止めていた時間） 190 ms",
        "200 h2",
        "1,234",
    ] {
        shown.get_by_label(said);
    }
    shown
        .get_by_label("失敗した https://example.com/x（0.60 秒 から 900 ms）")
        .click();
    shown.run_steps(3);
    shown.get_by_label("net::ERR_FAILED");
    // 「失敗と終わらなかった物だけ」に絞る。
    shown.get_by_label("失敗と終わらなかった物だけ").click();
    shown.run_steps(3);
    shown.get_by_label("https://example.com/slow");
    assert!(shown.query_by_label("https://example.com/skip").is_none());
    // WACZ の中身へ。
    shown.get_by_label("WACZ の中身を見る").click();
    shown.run_steps(3);
    assert!(
        taken(shown.state_mut()).contains(&Effect::Visit(format!("/archive/{archive}?view=table")))
    );
}

#[test]
fn 経緯を読めない時_絵を引けない時は_訳を言い_開き直すと読み直す() {
    let crawl = crawl_key(0);
    // 取り込みの答えの無いページ: 理由を言う。絵も、失敗の時点の絵も、訊かない。
    let refused = serde_json::json!({ "page": { "url": "https://example.com/page" }, "archive": null,
        "reason": "not-captured", "capture": null, "log": null, "trace": null });
    let (app, asked) = trace_ready(refused.to_string());
    assert_eq!(asked, []);
    let shown = harness(app);
    shown.get_by_label(
        "このページには取り込みの答えがありません（まだ撮っていない・見送った・断られた）",
    );
    shown.get_by_label("WACZ はありません");
    shown.get_by_label("この取り込みにログはありません（BrowserHive v24.0.0 より前の取り込み）。");
    // 訊けなかった時は、capture-ledger の言った訳を出す。開き直すと、読み直す。
    let mut app = signed_in_at(&format!("/trace/{crawl}/42"), ME_EDITOR);
    app.tick(1.0);
    let asked = trace_reads(&mut app);
    app.tell(read_answer(
        Topic::Trace,
        asked[0].1,
        refused_with(404, r#"{"error":"not found"}"#),
    ));
    assert_eq!(app.status()["trace"], "failed");
    app.tick(2.0);
    assert_eq!(trace_reads(&mut app), []);
    let mut shown = harness(app);
    shown.get_by_label("経緯を読めません: 404 — not found");
    shown
        .state_mut()
        .open(&format!("/trace/{crawl}/42"), "?view=table");
    shown.run_steps(3);
    let again = trace_reads(shown.state_mut());
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].0, Topic::Trace);
    // 索引を読めない: 訳を言い、絵の行に、見つからないと出す。失敗の時点の絵は、capture-ledger が、無いと言った。
    let (mut app, asked) = trace_ready(trace_json());
    app.tell(read_answer(
        Topic::TraceIndex,
        asked[0].1,
        refused_with(502, r#"{"error":"validator unreachable"}"#),
    ));
    app.tell(read_answer(
        Topic::TraceFailure,
        asked[1].1,
        refused_with(404, r#"{"error":"not found"}"#),
    ));
    app.tick(3.0);
    assert_eq!(trace_reads(&mut app), []);
    let shown = harness(app);
    shown.get_by_label("WACZ の索引を読めません: 502 — validator unreachable");
    shown.get_by_label("WACZ の索引に、この絵のレコードが見つかりません");
    shown.get_by_label("失敗の時点の絵がありません（capture-ledger が 404 を返しました）");
    assert!(shown.query_by_label("絵を新しいタブで開く").is_none());
    // 索引が長い: 窓 20 個（10,000 行）まで読んで、やめる。
    let (mut app, asked) = trace_ready(trace_json());
    let mut turn = asked[0].1;
    for window in 1..=20_u64 {
        let more = serde_json::json!({ "lines": [], "next": window * 500, "gunzipped": false });
        app.tell(read_answer(Topic::TraceIndex, turn, Ok(more.to_string())));
        app.tick(3.0 + window as f64);
        let next = trace_reads(&mut app);
        if window < 20 {
            assert_eq!(next.len(), 1, "窓 {window}");
            assert!(
                next[0]
                    .2
                    .ends_with(&format!("&from={}&count=500", window * 500))
            );
            turn = next[0].1;
        } else {
            assert_eq!(next, []);
        }
    }
    harness(app).get_by_label("WACZ の索引が 10,000 行を超えたので、残りは読んでいません");
    // WebP でない答えは、出さない。見る権限の無い WACZ（鍵が無い）では、索引を読まない。
    let mut closed: serde_json::Value = serde_json::from_str(&trace_json()).expect("JSON");
    closed["archive"]["objectKey"] = serde_json::Value::Null;
    let (mut app, asked) = trace_ready(closed.to_string());
    assert_eq!(
        asked.iter().map(|(topic, _, _)| *topic).collect::<Vec<_>>(),
        [Topic::TraceFailure]
    );
    app.tell(read_answer(
        Topic::TraceFailure,
        asked[0].1,
        Ok(r#"{"contentType":"image/svg+xml","base64":"PHN2Zy8+"}"#.to_owned()),
    ));
    let shown = harness(app);
    shown.get_by_label("この WACZ を見る許可がありません（絵は WACZ の中のレコードです）");
    shown.get_by_label(
        "失敗の時点の絵を出しません（形式が image/webp ではありません: image/svg+xml）",
    );
    assert!(
        shown
            .query_by_label("失敗の時点の絵を新しいタブで開く")
            .is_none()
    );
}

#[test]
fn 軸の作れない経緯でも_絵を出し_丸ごと読む行が読めなければ_そう言う() {
    let archive = archive_key(0);
    // 時刻の付いたログも、終わった時刻と処理の長さも無い答え（失敗した取り込み）: 図と、要求の並びは、出せない。
    let shot = "urn:browserhive:screenshot:after-load:https://example.com/doc";
    let bare = serde_json::json!({
        "page": { "url": "https://example.com/page" },
        "archive": { "id": archive, "objectKey": "archives/0.wacz" },
        "reason": null,
        "capture": { "status": "failed", "failureScreenshot": true, "screenshots": [
            // 同じ文書の、同じ時点の絵が 2 つ（撮り始めた時刻が違う）。
            { "stage": "after-load", "url": shot, "date": "2026-12-01T00:00:11.500Z", "bytes": 4096 },
            { "stage": "after-load", "url": shot, "date": "2026-12-01T00:00:12.500Z", "bytes": 2048 },
        ] },
        "log": null, "trace": null,
    });
    let (mut app, asked) = trace_ready(bare.to_string());
    assert_eq!(
        asked.iter().map(|(topic, _, _)| *topic).collect::<Vec<_>>(),
        [Topic::TraceIndex, Topic::TraceFailure]
    );
    // 索引の窓: 1 つ目の絵の行は、読める。2 つ目の絵の行は、窓が切った長い行で、丸ごと読む 1 行が、読めない（502）。
    let fields = serde_json::json!({ "mime": "image/webp", "filename": "data.warc.gz", "offset": "2000", "length": "4096" });
    let window = serde_json::json!({ "lines": [
        { "n": 0, "text": format!("{shot} 20261201000011 {fields}"), "binary": false, "bytes": 200, "cut": false },
        { "n": 1, "text": format!("{shot} 20261201000012 {{\"mime\":\"ima"), "binary": false, "bytes": 9000, "cut": true },
    ], "next": 500, "gunzipped": false });
    app.tell(read_answer(
        Topic::TraceIndex,
        asked[0].1,
        Ok(window.to_string()),
    ));
    app.tick(3.0);
    let whole = trace_reads(&mut app);
    assert_eq!(
        whole
            .iter()
            .map(|(topic, _, target)| (*topic, target.as_str()))
            .collect::<Vec<_>>(),
        [(
            Topic::TraceIndexLine,
            format!("/wacz/{archive}/line?path=indexes%2Findex.cdxj&n=1").as_str()
        )]
    );
    app.tell(read_answer(
        Topic::TraceIndexLine,
        whole[0].1,
        refused_with(502, r#"{"error":"validator unreachable"}"#),
    ));
    app.tell(read_answer(
        Topic::TraceFailure,
        asked[1].1,
        Ok(r#"{"contentType":"image/webp","base64":"UklGRgAAAABXRUJQVlA4"}"#.to_owned()),
    ));
    // 読めなかった行の後は、続きの窓へ進まない（その行に在ったかもしれない絵を、「記録が無い」と言わない）。
    app.tick(4.0);
    assert_eq!(trace_reads(&mut app), []);
    let mut shown = harness(app);
    shown.get_by_label("WACZ の索引を読めません: 502 — validator unreachable");
    // 図と、要求の並びは無いが、節目の絵（位置の分かった 1 つ目だけ）と、失敗の時点の絵は、開ける。
    assert!(shown.query_by_label("失敗と終わらなかった物だけ").is_none());
    taken(shown.state_mut());
    shown.get_by_label("絵を新しいタブで開く").click();
    shown.run_steps(3);
    assert_eq!(
        taken(shown.state_mut()),
        [Effect::Open(format!(
            "/wacz/{archive}/record/body?path=archive%2Fdata.warc.gz&offset=2000&length=4096"
        ))]
    );
    shown.get_by_label("WACZ の索引に、この絵のレコードが見つかりません");
    shown
        .get_by_label("失敗の時点の絵を新しいタブで開く")
        .click();
    shown.run_steps(3);
    let opened = taken(shown.state_mut());
    assert!(
        matches!(opened.as_slice(), [Effect::OpenBytes { mime, .. }] if *mime == "image/webp"),
        "byte を開く頼みでない: {opened:?}"
    );
}

#[test]
fn 作り物のデータでは_作り物の経緯を出し_ページの表から_経緯へ移れる() {
    let crawl = crawl_key(0);
    let mut app = App::new(Lang::Ja, &format!("/trace/{crawl}/7"), "?view=table");
    app.tell(Answer::Health(Ok(
        r#"{"ok":true,"signIn":"off","signedIn":null}"#.to_owned(),
    )));
    // server には、訊かない。絵の位置も、作り物の WACZ の索引から引く。
    app.tick(1.0);
    assert_eq!(app.take_effects(), []);
    assert_eq!(app.status()["trace"], "11/9");
    let mut shown = harness(app);
    shown.get_by_label("作り物のデータ（どのページにも、同じ作り物の経緯を出す）");
    shown.get_by_label("撮れた");
    shown.get_by_label("節目の絵 after-load");
    shown.get_by_label("（作り物のデータには、絵が無い）");
    assert!(shown.query_by_label("絵を新しいタブで開く").is_none());
    shown.get_by_label("← クロールへ").click();
    shown.run_steps(3);
    assert!(
        shown
            .state_mut()
            .take_effects()
            .contains(&Effect::Visit(format!("/crawls/{crawl}?view=table")))
    );
    // 本物のクロールの、ページの表: 取り込みを頼んだページの行にだけ、「経緯」の link が出る。
    let mut app = table_live(1);
    app.tick(1.0);
    assert_eq!(plain(taken(&mut app)), opening(0));
    let pages = serde_json::json!({ "pages": [
        { "id": "41", "url": "https://example.com/", "depth": 0, "state": "captured", "taskId": "t1" },
        { "id": "42", "url": "https://example.com/skipped", "depth": 1, "state": "skipped", "reason": "robots" },
    ], "next": null });
    tell_rows(&mut app, 0, Ok(pages.to_string()));
    let crawl = crawl_key(0);
    let mut shown = harness(app);
    taken(shown.state_mut());
    shown.get_by_label("経緯").click();
    shown.run_steps(3);
    assert!(
        taken(shown.state_mut()).contains(&Effect::Visit(format!("/trace/{crawl}/41?view=table")))
    );
    assert_eq!(shown.state().status()["screen"], "trace");
}

/// クロールの詳細の、規則の判断の答え（規則 3 つ・落とした物・robots.txt の束と当たった行・外して撮った物・読んだ結果）。
fn decided_json() -> String {
    let sha = "a".repeat(64);
    serde_json::json!({
        "crawlId": crawl_key(0),
        "rules": [{ "follow": "https://example.com/**" }, { "skip": "**/private/**" }, { "capture": "**.pdf" }],
        "decisions": [
            { "depth": 0, "rule": 1, "action": "follow", "hostname": "example.com", "links": 5, "samples": ["https://example.com/a"] },
            { "depth": 1, "rule": 1, "action": "follow", "hostname": "example.com", "links": 7, "samples": [] },
            { "depth": 1, "rule": 2, "action": "skip", "hostname": "example.com", "links": 3, "samples": ["https://example.com/private/x"] },
            { "depth": 1, "rule": 0, "action": "skip", "hostname": "other.example", "links": 4, "samples": [] },
        ],
        "robots": [{
            "hostname": "example.com", "pages": 6, "limited": 2, "samples": ["https://example.com/admin/"],
            "lines": [{
                "line": 4, "rule": "Disallow: /admin/", "groupLine": 1, "agents": "User-agent: *\nUser-agent: bot",
                "token": "*", "bodySha256": sha, "pages": 6, "samples": ["https://example.com/admin/1"],
            }],
        }],
        "robotsOverridden": [{ "exemptionId": "7", "hostname": "example.com", "pages": 2, "failed": 1, "samples": [], "lines": [] }],
        "robotsFetches": [
            { "depth": 0, "hostname": "example.com", "origin": "https://example.com", "outcome": "fetched", "httpStatus": 200,
              "fetchedAt": "2026-12-01T00:00:00.000Z", "userAgent": "ua", "token": "*", "bodySha256": sha, "bodyBytes": 60, "truncated": false },
            { "depth": 1, "hostname": "other.example", "origin": "https://other.example", "outcome": "server-error", "httpStatus": 503,
              "fetchedAt": null, "userAgent": "ua", "token": "*", "bodySha256": null, "bodyBytes": null, "truncated": null },
        ],
    })
    .to_string()
}

#[test]
fn 同じ本文の_robots_txt_は_押した読みの物として開き_戻ると判断を読み直す() {
    let crawl = crawl_key(0);
    let sha = "a".repeat(64);
    // 同じ本文（sha256）を、別の段の、別のホストも読んでいる。本文は、数百行。
    let mut decided: serde_json::Value = serde_json::from_str(&decided_json()).expect("JSON");
    decided["robotsFetches"][1] = serde_json::json!({
        "depth": 1, "hostname": "other.example", "origin": "https://other.example", "outcome": "fetched", "httpStatus": 200,
        "fetchedAt": "2026-12-02T03:04:00.000Z", "userAgent": "ua", "token": "bot", "bodySha256": sha, "bodyBytes": 60, "truncated": false,
    });
    decided["robots"][0]["lines"][0]["line"] = 300.into();
    decided["robots"][0]["lines"][0]["groupLine"] = 1.into();
    let mut app = table_live(1);
    app.tick(1.0);
    taken(&mut app);
    tell_crawl(&mut app, 0, Ok(detail_json(0)));
    tell_rows(&mut app, 0, Ok(rows_json(0, 3, None)));
    let mut shown = harness(app);
    shown.get_by_label("規則と robots.txt").click();
    shown.run_steps(3);
    let asked = decided_reads(shown.state_mut());
    shown.state_mut().tell(read_answer(
        Topic::Decided,
        asked[0].1,
        Ok(decided.to_string()),
    ));
    shown.run_steps(3);
    // 2 つ目の読みの「全文」: 頭の 1 行は、押した読み（段 1 の other.example）の物。
    press(&mut shown, "段 1 other.example の全文");
    let asked = decided_reads(shown.state_mut());
    assert_eq!(asked.len(), 1);
    let mut body = String::from("User-agent: *\n");
    for n in 2..300 {
        body.push_str(&format!("Disallow: /p{n}/\n"));
    }
    body.push_str("Disallow: /admin/\nSitemap: https://example.com/sitemap.xml\n");
    shown
        .state_mut()
        .tell(read_answer(Topic::RobotsTxt, asked[0].1, Ok(body)));
    shown.run_steps(3);
    shown.get_by_label(
        "https://other.example/robots.txt — 段 1・12-02 03:04Z に取った・HTTP 200・照らした名 bot",
    );
    // 本文は、見えている行だけを組む（頭の行は在り、終わりの行は、まだ無い）。
    shown.get_by_label("Disallow: /p2/");
    assert!(shown.query_by_label("Disallow: /p299/").is_none());
    // 1 つ目の読みの「全文」: 同じ本文なので、読み直さない。頭の 1 行だけが、替わる。
    press(&mut shown, "段 0 example.com の全文");
    assert_eq!(decided_reads(shown.state_mut()), []);
    shown.get_by_label(
        "https://example.com/robots.txt — 段 0・12-01 00:00Z に取った・HTTP 200・照らした名 *",
    );
    // 当たった行から開く: 当たった行（300 行目）まで、巻く。
    press(&mut shown, "robots.txt を開く");
    assert_eq!(decided_reads(shown.state_mut()), []);
    shown.get_by_label("この URL はこの行で断られた");
    assert!(shown.query_by_label("Disallow: /p2/").is_none());
    // 欄を開いたまま、ほかの画面へ移って、クロールの画面へ戻る: 判断を、読み直す（前に読めた物は、出したまま）。
    shown.state_mut().open("/archives", "?view=table");
    shown.run_steps(3);
    assert_eq!(decided_reads(shown.state_mut()), []);
    shown.state_mut().open("/crawls", "?view=table");
    shown.run_steps(3);
    let again = decided_reads(shown.state_mut());
    assert_eq!(
        again
            .iter()
            .map(|(topic, _, target)| (*topic, target.as_str()))
            .collect::<Vec<_>>(),
        [(
            Topic::Decided,
            format!("/api/crawls/{crawl}/decisions").as_str()
        )]
    );
    shown.get_by_label("規則 2");
}

/// 部品まで巻いてから、押す（巻く枠の外に在る部品は、押しても届かない）。
fn press(shown: &mut Harness<'static, App>, label: &str) {
    shown.get_by_label(label).scroll_to_me();
    shown.run_steps(3);
    shown.get_by_label(label).click();
    shown.run_steps(3);
}

/// 積んだ頼みのうち、「規則と robots.txt」の読み（何の読みか・番号・行き先）。
fn decided_reads(app: &mut App) -> Vec<(Topic, u32, String)> {
    reads(app)
        .into_iter()
        .filter(|(topic, _, _)| matches!(topic, Topic::Decided | Topic::RobotsTxt))
        .collect()
}

#[test]
fn クロールの詳細は_規則と_robots_の判断を出し_撮った時の_robots_txt_を開ける() {
    let crawl = crawl_key(0);
    let mut app = table_live(1);
    app.tick(1.0);
    taken(&mut app);
    tell_crawl(&mut app, 0, Ok(detail_json(0)));
    tell_rows(&mut app, 0, Ok(rows_json(0, 3, None)));
    let mut shown = harness(app);
    // 欄を開くまでは、訊かない。
    assert_eq!(decided_reads(shown.state_mut()), []);
    shown.get_by_label("規則と robots.txt").click();
    shown.run_steps(3);
    let asked = decided_reads(shown.state_mut());
    assert_eq!(
        asked
            .iter()
            .map(|(topic, _, target)| (*topic, target.as_str()))
            .collect::<Vec<_>>(),
        [(
            Topic::Decided,
            format!("/api/crawls/{crawl}/decisions").as_str()
        )]
    );
    assert_eq!(shown.state().status()["decided"], "asking");
    shown
        .state_mut()
        .tell(read_answer(Topic::Decided, asked[0].1, Ok(decided_json())));
    shown.run_steps(3);
    assert_eq!(shown.state().status()["decided"], "4");
    // 規則ごとの数（段を跨いで足す。当たらない規則に、印）・落とした物・外して撮った物・読んだ結果。
    for said in [
        "規則ごと（別々の URL を段ごとに数えて足した数）",
        "1. 撮って辿る",
        "12 本",
        "3. 撮るだけ",
        "当たっていません",
        "どれにも当たらない（落とす）",
        "落とした物（規則と robots.txt・ホスト名ごと）",
        "規則 2",
        "どれにも当たらない",
        "うち上限で止まった 2",
        "4 行目 Disallow: /admin/（組 1 行目 User-agent: * / User-agent: bot・照らした名 *）",
        "robots.txt を例外で外して撮った物（例外・ホスト名ごと）",
        "例外 #7",
        "撮れなかった 1",
        "robots.txt を読んだ結果（段・ホストごと）",
        "取れた（200）",
        "規則のとおり",
        "読めなかった（HTTP 503）",
        "制限なしとして撮った",
    ] {
        shown.get_by_label(said);
    }
    // 当たった行から、撮った時の robots.txt を開く。当たった行と、組の行に、印。段は、出さない。
    press(&mut shown, "robots.txt を開く");
    let asked = decided_reads(shown.state_mut());
    assert_eq!(
        asked
            .iter()
            .map(|(topic, _, target)| (*topic, target.as_str()))
            .collect::<Vec<_>>(),
        [(
            Topic::RobotsTxt,
            format!("/api/crawls/{crawl}/robots-txt/{}", "a".repeat(64)).as_str()
        )]
    );
    shown.state_mut().tell(read_answer(
        Topic::RobotsTxt,
        asked[0].1,
        Ok("User-agent: *\nUser-agent: bot\nCrawl-delay: 1\nDisallow: /admin/\n".to_owned()),
    ));
    shown.run_steps(3);
    shown.get_by_label(
        "https://example.com/robots.txt — 12-01 00:00Z に取った・HTTP 200・照らした名 *",
    );
    shown.get_by_label("Disallow: /admin/");
    shown.get_by_label("この URL はこの行で断られた");
    shown.get_by_label("Crawl-delay: 1");
    // 全文: 同じ本文なので、読み直さない。印は付けず、段を出す。
    press(&mut shown, "段 0 example.com の全文");
    assert_eq!(decided_reads(shown.state_mut()), []);
    shown.get_by_label(
        "https://example.com/robots.txt — 段 0・12-01 00:00Z に取った・HTTP 200・照らした名 *",
    );
    assert!(
        shown
            .query_by_label("この URL はこの行で断られた")
            .is_none()
    );
    press(&mut shown, "robots.txt を閉じる");
    assert!(shown.query_by_label("Crawl-delay: 1").is_none());
    // 「読み直す」: 読めなかった時は、訳を言い、前に読めた物を、残す。
    press(&mut shown, "読み直す");
    let asked = decided_reads(shown.state_mut());
    assert_eq!(asked.len(), 1);
    shown.state_mut().tell(read_answer(
        Topic::Decided,
        asked[0].1,
        refused_with(404, r#"{"error":"not found"}"#),
    ));
    shown.run_steps(3);
    shown.get_by_label("規則の判断を読めません: 404 — not found");
    shown.get_by_label("規則 2");
    // 例外の番号から、例外の画面へ。
    taken(shown.state_mut());
    press(&mut shown, "例外 #7");
    assert!(
        taken(shown.state_mut()).contains(&Effect::Visit("/exemptions/7?view=table".to_owned()))
    );
}

#[test]
fn クロールの様子は_段の送り直しを言い_1_つの_wacz_に包んで落とせる() {
    // 一覧の答えに、合本のバージョンと、WACZ の本数を載せる。
    let open = |wacz: u32| {
        let mut list: serde_json::Value = serde_json::from_str(&crawls_json(1)).expect("JSON");
        list["crawls"][0]["replayBundle"] =
            serde_json::json!({ "key": "replay/a.json", "rev": 12 });
        list["crawls"][0]["waczCount"] = wacz.into();
        let mut app = App::new(Lang::Ja, "/crawls", "?view=table");
        app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
        app.tell(Answer::Crawls(Ok(list.to_string())));
        taken(&mut app);
        app.tick(1.0);
        taken(&mut app);
        app
    };
    let mut app = open(120);
    // 詳細の答えに、いちばん新しい段を、Windmill に投げた様子。
    let mut detail: serde_json::Value = serde_json::from_str(&detail_json(0)).expect("JSON");
    detail["dispatch"] = serde_json::json!({ "depth": 2, "attempts": 3, "state": "abandoned", "lastError": "503 from windmill" });
    tell_crawl(&mut app, 0, Ok(detail.to_string()));
    tell_rows(&mut app, 0, Ok(rows_json(0, 1, None)));
    let mut shown = harness(app);
    shown.get_by_label(
        "段 2 を Windmill に渡せず諦めた（3 回送った）。最後の誤り: 503 from windmill",
    );
    // 100 本を越えるクロールは、開くのに時間がかかる、と添える。押すと、今のバージョンを名指して、新しいタブで落とす。
    taken(shown.state_mut());
    shown
        .get_by_label("1 つの WACZ に包んで落とす（開くのに時間がかかる）")
        .click();
    shown.run_steps(3);
    assert!(taken(shown.state_mut()).contains(&Effect::Open(format!(
        "/api/crawls/{}/replay-bundle/wacz?rev=12",
        crawl_key(0)
    ))));
    // 上限（300 本）を越えるクロールには、link の代わりに、訳を出す。
    let shown = harness(open(301));
    shown.get_by_label("1 つの WACZ: 301 本で落とせない（上限 300 本）");
    assert!(shown.query_by_label_contains("包んで落とす").is_none());
    // 100 本までは、添えない。合本の無いクロールには、出さない。送り直しの無い段には、何も言わない。
    harness(open(100)).get_by_label("1 つの WACZ に包んで落とす");
    let mut app = table_live(1);
    app.tick(1.0);
    tell_crawl(&mut app, 0, Ok(detail_json(0)));
    let shown = harness(app);
    assert!(shown.query_by_label_contains("包んで落とす").is_none());
    assert!(shown.query_by_label_contains("Windmill").is_none());
}

#[test]
fn ページの表の_ログの数から_経緯のログを_絞って開く() {
    let crawl = crawl_key(0);
    let mut app = table_live(1);
    app.tick(1.0);
    taken(&mut app);
    let pages = serde_json::json!({ "pages": [
        { "id": "41", "url": "https://example.com/", "depth": 0, "state": "captured", "taskId": "t1", "logCounts": { "warn": 2, "error": 1 } },
        { "id": "42", "url": "https://example.com/b", "depth": 1, "state": "captured", "logCounts": { "warn": 1, "error": 0 } },
    ], "next": null });
    tell_rows(&mut app, 0, Ok(pages.to_string()));
    let mut shown = harness(app);
    taken(shown.state_mut());
    // 取り込みを頼んでいないページ（経緯を持たない）の数は、link にしない。
    shown.get_by_label("error 0 · warn 1").click();
    shown.run_steps(3);
    assert_ne!(shown.state().status()["screen"], "trace");
    // 数を押すと、そのページの経緯へ移る。
    shown.get_by_label("error 1 · warn 2").click();
    shown.run_steps(3);
    // 描く回が、その場で、経緯も訊く（URL を進める頼みと、読みの頼みが、同じ束に在る）。
    let effects = taken(shown.state_mut());
    assert!(effects.contains(&Effect::Visit(format!("/trace/{crawl}/41?view=table"))));
    let turn = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::Ask(Ask::Read {
                topic: Topic::Trace,
                turn,
                ..
            }) => Some(*turn),
            _ => None,
        })
        .expect("経緯を訊いている");
    shown
        .state_mut()
        .tell(read_answer(Topic::Trace, turn, Ok(trace_json())));
    shown.run_steps(3);
    // ログは、気を付ける行と、誤りの行だけに絞ってある（段に入った info の行は、出ない）。
    shown.get_by_label("ログ 6");
    assert!(shown.query_by_label_contains("step navigate").is_none());
    assert!(shown.query_all_by_label_contains("console text").count() >= 2);
    // 「経緯」の link から移った時は、絞らない。
    let mut app = table_live(1);
    app.tick(1.0);
    taken(&mut app);
    tell_rows(&mut app, 0, Ok(pages.to_string()));
    let mut shown = harness(app);
    shown.get_by_label("経緯").click();
    shown.run_steps(3);
    shown.state_mut().tick(2.0);
    let asked = trace_reads(shown.state_mut());
    let Some((_, turn, _)) = asked.iter().find(|(topic, _, _)| *topic == Topic::Trace) else {
        panic!("経緯を訊いていない: {asked:?}");
    };
    shown
        .state_mut()
        .tell(read_answer(Topic::Trace, *turn, Ok(trace_json())));
    shown.run_steps(3);
    assert!(shown.query_by_label_contains("step navigate").is_some());
}

/// 「新しいクロール」が読む、登録済みの capture scripts の一覧の答え（既定で走る物・サイト用・既定では走らない物）。
fn run_scripts_json() -> String {
    let script = |id: &str, version: u32, sites: serde_json::Value, enabled: bool| {
        serde_json::json!({ "id": id, "version": version, "phase": "behavior", "sha256": "ab12", "sites": sites,
            "params": [], "archive": "source", "enabled": enabled, "category": null })
    };
    let mut lazy = script("lazy-media", 3, serde_json::json!([]), false);
    lazy["params"] = serde_json::json!([
        { "name": "query", "kind": "variable", "required": true, "summary": "探す語" },
        { "name": "token", "kind": "secret", "archive": "keep" },
    ]);
    serde_json::json!({ "scripts": [
        script("autoscroll", 2, serde_json::json!([]), true),
        script("consent-banner", 1, serde_json::json!(["shop.example.com"]), true),
        lazy,
    ] })
    .to_string()
}

/// 積んだ頼みのうち、「新しいクロール」の、走らせるものの欄の読み（何の読みか・番号・行き先）。
fn run_reads(app: &mut App) -> Vec<(Topic, u32, String)> {
    reads(app)
        .into_iter()
        .filter(|(topic, _, _)| matches!(topic, Topic::RunScripts | Topic::RunBack))
        .collect()
}

/// 積んだ頼みのうち、書きかけの TypeScript の確かめ（番号・行き先・本文）。
fn run_checks(app: &mut App) -> Vec<(u32, String, String)> {
    writes(app)
        .into_iter()
        .filter(|(topic, _, _, _)| *topic == Topic::RunCheck)
        .map(|(_, turn, target, body)| (turn, target, body))
        .collect()
}

/// 「新しいクロール」を開き、capture scripts の一覧を読んだ形（始めてよい人）。
fn run_ready() -> App {
    let mut app = ready_to_start();
    app.tick(1.0);
    let asked = run_reads(&mut app);
    assert_eq!(
        asked
            .iter()
            .map(|(topic, _, target)| (*topic, target.as_str()))
            .collect::<Vec<_>>(),
        [(Topic::RunScripts, "/api/capture-scripts")]
    );
    assert_eq!(app.status()["run"], "asking/idle");
    app.tell(read_answer(
        Topic::RunScripts,
        asked[0].1,
        Ok(run_scripts_json()),
    ));
    assert_eq!(app.status()["run"], "3/idle");
    app
}

/// このクロール専用の script の欄に、TypeScript を書く。
fn write_inline(app: &mut App, source: &str) {
    let mut run = app.run_form().clone();
    run.inline.source = source.to_owned();
    app.fill_run(run);
}

#[test]
fn 走らせるものは_既定のままなら送らず_選びと順と値を替えると_走る順で送る() {
    // 既定のまま: scripts を送らない（capture-ledger が、起点から、同じ顔ぶれを選ぶ）。
    let mut app = run_ready();
    app.fill(form_of("https://shop.example.com/", false));
    app.press_start();
    assert_eq!(
        starts(&mut app)[0].0,
        r#"{"maxDepth":0,"seeds":["https://shop.example.com/"]}"#
    );

    let mut app = run_ready();
    app.fill(form_of("https://shop.example.com/", false));
    let mut shown = harness(app);
    // 畳んだ見出しが、走る本数を言う。開くと、走る列（番号の順）と、選ぶ列。起点に合ったサイト用の物は、印つきで入る。
    press(
        &mut shown,
        "Capture scripts と TypeScript — 既定のまま・2 本が走る",
    );
    for said in [
        "1. autoscroll",
        "2. consent-banner",
        "起点で足した",
        "既定では走らない",
        "shop.example.com 用",
    ] {
        shown.get_by_label(said);
    }
    assert!(shown.query_by_label("クロールごとの値").is_none());
    // 既定では走らない物を選ぶ: 走る列に入り、宣言した変数の欄と、シークレットの名が出る。
    press(&mut shown, "lazy-media v3");
    for said in [
        "3. lazy-media",
        "クロールごとの値",
        "探す語",
        "使うシークレット:",
        "token",
        "WARC に残す（keep）",
    ] {
        shown.get_by_label(said);
    }
    // 順を動かす: lazy-media を、先頭へ。
    press(&mut shown, "lazy-media を上へ移す");
    press(&mut shown, "lazy-media を上へ移す");
    shown.get_by_label("1. lazy-media");
    shown.get_by_label("3. consent-banner");
    shown.get_by_label("Capture scripts と TypeScript — 3 本が走る（既定から替えた）");
    // 値を書いて、始める: 走る順のとおりに名指し、値の在る変数だけを送る。
    let mut run = shown.state().run_form().clone();
    run.values.insert("query".to_owned(), "語".to_owned());
    run.values.insert("gone".to_owned(), "x".to_owned());
    shown.state_mut().fill_run(run);
    taken(shown.state_mut());
    press(&mut shown, "クロールを始める");
    assert_eq!(
        starts(shown.state_mut())[0].0,
        r#"{"maxDepth":0,"scripts":[{"catalog":"lazy-media"},{"catalog":"autoscroll"},{"catalog":"consent-banner"}],"seeds":["https://shop.example.com/"],"variables":{"query":"語"}}"#
    );
}

#[test]
fn 書きかけの_typescript_は_欄が止まってから確かめ_走らせるのは_1_本で_古い答えは捨てる() {
    let mut app = run_ready();
    write_inline(&mut app, "const a = 1;");
    // 欄が替わった: 止まるのを、0.8 秒待つ。待つ間は、送らない。
    app.tick(2.0);
    assert_eq!(run_checks(&mut app), []);
    assert_eq!(app.status()["run"], "3/checking");
    app.tick(2.5);
    assert_eq!(run_checks(&mut app), []);
    app.tick(2.9);
    let first = run_checks(&mut app);
    assert_eq!(
        first
            .iter()
            .map(|(_, target, body)| (target.as_str(), body.as_str()))
            .collect::<Vec<_>>(),
        [(
            "/api/capture-scripts/check",
            r#"{"phase":"behavior","source":"const a = 1;"}"#
        )]
    );
    // 答えを待つ間に、欄を替える: 走らせるのは 1 本だけなので、次は、まだ送らない。
    write_inline(&mut app, "const a = 2;");
    app.tick(3.0);
    app.tick(4.5);
    assert_eq!(run_checks(&mut app), []);
    // 前の答えが届く: 前の TypeScript の物なので、捨てる。今の欄の確かめを、送る。
    app.tell(wrote(
        Topic::RunCheck,
        first[0].0,
        Ok(r#"{"params":[{"name":"old","kind":"variable"}],"diagnostics":[]}"#.to_owned()),
    ));
    assert_eq!(app.status()["run-declared"], "");
    app.tick(4.6);
    let second = run_checks(&mut app);
    assert_eq!(second.len(), 1);
    assert_eq!(
        second[0].2,
        r#"{"phase":"behavior","source":"const a = 2;"}"#
    );
    // 同じ答えが 2 度届いても、古い番号の答えは、受けない。
    app.tell(wrote(
        Topic::RunCheck,
        first[0].0,
        Ok(r#"{"params":[{"name":"old","kind":"variable"}],"diagnostics":[]}"#.to_owned()),
    ));
    assert_eq!(app.status()["run-declared"], "");
    // 今の欄の答え: 宣言した変数が、欄に出る。欄が出ない訳（BH0002）は、言う。ふつうの型の誤りは、言わない。
    app.tell(wrote(
        Topic::RunCheck,
        second[0].0,
        Ok(r#"{"params":[{"name":"depth","kind":"variable","required":true,"summary":"辿る深さ"}],
            "diagnostics":[{"code":"TS2304","message":"Cannot find name"},{"code":"BH0002","message":"cannot read defineParams"}]}"#
            .to_owned()),
    ));
    assert_eq!(app.status()["run"], "3/idle");
    assert_eq!(app.status()["run-declared"], "depth");
    // 始める: このクロール専用の script は、走る順の位置（動かす前は、先頭）に。宣言した変数の値を、送る。
    let mut run = app.run_form().clone();
    run.inline.name = " probe ".to_owned();
    run.values.insert("depth".to_owned(), "2".to_owned());
    app.fill_run(run);
    app.fill(form_of("https://example.com/", false));
    app.press_start();
    assert_eq!(
        starts(&mut app)[0].0,
        r#"{"maxDepth":0,"scripts":[{"inline":{"name":"probe","phase":"behavior","source":"const a = 2;"}},{"catalog":"autoscroll"}],"seeds":["https://example.com/"],"variables":{"depth":"2"}}"#
    );
    let mut shown = harness(app);
    press(
        &mut shown,
        "Capture scripts と TypeScript — 2 本が走る（既定から替えた）・このクロール専用の script あり",
    );
    for said in [
        "1. このクロール専用の script",
        "2. autoscroll",
        "BH0002: cannot read defineParams",
        "辿る深さ",
        "1 行 · 本文 181 バイト · 上限の 0%",
    ] {
        shown.get_by_label(said);
    }
    assert!(shown.query_by_label_contains("TS2304").is_none());
}

#[test]
fn 書きかけの確かめを訊けない時は_訳を言い_欄を空にすると_訊かずに_前の答えを消す() {
    let mut app = run_ready();
    write_inline(&mut app, "const a = 1;");
    app.tick(2.0);
    app.tick(2.9);
    let asked = run_checks(&mut app);
    app.tell(wrote(
        Topic::RunCheck,
        asked[0].0,
        Ok(r#"{"params":[{"name":"depth","kind":"variable"}],"diagnostics":[]}"#.to_owned()),
    ));
    assert_eq!(app.status()["run-declared"], "depth");
    // 遷移の前に替える: 本文が替わるので、確かめ直す。訊けない時は、訳を言い、前の宣言は、消す。
    let mut run = app.run_form().clone();
    run.inline.preload = true;
    app.fill_run(run);
    app.tick(10.0);
    app.tick(10.9);
    let asked = run_checks(&mut app);
    assert_eq!(asked[0].2, r#"{"phase":"preload","source":"const a = 1;"}"#);
    app.tell(wrote(
        Topic::RunCheck,
        asked[0].0,
        refused_with(503, r#"{"error":"ts-compile unreachable"}"#),
    ));
    assert_eq!(app.status()["run"], "3/failed");
    assert_eq!(app.status()["run-declared"], "");
    // 遷移の前に走る物は、走る順には入らない（送る時は、先頭）。
    let mut shown = harness(app);
    press(
        &mut shown,
        "Capture scripts と TypeScript — 1 本が走る（既定から替えた）・このクロール専用の script あり",
    );
    shown.get_by_label("宣言を確かめられません（503 — ts-compile unreachable）");
    shown.get_by_label("1. autoscroll");
    // 欄を空にする: 訊かない。訳も、消す。
    write_inline(shown.state_mut(), " \n");
    shown.state_mut().tick(20.0);
    shown.state_mut().tick(21.0);
    assert_eq!(run_checks(shown.state_mut()), []);
    assert_eq!(shown.state().status()["run"], "3/idle");
    shown.run_steps(3);
    assert!(
        shown
            .query_by_label_contains("宣言を確かめられません")
            .is_none()
    );
}

/// 「新しいクロール」の、TypeScript の欄（字の欄は、起点・User-Agent・TypeScript の順）。
fn typescript_field<'a>(shown: &'a Harness<'static, App>) -> egui_kittest::Node<'a> {
    shown
        .get_all_by_role(egui::accesskit::Role::MultilineTextInput)
        .nth(2)
        .expect("TypeScript の欄")
}

#[test]
fn 欄を描いた回のうちに_書きかけの確かめを頼む時を決める() {
    // 描く回は、時計を先に進めてから、欄を描く。その回に打った字は、次の回まで、時計に見えない。描いた直後に、
    // 確かめを頼む時を決める（決めないと、書き終えて手を止めた人には、確かめが始まらない）。
    let mut shown = harness(run_ready());
    press(
        &mut shown,
        "Capture scripts と TypeScript — 既定のまま・1 本が走る",
    );
    assert_eq!(shown.state().status()["run"], "3/idle");
    typescript_field(&shown).scroll_to_me();
    shown.run_steps(3);
    typescript_field(&shown).focus();
    shown.run_steps(2);
    typescript_field(&shown).type_text("const a = 1;");
    // 字を受けた、その 1 回のうちに。
    shown.run_steps(1);
    assert_eq!(shown.state().run_form().inline.source, "const a = 1;");
    assert_eq!(shown.state().status()["run"], "3/checking");
}

#[test]
fn 上限を越えた本文は_始められない() {
    let mut app = run_ready();
    app.fill(form_of("https://example.com/", false));
    // 書く道の上限は、/healthz の writeLimit（1 MiB）。
    write_inline(&mut app, &"x".repeat(1_048_577));
    app.press_start();
    assert_eq!(starts(&mut app), []);
    let mut app = run_ready();
    app.fill(form_of("https://example.com/", false));
    write_inline(&mut app, &"x".repeat(1_048_577));
    let mut shown = harness(app);
    // 畳んでいても、越えた事を言う。押しても、送らない。
    shown.get_by_label("本文が上限（1,048,576 バイト）を 139 バイト超えています。始められません");
    taken(shown.state_mut());
    press(&mut shown, "クロールを始める");
    assert_eq!(starts(shown.state_mut()), []);
}

#[test]
fn 一覧を読めていない間は_このクロール専用の_script_を入れて_始めさせない() {
    let unread = "登録済みの capture scripts の一覧を読めていないので、このクロール専用の script を入れては始められません（一覧が無いまま送ると、既定の capture scripts が外れます）。一覧を読み直すか、TypeScript の欄を空にしてください";
    // 一覧の答えが、まだ無い: 書いた 1 本だけの並びを送ると、既定の capture scripts が、黙って外れる。始めない。
    let mut app = ready_to_start();
    app.tick(1.0);
    let asked = run_reads(&mut app);
    app.fill(form_of("https://example.com/", false));
    write_inline(&mut app, "const a = 1;");
    app.press_start();
    assert_eq!(starts(&mut app), []);
    // 「定期にする」も、作らない（狭い顔ぶれが、予定に残り続ける）。
    app.make_schedule("nightly", "0 4 * * *");
    assert_eq!(
        writes(&mut app)
            .iter()
            .filter(|(topic, _, _, _)| *topic == Topic::ScheduleCreate)
            .count(),
        0
    );
    // 一覧を読めなかった時も、同じ。訳は、欄を畳んでいても、出る。
    app.tell(read_answer(
        Topic::RunScripts,
        asked[0].1,
        refused_with(503, r#"{"error":"down"}"#),
    ));
    app.press_start();
    assert_eq!(starts(&mut app), []);
    let mut shown = harness(app);
    // 訳は 3 か所: 欄の上（止めている間、ずっと）・「クロールを始める」の答え・「定期にする」の答え。
    assert_eq!(shown.get_all_by_label(unread).count(), 3);
    // 書いていなければ、止めない（scripts を送らないので、capture-ledger が、既定の顔ぶれを選ぶ）: 欄の上の訳が、消える。
    write_inline(shown.state_mut(), "");
    shown.run_steps(3);
    assert_eq!(shown.get_all_by_label(unread).count(), 2);
    // 一覧を読み直して、読めたら、書いた script を入れて、始められる。
    write_inline(shown.state_mut(), "const a = 1;");
    shown.run_steps(3);
    assert_eq!(shown.get_all_by_label(unread).count(), 3);
    press(
        &mut shown,
        "Capture scripts と TypeScript — 1 本が走る（既定から替えた）・このクロール専用の script あり",
    );
    taken(shown.state_mut());
    press(&mut shown, "一覧を読み直す");
    let again = run_reads(shown.state_mut());
    assert_eq!(again.len(), 1);
    shown.state_mut().tell(read_answer(
        Topic::RunScripts,
        again[0].1,
        Ok(run_scripts_json()),
    ));
    shown.run_steps(3);
    assert_eq!(shown.get_all_by_label(unread).count(), 2);
    taken(shown.state_mut());
    shown.state_mut().press_start();
    assert_eq!(
        starts(shown.state_mut())[0].0,
        r#"{"maxDepth":0,"scripts":[{"inline":{"name":"","phase":"behavior","source":"const a = 1;"}},{"catalog":"autoscroll"}],"seeds":["https://example.com/"]}"#
    );
}

#[test]
fn 定期にするも_上限を越えた本文は_送らない() {
    let mut app = run_ready();
    app.fill(form_of("https://example.com/", false));
    write_inline(&mut app, &"x".repeat(1_048_577));
    app.make_schedule("nightly", "0 4 * * *");
    assert_eq!(
        writes(&mut app)
            .iter()
            .filter(|(topic, _, _, _)| *topic == Topic::ScheduleCreate)
            .count(),
        0
    );
    // ボタンも、押せない（押しても、送らない）。
    let mut shown = harness(app);
    taken(shown.state_mut());
    press(&mut shown, "この中身で、定期にする");
    assert_eq!(
        writes(shown.state_mut())
            .iter()
            .filter(|(topic, _, _, _)| *topic == Topic::ScheduleCreate)
            .count(),
        0
    );
    // 本文そのもの（上限まで、あと 10 バイト）は上限の内でも、名と cron を足すと越える時は、送る所で止めて、訳を言う。
    let mut app = run_ready();
    app.fill(form_of("https://example.com/", false));
    write_inline(&mut app, &"x".repeat(1_048_428));
    app.press_start();
    assert_eq!(starts(&mut app).len(), 1);
    let mut app = run_ready();
    app.fill(form_of("https://example.com/", false));
    write_inline(&mut app, &"x".repeat(1_048_428));
    app.make_schedule("nightly", "0 4 * * *");
    assert_eq!(
        writes(&mut app)
            .iter()
            .filter(|(topic, _, _, _)| *topic == Topic::ScheduleCreate)
            .count(),
        0
    );
    assert!(
        harness(app)
            .query_by_label_contains("バイト超えています。始められません")
            .is_some()
    );
}

/// 下敷きにするバージョンの答え（設定を読む行・遷移の前・アーカイブに残さないバージョン・サイト用）。
fn template_json() -> String {
    serde_json::json!({
        "id": "autoscroll", "version": 2, "phase": "preload",
        "source": "// scroll\nconst step = __bh.opts[\"autoscroll\"].step;\nwindow.scrollBy(0, step);\n",
        "bytes": 80, "sha256": "c9956819ffea11", "createdAt": "2026-10-14T03:00:00.000Z",
        "archive": "digest", "options": {}, "sites": ["shop.example.com"], "enabled": true,
    })
    .to_string()
}

#[test]
fn 下敷きにするは_欄に写して_新しいクロールへ移り_書きかけは_訊いてから置き換える() {
    let mut app = scripts_ready("/capture-scripts/autoscroll@2");
    app.tick(2.0);
    let doc = script_reads(&mut app);
    assert_eq!(doc.len(), 1);
    app.tell(read_answer(Topic::Script, doc[0].1, Ok(template_json())));
    let mut shown = harness(app);
    taken(shown.state_mut());
    press(&mut shown, "下敷きにする");
    assert!(taken(shown.state_mut()).contains(&Effect::Visit("/start?view=table".to_owned())));
    // 名前は、書いていなければ `my-<元の id>`。設定を読む id だけを、替える。元は、外す（両方走ると、2 回走る）。
    let run = shown.state().run_form().clone();
    assert_eq!(
        (
            run.inline.name.as_str(),
            run.inline.preload,
            run.inline.hidden,
            run.inline.source.as_str()
        ),
        (
            "my-autoscroll",
            true,
            true,
            "// scroll\nconst step = __bh.opts[\"inline-my-autoscroll\"].step;\nwindow.scrollBy(0, step);\n"
        )
    );
    assert_eq!(run.chosen.get("autoscroll"), Some(&false));
    // 欄は、開いて出る。何をしたかを、言う。
    shown.run_steps(3);
    shown.get_by_label("下敷き: autoscroll v2 を写しました。2 行目の id を inline-my-autoscroll に替えました。登録済みの autoscroll は外しました（両方走ると 2 回走ります）。「中身をアーカイブに残さない」を入れました。対象サイト（shop.example.com）は写しに付きません。このクロール専用の script は、どの起点でも走ります。");
    shown.get_by_label("遷移の前");
    // もう 1 度、下敷きにする: 欄に書きかけが在るので、黙って消さずに、訊く。
    shown
        .state_mut()
        .open("/capture-scripts/autoscroll@2", "?view=table");
    shown.run_steps(3);
    taken(shown.state_mut());
    press(&mut shown, "下敷きにする");
    assert!(
        !taken(shown.state_mut())
            .iter()
            .any(|effect| matches!(effect, Effect::Visit(_)))
    );
    shown.get_by_label("新しいクロールの欄に、書きかけの TypeScript（4 行）があります。");
    press(&mut shown, "やめる");
    assert!(
        shown
            .query_by_label_contains("書きかけの TypeScript")
            .is_none()
    );
    // 「置き換える」を押した時だけ、写す。
    write_inline(shown.state_mut(), "mine");
    press(&mut shown, "下敷きにする");
    shown.get_by_label("新しいクロールの欄に、書きかけの TypeScript（1 行）があります。");
    press(&mut shown, "置き換える");
    assert!(taken(shown.state_mut()).contains(&Effect::Visit("/start?view=table".to_owned())));
    assert!(
        shown
            .state()
            .run_form()
            .inline
            .source
            .starts_with("// scroll\n")
    );
}

/// クロールの詳細を開いた形（走らせたもの: 登録済みの 1 本と、このクロール専用の 1 本）。
fn ran_ready() -> App {
    let mut app = App::new(Lang::Ja, "/crawls", "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(1))));
    taken(&mut app);
    app.tick(1.0);
    taken(&mut app);
    let mut detail: serde_json::Value = serde_json::from_str(&detail_json(0)).expect("JSON");
    detail["scripts"] = serde_json::json!([
        { "id": "autoscroll", "version": 2, "phase": "behavior", "sha256": "c9956819ffea11aa", "sites": [],
          "archive": "source", "alias": null },
        { "id": "inline-probe", "version": 1, "phase": "preload", "sha256": "dd00", "sites": [],
          "archive": "digest", "alias": "hidden-1", "inline": { "name": "probe", "phase": "preload", "bytes": 1200 } },
    ]);
    tell_crawl(&mut app, 0, Ok(detail.to_string()));
    tell_rows(&mut app, 0, Ok(rows_json(0, 1, None)));
    app
}

#[test]
fn クロールの詳細は_走らせたものを出し_このクロール専用の_script_を_欄に戻せる() {
    let crawl = crawl_key(0);
    let mut shown = harness(ran_ready());
    for said in [
        "走らせたもの（並びが実行順）",
        "登録 v2・behavior",
        "このクロール専用・preload・1,200 バイト",
        "中身はアーカイブに残していない（アーカイブでの名前は hidden-1）",
    ] {
        shown.get_by_label(said);
    }
    // 欄に戻す: TypeScript は、詳細の答えに無いので、名前で引く。
    taken(shown.state_mut());
    press(&mut shown, "probe を欄に戻す");
    shown.state_mut().tick(2.0);
    let asked = run_reads(shown.state_mut());
    assert_eq!(
        asked
            .iter()
            .map(|(topic, _, target)| (*topic, target.as_str()))
            .collect::<Vec<_>>(),
        [(
            Topic::RunBack,
            format!("/api/crawls/{crawl}/inline/probe").as_str()
        )]
    );
    shown.run_steps(3);
    shown.get_by_label("欄に戻す TypeScript を読んでいる…");
    // 読めたら、欄に入れて、「新しいクロール」へ移る。「中身をアーカイブに残さない」も、元のクロールのとおりに戻す。
    shown.state_mut().tell(read_answer(
        Topic::RunBack,
        asked[0].1,
        Ok(r#"{"name":"probe","phase":"preload","source":"void 0;\n","sha256":"dd00"}"#.to_owned()),
    ));
    assert!(taken(shown.state_mut()).contains(&Effect::Visit("/start?view=table".to_owned())));
    let run = shown.state().run_form().clone();
    assert_eq!(
        (
            run.inline.name.as_str(),
            run.inline.preload,
            run.inline.hidden,
            run.inline.source.as_str()
        ),
        ("probe", true, true, "void 0;\n")
    );
    assert_eq!(shown.state().status()["screen"], "start");

    // 読めない時は、移らずに、訳を、詳細に出す。押し直すと、訳を消して、読み直す。
    let mut shown = harness(ran_ready());
    press(&mut shown, "probe を欄に戻す");
    shown.state_mut().tick(2.0);
    let asked = run_reads(shown.state_mut());
    shown.state_mut().tell(read_answer(
        Topic::RunBack,
        asked[0].1,
        refused_with(404, r#"{"error":"not found"}"#),
    ));
    shown.run_steps(3);
    shown.get_by_label("欄に戻せません: 404 — not found");
    assert_eq!(shown.state().status()["screen"], "crawls");
    press(&mut shown, "probe を欄に戻す");
    assert!(shown.query_by_label_contains("欄に戻せません").is_none());

    // 欄に書きかけが在る時は、黙って置き換えずに、訊く。「やめる」なら、読まない。
    let mut app = ran_ready();
    write_inline(&mut app, "mine\nline 2");
    let mut shown = harness(app);
    press(&mut shown, "probe を欄に戻す");
    shown.state_mut().tick(2.0);
    assert_eq!(run_reads(shown.state_mut()), []);
    shown.get_by_label("新しいクロールの欄に、書きかけの TypeScript（2 行）があります。");
    press(&mut shown, "やめる");
    assert!(
        shown
            .query_by_label_contains("書きかけの TypeScript")
            .is_none()
    );
    shown.state_mut().tick(3.0);
    assert_eq!(run_reads(shown.state_mut()), []);
    assert_eq!(shown.state().run_form().inline.source, "mine\nline 2");
    // 「置き換える」を押した時だけ、読んで、置き換える。
    press(&mut shown, "probe を欄に戻す");
    press(&mut shown, "probe で置き換える");
    shown.state_mut().tick(4.0);
    let asked = run_reads(shown.state_mut());
    assert_eq!(asked.len(), 1);
    shown.state_mut().tell(read_answer(
        Topic::RunBack,
        asked[0].1,
        Ok(r#"{"name":"probe","phase":"behavior","source":"back\n","sha256":"dd00"}"#.to_owned()),
    ));
    assert_eq!(shown.state().run_form().inline.source, "back\n");

    // 読む: 走ったバージョンと、sha256 の頭を名指して、Capture scripts の画面へ。
    let mut shown = harness(ran_ready());
    taken(shown.state_mut());
    press(&mut shown, "autoscroll を読む");
    assert!(taken(shown.state_mut()).contains(&Effect::Visit(
        "/capture-scripts/autoscroll@2~c9956819ffea?view=table".to_owned()
    )));
}

#[test]
fn 作り物のデータでは_作り物の_capture_scripts_を選べ_書きかけの確かめは_送らない() {
    let mut app = App::new(Lang::Ja, "/start", "?view=table");
    app.tell(Answer::Health(Ok(
        r#"{"ok":true,"signIn":"off","signedIn":null}"#.to_owned(),
    )));
    // server には、訊かない（一覧は、作り物）。
    app.tick(1.0);
    assert_eq!(taken(&mut app), []);
    assert_eq!(app.status()["run"], "3/idle");
    write_inline(&mut app, "void 0;");
    app.tick(2.0);
    app.tick(3.0);
    assert_eq!(taken(&mut app), []);
    assert_eq!(app.status()["run"], "3/idle");
    let mut shown = harness(app);
    press(
        &mut shown,
        "Capture scripts と TypeScript — 2 本が走る（既定から替えた）・このクロール専用の script あり",
    );
    shown.get_by_label("作り物のデータでは、宣言を確かめません");
    // 既定では走らない物を選ぶと、宣言した変数の欄が出る。
    press(&mut shown, "lazy-media v3");
    shown.get_by_label("selector");
    shown.get_by_label("読み込みを待つ画像の selector（作り物の説明）");
}

/// 型の検査で落ちたクロールの詳細を開いた形（このクロール専用の script が 1 本。中身は、アーカイブに残さなかった）。
/// 型の誤りを取り直す頼み（番号）も返す。
fn failed_ready() -> (App, u32) {
    let crawl = crawl_key(0);
    let mut app = App::new(Lang::Ja, "/crawls", "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(crawls_json(1))));
    taken(&mut app);
    app.tick(1.0);
    taken(&mut app);
    let mut detail: serde_json::Value = serde_json::from_str(&detail_json(0)).expect("JSON");
    detail["error"] =
        "compile 422 CompileFailed: inline-probe(2,18): error TS2304: Cannot find name 'x'.".into();
    detail["scripts"] = serde_json::json!([
        { "id": "autoscroll", "version": 2, "phase": "behavior", "sha256": "c9956819ffea11aa", "sites": [],
          "archive": "source", "alias": null },
        { "id": "inline-probe", "version": 1, "phase": "behavior", "sha256": "dd00", "sites": [],
          "archive": "digest", "alias": "hidden-1", "inline": { "name": "probe", "phase": "behavior", "bytes": 40 } },
    ]);
    tell_crawl(&mut app, 0, Ok(detail.to_string()));
    tell_rows(&mut app, 0, Ok(rows_json(0, 1, None)));
    // 型の検査で落ちたクロールなので、型の誤りを、取り直す（Claude は、呼ばない）。
    app.tick(2.0);
    let asked: Vec<(Topic, u32, String)> = reads(&mut app)
        .into_iter()
        .filter(|(topic, _, _)| *topic == Topic::Diagnostics)
        .collect();
    assert_eq!(
        asked
            .iter()
            .map(|(_, _, target)| target.as_str())
            .collect::<Vec<_>>(),
        [format!("/api/crawls/{crawl}/diagnostics").as_str()]
    );
    (app, asked[0].1)
}

/// 取り直した、型の誤りの答え（このクロール専用の script に 2 件）。
const DIAGNOSTICS: &str = r#"{"typescript":"5.9.3","diagnostics":[
    {"code":"TS2304","message":"Cannot find name 'x'.","line":2,"col":18,"script":"inline-probe"},
    {"code":"TS1005","message":"';' expected.","line":7,"script":"inline-probe"}]}"#;

/// 積んだ頼みのうち、直し方を訊く頼み（番号・行き先・本文）。
fn fix_asks(app: &mut App) -> Vec<(u32, String, String)> {
    writes(app)
        .into_iter()
        .filter(|(topic, _, _, _)| *topic == Topic::Fix)
        .map(|(_, turn, target, body)| (turn, target, body))
        .collect()
}

#[test]
fn 型で落ちたクロールは_型の誤りを取り直し_直し方を訊いて_直したバージョンを欄に戻せる() {
    let crawl = crawl_key(0);
    let (mut app, turn) = failed_ready();
    app.tell(read_answer(
        Topic::Diagnostics,
        turn,
        Ok(DIAGNOSTICS.to_owned()),
    ));
    let mut shown = harness(app);
    for said in [
        "型の誤り（組み合わせを ts-compile-service に送り直した。TypeScript 5.9.3・2 件）",
        "2:18",
        "TS2304",
        "Cannot find name 'x'.",
        "';' expected.",
    ] {
        shown.get_by_label(said);
    }
    // 取り直せた答えは、使い回す（もう訊かない）。
    shown.state_mut().tick(3.0);
    assert!(
        !reads(shown.state_mut())
            .iter()
            .any(|(topic, _, _)| *topic == Topic::Diagnostics)
    );
    // 直し方を訊く: 押した時だけ、Claude を呼ぶ。本文は、空の JSON。
    taken(shown.state_mut());
    press(&mut shown, "probe の直し方を訊く");
    let asked = fix_asks(shown.state_mut());
    assert_eq!(
        asked
            .iter()
            .map(|(_, target, body)| (target.as_str(), body.as_str()))
            .collect::<Vec<_>>(),
        [(
            format!("/api/crawls/{crawl}/inline/probe/fix").as_str(),
            "{}"
        )]
    );
    // 答えを待つ間は、もう 1 度押しても、2 つ目を送らない。待っている事は、画面を離れて戻っても、覚えている。
    shown.get_by_label("probe の直し方を訊いています…");
    shown.state_mut().ask_for_fix("probe");
    assert_eq!(fix_asks(shown.state_mut()), []);
    shown.state_mut().open("/archives", "?view=table");
    shown.run_steps(3);
    shown.state_mut().open("/crawls", "?view=table");
    shown.run_steps(3);
    shown.get_by_label("probe の直し方を訊いています…");
    assert_eq!(fix_asks(shown.state_mut()), []);
    // 通った直し: 検査に使ったバージョン・回数と費用・直した誤りの訳・差分（消した行と、足した行。行の番号つき）。
    let fixed = serde_json::json!({
        "rounds": 2, "source": "a\nB\nB2\nd\n", "usage": { "usd": 0.01234 },
        "compiled": { "typescript": "5.9.3", "hostTypes": "7" },
        "notes": [{ "code": "TS2304", "line": 2, "why": "名前を直した" }],
        "edits": [{ "from": 2, "to": 2, "before": ["b"], "after": ["B", "B2"] }, { "from": 4, "to": 5, "before": ["d", "e"], "after": ["d"] }],
    });
    shown
        .state_mut()
        .tell(wrote(Topic::Fix, asked[0].0, Ok(fixed.to_string())));
    shown.run_steps(3);
    for said in [
        "TypeScript 5.9.3・受け皿の型 7 の検査に通った直し（2 往復・$0.0123）",
        "TS2304（2 行目）: 名前を直した",
        "2 行目",
        "   2 - b",
        "   2 + B",
        "   3 + B2",
        "4〜5 行目",
        "   5 - e",
        "   5 + d",
        "確かめたのは型だけです。動きは差分を読み、撮って確かめてください",
        "probe の直し方をもう 1 度訊く",
    ] {
        shown.get_by_label(said);
    }
    // 新しいクロールの欄に、書きかけが在る時は、黙って置き換えずに、訊く。
    write_inline(shown.state_mut(), "mine");
    taken(shown.state_mut());
    press(&mut shown, "直したバージョンを欄に戻す");
    assert!(
        !taken(shown.state_mut())
            .iter()
            .any(|effect| matches!(effect, Effect::Visit(_)))
    );
    shown.get_by_label("新しいクロールの欄に、書きかけの TypeScript（1 行）があります。");
    press(&mut shown, "置き換えない");
    assert!(
        shown
            .query_by_label_contains("書きかけの TypeScript")
            .is_none()
    );
    assert_eq!(shown.state().run_form().inline.source, "mine");
    press(&mut shown, "直したバージョンを欄に戻す");
    taken(shown.state_mut());
    press(&mut shown, "直したバージョンで置き換える");
    assert!(taken(shown.state_mut()).contains(&Effect::Visit("/start?view=table".to_owned())));
    assert_eq!(shown.state().run_form().inline.source, "a\nB\nB2\nd\n");
    // 欄が空なら、訊かずに、戻す。
    write_inline(shown.state_mut(), "");
    shown.state_mut().open("/crawls", "?view=table");
    shown.run_steps(3);
    // 直したバージョンを欄に戻す: 名前・走る時・「中身をアーカイブに残さない」は、元のクロールのまま。TypeScript だけ、直した物。
    taken(shown.state_mut());
    press(&mut shown, "直したバージョンを欄に戻す");
    assert!(taken(shown.state_mut()).contains(&Effect::Visit("/start?view=table".to_owned())));
    let run = shown.state().run_form().clone();
    assert_eq!(
        (
            run.inline.name.as_str(),
            run.inline.preload,
            run.inline.hidden,
            run.inline.source.as_str()
        ),
        ("probe", false, true, "a\nB\nB2\nd\n")
    );
}

#[test]
fn 直し方を断られたら_訳と_断った案を出し_道が無い配備では_そう言う() {
    let ask = || {
        let (mut app, turn) = failed_ready();
        app.tell(read_answer(
            Topic::Diagnostics,
            turn,
            Ok(DIAGNOSTICS.to_owned()),
        ));
        app.ask_for_fix("probe");
        let asked = fix_asks(&mut app);
        assert_eq!(asked.len(), 1);
        (app, asked[0].0)
    };
    // 通る案が無かった: 回数と費用・断った案の訳。
    let (mut app, turn) = ask();
    app.tell(wrote(
        Topic::Fix,
        turn,
        refused_with(
            422,
            r#"{"error":"no fix passed the checks","rounds":3,"usage":{"usd":0.5},"refusals":["changes behaviour","adds any"]}"#,
        ),
    ));
    let shown = harness(app);
    shown.get_by_label("422 — no fix passed the checks（3 往復・$0.5000）");
    shown.get_by_label("断った案: changes behaviour ／ adds any");
    shown.get_by_label("probe の直し方をもう 1 度訊く");
    assert!(shown.query_by_label("直したバージョンを欄に戻す").is_none());
    // 月の上限: 使った額と、上限。Claude は、呼んでいない。
    let (mut app, turn) = ask();
    app.tell(wrote(
        Topic::Fix,
        turn,
        refused_with(
            429,
            r#"{"error":"claude budget exhausted","spentUsd":1.25,"budgetUsd":5}"#,
        ),
    ));
    harness(app).get_by_label(
        "429 — claude budget exhausted（この月 $1.2500・上限 $5。Claude は呼んでいません）",
    );
    // 道が無い（Claude の鍵の無い配備）: 行が無い時の 404 とは、言い分ける。
    let (mut app, turn) = ask();
    app.tell(wrote(
        Topic::Fix,
        turn,
        refused_with(
            404,
            r#"{"message":"Route POST:/api/crawls/x/inline/probe/fix not found","error":"Not Found","statusCode":404}"#,
        ),
    ));
    harness(app).get_by_label(
        "404 — この capture-ledger では直し方を訊けません（Claude の鍵の無い配備）。Claude は呼んでいません",
    );
    let (mut app, turn) = ask();
    app.tell(wrote(
        Topic::Fix,
        turn,
        refused_with(404, r#"{"error":"not found"}"#),
    ));
    harness(app).get_by_label("404 — not found");
    // 古い番号の答えは、受けない（訊き直した後に届いた、前の答え）。
    let (mut app, turn) = ask();
    app.tell(wrote(Topic::Fix, turn + 100, Ok("{}".to_owned())));
    harness(app).get_by_label("probe の直し方を訊いています…");
}

#[test]
fn 型の誤りを取り直せない時は_訳を言い_足りない変数が在れば_直し方を訊かせない() {
    // 道が無い（ts-compile の宛先の無い配備）。
    let (mut app, turn) = failed_ready();
    app.tell(read_answer(
        Topic::Diagnostics,
        turn,
        refused_with(
            404,
            r#"{"message":"Route GET:/api/crawls/x/diagnostics not found","error":"Not Found","statusCode":404}"#,
        ),
    ));
    let shown = harness(app);
    shown.get_by_label("型の誤りを取り直せません: 404 — この capture-ledger では、型の誤りを取り直せません（ts-compile の宛先の無い配備）");
    assert!(shown.query_by_label("probe の直し方を訊く").is_none());
    // 訊けなかった: 訳を言う。クロールの画面を開き直すと、もう 1 度訊く。
    let (mut app, turn) = failed_ready();
    app.tell(read_answer(
        Topic::Diagnostics,
        turn,
        refused_with(503, r#"{"error":"ts-compile unreachable"}"#),
    ));
    app.tick(3.0);
    assert!(
        !reads(&mut app)
            .iter()
            .any(|(topic, _, _)| *topic == Topic::Diagnostics)
    );
    let mut shown = harness(app);
    shown.get_by_label("型の誤りを取り直せません: 503 — ts-compile unreachable");
    shown.state_mut().open("/crawls", "?view=table");
    shown.state_mut().tick(4.0);
    assert!(
        reads(shown.state_mut())
            .iter()
            .any(|(topic, _, _)| *topic == Topic::Diagnostics)
    );
    // 必須の変数が足りない: TypeScript の誤りではないので、直し方は、訊かせない。
    let (mut app, turn) = failed_ready();
    app.tell(read_answer(
        Topic::Diagnostics,
        turn,
        Ok(r#"{"typescript":"5.9.3","diagnostics":[
            {"code":"BH0001","message":"missing variable query"},
            {"code":"TS2304","message":"x","line":1,"col":1,"script":"inline-probe"}]}"#
            .to_owned()),
    ));
    let shown = harness(app);
    shown.get_by_label("必須の変数が渡されていません。値を渡して始め直してください");
    assert!(shown.query_by_label("probe の直し方を訊く").is_none());
    // 取り直すと、通る。
    let (mut app, turn) = failed_ready();
    app.tell(read_answer(
        Topic::Diagnostics,
        turn,
        Ok(r#"{"typescript":"5.9.4","diagnostics":[]}"#.to_owned()),
    ));
    let shown = harness(app);
    shown.get_by_label("取り直すと、いまの組み合わせは型を通ります（TypeScript 5.9.4）");
    assert!(shown.query_by_label("probe の直し方を訊く").is_none());
}

/// 画面を、決まった大きさの試験の枠に載せる（上の帯に、タブを並べきれない幅を試す）。
fn harness_sized(app: App, width: f32) -> Harness<'static, App> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(width, 800.0))
        .allow_missing_glyphs()
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    harness.run_steps(3);
    harness
}

#[test]
fn 表のタブは_上の帯に_みな並ぶ_幅_1280() {
    let harness = opened("/crawls", "?view=table");
    let status = harness.state().status();
    // 作り物のデータ（サインイン無し）では、例外のタブも出る（見られる組織が無いと、まだ分からない）。
    assert_eq!(status["tabs"], "8");
    assert_eq!(status["tabsMore"], "0");
    assert!(harness.query_by_label("その他 ▾").is_none());
    // タブは、上の帯の中（名と同じ行）に在る。
    let brand = harness.get_by_label("CAPTURE//DECK").rect();
    let tab = harness.get_by_label("新しいクロール").rect();
    assert!(
        tab.min.y < brand.max.y && brand.min.y < tab.max.y,
        "{tab:?} / {brand:?}"
    );
    let gap: f32 = status["tabsGap"].parse().unwrap();
    assert!(gap >= 0.0, "{gap}");
}

#[test]
fn 卓と空間では_タブを出さず_動きと音は押せる() {
    for search in ["?view=deck", "?view=space"] {
        let mut harness = opened("/crawls", search);
        // 「クロール」は、卓の中の字と紛れるので、引かない。
        assert!(
            harness.query_by_label("新しいクロール").is_none(),
            "{search}"
        );
        assert!(harness.query_by_label("アーカイブ").is_none(), "{search}");
        assert_eq!(harness.state().status()["tabs"], "0", "{search}");
        assert_eq!(harness.state().status()["tabsGap"], "", "{search}");
        harness.get_by_label("動き").click();
        harness.run_steps(3);
        assert_eq!(harness.state().status()["motion"], "off", "{search}");
    }
}

#[test]
fn 狭い幅では_並べきれないタブを_その他に入れ_中から移れる() {
    // 英語の字（試験の font に在り、幅が本物に近い）で、タブを並べきれない幅。
    let mut harness = harness_sized(App::new(Lang::En, "/crawls", "?view=table"), 800.0);
    let status = harness.state().status();
    let (shown, more): (usize, usize) = (
        status["tabs"].parse().unwrap(),
        status["tabsMore"].parse().unwrap(),
    );
    assert!(more >= 1, "{status:?}");
    assert_eq!(shown + more, 8, "{status:?}");
    // 後ろのタブから入れるので、検索は、並ばずに、「その他」の中に在る。
    assert!(harness.query_by_label("Search").is_none());
    harness.get_by_label("More ▾").click();
    harness.run_steps(3);
    harness.get_by_label("Search").click();
    harness.run_steps(3);
    assert_eq!(harness.state().status()["screen"], "search");
    // 選びは、押した後に閉じ、今の画面（検索）が「その他」に入ったので、「その他」を灯す。
    assert!(harness.query_by_label("Exemptions").is_none());
    assert_eq!(harness.state().status()["tabsMoreOn"], "on");
}

#[test]
fn 狭い幅でも_タブは右の端の組に重ならない() {
    for width in [800.0, 1000.0, 1280.0] {
        let harness = harness_sized(App::new(Lang::En, "/crawls", "?view=table"), width);
        let status = harness.state().status();
        let gap: f32 = status["tabsGap"].parse().unwrap();
        assert!(gap >= 0.0, "{width}: {status:?}");
        // 最後に並べた物（「その他」か、最後のタブ）の右の端は、「動き」の左の端より左。
        let motion = harness.get_by_label("Motion").rect();
        let last = match harness.query_by_label("More ▾") {
            Some(more) => more.rect(),
            None => harness.get_by_label("Exemptions").rect(),
        };
        assert!(last.max.x <= motion.min.x, "{width}: {last:?} / {motion:?}");
        // 右の端の組は、帯の外へ押し出されない（ライセンスの link が、枠の内に在る）。
        let licenses = harness.get_by_label("Licenses").rect();
        assert!(licenses.max.x <= width, "{width}: {licenses:?}");
    }
}

#[test]
fn 数の付いたタブが_その他に無ければ_その他に印を付けない() {
    let mut app = App::new(Lang::En, "/crawls", "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    taken(&mut app);
    let harness = harness_sized(app, 640.0);
    let status = harness.state().status();
    let shown: usize = status["tabs"].parse().unwrap();
    // 定期実行（4 つ目）が並ばない幅で、予定を読めていない（数が無い）なら、印は付けない。
    assert!(shown < 4, "{status:?}");
    harness.get_by_label("More ▾");
    assert!(harness.query_by_label("More ● ▾").is_none());
}

#[test]
fn タブキーを押すと_focus_は_見せ方から_タブへ_左から順に移る() {
    let mut harness = opened("/crawls", "?view=table");
    let mut seen = Vec::new();
    for _ in 0..5 {
        harness.key_press(egui::Key::Tab);
        harness.run();
        let focused = harness
            .query_by(|node| node.is_focused())
            .and_then(|node| node.accesskit_node().label());
        seen.push(focused.unwrap_or_default());
    }
    assert_eq!(
        seen,
        ["表", "ダッシュボード", "3D", "クロール", "新しいクロール"]
    );
}

/// 行に、再生の確かめの欄を付ける（`marks` は、行の番号・状態・判定）。
fn with_fidelity(body: &str, list: &str, marks: &[(usize, &str, Option<&str>)]) -> String {
    let mut body: serde_json::Value = serde_json::from_str(body).unwrap();
    for (at, state, verdict) in marks {
        body[list][at]["fidelity"] = serde_json::json!({ "state": state, "verdict": verdict });
    }
    body.to_string()
}

#[test]
fn ページの表に_再生の確かめの印と数を出し_印からアーカイブへ移れる() {
    for (lang, marks, counts, part) in [
        (
            Lang::Ja,
            [
                "再生: 同じ",
                "再生: 違いあり",
                "再生: 判じられない",
                "再生: まだ",
                "再生: 失敗",
            ],
            ["同じ 1", "違いあり 1", "判じられない 1", "まだ 1", "失敗 1"],
            "（読めている 100 行の内）",
        ),
        (
            Lang::En,
            [
                "Replay: Same",
                "Replay: Differs",
                "Replay: Undetermined",
                "Replay: Pending",
                "Replay: Failed",
            ],
            [
                "Same 1",
                "Differs 1",
                "Undetermined 1",
                "Pending 1",
                "Failed 1",
            ],
            "(of the 100 rows loaded)",
        ),
    ] {
        let mut app = App::new(lang, "/crawls", "?view=table");
        app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
        app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
        app.tick(1.0);
        tell_crawl(&mut app, 0, Ok(detail_json(0)));
        // 表の枠に見えるのは、上の 6 行。2 行目も取れた行にして、5 つの印を、その中に収める。
        let mut rows: serde_json::Value =
            serde_json::from_str(&rows_json(0, ROWS_PAGE, Some("100"))).unwrap();
        rows["pages"][2] = rows["pages"][0].clone();
        rows["pages"][2]["id"] = serde_json::json!("2");
        let rows = with_fidelity(
            &rows.to_string(),
            "pages",
            &[
                (0, "done", Some("same")),
                (1, "done", Some("differs")),
                (3, "done", Some("undetermined")),
                (4, "waiting", None),
                (2, "failed", None),
            ],
        );
        tell_rows(&mut app, 0, Ok(rows));
        let mut harness = harness(app);
        for label in marks.into_iter().chain(counts) {
            harness.get_by_label(label);
        }
        // 続きが在る間は、数が、読めている行の物である事を言う。
        harness.get_by_label(part);
        harness.get_by_label(marks[1]).click();
        harness.run_steps(3);
        let id = "00000001-0a0a-4000-8000-00000000000a";
        assert!(
            taken(harness.state_mut())
                .contains(&Effect::Visit(format!("/archives/{id}?view=table")))
        );
    }
}

#[test]
fn 再生の確かめを知らない_capture_ledger_では_印も数も出さず_終わったクロールを読み直さない() {
    let mut app = App::new(Lang::Ja, "/crawls", "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
    app.tick(1.0);
    tell_crawl(&mut app, 0, Ok(detail_json(0)));
    tell_rows(&mut app, 0, Ok(rows_json(0, 5, None)));
    taken(&mut app);
    app.tick(1.0 + FIDELITY_PACE * 4.0);
    assert_eq!(rows_asks(&mut app), []);
    let harness = harness(app);
    harness.get_by_label("https://example.com/page-0");
    assert!(harness.query_by_label("再生").is_none());
}

#[test]
fn 終わったクロールは_確かめを待つ行が在る間だけ_間を置いて読み直す() {
    let mut app = App::new(Lang::Ja, "/crawls", "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
    app.tick(1.0);
    let answer = |app: &mut App, state: &str, verdict: Option<&str>| {
        tell_crawl(app, 0, Ok(detail_json(0)));
        let rows = with_fidelity(&rows_json(0, 5, None), "pages", &[(0, state, verdict)]);
        tell_rows(app, 0, Ok(rows));
        taken(app);
    };
    answer(&mut app, "waiting", None);
    app.tick(1.0 + FIDELITY_PACE - 0.1);
    assert_eq!(rows_asks(&mut app), []);
    app.tick(1.0 + FIDELITY_PACE);
    assert_eq!(rows_asks(&mut app), [opening(0)[1].clone()]);
    // 答えを待つ間は、重ねて訊かない。
    app.tick(1.0 + FIDELITY_PACE * 3.0);
    assert_eq!(rows_asks(&mut app), []);
    // 判定が付いたら、もう読み直さない。
    answer(&mut app, "done", Some("same"));
    app.tick(1.0 + FIDELITY_PACE * 9.0);
    assert_eq!(rows_asks(&mut app), []);
}

#[test]
fn 確かめが進まなければ_読み直しをやめて_押せば_また読む() {
    let mut app = App::new(Lang::Ja, "/crawls", "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
    let rows = with_fidelity(&rows_json(0, 5, None), "pages", &[(0, "waiting", None)]);
    // 1 度目の読みと、数の変わらない読み直しが、上限の回数。
    for round in 0..=FIDELITY_TRIES {
        app.tick(1.0 + FIDELITY_PACE * f64::from(round));
        assert_eq!(rows_asks(&mut app), [opening(0)[1].clone()], "{round} 回目");
        tell_crawl(&mut app, 0, Ok(detail_json(0)));
        tell_rows(&mut app, 0, Ok(rows.clone()));
    }
    app.tick(1.0 + FIDELITY_PACE * f64::from(FIDELITY_TRIES * 3));
    assert_eq!(rows_asks(&mut app), []);

    let mut harness = harness(app);
    harness.get_by_label("確かめが進まないので、自動の読み直しを止めた");
    harness.get_by_label("読み直す").click();
    harness.run_steps(3);
    let app = harness.state_mut();
    assert_eq!(rows_asks(app), [opening(0)[1].clone()]);
    // 進んだら、また間を置いて読む。
    tell_crawl(app, 0, Ok(detail_json(0)));
    let more = [(0, "waiting", None), (1, "waiting", None)];
    tell_rows(
        app,
        0,
        Ok(with_fidelity(&rows_json(0, 5, None), "pages", &more)),
    );
    harness.run_steps(3);
    assert!(
        harness
            .query_by_label("確かめが進まないので、自動の読み直しを止めた")
            .is_none()
    );
}

#[test]
fn 続きを読んでも_止めた読み直しは_止めたまま() {
    let mut app = App::new(Lang::Ja, "/crawls", "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
    let waiting = [(0, "waiting", None)];
    let head = with_fidelity(&rows_json(0, 100, Some("100")), "pages", &waiting);
    for round in 0..=FIDELITY_TRIES {
        app.tick(1.0 + FIDELITY_PACE * f64::from(round));
        tell_crawl(&mut app, 0, Ok(detail_json(0)));
        tell_rows(&mut app, 0, Ok(head.clone()));
    }
    let stalled = "確かめが進まないので、自動の読み直しを止めた";
    let mut harness = harness(app);
    harness.get_by_label(stalled);
    // 続きにも「まだ」の行が在り、数は増える。訊き直して進んだのではないので、読み直しは、始めない。
    harness.get_by_label("続きを読む").click();
    harness.run_steps(3);
    let more = with_fidelity(&rows_json(100, 150, None), "pages", &waiting);
    tell_rows(harness.state_mut(), 0, Ok(more));
    harness.run_steps(3);
    assert_eq!(harness.state().status()["rows"], "150");
    harness.get_by_label("まだ 2");
    harness.get_by_label(stalled);
}

/// 積んだ頼みのうち、再生の確かめの、待ちの様子の読みの番号。
fn fidelity_asks(app: &mut App) -> Vec<u32> {
    app.take_effects()
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Ask(Ask::Read {
                topic: Topic::FidelityStatus,
                turn,
                target,
            }) => {
                assert_eq!(target, "/api/fidelity/status");
                Some(turn)
            }
            _ => None,
        })
        .collect()
}

fn tell_fidelity(app: &mut App, turn: u32, result: Result<String, Refusal>) {
    app.tell(Answer::Read {
        topic: Topic::FidelityStatus,
        turn,
        result,
    });
}

fn fidelity_status(waiting: u32, failed: u32, reachable: bool) -> String {
    serde_json::json!({
        "enabled": true, "since": "2026-12-27T00:00:00.000Z", "version": { "viewer": "v0.8.0", "judge": 1 },
        "reachable": reachable, "chromium": reachable, "lastRound": null, "waiting": waiting, "failed": failed,
    })
    .to_string()
}

#[test]
fn アーカイブの一覧に_印と_確かめの待ちの様子を出し_間を置いて訊き直す() {
    let mut app = archives_open("?view=table");
    app.tick(1.0);
    let asked = fidelity_asks(&mut app);
    assert_eq!(asked.len(), 1);
    app.tell(Answer::Archives {
        target: "/api/archives".to_owned(),
        result: Ok(with_fidelity(
            &archives_json(0, 4, None),
            "archives",
            &[(0, "done", Some("differs")), (2, "waiting", None)],
        )),
    });
    tell_fidelity(&mut app, asked[0], Ok(fidelity_status(3, 1, true)));
    app.tick(1.0 + FIDELITY_PACE - 0.1);
    assert!(fidelity_asks(&mut app).is_empty());
    let mut harness = harness(app);
    harness.get_by_label("再生: 違いあり");
    harness.get_by_label("再生: まだ");
    harness.get_by_label("再生の確かめ: まだ 3・失敗 1");
    let unreachable = "確かめるサービスに届かない（届くまで、「まだ」は進まない）";
    assert!(harness.query_by_label(unreachable).is_none());

    // 訊き直す。届いていなければ、そう言う。
    let app = harness.state_mut();
    fidelity_asks(app);
    app.tick(1.0 + FIDELITY_PACE);
    let asked = fidelity_asks(app);
    assert_eq!(asked.len(), 1);
    tell_fidelity(app, asked[0], Ok(fidelity_status(3, 1, false)));
    harness.run_steps(3);
    harness.get_by_label(unreachable);

    // 読めなくなったら、古い数を残さない（一覧の訳とは、混ぜない）。次の間で、また訊く。
    let app = harness.state_mut();
    app.tick(1.0 + FIDELITY_PACE * 2.0);
    let asked = fidelity_asks(app);
    tell_fidelity(app, asked[0], Err(Refusal::Unreachable));
    harness.run_steps(3);
    assert!(
        harness
            .query_by_label("再生の確かめ: まだ 3・失敗 1")
            .is_none()
    );
    let app = harness.state_mut();
    app.tick(1.0 + FIDELITY_PACE * 3.0);
    assert_eq!(fidelity_asks(app).len(), 1);
}

#[test]
fn 確かめない配備と_この道の無い_capture_ledger_では_待ちの様子を出さず_訊き続けない() {
    for result in [
        Ok(r#"{"enabled":false,"waiting":0,"failed":0}"#.to_owned()),
        Err(Refusal::Status {
            status: 404,
            body: r#"{"error":"not found"}"#.to_owned(),
        }),
    ] {
        let mut app = archives_open("?view=table");
        app.tick(1.0);
        let asked = fidelity_asks(&mut app);
        tell_fidelity(&mut app, asked[0], result);
        app.tick(1.0 + FIDELITY_PACE * 4.0);
        assert!(fidelity_asks(&mut app).is_empty());
        let mut harness = harness(app);
        assert!(harness.query_by_label_contains("再生の確かめ").is_none());
        // 開き直せば、また訊く。
        let app = harness.state_mut();
        app.open("/crawls", "?view=table");
        app.open("/archives", "?view=table");
        app.tick(500.0);
        assert_eq!(fidelity_asks(app).len(), 1);
    }
}

/// アーカイブ 1 つの画面を開き、一覧の答えまで受けた所（確かめの詳細の頼みは、まだ答えていない）。
fn archive_one(lang: Lang) -> (App, u32) {
    let id = archive_key(0);
    let mut app = App::new(lang, &format!("/archives/{id}"), "?view=table");
    app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
    app.tell(Answer::Crawls(Ok(ended(&crawls_json(1), 0))));
    app.tick(1.0);
    let asked = compared_asks(&mut app);
    app.tell(Answer::Archive {
        id,
        result: Ok(serde_json::json!({ "archive": archive_item(0) }).to_string()),
    });
    assert_eq!(asked.len(), 1);
    (app, asked[0])
}

/// 積んだ頼みのうち、確かめの詳細の読みの番号。
fn compared_asks(app: &mut App) -> Vec<u32> {
    app.take_effects()
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Ask(Ask::Read {
                topic: Topic::Fidelity,
                turn,
                target,
            }) => {
                assert_eq!(target, format!("/api/archives/{}/fidelity", archive_key(0)));
                Some(turn)
            }
            _ => None,
        })
        .collect()
}

fn tell_compared(app: &mut App, turn: u32, result: Result<String, Refusal>) {
    app.tell(Answer::Read {
        topic: Topic::Fidelity,
        turn,
        result,
    });
}

const ATTEMPT: &str = "0000000a-6a1e-4000-8000-00000000000a";
const NEXT_ATTEMPT: &str = "0000000b-6a1e-4000-8000-00000000000b";

/// 確かめの詳細（「違いあり」）。
fn replay_detail(attempt: &str) -> serde_json::Value {
    serde_json::json!({
        "current": true, "version": { "viewer": "v0.8.0", "judge": 1 },
        "state": "done", "verdict": "differs", "reason": "pixels",
        "attemptId": attempt, "attempts": 0, "error": null,
        "differentPixels": 12345, "comparedRatio": 0.985, "differentRatio": 0.00004, "failedRequests": 2,
        "details": { "replay": { "requests": { "failed": [
            { "status": 404, "url": "https://example.com/hero.jpg", "recordedStatus": 200 },
            { "status": 404, "url": "https://example.net/pixel" },
        ] } } },
        "pictures": ["capture", "replay", "diff"], "checkedAt": "2026-12-27T00:20:00.000Z",
    })
}

fn wrapped(detail: &serde_json::Value) -> Result<String, Refusal> {
    Ok(serde_json::json!({ "fidelity": detail }).to_string())
}

fn picture_target(attempt: &str, kind: &str) -> String {
    format!(
        "/api/archives/{}/fidelity/{attempt}/images/{kind}",
        archive_key(0)
    )
}

/// 積んだ頼みのうち、比べた絵の行き先。
fn picture_asks(app: &mut App) -> Vec<String> {
    app.take_effects()
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Ask(Ask::Picture(target)) => Some(target),
            _ => None,
        })
        .collect()
}

/// 2×1 の絵の答え。`mark` は、どの絵かを見分ける byte。
fn tell_picture(app: &mut App, attempt: &str, kind: &str, mark: u8) {
    app.tell(Answer::Picture {
        target: picture_target(attempt, kind),
        result: Ok(Bitmap {
            size: [2, 1],
            rgba: vec![mark; 8],
            bytes: vec![mark],
        }),
    });
}

fn picture_counts(app: &App) -> (String, String) {
    let status = app.status();
    (status["pictures"].clone(), status["picturesBad"].clone())
}

#[test]
fn アーカイブ_1_つに_確かめの判定と数と絵を出し_絵は新しいタブで開ける() {
    for (lang, labels, open) in [
        (
            Lang::Ja,
            [
                "再生の確かめ",
                "違いあり",
                "絵が違う",
                "12345",
                "0.01% 未満",
                "98.50%",
                "ビューア v0.8.0・判定 1",
                "撮った時",
                "違い",
            ],
            "絵「違い」を新しいタブで開く",
        ),
        (
            Lang::En,
            [
                "Replay check",
                "Differs",
                "The pictures differ",
                "12345",
                "less than 0.01%",
                "98.50%",
                "viewer v0.8.0, rules 1",
                "At capture time",
                "Difference",
            ],
            "Open the picture \"Difference\" in a new tab",
        ),
    ] {
        let (mut app, turn) = archive_one(lang);
        tell_compared(&mut app, turn, wrapped(&replay_detail(ATTEMPT)));
        assert_eq!(
            picture_asks(&mut app),
            ["capture", "replay", "diff"].map(|kind| picture_target(ATTEMPT, kind))
        );
        for (kind, mark) in [("capture", 1), ("replay", 2), ("diff", 3)] {
            tell_picture(&mut app, ATTEMPT, kind, mark);
        }
        assert_eq!(picture_counts(&app), ("3".to_owned(), "0".to_owned()));
        assert_eq!(app.status()["replay"], "differs");
        let mut harness = harness(app);
        for label in labels {
            harness.get_by_label(label);
        }
        // 開くのは、読んだ byte。型は、画面が決めた物。
        harness.get_by_label(open).click();
        harness.run_steps(3);
        assert!(taken(harness.state_mut()).contains(&Effect::OpenBytes {
            mime: "image/webp",
            bytes: vec![3],
        }));
    }
}

#[test]
fn 誤りになった要求は_押すと一覧で出し_link_にしない() {
    let (mut app, turn) = archive_one(Lang::Ja);
    tell_compared(&mut app, turn, wrapped(&replay_detail(ATTEMPT)));
    let mut harness = harness(app);
    let said = "404（撮った時は 200） https://example.com/hero.jpg";
    assert!(harness.query_by_label(said).is_none());
    harness.get_by_label("誤りになった要求の一覧").click();
    harness.run_steps(12);
    harness.get_by_label(said);
    harness.get_by_label("404 https://example.net/pixel");
}

#[test]
fn 試行が替わったら_前の絵を捨て_後から届いた前の絵を受けない() {
    let (mut app, turn) = archive_one(Lang::Ja);
    // 前のバージョンの結果で、確かめ直しを待っている。
    let mut old = replay_detail(ATTEMPT);
    old["current"] = serde_json::json!(false);
    tell_compared(&mut app, turn, wrapped(&old));
    picture_asks(&mut app);
    tell_picture(&mut app, ATTEMPT, "capture", 1);
    assert_eq!(picture_counts(&app).0, "1");
    // 待つ間は、間を置いて訊き直す。同じ試行なら、読めた絵も、読んでいる絵も、訊き直さない。
    app.tick(1.0 + FIDELITY_PACE - 0.1);
    assert!(compared_asks(&mut app).is_empty());
    app.tick(1.0 + FIDELITY_PACE);
    let asked = compared_asks(&mut app);
    tell_compared(&mut app, asked[0], wrapped(&old));
    assert!(picture_asks(&mut app).is_empty());
    assert_eq!(picture_counts(&app).0, "1");
    // 確かめ直しが済んだ。
    app.tick(1.0 + FIDELITY_PACE * 2.0);
    let asked = compared_asks(&mut app);
    tell_compared(&mut app, asked[0], wrapped(&replay_detail(NEXT_ATTEMPT)));
    assert_eq!(picture_counts(&app).0, "0");
    assert_eq!(picture_asks(&mut app).len(), 3);
    tell_picture(&mut app, ATTEMPT, "replay", 2);
    assert_eq!(picture_counts(&app).0, "0");
    tell_picture(&mut app, NEXT_ATTEMPT, "replay", 2);
    assert_eq!(picture_counts(&app).0, "1");
    // 判定が付いたので、もう訊き直さない。
    app.tick(1.0 + FIDELITY_PACE * 9.0);
    assert!(compared_asks(&mut app).is_empty());
    // 画面を離れたら、捨てる。
    app.open("/archives", "?view=table");
    assert_eq!(picture_counts(&app).0, "0");
    assert_eq!(app.status()["replay"], "");
}

#[test]
fn 開けない絵は_その_1_枚だけ訳を出し_読めた_byte_が在れば新しいタブで開ける() {
    let (mut app, turn) = archive_one(Lang::Ja);
    tell_compared(&mut app, turn, wrapped(&replay_detail(ATTEMPT)));
    tell_picture(&mut app, ATTEMPT, "capture", 1);
    for (kind, trouble) in [
        ("replay", Unopened::Broken(vec![7])),
        ("diff", Unopened::Foreign),
    ] {
        app.tell(Answer::Picture {
            target: picture_target(ATTEMPT, kind),
            result: Err(trouble),
        });
    }
    assert_eq!(picture_counts(&app), ("1".to_owned(), "2".to_owned()));
    let mut harness = harness(app);
    harness.get_by_label("絵「撮った時」を新しいタブで開く");
    harness.get_by_label("この絵を開けない");
    harness.get_by_label("届いた物が WebP でないので、開かない");
    taken(harness.state_mut());
    // ボタンは、byte を読めた 1 枚にだけ付く。
    harness.get_by_label("新しいタブで開く").click();
    harness.run_steps(3);
    assert!(taken(harness.state_mut()).contains(&Effect::OpenBytes {
        mime: "image/webp",
        bytes: vec![7],
    }));
}

#[test]
fn 画素の数が大きさと合わない答えでも_落ちずに_開けないと言う() {
    let (mut app, turn) = archive_one(Lang::Ja);
    tell_compared(&mut app, turn, wrapped(&replay_detail(ATTEMPT)));
    app.tell(Answer::Picture {
        target: picture_target(ATTEMPT, "capture"),
        result: Ok(Bitmap {
            size: [2, 2],
            rgba: vec![0; 3],
            bytes: vec![1],
        }),
    });
    assert_eq!(picture_counts(&app), ("0".to_owned(), "1".to_owned()));
}

#[test]
fn 確かめないアーカイブと_この道の無い_capture_ledger_では_欄ごと出さない() {
    for result in [
        Ok(r#"{"fidelity":null}"#.to_owned()),
        Err(Refusal::Status {
            status: 404,
            body: r#"{"error":"not found"}"#.to_owned(),
        }),
    ] {
        let (mut app, turn) = archive_one(Lang::Ja);
        tell_compared(&mut app, turn, result);
        app.tick(1.0 + FIDELITY_PACE * 4.0);
        assert!(compared_asks(&mut app).is_empty());
        let harness = harness(app);
        harness.get_by_label("https://example.com/archived-0");
        assert!(harness.query_by_label_contains("再生の確かめ").is_none());
    }
}

#[test]
fn 確かめの詳細を読めない時は_訳を出し_押せば読み直す() {
    let (mut app, turn) = archive_one(Lang::Ja);
    tell_compared(&mut app, turn, Err(Refusal::Unreachable));
    let mut harness = harness(app);
    harness.get_by_label("再生の確かめを読めない: server に届かない（か、答えが来ない）");
    harness.state_mut().take_effects();
    harness.get_by_label("読み直す").click();
    harness.run_steps(3);
    assert_eq!(compared_asks(harness.state_mut()).len(), 1);
}

#[test]
fn サインインの設定が無い_server_では_作り物のアーカイブと絵を出す() {
    let mut app = App::new(Lang::Ja, "/archives", "?view=table");
    app.tell(Answer::Health(Ok(
        r#"{"ok":true,"signIn":"off","signedIn":null}"#.to_owned(),
    )));
    app.tick(1.0);
    assert_eq!(app.status()["archives"], "5");
    let mut harness = harness(app);
    harness.get_by_label("再生の確かめ: まだ 1・失敗 1");
    harness.get_by_label("再生: 違いあり").click();
    harness.run_steps(3);
    // server には訊かない。絵だけ、server が配る作り物を読む。
    let effects = harness.state_mut().take_effects();
    let asked: Vec<_> = effects
        .iter()
        .filter(|effect| matches!(effect, Effect::Ask(_)))
        .collect();
    let sample = |kind: &str| Effect::Ask(Ask::Picture(format!("/sample/fidelity/{kind}.webp")));
    assert_eq!(
        asked,
        [&sample("capture"), &sample("replay"), &sample("diff")]
    );
    assert_eq!(harness.state().status()["replay"], "differs");
}

#[test]
fn サインインが分かる前に開いても_分かったら_確かめの様子と詳細を訊く() {
    let one = format!("/archives/{}", archive_key(0));
    for (path, asks) in [
        ("/archives", fidelity_asks as fn(&mut App) -> Vec<u32>),
        (&one, compared_asks),
    ] {
        let mut app = App::new(Lang::Ja, path, "?view=table");
        // server の様子が分からない間は、訊かない（訊いた事にも、しない）。
        app.tick(1.0);
        assert!(asks(&mut app).is_empty(), "{path}");
        app.tell(Answer::Health(Ok(SIGNED_IN.to_owned())));
        app.tick(2.0);
        assert_eq!(asks(&mut app).len(), 1, "{path}");
    }
}
