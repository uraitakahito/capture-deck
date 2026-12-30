//! 表の「WACZ の中身」の画面: 左に、中のファイルの木（大きさと、指摘の印）。右に、選んだファイルの中身 —— 行の窓か、
//! WARC のレコードの一覧。下の枠に、押した 1 行（欄に割った物）と、レコード 1 本（見出しと本文）。
//!
//! 中身を読むのは、検証の daemon。画面は、**字として出すだけ**（WACZ の中身は、撮った相手の site の物で、書いた人を
//! 信じられない）。絵の本文は、ここに出さず、新しいタブで開く。
//!
//! 人がした事（木のファイル・行・レコードを押した、「続きを読む」）は、`screen.pick` に書く。種別の絞りは、
//! `screen.filter` に書く。
use std::borrow::Cow;

use capture_deck_core::check::{Entry, Report, Severity, Warcinfo};
use capture_deck_core::screen::{Profile, Screen};
use capture_deck_core::wacz::{self, Body, LineDetail, Marker, RecordDetail};
use egui::{Grid, Label, Panel, RichText, ScrollArea, Ui};

use super::{TableActs, check};
use crate::app::screens::Source;
use crate::app::screens::wacz::{Pick, Wacz};
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 1 行・本文の字を、画面に出す長さの上限（byte）。越えた分は、出さない（描くたびに組む字を、際限なく受けない）。
const SHOWN_BYTES: usize = 64 * 1024;

/// 字を、[`SHOWN_BYTES`] までに切る（字の境で）。切ったかも返す。
fn clip(text: &str) -> (Cow<'_, str>, bool) {
    if text.len() <= SHOWN_BYTES {
        return (Cow::Borrowed(text), false);
    }
    let mut end = SHOWN_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (Cow::Borrowed(&text[..end]), true)
}

/// 字を、そのまま（等幅で、折り返して）出す。長すぎる字は、頭だけ出して、そう言う。
fn raw(ui: &mut Ui, lang: Lang, palette: &Palette, text: &str) {
    let (shown, cut) = clip(text);
    ui.add(Label::new(RichText::new(shown).monospace()).wrap());
    if cut {
        ui.label(
            RichText::new(t(
                lang,
                "（画面には、頭の 64 KiB だけを出している）",
                "(only the first 64 KiB is shown here)",
            ))
            .color(palette.mute)
            .small(),
        );
    }
}

/// 画面を描く。
pub fn show(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    screen: &mut Wacz,
    source: Source,
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    if ui
        .link(t(lang, "← アーカイブへ", "← Back to the archive"))
        .clicked()
    {
        acts.go = Some(Screen::Archive(screen.archive.clone()));
    }
    ui.heading(format!(
        "WACZ / {}",
        screen.archive.chars().take(8).collect::<String>()
    ));
    if source == Source::Sample {
        ui.label(mute(t(
            lang,
            "作り物のデータ（どのアーカイブにも、同じ作り物の WACZ を出す）",
            "Sample data (the same made-up WACZ for every archive)",
        )));
    }
    if screen.asking() && source != Source::Unknown {
        ui.label(mute(t(lang, "検証している…", "Validating…")));
    }
    if let Some(said) = &screen.report_said {
        ui.label(RichText::new(said).color(palette.bad));
    }
    let mut pick = None;
    let mut filter = None;
    let mut jump = screen.jump;
    if let Some(report) = &screen.report {
        // 結論は、検証の画面と同じ言い方。中身は、link の先の検証の画面で読む。
        ui.horizontal_wrapped(|ui| {
            let (said, color) = check::verdict_text(lang, palette, report);
            ui.label(RichText::new(said).color(color).strong());
            if ui
                .link(t(lang, "検証の画面で見る", "Open the validation view"))
                .clicked()
            {
                acts.go = Some(Screen::Check {
                    archive: screen.archive.clone(),
                    profile: Profile::Spec,
                });
            }
            ui.label(mute(&check::about_text(report)));
        });
        ui.separator();
        Panel::left("wacz-tree")
            .default_size(320.0)
            .min_size(200.0)
            .show(ui, |ui| {
                ScrollArea::both()
                    .id_salt("wacz-tree-scroll")
                    .auto_shrink(false)
                    .show(ui, |ui| tree(ui, lang, palette, screen, report, &mut pick));
            });
        let chosen = screen.selected.as_deref().filter(|_| !screen.missing);
        let line_open =
            chosen.is_some_and(|path| !wacz::is_warc(path)) && screen.named_line.is_some();
        if chosen.is_some() && (line_open || screen.record_at.is_some()) {
            Panel::bottom("wacz-detail")
                .default_size(260.0)
                .min_size(120.0)
                .show(ui, |ui| {
                    ScrollArea::both()
                        .id_salt("wacz-detail-scroll")
                        .auto_shrink(false)
                        .show(ui, |ui| {
                            detail(ui, lang, palette, screen, (source, line_open), &mut pick);
                        });
                });
        }
        let env = (lang, palette);
        content(
            ui,
            env,
            screen,
            report,
            (&mut pick, &mut filter, &mut jump),
            acts,
        );
    }
    screen.jump = jump;
    if let Some(filter) = filter {
        screen.filter = filter;
    }
    if pick.is_some() {
        screen.pick = pick;
    }
}

