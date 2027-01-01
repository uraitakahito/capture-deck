//! 表: 上の帯のタブ（[`tabs`]。描くのは上の帯）で画面を選び、その下に、その画面を出す。
//!
//! - クロール: 上に一覧を表で、下の枠に、選んだクロールの様子（左）と、ページの表（右）を見る。
//! - 新しいクロール・アーカイブ・検証・WACZ の中身・検索・例外・定期実行: 表だけが持つ画面。
use capture_deck_core::crawl::{Crawl, CrawlState, PageState, StateKind};
use capture_deck_core::fidelity::Tally;
use egui::{Grid, Panel, ProgressBar, RichText, ScrollArea, Ui};

use capture_deck_core::screen::{Profile, Screen};

use super::{
    CrawlPane, Data, Fx, Panes, TableActs, archives, changes, check, exemptions, fidelity, history,
    links, page_color, schedules, scripts, search, start, state_color, trace, wacz,
};
use crate::app::screens::Screens;
use crate::app::screens::decided::{Decided, Pick, Tab};
use crate::app::screens::fix::{Answer, Fixing};
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 表のタブ 1 つ。
pub struct TabItem {
    /// タブの名（数が付いていれば、名の後ろに）。
    pub name: String,
    /// 押した時に移る画面。
    pub target: Screen,
    /// 今の画面のタブか（灯す）。
    pub on: bool,
    /// 数が付いているか（困った予定が在る）。
    pub marked: bool,
}

/// 表のタブを、並べる順に。上の帯が描く（[`capture_deck_core::tabs`] で、並べる数を決める）。
pub fn tabs(lang: Lang, screen: &Screen, screens: &Screens) -> Vec<TabItem> {
    let trouble = capture_deck_core::schedules::trouble_count(screens.schedules.rows());
    // 変化のタブには、直近の回の要約が止まった予定の数を付ける。
    let stalled = capture_deck_core::schedules::stalled_count(screens.schedules.rows());
    let tab = |name: String, target: Screen, on: bool, marked: bool| TabItem {
        name,
        target,
        on,
        marked,
    };
    let mut tabs = vec![
        tab(
            text::tab_crawls(lang).to_owned(),
            Screen::Crawls,
            // 経緯は、クロールのページの表から開くので、クロールのタブを灯す。
            matches!(
                screen,
                Screen::Crawls | Screen::Crawl(_) | Screen::Trace { .. }
            ),
            false,
        ),
        tab(
            text::tab_start(lang).to_owned(),
            Screen::Start,
            matches!(screen, Screen::Start),
            false,
        ),
        // 検証と、WACZ の中身は、アーカイブから開くので、アーカイブのタブを灯す。
        tab(
            text::tab_archives(lang).to_owned(),
            Screen::Archives,
            matches!(
                screen,
                Screen::Archives | Screen::Archive(_) | Screen::Check { .. } | Screen::Wacz { .. }
            ),
            false,
        ),
        // 定期実行のタブには、上の帯の下に出ている予定の数を付ける。
        tab(
            text::tab_schedules(lang, trouble),
            Screen::Schedules,
            matches!(screen, Screen::Schedules),
            trouble > 0,
        ),
        tab(
            text::tab_changes(lang, stalled),
            Screen::Changes {
                crawl: None,
                page: None,
            },
            // URL の履歴は、変化の画面から開くので、変化のタブを灯す。
            matches!(screen, Screen::Changes { .. } | Screen::History { .. }),
            stalled > 0,
        ),
        tab(
            "Capture scripts".to_owned(),
            Screen::Scripts(None),
            matches!(screen, Screen::Scripts(_)),
            false,
        ),
        tab(
            text::tab_search(lang).to_owned(),
            Screen::Search,
            matches!(screen, Screen::Search),
            false,
        ),
    ];
    // 例外のタブは、見られる組織が無いと分かった時だけ、隠す（今、その画面を開いていれば、出したまま）。
    let on_exemptions = matches!(screen, Screen::Exemptions(_));
    if screens.exemptions.access.tab || on_exemptions {
        tabs.push(tab(
            text::tab_exemptions(lang).to_owned(),
            Screen::Exemptions(None),
            on_exemptions,
            false,
        ));
    }
    tabs
}

