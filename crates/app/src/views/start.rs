//! 表の「新しいクロール」の画面: 基本の欄（起点・このページだけか辿るか・辿り方の型・上限）と、始めるボタン。
//!
//! 送る本文は、欄から [`capture_deck_core::command::Form::start`] が作る（capture-workbench の「新しいクロール」と
//! 同じ本文）。二重に始めない決まりは、卓のコマンドの行と同じ（画面の殻が、同じ鍵の部品で送る）。
//!
//! 欄の下に、「定期にする」（今の欄の中身で、予定を作る）を置く。
use capture_deck_core::command::{self, Form, MAX_DEPTH, MAX_PAGES, Preset};
use capture_deck_core::ledger;
use capture_deck_core::reading::{Listed, Target};
use capture_deck_core::run::{self, Declared, Hosts, INLINE_ROW, Kind, Size};
use capture_deck_core::screen::Screen;
use egui::{CollapsingHeader, ComboBox, Grid, RichText, TextEdit, Ui};

use super::{Check, StartPane, TableActs, Tone};
use crate::app::screens::Source;
use crate::app::screens::run::RunForm;
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 画面を描く。欄の字は、ここで書き替える。「始める」を押したら、`acts.start` に書く。`running` は、走らせるもの
/// （capture scripts）の欄の様子と、読む先。
pub fn show(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    pane: StartPane<'_>,
    (running, source): (&mut RunForm, Source),
    acts: &mut TableActs,
) {
    let form: &mut Form = pane.form;
    ui.label(
        RichText::new(t(
            lang,
            "起点の URL（1 行に 1 つ）",
            "Seed URLs (one per line)",
        ))
        .color(palette.mute),
    );
    ui.add(
        TextEdit::multiline(&mut form.seeds)
            .hint_text("https://example.com/")
            .desired_rows(3)
            .desired_width(560.0),
    );
    ui.add_space(6.0);
    ui.radio_value(
        &mut form.follow,
        false,
        t(lang, "このページだけ", "This page only"),
    );
    ui.radio_value(
        &mut form.follow,
        true,
        t(lang, "リンクを辿る", "Follow links"),
    );
    if form.follow {
        ui.indent("start-follow", |ui| {
            ui.label(RichText::new(t(lang, "辿り方", "How to follow")).color(palette.mute));
            rules_table(ui, lang, palette, form, pane.check);
            ui.horizontal(|ui| {
                ui.label(RichText::new(t(lang, "最大の深さ", "Max depth")).color(palette.mute));
                ui.add(
                    TextEdit::singleline(&mut form.max_depth)
                        .hint_text(format!("0〜{MAX_DEPTH}"))
                        .desired_width(70.0),
                );
                ui.label(RichText::new(t(lang, "最大のページ数", "Max pages")).color(palette.mute));
                ui.add(
                    TextEdit::singleline(&mut form.max_pages)
                        .hint_text(format!("1〜{MAX_PAGES}"))
                        .desired_width(90.0),
                );
            });
            ui.label(
                RichText::new(t(
                    lang,
                    "空の欄は、capture-ledger の既定に任せる",
                    "Empty fields use capture-ledger's defaults",
                ))
                .color(palette.mute)
                .small(),
            );
            check_lines(ui, lang, palette, pane.check);
        });
    }
    ui.add_space(6.0);
    user_agent(ui, lang, palette, form);
    ui.add_space(6.0);
    record_random(ui, lang, palette, form);
    ui.add_space(6.0);
    let sized = (pane.size, pane.limit, source);
    run_section(ui, lang, palette, &form.seeds, running, sized, acts);
    ui.add_space(8.0);
    // 答えを待つ間・始める権限が無い時・起点が空の時・辿るのに、確かめが「始められない」と答えた時・送る本文が上限を
    // 越えた時は、押せない（capture-workbench と同じ）。確かめられなかった時・確かめている途中は、止めない（始める時に、
    // capture-ledger が言う）。
    let refused = form.follow && matches!(pane.check, Check::Read(read) if !read.ok);
    let over = pane.size.is_some_and(|size| size.over);
    // 一覧を読めていないのに、このクロール専用の script を書いている時は、始めさせない（訳は、欄を畳んでいても、出す）。
    if pane.unread {
        ui.label(
            RichText::new(text::run_unread(lang))
                .color(palette.bad)
                .small(),
        );
    }
    let can = !pane.busy
        && pane.allowed != Some(false)
        && !form.seed_list().is_empty()
        && !refused
        && !over
        && !pane.unread;
    if ui
        .add_enabled(
            can,
            egui::Button::new(t(lang, "クロールを始める", "Start the crawl")),
        )
        .clicked()
    {
        acts.start = true;
    }
    if pane.allowed == Some(false) {
        ui.label(
            RichText::new(text::start_not_allowed(lang))
                .color(palette.bad)
                .small(),
        );
    }
    // 読めなかった訳・server の答え（卓のコマンドの行と、同じ知らせ）。
    if let Some((tone, said)) = pane.said {
        let color = match tone {
            Tone::Ok => palette.ok,
            Tone::Warn => palette.warn,
            Tone::Bad => palette.bad,
            Tone::Plain => palette.mute,
        };
        ui.label(RichText::new(said).color(color));
    }
}

