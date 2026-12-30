//! 表の「経緯」の画面: 取り込み 1 回を、1 本の時間軸に並べる。上から、頭（結末・全体の長さ・止まった段）・時間軸の
//! 図（段・細部・待ち・capture scripts・console・要求の始まり・写し・節目の絵）・節目の絵・失敗の時点の絵・要求の
//! 並び（1 行に、棒 1 本）・選んだ要求の欄・注・ログ。
//!
//! 並べ方と数は、[`capture_deck_core::trace`] が決める（capture-workbench の経緯の画面と、同じ決め）。**この画面は、
//! 保管庫の `.result.json` を読んで並べた物で、署名の下に無い**（下の注に、そう出す）。
//!
//! 絵は、ここに出さず、新しいタブで開く。人がした事（絵を開く）は、`screen.pick` に書く。並べ方・絞り・選んだ要求は、
//! `screen` に、じかに書く（URL には、載せない）。
use capture_deck_core::screen::Screen;
use capture_deck_core::trace::{
    self, Answer, Axis, FailureShot, LogLine, Request, Shape, Shot, Sort, TraceLine,
};
use egui::{
    Align, Align2, Color32, FontId, Grid, Label, Layout, Rect, RichText, ScrollArea, Sense, Stroke,
    Ui,
};

use super::TableActs;
use crate::app::screens::Source;
use crate::app::screens::trace::{Pick, Trace};
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 図の、行の名の幅と、1 行の高さ。
const LABEL_WIDTH: f32 = 120.0;
const ROW_HEIGHT: f32 = 20.0;
/// 要求の並びの、棒の幅。
const BAR_WIDTH: f32 = 260.0;
/// 要求の並びと、ログの、高さの上限（画面の中で、巻く）。
const LIST_HEIGHT: f32 = 260.0;

/// 画面が要る、周りの物: 読む先。
pub type Env = Source;

/// 画面を描く。
pub fn show(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    screen: &mut Trace,
    source: Env,
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    if ui
        .link(t(lang, "← クロールへ", "← Back to the crawl"))
        .clicked()
    {
        acts.go = Some(Screen::Crawl(screen.crawl.clone()));
    }
    ui.heading(format!(
        "TRACE / {} / {}",
        screen.crawl.chars().take(8).collect::<String>(),
        screen.page
    ));
    if source == Source::Sample {
        ui.label(mute(t(
            lang,
            "作り物のデータ（どのページにも、同じ作り物の経緯を出す）",
            "Sample data (the same made-up trace for every page)",
        )));
    }
    if let Some(said) = &screen.answer.said {
        ui.label(RichText::new(text::trace_unreadable(lang, said)).color(palette.bad));
    }
    if screen.answer.got.is_none() {
        if screen.answer.busy() && source != Source::Unknown {
            ui.label(mute(t(lang, "読んでいる…", "Loading…")));
        }
        return;
    }
    ScrollArea::vertical()
        .id_salt("trace-scroll")
        .auto_shrink(false)
        .show(ui, |ui| body(ui, lang, palette, screen, source, acts));
}