/// 左の木。在るファイルは、押せる。
fn tree(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    screen: &Wacz,
    report: &Report,
    pick: &mut Option<Pick>,
) {
    for row in &screen.rows {
        let entry = row.entry.and_then(|at| report.entries.get(at));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.label(
                RichText::new(row.connector.as_str())
                    .monospace()
                    .color(palette.mute),
            );
            let name = RichText::new(row.name.as_str()).monospace();
            match entry {
                // 押せるのは、在るファイルで、URL に書ける path の物。
                Some(entry) if entry.present && wacz::is_path(&row.path) => {
                    let on = screen.selected.as_deref() == Some(row.path.as_str());
                    if ui.selectable_label(on, name).clicked() {
                        *pick = Some(Pick::Entry(row.path.clone()));
                    }
                }
                Some(_) => {
                    ui.label(name.color(palette.mute));
                }
                None => {
                    ui.label(name);
                }
            }
            let Some(entry) = entry else {
                return;
            };
            if let Some(size) = entry.size.filter(|_| entry.present) {
                let size = format!("  {}", wacz::format_bytes(size));
                ui.label(RichText::new(size).color(palette.mute).small());
            }
            let marker = wacz::marker(entry);
            if marker != Marker::None {
                let color = if marker == Marker::Warning {
                    palette.warn
                } else {
                    palette.bad
                };
                let glyph = format!("  {}", text::wacz_marker(lang, marker));
                ui.label(RichText::new(glyph).color(color).small());
            }
        });
    }
}

/// 右の中身: 選んだファイルの見出しと、行の窓か、レコードの一覧。
fn content(
    ui: &mut Ui,
    (lang, palette): (Lang, &Palette),
    screen: &Wacz,
    report: &Report,
    (pick, filter, jump): (&mut Option<Pick>, &mut Option<Option<String>>, &mut bool),
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    let Some(path) = screen.selected.as_deref() else {
        ui.label(mute(t(
            lang,
            "左の木から、ファイルを選ぶ",
            "Pick a file in the tree on the left",
        )));
        return;
    };
    if screen.missing {
        ui.label(RichText::new(text::wacz_entry_gone(lang, path)).color(palette.warn));
        return;
    }
    let Some(entry) = report.entries.iter().find(|entry| entry.path == path) else {
        return;
    };
    let warc = wacz::is_warc(path);
    head(ui, lang, palette, (entry, report), (warc, screen));
    ui.separator();
    if warc {
        for record in report.warcinfo.iter().filter(|record| record.entry == path) {
            warcinfo(ui, lang, palette, record, acts);
        }
        records(ui, lang, palette, (screen, path), (pick, filter));
    } else {
        lines(ui, lang, palette, screen, (pick, jump));
    }
}