/// 表を描く。`screen` は、今の画面。答えは、人がした事（行の link で選んだ画面・行の id を押して選んだクロール）。
pub fn show(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    data: &Data,
    screen: &Screen,
    panes: Panes<'_>,
) -> TableActs {
    let mut acts = TableActs::default();
    let now_ms = panes.crawl.now_ms;
    // 定期実行の帯: 撮れていない予定（走ったまま・遅れている・直近の回が失敗）と、予定を読めない時に、どの画面でも出す。
    // 手では、閉じない（原因が直ると、消える）。
    if let Some(said) = schedule_band(lang, &panes.screens.schedules, now_ms) {
        Panel::top("schedule-band").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(said).color(palette.bad).small());
                if !matches!(screen, Screen::Schedules)
                    && ui
                        .link(RichText::new(t(lang, "定期実行を開く", "open schedules")).small())
                        .clicked()
                {
                    acts.go = Some(Screen::Schedules);
                }
            });
        });
    }
    match screen {
        Screen::Crawls | Screen::Crawl(_) => {
            let (pane, screens) = (panes.crawl, panes.screens);
            let more = More {
                decided: &mut screens.decided,
                fixing: &mut screens.fixing,
            };
            let more = (pane, more);
            crawls(
                ui,
                lang,
                palette,
                data,
                more,
                (panes.offset, panes.fx),
                &mut acts,
            );
        }
        Screen::Start => {
            let has_seeds = !panes.start.form.seed_list().is_empty();
            // 送る本文が上限を越えた時・一覧を読めていないのに、このクロール専用の script を書いている時は、
            // 「定期にする」も、押せない（「クロールを始める」と同じ）。
            let stopped = panes.start.unread || panes.start.size.is_some_and(|size| size.over);
            let (allowed, screens) = (panes.start.allowed, panes.screens);
            // 走らせるものの欄を開くと、窓より長くなる。縦に巻く。
            ScrollArea::vertical()
                .id_salt("start-scroll")
                .auto_shrink(false)
                .show(ui, |ui| {
                    let run = (&mut screens.run, panes.source);
                    start::show(ui, lang, palette, panes.start, run, &mut acts);
                    let writes = &mut screens.schedules.writes;
                    let can = (has_seeds && !stopped, allowed);
                    start::schedule(ui, lang, palette, can, writes);
                });
        }
        Screen::Archives => archives::list(ui, lang, palette, panes.archives, &mut acts),
        Screen::Archive(id) => {
            let (screens, offset) = (panes.screens, panes.offset);
            // 絵を 3 枚並べるので、窓が低ければ、巻いて見る。
            ScrollArea::vertical()
                .id_salt("archive-one-scroll")
                .auto_shrink(false)
                .show(ui, |ui| {
                    archives::one(ui, lang, palette, id, panes.archive, &mut acts);
                    fidelity::compared(ui, lang, palette, &mut screens.compared, offset);
                });
        }
        Screen::Check { archive, profile } => {
            let which = (archive.as_str(), *profile);
            check::show(ui, lang, palette, which, panes.check, &mut acts);
        }
        Screen::Search => {
            let (screens, env) = (panes.screens, (panes.source, panes.offset));
            search::show(ui, lang, palette, &mut screens.search, env, &mut acts);
        }
        Screen::Exemptions(_) => {
            let (screens, env) = (panes.screens, (panes.source, panes.offset));
            exemptions::show(ui, lang, palette, &mut screens.exemptions, env, &mut acts);
        }
        Screen::Changes { crawl, .. } => {
            let (screens, env) = (panes.screens, (panes.source, panes.offset));
            let crawl = crawl.as_deref();
            changes::show(
                ui,
                lang,
                palette,
                crawl,
                &mut screens.changes,
                env,
                &mut acts,
            );
        }
        Screen::Scripts(_) => {
            let env = (panes.source, panes.start.allowed, panes.offset);
            let screens = panes.screens;
            scripts::show(ui, lang, palette, &mut screens.scripts, env, &mut acts);
        }
        Screen::History { .. } => {
            let (screens, env) = (panes.screens, (panes.source, panes.offset));
            history::show(ui, lang, palette, &mut screens.history, env, &mut acts);
        }
        Screen::Wacz { .. } => {
            let (screens, source) = (panes.screens, panes.source);
            wacz::show(ui, lang, palette, &mut screens.wacz, source, &mut acts);
        }
        Screen::Trace { .. } => {
            let (screens, source) = (panes.screens, panes.source);
            trace::show(ui, lang, palette, &mut screens.trace, source, &mut acts);
        }
        Screen::Links { crawl, .. } => {
            let listed = data.crawls.iter().find(|each| each.key == *crawl);
            let (screens, source) = (panes.screens, panes.source);
            links::show(
                ui,
                lang,
                palette,
                listed,
                &mut screens.links,
                source,
                &mut acts,
            );
        }
        Screen::Schedules => {
            let env = schedules::Env {
                source: panes.source,
                offset: panes.offset,
                now_ms,
            };
            let screens = panes.screens;
            schedules::show(ui, lang, palette, &mut screens.schedules, env, &mut acts);
        }
    }
    acts
}

