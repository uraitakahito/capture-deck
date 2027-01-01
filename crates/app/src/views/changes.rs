//! 表の「変化」の画面: 定期実行の回の、前回からの変化。回の一覧と、回 1 本（左に目次・右に 1 ページの差分）。
//!
//! 比べるのも、要約するのも、capture-ledger。**Claude の字（回の 1 行・ページの 1 行・引用）は、読みで、証拠では
//! ない**ので、出す所では、必ずそう言う。証拠は、差分の行と、前と今の取り込み。
use capture_deck_core::archives::local_clock;
use capture_deck_core::changes::{self, Detail, Entry, Kind, Page, Run, TocRow};
use capture_deck_core::screen::Screen;
use egui::{Color32, Grid, Panel, RichText, ScrollArea, Ui};

use super::TableActs;
use crate::app::screens::Source;
use crate::app::screens::changes::Changes;
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 目次の行の、URL の字を切る長さ。
const TOC_CHARS: usize = 60;

/// 画面が要る、周りの物（読む先・その時刻の、端末の暦の UTC からのずれ）。
pub type Env = (Source, fn(i64) -> i32);

pub(super) fn color(palette: &Palette, kind: Kind) -> Color32 {
    match kind {
        Kind::Plain => palette.fg,
        Kind::Ok => palette.ok,
        Kind::Warn | Kind::Run => palette.warn,
        Kind::Content => palette.accent,
        Kind::Bad => palette.bad,
    }
}

/// 回の時刻の字（端末の暦。本来の時刻から 1 分以上遅れた回は、本来の時刻と遅れを添える）。
fn run_time(lang: Lang, run: &Run, offset: fn(i64) -> i32) -> String {
    let clock = |at: i64| local_clock(at, offset(at));
    let Some(started) = run.started_ms.map(clock) else {
        return "—".to_owned();
    };
    let due = run.scheduled_ms.map(clock);
    // 遅れの言い方は、定期実行の回の表と同じ（「5 分遅れ」）。
    let delay = run.delay().map(|delay| {
        let late = text::span(lang, delay);
        match lang {
            Lang::Ja => format!("{late}遅れ"),
            Lang::En => format!("{late} late"),
        }
    });
    match (due, delay) {
        (Some(due), Some(delay)) => text::change_run_time(lang, &started, Some((&due, &delay))),
        _ => text::change_run_time(lang, &started, None),
    }
}

/// 変化の画面を描く。`crawl` が在れば、回 1 本。無ければ、回の一覧。
pub fn show(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    crawl: Option<&str>,
    screen: &mut Changes,
    env: Env,
    acts: &mut TableActs,
) {
    if env.0 == Source::Sample {
        ui.label(
            RichText::new(t(
                lang,
                "作り物のデータ（作り物の変化を出す）",
                "Sample data (made-up changes)",
            ))
            .color(palette.mute)
            .small(),
        );
    }
    match crawl {
        None => list(ui, lang, palette, screen, env, acts),
        Some(crawl) => one(ui, lang, palette, crawl, screen, env, acts),
    }
}

/// URL の履歴の画面へ移る link（URL が、画面の path に書ける字の時だけ）。
pub(super) fn history_link(ui: &mut Ui, lang: Lang, url: &str, acts: &mut TableActs) {
    if capture_deck_core::history::is_url(url)
        && ui
            .link(RichText::new(t(lang, "履歴", "History")).small())
            .on_hover_text(t(
                lang,
                "この URL の履歴を開く",
                "Open the history of this URL",
            ))
            .clicked()
    {
        acts.go = Some(Screen::History {
            url: url.to_owned(),
            before: None,
            after: None,
        });
    }
}