/// 選んだファイルの見出し: 名・大きさ・圧縮・なぜ要るか・指摘。
fn head(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (entry, report): (&Entry, &Report),
    (warc, screen): (bool, &Wacz),
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    let issues: Vec<_> = report
        .issues
        .iter()
        .filter(|issue| issue.entry.as_deref() == Some(entry.path.as_str()))
        .collect();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(entry.path.as_str()).strong());
        if let Some(size) = entry.size {
            ui.label(mute(&wacz::format_bytes(size)));
        }
        ui.label(mute(wacz::codec_name(entry.codec)));
        let section = entry.expected_section.as_deref();
        ui.label(mute(&text::wacz_expected(
            lang,
            &entry.expected_by,
            section,
        )));
        if warc {
            ui.label(mute(t(lang, "レコードの一覧", "Record list")));
        } else if screen.lines.got.as_ref().is_some_and(|got| got.gunzipped) {
            ui.label(mute(t(lang, "gzip 展開", "gunzipped")));
        }
        let found = RichText::new(text::wacz_findings(lang, issues.len())).small();
        ui.label(found.color(if issues.is_empty() {
            palette.mute
        } else {
            palette.warn
        }));
    });
    for issue in issues {
        ui.horizontal_wrapped(|ui| {
            let (name, color) = match issue.severity {
                Severity::Error => ("error", palette.bad),
                Severity::Warning | Severity::Other => ("warning", palette.warn),
                Severity::Info => ("info", palette.mute),
            };
            ui.label(RichText::new(name).color(color).small());
            ui.label(RichText::new(issue.rule.as_str()).monospace().small());
            ui.label(RichText::new(issue.message.as_str()).small());
        });
    }
}

/// 行の窓: 1 行に、行の番号（押せる）と、その行の字。名指した行に、印を付けて、そこまで巻く。
fn lines(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    screen: &Wacz,
    (pick, jump): (&mut Option<Pick>, &mut bool),
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    if let Some(said) = &screen.lines.said {
        ui.label(RichText::new(text::script_unreadable(lang, said)).color(palette.bad));
    }
    let Some(got) = &screen.lines.got else {
        if screen.lines.busy() {
            ui.label(mute(t(lang, "読んでいる…", "Loading…")));
        }
        return;
    };
    ScrollArea::both()
        .id_salt("wacz-lines")
        .auto_shrink(false)
        .show(ui, |ui| {
            for line in &got.lines {
                let on = screen.named_line == Some(line.n);
                ui.horizontal(|ui| {
                    let number = RichText::new(format!("{:>5}", line.n + 1))
                        .monospace()
                        .color(if on { palette.accent } else { palette.mute });
                    let shown = ui.add(Label::new(number).sense(egui::Sense::click()));
                    if shown.clicked() {
                        *pick = Some(Pick::Line(line.n));
                    }
                    if on && std::mem::take(jump) {
                        shown.scroll_to_me(Some(egui::Align::Center));
                    }
                    let mut said = RichText::new(text::wacz_line(lang, line)).monospace();
                    if line.binary {
                        said = said.color(palette.mute);
                    }
                    if on {
                        said = said.background_color(palette.panel).strong();
                    }
                    ui.add(Label::new(said).extend());
                });
            }
            if let Some(next) = got.next {
                let more = egui::Button::new(text::wacz_more_lines(lang, next));
                if ui.add_enabled(!screen.lines.busy(), more).clicked() {
                    *pick = Some(Pick::MoreLines);
                }
            }
        });
}

/// warcinfo のレコード 1 件の枠。名前と値は、WARC が書いたまま。3 列目は、名前が Dublin Core の語か、WARC の
/// warcinfo の欄の時の、表示名と、その定義への link（どちらでもない名前は、空）。
fn warcinfo(ui: &mut Ui, lang: Lang, palette: &Palette, record: &Warcinfo, acts: &mut TableActs) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    ui.label(mute(&text::wacz_warcinfo_tag(lang, record)));
    let Some(fields) = &record.fields else {
        let kind = record.content_type.as_deref();
        ui.label(mute(&text::wacz_warcinfo_note(lang, kind)));
        return;
    };
    Grid::new(("wacz-warcinfo", record.index))
        .num_columns(3)
        .spacing([14.0, 3.0])
        .show(ui, |ui| {
            for field in fields {
                ui.label(
                    RichText::new(field.name.as_str())
                        .monospace()
                        .color(palette.accent),
                );
                ui.label(RichText::new(field.value.as_str()).monospace());
                match (&field.label, &field.reference) {
                    (Some(label), Some(url)) => {
                        let link = RichText::new(format!("{label} ↗")).small();
                        if ui.link(link).clicked() {
                            acts.open = Some(url.clone());
                        }
                    }
                    _ => {
                        ui.label("");
                    }
                }
                ui.end_row();
            }
        });
    ui.add_space(4.0);
}

