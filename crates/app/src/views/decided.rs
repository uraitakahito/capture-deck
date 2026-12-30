//! クロールの詳細の「規則と robots.txt」: 規則ごとの数・落とした物（規則・どれにも当たらない・robots.txt）・robots.txt
//! を例外で外して撮った物・robots.txt を読んだ結果・撮った時の robots.txt の本文（当たった行と、組の行に印）。
//!
//! 数え方は、[`capture_deck_core::decisions`] が決める（capture-workbench のクロールの詳細と、同じ決め）。決めたのも、
//! 残したのも、capture-ledger で、画面は、数え直すだけ。robots.txt の字は、相手の site の物なので、訳さず、字として
//! 出す。人がした事は、`screen.pick` に書く。
use capture_deck_core::archives::local_clock;
use capture_deck_core::decisions::{self, Decided as Answer, Fetch, Mark, RobotsLine, Why};
use capture_deck_core::ledger::epoch_ms;
use capture_deck_core::screen::Screen;
use egui::{Color32, Grid, Label, RichText, ScrollArea, Ui};

use super::TableActs;
use crate::app::screens::decided::{Decided, Pick};
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 「規則と robots.txt」を描く。`offset` は、その時刻の、端末の暦の UTC からのずれ。
pub fn show(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    screen: &mut Decided,
    offset: fn(i64) -> i32,
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    let mut pick = None;
    ui.horizontal(|ui| {
        let reload = egui::Button::new(t(lang, "読み直す", "Reload"));
        if ui.add_enabled(!screen.decided.busy(), reload).clicked() {
            pick = Some(Pick::Reload);
        }
        if screen.decided.busy() {
            ui.label(mute(t(lang, "読んでいる…", "Loading…")));
        }
    });
    if let Some(said) = &screen.decided.said {
        let said = match lang {
            Lang::Ja => format!("規則の判断を読めません: {said}"),
            Lang::En => format!("Cannot read the rule decisions: {said}"),
        };
        ui.label(RichText::new(said).color(palette.bad));
    }
    if let Some(answer) = &screen.decided.got {
        ScrollArea::vertical()
            .id_salt("decided-scroll")
            .auto_shrink(false)
            .show(ui, |ui| {
                body(
                    ui,
                    lang,
                    palette,
                    (screen, answer),
                    offset,
                    (&mut pick, acts),
                );
            });
    }
    if pick.is_some() {
        screen.pick = pick;
    }
}