/// 答えの中身。
fn body(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    screen: &mut Trace,
    source: Source,
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    let mut picked = screen.picked;
    let (mut sort, mut only_trouble, mut log_trouble) =
        (screen.sort, screen.only_trouble, screen.log_trouble);
    let mut pick = None;
    let Some(answer) = &screen.answer.got else {
        return;
    };
    facts(ui, lang, palette, answer, acts);
    if let Some(reason) = &answer.reason {
        ui.label(RichText::new(text::trace_reason(lang, reason)).color(palette.warn));
    }
    let lines = answer.log.as_deref().unwrap_or_default();
    // 図と、要求の並びは、軸（時刻の起点と、全体の長さ）が要る。節目の絵と、失敗の時点の絵は、軸に依らずに出す
    // （失敗した取り込みは、ログや時刻が欠けうる。失敗の時点の絵は、そういう取り込みにこそ在る）。
    let axis = trace::axis(answer);
    let requests = axis.map(|axis| trace::requests(answer.trace.as_ref(), axis.end_ms));
    if let (Some(axis), Some(requests)) = (axis, &requests) {
        ui.add_space(6.0);
        figure(ui, lang, palette, (answer, axis), requests, &mut picked);
    }
    ui.add_space(6.0);
    shots(ui, lang, palette, (screen, answer), source, &mut pick);
    failure(ui, lang, palette, (screen, answer), &mut pick);
    if let (Some(axis), Some(requests)) = (axis, &requests) {
        match &answer.trace {
            Some(read) => {
                ui.separator();
                let model = (read.lines.as_slice(), requests.as_slice(), axis.end_ms);
                let view = (&mut sort, &mut only_trouble, &mut picked);
                request_list(ui, lang, palette, model, &trace::counts(Some(read)), view);
                if let Some(index) = picked
                    && let (Some(line), Some(one)) = (read.lines.get(index), requests.get(index))
                {
                    ui.add_space(4.0);
                    request_panel(ui, lang, palette, line, one);
                }
            }
            None => {
                ui.label(mute(t(
                    lang,
                    "この取り込みには、要求の記録がありません（BrowserHive v30.0.0 より前の取り込みか、WACZ を求めなかった取り込み）。",
                    "This capture has no record of its requests (a capture from before BrowserHive v30.0.0, or one that did not ask for a WACZ).",
                )));
            }
        }
        ui.separator();
        for note in text::trace_notes(lang) {
            ui.label(mute(note));
        }
    }
    ui.separator();
    log(ui, lang, palette, (lines, answer), &mut log_trouble);
    screen.picked = picked;
    screen.sort = sort;
    screen.only_trouble = only_trouble;
    screen.log_trouble = log_trouble;
    if pick.is_some() {
        screen.pick = pick;
    }
}

/// 頭: ページの URL・結末・全体の長さ・止まった段・HTTP の状態・乱数の記録・WACZ への link。
fn facts(ui: &mut Ui, lang: Lang, palette: &Palette, answer: &Answer, acts: &mut TableActs) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    if let Some(url) = &answer.page_url {
        ui.label(RichText::new(url.as_str()).monospace());
    }
    ui.horizontal_wrapped(|ui| {
        if let Some(capture) = &answer.capture {
            if let Some(status) = &capture.status {
                let color = match status.as_str() {
                    "success" => palette.ok,
                    "timeout" => palette.warn,
                    _ => palette.bad,
                };
                ui.label(
                    RichText::new(text::trace_status(lang, status))
                        .color(color)
                        .strong(),
                );
            }
            if let Some(took) = capture.processing_ms {
                ui.label(mute(&text::trace_total(lang, took)));
            }
            if let Some(step) = trace::stopped_step(answer) {
                let said = text::trace_stopped(lang, &step, capture.error.as_deref());
                ui.label(RichText::new(said).color(palette.bad).small());
            } else if let Some(error) = &capture.error {
                ui.label(RichText::new(error.as_str()).color(palette.bad).small());
            }
            if let Some(status) = capture.http_status {
                ui.label(mute(&format!("HTTP {status}")));
            }
            if let Some(said) = capture
                .random
                .as_ref()
                .and_then(|random| text::trace_random(lang, random))
            {
                ui.label(mute(&said));
            }
        }
        match &answer.archive {
            Some(archive) => {
                let open = RichText::new(t(lang, "WACZ の中身を見る", "Browse the WACZ")).small();
                if ui.link(open).clicked() {
                    acts.go = Some(Screen::Wacz {
                        archive: archive.id.clone(),
                        path: None,
                        line: None,
                    });
                }
            }
            None => {
                ui.label(mute(t(lang, "WACZ はありません", "no WACZ")));
            }
        }
    });
}

/// 図の 1 行: 左に名、右に、軸の幅の枠。枠を、`paint` に渡す。
fn row(ui: &mut Ui, palette: &Palette, name: &str, paint: impl FnOnce(&mut Ui, Rect)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let label = RichText::new(name).color(palette.mute).small();
        ui.add_sized([LABEL_WIDTH, ROW_HEIGHT], Label::new(label).truncate());
        let width = (ui.available_width() - 8.0).max(120.0);
        let (track, _) = ui.allocate_exact_size(egui::vec2(width, ROW_HEIGHT), Sense::hover());
        ui.painter()
            .rect_filled(track, 0.0, palette.panel.gamma_multiply(0.6));
        paint(ui, track);
    });
}

/// 軸の上の、横の位置。
fn at(track: Rect, ms: f64, end_ms: f64) -> f32 {
    track.left() + track.width() * (trace::percent(ms, end_ms) / 100.0) as f32
}

