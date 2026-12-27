//! 卓: 左にクロールの列、中央に深さの輪、右に計器と出来事の流れ、下にコマンドの行。
//!
//! 中央の輪は、egui の線と丸で描き、済んだページの点の下に、にじむ光の粒（[`crate::glow`]）を敷く。
use std::f32::consts::TAU;

use capture_deck_core::crawl::{Crawl, CrawlState, PageState, Tally};
use capture_deck_core::events::Event;
use egui::{
    Align2, Color32, FontId, Panel, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui,
    pos2, vec2,
};

use super::{Data, Feed, page_color, state_color};
use crate::glow::Sparks;
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 回る光の帯が 1 周する秒。
const SWEEP_SECONDS: f64 = 12.0;

/// 出来事の流れに、1 度に描く数の上限（新しい方から）。
const FEED_ROWS: usize = 60;

/// 卓を描く。`command` は、コマンドの行に打った字（まだ、どこにも送らない）。`feed` は、出来事の流れ。
///
/// 答えは、クロールの列で押して選んだクロールの番号（押していなければ無い）。
pub fn show(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    data: &Data,
    feed: &Feed,
    command: &mut String,
) -> Option<usize> {
    let watched = data.watched_index();
    let mut pressed = None;
    Panel::left("deck-queue")
        .default_size(210.0)
        .show(ui, |ui| {
            ui.label(RichText::new("QUEUE").color(palette.accent).small());
            ScrollArea::vertical().show(ui, |ui| {
                for (index, crawl) in data.crawls.iter().enumerate() {
                    if queue_tile(ui, lang, palette, crawl, Some(index) == watched) {
                        pressed = Some(index);
                    }
                }
            });
        });
    Panel::right("deck-gauges")
        .default_size(230.0)
        .show(ui, |ui| {
            if let Some(crawl) = data.watched() {
                gauges(ui, lang, palette, data, crawl);
                ui.separator();
            }
            feed_rows(ui, lang, palette, feed);
        });
    Panel::bottom("deck-command").show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("deck>").color(palette.accent));
            let hint = t(
                lang,
                "crawl <URL> --depth 2（まだ送らない）",
                "crawl <URL> --depth 2 (not sent yet)",
            );
            ui.add(
                TextEdit::singleline(command)
                    .hint_text(hint)
                    .desired_width(f32::INFINITY),
            );
        });
    });
    ui.label(RichText::new(data.note(lang)).color(palette.mute).small());
    if let Some(crawl) = data.watched() {
        ui.vertical_centered(|ui| {
            ui.heading(
                RichText::new(text::crawl_state(lang, crawl.state))
                    .color(state_color(palette, crawl.state)),
            );
            ui.label(
                RichText::new(format!(
                    "DEPTH {} / {} — {:.0}%",
                    crawl.depth,
                    crawl.max_depth,
                    crawl.progress() * 100.0
                ))
                .color(palette.mute)
                .small(),
            );
        });
    }
    ring(ui, palette, data);
    pressed
}

/// クロールの列の 1 つ。`watched` なら、見ているクロールとして灯す。押されたら `true`。
fn queue_tile(ui: &mut Ui, lang: Lang, palette: &Palette, crawl: &Crawl, watched: bool) -> bool {
    let host = crawl.origin.split('/').next().unwrap_or(&crawl.origin);
    let color = if watched { palette.accent } else { palette.fg };
    let pressed = ui
        .selectable_label(watched, RichText::new(host).color(color))
        .clicked();
    let pages = match crawl.state {
        CrawlState::Running => format!("{}/{}", crawl.captured + crawl.failed, crawl.total()),
        _ => crawl.captured.to_string(),
    };
    ui.label(
        RichText::new(format!(
            "{} · {pages}",
            text::crawl_state(lang, crawl.state)
        ))
        .color(state_color(palette, crawl.state))
        .small(),
    );
    ui.separator();
    pressed
}

/// 計器: 見ているクロールの数。取れた・取れず・待ち・リンクは、クロールの一覧の数（capture-ledger が数えた物）。
/// 「取らない」は、ページを読めている時だけ、ページから数える（一覧には、その数が無い）。
fn gauges(ui: &mut Ui, lang: Lang, palette: &Palette, data: &Data, crawl: &Crawl) {
    ui.label(
        RichText::new(format!("GAUGES / {}", crawl.id))
            .color(palette.accent)
            .small(),
    );
    let big = |value: u32, color: Color32| RichText::new(value.to_string()).color(color).size(34.0);
    for (name, value, color) in [
        (
            t(lang, "取れたページ", "Captured"),
            crawl.captured,
            palette.fg,
        ),
        (t(lang, "取れず", "Failed"), crawl.failed, palette.bad),
        (t(lang, "待ち", "Pending"), crawl.pending, palette.fg),
        (t(lang, "リンク", "Links"), crawl.links, palette.fg),
    ] {
        ui.label(RichText::new(name).color(palette.mute).small());
        ui.label(big(value, color));
    }
    if data.pages_loaded() {
        let skipped = Tally::of(&data.pages).skipped;
        if skipped > 0 {
            ui.label(
                RichText::new(t(lang, "取らない", "Skipped"))
                    .color(palette.mute)
                    .small(),
            );
            ui.label(big(skipped, palette.mute));
        }
    }
}