/// レコードの一覧: 種別の絞りと、表。行の種別を押すと、そのレコードを開く。
fn records(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (screen, path): (&Wacz, &str),
    (pick, filter): (&mut Option<Pick>, &mut Option<Option<String>>),
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    let mono = |text: &str| RichText::new(text).monospace();
    if let Some(said) = &screen.records.said {
        ui.label(RichText::new(text::script_unreadable(lang, said)).color(palette.bad));
    }
    let Some(got) = &screen.records.got else {
        if screen.records.busy() {
            ui.label(mute(t(lang, "読んでいる…", "Loading…")));
        }
        return;
    };
    // 種別の絞り。数は、読んだ窓の中の数（本の全部の数は、「すべて」の右）。
    ui.horizontal_wrapped(|ui| {
        let all = text::wacz_all(lang, got.records.len(), got.total, got.next.is_some());
        if ui
            .selectable_label(screen.filter.is_none(), RichText::new(all).small())
            .clicked()
        {
            *filter = Some(None);
        }
        for (class, count) in wacz::class_counts(&got.records) {
            let chip = format!("{} {count}", text::wacz_type(lang, &class));
            let on = screen.filter.as_deref() == Some(class.as_str());
            if ui
                .selectable_label(on, RichText::new(chip).small())
                .clicked()
            {
                *filter = Some(Some(class));
            }
        }
        ui.label(mute(t(
            lang,
            "▪ 索引が指す · ▫ 索引に無い",
            "▪ in the index · ▫ not in the index",
        )));
    });
    ScrollArea::both()
        .id_salt("wacz-records")
        .auto_shrink(false)
        .show(ui, |ui| {
            Grid::new("wacz-records-grid")
                .striped(true)
                .num_columns(5)
                .spacing([14.0, 4.0])
                .show(ui, |ui| {
                    for head in [
                        "",
                        t(lang, "種別", "Type"),
                        t(lang, "状態", "Status"),
                        "content-type",
                        "URI",
                    ] {
                        ui.label(mute(head));
                    }
                    ui.end_row();
                    let shown = got.records.iter().filter(|record| {
                        screen
                            .filter
                            .as_ref()
                            .is_none_or(|class| record.class() == *class)
                    });
                    for record in shown {
                        ui.label(mono(if record.indexed { "▪" } else { "▫" }));
                        let on = screen
                            .record_at
                            .as_ref()
                            .is_some_and(|(of, offset, length)| {
                                of == path && (*offset, *length) == (record.offset, record.length)
                            });
                        let kind = text::wacz_type(lang, &record.class());
                        if ui.selectable_label(on, kind).clicked() {
                            *pick = Some(Pick::Record {
                                path: path.to_owned(),
                                offset: record.offset,
                                length: record.length,
                            });
                        }
                        let status = record.status.map(|status| status.to_string());
                        ui.label(mono(status.as_deref().unwrap_or("")));
                        ui.label(mono(record.mime_text()));
                        let uri = record.uri.as_deref().unwrap_or("");
                        ui.add(Label::new(mono(uri)).extend());
                        ui.end_row();
                    }
                });
            if let Some(next) = got.next {
                let more = egui::Button::new(text::wacz_more_records(lang, next, got.total));
                if ui.add_enabled(!screen.records.busy(), more).clicked() {
                    *pick = Some(Pick::MoreRecords);
                }
            }
        });
}