/// 回の一覧。
fn list(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    screen: &mut Changes,
    (source, offset): Env,
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    // URL を書いて、その URL の履歴（同じ URL の取り込みの一覧と、2 本の差分）を開く。
    ui.horizontal(|ui| {
        let name = ui.label(mute(t(
            lang,
            "URL の履歴を開く",
            "Open the history of a URL",
        )));
        let field = ui
            .add(
                egui::TextEdit::singleline(&mut screen.history_url)
                    .hint_text("https://example.com/")
                    .desired_width(420.0),
            )
            .labelled_by(name.id);
        let entered = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        let url = screen.history_url.trim();
        let can = capture_deck_core::history::is_url(url);
        let pressed = ui
            .add_enabled(can, egui::Button::new(t(lang, "開く", "Open")).small())
            .clicked();
        if can && (pressed || entered) {
            acts.go = Some(Screen::History {
                url: url.to_owned(),
                before: None,
                after: None,
            });
        }
    });
    if let Some(said) = &screen.list.said {
        ui.label(RichText::new(text::changes_unreadable(lang, said)).color(palette.bad));
    }
    let Some(runs) = &screen.list.got else {
        if screen.list.busy() && source != Source::Unknown {
            ui.label(mute(t(lang, "読んでいる…", "Loading…")));
        }
        return;
    };
    if runs.is_empty() {
        if screen.list.said.is_none() {
            ui.label(mute(t(
                lang,
                "まだ比べた回がありません。定期実行の回が 2 回撮れると、ここに前回からの変化が出ます。",
                "No runs have been compared yet. Once two runs of a schedule have been captured, the changes since the previous run appear here.",
            )));
        }
        return;
    }
    ScrollArea::both().show(ui, |ui| {
        Grid::new("changes-runs")
            .striped(true)
            .num_columns(4)
            .spacing([18.0, 10.0])
            .show(ui, |ui| {
                for head in [
                    t(lang, "予定", "Schedule"),
                    t(lang, "始まった", "Started"),
                    t(lang, "変化", "Change"),
                    t(
                        lang,
                        "Claude の 1 行（証拠ではない）",
                        "Claude's line (not evidence)",
                    ),
                ] {
                    ui.label(mute(head));
                }
                ui.end_row();
                for run in runs {
                    ui.label(run.schedule.as_str());
                    // 始まった時刻から、その回の変化へ移る（id が、URL に書ける形の時だけ）。
                    let time = run_time(lang, run, offset);
                    if !capture_deck_core::screen::is_id(&run.crawl) {
                        ui.label(time);
                    } else if ui.link(time).clicked() {
                        acts.go = Some(Screen::Changes {
                            crawl: Some(run.crawl.clone()),
                            page: None,
                        });
                    }
                    ui.label(
                        RichText::new(text::change(lang, &run.change))
                            .color(color(palette, run.change.kind())),
                    );
                    match (&run.change.headline, run.restricted) {
                        (Some(headline), _) => ui.label(headline.as_str()),
                        (None, true) => ui.label(mute(t(
                            lang,
                            "（閲覧権限のない WACZ を含む回）",
                            "(a run with a WACZ you may not view)",
                        ))),
                        (None, false) => ui.label(""),
                    };
                    ui.end_row();
                }
            });
    });
}

