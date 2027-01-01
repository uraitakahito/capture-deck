//! 表の「Capture scripts」の画面: 左に、登録済みの capture scripts の一覧（既定で走るバージョン・サイト用・既定では走らないバージョン）と、
//! 受け皿の型。右に、名指した 1 つのバージョン（か、型）の、事実の 1 行と、本文（行の番号つき）。
//!
//! 読むだけ。本文は、capture-ledger が持つ TypeScript のまま（走った JS とは、行が合わない）。色は、付けない。行の番号を
//! 押すと、URL に、その行を書く（押した事は、`screen.line` に書く）。
use capture_deck_core::archives::local_day;
use capture_deck_core::reading::{self, Doc, Standing, Target};
use capture_deck_core::screen::Screen;
use egui::{Panel, RichText, ScrollArea, Ui};

use super::TableActs;
use crate::app::screens::Source;
use crate::app::screens::scripts::Scripts;
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 画面が要る、周りの物: 読む先・この人が、クロールを始めてよいか（capture scripts を見られるのは、始められる人だけ）・
/// その時刻の、端末の暦の UTC からのずれ。
pub type Env = (Source, Option<bool>, fn(i64) -> i32);

/// capture script 1 つを開く画面（バージョンと行は、名指さない）。
fn script(id: &str, version: Option<u32>) -> Screen {
    Screen::Scripts(Some(Target::Script {
        id: id.to_owned(),
        version,
        sha: None,
        line: None,
    }))
}

/// Capture scripts の画面を描く。
pub fn show(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    screen: &mut Scripts,
    (source, allowed, offset): Env,
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    if source == Source::Sample {
        ui.label(mute(t(
            lang,
            "作り物のデータ（作り物の capture scripts を出す）",
            "Sample data (made-up capture scripts)",
        )));
    }
    if let Some(said) = &screen.latest.said {
        ui.label(RichText::new(text::script_unreadable(lang, said)).color(palette.bad));
    }
    Panel::left("scripts-list")
        .default_size(260.0)
        .min_size(180.0)
        .show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt("scripts-list-scroll")
                .show(ui, |ui| {
                    list(ui, lang, palette, screen, (source, allowed), acts)
                });
        });
    match screen.target.clone() {
        None => {
            // 開く物が無い（登録が無く、型も無い）か、まだ読んでいる。
            if screen.latest.busy() && source != Source::Unknown {
                ui.label(mute(t(lang, "読んでいる…", "Loading…")));
            }
        }
        Some(Target::Types { line }) => types(ui, lang, palette, screen, (allowed, offset), line),
        Some(Target::Script {
            id,
            version,
            sha,
            line,
        }) => {
            let named = (id.as_str(), version, sha.as_deref(), line);
            one(ui, lang, palette, screen, named, (allowed, offset), acts);
        }
    }
}

