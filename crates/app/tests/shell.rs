//! 殻（上の帯と、見せ方の切り替え）と、3 つの見せ方の骨を、部品を名で引いて見る。
#![cfg(not(target_arch = "wasm32"))]

use capture_deck_app::{App, Effect, Lang, theme};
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
