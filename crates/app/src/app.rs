//! 画面の殻: 上の帯（名と、見せ方の切り替え）と、その下の中身。
//!
//! ブラウザに触れる事（URL を書き替える、など）は、ここではしない。頼み（[`Effect`]）にして積み、外の層
//! （wasm の時は `web.rs`、試験では試験の code）が受け取って行う。
use std::collections::BTreeMap;

use capture_deck_core::screen::Screen;
use capture_deck_core::view::View;
use egui::{CentralPanel, Panel, RichText, Ui};

use crate::text::{self, Lang};
use crate::theme;
use crate::views::{self, Data};

/// 許しの文の一覧の URL（server が配る）。
const LICENSES: &str = "/static/licenses.txt";

/// 画面が、外の層に頼む事。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// ブラウザの URL を、この path と `?…` に書き替える（履歴は増やさない）。
    Url(String),
    /// この URL を、新しいタブで開く。
    Open(String),
}

/// 画面。
pub struct App {
    lang: Lang,
    /// 開いた path（`?` より前）。
    path: String,
    /// path から引いた画面。知らない path なら無い。
    screen: Option<Screen>,
    view: View,
    /// 見た目を当てた見せ方（替わったら、当て直す）。
    styled: Option<View>,
    effects: Vec<Effect>,
    /// 描くデータ（段 0 は作り物）。
    data: Data,
    /// 表で選んだクロールの番号。
    selected: usize,
    /// 卓のコマンドの行に打った字。
    command: String,
}

impl App {
    /// `path` と `search`（URL の `?…`）を開いた画面。見せ方は `?view=` から。無ければ既定。
    pub fn new(lang: Lang, path: &str, search: &str) -> Self {
        Self {
            lang,
            path: path.to_owned(),
            screen: Screen::parse(path),
            view: View::from_search(search).unwrap_or_default(),
            styled: None,
            effects: Vec::new(),
            data: Data::sample(),
            selected: 0,
            command: String::new(),
        }
    }

    /// 今の見せ方。
    pub fn view(&self) -> View {
        self.view
    }

    /// 積んだ頼みを、取り出す。
    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    /// 画面の様子（`<body>` の `data-` に書く。ブラウザの試験が読む）。
    pub fn status(&self) -> BTreeMap<&'static str, String> {
        let screen = match self.screen {
            Some(Screen::Crawls) => "crawls",
            None => "lost",
        };
        BTreeMap::from([
            ("screen", screen.to_owned()),
            ("view", self.view.name().to_owned()),
        ])
    }

    /// 描く。
    pub fn ui(&mut self, ui: &mut Ui) {
        if self.styled != Some(self.view) {
            theme::apply(ui.ctx(), self.view);
            self.styled = Some(self.view);
            // この回の `ui` は、替える前の見た目を持って作られている。今の回から新しい見た目で描き、
            // 次の回も描かせる（描き直しを頼まないと、入力が来るまで前の色の絵が残る）。
            ui.set_style(ui.ctx().global_style());
            ui.ctx().request_repaint();
        }
        let palette = theme::of(self.view);
        let mut chosen = self.view;
        Panel::top("bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(text::BRAND).color(palette.accent).strong());
                ui.separator();
                for view in View::ALL {
                    let name = text::view_name(self.lang, view);
                    let about = text::view_about(self.lang, view);
                    let button = ui.selectable_label(view == self.view, name);
                    if button.on_hover_text(about).clicked() {
                        chosen = view;
                    }
                }
                // 右の端に、画面に入っている第三者のソフトウェアの許しの文の一覧への link。
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = RichText::new(text::licenses(self.lang))
                        .color(palette.mute)
                        .small();
                    if ui.link(label).clicked() {
                        self.effects.push(Effect::Open(LICENSES.to_owned()));
                    }
                });
            });
        });
        CentralPanel::default().show(ui, |ui| match self.screen {
            Some(Screen::Crawls) => match self.view {
                View::Table => {
                    views::table::show(ui, self.lang, palette, &self.data, &mut self.selected);
                }
                View::Deck => {
                    views::deck::show(ui, self.lang, palette, &self.data, &mut self.command);
                }
                View::Space => views::space::show(ui, self.lang, palette, &self.data),
            },
            None => {
                ui.label(text::lost(self.lang));
            }
        });
        if chosen != self.view {
            self.view = chosen;
            self.effects
                .push(Effect::Url(format!("{}{}", self.path, chosen.search())));
            // 色の組が替わるので、すぐ描き直す。
            ui.ctx().request_repaint();
        }
    }
}
