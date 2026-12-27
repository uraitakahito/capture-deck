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
    /// 見ているクロール（[`Data::watched`]）のページ。
    pub pages: Vec<Page>,
    /// ページの点の場所（`pages` と同じ並び）。
    pub spots: Vec<Spot>,
    /// 正した親の番号（`pages` と同じ並び。[`ring::parents`]）。親子の線は、`pages` の親でなく、これで引く。
    pub parents: Vec<Option<usize>>,
    /// capture-ledger の本物のクロールか（違えば、作り物のデータ）。
    pub live: bool,
    /// `pages` が、どのクロールの物か（クロールの id の全体）。まだ読んでいなければ、無い。
    pub pages_of: Option<String>,
}

impl Data {
    /// クロールの一覧と、見ているクロール（一覧の頭）のページから作る。点の場所と、正した親も決める。
    pub fn new(crawls: Vec<Crawl>, pages: Vec<Page>) -> Self {
        Self {
            pages_of: crawls.first().map(|crawl| crawl.key.clone()),
            crawls,
            spots: ring::layout(&pages),
            parents: ring::parents(&pages),
            pages,
            live: false,
        }
    }

    /// 見ているクロール（卓と空間が、ページを描くクロール）。今は、一覧の頭（いちばん新しい物）。
    pub fn watched(&self) -> Option<&Crawl> {
        self.crawls.first()
    }

    /// クロールの一覧を、capture-ledger の本物に替える。見ているクロールが替わったら、前のクロールのページを捨てる
    /// （替わっていなければ、ページは残す。一覧は、ページより短い間で読み直す）。
    pub fn set_crawls(&mut self, crawls: Vec<Crawl>) {
        self.live = true;
        self.crawls = crawls;
        if self.watched().map(|crawl| crawl.key.as_str()) != self.pages_of.as_deref() {
            self.pages_of = None;
            self.replace_pages(Vec::new());
        }
    }

    /// クロール `crawl`（id の全体）のページを替える。見ているクロールの物でなければ、何もしない。
    pub fn set_pages(&mut self, crawl: &str, pages: Vec<Page>) {
        if self.watched().map(|watched| watched.key.as_str()) != Some(crawl) {
            return;
        }
        self.pages_of = Some(crawl.to_owned());
        // 読み直しても変わっていない事が多い。変わった時だけ、置き直す。
        if self.pages != pages {
            self.replace_pages(pages);
        }
    }

    fn replace_pages(&mut self, pages: Vec<Page>) {
        self.spots = ring::layout(&pages);
        self.parents = ring::parents(&pages);
        self.pages = pages;
    }

    /// 見ているクロールのページを、読めているか。
    fn pages_loaded(&self) -> bool {
        self.pages_of.is_some()
            && self.watched().map(|crawl| crawl.key.as_str()) == self.pages_of.as_deref()
    }

    /// 見えている物の出どころの知らせ（作り物か、capture-ledger の本物か）。
    pub fn note(&self, lang: Lang) -> String {
        if self.live {
            let pages = self.pages_loaded().then_some(self.pages.len());
            text::live_note(lang, self.crawls.len(), pages)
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
        PageState::Skipped => palette.mute,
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