/// 走らせるもの（capture scripts）の欄: 走る列（番号の順）・選ぶ列・このクロール専用の script（その場で書く
/// TypeScript）・クロールごとの値。畳んである（既定のままなら、開かなくてよい）。
///
/// 選び・順・字は、ここで書き替える（押した行の操作は、描き終えてから行う）。
fn run_section(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    seeds: &str,
    pane: &mut RunForm,
    (size, limit, source): (Option<Size>, Option<usize>, Source),
    acts: &mut TableActs,
) {
    let hosts = run::seed_hosts(seeds);
    let scripts: Vec<Listed> = pane.scripts().to_vec();
    let live = pane.run.live(&scripts, &hosts);
    let default = pane.run.scripts_of(&scripts, &hosts).is_none();
    let header = text::run_header(lang, default, live.len(), pane.run.inline.written());
    let mut fold = CollapsingHeader::new(header).id_salt("start-run");
    if std::mem::take(&mut pane.unfold) {
        fold = fold.open(Some(true));
    }
    // 上限を越えた事と、下敷き・欄に戻すの知らせは、畳んでいても、出す。
    let over = size.filter(|size| size.over);
    fold.show(ui, |ui| {
        run_lists(ui, lang, palette, (&scripts, &hosts), pane, source, acts);
        ui.add_space(4.0);
        inline_field(ui, lang, palette, pane, (size, limit, source));
        ui.add_space(4.0);
        values(ui, lang, palette, (&scripts, &hosts), pane);
    });
    if let Some(size) = over {
        ui.label(
            RichText::new(text::run_size(lang, &size, limit))
                .color(palette.bad)
                .small(),
        );
    }
    if let Some((tone, said)) = &pane.said {
        let color = match tone {
            Tone::Ok => palette.ok,
            Tone::Warn => palette.warn,
            Tone::Bad => palette.bad,
            Tone::Plain => palette.mute,
        };
        ui.label(RichText::new(said).color(color).small());
    }
}

