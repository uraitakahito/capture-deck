//! 表の「新しいクロール」の画面: 基本の欄（起点・このページだけか辿るか・辿り方の型・上限）と、始めるボタン。
//!
//! 送る本文は、欄から [`capture_deck_core::command::Form::start`] が作る（capture-workbench の「新しいクロール」と
//! 同じ本文）。二重に始めない決まりは、卓のコマンドの行と同じ（画面の殻が、同じ鍵の部品で送る）。
//!
//! 欄の下に、「定期にする」（今の欄の中身で、予定を作る）を置く。
use capture_deck_core::command::{Form, MAX_DEPTH, MAX_PAGES, Preset};
use egui::{RichText, TextEdit, Ui};

use super::{Check, StartPane, TableActs, Tone};
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 画面を描く。欄の字は、ここで書き替える。「始める」を押したら、`acts.start` に書く。
pub fn show(ui: &mut Ui, lang: Lang, palette: &Palette, pane: StartPane<'_>, acts: &mut TableActs) {
    let form: &mut Form = pane.form;
    ui.label(
        RichText::new(t(
            lang,
            "起点の URL（1 行に 1 つ）",
            "Seed URLs (one per line)",
        ))
        .color(palette.mute),
    );
    ui.add(
        TextEdit::multiline(&mut form.seeds)
            .hint_text("https://example.com/")
            .desired_rows(3)
            .desired_width(560.0),
    );
    ui.add_space(6.0);
    ui.radio_value(
        &mut form.follow,
        false,
        t(lang, "このページだけ", "This page only"),
    );
    ui.radio_value(
        &mut form.follow,
        true,
        t(lang, "リンクを辿る", "Follow links"),
    );
    if form.follow {
        ui.indent("start-follow", |ui| {
            ui.label(RichText::new(t(lang, "辿り方", "How to follow")).color(palette.mute));
            for preset in Preset::ALL {
                ui.radio_value(&mut form.preset, preset, text::preset(lang, preset));
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(t(lang, "最大の深さ", "Max depth")).color(palette.mute));
                ui.add(
                    TextEdit::singleline(&mut form.max_depth)
                        .hint_text(format!("0〜{MAX_DEPTH}"))
                        .desired_width(70.0),
                );
                ui.label(RichText::new(t(lang, "最大のページ数", "Max pages")).color(palette.mute));
                ui.add(
                    TextEdit::singleline(&mut form.max_pages)
                        .hint_text(format!("1〜{MAX_PAGES}"))
                        .desired_width(90.0),
                );
            });
            ui.label(
                RichText::new(t(
                    lang,
                    "空の欄は、capture-ledger の既定に任せる",
                    "Empty fields use capture-ledger's defaults",
                ))
                .color(palette.mute)
                .small(),
            );
            check_lines(ui, lang, palette, pane.check);
        });
    }
    ui.add_space(8.0);
    // 答えを待つ間・始める権限が無い時・起点が空の時・辿るのに、確かめが「始められない」と答えた時は、押せない
    // （capture-workbench と同じ）。確かめられなかった時・確かめている途中は、止めない（始める時に、capture-ledger が言う）。
    let refused = form.follow && matches!(pane.check, Check::Read(read) if !read.ok);
    let can = !pane.busy && pane.allowed != Some(false) && !form.seed_list().is_empty() && !refused;
    if ui
        .add_enabled(
            can,
            egui::Button::new(t(lang, "クロールを始める", "Start the crawl")),
        )
        .clicked()
    {
        acts.start = true;
    }
    if pane.allowed == Some(false) {
        ui.label(
            RichText::new(text::start_not_allowed(lang))
                .color(palette.bad)
                .small(),
        );
    }
    // 読めなかった訳・server の答え（卓のコマンドの行と、同じ知らせ）。
    if let Some((tone, said)) = pane.said {
        let color = match tone {
            Tone::Ok => palette.ok,
            Tone::Warn => palette.warn,
            Tone::Bad => palette.bad,
            Tone::Plain => palette.mute,
        };
        ui.label(RichText::new(said).color(color));
    }
}

