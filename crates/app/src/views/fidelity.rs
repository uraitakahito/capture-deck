//! 再生の確かめの結果の、部品: 行の印・クロールの数・待ちの様子。
//!
//! 行の並びには、列の見出しが無いので、印は、欄の名（再生）と値を、いつも一緒に書く。色は、字の添え物（色だけで
//! 言わない）。
use capture_deck_core::fidelity::{Fidelity, Status, Tally};
use capture_deck_core::screen::{Screen, is_id};
use egui::{Color32, RichText, Ui};

use super::TableActs;
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 印の色。「違いあり」は、気を付ける色に留める: 開くたびに見え方が変わるページでは、崩れていなくても出る。
fn color(palette: &Palette, mark: Fidelity) -> Color32 {
    match mark {
        Fidelity::Same => palette.ok,
        Fidelity::Differs => palette.warn,
        Fidelity::Undetermined | Fidelity::Pending => palette.mute,
        Fidelity::Failed => palette.bad,
    }
}

/// 行の印。押すと、そのアーカイブの画面へ移る。印の無い行には、何も出さない。
pub fn mark(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (mark, archive): (Option<Fidelity>, &str),
    acts: &mut TableActs,
) {
    let Some(mark) = mark else {
        return;
    };
    let said = RichText::new(text::fidelity_mark(lang, mark))
        .color(color(palette, mark))
        .small();
    if !is_id(archive) {
        ui.label(said);
    } else if ui.link(said).clicked() {
        acts.go = Some(Screen::Archive(archive.to_owned()));
    }
}

/// クロールのページの、印ごとの数。`part` は、続きが在る時の、読めている行の数（数が、クロールの全部でない事を言う）。
/// `gave_up` なら、訊き直すのをやめた事と、「読み直す」を添える（答えは、それを押したか）。印の在る行が 1 つも無ければ、
/// 何も出さない。
pub fn tally(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    tally: Tally,
    (part, gave_up): (Option<usize>, bool),
) -> bool {
    if tally.present().next().is_none() {
        return false;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(t(lang, "再生", "Replay")).color(palette.mute));
        for (mark, count) in tally.present() {
            let said = format!("{} {count}", text::fidelity_value(lang, mark));
            ui.label(RichText::new(said).color(color(palette, mark)).small());
        }
        if let Some(rows) = part {
            ui.label(
                RichText::new(text::fidelity_part(lang, rows))
                    .color(palette.mute)
                    .small(),
            );
        }
        gave_up && stalled(ui, lang, palette)
    })
    .inner
}

/// 確かめが進まないので、訊き直すのをやめた事と、「読み直す」。答えは、押したか。
pub fn stalled(ui: &mut Ui, lang: Lang, palette: &Palette) -> bool {
    ui.label(
        RichText::new(t(
            lang,
            "確かめが進まないので、自動の読み直しを止めた",
            "Checks are not progressing, so automatic reloading stopped",
        ))
        .color(palette.warn)
        .small(),
    );
    ui.small_button(t(lang, "読み直す", "Reload")).clicked()
}

/// 確かめの、待ちの様子の 1 行（アーカイブの一覧の上）。
pub fn status(ui: &mut Ui, lang: Lang, palette: &Palette, status: Status) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(text::fidelity_status(lang, &status))
                .color(palette.mute)
                .small(),
        );
        if status.reachable == Some(false) {
            ui.label(
                RichText::new(t(
                    lang,
                    "確かめるサービスに届かない（届くまで、「まだ」は進まない）",
                    "The replay checker is unreachable (pending checks wait until it is back)",
                ))
                .color(palette.warn)
                .small(),
            );
        }
    });
}