/// 走る列（番号の順）と、選ぶ列。
fn run_lists(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (scripts, hosts): (&[Listed], &Hosts),
    pane: &mut RunForm,
    source: Source,
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    ui.horizontal_wrapped(|ui| {
        ui.label(mute(t(lang, "走る（番号の順）", "Runs (in this order)")));
        if ui
            .small_button(t(lang, "一覧を読み直す", "Reload the list"))
            .clicked()
        {
            pane.reload = true;
        }
        if source == Source::Sample {
            ui.label(mute(t(
                lang,
                "作り物のデータ（作り物の capture scripts を出す）",
                "Sample data (showing sample capture scripts)",
            )));
        }
    });
    if let Some(said) = &pane.catalogue.said {
        ui.label(
            RichText::new(text::run_catalogue_unreadable(lang, said))
                .color(palette.bad)
                .small(),
        );
    } else if pane.catalogue.got.is_none() && pane.catalogue.busy() && source != Source::Unknown {
        ui.label(mute(t(lang, "読んでいる…", "Loading…")));
    }
    // 走る列: 走る物（番号）と、走らない物（人が付けたのに、起点に合わない）。
    let rows = pane.run.rows(scripts, hosts);
    let runs = rows.iter().filter(|(_, runs)| *runs).count();
    let mut shift: Option<(String, isize)> = None;
    let mut n = 0;
    for (id, running) in &rows {
        if !running {
            let sites = scripts
                .iter()
                .find(|script| script.id == *id)
                .map_or(&[][..], |script| script.sites.as_slice());
            ui.label(
                RichText::new(text::run_stranded(lang, id, sites))
                    .color(palette.warn)
                    .small(),
            );
            continue;
        }
        n += 1;
        let name = if id == INLINE_ROW {
            text::run_inline_row(lang)
        } else {
            id.as_str()
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(text::run_row(n, name)).monospace());
            // 矢印のボタンは、どの行の物かを、名で引ける（読み上げも、行の名を言う）。
            for (arrow, delta, can) in [("↑", -1, n > 1), ("↓", 1, n < runs)] {
                let tip = text::run_move(lang, name, delta < 0);
                let button = ui.add_enabled(can, egui::Button::new(arrow).small());
                button.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, can, tip.clone())
                });
                if button.on_hover_text(tip).clicked() {
                    shift = Some((id.clone(), delta));
                }
            }
        });
    }
    if runs == 0 {
        ui.label(mute(t(
            lang,
            "走る capture scripts はありません",
            "No capture scripts will run",
        )));
    }
    if let Some((id, delta)) = shift {
        pane.run.moved = Some(pane.run.moved_by(scripts, hosts, &id, delta));
    }
    // 選ぶ列: 登録済みの capture scripts（capture-ledger の並び）。起点に合わないサイト用の物は、選べない。
    if scripts.is_empty() {
        if pane.catalogue.got.is_some() {
            ui.label(mute(t(
                lang,
                "登録済みの capture scripts がありません（Capture scripts の画面を見てください）",
                "There are no registered capture scripts (see the Capture scripts screen)",
            )));
        }
        return;
    }
    ui.label(mute(t(lang, "選ぶ", "Choose")));
    for script in scripts {
        let on_seed = run::on_seed(script, hosts);
        let mut wanted = on_seed && pane.run.wants(script);
        ui.horizontal_wrapped(|ui| {
            let name = RichText::new(text::run_pick(&script.id, script.version)).monospace();
            let tick = ui.add_enabled(on_seed, egui::Checkbox::new(&mut wanted, name));
            if tick.changed() {
                pane.run.chosen.insert(script.id.clone(), wanted);
            }
            if !script.sites.is_empty() {
                ui.label(mute(&text::run_sites(lang, &script.sites)));
            }
            if !script.enabled {
                ui.label(mute(t(lang, "既定では走らない", "not run by default")));
            }
            if pane.run.added_by_seed(script, hosts) {
                ui.label(
                    RichText::new(t(lang, "起点で足した", "added by the seed"))
                        .color(palette.ok)
                        .small(),
                );
            }
            if !on_seed {
                ui.label(mute(&text::run_off_seed(
                    lang,
                    hosts.is_empty(),
                    &script.sites,
                )));
            }
            if ui
                .link(RichText::new(text::run_read(lang, &script.id)).small())
                .clicked()
            {
                acts.go = Some(Screen::Scripts(Some(Target::Script {
                    id: script.id.clone(),
                    version: Some(script.version),
                    sha: None,
                    line: None,
                })));
            }
        });
    }
}