/// 出来事の流れ。新しい物が上。
fn feed_rows(ui: &mut Ui, lang: Lang, palette: &Palette, feed: &Feed) {
    ui.label(RichText::new("FEED").color(palette.accent).small());
    if feed.is_empty() {
        ui.label(
            RichText::new(t(lang, "出来事は、まだ無い", "Nothing has happened yet"))
                .color(palette.mute)
                .small(),
        );
        return;
    }
    ScrollArea::vertical()
        .id_salt("deck-feed")
        .auto_shrink(false)
        .show(ui, |ui| {
            for (at, event) in feed.newest_first().take(FEED_ROWS) {
                let color = match event {
                    Event::CrawlStarted { .. } => palette.accent,
                    Event::CrawlEnded { state, .. } => state_color(palette, *state),
                    Event::Page { state, .. } => page_color(palette, *state),
                    Event::Progress { failed, .. } if *failed > 0 => palette.warn,
                    Event::Progress { .. } | Event::Found { .. } | Event::More { .. } => {
                        palette.mute
                    }
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(text::stamp(*at))
                            .color(palette.mute)
                            .monospace()
                            .small(),
                    );
                    ui.label(RichText::new(text::event(lang, event)).color(color).small());
                });
            }
        });
}

/// 中央の深さの輪。残りの広さの真ん中に描く。
fn ring(ui: &mut Ui, palette: &Palette, data: &Data) {
    let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::hover());
    let rect = response.rect;
    let rings = data.spots.iter().map(|spot| spot.ring).max().unwrap_or(0);
    if rings == 0 || rect.width() < 40.0 || rect.height() < 40.0 {
        return;
    }
    let center = rect.center();
    // 輪 1 つぶんの幅。いちばん外の輪が、枠の内に収まる。
    let unit = rect.width().min(rect.height()) / 2.0 / (f32::from(rings) + 0.35);
    let at = |index: usize| -> Pos2 {
        let [x, y] = data.spots[index].flat();
        center + vec2(x, y) * unit
    };
    let faint = Stroke::new(1.0, palette.line.gamma_multiply(0.6));
    for ring in 1..=rings {
        painter.circle_stroke(center, unit * f32::from(ring), faint);
        painter.text(
            center + vec2(-unit * f32::from(ring) + 4.0, -4.0),
            Align2::LEFT_BOTTOM,
            format!("D{ring}"),
            FontId::monospace(10.0),
            palette.mute,
        );
    }
    // 回る光の帯。クロールが走っている間だけ回し、その間だけ描き直しを頼む。
    let running = data
        .watched()
        .is_some_and(|crawl| crawl.state == CrawlState::Running);
    if running {
        let time = ui.input(|input| input.time);
        let sweep = (time / SWEEP_SECONDS).fract() as f32 * TAU;
        let reach = unit * f32::from(rings);
        for step in 0..18u8 {
            let angle = sweep - f32::from(step) * 0.02;
            let tip = center + vec2(angle.cos(), angle.sin()) * reach;
            let fade = 1.0 - f32::from(step) / 18.0;
            painter.line_segment(
                [center, tip],
                Stroke::new(2.0, palette.warn.gamma_multiply(0.35 * fade)),
            );
        }
        ui.ctx().request_repaint();
    }
    // 親子の線（親は、正した番号で引く）。
    for (index, page) in data.pages.iter().enumerate() {
        if let Some(parent) = data.parents[index] {
            let dim = match page.state {
                PageState::Pending | PageState::Skipped => 0.3,
                PageState::Captured | PageState::Failed => 0.7,
            };
            painter.line_segment(
                [at(parent), at(index)],
                Stroke::new(1.0, palette.line.gamma_multiply(dim)),
            );
        }
    }
    // にじむ光（済んだページの点の下に敷く。待ちの点は光らせない）。
    let mut sparks = Sparks::new(rect);
    for (index, page) in data.pages.iter().enumerate() {
        let (reach, color, strength) = match (page.depth, page.state) {
            (0, _) => (46.0, palette.accent, 0.75),
            (_, PageState::Failed) => (30.0, palette.bad, 0.8),
            (_, PageState::Captured) => (20.0, palette.ok, 0.5),
            (_, PageState::Pending | PageState::Skipped) => continue,
        };
        sparks.add(at(index), reach, color, strength);
    }
    sparks.paint(&painter);
    // ページの点。
    for (index, page) in data.pages.iter().enumerate() {
        let radius = match (page.depth, page.state) {
            (0, _) => 7.0,
            (_, PageState::Failed) => 4.5,
            (_, PageState::Captured) => 3.5,
            (_, PageState::Pending | PageState::Skipped) => 2.2,
        };
        let color = match page.depth {
            0 => palette.fg,
            _ => page_color(palette, page.state),
        };
        painter.circle_filled(at(index), radius, color);
    }
    // 取れなかったページの札（初めの 1 つ）。
    if let Some((index, page)) = data
        .pages
        .iter()
        .enumerate()
        .find(|(_, page)| page.state == PageState::Failed)
    {
        let anchor = at(index) + vec2(12.0, -12.0);
        let label = match &page.reason {
            Some(reason) => format!("{reason} {}", page.path),
            None => page.path.clone(),
        };
        let galley = painter.layout_no_wrap(label, FontId::monospace(11.0), palette.bad);
        let frame = Rect::from_min_size(anchor, galley.size()).expand(4.0);
        painter.rect_filled(frame, 0.0, palette.bg);
        painter.rect_stroke(
            frame,
            0.0,
            Stroke::new(1.0, palette.bad),
            egui::StrokeKind::Inside,
        );
        painter.galley(anchor, galley, palette.bad);
        painter.line_segment(
            [at(index), pos2(frame.left(), frame.bottom())],
            Stroke::new(1.0, palette.bad),
        );
    }
}