/// 判断の中身。
fn body(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (screen, answer): (&Decided, &Answer),
    offset: fn(i64) -> i32,
    (pick, acts): (&mut Option<Pick>, &mut TableActs),
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    let mono = |text: &str| RichText::new(text).monospace().small();
    // 規則ごとの数。決めたリンクが 1 本も無ければ、数を並べない（どの規則にも「当たっていません」が付き、読み違える）。
    if answer.decisions.is_empty() {
        ui.label(mute(t(
            lang,
            "規則で決めたリンクはありません",
            "No link was decided by a rule",
        )));
    } else {
        ui.label(t(
            lang,
            "規則ごと（別々の URL を段ごとに数えて足した数）",
            "Per rule (distinct URLs counted per level, then summed)",
        ));
        Grid::new("decided-rules")
            .num_columns(4)
            .spacing([14.0, 3.0])
            .show(ui, |ui| {
                for tally in decisions::rule_tallies(answer) {
                    let name = if tally.rule == 0 {
                        t(
                            lang,
                            "どれにも当たらない（落とす）",
                            "Matched no rule (dropped)",
                        )
                        .to_owned()
                    } else {
                        format!("{}. {}", tally.rule, text::rule_action(lang, &tally.action))
                    };
                    ui.label(RichText::new(name).small());
                    ui.label(mono(&tally.pattern));
                    ui.label(mono(&text::decided_urls(lang, tally.links)));
                    if tally.rule != 0 && tally.links == 0.0 {
                        let never = t(lang, "当たっていません", "never matched");
                        ui.label(RichText::new(never).color(palette.warn).small());
                    } else {
                        ui.label("");
                    }
                    ui.end_row();
                }
            });
    }
    // 落とした物。
    let drops = decisions::drops(answer);
    if !drops.is_empty() {
        ui.add_space(6.0);
        ui.label(t(
            lang,
            "落とした物（規則と robots.txt・ホスト名ごと）",
            "Dropped (by rule and by robots.txt, per hostname)",
        ));
        for (at, row) in drops.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(text::decided_why(lang, row.why)).small());
                ui.label(mono(&row.hostname));
                ui.label(mono(&text::decided_urls(lang, row.links)));
                if let Some(limited) = row.limited {
                    ui.label(mute(&match lang {
                        Lang::Ja => format!("うち上限で止まった {limited}"),
                        Lang::En => format!("{limited} of them stopped at the exemption limit"),
                    }));
                }
                ui.label(mute(&row.sample));
            });
            if row.why == Why::Robots {
                lines(ui, lang, palette, (&row.lines, ("drop", at)), pick);
            }
        }
    }
    // robots.txt を、例外で外して撮った物（落とした物には、混ぜない。撮った物なので）。
    if !answer.overridden.is_empty() {
        ui.add_space(6.0);
        ui.label(t(
            lang,
            "robots.txt を例外で外して撮った物（例外・ホスト名ごと）",
            "Captured by lifting robots.txt with an exemption (per exemption and hostname)",
        ));
        for (at, row) in answer.overridden.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                let name = RichText::new(format!(
                    "{} #{}",
                    t(lang, "例外", "exemption"),
                    row.exemption_id
                ));
                // 例外の番号は、例外の画面へ（番号が、URL に書ける形の時）。
                if capture_deck_core::exemptions::is_number(&row.exemption_id) {
                    if ui.link(name.small()).clicked() {
                        acts.go = Some(Screen::Exemptions(Some(row.exemption_id.clone())));
                    }
                } else {
                    ui.label(name.small());
                }
                ui.label(mono(&row.hostname));
                ui.label(mono(&text::decided_urls(lang, row.pages)));
                if row.failed > 0.0 {
                    let failed = row.failed;
                    let said = match lang {
                        Lang::Ja => format!("撮れなかった {failed}"),
                        Lang::En => format!("{failed} failed"),
                    };
                    ui.label(RichText::new(said).color(palette.warn).small());
                }
                ui.label(mute(&row.sample));
            });
            lines(ui, lang, palette, (&row.lines, ("lift", at)), pick);
        }
    }
    // robots.txt を読んだ結果。見送りの無いホストも在る（読めずに、全部撮ったホストは、ここにしか出ない）。
    if !answer.fetches.is_empty() {
        ui.add_space(6.0);
        ui.label(t(
            lang,
            "robots.txt を読んだ結果（段・ホストごと）",
            "What reading robots.txt gave (per level and host)",
        ));
        let any_body = answer.fetches.iter().any(|read| read.body_sha256.is_some());
        for (at, read) in answer.fetches.iter().enumerate() {
            let (said, treatment) = text::robots_read(lang, read);
            let color = match decisions::fetch_tone(&read.outcome) {
                Some("bad") => palette.bad,
                Some(_) => palette.warn,
                None => palette.fg,
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(mute(&match lang {
                    Lang::Ja => format!("段 {}", read.depth),
                    Lang::En => format!("level {}", read.depth),
                }));
                ui.label(mono(&read.hostname));
                ui.label(RichText::new(said).color(color).small());
                ui.label(mute(treatment));
                // 撮った時の全文。取れたのに、本文の無い読み（残せなかった・古い capture-ledger）は、そう言う。
                match &read.body_sha256 {
                    Some(sha256) if decisions::is_sha256(sha256) => {
                        // 同じ字のボタンが並ぶので、どの読みの物かを、名で引ける（読み上げも、段とホストを言う）。
                        let full = ui.small_button(t(lang, "全文", "Full text"));
                        full.widget_info(|| {
                            let name = text::robots_full(lang, read);
                            egui::WidgetInfo::labeled(egui::Role::Button, true, name)
                        });
                        if full.clicked() {
                            *pick = Some(Pick::Robots {
                                sha256: sha256.clone(),
                                hit: None,
                                read: Some(at),
                            });
                        }
                    }
                    None if read.outcome == "fetched" && any_body => {
                        ui.label(mute(t(lang, "本文なし", "no body")));
                    }
                    _ => {}
                }
            });
        }
    }
    let mut jumped = false;
    if let Some((sha256, hit, at)) = &screen.robots {
        ui.add_space(6.0);
        ui.separator();
        // 頭の 1 行は、「全文」を押した読みから作る（同じ本文を、別のホスト・別の段が読んでいる事が在る）。当たった
        // 行から開いた時と、読み直しで並びが替わった時は、その本文を読んだ、初めの読み。
        let read = at
            .and_then(|at| answer.fetches.get(at))
            .filter(|read| read.body_sha256.as_deref() == Some(sha256.as_str()))
            .or_else(|| decisions::fetch_of(answer, sha256));
        let jump = screen.robots_jump.get();
        let shown = (screen, read, hit.as_ref());
        jumped = robots_text(ui, lang, palette, shown, (offset, jump), pick);
    }
    if jumped {
        screen.robots_jump.set(false);
    }
}