/// 起点と規則の確かめの結果。
fn check_lines(ui: &mut Ui, lang: Lang, palette: &Palette, check: &Check) {
    match check {
        Check::None => {}
        Check::Asking => {
            ui.label(
                RichText::new(t(
                    lang,
                    "起点と規則を確かめている…",
                    "Checking the seeds and rules…",
                ))
                .color(palette.mute)
                .small(),
            );
        }
        Check::TooLong(length) => {
            ui.label(
                RichText::new(text::check_too_long(lang, *length))
                    .color(palette.bad)
                    .small(),
            );
        }
        Check::Failed(said) => {
            ui.label(
                RichText::new(text::check_failed(lang, said))
                    .color(palette.mute)
                    .small(),
            );
        }
        Check::Read(read) => {
            for url in &read.unreadable {
                ui.label(
                    RichText::new(text::check_unreadable(lang, url))
                        .color(palette.bad)
                        .small(),
                );
            }
            for url in &read.unfollowed {
                ui.label(
                    RichText::new(text::check_unfollowed(lang, url))
                        .color(palette.bad)
                        .small(),
                );
            }
            let (said, color) = if read.ok {
                (text::check_ok(lang, &read.sites), palette.ok)
            } else {
                (text::check_bad(lang).to_owned(), palette.bad)
            };
            ui.label(RichText::new(said).color(color).small());
        }
    }
}

/// 「定期にする」の欄: 今の欄の中身で、予定を作る（本文の頼みは、「クロールを始める」と同じ物）。押した事は、
/// `writes` に書く。`has_seeds` は、起点が 1 つでも在るか。`allowed` は、この人が、クロールを始めてよいか。
pub fn schedule(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (has_seeds, allowed): (bool, Option<bool>),
    writes: &mut crate::app::screens::schedules::Writes,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    ui.add_space(8.0);
    ui.separator();
    ui.label(RichText::new(t(lang, "定期にする", "Make it a schedule")).strong());
    ui.horizontal(|ui| {
        let name = ui.label(mute(t(lang, "予定の名前", "Schedule name")));
        ui.add(TextEdit::singleline(&mut writes.draft.name).desired_width(200.0))
            .labelled_by(name.id);
        let cron = ui.label(mute("cron"));
        ui.add(
            TextEdit::singleline(&mut writes.draft.cron)
                .desired_width(130.0)
                .font(egui::TextStyle::Monospace),
        )
        .labelled_by(cron.id);
        // 見本の式（欄に書き写すだけ。ほかの式も、書ける）。
        for preset in capture_deck_core::schedules::CRON_PRESETS {
            if ui
                .small_button(text::cron(lang, preset))
                .on_hover_text(preset)
                .clicked()
            {
                preset.clone_into(&mut writes.draft.cron);
            }
        }
    });
    // 答えを待つ間・起点が無い時・始められない人は、押せない。
    let busy = writes.creating.busy();
    let can = has_seeds && !busy && allowed != Some(false);
    let button = egui::Button::new(t(lang, "この中身で、定期にする", "Create the schedule"));
    if ui.add_enabled(can, button).clicked() {
        writes.acts.create = true;
    }
    ui.label(mute(t(
        lang,
        "式は 5 つの欄（分 時 日 月 曜日）で、時刻は Asia/Tokyo。撮り方（capture scripts の版）は、作った時に固定され、新しい版が出ても、変わらない（上げるのは、定期実行の画面の「固定し直す」）",
        "Five cron fields (minute hour day month weekday), in Asia/Tokyo. Capture script versions are pinned when the schedule is created (use Repin on the Schedules screen to move to newer ones)",
    )));
    if busy {
        ui.label(mute(t(lang, "送っている…", "Sending…")));
    } else if let Some((tone, said)) = &writes.creating.said {
        let color = match tone {
            Tone::Ok => palette.ok,
            Tone::Warn => palette.warn,
            Tone::Bad => palette.bad,
            Tone::Plain => palette.mute,
        };
        ui.label(RichText::new(said).color(color));
    }
}