/// 左の一覧。
fn list(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    screen: &Scripts,
    (source, allowed): (Source, Option<bool>),
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    let open = match &screen.target {
        Some(Target::Script { id, .. }) => Some(id.as_str()),
        _ => None,
    };
    let latest = screen.latest.got.as_deref();
    let [anywhere, on_sites, off] = reading::groups(latest.unwrap_or_default());
    let mut item = |ui: &mut Ui, listed: &reading::Listed| {
        ui.horizontal(|ui| {
            if ui
                .selectable_label(open == Some(listed.id.as_str()), listed.id.as_str())
                .clicked()
            {
                acts.go = Some(script(&listed.id, None));
            }
            ui.label(mute(&format!("v{}", listed.version)));
            if !listed.sites.is_empty() {
                ui.label(mute(&listed.sites.join(" ")));
            }
        });
    };
    ui.label(mute(t(lang, "既定で走る", "Run by default")));
    if anywhere.is_empty() {
        // 見る権限が無い人に、「登録が無い」とは言わない。権限が分かるまでも、言わない。
        let said = match (allowed, latest) {
            (Some(false), _) => t(
                lang,
                "（capture scripts を見る権限がありません。クロールを始められる人だけが見られます）",
                "(you may not view the capture scripts; only people who can start crawls can)",
            ),
            (Some(true), Some([])) => t(
                lang,
                "（登録済みの capture scripts が無い）",
                "(no capture scripts are registered)",
            ),
            (_, None) if source == Source::Unknown || !screen.latest.busy() => "",
            (_, None) => t(lang, "読んでいる…", "Loading…"),
            _ => t(lang, "（無し）", "(none)"),
        };
        ui.label(mute(said));
    }
    for listed in anywhere {
        item(ui, listed);
    }
    if !on_sites.is_empty() {
        ui.add_space(6.0);
        ui.label(mute(t(
            lang,
            "サイト用（起点がそのサイトのとき）",
            "For sites (when a seed is on the site)",
        )));
        for listed in on_sites {
            item(ui, listed);
        }
    }
    if !off.is_empty() {
        ui.add_space(6.0);
        ui.label(mute(t(
            lang,
            "既定では走らない（選べば走る）",
            "Not run by default (runs when chosen)",
        )));
        for listed in off {
            item(ui, listed);
        }
    }
    ui.add_space(6.0);
    ui.label(mute(t(lang, "書くための型", "Types for writing")));
    match (&screen.types.got, screen.types_missing, allowed) {
        (Some(types), _, _) => {
            ui.horizontal(|ui| {
                let on = matches!(screen.target, Some(Target::Types { .. }));
                if ui.selectable_label(on, "host.d.ts").clicked() {
                    acts.go = Some(Screen::Scripts(Some(Target::Types { line: None })));
                }
                ui.label(mute(&format!("v{}", types.version)));
            });
        }
        // 受け皿の型も、見る権限が無い人には、capture-ledger が 404 を返す。「capture-ledger に無い」とは言わない。
        (None, true, Some(false)) => {
            ui.label(mute(t(
                lang,
                "host.d.ts（見る権限がありません）",
                "host.d.ts (you may not view it)",
            )));
        }
        (None, true, Some(true)) => {
            ui.label(mute(t(
                lang,
                "host.d.ts（capture-ledger に無い）",
                "host.d.ts (not in capture-ledger)",
            )));
        }
        _ => {}
    }
}

/// 取り込んだ日の字（端末の暦）。
fn date(doc: &Doc, offset: fn(i64) -> i32) -> Option<String> {
    doc.created_ms.map(|at| local_day(at, offset(at)))
}

/// 受け皿の型。
fn types(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    screen: &mut Scripts,
    (allowed, offset): (Option<bool>, fn(i64) -> i32),
    line: Option<u32>,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    if let Some(said) = &screen.types.said {
        ui.label(RichText::new(text::script_unreadable(lang, said)).color(palette.bad));
    }
    let Scripts {
        types,
        types_missing,
        line: picked,
        jump,
        ..
    } = screen;
    let Some(doc) = &types.got else {
        ui.label(RichText::new("host.d.ts").strong());
        if *types_missing {
            let said = if allowed == Some(false) {
                t(
                    lang,
                    "受け皿の型を見る権限がありません。クロールを始められる人だけが見られます。",
                    "You may not view the host types. Only people who can start crawls can.",
                )
            } else {
                t(
                    lang,
                    "受け皿の型はまだ capture-ledger に在りません。capture-ledger で capture scripts を取り込むと、入ります。",
                    "The host types are not in capture-ledger yet. Importing the capture scripts in capture-ledger adds them.",
                )
            };
            ui.label(RichText::new(said).color(palette.warn));
        } else if types.busy() {
            ui.label(mute(t(lang, "読んでいる…", "Loading…")));
        }
        return;
    };
    ui.label(RichText::new(format!("host.d.ts v{}", doc.version)).strong());
    ui.label(mute(&text::script_meta(
        lang,
        doc,
        date(doc, offset).as_deref(),
    )));
    ui.horizontal_wrapped(|ui| {
        if ui.small_button(t(lang, "写す", "Copy")).clicked() {
            ui.ctx().copy_text(doc.source.clone());
        }
        ui.label(mute(t(
            lang,
            "受け皿 __bh の型（capture-scripts の types/host.d.ts の写し）。",
            "The types of the host object __bh (a copy of capture-scripts' types/host.d.ts).",
        )));
    });
    source_lines(ui, palette, &doc.source, line, (picked, jump));
}