/// クロールの画面: 一覧と、選んだクロールの様子。人がした事（行の id を押して選んだクロール・行の link・「続きを読む」）
/// を、`acts` に書く。
/// クロールの詳細が、欄の様子を書き替える物（規則と robots.txt の欄・型の誤りと直し方）。
struct More<'a> {
    decided: &'a mut Decided,
    fixing: &'a mut Fixing,
}

fn crawls(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    data: &Data,
    (pane, more): (CrawlPane<'_>, More<'_>),
    (offset, fx): (fn(i64) -> i32, Fx<'_>),
    acts: &mut TableActs,
) {
    let selected = data.watched_index();
    // 上に一覧、下に、選んだクロールの様子（左）と、ページの表（右）。一覧も、ページの表の URL も、幅を広く使う
    // （右に枠を置くと、幅 1280 の画面で、一覧の右端の列が隠れた）。下の枠は、境を引いて、高さを替えられる。
    Panel::bottom("table-detail")
        .default_size(DETAIL_HEIGHT)
        .min_size(140.0)
        .show(ui, |ui| {
            if let Some(crawl) = data.watched() {
                Panel::left("table-detail-summary")
                    .resizable(false)
                    .exact_size(SUMMARY_WIDTH)
                    .show(ui, |ui| summary(ui, lang, palette, crawl, acts));
                detail(ui, lang, palette, data, (pane, more, offset), acts);
            }
        });
    ui.label(RichText::new(data.note(lang)).color(palette.mute).small());
    ScrollArea::both().show(ui, |ui| {
        Grid::new("table-crawls")
            .striped(true)
            .num_columns(9)
            .spacing([18.0, 10.0])
            .show(ui, |ui| {
                for head in [
                    t(lang, "状態", "State"),
                    "ID",
                    t(lang, "始めた人", "Started by"),
                    t(lang, "起点", "Origin"),
                    t(lang, "ページ", "Pages"),
                    t(lang, "リンク", "Links"),
                    "WACZ",
                    t(lang, "時間", "Took"),
                    t(lang, "始めた時刻", "Started"),
                ] {
                    ui.label(RichText::new(head).color(palette.mute).small());
                }
                ui.end_row();
                for (index, crawl) in data.crawls.iter().enumerate() {
                    // 走っているクロールの様子の字は、脈を打ち、動いたクロールは、灯る。済んだクロールは、印だけを色にする。
                    super::state_text(
                        ui,
                        palette,
                        RichText::new(text::crawl_state(lang, crawl.state)),
                        (crawl.state.kind() == StateKind::Ok).then(|| fx.crawl(&crawl.key)),
                        fx.state(crawl, state_color(palette, crawl.state), palette.fg),
                    );
                    let row = ui.selectable_label(Some(index) == selected, crawl.id.as_str());
                    // 選んだ時は、枠が、外へ広がりながら消える。
                    Fx::ripple(
                        ui.painter(),
                        row.rect,
                        palette.accent,
                        fx.chose_crawl(&crawl.key),
                    );
                    if row.clicked() {
                        acts.chosen = Some(index);
                    }
                    ui.label(who_text(crawl));
                    ui.label(crawl.origin.as_str());
                    // 数が動いた時は、数の字を、見せ方の色へ寄せて灯す。
                    ui.label(
                        RichText::new(pages_text(crawl)).color(
                            palette
                                .fg
                                .lerp_to_gamma(palette.accent, fx.crawl(&crawl.key)),
                        ),
                    );
                    // リンクの数が、段ごとに足した延べの時は、印を付ける（別の段で同じ URL が出ると、2 度数える）。
                    let links = crawl.links_text();
                    if crawl.listing.links_summed {
                        ui.label(format!("{links} *")).on_hover_text(t(
                            lang,
                            "段ごとに足した延べ（同じ URL を、2 度数えている事が在る）",
                            "Summed per step (the same URL may be counted twice)",
                        ));
                    } else {
                        ui.label(links);
                    }
                    ui.label(match crawl.listing.wacz {
                        0 => "−".to_owned(),
                        wacz => wacz.to_string(),
                    });
                    let took = pane.now_ms.and_then(|now| crawl.took(now));
                    ui.label(took.unwrap_or_else(|| "−".to_owned()));
                    // 始めた時刻は、端末の暦で出す（アーカイブの撮った時刻と同じ。読めない時刻は、答えの字から作った物）。
                    ui.label(crawl.listing.started_ms.map_or_else(
                        || crawl.started.clone(),
                        |at| capture_deck_core::archives::local_clock(at, offset(at)),
                    ));
                    ui.end_row();
                }
            });
    });
}

/// 始めた人の字: 「名 / 組織」。どちらかが無ければ、在る方だけ。両方無ければ `−`。
fn who_text(crawl: &Crawl) -> String {
    let listing = &crawl.listing;
    match (listing.who.is_empty(), listing.org.is_empty()) {
        (false, false) => format!("{} / {}", listing.who, listing.org),
        (false, true) => listing.who.clone(),
        (true, false) => listing.org.clone(),
        (true, true) => "−".to_owned(),
    }
}

/// ページの数の字。走っている間は「済んだ数 / 全部」、終わった物は取れた数。
fn pages_text(crawl: &Crawl) -> String {
    match crawl.state {
        CrawlState::Running => format!("{} / {}", crawl.captured + crawl.failed, crawl.total()),
        _ => crawl.captured.to_string(),
    }
}

/// ページの表の 1 行の高さ（見えている行だけを描くために、決めておく）。
const ROW_HEIGHT: f32 = 22.0;

/// 下の枠の、初めの高さと、左の「様子」の幅。
const DETAIL_HEIGHT: f32 = 300.0;
const SUMMARY_WIDTH: f32 = 300.0;

/// 選んだクロールの様子（名・状態・数・進み）。
fn summary(ui: &mut Ui, lang: Lang, palette: &Palette, crawl: &Crawl, acts: &mut TableActs) {
    ui.label(
        RichText::new(format!("DETAIL / {}", crawl.id))
            .color(palette.accent)
            .small(),
    );
    ui.heading(crawl.origin.as_str());
    super::state_text(
        ui,
        palette,
        RichText::new(text::crawl_state(lang, crawl.state)),
        (crawl.state.kind() == StateKind::Ok).then_some(0.0),
        state_color(palette, crawl.state),
    );
    Grid::new("table-detail-numbers")
        .num_columns(2)
        .spacing([18.0, 6.0])
        .show(ui, |ui| {
            let rows = [
                (
                    t(lang, "深さ", "Depth"),
                    format!("{} / {}", crawl.depth, crawl.max_depth),
                    palette.fg,
                ),
                // 取れた数は、ふつうの字の色（色の字で目を引くのは、取れなかった数だけ）。
                (
                    t(lang, "取れた", "Captured"),
                    crawl.captured.to_string(),
                    palette.fg,
                ),
                (
                    t(lang, "取れず", "Failed"),
                    crawl.failed.to_string(),
                    palette.bad,
                ),
                (
                    t(lang, "待ち", "Pending"),
                    crawl.pending.to_string(),
                    palette.fg,
                ),
            ];
            for (name, value, color) in rows {
                ui.label(RichText::new(name).color(palette.mute));
                ui.label(RichText::new(value).color(color));
                ui.end_row();
            }
        });
    // 進みの棒。字は棒の右に置き、塗った所・塗っていない所のどちらの上にも乗せない（塗りの上では色が近く、塗って
    // いない所は地と同じ色なので、どちらかで字が消える）。塗っていない所も地と同じ色なので、枠を控えめな字の色で描き、
    // 棒の長さを見せる。右から並べて、字の幅を引いた残りを棒の幅にする（高さは 1 行に限る。限らないと、残りの
    // 高さを全て取り、下の link が押せなくなる）。
    let line = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(
        line,
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.label(
                RichText::new(format!(
                    "{} / {}",
                    crawl.captured + crawl.failed,
                    crawl.total()
                ))
                .color(palette.fg),
            );
            let bar = ui.add(
                ProgressBar::new(crawl.progress())
                    .desired_width(ui.available_width())
                    .fill(palette.accent),
            );
            ui.painter().rect_stroke(
                bar.rect,
                bar.rect.height() / 2.0,
                egui::Stroke::new(1.0, palette.mute),
                egui::StrokeKind::Inside,
            );
        },
    );
    // リンクの構成の画面へ（id が、URL に書ける形の時だけ）。
    if capture_deck_core::screen::is_id(&crawl.key)
        && ui
            .link(t(lang, "リンクの構成を開く", "Open the link structure"))
            .clicked()
    {
        acts.go = Some(Screen::Links {
            crawl: crawl.key.clone(),
            page: None,
        });
    }
    pack(ui, lang, palette, crawl, acts);
}

