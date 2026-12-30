//! 表の「定期実行」の画面: 予定ごとの枠（状態・次の回・直近の回の表）。
//!
//! 状態の語を決めるのは capture-ledger。分け方と、帯・数・読み直しの間の決めは、[`capture_deck_core::schedules`] が持つ
//! （capture-workbench の「定期実行」と同じ決め）。時刻は、ほかの画面と同じく、端末の暦で出す（予定の時差は、字で添える）。
use capture_deck_core::archives::local_clock;
use capture_deck_core::schedules::{Health, Run, RunResult, Schedule};
use capture_deck_core::screen::{Screen, is_id};
use egui::{Grid, RichText, ScrollArea, Ui};

use super::TableActs;
use crate::app::screens::Source;
use crate::app::screens::schedules::Schedules;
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

/// 定期実行の画面を描く。
pub fn show(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    screen: &Schedules,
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
    if let Some(said) = &screen.list.said {
        ui.label(RichText::new(text::schedules_unreadable(lang, said)).color(palette.bad));
    }
    let Some(rows) = &screen.list.got else {
        // 訊く先が、まだ分からない間は、訊いていないので、言わない。
        if screen.list.busy() && env.source != Source::Unknown {
            ui.label(mute(t(lang, "読んでいる…", "Loading…")));
        }
        return;
    };
    if rows.is_empty() {
        if screen.list.said.is_none() {
            ui.label(mute(t(lang, "予定は、まだ無い", "No schedules yet")));
        }
        return;
    }
    ScrollArea::both()
        .id_salt("table-schedules")
        .auto_shrink(false)
        .show(ui, |ui| {
            for schedule in rows {
                card(ui, lang, palette, schedule, env, acts);
                ui.separator();
            }
        });
}

/// 予定 1 つの枠。
fn card(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    schedule: &Schedule,
    env: Env,
    acts: &mut TableActs,
) {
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
    if schedule.runs.is_empty() {
        ui.label(mute(t(lang, "まだ、回が無い", "No runs yet")));
        return;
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
            let said = ui.label(small(&text::change(lang, change)));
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
