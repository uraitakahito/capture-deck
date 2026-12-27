//! 3 つの見せ方。どれも、同じデータ（[`Data`]）を描く。
pub mod deck;
pub mod space;
pub mod table;

use capture_deck_core::crawl::{Crawl, CrawlState, Page, PageState};
use capture_deck_core::ring::{self, Spot};
use egui::Color32;

use crate::text::{self, Lang};
use crate::theme::Palette;

/// 見せ方が描くデータ。
pub struct Data {
    /// クロールの一覧（新しい順）。
    pub crawls: Vec<Crawl>,
    /// 走っているクロール（一覧の頭）のページ。
    pub pages: Vec<Page>,
    /// ページの点の場所（`pages` と同じ並び）。
    pub spots: Vec<Spot>,
    /// 正した親の番号（`pages` と同じ並び。[`ring::parents`]）。親子の線は、`pages` の親でなく、これで引く。
    pub parents: Vec<Option<usize>>,
    /// capture-ledger の本物のクロールか（違えば、作り物のデータ）。
    pub live: bool,
}

impl Data {
    /// クロールの一覧と、走っているクロールのページから作る。点の場所と、正した親も決める。
    pub fn new(crawls: Vec<Crawl>, pages: Vec<Page>) -> Self {
        Self {
            crawls,
            spots: ring::layout(&pages),
            parents: ring::parents(&pages),
            pages,
            live: false,
        }
    }

    /// capture-ledger のクロールの一覧から作る。ページ（リンクの構成）は、まだ読まないので、空。
    pub fn live(crawls: Vec<Crawl>) -> Self {
        Self {
            live: true,
            ..Self::new(crawls, Vec::new())
        }
    }

    /// 見えている物の出どころの知らせ（作り物か、capture-ledger の本物か）。
    pub fn note(&self, lang: Lang) -> String {
        if self.live {
            text::live_note(lang, self.crawls.len())
        } else {
            text::sample_note(lang).to_owned()
        }
    }

    /// 作り物のデータ（段 0 の骨）。
    pub fn sample() -> Self {
        Self::new(
            capture_deck_core::sample::crawls(),
            capture_deck_core::sample::pages(),
        )
    }
}

/// クロールの様子の色。
pub fn state_color(palette: &Palette, state: CrawlState) -> Color32 {
    match state {
        // 緑は、頼んだ物がみな取れた時だけ。打ち切り・リンクなし・取れない物ありは、気を付ける色。
        CrawlState::Running
        | CrawlState::CompletedWithFailures
        | CrawlState::NoLinks
        | CrawlState::MaxDepth
        | CrawlState::MaxPages
        | CrawlState::Stopped => palette.warn,
        CrawlState::Completed | CrawlState::SinglePage => palette.ok,
        CrawlState::Failed => palette.bad,
    }
}

/// ページの結末の色（待ちは、枠の線の色）。
pub fn page_color(palette: &Palette, state: PageState) -> Color32 {
    match state {
        PageState::Captured => palette.ok,
        PageState::Failed => palette.bad,
        PageState::Pending => palette.line,
    }
}

#[cfg(test)]
mod tests {
    use capture_deck_core::crawl::{Page, PageState};

    use super::*;
    use crate::theme;

    /// 親の番号が決まりに合わない（範囲の外・自分自身・自分より後ろ・無い）ページの並び。
    fn broken() -> Vec<Page> {
        let page = |parent, depth, state| Page {
            path: "/".to_owned(),
            parent,
            depth,
            state,
            reason: None,
        };
        vec![
            page(None, 0, PageState::Captured),
            page(Some(99), 1, PageState::Captured),
            page(Some(2), 1, PageState::Failed),
            page(Some(5), 2, PageState::Pending),
            page(None, 2, PageState::Pending),
            page(Some(1), 3, PageState::Captured),
        ]
    }

    #[test]
    fn 決まりに合わない親の番号でも_卓と空間を描ける() {
        let data = Data::new(capture_deck_core::sample::crawls(), broken());
        assert_eq!(
            data.parents,
            [None, Some(0), Some(0), Some(0), Some(0), Some(1)]
        );
        let palette = theme::of(capture_deck_core::view::View::Deck);
        let mut command = String::new();
        egui::__run_test_ui(|ui| {
            deck::show(ui, Lang::Ja, palette, &data, &mut command);
        });
        egui::__run_test_ui(|ui| {
            space::show(ui, Lang::Ja, palette, &data);
        });
    }

    #[test]
    fn ページが無くても_描ける() {
        let data = Data::new(capture_deck_core::sample::crawls(), Vec::new());
        let palette = theme::of(capture_deck_core::view::View::Space);
        let mut command = String::new();
        let mut selected = 0;
        egui::__run_test_ui(|ui| {
            deck::show(ui, Lang::Ja, palette, &data, &mut command);
        });
        egui::__run_test_ui(|ui| {
            space::show(ui, Lang::Ja, palette, &data);
        });
        egui::__run_test_ui(|ui| {
            table::show(ui, Lang::Ja, palette, &data, &mut selected);
        });
    }
}
