//! 表の「リンクの構成」の画面: クロール 1 本で、見つけた URL がどうなったかの内訳・ページの木（字の並び）・規則で
//! 落としたホスト・選んだページの、入るリンクと出るリンク。
//!
//! 数と結末は、capture-ledger の答えのまま（[`capture_deck_core::links`]）。ここは、並べて、色を付けるだけ。木は、図に
//! しない（図は、卓と空間が持つ）。押した事（ページを選ぶ・畳む）は、画面の様子（`screen.acts`）に書く。
use capture_deck_core::crawl::Crawl;
use capture_deck_core::links::{self, Kind, PageLinks, Row, Structure};
use capture_deck_core::screen::Screen;
use egui::{CollapsingHeader, Color32, Grid, Panel, RichText, ScrollArea, Sense, Ui, vec2};

use super::TableActs;
use crate::app::screens::Source;
use crate::app::screens::links::{Acts, Links};
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 木の行の字を切る長さと、選んだページの欄の字を切る長さ。
const ROW_CHARS: usize = 80;
const PANEL_CHARS: usize = 60;
/// 木の、深さ 1 つぶんの字下げ。
const INDENT: f32 = 18.0;

/// 色の種類を、色にする。
fn color(palette: &Palette, kind: Kind) -> Color32 {
    match kind {
        Kind::Ok => palette.ok,
        Kind::Bad => palette.bad,
        Kind::Accent => palette.accent,
        Kind::Content => palette.fg,
        Kind::Run => palette.warn,
        Kind::Depth => palette.warn.gamma_multiply(0.6),
        Kind::Muted => palette.mute,
    }
}

/// リンクの構成の画面を描く。`crawl` は、クロールの一覧に在れば、そのクロール。
pub fn show(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    crawl: Option<&Crawl>,
    screen: &mut Links,
    source: Source,
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute);
    ui.horizontal_wrapped(|ui| {
        // 表のクロールの画面へ戻る（そのクロールを選んだ形）。
        if ui.link(t(lang, "← クロールの画面", "← Crawl")).clicked() {
            acts.go = Some(Screen::Crawl(screen.crawl.clone()));
        }
        ui.label(RichText::new(t(lang, "リンクの構成", "Link structure")).strong());
        if let Some(crawl) = crawl {
            ui.label(RichText::new(crawl.origin.as_str()).monospace());
            ui.label(mute(text::crawl_state(lang, crawl.state)));
        }
    });
    if source == Source::Sample {
        ui.label(
            mute(t(
                lang,
                "作り物のデータ（作り物の構成を出す）",
                "Sample data (a made-up structure)",
            ))
            .small(),
        );
    }
    if let Some(said) = &screen.list.said {
        ui.label(RichText::new(text::links_unreadable(lang, said)).color(palette.bad));
    }
    let Links {
        list,
        page,
        spot,
        collapsed,
        acts: did,
        ..
    } = screen;
    let Some(structure) = &list.got else {
        if list.busy() && source != Source::Unknown {
            ui.label(mute(t(lang, "読んでいる…", "Loading…")));
        }
        return;
    };
    if !structure.recorded {
        ui.label(RichText::new(text::links_not_recorded(lang)).color(palette.warn));
    }
    split_band(ui, lang, palette, structure);
    ui.horizontal(|ui| {
        if ui
            .small_button(t(
                lang,
                "深さ 1 より下を畳む",
                "Fold everything below depth 1",
            ))
            .clicked()
        {
            did.fold = Some(true);
        }
        if ui.small_button(t(lang, "全部開く", "Unfold all")).clicked() {
            did.fold = Some(false);
        }
    });
    let origin = links::origin_of(structure);
    let origin = origin.as_deref();
    // 右: 選んだページ。
    if let Some(id) = spot.as_deref() {
        Panel::right("links-page")
            .default_size(440.0)
            .min_size(260.0)
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt("links-page-scroll")
                    .show(ui, |ui| {
                        let chosen = structure.pages.iter().find(|each| each.id == id);
                        match chosen {
                            Some(chosen) => {
                                let shown = (structure, chosen, origin);
                                page_panel(ui, lang, palette, shown, page, (did, acts));
                            }
                            None => {
                                let said = text::link_page_missing(lang, id);
                                ui.label(RichText::new(said).color(palette.warn));
                            }
                        }
                    });
            });
    }
    ScrollArea::both().id_salt("links-tree").show(ui, |ui| {
        for row in links::layout(structure, collapsed) {
            tree_row(
                ui,
                lang,
                palette,
                (structure, origin),
                &row,
                spot.as_deref(),
                did,
            );
        }
        if !structure.hosts.is_empty() {
            ui.add_space(8.0);
            let title = text::link_hosts_title(lang, structure.hosts.len());
            CollapsingHeader::new(title)
                .id_salt("links-hosts")
                .show(ui, |ui| {
                    Grid::new("links-hosts-grid")
                        .num_columns(2)
                        .spacing([18.0, 4.0])
                        .show(ui, |ui| {
                            for host in &structure.hosts {
                                ui.label(RichText::new(host.hostname.as_str()).monospace());
                                ui.label(host.urls.to_string());
                                ui.end_row();
                            }
                        });
                });
        }
    });
}

