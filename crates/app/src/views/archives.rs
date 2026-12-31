//! 表の「アーカイブ」の画面: 一覧（絞り・続き）と、アーカイブ 1 つ。
//!
//! 絞りの条件と、capture-ledger への問い合わせは、[`capture_deck_core::archives`] が決める（capture-workbench の
//! 「アーカイブ」と同じ決め）。一覧の中に、絵は出さない（1 つの画面から、新しいタブで開く）。
use capture_deck_core::archives::{Archive, Complete, Shot, local_clock};
use capture_deck_core::screen::{Profile, Screen, is_id};
use egui::{RichText, ScrollArea, TextEdit, Ui};

use super::{ArchivePane, ArchivesPane, TableActs};
use crate::text::{Lang, t};
use crate::theme::Palette;

/// 日の欄の幅（手本の字 `YYYY-MM-DD` が、切れずに出る幅）。
const DAY_WIDTH: f32 = 120.0;

/// 表の 1 行の高さ。
const ROW_HEIGHT: f32 = 20.0;

/// 撮った時刻の字（端末の暦。読めない時刻は、答えの字から作った物）。
fn captured(archive: &Archive, offset: fn(i64) -> i32) -> String {
    archive.captured_ms.map_or_else(
        || archive.captured.clone(),
        |at| local_clock(at, offset(at)),
    )
}

/// 完全かの字。分からない時は `−`（「不完全」と同じに出さない）。
fn complete_text(lang: Lang, complete: Option<bool>) -> &'static str {
    match complete {
        Some(true) => t(lang, "完全", "complete"),
        Some(false) => t(lang, "不完全", "incomplete"),
        None => "−",
    }
}

/// 一覧を描く。
pub fn list(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    pane: ArchivesPane<'_>,
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    if pane.viewer {
        // 絞りと続きは、クロールを始められる人だけ（capture-ledger の決め）。
        ui.label(mute(t(
            lang,
            "絞りと続きは、クロールを始められる人だけが使える（新しい 50 件を出している）",
            "Filters and paging need permission to start crawls (showing the newest 50)",
        )));
        if pane.ignored {
            ui.label(mute(t(
                lang,
                "この URL の絞りの条件は、使っていない",
                "The filters in this URL are not applied",
            )));
        }
    } else {
        let draft = pane.draft;
        ui.horizontal(|ui| {
            // 欄は、前の字（ラベル）を、自分の名にする（読み上げの道具が、何の欄かを言える）。
            let label = ui.label(mute(t(lang, "URL に含む字", "URL contains")));
            ui.add(
                TextEdit::singleline(&mut draft.url)
                    .hint_text("example.com/docs")
                    .desired_width(260.0),
            )
            .labelled_by(label.id);
            let label = ui.label(mute(t(lang, "この日から", "From")));
            ui.add(
                TextEdit::singleline(&mut draft.since)
                    .hint_text("YYYY-MM-DD")
                    .desired_width(DAY_WIDTH),
            )
            .labelled_by(label.id);
            let label = ui.label(mute(t(lang, "この日まで", "Until")));
            ui.add(
                TextEdit::singleline(&mut draft.until)
                    .hint_text("YYYY-MM-DD")
                    .desired_width(DAY_WIDTH),
            )
            .labelled_by(label.id);
        });
        ui.horizontal(|ui| {
            ui.label(mute(t(lang, "WACZ", "WACZ")));
            ui.radio_value(&mut draft.complete, None, t(lang, "どれも", "any"));
            for value in Complete::ALL {
                let name = match value {
                    Complete::Yes => t(lang, "完全だけ", "complete only"),
                    Complete::No => t(lang, "不完全だけ", "incomplete only"),
                    Complete::Unknown => t(lang, "分からない物だけ", "unknown only"),
                };
                ui.radio_value(&mut draft.complete, Some(value), name);
            }
            if ui.button(t(lang, "絞る", "Filter")).clicked() {
                acts.filter = true;
            }
            if pane.filtered && ui.button(t(lang, "条件を消す", "Clear")).clicked() {
                acts.clear = true;
            }
        });
        if pane.filtered {
            ui.label(mute(t(
                lang,
                "絞っている（日の境は、この端末の暦の 0 時）",
                "Filtered (days start at midnight in this device's time zone)",
            )));
        }
    }
    if let Some(said) = pane.said {
        ui.label(RichText::new(said).color(palette.bad));
    }
    ui.separator();
    ui.horizontal(|ui| {
        // タブの名（アーカイブ）と、同じ字にしない。
        ui.label(RichText::new(t(lang, "読めた件数", "Loaded")).color(palette.mute));
        ui.label(RichText::new(pane.rows.len().to_string()).color(palette.fg));
        if pane.loading || pane.more_busy {
            ui.label(mute(t(lang, "読んでいる…", "Loading…")));
        }
        // 続きを読んでいる間は、もう 1 度押せない。
        if pane.more
            && !pane.viewer
            && !pane.more_busy
            && ui
                .small_button(t(lang, "続きを読む", "Load more"))
                .clicked()
        {
            acts.more_archives = true;
        }
        if ui.small_button(t(lang, "読み直す", "Reload")).clicked() {
            acts.reload = true;
        }
    });
    if let Some(status) = pane.fidelity {
        super::fidelity::status(ui, lang, palette, status);
    }
    if pane.rows.is_empty() && !pane.loading && pane.said.is_none() {
        ui.label(mute(if pane.filtered {
            t(lang, "条件に当たるアーカイブは無い", "No archives match")
        } else {
            t(lang, "アーカイブは、まだ無い", "No archives yet")
        }));
    }
    // 見えている行だけを描く（続きを読むと、数百行になる）。
    ScrollArea::vertical()
        .id_salt("table-archives")
        .auto_shrink(false)
        .show_rows(ui, ROW_HEIGHT, pane.rows.len(), |ui, range| {
            for archive in &pane.rows[range] {
                ui.horizontal(|ui| {
                    ui.set_height(ROW_HEIGHT);
                    ui.label(
                        RichText::new(captured(archive, pane.offset))
                            .monospace()
                            .small(),
                    );
                    let color = match archive.complete {
                        Some(true) => palette.ok,
                        Some(false) => palette.warn,
                        None => palette.mute,
                    };
                    ui.label(
                        RichText::new(complete_text(lang, archive.complete))
                            .color(color)
                            .small(),
                    );
                    super::fidelity::mark(ui, lang, palette, (archive.fidelity, &archive.id), acts);
                    // id が URL に書ける形の時だけ、画面へ移れる。
                    if is_id(&archive.id) {
                        if ui
                            .link(RichText::new(t(lang, "開く", "open")).small())
                            .clicked()
                        {
                            acts.go = Some(Screen::Archive(archive.id.clone()));
                        }
                        if ui
                            .link(RichText::new(t(lang, "検証", "check")).small())
                            .clicked()
                        {
                            acts.go = Some(Screen::Check {
                                archive: archive.id.clone(),
                                profile: Profile::Spec,
                            });
                        }
                    }
                    // 同じ URL の、ほかの取り込みへ（URL の履歴の画面）。
                    super::changes::history_link(ui, lang, &archive.url, acts);
                    ui.label(RichText::new(archive.url.as_str()).small());
                    if !archive.labels.is_empty() {
                        ui.label(mute(&archive.labels.join(" ")));
                    }
                });
            }
        });
}