/// capture script の 1 つのバージョン。
fn one(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    screen: &mut Scripts,
    (id, version, sha, line): (&str, Option<u32>, Option<&str>, Option<u32>),
    (allowed, offset): (Option<bool>, fn(i64) -> i32),
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    if let Some(said) = &screen.entries.said {
        ui.label(RichText::new(text::script_unreadable(lang, said)).color(palette.bad));
    }
    if screen.not_registered {
        ui.label(RichText::new(id).strong());
        // capture-ledger は、見る権限が無い人（クロールを始められない人）にも、登録が無い時と同じ 404 を返す。権限が
        // 無い人に、「登録が無い」とは言わない。権限が分かるまでも、言わない。
        match allowed {
            Some(true) => {
                ui.label(RichText::new(text::script_not_registered(lang, id)).color(palette.bad));
            }
            Some(false) => {
                ui.label(
                    RichText::new(t(
                        lang,
                        "この capture script を見る権限がありません。クロールを始められる人だけが見られます。",
                        "You may not view this capture script. Only people who can start crawls can.",
                    ))
                    .color(palette.warn),
                );
            }
            None => {}
        }
        return;
    }
    let shown = screen.shown_version();
    let latest = screen.latest.got.as_deref().unwrap_or_default();
    let default = reading::default_version(latest, id);
    let Some(entries) = &screen.entries.got else {
        ui.label(RichText::new(id).strong());
        if screen.entries.busy() {
            ui.label(mute(t(lang, "読んでいる…", "Loading…")));
        }
        return;
    };
    // 見出し: 名とバージョン・バージョンの link（押すと、そのバージョンへ移る）。
    ui.horizontal_wrapped(|ui| {
        let name = match shown {
            Some(version) => format!("{id} v{version}"),
            None => id.to_owned(),
        };
        ui.label(RichText::new(name).strong());
        for entry in entries {
            let chip = text::script_chip(
                lang,
                entry.version,
                default == Some(entry.version),
                entry.enabled,
            );
            if ui
                .selectable_label(shown == Some(entry.version), RichText::new(chip).small())
                .clicked()
            {
                acts.go = Some(script(id, Some(entry.version)));
            }
        }
    });
    // 名指したバージョンが、バージョンの一覧に無い。
    let listed = shown.filter(|version| entries.iter().any(|entry| entry.version == *version));
    if listed.is_none() {
        // バージョンの一覧を読み直している間は、言わない（一覧が、新しく登録されたバージョンを言い、バージョンの一覧が、まだ古い時が在る）。
        if screen.entries.busy() {
            ui.label(mute(t(lang, "読んでいる…", "Loading…")));
        } else if let Some(version) = shown.or(version) {
            ui.label(RichText::new(text::script_version_gone(lang, version)).color(palette.warn));
        }
        return;
    }
    if let Some(said) = &screen.doc.said {
        ui.label(RichText::new(text::script_unreadable(lang, said)).color(palette.bad));
    }
    let Scripts {
        doc,
        line: picked,
        jump,
        template,
        replace_ask,
        ..
    } = screen;
    let Some(doc) = &doc.got else {
        if doc.busy() {
            ui.label(mute(t(lang, "読んでいる…", "Loading…")));
        }
        return;
    };
    if !doc.sites.is_empty() {
        ui.label(mute(&doc.sites.join(" ")));
    }
    let standing = reading::standing(doc, default);
    ui.horizontal_wrapped(|ui| {
        ui.label(mute(&format!(
            "{} · {}",
            text::script_meta(lang, doc, date(doc, offset).as_deref()),
            text::script_options(lang, doc.options.as_deref())
        )));
        let tint = match standing {
            Standing::Default | Standing::DefaultOnSites(_) => palette.ok,
            Standing::Disabled | Standing::NotDefault => palette.warn,
            Standing::Other(_) => palette.mute,
        };
        ui.label(
            RichText::new(text::script_standing(lang, &standing))
                .color(tint)
                .small(),
        );
    });
    ui.horizontal_wrapped(|ui| {
        if ui.small_button(t(lang, "写す", "Copy")).clicked() {
            ui.ctx().copy_text(doc.source.clone());
        }
        // 新しいクロールの、このクロール専用の script の欄に写して、その画面へ移る（書く道は、通らない）。
        if ui
            .small_button(t(lang, "下敷きにする", "Use as a template"))
            .on_hover_text(t(
                lang,
                "このバージョンを、新しいクロールの「このクロール専用の script」の欄に写す",
                "Copy this version into the one-off script field of a new crawl",
            ))
            .clicked()
        {
            *template = Some(false);
        }
        ui.label(mute(t(
            lang,
            "走った JS（アーカイブの custom.jsonl。「遷移の前」の物は scripts.jsonl）とは行が合いません",
            "Lines do not match the JS that ran (the archive's custom.jsonl; scripts.jsonl for scripts that run before navigation)",
        )));
    });
    // 書きかけを、黙って消さない: 欄が空でなければ、置き換えるかを訊く。
    if let Some(lines) = *replace_ask {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(text::run_replace_ask(lang, lines)).color(palette.warn));
            if ui.small_button(t(lang, "置き換える", "Replace")).clicked() {
                *template = Some(true);
            }
            if ui.small_button(t(lang, "やめる", "Cancel")).clicked() {
                *replace_ask = None;
            }
        });
    }
    // URL の sha256 の頭（クロールの「読む」が付ける）が、開いたバージョンと食い違えば、言う。本文は、出す。
    if reading::sha_mismatch(doc, sha) {
        let registered: String = doc.sha256.chars().take(12).collect();
        let said =
            text::script_sha_mismatch(lang, doc.version, sha.unwrap_or_default(), &registered);
        ui.label(RichText::new(said).color(palette.warn));
    }
    source_lines(ui, palette, &doc.source, line, (picked, jump));
}

/// 本文: 1 行に、行の番号（押せる）と、その行の字。名指した行に、印を付けて、そこまで巻く。
fn source_lines(
    ui: &mut Ui,
    palette: &Palette,
    source: &str,
    named: Option<u32>,
    (picked, jump): (&mut Option<u32>, &mut bool),
) {
    ui.separator();
    ScrollArea::both().id_salt("scripts-source").show(ui, |ui| {
        for (at, line) in reading::lines(source).iter().enumerate() {
            let number = u32::try_from(at + 1).unwrap_or(u32::MAX);
            let on = named == Some(number);
            ui.horizontal(|ui| {
                let label = RichText::new(format!("{number:>4}"))
                    .monospace()
                    .color(if on { palette.accent } else { palette.mute });
                let shown = ui.add(egui::Label::new(label).sense(egui::Sense::click()));
                if shown.clicked() {
                    *picked = Some(number);
                }
                if on && std::mem::take(jump) {
                    shown.scroll_to_me(Some(egui::Align::Center));
                }
                let mut code = RichText::new(*line).monospace();
                if on {
                    code = code.background_color(palette.panel).strong();
                }
                ui.add(egui::Label::new(code).extend());
            });
        }
    });
}
