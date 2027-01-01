//! 表の「例外」の画面: robots.txt の例外の一覧。
//!
//! 並べ方・字の決め・権限での出し分けは、[`capture_deck_core::exemptions`] が決める（capture-workbench の「例外」と
//! 同じ決め）。行が効いているかを決めるのは、capture-ledger（画面は、届いた状態を、字にするだけ）。
use capture_deck_core::archives::local_date_clock;
use capture_deck_core::exemptions::{Access, Row, State, has_orgs, has_used};
use egui::{Align2, ComboBox, Grid, RichText, ScrollArea, TextEdit, Ui, Window};

use super::{TableActs, Tone};
use crate::app::screens::Source;
use crate::app::screens::exemptions::{Confirm, Exemptions, Writes};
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

/// 表の列の出し分けと、行に要る物。
struct Columns<'a> {
    /// 24 時間で外した数の列・組織の列を出すか。
    used: bool,
    orgs: bool,
    /// URL が名指した番号。
    spot: Option<&'a str>,
    /// 権限（取り消すボタンを出す行を決める）。
    access: &'a Access,
    /// 取り消しの答えを待っている（その間は、ボタンを押せない）。
    revoking: bool,
    offset: fn(i64) -> i32,
}

/// 知らせの色。
fn tone_color(palette: &Palette, tone: Tone) -> egui::Color32 {
    match tone {
        Tone::Ok => palette.ok,
        Tone::Warn => palette.warn,
        Tone::Bad => palette.bad,
        Tone::Plain => palette.mute,
    }
}

/// 例外の画面を描く。欄の字と、押した事（登録する・取り消す・確かめの窓の答え）は、`screen` に書く。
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
    let missing = screen.missing().map(str::to_owned);
    let Exemptions {
        spot,
        list,
        no_route,
        access,
        me,
        writes,
        ..
    } = screen;
    // 権限の 1 行（見られない・決められない・読めない）。
    if let Some(note) = access.note {
        let said = text::exemptions_note(lang, note, me.said.as_deref());
        ui.label(RichText::new(said).color(palette.warn));
    }
    if !access.table {
        // 見られない画面に、確かめの窓と、前の答えを残さない。
        writes.confirm = None;
        return;
    }
    if let Some(said) = &list.said {
        ui.label(
            RichText::new(match lang {
                Lang::Ja => format!("robots.txt の例外を読めない: {said}"),
                Lang::En => format!("Cannot read robots.txt exemptions: {said}"),
            })
            .color(palette.bad),
        );
    }
    if let Some(number) = &missing {
        ui.label(RichText::new(text::exemption_missing(lang, number)).color(palette.bad));
    }
    // 取り消しの答え（送っている間は、そう言う）。
    if writes.revoking.busy() {
        ui.label(mute(t(lang, "取り消しを送っている…", "Revoking…")));
    } else if let Some((tone, said)) = &writes.revoking.said {
        ui.label(RichText::new(said).color(tone_color(palette, *tone)));
    }
    let can_write = access.writes() && !*no_route;
    // 表と、登録の欄を、まとめて縦に送る（列が多いので、表は、横にも送れる）。
    ScrollArea::both()
        .id_salt("table-exemptions")
        .auto_shrink(false)
        .show(ui, |ui| {
            match &list.got {
                None => {
                    // 訊く先が、まだ分からない間は、訊いていないので、言わない。
                    if list.busy() && source != Source::Unknown {
                        ui.label(mute(t(lang, "読んでいる…", "Loading…")));
                    }
                }
                Some(rows) if rows.is_empty() => {
                    if list.said.is_none() {
                        ui.label(mute(t(
                            lang,
                            "robots.txt の例外は、まだ無い",
                            "No robots.txt exemptions yet",
                        )));
                    }
                }
                Some(rows) => {
                    let columns = Columns {
                        used: has_used(rows),
                        orgs: has_orgs(rows),
                        spot: spot.as_deref(),
                        access,
                        revoking: writes.revoking.busy(),
                        offset,
                    };
                    grid(ui, lang, palette, rows, &columns, &mut writes.acts.ask_revoke);
                    if can_write {
                        ui.label(mute(t(
                            lang,
                            "取り消しは、次に送る段から効く（もう送った段には効かない）",
                            "Revoking takes effect from the next level sent (not for levels already sent)",
                        )));
                    }
                }
            }
            if access.view_only && !*no_route {
                ui.label(mute(t(
                    lang,
                    "登録と取り消しは、編集の権限がある人だけができる",
                    "Only people with edit permission can register or revoke",
                )));
            }
            if can_write {
                ui.separator();
                form(ui, lang, palette, writes);
            }
        });
    if let Some(confirm) = writes.confirm.clone() {
        confirm_window(ui, lang, palette, &confirm, writes);
    }
}

