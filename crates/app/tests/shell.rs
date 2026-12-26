//! 殻（上の帯と、見せ方の切り替え）を、部品を名で引いて見る。
#![cfg(not(target_arch = "wasm32"))]

use capture_deck_app::{App, Effect, Lang, theme};
use capture_deck_core::view::View;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

/// 画面を、試験の枠に載せる。日本語の字は試験の font に無いので、幅は見ない。
fn harness(app: App) -> Harness<'static, App> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .allow_missing_glyphs()
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    harness.run();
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
    harness.get_by_label("卓 — 1 枚の卓で見守る");
    harness.get_by_label("この見せ方の中身は、まだ入っていません。");
}

#[test]
fn url_の引数の見せ方で開く() {
    for (search, view, title) in [
        ("?view=table", View::Table, "表 — タブと表で見る"),
        ("?view=deck", View::Deck, "卓 — 1 枚の卓で見守る"),
        ("?view=space", View::Space, "空間 — 3D の空間で眺める"),
        // 知らない名は、既定の見せ方で開く。
        ("?view=4d", View::Deck, "卓 — 1 枚の卓で見守る"),
    ] {
        let harness = opened("/crawls", search);
        assert_eq!(harness.state().view(), view, "{search}");
        harness.get_by_label(title);
    }
}

#[test]
fn 切り替えを押すと_見せ方が替わり_url_を書き替える頼みを積む() {
    let mut harness = opened("/crawls", "");
    assert_eq!(harness.state_mut().take_effects(), []);

    harness.get_by_label("表").click();
    harness.run();
    assert_eq!(harness.state().view(), View::Table);
    harness.get_by_label("表 — タブと表で見る");
    assert_eq!(
        harness.state_mut().take_effects(),
        [Effect::Url("/crawls?view=table".to_owned())]
    );

    harness.get_by_label("空間").click();
    harness.run();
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
    harness.run();
    let fill = harness.ctx.global_style().visuals.panel_fill;
    assert_eq!(fill, theme::of(View::Space).bg);
}

#[test]
fn 同じ見せ方を押しても_何も頼まない() {
    let mut harness = opened("/crawls", "?view=deck");
    harness.get_by_label("卓").click();
    harness.run();
    assert_eq!(harness.state().view(), View::Deck);
    assert_eq!(harness.state_mut().take_effects(), []);
}

#[test]
fn 英語では_英語の名を出す() {
    let harness = harness(App::new(Lang::En, "/", "?view=space"));
    harness.get_by_label("Table");
    harness.get_by_label("Deck");
    harness.get_by_label("Space");
    harness.get_by_label("Space — A 3D space to look around");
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