/// クロールの WACZ を、1 つの file（`.multi.wacz`）に包んで落とす link。合本の書けたバージョンが在るクロールだけ。本数が
/// 上限を越えるクロールには、link の代わりに、訳を出す（越えるバージョンは、capture-ledger が断る）。
fn pack(ui: &mut Ui, lang: Lang, palette: &Palette, crawl: &Crawl, acts: &mut TableActs) {
    use capture_deck_core::ledger::{PACK_LIMIT, PACK_SLOW, pack_path};
    let Some(target) = crawl
        .listing
        .pack_rev
        .and_then(|rev| pack_path(&crawl.key, rev))
    else {
        return;
    };
    let count = crawl.listing.wacz;
    if count > PACK_LIMIT {
        ui.label(
            RichText::new(text::pack_too_many(lang, count, PACK_LIMIT))
                .color(palette.mute)
                .small(),
        );
        return;
    }
    let name = if count > PACK_SLOW {
        t(
            lang,
            "1 つの WACZ に包んで落とす（開くのに時間がかかる）",
            "Download as one WACZ (slow to open)",
        )
    } else {
        t(lang, "1 つの WACZ に包んで落とす", "Download as one WACZ")
    };
    if ui
        .link(name)
        .on_hover_text(text::pack_about(lang, count))
        .clicked()
    {
        acts.pack = Some(target);
    }
}

