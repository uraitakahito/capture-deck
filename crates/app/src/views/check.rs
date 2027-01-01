//! 表の「検証」の画面: アーカイブ 1 つを、検証器（wacz-validator）に検証させた結果。
//!
//! 結論・数え方・rule の並べ方は、[`capture_deck_core::check`] が決める（capture-workbench の検証の画面と同じ決め）。
//! rule の説明・指摘の文・出典は、検証器が返した字を、そのまま出す。
use capture_deck_core::check::{self, Band, NotRun, Report, Rule, Severity, Verdict};
use capture_deck_core::screen::{Profile, Screen};
use egui::{CollapsingHeader, Color32, RichText, ScrollArea, Ui};

use super::{CheckPane, TableActs};
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 画面を描く。`archive` は、アーカイブの id。`profile` は、今の profile。
pub fn show(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (archive, profile): (&str, Profile),
    pane: CheckPane<'_>,
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    if ui
        .link(t(lang, "← アーカイブへ", "← Back to the archive"))
        .clicked()
    {
        acts.go = Some(Screen::Archive(archive.to_owned()));
    }
    ui.heading(format!(
        "CHECK / {}",
        archive.chars().take(8).collect::<String>()
    ));
    if ui
        .link(t(lang, "WACZ の中身を見る", "Browse the WACZ"))
        .clicked()
    {
        acts.go = Some(Screen::Wacz {
            archive: archive.to_owned(),
            path: None,
            line: None,
        });
    }
    ui.horizontal(|ui| {
        ui.label(mute(t(lang, "検証の profile", "Profile")));
        // 今の profile は、押せない。
        for other in [Profile::Spec, Profile::Browserhive] {
            if ui
                .add_enabled(other != profile, egui::Button::new(other.name()))
                .clicked()
            {
                acts.go = Some(Screen::Check {
                    archive: archive.to_owned(),
                    profile: other,
                });
            }
        }
        if ui
            .add_enabled(
                !pane.asking,
                egui::Button::new(t(lang, "検証し直す", "Validate again")),
            )
            .clicked()
        {
            acts.recheck = true;
        }
    });
    if pane.asking {
        ui.label(mute(t(lang, "検証している…", "Validating…")));
    }
    if let Some(said) = pane.said {
        ui.label(RichText::new(said).color(palette.bad));
    }
    let Some(report) = pane.report else {
        return;
    };
    ui.separator();
    ScrollArea::vertical()
        .id_salt("table-check")
        .auto_shrink(false)
        .show(ui, |ui| body(ui, lang, palette, (archive, report), acts));
}

/// 結論の字と、その色（WACZ の中身の画面も、同じ言い方で出す）。
pub(super) fn verdict_text(lang: Lang, palette: &Palette, report: &Report) -> (String, Color32) {
    match check::verdict(report) {
        Verdict::Stale => (text::verdict_stale(lang).to_owned(), palette.bad),
        Verdict::Failed(count) => (text::verdict_failed(lang, count), palette.bad),
        Verdict::Warned(count) => (text::verdict_warned(lang, count), palette.warn),
        Verdict::Ok => (t(lang, "問題なし", "No problems").to_owned(), palette.ok),
    }
}

/// 何で検証したか（検証器のバージョン・profile・かかった時間）。
pub(super) fn about_text(report: &Report) -> String {
    let mut about = format!(
        "wacz-validator {} · profile {}",
        report.version, report.profile
    );
    if let Some(ms) = report.duration_ms {
        about.push_str(&format!(" · {ms} ms"));
    }
    about
}