/// 一覧の表。
fn grid(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    rows: &[Row],
    columns: &Columns<'_>,
    ask_revoke: &mut Option<String>,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    Grid::new("exemptions-grid")
        .striped(true)
        .spacing([14.0, 4.0])
        .show(ui, |ui| {
            for (name, shown) in [
                (t(lang, "状態", "State"), true),
                (t(lang, "番号", "No."), true),
                (t(lang, "組織", "Org"), columns.orgs),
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
                    columns.used,
                ),
            ] {
                if shown {
                    ui.label(mute(name));
                }
            }
            ui.end_row();
            for row in rows {
                if line(ui, lang, palette, row, columns) {
                    *ask_revoke = Some(row.id.clone());
                }
                ui.end_row();
            }
        });
}

/// 一覧の 1 行。効いていない行は、控えめな色にする（状態の欄が、字で言う）。URL が名指した行には、印を付ける。
/// 「取り消す」を押したかを返す（ボタンは、状態の欄に置く: 列が多いので、右の端だと、見えない）。
fn line(ui: &mut Ui, lang: Lang, palette: &Palette, row: &Row, columns: &Columns<'_>) -> bool {
    let offset = columns.offset;
    let on = row.state == State::Active;
    let ink = if on { palette.fg } else { palette.mute };
    let plain = |text: &str| RichText::new(text).color(ink).small();
    let mono = |text: &str| RichText::new(text).color(ink).small().monospace();
    let state_color = match row.state {
        State::Active => palette.ok,
        State::Expired | State::Revoked => palette.mute,
        State::Other(_) => palette.warn,
    };
    let mut pressed = false;
    ui.horizontal(|ui| {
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
        if columns.access.may_revoke(row) {
            let button = egui::Button::new(RichText::new(t(lang, "取り消す", "Revoke")).small());
            pressed = ui.add_enabled(!columns.revoking, button).clicked();
        }
    });
    let spotted = columns.spot == Some(row.id.as_str());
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
    if columns.orgs {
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
    if columns.used {
        ui.label(mono(&row.used_text()));
    }
    pressed
}

/// 登録の欄。送る前に検査しない（字の決まりは、capture-ledger が、欄を名指して言う）。
fn form(ui: &mut Ui, lang: Lang, palette: &Palette, writes: &mut Writes) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    ui.label(
        RichText::new(t(
            lang,
            "例外を登録する（編集の権限がある人だけ）",
            "Register an exemption (edit permission required)",
        ))
        .strong(),
    );
    // いつも見える注意。欄の字より先に読ませる。
    for note in [
        t(
            lang,
            "辿ったリンクは、範囲が「辿ったリンクも」の行でも、path の型に当たる物だけが外れる",
            "Followed links are exempted only where they match the path pattern, even with scope \"followed links too\"",
        ),
        t(
            lang,
            "外した事は、クロールの記録と WACZ に残る",
            "Each exemption used is recorded in the crawl and in the WACZ",
        ),
        t(
            lang,
            "相手の利用規約は、別に確かめる（この仕組みは、robots.txt の見送りを外すだけ）",
            "Check the site's terms separately (this only lifts the robots.txt skip)",
        ),
    ] {
        ui.label(mute(&format!("・{note}")));
    }
    // capture-ledger が名指した欄の下に、訳を出す。名指しが無ければ、ボタンの下。
    let said = writes.registering.said.clone();
    let refused = writes.refused_field.clone();
    let mut said_shown = false;
    let mut under = |ui: &mut Ui, names: &[&str]| {
        let named = refused
            .as_deref()
            .is_some_and(|field| names.contains(&field));
        if named && let Some((tone, said)) = &said {
            ui.label(RichText::new(said).color(tone_color(palette, *tone)));
            said_shown = true;
        }
    };
    let fields = &mut writes.fields;
    ui.horizontal(|ui| {
        ui.label(mute(t(lang, "組織", "Organization")));
        match writes.orgs.as_slice() {
            [] => {
                ui.label(
                    RichText::new(t(lang, "組織が無い", "No organization")).color(palette.warn),
                );
            }
            [only] => {
                ui.label(RichText::new(only).monospace());
            }
            orgs => {
                ComboBox::from_id_salt("exemption-org")
                    .selected_text(fields.org.clone())
                    .show_ui(ui, |ui| {
                        for org in orgs {
                            ui.selectable_value(&mut fields.org, org.clone(), org);
                        }
                    });
            }
        }
    });
    under(ui, &["orgId"]);
    let line = |ui: &mut Ui, name: &str, value: &mut String, hint: &str, width: f32| {
        ui.horizontal(|ui| {
            let label = ui.label(mute(name));
            ui.add(
                TextEdit::singleline(value)
                    .desired_width(width)
                    .hint_text(hint),
            )
            .labelled_by(label.id);
        });
    };
    line(
        ui,
        t(lang, "ホスト", "Host"),
        &mut fields.host,
        "www.example.com",
        280.0,
    );
    ui.label(mute(t(
        lang,
        "ホストの名前だけ（要れば、ポートも）。scheme・path・wildcard は、書けない",
        "Host name only (with a port if needed). No scheme, path or wildcard",
    )));
    under(ui, &["host"]);
    line(
        ui,
        t(lang, "path の型", "Path pattern"),
        &mut fields.path_pattern,
        "/",
        280.0,
    );
    ui.label(mute(t(
        lang,
        "robots.txt と同じ書き方の 1 行で、/ で始める。空白と # は、書けない。空なら /（ホストの全部）",
        "One line in robots.txt syntax, starting with /. No spaces or #. Empty means / (the whole host)",
    )));
    under(ui, &["pathPattern"]);
    ui.horizontal(|ui| {
        ui.label(mute(t(lang, "範囲", "Scope")));
        for value in ["seeds", "links"] {
            let name = text::exemption_scope(lang, value);
            ui.radio_value(&mut fields.scope, value.to_owned(), name);
        }
    });
    ui.horizontal(|ui| {
        ui.label(mute(t(lang, "当たるクロール", "Applies to")));
        for value in ["all", "human"] {
            let name = text::exemption_applies(lang, value);
            ui.radio_value(&mut fields.applies_to, value.to_owned(), name);
        }
    });
    under(ui, &["scope", "appliesTo"]);
    line(
        ui,
        t(lang, "名乗る User-Agent", "User-Agent"),
        &mut fields.user_agent,
        "BrowserHive/1.0",
        360.0,
    );
    ui.label(mute(t(
        lang,
        "BrowserHive/<バージョン> と、任意で、説明のページの URL 1 つだけ（BrowserHive/1.0 (+https://example.com/bot)）。同じホストの効いている例外は、同じ User-Agent にする",
        "BrowserHive/<version>, optionally with one URL of an explanation page (BrowserHive/1.0 (+https://example.com/bot)). Active exemptions for one host share the same User-Agent",
    )));
    under(ui, &["userAgent"]);
    ui.horizontal(|ui| {
        let label = ui.label(mute(t(lang, "理由（必須）", "Reason (required)")));
        ui.add(
            TextEdit::multiline(&mut fields.reason)
                .desired_rows(2)
                .desired_width(420.0),
        )
        .labelled_by(label.id);
    });
    under(ui, &["reason"]);
    line(
        ui,
        t(lang, "期限（必須）", "Expires (required)"),
        &mut fields.expires,
        "YYYY-MM-DD",
        120.0,
    );
    let range = writes.days.as_ref().map(|(first, _, last)| match lang {
        Lang::Ja => format!("（{first} から {last} まで）"),
        Lang::En => format!(" ({first} to {last})"),
    });
    ui.label(mute(&format!(
        "{}{}",
        t(
            lang,
            "選んだ日の終わり（この端末の時刻で 23:59:59）まで効く。登録から 90 日まで",
            "Valid until the end of that day (23:59:59 on this device), up to 90 days from now",
        ),
        range.unwrap_or_default()
    )));
    under(ui, &["expiresAt"]);
    line(
        ui,
        t(lang, "1 日の上限（ページ）", "Daily limit (pages)"),
        &mut fields.daily_limit,
        "100",
        80.0,
    );
    line(
        ui,
        t(lang, "1 クロールのリンクの上限", "Link limit per crawl"),
        &mut fields.link_limit,
        "20",
        80.0,
    );
    ui.label(mute(t(
        lang,
        "空なら、capture-ledger の既定（100・20）。1 日は 10,000 まで、リンクは 1,000 まで",
        "Empty means capture-ledger's defaults (100 and 20). Up to 10,000 per day and 1,000 links",
    )));
    under(ui, &["dailyLimit", "linkLimit"]);
    // 答えを待つ間は、押せない（同じ登録を、2 度送らない）。
    let busy = writes.registering.busy();
    let button = egui::Button::new(t(lang, "登録する", "Register"));
    if ui.add_enabled(!busy, button).clicked() {
        writes.acts.register = true;
    }
    if busy {
        ui.label(mute(t(lang, "登録を送っている…", "Registering…")));
    } else if !said_shown && let Some((tone, said)) = &said {
        ui.label(RichText::new(said).color(tone_color(palette, *tone)));
    }
}

/// 取り消しの確かめの窓。相手は、開いた時の行の写し（後ろの一覧が読み直されても、替わらない）。
fn confirm_window(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    confirm: &Confirm,
    writes: &mut Writes,
) {
    Window::new(t(lang, "取り消しの確かめ", "Confirm revoking"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ui.ctx(), |ui| {
            ui.set_max_width(460.0);
            ui.label(text::exemption_revoke_ask(
                lang,
                &confirm.number,
                &confirm.org,
                &confirm.host,
                &confirm.path_pattern,
            ));
            ui.horizontal(|ui| {
                let yes = RichText::new(t(lang, "取り消しを送る", "Send the revocation"))
                    .color(palette.bad);
                if ui.button(yes).clicked() {
                    writes.acts.confirmed = true;
                }
                if ui.button(t(lang, "やめる", "Cancel")).clicked() {
                    writes.acts.cancelled = true;
                }
            });
        });
}