/// 数の内訳の帯: 題・幅を数に比べて分けた帯・区切りごとの字と数。
fn split_band(ui: &mut Ui, lang: Lang, palette: &Palette, structure: &Structure) {
    let split = links::split(structure.summary.as_ref());
    if split.total == 0 {
        return;
    }
    ui.label(RichText::new(text::link_split_title(lang, split.total)).color(palette.mute));
    let width = ui.available_width().min(900.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 10.0), Sense::hover());
    let mut left = rect.left();
    for part in &split.parts {
        let share = width * (part.n as f32 / split.total as f32);
        let piece = egui::Rect::from_min_size(egui::pos2(left, rect.top()), vec2(share, 10.0));
        ui.painter()
            .rect_filled(piece, 0.0, color(palette, part.kind));
        left += share;
    }
    ui.horizontal_wrapped(|ui| {
        for part in &split.parts {
            let name = text::link_part(lang, part.key, split.hosts);
            ui.label(
                RichText::new(format!("■ {name} {}", part.n))
                    .color(color(palette, part.kind))
                    .small(),
            );
        }
        if split.nofollow > 0 {
            ui.label(
                RichText::new(text::link_nofollow(lang, split.nofollow))
                    .color(palette.mute)
                    .small(),
            );
        }
    });
}

/// 木の行 1 つ。
fn tree_row(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (structure, origin): (&Structure, Option<&str>),
    row: &Row,
    spot: Option<&str>,
    did: &mut Acts,
) {
    ui.horizontal(|ui| match row {
        Row::Page {
            page,
            depth,
            foldable,
            folded,
            hidden,
        } => {
            let page = &structure.pages[*page];
            ui.add_space(INDENT * *depth as f32);
            // 畳む・開くの印（畳める物が無い行は、同じ幅を空ける）。
            if *foldable {
                let (mark, hint) = if *folded {
                    ("▸", t(lang, "開く", "Unfold"))
                } else {
                    ("▾", t(lang, "畳む", "Fold"))
                };
                if ui.small_button(mark).on_hover_text(hint).clicked() {
                    did.toggle = Some(page.id.clone());
                }
            } else {
                ui.add_space(INDENT);
            }
            let name = links::label(&page.url, origin, ROW_CHARS);
            let name = RichText::new(name)
                .monospace()
                .color(color(palette, links::page_kind(&page.state)));
            let chosen = spot == Some(page.id.as_str());
            if ui
                .selectable_label(chosen, name)
                .on_hover_text(page.url.as_str())
                .clicked()
            {
                did.pick = Some(page.id.clone());
            }
            if *folded {
                ui.label(
                    RichText::new(text::link_hidden(lang, *hidden))
                        .color(palette.mute)
                        .small(),
                );
            }
            // 撮れていないページは、結末と訳を言う。
            if page.state != "captured" {
                let said = match &page.reason {
                    Some(reason) => format!("{} — {reason}", page.state),
                    None => page.state.clone(),
                };
                ui.label(RichText::new(said).color(palette.mute).small());
            }
        }
        Row::Bundle {
            depth,
            outcome,
            urls,
            ..
        } => {
            ui.add_space(INDENT * (*depth as f32 + 1.0));
            let kind = links::Outcome::parse(outcome).map_or(Kind::Run, links::Outcome::kind);
            ui.label(
                RichText::new(text::link_bundle(lang, *urls, outcome))
                    .color(color(palette, kind))
                    .small(),
            );
        }
    });
}

