//! 表の「URL の履歴」の画面: 同じ URL の取り込みの一覧（新しい順）と、選んだ 2 本（前・今）の差分。
//!
//! 比べるのも、要約するのも、capture-ledger。行の「1 つ前から」は、文字の digest が同じか違うかで、画面は、中身を
//! 比べない。**Claude の字（要約・1 行・引用）は、読みで、証拠ではない**ので、出す所では、必ずそう言う。差分の出し方は、
//! 変化の画面の 1 ページと同じ部品。押した事（行を選ぶ・続きを読む・要約させる）は、画面の様子（`screen.acts`）に書く。
use capture_deck_core::archives::local_clock;
use capture_deck_core::history::{self, Compared, Row};
use capture_deck_core::screen::Screen;
use egui::{Grid, RichText, ScrollArea, Ui};

use super::changes::{Env, color, page_pane};
use super::{TableActs, Tone};
use crate::app::screens::Source;
use crate::app::screens::history::History;
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 撮った時刻の字（端末の暦）。
fn clock(at: Option<i64>, offset: fn(i64) -> i32) -> String {
    at.map_or_else(|| "—".to_owned(), |at| local_clock(at, offset(at)))
}

/// URL の履歴の画面を描く。
pub fn show(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    screen: &mut History,
    (source, offset): Env,
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(t(lang, "履歴", "History")).strong());
        ui.label(RichText::new(screen.url.as_str()).monospace());
        if screen.loaded {
            let more = screen.next.is_some();
            ui.label(mute(&text::history_loaded(lang, screen.rows.len(), more)));
        }
    });
    if let Some(said) = &screen.list.said {
        ui.label(RichText::new(text::history_unreadable(lang, said)).color(palette.bad));
    }
    if !screen.loaded {
        if screen.list.busy() && source != Source::Unknown {
            ui.label(mute(t(lang, "読んでいる…", "Loading…")));
        }
        return;
    }
    if screen.rows.is_empty() && screen.next.is_none() {
        ui.label(t(
            lang,
            "この URL の取り込みは、見える所にありません。",
            "No capture of this URL is visible to you.",
        ));
        // 末尾の / の有無だけが違う URL は、別の URL。そちらの履歴へ移れる。
        if let Some(other) = history::slash_variant(&screen.url) {
            ui.horizontal_wrapped(|ui| {
                ui.label(mute(t(
                    lang,
                    "末尾の / の有無が違う URL は、別の URL として扱います。こちらではありませんか:",
                    "A URL that differs only by a trailing / is a different URL. Did you mean:",
                )));
                if ui.link(RichText::new(other.as_str()).monospace()).clicked() {
                    acts.go = Some(Screen::History {
                        url: other,
                        before: None,
                        after: None,
                    });
                }
            });
        }
        return;
    }
    let picked = screen.picked();
    let marks = history::marks(&screen.rows, screen.next.is_some());
    let height = (ui.available_height() * 0.45).max(140.0);
    ScrollArea::both()
        .id_salt("history-rows")
        .max_height(height)
        .show(ui, |ui| {
            Grid::new("history-grid")
                .striped(true)
                .num_columns(7)
                .spacing([14.0, 6.0])
                .show(ui, |ui| {
                    for head in [
                        t(lang, "前", "Before"),
                        t(lang, "今", "After"),
                        t(lang, "撮った時刻", "Captured at"),
                        t(lang, "どこで撮ったか", "Captured by"),
                        t(lang, "1 つ前から", "Since the one before"),
                        t(lang, "撮り方", "Recipe"),
                        "BrowserHive",
                    ] {
                        ui.label(mute(head));
                    }
                    ui.end_row();
                    for (row, mark) in screen.rows.iter().zip(&marks) {
                        let at = clock(row.captured_ms, offset);
                        // 「前」に選べるのは、「今」より古い、比べられる行だけ。「今」に選べるのは、比べられる行だけ。
                        let is_before = picked.pair.before.as_deref() == Some(row.id.as_str());
                        let may = history::may_be_before(&screen.rows, &picked.pair, &row.id);
                        let before = ui
                            .add_enabled(may || is_before, egui::RadioButton::new(is_before, ""))
                            .on_hover_text(text::history_pick(lang, false, &at));
                        if before.clicked() && !is_before {
                            screen.acts.before = Some(row.id.clone());
                        }
                        let is_after = picked.pair.after.as_deref() == Some(row.id.as_str());
                        let after = ui
                            .add_enabled(row.comparable(), egui::RadioButton::new(is_after, ""))
                            .on_hover_text(text::history_pick(lang, true, &at));
                        if after.clicked() && !is_after {
                            screen.acts.after = Some(row.id.clone());
                        }
                        // 撮った時刻から、そのアーカイブの画面へ移る。
                        if ui.link(RichText::new(at).monospace()).clicked() {
                            acts.go = Some(Screen::Archive(row.id.clone()));
                        }
                        ui.label(text::history_origin(lang, &row.origin));
                        ui.label(
                            RichText::new(text::history_since(lang, &mark.since))
                                .color(color(palette, mark.since.kind())),
                        );
                        ui.label(if mark.recipe_changed {
                            mute(t(lang, "ここで替わった", "Changed here")).color(palette.warn)
                        } else {
                            mute("")
                        });
                        ui.label(mute(row.version.as_deref().unwrap_or("—")));
                        ui.end_row();
                    }
                });
        });
    ui.horizontal(|ui| {
        if screen.seeking {
            ui.label(mute(t(
                lang,
                "比べる取り込みを探して、続きを読んでいます…",
                "Reading more to find the captures to compare…",
            )));
        } else if screen.next.is_some() {
            let button = egui::Button::new(t(lang, "続きを読む", "Read on")).small();
            if ui.add_enabled(!screen.list.busy(), button).clicked() {
                screen.acts.more = true;
            }
        }
    });
    if !picked.missing.is_empty() && !screen.seeking {
        ui.label(
            RichText::new(t(
                lang,
                "名指した取り込みは、この URL の履歴にありません（閲覧権限のない取り込みか、別の URL の取り込みです）。",
                "The capture you named is not in the history of this URL (you may not view it, or it is a capture of another URL).",
            ))
            .color(palette.warn),
        );
    }
    if !picked.unusable.is_empty() {
        ui.label(
            RichText::new(t(
                lang,
                "名指した取り込みは比べられません（訳は行に出ています）。",
                "The capture you named cannot be compared (its row says why).",
            ))
            .color(palette.warn),
        );
    }
    ui.separator();
    let History {
        rows,
        compared,
        summarizing,
        quote,
        jump,
        acts: did,
        ..
    } = screen;
    let (Some(after), Some(before)) = (&picked.pair.after, &picked.pair.before) else {
        // 2 本が、まだ選ばれていない。
        let comparable = rows.iter().filter(|row| row.comparable()).count();
        let said = if picked.pair.after.is_some() {
            t(
                lang,
                "「前」を選ぶと、ここに差分が出ます。",
                "Pick a Before capture and the diff appears here.",
            )
        } else if comparable < 2 {
            t(
                lang,
                "比べられる取り込みが 2 本そろっていません。",
                "There are not two captures that can be compared.",
            )
        } else {
            t(
                lang,
                "「今」と「前」を選ぶと、ここに差分が出ます。",
                "Pick an After and a Before capture and the diff appears here.",
            )
        };
        ui.label(mute(said));
        return;
    };
    let at_of = |id: &str| {
        let row: Option<&Row> = rows.iter().find(|row| row.id == id);
        clock(row.and_then(|row| row.captured_ms), offset)
    };
    ui.label(
        RichText::new(text::history_diff_title(
            lang,
            &at_of(before),
            &at_of(after),
        ))
        .strong(),
    );
    if let Some(said) = &compared.said {
        ui.label(RichText::new(text::history_unreadable(lang, said)).color(palette.bad));
    }
    let Some(compared) = &compared.got else {
        if compared.busy() {
            ui.label(mute(t(lang, "比べています…", "Comparing…")));
        }
        return;
    };
    diff(
        ui,
        lang,
        palette,
        compared,
        (summarizing, quote, jump, did),
        acts,
    );
}