/// 選んだクロールの詳細。本物のデータでは、capture-ledger から読めた詳細（`pane`）と、ページの表を出す。作り物の
/// データでは、作り物のページから、取れなかったページを出す。
fn detail(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    data: &Data,
    (pane, more, offset): (CrawlPane<'_>, More<'_>, fn(i64) -> i32),
    acts: &mut TableActs,
) {
    if data.live {
        let crawl = data.watched().map(|crawl| crawl.key.as_str());
        live_detail(ui, lang, palette, (crawl, pane), (more, offset), acts);
        return;
    }
    if !data.pages_loaded() {
        return;
    }
    ui.label(RichText::new(t(lang, "取れなかったページ", "Pages that failed")).color(palette.mute));
    for page in &data.pages {
        if page.state == PageState::Failed {
            let label = match &page.reason {
                Some(reason) => format!("{reason} {}", page.path),
                None => page.path.clone(),
            };
            ui.label(RichText::new(label).color(palette.bad));
        }
    }
}

/// 走らせた capture scripts（並びが、走る順）。登録済みの物は、走ったバージョンを読む link（番号は使い回されうるので、sha256 の
/// 頭も渡す。読む所が、食い違いを言う）。このクロール専用の物は、「欄に戻す」（直して、撮り直すため）。
fn ran_list(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (crawl, scripts): (Option<&str>, &[capture_deck_core::ledger::Ran]),
    fixing: &mut Fixing,
    acts: &mut TableActs,
) {
    use capture_deck_core::reading::Target;
    if scripts.is_empty() {
        return;
    }
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    ui.label(mute(t(
        lang,
        "走らせたもの（並びが実行順）",
        "What ran (in order)",
    )));
    for ran in scripts {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&ran.id).monospace().small());
            if !ran.sites.is_empty() {
                ui.label(mute(&text::run_sites(lang, &ran.sites)));
            }
            ui.label(mute(&text::ran_about(lang, ran)));
            if ran.hidden {
                ui.label(mute(&text::ran_hidden(lang, ran.alias.as_deref())));
            }
            match (&ran.inline, ran.version, crawl) {
                (Some((name, _)), _, Some(crawl)) => {
                    let back = match lang {
                        Lang::Ja => format!("{name} を欄に戻す"),
                        Lang::En => format!("Put {name} back in the form"),
                    };
                    if ui.small_button(back).clicked() {
                        acts.put_back = Some((crawl.to_owned(), name.clone(), ran.hidden));
                    }
                    // 型の誤りの在る「このクロール専用の script」には、直し方を訊く道も（押した時だけ、Claude を呼ぶ）。
                    let errors = fixing.crawl == crawl
                        && fixing
                            .diagnosis
                            .got
                            .as_ref()
                            .is_some_and(|found| found.has_errors_in(&ran.id));
                    if errors {
                        // 答えを待つ間は、どの script の物も、押せない（送るのは、1 つずつ）。
                        let busy = fixing.asking.busy();
                        let mine = fixing.asked_of(crawl, name);
                        let label = text::fix_ask(
                            lang,
                            name,
                            mine && busy,
                            mine && fixing.answer.is_some(),
                        );
                        if ui
                            .add_enabled(!busy, egui::Button::new(label).small())
                            .clicked()
                        {
                            fixing.ask = Some(name.clone());
                        }
                    }
                }
                (None, Some(version), _) => {
                    let read = RichText::new(text::run_read(lang, &ran.id)).small();
                    if ui.link(read).clicked() {
                        let sha: String = ran.sha256.chars().take(12).collect();
                        acts.go = Some(Screen::Scripts(Some(Target::Script {
                            id: ran.id.clone(),
                            version: Some(version),
                            sha: Some(sha).filter(|sha| !sha.is_empty()),
                            line: None,
                        })));
                    }
                }
                _ => {}
            }
        });
        // 訊いた答え（訊いた相手の行の下に）。
        if let (Some((name, _)), Some(crawl)) = (&ran.inline, crawl)
            && fixing.asked_of(crawl, name)
        {
            match fix_answer(ui, lang, palette, fixing) {
                Some(Applying::Pressed) => fixing.apply = true,
                Some(Applying::Answered(replace)) => fixing.apply_answer = Some(replace),
                None => {}
            }
        }
    }
}