/// 回 1 本: 頭・左の目次・右の 1 ページ。
fn one(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    crawl: &str,
    screen: &mut Changes,
    (source, offset): Env,
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    if ui.link(t(lang, "← 変化の一覧", "← Change list")).clicked() {
        acts.go = Some(Screen::Changes {
            crawl: None,
            page: None,
        });
    }
    if let Some(said) = &screen.detail.said {
        ui.label(RichText::new(text::changes_unreadable(lang, said)).color(palette.bad));
    }
    let Changes {
        detail,
        page: named,
        quote,
        jump,
        ..
    } = screen;
    let Some(detail) = &detail.got else {
        if detail.busy() && source != Source::Unknown {
            ui.label(mute(t(lang, "読んでいる…", "Loading…")));
        }
        return;
    };
    head(ui, lang, palette, detail, offset);
    let toc = changes::toc(detail);
    let (shown, missing) = changes::pick(&toc, named.as_deref());
    // ページを名指す行き先（id が、URL に書ける形の時だけ）。
    let go = |row: &TocRow| {
        row.id
            .as_ref()
            .filter(|id| capture_deck_core::screen::is_id(id))
            .map(|id| Screen::Changes {
                crawl: Some(crawl.to_owned()),
                page: Some(id.clone()),
            })
    };
    Panel::left("changes-toc")
        .default_size(420.0)
        .min_size(220.0)
        .show(ui, |ui| {
            ui.label(mute(&text::change_toc(lang, detail.run.change.compared)));
            ScrollArea::vertical()
                .id_salt("changes-toc-scroll")
                .show(ui, |ui| {
                    for (at, row) in toc.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(text::change_mark(lang, &row.mark))
                                    .color(color(palette, row.mark.kind()))
                                    .small(),
                            );
                            let url: String = if row.url.chars().count() > TOC_CHARS {
                                let head: String = row.url.chars().take(TOC_CHARS - 1).collect();
                                format!("{head}…")
                            } else {
                                row.url.clone()
                            };
                            let name = RichText::new(url).monospace();
                            if ui
                                .selectable_label(shown == Some(at), name)
                                .on_hover_text(row.url.as_str())
                                .clicked()
                                && let Some(target) = go(row)
                            {
                                acts.go = Some(target);
                            }
                        });
                    }
                });
        });
    if missing {
        ui.label(
            RichText::new(t(
                lang,
                "名指したページはこの回にありません。先頭のページを出しています。",
                "The page you named is not in this run. Showing the first page.",
            ))
            .color(palette.warn),
        );
    }
    let Some(at) = shown else {
        let said = if toc.is_empty() {
            t(
                lang,
                "出せるページがありません。",
                "There are no pages to show.",
            )
        } else {
            t(
                lang,
                "どのページも前の回と同じでした。",
                "Every page was the same as in the previous run.",
            )
        };
        ui.label(mute(said));
        return;
    };
    // 前と次（「同じ」は、飛ばす）。
    let around = changes::neighbors(&toc, Some(at));
    ui.horizontal(|ui| {
        let prev = around.prev.and_then(|at| go(&toc[at]));
        let next = around.next.and_then(|at| go(&toc[at]));
        let back = egui::Button::new(t(lang, "← 前のページ", "← Previous page")).small();
        if ui.add_enabled(prev.is_some(), back).clicked() {
            acts.go = prev;
        }
        let forth = egui::Button::new(t(lang, "次のページ →", "Next page →")).small();
        if ui.add_enabled(next.is_some(), forth).clicked() {
            acts.go = next;
        }
        if let Some(index) = around.index {
            ui.label(mute(&format!("{index} / {}", around.total)));
        }
    });
    let row = &toc[at];
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(text::change_mark(lang, &row.mark))
                .color(color(palette, row.mark.kind()))
                .strong(),
        );
        ui.label(RichText::new(row.url.as_str()).monospace());
        // 同じ URL の、ほかの取り込みと比べるなら、URL の履歴へ。
        history_link(ui, lang, &row.url, acts);
    });
    match row.entry {
        Entry::Same(same) => {
            let same = &detail.unchanged[same];
            archive_links(ui, lang, (&same.before, &same.after), acts);
            ui.label(mute(t(
                lang,
                "前の回と同じ文字でした（空行と字下げだけの違いも、ここに入ります）。",
                "The text was the same as in the previous run (pages that differ only in blank lines and indentation count here too).",
            )));
        }
        Entry::Changed(changed) => {
            page_pane(
                ui,
                lang,
                palette,
                &detail.pages[changed],
                (quote, jump),
                acts,
            );
        }
    }
}

/// 回の頭: 予定の名・今回と前の回の時刻・回の変化・要約の出どころ。
fn head(ui: &mut Ui, lang: Lang, palette: &Palette, detail: &Detail, offset: fn(i64) -> i32) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    let run = &detail.run;
    ui.horizontal_wrapped(|ui| {
        let name = if run.schedule.is_empty() {
            t(lang, "予定", "Schedule")
        } else {
            run.schedule.as_str()
        };
        ui.label(RichText::new(name).strong());
        let now = run_time(lang, run, offset);
        let prev = detail.prev_started_ms.map(|at| local_clock(at, offset(at)));
        ui.label(text::change_runs(lang, &now, prev.as_deref()));
        ui.label(
            RichText::new(text::change(lang, &run.change)).color(color(palette, run.change.kind())),
        );
    });
    if let Some(headline) = &run.change.headline {
        ui.label(text::change_claude_line(lang, headline));
    }
    ui.label(mute(&text::change_summary(lang, detail.summary.as_ref())));
    if let Some(error) = &run.error {
        ui.label(RichText::new(error.as_str()).color(palette.bad).small());
    }
    if run.restricted {
        ui.label(
            RichText::new(t(
                lang,
                "閲覧権限のない WACZ を含むページは出していません。",
                "Pages with a WACZ you may not view are left out.",
            ))
            .color(palette.warn)
            .small(),
        );
    }
    if run.change.state == "no_previous" {
        ui.label(mute(t(
            lang,
            "前の回が無いので比べていません。",
            "There is no previous run, so nothing was compared.",
        )));
    }
    ui.separator();
}

