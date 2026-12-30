//! 表の「定期実行」の画面: 予定ごとの枠（状態・次の回・直近の回の表）。
//!
//! 状態の語を決めるのは capture-ledger。分け方と、帯・数・読み直しの間の決めは、[`capture_deck_core::schedules`] が持つ
//! （capture-workbench の「定期実行」と同じ決め）。時刻は、ほかの画面と同じく、端末の暦で出す（予定の時差は、字で添える）。
use capture_deck_core::archives::local_clock;
use capture_deck_core::schedules::{Action, Health, Run, RunResult, Schedule};
use capture_deck_core::screen::{Screen, is_id};
use egui::{Align2, Grid, RichText, ScrollArea, Ui, Window};

use super::{TableActs, Tone};
use crate::app::screens::Source;
use crate::app::screens::schedules::{Confirm, Schedules, Writes};
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 失敗の理由を、表の中で切る長さ（字）。全文は、指を寄せると出る。
const CLIP: usize = 48;

/// 描くのに要る、周りの物。
#[derive(Clone, Copy)]
pub struct Env {
    /// 読む先（本物・作り物・まだ分からない）。
    pub source: Source,
    /// その時刻の、端末の暦の UTC からのずれ（分）。
    pub offset: fn(i64) -> i32,
    /// 今の時刻（UNIX のミリ秒。分かれば、遅れの長さを言う）。
    pub now_ms: Option<i64>,
}

/// 時刻の字（端末の暦。読めない時刻は「−」）。
fn clock(at_ms: Option<i64>, offset: fn(i64) -> i32) -> String {
    at_ms.map_or_else(|| "−".to_owned(), |at| local_clock(at, offset(at)))
}

/// 知らせの色。
pub(super) fn tone_color(palette: &Palette, tone: Tone) -> egui::Color32 {
    match tone {
        Tone::Ok => palette.ok,
        Tone::Warn => palette.warn,
        Tone::Bad => palette.bad,
        Tone::Plain => palette.mute,
    }
}

/// 定期実行の画面を描く。押した事（予定のボタン・確かめの窓の答え）は、`screen` に書く。
pub fn show(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    screen: &mut Schedules,
    env: Env,
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    if env.source == Source::Sample {
        ui.label(mute(t(
            lang,
            "作り物のデータ（作り物の予定を出す）",
            "Sample data (made-up schedules)",
        )));
    }
    // 読めなかった訳は、定期実行の帯が言う（どの表の画面にも出る帯。ここで、同じ文を、もう 1 度出さない）。
    // 操作の答え（送っている間は、そう言う）。
    if screen.writes.acting.busy() {
        ui.label(mute(t(lang, "送っている…", "Sending…")));
    } else if let Some((tone, said)) = &screen.writes.acting.said {
        ui.label(RichText::new(said).color(tone_color(palette, *tone)));
    }
    if let Some(confirm) = screen.writes.confirm.clone() {
        confirm_window(ui, lang, palette, &confirm, &mut screen.writes);
    }
    let Schedules { list, writes, .. } = screen;
    let Some(rows) = &list.got else {
        // 訊く先が、まだ分からない間は、訊いていないので、言わない。
        if list.busy() && env.source != Source::Unknown {
            ui.label(mute(t(lang, "読んでいる…", "Loading…")));
        }
        return;
    };
    if rows.is_empty() {
        if list.said.is_none() {
            ui.label(mute(t(
                lang,
                "予定は、まだ無い。「新しいクロール」の画面で、撮り方を決めて、「定期にする」を押すと、作れる",
                "No schedules yet. Set up a crawl on the New crawl screen and press \"Make it a schedule\"",
            )));
        }
        return;
    }
    // 答えを待つ間は、どの操作も、押せない（同じ頼みを、2 度送らない）。
    let busy = writes.acting.busy();
    ScrollArea::both()
        .id_salt("table-schedules")
        .auto_shrink(false)
        .show(ui, |ui| {
            for schedule in rows {
                if let Some(action) = card(ui, lang, palette, schedule, (env, busy), acts) {
                    writes.acts.act = Some((action, schedule.id.clone()));
                }
                ui.separator();
            }
        });
}

/// 予定 1 つの枠。押した操作を返す。
fn card(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    schedule: &Schedule,
    (env, busy): (Env, bool),
    acts: &mut TableActs,
) -> Option<Action> {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    ui.horizontal(|ui| {
        ui.label(RichText::new(&schedule.name).strong());
        // 状態は、字で言い分ける（色は、添えるだけ）。
        let color = match schedule.health {
            Health::Ok => palette.ok,
            Health::Blocked => palette.warn,
            Health::Paused => palette.mute,
            Health::Stuck | Health::Overdue | Health::Failing => palette.bad,
        };
        ui.label(RichText::new(text::schedule_health(lang, schedule, env.now_ms)).color(color));
    });
    let next = clock(schedule.next_run_ms, env.offset);
    let scripts = text::schedule_scripts(lang, &schedule.scripts);
    let cron = text::cron(lang, &schedule.cron);
    ui.label(mute(&match lang {
        Lang::Ja => format!(
            "{cron}（{}） ・ 次の回 {next} ・ 起点 {} ・ 深さ {} ・ {scripts}",
            schedule.timezone, schedule.seeds, schedule.max_depth
        ),
        Lang::En => format!(
            "{cron} ({}) · next run {next} · {} seeds · depth {} · {scripts}",
            schedule.timezone, schedule.seeds, schedule.max_depth
        ),
    }));
    // 操作: いま撮る・止めるか再開・固定し直す・消す。走ったままのクロールが在れば、締める。
    let mut pressed = None;
    ui.horizontal(|ui| {
        let toggle = if schedule.enabled {
            Action::Pause
        } else {
            Action::Resume
        };
        let closable = schedule.closable_crawl().map(|crawl| {
            let short: String = crawl.chars().take(8).collect();
            (Action::Close, Some(short))
        });
        let buttons = [Action::Run, toggle, Action::Repin, Action::Delete]
            .map(|action| (action, None))
            .into_iter()
            .chain(closable);
        for (action, short) in buttons {
            let name = text::schedule_action(lang, action, short.as_deref());
            let button = egui::Button::new(RichText::new(name).small());
            if ui.add_enabled(!busy, button).clicked() {
                pressed = Some(action);
            }
        }
    });
    if schedule.runs.is_empty() {
        ui.label(mute(t(lang, "まだ、回が無い", "No runs yet")));
        return pressed;
    }
    Grid::new(("schedule-runs", &schedule.id))
        .striped(true)
        .spacing([14.0, 4.0])
        .show(ui, |ui| {
            for name in [
                t(lang, "結果", "Result"),
                t(lang, "本来の時刻", "Due"),
                t(lang, "始まった", "Started"),
                t(lang, "遅れ", "Delay"),
                t(lang, "欠け", "Missed"),
                t(lang, "理由", "Reason"),
                t(lang, "前回からの変化", "Change"),
                "id",
            ] {
                ui.label(mute(name));
            }
            ui.end_row();
            for run in &schedule.runs {
                line(ui, lang, palette, run, env, acts);
                ui.end_row();
            }
        });
    pressed
}