/// 下の枠: 押した 1 行と、開いたレコード 1 本。
fn detail(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    screen: &Wacz,
    (source, line_open): (Source, bool),
    pick: &mut Option<Pick>,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    if let Some(n) = screen.named_line.filter(|_| line_open) {
        if let Some(said) = &screen.line.said {
            ui.label(RichText::new(text::script_unreadable(lang, said)).color(palette.bad));
        }
        match &screen.line.got {
            Some(line) => one_line(ui, lang, palette, (n, line), pick),
            None if screen.line.busy() => {
                ui.label(mute(t(lang, "読んでいる…", "Loading…")));
            }
            None => {}
        }
    }
    let Some((path, offset, length)) = &screen.record_at else {
        return;
    };
    if line_open {
        ui.separator();
    }
    ui.label(mute(&text::wacz_record_tag(lang, path, *offset, *length)));
    if let Some(said) = &screen.record.said {
        ui.label(RichText::new(text::script_unreadable(lang, said)).color(palette.bad));
    }
    match &screen.record.got {
        Some(record) => one_record(ui, lang, palette, record, source, pick),
        None if screen.record.busy() => {
            ui.label(mute(t(lang, "読んでいる…", "Loading…")));
        }
        None => {}
    }
}

/// 1 行を、丸ごと。欄は、検証の daemon が割った物 —— daemon が付けた名前と、データが名乗った名前を、色で分ける。
fn one_line(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (n, line): (u64, &LineDetail),
    pick: &mut Option<Pick>,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    ui.label(mute(&text::wacz_line_tag(lang, n, line)));
    if line.fields.is_empty() {
        if line.binary {
            let size = wacz::format_bytes(line.bytes);
            ui.label(RichText::new(format!("(binary · {size})")).monospace());
        } else {
            raw(ui, lang, palette, &line.text);
        }
        return;
    }
    Grid::new("wacz-line-fields")
        .num_columns(2)
        .spacing([14.0, 3.0])
        .show(ui, |ui| {
            for field in &line.fields {
                let color = if field.from_json {
                    palette.accent
                } else {
                    palette.mute
                };
                ui.label(RichText::new(field.label.as_str()).monospace().color(color));
                let (value, _) = clip(&field.value);
                ui.add(Label::new(RichText::new(value).monospace()).wrap());
                ui.end_row();
            }
        });
    if let Some((path, offset, length)) = wacz::record_opener(&line.fields) {
        let open = text::wacz_open_record(lang, &path, offset, length);
        if ui.button(open).clicked() {
            *pick = Some(Pick::Record {
                path,
                offset,
                length,
            });
        }
    }
}

/// レコード 1 本。見出しは、字。本文は、字か、絵（新しいタブで開く）か、大きさだけ。
fn one_record(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    record: &RecordDetail,
    source: Source,
    pick: &mut Option<Pick>,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    let joined = |headers: &[(String, String)]| {
        headers
            .iter()
            .map(|(name, value)| format!("{name}: {value}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    raw(ui, lang, palette, &joined(&record.warc));
    if record.http_status.is_some() || !record.http.is_empty() {
        ui.add_space(4.0);
        let mut http = record.http_status.clone().unwrap_or_default();
        if !record.http.is_empty() {
            if !http.is_empty() {
                http.push('\n');
            }
            http.push_str(&joined(&record.http));
        }
        raw(ui, lang, palette, &http);
    }
    let Some(body) = &record.body else {
        return;
    };
    ui.add_space(4.0);
    match body {
        Body::Text { content, .. } => {
            raw(ui, lang, palette, content);
            let said = text::wacz_body(lang, body);
            if !said.is_empty() {
                ui.label(mute(&said));
            }
        }
        Body::Image { .. } => {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(text::wacz_body(lang, body)).monospace());
                // 絵は、この画面に出さず、新しいタブで開く。作り物のデータには、絵が無い。
                if source == Source::Live {
                    let open = t(lang, "絵を新しいタブで開く", "Open the image in a new tab");
                    if ui.button(open).clicked() {
                        *pick = Some(Pick::Image);
                    }
                } else if source == Source::Sample {
                    ui.label(mute(t(
                        lang,
                        "（作り物のデータには、絵が無い）",
                        "(the sample data has no image)",
                    )));
                }
            });
        }
        Body::Binary { .. } | Body::Other(_) => {
            ui.label(RichText::new(text::wacz_body(lang, body)).monospace());
        }
    }
}
