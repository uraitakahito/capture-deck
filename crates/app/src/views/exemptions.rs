//! 表の「例外」の画面: robots.txt の例外の一覧。
//!
//! 並べ方・字の決め・権限での出し分けは、[`capture_deck_core::exemptions`] が決める（capture-workbench の「例外」と
//! 同じ決め）。行が効いているかを決めるのは、capture-ledger（画面は、届いた状態を、字にするだけ）。
use capture_deck_core::archives::local_date_clock;
use capture_deck_core::exemptions::{Row, State, has_orgs, has_used};
use egui::{Grid, RichText, ScrollArea, Ui};

use super::TableActs;
use crate::app::screens::Source;
use crate::app::screens::exemptions::Exemptions;
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 長い字（User-Agent・理由）を、表の中で切る長さ（字）。全文は、指を寄せると出る。
const CLIP: usize = 28;

/// 時刻の字（端末の暦。年も付ける。読めない時刻は、届いた字のまま）。
fn clock(at_ms: Option<i64>, raw: &str, offset: fn(i64) -> i32) -> String {
    at_ms.map_or_else(|| raw.to_owned(), |at| local_date_clock(at, offset(at)))
}

/// 長い字を切る（切ったら、終わりに `…`）。
fn clipped(text: &str) -> String {
    if text.chars().count() <= CLIP {
        text.to_owned()
    } else {
        let head: String = text.chars().take(CLIP).collect();
        format!("{head}…")
    }
}

/// 例外の画面を描く。
pub fn show(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    screen: &mut Exemptions,
    (source, offset): (Source, fn(i64) -> i32),
    _acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    if source == Source::Sample {
        ui.label(mute(t(
            lang,
            "作り物のデータ（作り物の例外を出す）",
            "Sample data (made-up exemptions)",
        )));
    }
    let access = &screen.access;
    // 権限の 1 行（見られない・決められない・読めない）。
    if let Some(note) = access.note {
        let said = text::exemptions_note(lang, note, screen.me.said.as_deref());
        ui.label(RichText::new(said).color(palette.warn));
    }
    if !access.table {
        return;
    }
    if let Some(said) = &screen.list.said {
        ui.label(
            RichText::new(match lang {
                Lang::Ja => format!("robots.txt の例外を読めない: {said}"),
                Lang::En => format!("Cannot read robots.txt exemptions: {said}"),
            })
            .color(palette.bad),
        );
    }
    if let Some(number) = screen.missing() {
        ui.label(RichText::new(text::exemption_missing(lang, number)).color(palette.bad));
    }
    let Some(rows) = &screen.list.got else {
        // 訊く先が、まだ分からない間は、訊いていないので、言わない。
        if screen.list.busy() && source != Source::Unknown {
            ui.label(mute(t(lang, "読んでいる…", "Loading…")));
        }
        return;
    };
    if rows.is_empty() {
        if screen.list.said.is_none() {
            ui.label(mute(t(
                lang,
                "robots.txt の例外は、まだ無い",
                "No robots.txt exemptions yet",
            )));
        }
        return;
    }
    if access.view_only {
        ui.label(mute(t(
            lang,
            "登録と取り消しは、編集の権限がある人だけができる",
            "Only people with edit permission can register or revoke",
        )));
    }
    let (used, orgs) = (has_used(rows), has_orgs(rows));
    // 列が多いので、縦にも横にも送れる。
    ScrollArea::both()
        .id_salt("table-exemptions")
        .auto_shrink(false)
        .show(ui, |ui| {
            Grid::new("exemptions-grid")
                .striped(true)
                .spacing([14.0, 4.0])
                .show(ui, |ui| {
                    for (name, shown) in [
                        (t(lang, "状態", "State"), true),
                        (t(lang, "番号", "No."), true),
                        (t(lang, "組織", "Org"), orgs),
                        (t(lang, "ホスト", "Host"), true),
                        (t(lang, "path の型", "Path pattern"), true),
                        (t(lang, "範囲", "Scope"), true),
                        (t(lang, "当たるクロール", "Applies to"), true),
                        (t(lang, "名乗る User-Agent", "User-Agent"), true),
                        (t(lang, "理由", "Reason"), true),
                        (t(lang, "期限", "Expires"), true),
                        (t(lang, "登録した人", "Registered by"), true),
                        (
                            t(
                                lang,
                                "上限（1 日 / 1 クロールのリンク）",
                                "Limits (per day / links per crawl)",
                            ),
                            true,
                        ),
                        (
                            t(
                                lang,
                                "24 時間で外した数（撮れなかった物も）",
                                "Used in 24h (incl. failed)",
                            ),
                            used,
                        ),
                    ] {
                        if shown {
                            ui.label(mute(name));
                        }
                    }
                    ui.end_row();
                    for row in rows {
                        line(
                            ui,
                            lang,
                            palette,
                            row,
                            screen.spot.as_deref(),
                            (used, orgs),
                            offset,
                        );
                        ui.end_row();
                    }
                });
        });
}

/// 一覧の 1 行。効いていない行は、控えめな色にする（状態の欄が、字で言う）。URL が名指した行には、印を付ける。
fn line(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    row: &Row,
    spot: Option<&str>,
    (used, orgs): (bool, bool),
    offset: fn(i64) -> i32,
) {
    let on = row.state == State::Active;
    let ink = if on { palette.fg } else { palette.mute };
    let plain = |text: &str| RichText::new(text).color(ink).small();
    let mono = |text: &str| RichText::new(text).color(ink).small().monospace();
    let state_color = match row.state {
        State::Active => palette.ok,
        State::Expired | State::Revoked => palette.mute,
        State::Other(_) => palette.warn,
    };
    let state = ui.label(
        RichText::new(text::exemption_state(lang, &row.state))
            .color(state_color)
            .small(),
    );
    // 取り消した行は、いつ・誰が取り消したかを、指を寄せると出す。
    if row.state == State::Revoked
        && let Some(at) = row.revoked_ms
    {
        let at = local_date_clock(at, offset(at));
        state.on_hover_text(text::exemption_revoked(lang, &at, row.revoked_by_text()));
    }
    let spotted = spot == Some(row.id.as_str());
    let number = if spotted {
        format!("▶ #{}", row.id)
    } else {
        format!("#{}", row.id)
    };
    ui.label(if spotted {
        RichText::new(number)
            .color(palette.accent)
            .small()
            .monospace()
            .strong()
    } else {
        mono(&number)
    });
    if orgs {
        ui.label(mono(&row.org));
    }
    ui.label(mono(&row.host));
    ui.label(mono(&row.path_pattern));
    ui.label(plain(&text::exemption_scope(lang, &row.scope)));
    ui.label(plain(&text::exemption_applies(lang, &row.applies_to)));
    ui.label(mono(&clipped(&row.user_agent)))
        .on_hover_text(&row.user_agent);
    ui.label(plain(&clipped(&row.reason)))
        .on_hover_text(&row.reason);
    ui.label(mono(&clock(row.expires_ms, &row.expires, offset)));
    ui.label(plain(&clipped(row.created_by_text())))
        .on_hover_text(format!(
            "{} {}",
            row.created_by,
            clock(row.created_ms, &row.created, offset)
        ));
    ui.label(mono(&row.limits_text()));
    if used {
        ui.label(mono(&row.used_text()));
    }
}