/// robots.txt の、当たった行（束の行の、すぐ下に）。本文の sha256 を持つ行は、その行に印を付けた本文を、開ける。
fn lines(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (lines, place): (&[RobotsLine], (&str, usize)),
    pick: &mut Option<Pick>,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    for (at, line) in lines.iter().enumerate() {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(18.0);
            ui.label(
                RichText::new(text::robots_line(lang, line))
                    .monospace()
                    .small(),
            );
            ui.label(mute(&text::decided_urls(lang, line.pages)));
            ui.label(mute(&line.sample));
            if let Some(sha256) = line
                .body_sha256
                .as_ref()
                .filter(|sha| decisions::is_sha256(sha))
            {
                let open = t(lang, "robots.txt を開く", "Open the robots.txt");
                // 同じ字のボタンが並ぶので、置き場所で、別の部品にする。
                let button = ui.push_id((place, at), |ui| ui.small_button(open)).inner;
                if button.clicked() {
                    *pick = Some(Pick::Robots {
                        sha256: sha256.clone(),
                        hit: Some(line.clone()),
                        read: None,
                    });
                }
            }
        });
    }
}

/// robots.txt の本文の枠の高さ（これより長い本文は、枠の中で巻く）。
const ROBOTS_HEIGHT: f32 = 360.0;

/// 撮った時の robots.txt の本文。頭に、どの robots.txt を、いつ・何で照らしたか。当たった行と、組の行に、印。
///
/// 本文は、相手の site の物で、長さは、相手が決める。**見えている行だけを、組む**（枠の中で巻く）。`jump` なら、
/// 当たった行まで巻く。本文を出して、巻いたかを返す（巻くのは、開いた直後の 1 度だけ）。
fn robots_text(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (screen, read, hit): (&Decided, Option<&Fetch>, Option<&RobotsLine>),
    (offset, jump): (fn(i64) -> i32, bool),
    pick: &mut Option<Pick>,
) -> bool {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("robots.txt").strong());
        if ui
            .small_button(t(lang, "robots.txt を閉じる", "Close the robots.txt"))
            .clicked()
        {
            *pick = Some(Pick::CloseRobots);
        }
    });
    if let Some(read) = read {
        // 当たった行の束は、段を跨ぐので、行から開いた時は、段を出さない。
        let at = read
            .fetched_at
            .as_deref()
            .and_then(epoch_ms)
            .map(|at| local_clock(at, offset(at)))
            .unwrap_or_default();
        ui.label(mute(&text::robots_head(lang, read, hit.is_none(), &at)));
    }
    if let Some(said) = &screen.robots_text.said {
        let said = match lang {
            Lang::Ja => format!("robots.txt を読めません: {said}"),
            Lang::En => format!("Cannot read the robots.txt: {said}"),
        };
        ui.label(RichText::new(said).color(palette.bad));
    }
    let Some(body) = &screen.robots_text.got else {
        if screen.robots_text.busy() {
            ui.label(mute(t(
                lang,
                "robots.txt を読んでいます…",
                "Reading the robots.txt…",
            )));
        }
        return false;
    };
    let lines = decisions::robots_txt_lines(body, hit);
    let row = ui
        .spacing()
        .interact_size
        .y
        .max(ui.text_style_height(&egui::TextStyle::Small));
    let mut area = ScrollArea::vertical()
        .id_salt("robots-text")
        .max_height(ROBOTS_HEIGHT)
        .auto_shrink([false, true]);
    // 当たった行を、枠の頭から 3 行目あたりに置く。
    if jump {
        let at = lines
            .iter()
            .position(|(_, _, mark)| *mark == Mark::Hit)
            .unwrap_or(0);
        let above = at.saturating_sub(3) as f32;
        area = area.vertical_scroll_offset(above * (row + ui.spacing().item_spacing.y));
    }
    area.show_rows(ui, row, lines.len(), |ui, shown| {
        for (n, line, mark) in &lines[shown] {
            robots_line(ui, lang, palette, (*n, line, *mark));
        }
    });
    true
}

/// robots.txt の本文の 1 行（行の番号・字・印）。
fn robots_line(ui: &mut Ui, lang: Lang, palette: &Palette, (n, line, mark): (usize, &str, Mark)) {
    let (color, note): (Color32, &str) = match mark {
        Mark::Hit => (
            palette.bad,
            t(
                lang,
                "この URL はこの行で断られた",
                "this line refused the URL",
            ),
        ),
        Mark::Group => (palette.accent, ""),
        Mark::Plain => (palette.fg, ""),
    };
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("{n:>4}"))
                .monospace()
                .color(palette.mute)
                .small(),
        );
        let mut said = RichText::new(line).monospace().small().color(color);
        if mark == Mark::Hit {
            said = said.strong();
        }
        ui.add(Label::new(said).extend());
        if !note.is_empty() {
            ui.label(RichText::new(note).color(palette.bad).small());
        }
    });
}
