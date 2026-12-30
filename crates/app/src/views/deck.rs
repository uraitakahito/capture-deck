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

use super::{Acts, Data, Feed, Fx, Prompt, Tone, density, page_color, state_color, tag_text};
use crate::glow::Sparks;
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 回る光の帯が 1 周する秒。
const SWEEP_SECONDS: f64 = 12.0;

/// 出来事の流れに、1 度に描く数の上限（新しい方から）。
const FEED_ROWS: usize = 60;
/// 木に無い辺を描く数の上限。
const CROSS_DRAWN: usize = 400;

/// 卓を描く。`feed` は、出来事の流れ。`prompt` は、コマンドの行（打った字は、ここで書き替える）。
///
/// 答えは、人がした事（クロールの列で押して選んだ・コマンドの行で Enter を押した）。
pub fn show(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    data: &Data,
    feed: &Feed,
    prompt: &mut Prompt,
    fx: &Fx,
) -> Acts {
    let watched = data.watched_index();
    let mut acts = Acts::default();
    Panel::left("deck-queue")
        .default_size(210.0)
        .show(ui, |ui| {
            ui.label(RichText::new("QUEUE").color(palette.accent).small());
            ScrollArea::vertical().show(ui, |ui| {
                for (index, crawl) in data.crawls.iter().enumerate() {
                    if queue_tile(ui, lang, palette, crawl, Some(index) == watched, fx) {
                        acts.chosen = Some(index);
                    }
                }
            });
        });
    Panel::right("deck-gauges")
        .default_size(230.0)
        .show(ui, |ui| {
            if let Some(crawl) = data.watched() {
                gauges(ui, lang, palette, data, crawl, fx);
                ui.separator();
            }
            feed_rows(ui, lang, palette, feed);
        });
    Panel::bottom("deck-command").show(ui, |ui| {
        // 行の上に、知らせ（読めなかった訳・server の答え）。
        if let Some((tone, said)) = &prompt.said {
            let color = match tone {
                Tone::Ok => palette.ok,
                Tone::Warn => palette.warn,
                Tone::Bad => palette.bad,
                Tone::Plain => palette.mute,
            };
            ui.label(RichText::new(said).color(color).small());
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("deck>").color(palette.accent));
            let hint = if prompt.busy {
                t(lang, "送っている…", "Sending…")
            } else {
                t(
                    lang,
                    "crawl <URL> --depth 2（help で使い方）",
                    "crawl <URL> --depth 2 (help for usage)",
                )
            };
            // 答えを待つ間は、打てない（二重に送らない）。
            let line = ui.add_enabled(
                !prompt.busy,
                TextEdit::singleline(&mut prompt.line)
                    .hint_text(hint)
                    .desired_width(f32::INFINITY),
            );
            // 行へ戻すのは、打てる形の時だけ（待つ間は、focus を持たせない: 使えない形でも、focus の在る行は、
            // 1 回ぶんだけ字を受けてしまう）。
            if prompt.refocus && !prompt.busy {
                line.request_focus();
                prompt.refocus = false;
            }
            if line.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                acts.entered = true;
            }
        });
    });
    ui.label(RichText::new(data.note(lang)).color(palette.mute).small());
    if let Some(crawl) = data.watched() {
        ui.vertical_centered(|ui| {
            ui.heading(
                RichText::new(text::crawl_state(lang, crawl.state)).color(fx.state(
                    crawl,
                    state_color(palette, crawl.state),
                    palette.fg,
                )),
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
    ring(ui, lang, palette, data, fx);
    acts
}

/// クロールの列の 1 つ。`watched` なら、見ているクロールとして灯す。押されたら `true`。
fn queue_tile(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    crawl: &Crawl,
    watched: bool,
    fx: &Fx,
) -> bool {
    let host = crawl.origin.split('/').next().unwrap_or(&crawl.origin);
    let color = if watched { palette.accent } else { palette.fg };
    let tile = ui.selectable_label(watched, RichText::new(host).color(color));
    // 選んだ時は、枠が、外へ広がりながら消える。
    Fx::ripple(
        ui.painter(),
        tile.rect,
        palette.accent,
        fx.chose_crawl(&crawl.key),
    );
    let pressed = tile.clicked();
    let pages = match crawl.state {
        CrawlState::Running => format!("{}/{}", crawl.captured + crawl.failed, crawl.total()),
        _ => crawl.captured.to_string(),
    };
    ui.label(
        RichText::new(format!(
            "{} · {pages}",
            text::crawl_state(lang, crawl.state)
        ))
        .color(fx.state(crawl, state_color(palette, crawl.state), palette.fg))
        .small(),
    );
    ui.separator();
    pressed
}

/// 計器: 見ているクロールの数。取れた・取れず・待ち・リンクは、クロールの一覧の数（capture-ledger が数えた物）。
/// 「取らない」は、ページを読めている時だけ、ページから数える（一覧には、その数が無い）。
fn gauges(ui: &mut Ui, lang: Lang, palette: &Palette, data: &Data, crawl: &Crawl, fx: &Fx) {
    ui.label(
        RichText::new(format!("GAUGES / {}", crawl.id))
            .color(palette.accent)
            .small(),
    );
    // 数が動いた時は、数の字を、見せ方の色へ寄せて灯す。
    let lit = fx.crawl(&crawl.key);
    let big = |value: u32, color: Color32| {
        RichText::new(value.to_string())
            .color(color.lerp_to_gamma(palette.accent, lit))
            .size(34.0)
    };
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

/// 点に寄せた時に、ラベルを出す近さ（画面の点の数）。
const HOVER_REACH: f32 = 14.0;

/// 中央の深さの輪。残りの広さの真ん中に描く。
///
/// ページが多い時は、点・線・光を、数に合わせて細く薄くする（[`density`]）。点に寄せると、そのページのラベル（結末と URL）を
/// 出す。寄せていない時は、取れなかったページの初めの 1 つのラベルを出す。
fn ring(ui: &mut Ui, lang: Lang, palette: &Palette, data: &Data, fx: &Fx) {
    let motion = fx.motion;
    let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::hover());
    let rect = response.rect;
    let rings = data.spots.iter().map(|spot| spot.ring).max().unwrap_or(0);
    if data.pages.is_empty() || rect.width() < 40.0 || rect.height() < 40.0 {
        return;
    }
    let center = rect.center();
    // 輪 1 つぶんの幅。いちばん外の輪が、枠の内に収まる（起点だけのクロールも、輪 1 つぶんの広さで描く）。
    let unit = rect.width().min(rect.height()) / 2.0 / (f32::from(rings.max(1)) + 0.35);
    let at = |index: usize| -> Pos2 {
        let [x, y] = data.spots[index].flat();
        center + vec2(x, y) * unit
    };
    let dense = density(data.pages.len());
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
    // 回る光の帯。クロールが走っている間だけ回し、その間だけ描き直しを頼む（動きを切る設定の時は、出さない）。
    let running = data
        .watched()
        .is_some_and(|crawl| crawl.state == CrawlState::Running);
    if running && rings > 0 && motion {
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
    // 起点か（起点が 2 つ以上のクロールでは、深さ 0 のページが、いくつも在る）。
    let is_root = |index: usize| data.parents[index].is_none();
    // 親子の線（親は、正した番号で引く）。
    for (index, page) in data.pages.iter().enumerate() {
        if let Some(parent) = data.parents[index] {
            let dim = match page.state {
                PageState::Pending | PageState::Skipped => 0.3,
                PageState::Captured | PageState::Failed => 0.7,
            };
            painter.line_segment(
                [at(parent), at(index)],
                Stroke::new(1.0, palette.line.gamma_multiply(dim * dense)),
            );
        }
    }
    // 木に無い辺（もう在るページへのリンク）: 薄い破線。数が多い時は、頭から、決めた数まで。
    for (from, to) in data.cross.iter().take(CROSS_DRAWN) {
        let stroke = Stroke::new(1.0, palette.warn.gamma_multiply(0.25 * dense));
        painter.extend(egui::Shape::dashed_line(
            &[at(*from), at(*to)],
            stroke,
            5.0,
            4.0,
        ));
    }
    // にじむ光（済んだページの点の下に敷く。待ち・取らないの点は光らせない）。
    let mut sparks = Sparks::new(rect);
    for (index, page) in data.pages.iter().enumerate() {
        let (reach, color, strength) = match (is_root(index), page.state) {
            (true, _) => (46.0, palette.accent, 0.75),
            // 取れなかったページは、数が多くても、目立つままにする。
            (_, PageState::Failed) => (30.0 * dense.max(0.7), palette.bad, 0.8),
            (_, PageState::Captured) => (20.0 * dense, palette.ok, 0.5 * dense),
            (_, PageState::Pending | PageState::Skipped) => continue,
        };
        // 結末が決まったばかりのページは、光を、広く強くする。
        let lit = fx.page(&page.key);
        sparks.add(
            at(index),
            reach * (1.0 + lit),
            color,
            (strength + 0.6 * lit).min(1.0),
        );
    }
    sparks.paint(&painter);
    // ページの点。
    let radius_of = |index: usize| match (is_root(index), data.pages[index].state) {
        (true, _) => 7.0,
        (_, PageState::Failed) => 4.5 * dense.max(0.7),
        (_, PageState::Captured) => 3.5 * dense,
        (_, PageState::Pending | PageState::Skipped) => 2.2 * dense,
    };
    for (index, page) in data.pages.iter().enumerate() {
        let color = if is_root(index) {
            palette.fg
        } else {
            page_color(palette, page.state)
        };
        painter.circle_filled(at(index), radius_of(index), color);
        // 結末が決まったばかりのページは、輪が、広がりながら消える。
        let lit = fx.page(&page.key);
        if lit > 0.0 {
            painter.circle_stroke(
                at(index),
                radius_of(index) + 16.0 * (1.0 - lit),
                Stroke::new(1.5, color.gamma_multiply(lit)),
            );
        }
    }
    // ラベル: 点に寄せていれば、いちばん近いページ。寄せていなければ、取れなかったページの初めの 1 つ。
    let hovered = response.hover_pos().and_then(|pointer| {
        let near = (0..data.pages.len())
            .map(|index| (index, at(index).distance_sq(pointer)))
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        (near.1 <= HOVER_REACH * HOVER_REACH).then_some(near.0)
    });
    let tagged = hovered.or_else(|| {
        data.pages
            .iter()
            .position(|page| page.state == PageState::Failed)
    });
    if let Some(index) = tagged {
        let page = &data.pages[index];
        let color = if is_root(index) {
            palette.fg
        } else {
            match page.state {
                // 待ちの色（枠の線の色）は、字には暗い。
                PageState::Pending => palette.mute,
                state => page_color(palette, state),
            }
        };
        if hovered.is_some() {
            painter.circle_stroke(at(index), radius_of(index) + 3.0, Stroke::new(1.0, color));
        }
        let label = tag_text(lang, page);
        let galley = painter.layout_no_wrap(label, FontId::monospace(11.0), color);
        // ラベルは、点の右上に出す。枠からはみ出す時は、内へ寄せる。
        let mut anchor = at(index) + vec2(12.0, -12.0 - galley.size().y);
        anchor.x = anchor
            .x
            .min(rect.right() - galley.size().x - 6.0)
            .max(rect.left() + 6.0);
        anchor.y = anchor.y.max(rect.top() + 6.0);
        let frame = Rect::from_min_size(anchor, galley.size()).expand(4.0);
        painter.line_segment(
            [at(index), pos2(frame.left(), frame.bottom())],
            Stroke::new(1.0, color),
        );
        painter.rect_filled(frame, 0.0, palette.bg);
        painter.rect_stroke(
            frame,
            0.0,
            Stroke::new(1.0, color),
            egui::StrokeKind::Inside,
        );
        painter.galley(anchor, galley, color);
    }
}
