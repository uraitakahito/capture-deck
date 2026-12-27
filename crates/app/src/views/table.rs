//! 表: 上のタブで画面を選び、その下に、その画面を出す。
//!
//! - クロール: 一覧を表で、選んだクロールの様子を右の枠で見る。
//! - 新しいクロール・アーカイブ・検証: 表だけが持つ画面。
use capture_deck_core::crawl::{Crawl, CrawlState, PageState};
use egui::{Grid, Panel, ProgressBar, RichText, ScrollArea, Ui};

use capture_deck_core::screen::Screen;

use super::{Data, TableActs, state_color};
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 表を描く。`screen` は、今の画面。答えは、人がした事（タブで選んだ画面・行の id を押して選んだクロール）。
pub fn show(ui: &mut Ui, lang: Lang, palette: &Palette, data: &Data, screen: &Screen) -> TableActs {
    let mut acts = TableActs::default();
    // 画面を選ぶタブ。検証は、アーカイブから開くので、アーカイブのタブを灯す。
    Panel::top("table-tabs").show(ui, |ui| {
        ui.horizontal(|ui| {
            for (name, target, on) in [
                (
                    text::tab_crawls(lang),
                    Screen::Crawls,
                    matches!(screen, Screen::Crawls | Screen::Crawl(_)),
                ),
                (
                    text::tab_start(lang),
                    Screen::Start,
                    matches!(screen, Screen::Start),
                ),
                (
                    text::tab_archives(lang),
                    Screen::Archives,
                    matches!(
                        screen,
                        Screen::Archives | Screen::Archive(_) | Screen::Check { .. }
                    ),
                ),
            ] {
                if ui.selectable_label(on, name).clicked() && *screen != target {
                    acts.go = Some(target);
                }
            }
        });
    });
    match screen {
        Screen::Crawls | Screen::Crawl(_) => acts.chosen = crawls(ui, lang, palette, data),
        Screen::Start | Screen::Archives | Screen::Archive(_) | Screen::Check { .. } => {
            ui.label(RichText::new(text::coming(lang)).color(palette.mute));
        }
    }
    acts
}

/// クロールの画面: 一覧と、選んだクロールの様子。答えは、行の id を押して選んだクロールの番号（押していなければ無い）。
fn crawls(ui: &mut Ui, lang: Lang, palette: &Palette, data: &Data) -> Option<usize> {
    let selected = data.watched_index();
    let mut pressed = None;
    Panel::right("table-detail")
        .default_size(320.0)
        .show(ui, |ui| {
            if let Some(crawl) = data.watched() {
                detail(ui, lang, palette, data, crawl, data.pages_loaded());
            }
        });
    ui.label(RichText::new(data.note(lang)).color(palette.mute).small());
    ScrollArea::both().show(ui, |ui| {
        Grid::new("table-crawls")
            .striped(true)
            .num_columns(6)
            .spacing([18.0, 8.0])
            .show(ui, |ui| {
                for head in [
                    "ID",
                    t(lang, "起点", "Origin"),
                    t(lang, "状態", "State"),
                    t(lang, "ページ", "Pages"),
                    t(lang, "リンク", "Links"),
                    t(lang, "始めた時刻", "Started"),
                ] {
                    ui.label(RichText::new(head).color(palette.mute).small());
                }
                ui.end_row();
                for (index, crawl) in data.crawls.iter().enumerate() {
                    if ui
                        .selectable_label(Some(index) == selected, crawl.id.as_str())
                        .clicked()
                    {
                        pressed = Some(index);
                    }
                    ui.label(crawl.origin.as_str());
                    ui.label(
                        RichText::new(text::crawl_state(lang, crawl.state))
                            .color(state_color(palette, crawl.state)),
                    );
                    ui.label(pages_text(crawl));
                    ui.label(links_text(crawl));
                    ui.label(crawl.started.as_str());
                    ui.end_row();
                }
            });
    });
    pressed
}

/// ページの数の字。走っている間は「済んだ数 / 全部」、終わった物は取れた数。
fn pages_text(crawl: &Crawl) -> String {
    match crawl.state {
        CrawlState::Running => format!("{} / {}", crawl.captured + crawl.failed, crawl.total()),
        _ => crawl.captured.to_string(),
    }
}

/// リンクの数の字。1 枚も辿らなかった物は「−」。
fn links_text(crawl: &Crawl) -> String {
    match crawl.links {
        0 => "−".to_owned(),
        links => links.to_string(),
    }
}

/// 選んだクロールの様子。`with_pages` なら、ページの並び（取れなかったページ）も出す。
fn detail(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    data: &Data,
    crawl: &Crawl,
    with_pages: bool,
) {
    ui.label(
        RichText::new(format!("DETAIL / {}", crawl.id))
            .color(palette.accent)
            .small(),
    );
    ui.heading(crawl.origin.as_str());
    ui.label(
        RichText::new(text::crawl_state(lang, crawl.state))
            .color(state_color(palette, crawl.state)),
    );
    Grid::new("table-detail-numbers")
        .num_columns(2)
        .spacing([18.0, 6.0])
        .show(ui, |ui| {
            let rows = [
                (
                    t(lang, "深さ", "Depth"),
                    format!("{} / {}", crawl.depth, crawl.max_depth),
                    palette.fg,
                ),
                (
                    t(lang, "取れた", "Captured"),
                    crawl.captured.to_string(),
                    palette.ok,
                ),
                (
                    t(lang, "取れず", "Failed"),
                    crawl.failed.to_string(),
                    palette.bad,
                ),
                (
                    t(lang, "待ち", "Pending"),
                    crawl.pending.to_string(),
                    palette.fg,
                ),
            ];
            for (name, value, color) in rows {
                ui.label(RichText::new(name).color(palette.mute));
                ui.label(RichText::new(value).color(color));
                ui.end_row();
            }
        });
    ui.add(
        ProgressBar::new(crawl.progress())
            .desired_width(ui.available_width())
            .fill(palette.accent)
            .text(format!(
                "{} / {}",
                crawl.captured + crawl.failed,
                crawl.total()
            )),
    );
    if !with_pages {
        return;
    }
    ui.separator();
    ui.label(RichText::new(t(lang, "取れなかったページ", "Pages that failed")).color(palette.mute));
    for page in &data.pages {
        if page.state == PageState::Failed {
            let label = match &page.reason {
                Some(reason) => format!("{reason} {}", page.path),
                None => page.path.clone(),
            };
            ui.label(RichText::new(label).color(palette.bad));
        }
    }
}