/// このクロール専用の script（その場で書く TypeScript）の欄: 名前・走る時・型の検査を外す印・アーカイブに残さない・
/// TypeScript・大きさの 1 行・宣言の確かめの 1 行。
fn inline_field(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    pane: &mut RunForm,
    (size, limit, source): (Option<Size>, Option<usize>, Source),
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    ui.label(RichText::new(text::run_inline_row(lang)).strong());
    let inline = &mut pane.run.inline;
    ui.horizontal_wrapped(|ui| {
        let name = ui.label(mute(t(
            lang,
            "Capture script の名前",
            "Capture script name",
        )));
        ui.label(RichText::new(run::INLINE_PREFIX).monospace());
        ui.add(
            TextEdit::singleline(&mut inline.name)
                .desired_width(160.0)
                .font(egui::TextStyle::Monospace),
        )
        .labelled_by(name.id);
        ui.radio_value(
            &mut inline.preload,
            false,
            t(lang, "読み込みの後", "After load"),
        );
        ui.radio_value(
            &mut inline.preload,
            true,
            t(lang, "遷移の前", "Before navigation"),
        );
    });
    ui.horizontal_wrapped(|ui| {
        // 印は、TypeScript の 1 行目に在る（見えている物が、送る物）。
        let mut unchecked = run::has_nocheck(&inline.source);
        if ui
            .checkbox(&mut unchecked, t(lang, "型を検査しない", "Skip type checking"))
            .changed()
        {
            inline.source = run::with_nocheck(&inline.source, unchecked);
        }
        ui.checkbox(
            &mut inline.hidden,
            t(
                lang,
                "中身をアーカイブに残さない",
                "Keep the contents out of the archive",
            ),
        )
        .on_hover_text(t(
            lang,
            "アーカイブに、名前と JavaScript の代わりに、別名（hidden-1 など）と指紋だけを残します。",
            "The archive keeps only an alias (such as hidden-1) and a fingerprint instead of the name and the JavaScript.",
        ));
    });
    let label = ui.label(mute("TypeScript"));
    ui.add(
        TextEdit::multiline(&mut inline.source)
            .code_editor()
            .desired_rows(8)
            .desired_width(560.0),
    )
    .labelled_by(label.id);
    if let Some(size) = size {
        let color = if size.over { palette.bad } else { palette.mute };
        ui.label(
            RichText::new(text::run_size(lang, &size, limit))
                .color(color)
                .small(),
        );
    }
    // 宣言の確かめ: 欄が出ない訳だけを言う（ふつうの型の誤りは、言わない）。
    if let Some(said) = &pane.check_said {
        ui.label(
            RichText::new(text::run_check_failed(lang, said))
                .color(palette.warn)
                .small(),
        );
    } else if !pane.checked.blocking.is_empty() {
        ui.label(
            RichText::new(text::run_blocking(lang, &pane.checked.blocking))
                .color(palette.warn)
                .small(),
        );
    } else if pane.checking() {
        ui.label(mute(t(
            lang,
            "宣言を確かめている…",
            "Checking the declarations…",
        )));
    } else if source == Source::Sample && pane.run.inline.written() {
        ui.label(mute(t(
            lang,
            "作り物のデータでは、宣言を確かめません",
            "Declarations are not checked with sample data",
        )));
    }
    ui.label(mute(text::run_inline_note(lang)));
}

/// クロールごとの値: 選んだ capture scripts と、このクロール専用の script が宣言した変数（値の欄）と、シークレット
/// （名前だけ。値は、ここには書かない）。宣言が無ければ、何も出さない。
fn values(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (scripts, hosts): (&[Listed], &Hosts),
    pane: &mut RunForm,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    let params = &pane.checked.params;
    let variables = pane.run.declared(scripts, hosts, params, Kind::Variable);
    let secrets = pane.run.declared(scripts, hosts, params, Kind::Secret);
    if variables.is_empty() && secrets.is_empty() {
        return;
    }
    ui.label(RichText::new(t(lang, "クロールごとの値", "Per-crawl values")).strong());
    let required = t(lang, "必須", "required");
    if !variables.is_empty() {
        Grid::new("start-values")
            .num_columns(2)
            .spacing([10.0, 4.0])
            .show(ui, |ui| {
                for one in &variables {
                    let name = ui
                        .horizontal(|ui| {
                            let name = ui.label(RichText::new(&one.name).monospace());
                            if one.required {
                                ui.label(RichText::new(required).color(palette.warn).small());
                            }
                            if !one.summary.is_empty() {
                                ui.label(mute(&one.summary));
                            }
                            name
                        })
                        .inner;
                    value_field(ui, lang, one, pane, name.id);
                    ui.end_row();
                }
            });
        ui.label(mute(text::run_values_note(lang)));
    }
    if !secrets.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(mute(t(lang, "使うシークレット:", "Secrets used:")));
            for one in &secrets {
                ui.label(RichText::new(&one.name).monospace());
                if one.required {
                    ui.label(RichText::new(required).color(palette.warn).small());
                }
                if let Some(keeping) = &one.keeping {
                    let (said, about) = text::run_keeping(lang, keeping);
                    let color = if *keeping == run::Keeping::Keep {
                        palette.warn
                    } else {
                        palette.mute
                    };
                    let shown = ui.label(RichText::new(said).color(color).small());
                    if !about.is_empty() {
                        shown.on_hover_text(about);
                    }
                }
            }
        });
        ui.label(mute(text::run_secrets_note(lang)));
    }
}