/// 予定への操作（消す・締める）の、確かめの窓。相手は、開いた時の予定の写し（後ろの一覧が読み直されても、替わらない）。
fn confirm_window(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    confirm: &Confirm,
    writes: &mut Writes,
) {
    let short: Option<String> = confirm
        .crawl
        .as_deref()
        .map(|crawl| crawl.chars().take(8).collect());
    Window::new(t(lang, "操作の確かめ", "Confirm the action"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ui.ctx(), |ui| {
            ui.set_max_width(480.0);
            ui.label(text::schedule_confirm(
                lang,
                confirm.action,
                &confirm.name,
                short.as_deref(),
            ));
            ui.horizontal(|ui| {
                let yes = match confirm.action {
                    Action::Close => t(lang, "締めるのを送る", "Send the close"),
                    _ => t(lang, "消すのを送る", "Send the delete"),
                };
                // ほかの操作の答えを待つ間は、押せない（予定への操作は、画面に 1 つずつ）。
                let busy = writes.acting.busy();
                let send = egui::Button::new(RichText::new(yes).color(palette.bad));
                if ui.add_enabled(!busy, send).clicked() {
                    writes.acts.confirmed = true;
                }
                if busy {
                    ui.label(
                        RichText::new(t(
                            lang,
                            "ほかの操作の答えを待っている",
                            "Waiting for another action's answer",
                        ))
                        .color(palette.mute)
                        .small(),
                    );
                }
                if ui.button(t(lang, "やめる", "Cancel")).clicked() {
                    writes.acts.cancelled = true;
                }
            });
        });
}

/// 回の 1 行。
fn line(ui: &mut Ui, lang: Lang, palette: &Palette, run: &Run, env: Env, acts: &mut TableActs) {
    let small = |text: &str| RichText::new(text).small();
    let mono = |text: &str| RichText::new(text).small().monospace();
    let result = run.result();
    let color = match result {
        RunResult::Running => palette.warn,
        RunResult::Failed => palette.bad,
        RunResult::Partly(..) => palette.warn,
        RunResult::Captured(_) => palette.ok,
    };
    ui.label(small(&text::run_result(lang, result)).color(color));
    // 本来の時刻が無いのは、「いま撮る」の回。
    ui.label(mono(&if run.now_run {
        t(lang, "いま撮る", "Run now").to_owned()
    } else {
        clock(run.scheduled_ms, env.offset)
    }));
    ui.label(mono(&clock(run.started_ms, env.offset)));
    ui.label(small(&run.delay().map_or_else(String::new, |late| {
        let late = text::span(lang, late);
        match lang {
            Lang::Ja => format!("{late}遅れ"),
            Lang::En => format!("{late} late"),
        }
    })));
    ui.label(small(&if run.missed > 0 {
        match lang {
            Lang::Ja => format!("欠け {}", run.missed),
            Lang::En => format!("{} missed", run.missed),
        }
    } else {
        String::new()
    }));
    // 失敗の理由は、capture-ledger の字のまま（長ければ、切る。全文は、指を寄せると出る）。
    let error = run.error.as_deref().unwrap_or_default();
    let reason = ui.label(small(&if error.chars().count() > CLIP {
        format!("{}…", error.chars().take(CLIP).collect::<String>())
    } else {
        error.to_owned()
    }));
    if !error.is_empty() {
        reason.on_hover_text(error);
    }
    match &run.change {
        Some(change) => {
            // 変化の字から、その回の変化の画面へ移る（URL に書ける形の時だけ）。
            let name = small(&text::change(lang, change));
            let said = if is_id(&run.crawl) {
                let said = ui.link(name);
                if said.clicked() {
                    acts.go = Some(Screen::Changes {
                        crawl: Some(run.crawl.clone()),
                        page: None,
                    });
                }
                said
            } else {
                ui.label(name)
            };
            if let Some(headline) = &change.headline {
                said.on_hover_text(headline);
            }
        }
        None => {
            ui.label(small("—").color(palette.mute));
        }
    }
    // id は、クロールの画面へ移る（URL に書ける形の時だけ）。
    let short: String = run.crawl.chars().take(8).collect();
    if is_id(&run.crawl) {
        if ui.link(mono(&short)).clicked() {
            acts.go = Some(Screen::Crawl(run.crawl.clone()));
        }
    } else {
        ui.label(mono(&short));
    }
}
