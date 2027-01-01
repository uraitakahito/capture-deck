//! 再生の確かめの結果の、部品: 行の印・クロールの数・待ちの様子・アーカイブ 1 つの画面の欄。
//!
//! 行の並びには、列の見出しが無いので、印は、欄の名（再生）と値を、いつも一緒に書く。色は、字の添え物（色だけで
//! 言わない）。
use capture_deck_core::archives::local_clock;
use capture_deck_core::fidelity::{Detail, Fidelity, Picture, Status, Tally};
use capture_deck_core::screen::{Screen, is_id};
use egui::{Color32, RichText, Ui};

use super::TableActs;
use crate::app::screens::compared::{Compared, Look, Slot};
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

/// 3 枚を横に並べる、欄の幅の下限。狭ければ、縦に積む。
const SIDE_BY_SIDE: f32 = 720.0;
/// 絵と絵の間。
const GAP: f32 = 12.0;

/// アーカイブ 1 つの画面の、「再生の確かめ」の欄。確かめないアーカイブと、読めていない間は、何も出さない。
pub fn compared(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    screen: &mut Compared,
    offset: fn(i64) -> i32,
) {
    let (mut again, mut open) = (false, None);
    if let Some(said) = &screen.detail.said {
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            let failed = t(
                lang,
                "再生の確かめを読めない: ",
                "Cannot read the replay check: ",
            );
            ui.label(RichText::new(format!("{failed}{said}")).color(palette.bad));
            again = ui.small_button(t(lang, "読み直す", "Reload")).clicked();
        });
    }
    if let Some(detail) = screen.shown() {
        ui.add_space(10.0);
        ui.label(RichText::new(t(lang, "再生の確かめ", "Replay check")).color(palette.accent));
        facts(ui, lang, palette, detail, offset);
        if !detail.current {
            ui.label(
                RichText::new(t(
                    lang,
                    "前のバージョンの結果。確かめ直しを待っている",
                    "This is from an earlier version of the check. A new check is pending",
                ))
                .color(palette.warn)
                .small(),
            );
        }
        if screen.gave_up() {
            ui.horizontal_wrapped(|ui| again |= stalled(ui, lang, palette));
        }
        requests(ui, lang, palette, detail);
        open = pictures(ui, lang, palette, detail, &screen.slots);
    }
    screen.again |= again;
    screen.open = open.or(screen.open);
}

/// 判定と、その数。無い欄は、行ごと出さない。
fn facts(ui: &mut Ui, lang: Lang, palette: &Palette, detail: &Detail, offset: fn(i64) -> i32) {
    egui::Grid::new("replay-check")
        .num_columns(2)
        .spacing([16.0, 4.0])
        .show(ui, |ui| {
            let mut line = |name: &str, value: String, color: Color32| {
                ui.label(RichText::new(name).color(palette.mute).small());
                ui.label(RichText::new(value).color(color));
                ui.end_row();
            };
            let value = text::fidelity_value(lang, detail.mark).to_owned();
            line(
                t(lang, "再生", "Replay"),
                value,
                color(palette, detail.mark),
            );
            if let Some(reason) = &detail.reason {
                let said = text::fidelity_reason(lang, reason);
                line(t(lang, "訳", "Reason"), said, palette.fg);
            }
            if let Some(error) = &detail.error {
                let name = t(lang, "最後に終えられなかった訳", "Last error");
                line(name, error.clone(), palette.fg);
            }
            if let Some(pixels) = detail.different_pixels {
                let name = t(lang, "違った画素", "Different pixels");
                line(name, pixels.to_string(), palette.fg);
            }
            if let Some(ratio) = detail.different {
                let name = t(lang, "違った割合", "Different area");
                line(name, text::percent(lang, ratio), palette.fg);
            }
            if let Some(ratio) = detail.compared {
                let name = t(lang, "比べられた広さ", "Compared area");
                line(name, text::percent(lang, ratio), palette.fg);
            }
            if let Some(failed) = detail.failed_requests {
                let name = t(lang, "誤りになった要求", "Failed requests");
                line(name, failed.to_string(), palette.fg);
            }
            if let Some(at) = detail.checked_ms {
                let name = t(lang, "確かめた時刻", "Checked");
                line(name, local_clock(at, offset(at)), palette.fg);
            }
            if let Some((viewer, judge)) = &detail.version {
                let name = t(lang, "確かめのバージョン", "Check version");
                line(
                    name,
                    text::fidelity_version(lang, viewer, *judge),
                    palette.fg,
                );
            }
        });
}