/// 値の欄 1 つ。宣言が、選べる値を持てば、選ぶ欄（頭に、空の行: 選ばなければ、送らない）。ほかは、字の欄。
fn value_field(ui: &mut Ui, lang: Lang, one: &Declared, pane: &mut RunForm, name: egui::Id) {
    let value = pane.run.values.entry(one.name.clone()).or_default();
    if one.choices.is_empty() {
        let hint = if one.required {
            t(lang, "必須", "required")
        } else {
            ""
        };
        ui.add(
            TextEdit::singleline(value)
                .hint_text(hint)
                .desired_width(260.0)
                .min_size(egui::vec2(260.0, 0.0)),
        )
        .labelled_by(name);
        return;
    }
    // 覚えていた値が、選べる値に無ければ、空の行に（見えている物が、送る物）。
    if !value.is_empty() && !one.choices.contains(value) {
        value.clear();
    }
    let empty = if one.required {
        t(lang, "必須", "required")
    } else {
        t(lang, "渡さない", "not passed")
    };
    let shown = if value.is_empty() {
        empty.to_owned()
    } else {
        value.clone()
    };
    ComboBox::from_id_salt(("start-value", one.name.as_str()))
        .selected_text(shown)
        .show_ui(ui, |ui| {
            if ui.selectable_label(value.is_empty(), empty).clicked() {
                value.clear();
            }
            for choice in &one.choices {
                if ui.selectable_label(value == choice, choice).clicked() {
                    choice.clone_into(value);
                }
            }
        })
        .response
        .labelled_by(name);
}

/// 規則の表の、「当てる物」の欄の幅。
const PATTERN_WIDTH: f32 = 300.0;