/// 報告の中身。
fn body(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (archive, report): (&str, &Report),
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    // 結論。
    let (said, color) = verdict_text(lang, palette, report);
    ui.label(RichText::new(said).color(color).strong());
    let mut about = about_text(report);
    if let Some(records) = report.records {
        about.push_str(&format!(" · {} {records}", t(lang, "レコード", "records")));
    }
    if let Some(hosts) = report.hosts {
        about.push_str(&format!(" · host {hosts}"));
    }
    ui.label(mute(&about));
    let Some(rules) = &report.rules else {
        // rule ごとの結果を持たない報告（検証器が古い）。
        ui.label(mute(&text::verdict_stale_how(lang, &report.version)));
        return;
    };
    // 帯: 結果ごとの rule の数。
    ui.horizontal_wrapped(|ui| {
        for (part, count) in check::band(rules) {
            let (said, color) = match part {
                Band::Failed => (
                    format!("✕ {} {count}", t(lang, "落ちた", "failed")),
                    palette.bad,
                ),
                Band::Warned => (
                    format!("! {} {count}", t(lang, "警告", "warned")),
                    palette.warn,
                ),
                Band::Other => (
                    format!("? {} {count}", t(lang, "知らない結果", "unknown outcome")),
                    palette.warn,
                ),
                Band::Noted => (
                    format!("i {} {count}", t(lang, "info だけ", "info only")),
                    palette.mute,
                ),
                Band::Passed => (
                    format!("✓ {} {count}", t(lang, "通った", "passed")),
                    palette.ok,
                ),
                Band::NotRun => (
                    format!("– {} {count}", t(lang, "見なかった", "not run")),
                    palette.mute,
                ),
                Band::Total => (text::rules_total(lang, count), palette.mute),
            };
            ui.label(RichText::new(said).color(color).small());
        }
    });
    ui.add_space(4.0);
    let (ran, not_run) = check::groups(rules);
    for group in &ran {
        ui.label(RichText::new(format!("{}/", group.area)).color(palette.mute));
        for rule in &group.rules {
            rule_row(ui, lang, palette, (archive, report), rule, acts);
        }
    }
    // 走らせなかった rule は、閉じた束にまとめる。
    let skipped: usize = not_run.iter().map(|group| group.rules.len()).sum();
    if skipped > 0 {
        CollapsingHeader::new(text::not_run_title(lang, skipped, &report.profile))
            .id_salt("check-not-run")
            .show(ui, |ui| {
                for rule in not_run.iter().flat_map(|group| &group.rules) {
                    let why = match &rule.not_run {
                        Some(NotRun::NotDeclared) => t(
                            lang,
                            "BrowserHive を名乗らない WACZ なので、見なかった",
                            "Not run: the WACZ does not declare the BrowserHive profile",
                        )
                        .to_owned(),
                        Some(NotRun::MultiWacz) => t(
                            lang,
                            "包んだ束なので、外では見なかった（中の WACZ 1 本ずつで見る）",
                            "Not run on the package itself (run on each WACZ inside)",
                        )
                        .to_owned(),
                        Some(NotRun::Version(range)) => text::not_run_version(lang, range),
                        Some(NotRun::Excluded) | None => {
                            text::not_run_excluded(lang, &report.profile)
                        }
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!("– {}", rule.name))
                                .monospace()
                                .small(),
                        );
                        ui.label(mute(&why));
                    });
                }
            });
    }
    // 中のファイル。
    let flagged = check::flagged_entries(&report.entries);
    CollapsingHeader::new(text::entries_title(lang, report.entries.len(), flagged))
        .id_salt("check-entries")
        .show(ui, |ui| {
            for entry in &report.entries {
                ui.horizontal(|ui| {
                    let (mark, color) = if entry.flagged() {
                        ("!", palette.warn)
                    } else {
                        ("✓", palette.ok)
                    };
                    ui.label(RichText::new(mark).color(color).small());
                    ui.label(RichText::new(entry.path.as_str()).monospace().small());
                    let size = match (entry.present, entry.size) {
                        (false, _) => t(lang, "無い", "missing").to_owned(),
                        (true, Some(size)) => format!("{size} B"),
                        (true, None) => String::new(),
                    };
                    ui.label(mute(&size));
                });
            }
        });
}

/// 結果の色。
fn outcome_color(palette: &Palette, rule: &Rule) -> Color32 {
    use capture_deck_core::check::Outcome;
    match rule.outcome {
        Outcome::Failed => palette.bad,
        Outcome::Warned | Outcome::Other(_) => palette.warn,
        Outcome::Passed => palette.ok,
        Outcome::Noted | Outcome::Skipped | Outcome::Excluded => palette.mute,
    }
}

/// 走らせた rule の 1 行。開くと、説明と、指摘と、出典。
fn rule_row(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (archive, report): (&str, &Report),
    rule: &Rule,
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    let mut head = format!("{} {}", rule.outcome.glyph(), rule.name);
    if !rule.conformance.is_empty() {
        head.push_str(&format!("  [{}]", rule.conformance));
    }
    let counts = rule.counts.text();
    if !counts.is_empty() {
        head.push_str(&format!("  {counts}"));
    }
    CollapsingHeader::new(
        RichText::new(head)
            .color(outcome_color(palette, rule))
            .monospace(),
    )
    .id_salt(("check-rule", rule.name.as_str()))
    .default_open(rule.outcome.opens_first())
    .show(ui, |ui| {
        if !rule.description.is_empty() {
            ui.label(rule.description.as_str());
        }
        for issue in check::issues_of(report, &rule.name) {
            let (name, color) = match issue.severity {
                Severity::Error => ("error", palette.bad),
                Severity::Warning => ("warning", palette.warn),
                Severity::Info => ("info", palette.mute),
                Severity::Other => ("?", palette.warn),
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(name).color(color).small());
                ui.label(issue.message.as_str());
                // 場所は、WACZ の中身の画面への link（中のファイルと、行が分かれば、その行）。
                if let Some(place) = &issue.place {
                    let said = RichText::new(place).monospace().small();
                    match check::place_screen(archive, issue) {
                        Some(screen) => {
                            if ui.link(said).clicked() {
                                acts.go = Some(screen);
                            }
                        }
                        None => {
                            ui.label(said);
                        }
                    }
                }
                // 仕様の節は、新しいタブで開く（http・https の URL だけを、読む所で通してある）。
                if let Some(url) = &issue.spec_url
                    && ui
                        .link(RichText::new(t(lang, "仕様 ↗", "spec ↗")).small())
                        .clicked()
                {
                    acts.open = Some(url.clone());
                }
            });
            if let Some(details) = &issue.details {
                CollapsingHeader::new(mute(t(lang, "詳しい物（JSON）", "Details (JSON)")))
                    .id_salt((
                        "check-details",
                        rule.name.as_str(),
                        issue.message.as_str(),
                        &issue.place,
                    ))
                    .show(ui, |ui| {
                        ui.label(RichText::new(details).monospace().small());
                    });
            }
        }
        if !rule.docs.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(mute(t(lang, "出典", "Sources")));
                for doc in &rule.docs {
                    if ui
                        .link(RichText::new(format!("{} ↗", doc.label)).small())
                        .clicked()
                    {
                        acts.open = Some(doc.url.clone());
                    }
                }
            });
        }
    });
}
