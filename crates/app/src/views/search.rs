//! 表の「検索」の画面: 語の欄と、当たりの並び。
//!
//! 語の読み書きと、答えの読み方は、[`capture_deck_core::search`] が決める（capture-workbench の「検索」と同じ決め）。
//! 当たりは「アーカイブの 1 時点」。断片は、当たった所の印だけを色にして、ほかは、字のまま出す（撮った中身は、他人が
//! 書いた物）。
use capture_deck_core::archives::local_clock;
use capture_deck_core::screen::{Profile, Screen, is_id};
use capture_deck_core::search::{Hit, highlight_parts};
use egui::{Key, RichText, ScrollArea, TextEdit, Ui};

use super::TableActs;
use crate::app::screens::Source;
use crate::app::screens::search::Search;
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 語の欄の幅。
const WORDS_WIDTH: f32 = 360.0;

/// 撮った時刻の字（端末の暦。読めない時刻は、答えの字から作った物）。
fn captured(hit: &Hit, offset: fn(i64) -> i32) -> String {
    hit.captured_ms
        .map_or_else(|| hit.captured.clone(), |at| local_clock(at, offset(at)))
}

/// 検索の画面を描く。欄の字と、「検索する」を押した事は、`search` に書く。
pub fn show(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    search: &mut Search,
    (source, offset): (Source, fn(i64) -> i32),
    acts: &mut TableActs,
) {
    let mute = |text: &str| RichText::new(text).color(palette.mute).small();
    ui.horizontal(|ui| {
        // 欄は、前の字（ラベル）を、自分の名にする（読み上げの道具が、何の欄かを言える）。
        let label = ui.label(mute(t(lang, "語", "Words")));
        let field = ui.add(
            TextEdit::singleline(&mut search.draft)
                .desired_width(WORDS_WIDTH)
                .hint_text(t(lang, "本文と題から探す", "Search page text and titles")),
        );
        let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        field.labelled_by(label.id);
        if ui.button(t(lang, "検索する", "Search")).clicked() || entered {
            search.submitted = true;
        }
    });
    if source == Source::Sample {
        ui.label(mute(t(
            lang,
            "作り物のデータ（何を訊いても、同じ作り物の当たりを出す）",
            "Sample data (every query returns the same made-up hits)",
        )));
    }
    let reading = &search.reading;
    if search.words.is_empty() {
        ui.label(mute(t(
            lang,
            "語を書いて、「検索する」を押す",
            "Type words and press Search",
        )));
    } else if reading.busy() {
        // 訊く先が、まだ分からない間（server の様子を訊いている・読めなかった）は、訊いていないので、言わない。
        if source != Source::Unknown {
            ui.label(mute(&text::search_asking(lang, &search.words)));
        }
    } else if let Some(said) = &reading.said {
        ui.label(RichText::new(said).color(palette.bad));
    } else if let Some(found) = &reading.got {
        // 当たりが無いかは、行で決める（数の字にだけ、答えの数を使う。capture-workbench と同じ）。
        ui.label(mute(&if found.hits.is_empty() {
            text::search_none(lang, &search.words)
        } else {
            text::search_found(lang, &search.words, found.total)
        }));
    }
    let Some(found) = &reading.got else {
        return;
    };
    ui.separator();
    ScrollArea::vertical()
        .id_salt("table-search")
        .auto_shrink(false)
        .show(ui, |ui| {
            for hit in &found.hits {
                ui.horizontal(|ui| {
                    // 時点の名。文書の行は「文書」。
                    let stage = hit
                        .stage
                        .as_deref()
                        .unwrap_or_else(|| t(lang, "文書", "document"));
                    ui.label(RichText::new(stage).monospace().small().color(palette.mute));
                    if hit.title.is_empty() {
                        ui.label(mute(t(lang, "（題なし）", "(untitled)")));
                    } else {
                        ui.label(RichText::new(&hit.title).strong());
                    }
                    // id が URL に書ける形の時だけ、画面へ移れる。
                    if is_id(&hit.archive) {
                        if ui
                            .link(
                                RichText::new(t(lang, "アーカイブを開く", "open archive")).small(),
                            )
                            .clicked()
                        {
                            acts.go = Some(Screen::Archive(hit.archive.clone()));
                        }
                        if ui
                            .link(RichText::new(t(lang, "検証", "check")).small())
                            .clicked()
                        {
                            acts.go = Some(Screen::Check {
                                archive: hit.archive.clone(),
                                profile: Profile::Spec,
                            });
                        }
                    }
                    // 同じ URL の、ほかの取り込みへ（URL の履歴の画面）。履歴は、取り込んだ URL で引く。写しの行の
                    // `url` は、`urn:` で始まる写しの URI なので、使わない（取り込んだ URL が無ければ、link を出さない）。
                    let taken = match (&hit.source, &hit.stage) {
                        (Some(source), _) => Some(source),
                        (None, None) => Some(&hit.url),
                        (None, Some(_)) => None,
                    };
                    if let Some(url) = taken {
                        super::changes::history_link(ui, lang, url, acts);
                    }
                });
                ui.label(RichText::new(&hit.url).monospace().small());
                for fragment in &hit.highlight {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        for (part, marked) in highlight_parts(fragment) {
                            let part = RichText::new(part).small();
                            ui.label(if marked {
                                part.color(palette.accent).strong()
                            } else {
                                part
                            });
                        }
                    });
                }
                if let Some(reason) = &hit.withheld {
                    ui.label(mute(&text::search_withheld(lang, reason)));
                }
                if hit.truncated {
                    ui.label(mute(t(
                        lang,
                        "本文は、途中までを索引に入れている",
                        "Only the first part of the text is indexed",
                    )));
                }
                let at = captured(hit, offset);
                ui.label(mute(&text::search_source(lang, hit.source.as_deref(), &at)));
                ui.separator();
            }
        });
}