/// 辿る規則の表: 型から埋めるボタン・行（動き・当てる物・確かめの答え・上へ・下へ・消す）・行を足すボタン。
/// 規則は、上から当て、最初に当たった規則が勝つ。字の検査は、しない（読めるかは、capture-ledger の確かめが、
/// 行ごとに言う）。
fn rules_table(ui: &mut Ui, lang: Lang, palette: &Palette, form: &mut Form, check: &Check) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    ui.horizontal_wrapped(|ui| {
        ui.label(mute(t(lang, "型から埋める:", "Presets:")));
        for preset in Preset::ALL {
            if ui.small_button(text::preset(lang, preset)).clicked() {
                form.rows = preset.rows();
            }
        }
    });
    let checked = match check {
        Check::Read(read) => Some(read),
        _ => None,
    };
    let marks = ledger::marks(checked, form.rows.len());
    // 押した行の操作は、描き終えてから行う（描いている間に、行を動かさない）。
    let mut moved: Option<(usize, isize)> = None;
    let mut removed: Option<usize> = None;
    if form.rows.is_empty() {
        ui.label(
            RichText::new(t(
                lang,
                "規則がありません。型から埋めるか、行を足してください。",
                "There are no rules. Fill from a preset or add a rule.",
            ))
            .color(palette.warn)
            .small(),
        );
    } else {
        let last = form.rows.len() - 1;
        Grid::new("start-rules")
            .num_columns(5)
            .spacing([10.0, 4.0])
            .show(ui, |ui| {
                for head in [
                    t(lang, "行", "Row"),
                    t(lang, "動き", "Action"),
                    t(lang, "当てる物", "Matches"),
                    t(lang, "確かめの答え", "Ledger's check"),
                    "",
                ] {
                    ui.label(mute(head));
                }
                ui.end_row();
                for (at, (rule, mark)) in form.rows.iter_mut().zip(&marks).enumerate() {
                    let n = at + 1;
                    ui.label(mute(&n.to_string()));
                    let action = ComboBox::from_id_salt(("start-rule-action", at))
                        .selected_text(text::rule_action(lang, &rule.action))
                        .show_ui(ui, |ui| {
                            for action in command::ACTIONS {
                                let name = text::rule_action(lang, action);
                                if ui.selectable_label(rule.action == action, name).clicked() {
                                    action.clone_into(&mut rule.action);
                                }
                            }
                        });
                    action.response.on_hover_text(text::rule_row(
                        lang,
                        n,
                        t(lang, "動き", "action"),
                    ));
                    // 表（Grid）の中の欄は、置ける幅が、前の回の列の幅で決まる。初めの列の幅は狭いので、欄の幅の
                    // 下限を決めておかないと、数字ぶんの幅のまま、広がらない。
                    ui.add(
                        TextEdit::singleline(&mut rule.pattern)
                            .hint_text("same-site・ads.example.com・https://…/search")
                            .desired_width(PATTERN_WIDTH)
                            .min_size(egui::vec2(PATTERN_WIDTH, 0.0))
                            .font(egui::TextStyle::Monospace),
                    );
                    let color = if mark.bad() {
                        palette.bad
                    } else {
                        palette.mute
                    };
                    ui.label(
                        RichText::new(text::rule_mark(lang, mark))
                            .color(color)
                            .small(),
                    );
                    ui.horizontal(|ui| {
                        let up = ui.add_enabled(at > 0, egui::Button::new("↑").small());
                        if up
                            .on_hover_text(text::rule_row(lang, n, t(lang, "上へ移す", "move up")))
                            .clicked()
                        {
                            moved = Some((at, -1));
                        }
                        let down = ui.add_enabled(at < last, egui::Button::new("↓").small());
                        if down
                            .on_hover_text(text::rule_row(
                                lang,
                                n,
                                t(lang, "下へ移す", "move down"),
                            ))
                            .clicked()
                        {
                            moved = Some((at, 1));
                        }
                        if ui
                            .small_button("✕")
                            .on_hover_text(text::rule_row(lang, n, t(lang, "消す", "remove")))
                            .clicked()
                        {
                            removed = Some(at);
                        }
                    });
                    ui.end_row();
                }
            });
    }
    if let Some((at, delta)) = moved {
        command::move_row(&mut form.rows, at, delta);
    }
    if let Some(at) = removed {
        command::remove_row(&mut form.rows, at);
    }
    ui.horizontal(|ui| {
        // 落とす行は、いちばん上に入る（広い「撮って辿る」の下に置くと、覆われて当たらない）。
        if ui
            .small_button(t(
                lang,
                "＋ 落とす行を足す（いちばん上に入る）",
                "+ Add a drop rule (goes at the top)",
            ))
            .clicked()
        {
            command::add_skip_row(&mut form.rows);
        }
        if ui
            .small_button(t(lang, "＋ 行を足す", "+ Add a rule"))
            .clicked()
        {
            command::add_row(&mut form.rows);
        }
    });
}

/// 「乱数を記録する」の印（入れた時だけ、送る）。
fn record_random(ui: &mut Ui, lang: Lang, palette: &Palette, form: &mut Form) {
    ui.label(RichText::new(t(lang, "乱数", "Random values")).color(palette.mute));
    ui.checkbox(
        &mut form.record_random,
        t(lang, "乱数を記録する", "Record random values"),
    );
    ui.label(
        RichText::new(t(
            lang,
            "入れると、ページの JS より先に、乱数を記録するスクリプトが入ります。再生は Web Capture で、撮った時の値を返します。",
            "When checked, a script that records random values goes into the page before the page's JS. Replay in Web Capture returns the values from the capture.",
        ))
        .color(palette.mute)
        .small(),
    );
}

/// 名乗る User-Agent の欄（空なら、送らない）。
fn user_agent(ui: &mut Ui, lang: Lang, palette: &Palette, form: &mut Form) {
    let name = ui.label(RichText::new("User-Agent").color(palette.mute));
    ui.add(
        TextEdit::multiline(&mut form.user_agent)
            .hint_text(t(
                lang,
                "空なら HeadlessChrome のまま",
                "Empty: stays HeadlessChrome",
            ))
            .desired_rows(2)
            .desired_width(560.0),
    )
    .labelled_by(name.id);
    if ui
        .small_button(t(
            lang,
            "Headless を外す型を入れる",
            "Put in the pattern without Headless",
        ))
        .clicked()
    {
        command::USER_AGENT_COMPATIBLE.clone_into(&mut form.user_agent);
    }
    ui.label(
        RichText::new(t(
            lang,
            "{chrome} はブラウザの字（Headless なし）に置き換わります。BrowserHive の語を含むと、robots.txt はその名前の規則で読みます。",
            "{chrome} is replaced with the browser's own string (without Headless). If it contains the word BrowserHive, robots.txt is read by the rules for that name.",
        ))
        .color(palette.mute)
        .small(),
    );
}