/// 2 本の差分: 見出しの印・撮り方や比べた行の違いの断り・要約の出どころ・要約させるボタン・差分。
fn diff(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    compared: &Compared,
    (summarizing, quote, jump, did): (
        &crate::app::screens::Writing,
        &mut Option<(usize, usize)>,
        &mut bool,
        &mut crate::app::screens::history::Acts,
    ),
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    if let Some(mark) = compared.mark() {
        ui.label(
            RichText::new(text::history_diff_mark(lang, &mark))
                .color(color(palette, mark.kind()))
                .strong(),
        );
    }
    if compared.recipe_differs == Some(true) {
        ui.label(mute(t(lang, "撮り方が違います", "The recipes differ")).color(palette.warn));
    }
    if compared.stage_differs {
        ui.label(
            mute(t(
                lang,
                "比べた行が違います（片方は capture scripts の後の写し、片方は文書の行）",
                "The compared rows differ (one is the snapshot after the capture scripts, the other is the document row)",
            ))
            .color(palette.warn),
        );
    }
    match compared.page.state.as_str() {
        "same" => {
            let said = if compared.same_by.as_deref() == Some("lines") {
                t(
                    lang,
                    "2 本は同じでした（空行と字下げだけの違い）。",
                    "The two captures are the same (they differ only in blank lines and indentation).",
                )
            } else {
                t(
                    lang,
                    "2 本は同じ文字でした。",
                    "The two captures have the same text.",
                )
            };
            ui.label(said);
        }
        "diffed" => {
            // 要約が在れば、出どころを言う（証拠ではない）。無ければ、押した時だけ、Claude に要約させる。
            match &compared.summary {
                Some(summary) => {
                    ui.label(mute(&text::change_summary(lang, Some(summary))));
                }
                None => {
                    let name = if summarizing.busy() {
                        t(lang, "要約させています…", "Summarizing…")
                    } else {
                        t(lang, "Claude に要約させる", "Have Claude summarize")
                    };
                    if ui
                        .add_enabled(!summarizing.busy(), egui::Button::new(name).small())
                        .clicked()
                    {
                        did.summarize = true;
                    }
                }
            }
            if let Some((tone, said)) = &summarizing.said {
                let tint = match tone {
                    Tone::Ok => palette.ok,
                    Tone::Warn => palette.warn,
                    Tone::Bad => palette.bad,
                    Tone::Plain => palette.mute,
                };
                ui.label(RichText::new(said).color(tint));
            }
            page_pane(ui, lang, palette, &compared.page, (quote, jump), acts);
        }
        _ => {
            let reason = compared.reason.as_deref().unwrap_or("no_text");
            ui.label(RichText::new(text::history_not_comparable(lang, reason)).color(palette.warn));
        }
    }
}
