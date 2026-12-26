//! 3 つの見せ方。どれも、同じデータ（[`Data`]）を描く。
pub mod deck;
pub mod space;
pub mod table;

use capture_deck_core::crawl::{Crawl, CrawlState, Page, PageState};
use capture_deck_core::ring::{self, Spot};
use egui::Color32;

use crate::theme::Palette;

/// 見せ方が描くデータ。
pub struct Data {
    /// クロールの一覧（新しい順）。
    pub crawls: Vec<Crawl>,
    /// 走っているクロール（一覧の頭）のページ。
    pub pages: Vec<Page>,
    /// ページの点の場所（`pages` と同じ並び）。
    pub spots: Vec<Spot>,
}

impl Data {
    /// 作り物のデータ（段 0 の骨）。
    pub fn sample() -> Self {
        let pages = capture_deck_core::sample::pages();
        Self {
            crawls: capture_deck_core::sample::crawls(),
            spots: ring::layout(&pages),
            pages,
        }
    }
}

/// クロールの様子の色。
pub fn state_color(palette: &Palette, state: CrawlState) -> Color32 {
    match state {
        CrawlState::Running | CrawlState::CompletedWithFailures => palette.warn,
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