/// 起点と規則の確かめの結果。
fn check_lines(ui: &mut Ui, lang: Lang, palette: &Palette, check: &Check) {
    match check {
        Check::None => {}
        Check::Asking => {
            ui.label(
                RichText::new(t(
                    lang,
                    "起点と規則を確かめている…",
                    "Checking the seeds and rules…",
                ))
                .color(palette.mute)
                .small(),
            );
        }
        Check::TooLong(length) => {
            ui.label(
                RichText::new(text::check_too_long(lang, *length))
                    .color(palette.bad)
                    .small(),
            );
        }
        Check::Failed(said) => {
            ui.label(
                RichText::new(text::check_failed(lang, said))
                    .color(palette.mute)
                    .small(),
            );
        }
        Check::Read(read) => {
            for url in &read.unreadable {
                ui.label(
                    RichText::new(text::check_unreadable(lang, url))
                        .color(palette.bad)
                        .small(),
                );
            }
            for url in &read.unfollowed {
                ui.label(
                    RichText::new(text::check_unfollowed(lang, url))
                        .color(palette.bad)
                        .small(),
                );
            }
            let (said, color) = if read.ok {
                (text::check_ok(lang, &read.sites), palette.ok)
            } else {
                (text::check_bad(lang).to_owned(), palette.bad)
            };
            ui.label(RichText::new(said).color(color).small());
        }
    }
}

/// 「定期にする」の欄: 今の欄の中身で、予定を作る（本文の頼みは、「クロールを始める」と同じ物）。押した事は、
/// `writes` に書く。`has_seeds` は、起点が 1 つでも在るか。`allowed` は、この人が、クロールを始めてよいか。
pub fn schedule(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (has_seeds, allowed): (bool, Option<bool>),
    writes: &mut crate::app::screens::schedules::Writes,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    ui.add_space(8.0);
    ui.separator();
    ui.label(RichText::new(t(lang, "定期にする", "Make it a schedule")).strong());
    ui.horizontal(|ui| {
        let name = ui.label(mute(t(lang, "予定の名前", "Schedule name")));
        ui.add(TextEdit::singleline(&mut writes.draft.name).desired_width(200.0))
            .labelled_by(name.id);
        let cron = ui.label(mute("cron"));
        ui.add(
            TextEdit::singleline(&mut writes.draft.cron)
                .desired_width(130.0)
                .font(egui::TextStyle::Monospace),
        )
        .labelled_by(cron.id);
        // 見本の式（欄に書き写すだけ。ほかの式も、書ける）。
        for preset in capture_deck_core::schedules::CRON_PRESETS {
            if ui
                .small_button(text::cron(lang, preset))
                .on_hover_text(preset)
                .clicked()
            {
                preset.clone_into(&mut writes.draft.cron);
            }
        }
    });
    // 答えを待つ間・起点が無い時・始められない人は、押せない。
    let busy = writes.creating.busy();
    let can = has_seeds && !busy && allowed != Some(false);
    let button = egui::Button::new(t(lang, "この中身で、定期にする", "Create the schedule"));
    if ui.add_enabled(can, button).clicked() {
        writes.acts.create = true;
    }
    ui.label(mute(t(
        lang,
        "式は 5 つの欄（分 時 日 月 曜日）で、時刻は Asia/Tokyo。撮り方（capture scripts のバージョン）は、作った時に固定され、新しいバージョンが出ても、変わらない（上げるのは、定期実行の画面の「固定し直す」）",
        "Five cron fields (minute hour day month weekday), in Asia/Tokyo. Capture script versions are pinned when the schedule is created (use Repin on the Schedules screen to move to newer ones)",
    )));
    if busy {
        ui.label(mute(t(lang, "送っている…", "Sending…")));
    } else if let Some((tone, said)) = &writes.creating.said {
        let color = match tone {
            Tone::Ok => palette.ok,
            Tone::Warn => palette.warn,
            Tone::Bad => palette.bad,
            Tone::Plain => palette.mute,
        };
        ui.label(RichText::new(said).color(color));
    }
}