/// アーカイブ 1 つを描く。`id` は、URL の id。
pub fn one(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    id: &str,
    pane: ArchivePane<'_>,
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    if ui
        .link(t(lang, "← アーカイブの一覧へ", "← Back to archives"))
        .clicked()
    {
        acts.go = Some(Screen::Archives);
    }
    ui.heading(format!(
        "ARCHIVE / {}",
        id.chars().take(8).collect::<String>()
    ));
    if pane.loading {
        ui.label(mute(t(lang, "読んでいる…", "Loading…")));
    }
    if let Some(said) = pane.said {
        ui.label(RichText::new(said).color(palette.bad));
    }
    let Some(archive) = pane.archive else {
        return;
    };
    egui::Grid::new("archive-one")
        .num_columns(2)
        .spacing([16.0, 4.0])
        .show(ui, |ui| {
            let mut line = |name: &str, value: &str| {
                ui.label(mute(name));
                ui.label(RichText::new(value).monospace());
                ui.end_row();
            };
            line("ID", &archive.id);
            line("URL", &archive.url);
            line(
                t(lang, "撮った時刻", "Captured"),
                &captured(archive, pane.offset),
            );
            line("WACZ", complete_text(lang, archive.complete));
            if !archive.labels.is_empty() {
                line(t(lang, "ラベル", "Labels"), &archive.labels.join(" "));
            }
            if let Some(task) = &archive.task {
                line(t(lang, "取り込み", "Task"), task);
            }
            if let Some(key) = &archive.object_key {
                line(t(lang, "保管庫の鍵", "Object key"), key);
            }
        });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button(t(lang, "検証する", "Validate")).clicked() {
            acts.go = Some(Screen::Check {
                archive: id.to_owned(),
                profile: Profile::Spec,
            });
        }
        // 同じ URL の、ほかの取り込みへ（URL の履歴の画面）。
        super::changes::history_link(ui, lang, &archive.url, acts);
        if ui
            .button(t(lang, "WACZ の中身を見る", "Browse the WACZ"))
            .clicked()
        {
            acts.go = Some(Screen::Wacz {
                archive: id.to_owned(),
                path: None,
                line: None,
            });
        }
        // 絵は、この画面に出さず、新しいタブで開く。開けるのは、絵が在る時だけ（撮らなかった・傷が在る時は、訳を出す）。
        match &archive.screenshot {
            Shot::Taken => {
                let open = t(
                    lang,
                    "絵を新しいタブで開く",
                    "Open the screenshot in a new tab",
                );
                if ui.button(open).clicked() {
                    acts.shot = Some(id.to_owned());
                }
            }
            Shot::Skipped(why) => {
                ui.label(mute(&match lang {
                    Lang::Ja => format!("絵は、撮らなかった（{why}）"),
                    Lang::En => format!("No screenshot was taken ({why})"),
                }));
            }
            Shot::Problem(problem) => {
                ui.label(mute(&match lang {
                    Lang::Ja => format!("絵に、傷が在る（{problem}）"),
                    Lang::En => format!("The screenshot is damaged ({problem})"),
                }));
            }
            Shot::None => {}
        }
    });
}