/// 図の部品（帯・印）を、押せて、名で引ける物にする。
fn part(ui: &mut Ui, rect: Rect, id: (&str, usize), tip: &str) -> egui::Response {
    let response = ui.interact(rect, ui.scope_id().with(id), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip.to_owned()));
    response.on_hover_text(tip)
}

/// 帯（始まりから、終わりまで）を描く。中に、字を書く。
fn bar(
    ui: &mut Ui,
    track: Rect,
    (from_ms, to_ms, end_ms): (f64, f64, f64),
    (color, text_color): (Color32, Color32),
    (name, tip): (&str, &str),
    id: (&str, usize),
) -> egui::Response {
    let left = at(track, from_ms, end_ms);
    let right = at(track, to_ms, end_ms).max(left + 2.0);
    let rect = Rect::from_min_max(
        egui::pos2(left, track.top() + 2.0),
        egui::pos2(right, track.bottom() - 2.0),
    );
    ui.painter().rect_filled(rect, 2.0, color);
    ui.painter().with_clip_rect(rect).text(
        rect.left_center() + egui::vec2(3.0, 0.0),
        Align2::LEFT_CENTER,
        name,
        FontId::monospace(10.0),
        text_color,
    );
    part(ui, rect, id, tip)
}

/// 印（1 つの時刻）を描く。`hollow` は、中抜き（終わりを知らない要求）。
fn tick(
    ui: &mut Ui,
    track: Rect,
    (ms, end_ms): (f64, f64),
    (color, hollow): (Color32, bool),
    tip: &str,
    id: (&str, usize),
) -> egui::Response {
    let center = egui::pos2(at(track, ms, end_ms), track.center().y);
    let rect = Rect::from_center_size(center, egui::vec2(5.0, ROW_HEIGHT - 6.0));
    if hollow {
        ui.painter()
            .rect_stroke(rect, 0.0, Stroke::new(1.0, color), egui::StrokeKind::Inside);
    } else {
        ui.painter().rect_filled(rect, 0.0, color);
    }
    part(ui, rect, id, tip)
}

/// 行の種類の色。
fn request_color(palette: &Palette, kind: &str) -> Color32 {
    match kind {
        "finished" | "redirected" => palette.ok,
        "failed" => palette.bad,
        "pending" => palette.warn,
        _ => palette.mute,
    }
}

/// console の行の色。
fn level_color(palette: &Palette, level: &str) -> Color32 {
    match level {
        "error" => palette.bad,
        "warn" | "warning" => palette.warn,
        _ => palette.mute,
    }
}