/// 取り直した、型の誤り。**Claude は、呼ばずに出る**: 行の失敗の文は、capture-ledger の上限で切られ、初めの数件しか
/// 無い。ここには、みなが、capture script・行と列つきで並ぶ。
fn type_errors(ui: &mut Ui, lang: Lang, palette: &Palette, fixing: &Fixing) {
    use capture_deck_core::fix::Diagnosis;
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    if let Some(said) = &fixing.diagnosis.said {
        ui.label(
            RichText::new(text::diag_trouble(lang, said))
                .color(palette.bad)
                .small(),
        );
    } else if fixing.no_route {
        let said = text::diag_trouble(lang, text::diag_no_route(lang));
        ui.label(RichText::new(said).color(palette.bad).small());
    }
    match &fixing.diagnosis.got {
        None => {
            if fixing.diagnosis.busy() {
                ui.label(mute(t(
                    lang,
                    "型の誤りを取り直している…",
                    "Fetching the type errors again…",
                )));
            }
        }
        Some(Diagnosis::Clean { typescript }) => {
            ui.label(mute(&text::diag_clean(lang, typescript)));
        }
        Some(found @ Diagnosis::Errors { typescript, rows }) => {
            ui.label(RichText::new(text::diag_title(lang, typescript, rows.len())).small());
            Grid::new("type-errors")
                .num_columns(4)
                .spacing([10.0, 2.0])
                .show(ui, |ui| {
                    for head in [
                        "Capture script",
                        t(lang, "行:列", "Line:col"),
                        "code",
                        t(lang, "文", "Message"),
                    ] {
                        ui.label(mute(head));
                    }
                    ui.end_row();
                    for row in rows {
                        for cell in [&row.place, &row.at, &row.code] {
                            ui.label(RichText::new(cell).monospace().small());
                        }
                        ui.label(RichText::new(&row.message).small());
                        ui.end_row();
                    }
                });
            if found.lacks_values() {
                ui.label(
                    RichText::new(text::diag_lacks(lang))
                        .color(palette.warn)
                        .small(),
                );
            }
        }
    }
}

/// 直したバージョンを欄に戻す所で、人がした事。
enum Applying {
    /// 「直したバージョンを欄に戻す」を押した。
    Pressed,
    /// 置き換えるかの問いに、答えた（置き換えるか）。
    Answered(bool),
}

/// 直し方を訊いた答え: 通った直しなら、1 行（検査に使ったバージョン・回数と費用）・直した誤りの訳・差分（消した行と、足した
/// 行を、行の番号と印で）・「直したバージョンを欄に戻す」。断りなら、訳と、断った案。「欄に戻す」の所で、人がした事を返す。
fn fix_answer(ui: &mut Ui, lang: Lang, palette: &Palette, fixing: &Fixing) -> Option<Applying> {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    let mut apply = None;
    match &fixing.answer {
        None => {}
        Some(Answer::Fixed(fixed)) => {
            ui.label(
                RichText::new(text::fix_passed(lang, fixed))
                    .color(palette.ok)
                    .small(),
            );
            for note in &fixed.notes {
                ui.label(mute(&text::fix_note(lang, note)));
            }
            for hunk in capture_deck_core::fix::diff(&fixed.edits) {
                ui.label(mute(&text::fix_hunk(lang, hunk.from, hunk.to)));
                for line in &hunk.lines {
                    let (sign, color) = if line.added {
                        ('+', palette.ok)
                    } else {
                        ('-', palette.bad)
                    };
                    ui.label(
                        RichText::new(format!("{:>4} {sign} {}", line.no, line.text))
                            .monospace()
                            .small()
                            .color(color),
                    );
                }
            }
            if fixed.source.is_some() {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .small_button(t(
                            lang,
                            "直したバージョンを欄に戻す",
                            "Put the fixed version back in the form",
                        ))
                        .clicked()
                    {
                        apply = Some(Applying::Pressed);
                    }
                    ui.label(mute(text::fix_only_types(lang)));
                });
                // 書きかけを、黙って消さない: 新しいクロールの欄が空でなければ、置き換えるかを訊く。
                if let Some(lines) = fixing.replace_ask {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(text::run_replace_ask(lang, lines))
                                .color(palette.warn)
                                .small(),
                        );
                        let replace = t(
                            lang,
                            "直したバージョンで置き換える",
                            "Replace with the fixed version",
                        );
                        if ui.small_button(replace).clicked() {
                            apply = Some(Applying::Answered(true));
                        }
                        let cancel = t(lang, "置き換えない", "Keep what is there");
                        if ui.small_button(cancel).clicked() {
                            apply = Some(Applying::Answered(false));
                        }
                    });
                }
            }
        }
        Some(Answer::Refused {
            tone,
            said,
            refusals,
        }) => {
            let color = match tone {
                super::Tone::Ok => palette.ok,
                super::Tone::Warn => palette.warn,
                super::Tone::Bad => palette.bad,
                super::Tone::Plain => palette.mute,
            };
            ui.label(RichText::new(said).color(color).small());
            if !refusals.is_empty() {
                ui.label(mute(&text::fix_refusals(lang, refusals)));
            }
        }
    }
    apply
}