/// 再生で誤りになった要求の一覧。URL は、取り込んだページの物なので、link にしない。
fn requests(ui: &mut Ui, lang: Lang, palette: &Palette, detail: &Detail) {
    if detail.requests.is_empty() {
        return;
    }
    let title = t(lang, "誤りになった要求の一覧", "List of failed requests");
    egui::CollapsingHeader::new(RichText::new(title).small())
        .id_salt("replay-requests")
        .show(ui, |ui| {
            for request in &detail.requests {
                let said = text::fidelity_request(lang, request);
                ui.add(egui::Label::new(RichText::new(said).color(palette.fg).small()).truncate());
            }
        });
}

/// 比べた絵を、撮った時・再生・違いの順に並べる。答えは、新しいタブで開くために、押した絵。
fn pictures(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    detail: &Detail,
    slots: &[Slot],
) -> Option<Picture> {
    // 判定の出ていない物に、絵は無い。
    if matches!(detail.mark, Fidelity::Pending | Fidelity::Failed) && slots.is_empty() {
        return None;
    }
    let mut open = None;
    ui.add_space(6.0);
    let wide = ui.available_width() >= SIDE_BY_SIDE;
    let width = if wide {
        ((ui.available_width() - GAP * 2.0) / 3.0).floor()
    } else {
        ui.available_width()
    };
    let mut each = |ui: &mut Ui| {
        for picture in Picture::ALL {
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.label(
                    RichText::new(text::picture_name(lang, picture))
                        .color(palette.mute)
                        .small(),
                );
                let slot = slots.iter().find(|slot| slot.picture == picture);
                if one(ui, lang, palette, (detail.mark, picture), slot, width) {
                    open = Some(picture);
                }
            });
        }
    };
    if wide {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            each(ui);
        });
    } else {
        each(ui);
    }
    open
}

/// 絵 1 枚の枠。答えは、新しいタブで開くために、押したか。
fn one(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (mark, picture): (Fidelity, Picture),
    slot: Option<&Slot>,
    width: f32,
) -> bool {
    let note = |said: &str, color: Color32| RichText::new(said).color(color).small();
    let Some(slot) = slot else {
        ui.label(note(
            text::picture_missing(lang, mark, picture),
            palette.mute,
        ));
        return false;
    };
    match &slot.look {
        Look::Loading => {
            ui.label(note(t(lang, "読んでいる…", "Loading…"), palette.mute));
            false
        }
        Look::Shown(shown) => {
            let texture = shown.texture(ui.ctx(), picture.name());
            let [across, down] = texture.resolution();
            let size = egui::vec2(width, width * down as f32 / across.max(1) as f32);
            let image = egui::Image::new((texture.id(), size))
                .fit_to_exact_size(size)
                .sense(egui::Sense::click())
                .alt_text(text::picture_open(lang, picture));
            ui.add(image)
                .on_hover_text(t(
                    lang,
                    "押すと、新しいタブで、元の大きさの絵を開く",
                    "Press to open the full-size picture in a new tab",
                ))
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
        }
        Look::Failed(said, bytes) => {
            ui.label(note(said, palette.bad));
            bytes.is_some()
                && ui
                    .small_button(t(lang, "新しいタブで開く", "Open in a new tab"))
                    .clicked()
        }
    }
}