/// 時間軸の図。
fn figure(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (answer, axis): (&Answer, Axis),
    requests: &[Request],
    picked: &mut Option<usize>,
) {
    let end = axis.end_ms;
    let lines = answer.log.as_deref().unwrap_or_default();
    let ink = (palette.accent.gamma_multiply(0.45), palette.fg);
    // 目盛り。
    row(
        ui,
        palette,
        text::trace_row(lang, "seconds"),
        |ui, track| {
            for ms in trace::ticks(end) {
                let x = at(track, ms, end);
                ui.painter().line_segment(
                    [egui::pos2(x, track.top()), egui::pos2(x, track.bottom())],
                    Stroke::new(1.0, palette.line),
                );
                ui.painter().text(
                    egui::pos2(x + 3.0, track.center().y),
                    Align2::LEFT_CENTER,
                    trace::seconds(ms),
                    FontId::monospace(10.0),
                    palette.mute,
                );
            }
        },
    );
    let steps = trace::steps(lines, end);
    row(ui, palette, text::trace_row(lang, "steps"), |ui, track| {
        for (index, one) in steps.iter().enumerate() {
            let tip = text::trace_bar(lang, &one.text, one.from_ms, one.to_ms, false);
            let span = (one.from_ms, one.to_ms, end);
            bar(ui, track, span, ink, (&one.text, &tip), ("step", index));
        }
    });
    let details = trace::details(lines, end);
    if !details.is_empty() {
        row(
            ui,
            palette,
            text::trace_row(lang, "details"),
            |ui, track| {
                let ink = (palette.line, palette.fg);
                for (index, one) in details.iter().enumerate() {
                    let tip = text::trace_bar(lang, &one.text, one.from_ms, one.to_ms, false);
                    let span = (one.from_ms, one.to_ms, end);
                    bar(ui, track, span, ink, (&one.text, &tip), ("detail", index));
                }
            },
        );
    }
    let settle = answer
        .capture
        .as_ref()
        .and_then(|capture| capture.settle.as_ref());
    if let Some(wait) = trace::settle(settle, lines) {
        let name = text::trace_row(lang, "wait");
        row(ui, palette, name, |ui, track| {
            let tip = text::trace_wait(lang, wait.to_ms - wait.from_ms, wait.ended_by.as_deref());
            let ink = (palette.warn.gamma_multiply(0.4), palette.fg);
            let span = (wait.from_ms, wait.to_ms, end);
            bar(ui, track, span, ink, (name, &tip), ("wait", 0));
            let points = [
                ("load", wait.load_ms),
                ("network", wait.network_quiet_ms),
                ("dom", wait.dom_quiet_ms),
                ("cpu", wait.cpu_quiet_ms),
            ];
            for (index, (point, ms)) in points.into_iter().enumerate() {
                if let Some(ms) = ms {
                    let tip = text::trace_point(lang, text::trace_wait_point(lang, point), ms);
                    let ink = (palette.accent, false);
                    tick(ui, track, (ms, end), ink, &tip, ("wait-point", index));
                }
            }
        });
    }
    let scripts = trace::scripts(lines, end);
    if !scripts.is_empty() {
        row(
            ui,
            palette,
            text::trace_row(lang, "scripts"),
            |ui, track| {
                for (index, one) in scripts.iter().enumerate() {
                    let tip = text::trace_bar(lang, &one.text, one.from_ms, one.to_ms, one.open);
                    let color = if one.failed || one.open {
                        palette.warn.gamma_multiply(0.5)
                    } else {
                        palette.ok.gamma_multiply(0.45)
                    };
                    let span = (one.from_ms, one.to_ms, end);
                    let ink = (color, palette.fg);
                    bar(ui, track, span, ink, (&one.text, &tip), ("script", index));
                }
            },
        );
    }
    let consoles = trace::console(lines);
    if !consoles.is_empty() {
        row(
            ui,
            palette,
            text::trace_row(lang, "console"),
            |ui, track| {
                for (index, one) in consoles.iter().enumerate() {
                    let head = text::trace_point(lang, &one.level, one.ms);
                    let tip = format!("{head} {}", one.msg);
                    let ink = (level_color(palette, &one.level), false);
                    tick(ui, track, (one.ms, end), ink, &tip, ("console", index));
                }
            },
        );
    }
    // 軸の行には、始まりの印だけを置く（棒は、下の要求の並びに、1 行ずつ）。終わりを知らない行は、中抜き。
    if let Some(read) = &answer.trace {
        row(
            ui,
            palette,
            text::trace_row(lang, "requests"),
            |ui, track| {
                for one in requests {
                    let url = read
                        .lines
                        .get(one.index)
                        .map_or("", |line| line.url.as_str());
                    let tip = text::trace_request(lang, url, one);
                    let ink = (request_color(palette, &one.kind), one.shape != Shape::Bar);
                    let id = ("request", one.index);
                    if tick(ui, track, (one.from_ms, end), ink, &tip, id).clicked() {
                        *picked = Some(one.index);
                    }
                }
            },
        );
    }
    let snapshots = trace::snapshots(lines, answer.capture.as_ref());
    if !snapshots.is_empty() {
        row(
            ui,
            palette,
            text::trace_row(lang, "snapshots"),
            |ui, track| {
                for (index, one) in snapshots.iter().enumerate() {
                    let name = format!("{} {}", t(lang, "DOM の写し", "DOM snapshot"), one.stage);
                    let tip = text::trace_point(lang, &name, one.ms);
                    tick(
                        ui,
                        track,
                        (one.ms, end),
                        (palette.fg, false),
                        &tip,
                        ("snapshot", index),
                    );
                }
            },
        );
    }
    // 節目の絵を、撮り始めた時刻の印（絵そのものは、図の下に並べる）。
    let shots: Vec<(String, f64)> = trace::screenshots(answer)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|shot| match shot {
            Shot::Kept {
                stage,
                ms: Some(ms),
                ..
            } => Some((stage, ms)),
            _ => None,
        })
        .collect();
    if !shots.is_empty() {
        row(ui, palette, text::trace_row(lang, "shots"), |ui, track| {
            for (index, (stage, ms)) in shots.iter().enumerate() {
                let name = format!("{} {stage}", t(lang, "節目の絵", "Stage screenshot"));
                let tip = text::trace_point(lang, &name, *ms);
                tick(
                    ui,
                    track,
                    (*ms, end),
                    (palette.accent, false),
                    &tip,
                    ("shot", index),
                );
            }
        });
    }
}