/// 前と今の取り込みへの link（アーカイブの画面へ移る）。
pub(super) fn archive_links(
    ui: &mut Ui,
    lang: Lang,
    (before, after): (&Option<changes::ArchiveRef>, &Option<changes::ArchiveRef>),
    acts: &mut TableActs,
) {
    ui.horizontal(|ui| {
        for (name, archive) in [
            (t(lang, "前の取り込み", "Capture before"), before),
            (t(lang, "今の取り込み", "Capture after"), after),
        ] {
            if let Some(archive) = archive
                && capture_deck_core::screen::is_id(&archive.archive)
                && ui.link(name).clicked()
            {
                acts.go = Some(Screen::Archive(archive.archive.clone()));
            }
        }
    });
}

/// 違ったページ 1 枚: 行の数・前と今の取り込み・Claude の 1 行・引用・差分。URL の履歴の、2 本の差分も、これで出す。
pub(super) fn page_pane(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    page: &Page,
    (quote, jump): (&mut Option<(usize, usize)>, &mut bool),
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    if page.state == "prev_missing" {
        ui.label(
            RichText::new(t(
                lang,
                "前の回の WACZ が保管庫に無く、差分を作れませんでした。",
                "The previous run's WACZ is not in the store, so the diff could not be built.",
            ))
            .color(palette.bad),
        );
    } else {
        ui.label(mute(&text::change_lines(
            lang,
            page.added,
            page.removed,
            page.versions(),
        )));
    }
    archive_links(ui, lang, (&page.before, &page.after), acts);
    if let Some(headline) = &page.headline {
        ui.label(text::change_claude_line(lang, headline));
    }
    if !page.quotes.is_empty() {
        ui.horizontal_wrapped(|ui| {
            // 引用も、Claude の字。差分の行と照らして、無い物は「差分に無い」と言うが、選んだのは Claude。
            ui.label(mute(t(
                lang,
                "Claude の引用（証拠ではない。押すと差分の行へ）:",
                "Claude's quotes (not evidence; click to go to the diff line):",
            )));
            for each in &page.quotes {
                // 差分の行に在る引用だけ、押せる（照らしで外れた引用は、そう言う）。
                let found = changes::quote_line(&page.hunks, &each.text);
                let name = text::change_quote(lang, &each.text, found.is_some());
                let button = egui::Button::new(RichText::new(name).small());
                if ui.add_enabled(found.is_some(), button).clicked() {
                    *quote = found;
                    *jump = true;
                }
            }
        });
    }
    ScrollArea::both().id_salt("changes-diff").show(ui, |ui| {
        for (h, hunk) in page.hunks.iter().enumerate() {
            if h > 0 {
                ui.separator();
            }
            for (l, line) in hunk.iter().enumerate() {
                let (sign, rest) = changes::hunk_line(line);
                let tint = match sign {
                    '-' => palette.bad,
                    '+' => palette.ok,
                    _ => palette.mute,
                };
                let marked = *quote == Some((h, l));
                let mut said = RichText::new(format!("{sign} {rest}"))
                    .monospace()
                    .color(tint);
                if marked {
                    said = said.background_color(palette.panel).strong();
                }
                let shown = ui.label(said);
                if marked && std::mem::take(jump) {
                    shown.scroll_to_me(Some(egui::Align::Center));
                }
            }
        }
    });
}