/// 選んだページの欄: URL・題・結末と、入るリンク・出るリンク。
fn page_panel(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    (structure, chosen, origin): (&Structure, &links::Page, Option<&str>),
    page: &crate::app::screens::Reading<PageLinks>,
    (did, acts): (&mut Acts, &mut TableActs),
) {
    let mute = |text: String| RichText::new(text).color(palette.mute).small();
    ui.label(RichText::new("PAGE").color(palette.accent).small());
    if let Some(title) = &chosen.title {
        ui.label(RichText::new(title.as_str()).strong());
    }
    if ui
        .link(RichText::new(chosen.url.as_str()).monospace())
        .on_hover_text(t(lang, "新しいタブで開く", "Open in a new tab"))
        .clicked()
    {
        acts.open = Some(chosen.url.clone());
    }
    let state = match &chosen.reason {
        Some(reason) => format!("{} — {reason}", chosen.state),
        None => chosen.state.clone(),
    };
    ui.label(RichText::new(state).color(color(palette, links::page_kind(&chosen.state))));
    ui.separator();
    if !structure.recorded {
        ui.label(mute(
            t(
                lang,
                "リンクの記録が無いので、出入りのリンクは出せません。",
                "There are no link records, so incoming and outgoing links cannot be shown.",
            )
            .to_owned(),
        ));
        return;
    }
    if let Some(said) = &page.said {
        ui.label(RichText::new(text::link_page_unreadable(lang, said)).color(palette.bad));
    }
    let Some(links) = &page.got else {
        if page.busy() {
            ui.label(mute(t(lang, "読んでいる…", "Loading…").to_owned()));
        }
        return;
    };
    // 行き先・出どころのページの字（構成に在れば、行と同じ字。無ければ、id）。
    let named = |id: &str| {
        structure
            .pages
            .iter()
            .find(|each| each.id == id)
            .map_or_else(
                || id.to_owned(),
                |each| links::label(&each.url, origin, PANEL_CHARS),
            )
    };
    let shown = links.ins.len().min(links::INS_SHOWN);
    let more = links.ins.len() - shown;
    let seed = chosen.parent.is_none();
    ui.label(text::link_ins(lang, links.ins.len(), more, seed));
    for (at, link) in links.ins.iter().take(shown).enumerate() {
        ui.push_id(("links-in", at), |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .link(RichText::new(named(&link.from)).monospace())
                    .clicked()
                {
                    did.pick = Some(link.from.clone());
                }
                if !link.text.is_empty() {
                    ui.label(mute(link.text.clone()));
                }
            });
        });
    }
    ui.add_space(6.0);
    if links.outs.is_empty() {
        ui.label(t(lang, "出ていくリンク: なし", "Outgoing links: none"));
    }
    for (outcome, list) in links::groups(&links.outs) {
        let title = format!("{} {}", text::link_outcome(lang, outcome), list.len());
        CollapsingHeader::new(RichText::new(title).color(color(palette, outcome.kind())))
            .id_salt(("links-out", outcome.word()))
            .default_open(outcome.opens())
            .show(ui, |ui| {
                for (at, link) in list.iter().enumerate() {
                    ui.push_id(at, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            let name = links::label(&link.url, origin, PANEL_CHARS);
                            let name = RichText::new(name).monospace();
                            match &link.to {
                                // 行の在るページへのリンクは、そのページを選べる。
                                Some(to) => {
                                    if ui.link(name).on_hover_text(link.url.as_str()).clicked() {
                                        did.pick = Some(to.clone());
                                    }
                                }
                                None => {
                                    ui.label(name).on_hover_text(link.url.as_str());
                                }
                            }
                            if !link.text.is_empty() {
                                ui.label(mute(link.text.clone()));
                            }
                        });
                    });
                }
            });
    }
    let unknown = links::unknown(&links.outs);
    if unknown > 0 {
        ui.label(mute(text::link_unknown(lang, unknown)));
    }
}