/// 節目の絵: 時点ごとに、絵を開くボタンか、残さなかった理由。
fn shots(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (screen, answer): (&Trace, &Answer),
    source: Source,
    pick: &mut Option<Pick>,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    let Some(shots) = trace::screenshots(answer) else {
        return;
    };
    for shot in &shots {
        let Shot::Kept {
            stage,
            url,
            date,
            bytes,
            ..
        } = shot
        else {
            continue;
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "{} {stage}",
                t(lang, "節目の絵", "Stage screenshot")
            ));
            if let Some(bytes) = bytes {
                let size = text::grouped(*bytes as u64);
                ui.label(mute(&match lang {
                    Lang::Ja => format!("{size} バイト"),
                    Lang::En => format!("{size} bytes"),
                }));
            }
            let open = t(lang, "絵を新しいタブで開く", "Open the image in a new tab");
            match (screen.place(url, date), source) {
                // 作り物のデータには、絵が無い。
                (Some(_), Source::Sample) => {
                    ui.label(mute(t(
                        lang,
                        "（作り物のデータには、絵が無い）",
                        "(the sample data has no image)",
                    )));
                }
                (Some(_), _) => {
                    if ui.button(open).clicked() {
                        *pick = Some(Pick::Shot(url.clone(), date.clone()));
                    }
                }
                (None, _) if screen.locating() => {
                    ui.label(mute(t(
                        lang,
                        "絵の位置を読み込み中…（WACZ の索引）",
                        "Locating the screenshot… (the WACZ index)",
                    )));
                }
                (None, _) if !trace::reads_screenshots(answer) => {
                    ui.label(mute(t(
                        lang,
                        "この WACZ を見る許可がありません（絵は WACZ の中のレコードです）",
                        "You may not view this WACZ (the screenshots are records inside it)",
                    )));
                }
                (None, _) => {
                    ui.label(
                        RichText::new(t(
                            lang,
                            "WACZ の索引に、この絵のレコードが見つかりません",
                            "The WACZ index has no record for this screenshot",
                        ))
                        .color(palette.warn)
                        .small(),
                    );
                }
            }
        });
    }
    if let Some(said) = &screen.locate_said {
        ui.label(RichText::new(said.as_str()).color(palette.warn).small());
    }
    for (stage, skipped) in trace::skip_lines(&shots) {
        ui.label(mute(&text::trace_no_shot(lang, stage.as_deref(), &skipped)));
    }
    if shots.iter().any(Shot::kept) {
        ui.label(mute(t(
            lang,
            "節目のスクリーンショットは、BrowserHive WACZ の中の記録（WARC の resource レコード）です。署名した WACZ では、署名の下にあります。",
            "Stage screenshots are records inside the BrowserHive WACZ (WARC resource records). In a signed WACZ, the signature covers them.",
        )));
    }
}

/// 失敗の時点の絵（答えが、在ると言う取り込みだけ）。
fn failure(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (screen, answer): (&Trace, &Answer),
    pick: &mut Option<Pick>,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    if !answer
        .capture
        .as_ref()
        .is_some_and(|capture| capture.failure_screenshot)
    {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(t(lang, "失敗の時点の絵", "Screenshot at the failure"));
        if let Some(said) = &screen.failure.said {
            let said = match lang {
                Lang::Ja => format!("失敗の時点の絵を読めません: {said}"),
                Lang::En => format!("Could not read the screenshot at the failure: {said}"),
            };
            ui.label(RichText::new(said).color(palette.bad).small());
        }
        match &screen.failure.got {
            Some(shot @ FailureShot::Image(_)) => {
                ui.label(mute(&text::trace_failure_shot(lang, shot)));
                let open = t(
                    lang,
                    "失敗の時点の絵を新しいタブで開く",
                    "Open the screenshot at the failure in a new tab",
                );
                if ui.button(open).clicked() {
                    *pick = Some(Pick::FailureShot);
                }
            }
            Some(shot) => {
                let said = text::trace_failure_shot(lang, shot);
                ui.label(RichText::new(said).color(palette.warn).small());
            }
            None if screen.failure_missing => {
                ui.label(mute(t(
                    lang,
                    "失敗の時点の絵がありません（capture-ledger が 404 を返しました）",
                    "There is no screenshot at the failure (the ledger answered 404)",
                )));
            }
            None if screen.failure.busy() => {
                ui.label(mute(t(
                    lang,
                    "失敗の時点の絵を読み込み中…",
                    "Loading the screenshot at the failure…",
                )));
            }
            None => {}
        }
    });
    ui.label(mute(t(
        lang,
        "失敗の時点の絵は、WACZ の外のファイルです。署名の下にありません。",
        "The screenshot at the failure is a file outside the WACZ. The signature does not cover it.",
    )));
}