/// 本物のクロールの、一覧に無い欄と、ページの表。
fn live_detail(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (crawl, pane): (Option<&str>, CrawlPane<'_>),
    (more, offset): (More<'_>, fn(i64) -> i32),
    acts: &mut TableActs,
) {
    let More { decided, fixing } = more;
    if let Some(detail) = pane.detail {
        if let Some(error) = &detail.error {
            ui.label(RichText::new(error).color(palette.bad));
        }
        if detail.record_random {
            ui.label(
                RichText::new(t(lang, "乱数を記録した", "Recorded random values"))
                    .color(palette.mute)
                    .small(),
            );
        }
        // 型の検査で落ちたクロール: 取り直した、型の誤り（開いているクロールの物の時だけ）。
        if crawl == Some(fixing.crawl.as_str()) {
            type_errors(ui, lang, palette, fixing);
        }
        // いちばん新しい段を、Windmill に送り直した様子（1 回で受け取られた段には、何も言わない）。
        if let Some(resend) = detail
            .dispatch
            .as_ref()
            .and_then(capture_deck_core::ledger::resend)
        {
            let color = if resend.bad {
                palette.bad
            } else {
                palette.warn
            };
            ui.label(
                RichText::new(text::resend(lang, &resend))
                    .color(color)
                    .small(),
            );
        }
        if let Some(max_pages) = detail.max_pages {
            ui.label(
                RichText::new(format!(
                    "{} {max_pages}",
                    t(lang, "ページの数の上限", "Page limit")
                ))
                .color(palette.mute)
                .small(),
            );
        }
        if !detail.rules.is_empty() {
            ui.label(
                RichText::new(t(lang, "辿る規則", "Rules"))
                    .color(palette.mute)
                    .small(),
            );
            for (action, pattern) in &detail.rules {
                ui.label(
                    RichText::new(format!("{action}: {pattern}"))
                        .monospace()
                        .small(),
                );
            }
        }
        ran_list(ui, lang, palette, (crawl, &detail.scripts), fixing, acts);
        if let Some((name, lines)) = pane.back_ask {
            // 書きかけを、黙って消さない: 欄が空でなければ、置き換えるかを訊く。
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(text::run_replace_ask(lang, lines))
                        .color(palette.warn)
                        .small(),
                );
                let replace = match lang {
                    Lang::Ja => format!("{name} で置き換える"),
                    Lang::En => format!("Replace with {name}"),
                };
                if ui.small_button(replace).clicked() {
                    acts.put_back_answer = Some(true);
                }
                if ui.small_button(t(lang, "やめる", "Cancel")).clicked() {
                    acts.put_back_answer = Some(false);
                }
            });
        }
        if pane.back_busy {
            ui.label(
                RichText::new(t(
                    lang,
                    "欄に戻す TypeScript を読んでいる…",
                    "Loading the TypeScript to put back…",
                ))
                .color(palette.mute)
                .small(),
            );
        } else if let Some(said) = pane.back_said {
            ui.label(
                RichText::new(text::run_back_failed(lang, said))
                    .color(palette.bad)
                    .small(),
            );
        }
    }
    ui.separator();
    // 右の欄に出す物を、切り替える: ページの表か、規則と robots.txt の判断。
    ui.horizontal(|ui| {
        for (tab, name) in [
            (Tab::Pages, t(lang, "ページ", "Pages")),
            (
                Tab::Decided,
                t(lang, "規則と robots.txt", "Rules and robots.txt"),
            ),
        ] {
            let on = decided.tab == tab;
            if ui
                .selectable_label(on, RichText::new(name).small())
                .clicked()
                && !on
            {
                decided.pick = Some(Pick::Tab(tab));
            }
        }
    });
    if decided.tab == Tab::Decided {
        super::decided::show(ui, lang, palette, decided, offset, acts);
        return;
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new(t(lang, "ページの表", "Page rows")).color(palette.mute));
        ui.label(RichText::new(pane.rows.len().to_string()).color(palette.fg));
        if pane.loading {
            ui.label(
                RichText::new(t(lang, "読んでいる…", "Loading…"))
                    .color(palette.mute)
                    .small(),
            );
        } else if pane.more
            && ui
                .small_button(t(lang, "続きを読む", "Load more"))
                .clicked()
        {
            acts.more = true;
        }
    });
    let marks = Tally::of(pane.rows.iter().map(|row| row.fidelity));
    let part = pane.more.then_some(pane.rows.len());
    if fidelity::tally(ui, lang, palette, marks, (part, pane.gave_up)) {
        acts.again = true;
    }
    // 見えている行だけを描く（続きを読むと、数百行になる）。
    ScrollArea::vertical()
        .id_salt("table-pages")
        .auto_shrink(false)
        .show_rows(ui, ROW_HEIGHT, pane.rows.len(), |ui, range| {
            for row in &pane.rows[range] {
                ui.horizontal(|ui| {
                    ui.set_height(ROW_HEIGHT);
                    let state = match row.state {
                        PageState::Captured => t(lang, "取れた", "captured"),
                        PageState::Failed => t(lang, "取れず", "failed"),
                        PageState::Pending => t(lang, "待ち", "pending"),
                        PageState::Skipped => t(lang, "取らない", "skipped"),
                    };
                    let color = match row.state {
                        // 待ちの色（枠の線の色）は、字には暗い。
                        PageState::Pending => palette.mute,
                        state => page_color(palette, state),
                    };
                    super::state_text(
                        ui,
                        palette,
                        RichText::new(state).small(),
                        (row.state == PageState::Captured).then_some(0.0),
                        color,
                    );
                    if let Some(archive) = &row.archive {
                        let open = RichText::new(t(lang, "開く", "open")).small();
                        if ui.link(open).clicked() {
                            acts.go = Some(Screen::Archive(archive.clone()));
                        }
                        let check = RichText::new(t(lang, "検証", "check")).small();
                        if ui.link(check).clicked() {
                            acts.go = Some(Screen::Check {
                                archive: archive.clone(),
                                profile: Profile::Spec,
                            });
                        }
                    }
                    if let Some(archive) = &row.archive {
                        fidelity::mark(ui, lang, palette, (row.fidelity, archive), acts);
                    }
                    // 取り込みを頼んだページは、経緯を持つ（クロールの id と、ページの id が、URL に書ける形の時）。
                    let trace = crawl
                        .filter(|crawl| {
                            row.traced
                                && capture_deck_core::screen::is_id(crawl)
                                && capture_deck_core::links::is_page(&row.id)
                        })
                        .map(|crawl| Screen::Trace {
                            crawl: crawl.to_owned(),
                            page: row.id.clone(),
                        });
                    if let Some(trace) = &trace {
                        let name = RichText::new(t(lang, "経緯", "trace")).small();
                        if ui.link(name).clicked() {
                            acts.go = Some(trace.clone());
                        }
                    }
                    // 撮れたページは、同じ URL の、ほかの取り込みへ（URL の履歴の画面）。
                    if row.archive.is_some() {
                        super::changes::history_link(ui, lang, &row.url, acts);
                    }
                    if let Some(reason) = &row.reason {
                        ui.label(RichText::new(reason).color(color).small());
                    }
                    // ログの、気を付ける行・誤りの行の数。押すと、経緯の画面のログを、その行だけに絞って開く。
                    if row.errors > 0 || row.warnings > 0 {
                        let counts = format!("error {} · warn {}", row.errors, row.warnings);
                        let counts = RichText::new(counts).color(palette.warn).small();
                        match trace {
                            Some(trace) => {
                                if ui.link(counts).clicked() {
                                    acts.go = Some(trace);
                                    acts.log_trouble = true;
                                }
                            }
                            None => {
                                ui.label(counts);
                            }
                        }
                    }
                    ui.add(egui::Label::new(RichText::new(&row.url).small()).truncate())
                        .on_hover_text(&row.url);
                });
            }
        });
}

/// 定期実行の帯の文。予定を読めなかった時は、そう言う（読めない事を、「何も起きていない」と取り違えない）。出す物が
/// 無ければ、`None`。
fn schedule_band(
    lang: Lang,
    schedules: &crate::app::screens::schedules::Schedules,
    now_ms: Option<i64>,
) -> Option<String> {
    if let Some(said) = &schedules.list.said {
        return Some(text::schedules_unreadable(lang, said));
    }
    let lines: Vec<String> = capture_deck_core::schedules::in_band(schedules.rows())
        .map(|schedule| text::schedule_band(lang, schedule, now_ms))
        .collect();
    (!lines.is_empty()).then(|| lines.join(" / "))
}