/// 要求の並び: 数・並べ方・絞り・1 行に、始まり・状態か種類・長さ・棒・URL。
fn request_list(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (lines, requests, end): (&[TraceLine], &[Request], f64),
    counts: &trace::Counts,
    (sort, only_trouble, picked): (&mut Sort, &mut bool, &mut Option<usize>),
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    ui.horizontal_wrapped(|ui| {
        ui.label(format!("{} {}", t(lang, "要求", "Requests"), counts.total));
        for (kind, n) in trace::REQUEST_KINDS.iter().zip(counts.by_kind) {
            if n > 0.0 {
                let said = format!("{} {n}", text::trace_outcome(lang, kind));
                ui.label(
                    RichText::new(said)
                        .color(request_color(palette, kind))
                        .small(),
                );
            }
        }
        if counts.dropped > 0.0 {
            let dropped = counts.dropped;
            ui.label(mute(&match lang {
                Lang::Ja => format!("上限で捨てた行 {dropped}（上の数には入っています）"),
                Lang::En => {
                    format!("Lines dropped at the limit {dropped} (included in the counts above)")
                }
            }));
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(mute(t(lang, "並べ方", "Order")));
        ui.selectable_value(sort, Sort::Start, t(lang, "始まりの順", "By start"));
        ui.selectable_value(sort, Sort::Longest, t(lang, "長い順", "Longest first"));
        ui.checkbox(
            only_trouble,
            t(
                lang,
                "失敗と終わらなかった物だけ",
                "Only failed and unfinished",
            ),
        );
    });
    let shown: Vec<Request> = trace::sorted(requests, *sort)
        .into_iter()
        .filter(|one| !*only_trouble || trace::troubled(one))
        .collect();
    if shown.is_empty() {
        ui.label(mute(t(
            lang,
            "当たる要求はありません",
            "No request matches",
        )));
        return;
    }
    // 状態の升と、長さの升は、行に依らない幅にする（字の幅で、後ろの帯と URL の始まりが、行ごとに動かないように）。
    // 幅は、出うる字のうち、いちばん広い物（結末の名・3 桁の状態・長さの字の見本）から取る。
    let small = egui::TextStyle::Small.resolve(ui.style()).size;
    let wide = |ui: &Ui, text: String, family: egui::FontFamily| {
        let font = FontId::new(small, family);
        ui.painter().layout_no_wrap(text, font, palette.fg).size().x
    };
    let state_width = trace::REQUEST_KINDS
        .iter()
        .map(|kind| text::trace_outcome(lang, kind))
        .chain(std::iter::once("599".to_owned()))
        .map(|name| wide(ui, name, egui::FontFamily::Proportional))
        .fold(0.0_f32, f32::max)
        + ui.spacing().button_padding.x * 2.0;
    let length_width = [999.0, 59_999.0, 3_599_999.0]
        .into_iter()
        .map(|ms| {
            wide(
                ui,
                text::trace_length(lang, ms),
                egui::FontFamily::Monospace,
            )
        })
        .fold(0.0_f32, f32::max);
    ScrollArea::vertical()
        .id_salt("trace-requests")
        .max_height(LIST_HEIGHT)
        .show(ui, |ui| {
            for one in &shown {
                let Some(line) = lines.get(one.index) else {
                    continue;
                };
                let color = request_color(palette, &one.kind);
                ui.horizontal(|ui| {
                    let start = RichText::new(format!("{:>7}", trace::seconds(one.from_ms)));
                    ui.label(start.monospace().color(palette.mute).small());
                    // 状態（応答の番号）か、種類。
                    let state = match line.response.as_ref().and_then(|reply| reply.status) {
                        Some(status) if one.kind == "finished" || one.kind == "redirected" => {
                            status.to_string()
                        }
                        _ => text::trace_outcome(lang, &one.kind),
                    };
                    let on = *picked == Some(one.index);
                    let state = RichText::new(state).color(color).small();
                    let left = Layout::left_to_right(Align::Center);
                    if cell(ui, state_width, left, |ui| ui.selectable_label(on, state)).clicked() {
                        *picked = (!on).then_some(one.index);
                    }
                    let length = match one.shape {
                        Shape::Bar => text::trace_length(lang, one.to_ms - one.from_ms),
                        _ => "—".to_owned(),
                    };
                    // 長さは、右に寄せる（桁が揃う）。
                    let right = Layout::right_to_left(Align::Center);
                    cell(ui, length_width, right, |ui| {
                        ui.label(RichText::new(length).monospace().small())
                    });
                    let (track, _) = ui.allocate_exact_size(
                        egui::vec2(BAR_WIDTH, ROW_HEIGHT - 6.0),
                        Sense::hover(),
                    );
                    ui.painter()
                        .rect_filled(track, 0.0, palette.panel.gamma_multiply(0.6));
                    let left = at(track, one.from_ms, end);
                    let right = at(track, one.to_ms, end).max(left + 2.0);
                    let mark = Rect::from_min_max(
                        egui::pos2(left, track.top()),
                        egui::pos2(right, track.bottom()),
                    );
                    match one.shape {
                        Shape::Bar => ui.painter().rect_filled(mark, 0.0, color),
                        // 終わらなかった行と、終わりを知らない行は、中抜き。
                        _ => ui.painter().rect_stroke(
                            mark,
                            0.0,
                            Stroke::new(1.0, color),
                            egui::StrokeKind::Inside,
                        ),
                    };
                    ui.add(
                        Label::new(RichText::new(line.url.as_str()).monospace().small()).extend(),
                    );
                });
            }
        });
}

/// 決めた幅の升に、部品を置く（中身の幅に依らず、後ろの部品の始まりを、行ごとに揃える）。
fn cell<R>(ui: &mut Ui, width: f32, layout: Layout, add: impl FnOnce(&mut Ui) -> R) -> R {
    let size = egui::vec2(width, ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.set_width(width);
        add(ui)
    })
    .inner
}

/// 選んだ要求の欄。
fn request_panel(ui: &mut Ui, lang: Lang, palette: &Palette, line: &TraceLine, one: &Request) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    Grid::new("trace-request")
        .num_columns(2)
        .spacing([14.0, 3.0])
        .show(ui, |ui| {
            let mut put = |name: &str, value: &str| {
                ui.label(mute(name));
                ui.add(Label::new(RichText::new(value).monospace().small()).wrap());
                ui.end_row();
            };
            let url = match (line.url_cut, lang) {
                (false, _) => line.url.clone(),
                (true, Lang::Ja) => format!("{}（長いので切ってあります）", line.url),
                (true, Lang::En) => format!("{} (cut: too long)", line.url),
            };
            put(t(lang, "要求", "Request"), &url);
            put(
                t(lang, "結末", "Outcome"),
                &text::trace_outcome(lang, &one.kind),
            );
            let start = text::trace_seconds(lang, one.from_ms);
            put(
                t(lang, "始まり", "Start"),
                &match lang {
                    Lang::Ja => format!("{start}（取り込みの始まりから）"),
                    Lang::En => format!("{start} (from the start of the capture)"),
                },
            );
            if let Some(sent) = &line.started_at {
                put(
                    t(lang, "送り出した時刻", "Sent at"),
                    &match lang {
                        Lang::Ja => format!("{sent}（Chromium の時計）"),
                        Lang::En => format!("{sent} (Chromium's clock)"),
                    },
                );
            }
            let length = match one.shape {
                Shape::Bar => text::trace_length(lang, one.to_ms - one.from_ms),
                _ => text::trace_no_length(lang, &one.kind),
            };
            put(t(lang, "長さ", "Length"), &length);
            if let Some(timing) = trace::timing(line) {
                let parts = timing.parts.iter().chain([&timing.other_ms]);
                let said: Vec<String> = parts
                    .enumerate()
                    .filter(|(_, ms)| **ms > 0.0)
                    .map(|(at, ms)| {
                        format!(
                            "{} {}",
                            text::trace_timing(lang, at),
                            text::trace_length(lang, *ms)
                        )
                    })
                    .collect();
                put(t(lang, "内訳", "Breakdown"), &said.join(" · "));
            }
            if let Some(method) = &line.method {
                put("method", method);
            }
            if let Some(kind) = &line.resource_type {
                put(t(lang, "種類", "Resource type"), kind);
            }
            if let Some(reply) = &line.response {
                let mut said = reply
                    .status
                    .map(|status| status.to_string())
                    .unwrap_or_default();
                if let Some(protocol) = &reply.protocol {
                    said.push_str(&format!(" {protocol}"));
                }
                if reply.from_cache {
                    said.push_str(t(
                        lang,
                        "・キャッシュから読んだ",
                        " · served from the cache",
                    ));
                }
                put(t(lang, "応答", "Response"), said.trim());
            }
            if let Some(bytes) = line.encoded_bytes {
                put(
                    t(lang, "受け取ったバイト数", "Bytes received"),
                    &text::grouped(bytes as u64),
                );
            }
            if let Some(hop) = line.hop.filter(|hop| *hop > 0.0) {
                put(
                    t(lang, "リダイレクトの段", "Redirect hop"),
                    &hop.to_string(),
                );
            }
            if let Some(initiator) = &line.initiator {
                put(
                    t(lang, "呼び出し元", "Initiator"),
                    &text::trace_initiator(lang, initiator),
                );
            }
            if let Some(error) = &line.error {
                put(t(lang, "誤り", "Error"), error);
            }
            if let Some(record) = &line.record {
                put(t(lang, "レコード", "Record"), record);
            }
        });
}

/// ログ: 1 行に、秒・出どころ・重さ・文。
fn log(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (lines, answer): (&[LogLine], &Answer),
    only_trouble: &mut bool,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    ui.horizontal_wrapped(|ui| {
        ui.label(format!("{} {}", t(lang, "ログ", "Log"), lines.len()));
        if answer.log_dropped > 0.0 {
            let dropped = answer.log_dropped;
            ui.label(mute(&match lang {
                Lang::Ja => format!("上限で捨てた行 {dropped}"),
                Lang::En => format!("lines dropped at the limit {dropped}"),
            }));
        }
        if answer.log.is_some() {
            ui.checkbox(
                only_trouble,
                t(lang, "warn と error だけ", "Only warn and error"),
            );
        }
    });
    if answer.log.is_none() {
        ui.label(mute(t(
            lang,
            "この取り込みにログはありません（BrowserHive v24.0.0 より前の取り込み）。",
            "This capture has no log (a capture from before BrowserHive v24.0.0).",
        )));
        return;
    }
    ScrollArea::both()
        .id_salt("trace-log")
        .max_height(LIST_HEIGHT)
        .show(ui, |ui| {
            let troubled = |line: &&LogLine| {
                !*only_trouble || matches!(line.level.as_str(), "warn" | "warning" | "error")
            };
            for line in lines.iter().filter(troubled) {
                ui.horizontal(|ui| {
                    let at = line.ms.map_or_else(|| "—".to_owned(), trace::seconds);
                    ui.label(
                        RichText::new(format!("{at:>7}"))
                            .monospace()
                            .color(palette.mute)
                            .small(),
                    );
                    // スクリプトの行には、どの capture script かを添える。
                    match &line.by {
                        Some(by) => ui.label(mute(&format!("{} {by}", line.source))),
                        None => ui.label(mute(&line.source)),
                    };
                    let level = RichText::new(line.level.as_str()).small();
                    ui.label(level.color(level_color(palette, &line.level)));
                    let mut said = line.msg.clone();
                    if let Some(data) = &line.data {
                        // 1 行に収める（改行は、空白に）。
                        said.push_str("  ");
                        said.extend(
                            data.chars()
                                .take(400)
                                .map(|c| if c == '\n' { ' ' } else { c }),
                        );
                    }
                    if line.truncated {
                        said.push_str(t(lang, " …（切ってある）", " … (cut)"));
                    }
                    ui.add(Label::new(RichText::new(said).monospace().small()).extend());
                });
            }
        });
}
