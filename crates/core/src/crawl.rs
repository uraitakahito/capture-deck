//! クロールと、その中のページの型（画面が描く形）。
//!
//! この型を作るのは、作り物のデータ（[`crate::sample`]）と、capture-ledger の答えを読む所（[`crate::ledger`]）。

/// クロールの今の様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrawlState {
    /// 走っている。
    Running,
    /// 終わり、辿れる所をみな辿って、頼んだ物がみな取れた。
    Completed,
    /// 終わったが、取れなかったページが在る（みな辿った時と、起点の 1 枚だけの時）。
    CompletedWithFailures,
    /// 起点の 1 枚だけを取った（辿らないと頼んだ）。
    SinglePage,
    /// 辿るよう頼んだのに、起点にリンクが 1 本も無かった。
    NoLinks,
    /// 深さの上限で打ち切った（まだ取っていないリンクが残っている）。
    MaxDepth,
    /// ページの数の上限で打ち切った。
    MaxPages,
    /// 終わったが、止まった訳を知らない（capture-ledger が、新しい訳を足した時）。
    Stopped,
    /// 失敗した。
    Failed,
}

/// クロール 1 つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crawl {
    /// クロールの id の全体（server に、このクロールの事を訊く時に使う）。
    pub key: String,
    /// 短い id（一覧に出す）。
    pub id: String,
    /// 起点（scheme を除いた host と path）。
    pub origin: String,
    pub state: CrawlState,
    /// 今の深さと、辿る深さの上限。
    pub depth: u8,
    pub max_depth: u8,
    /// 取れた・取れなかった・待ちのページの数。
    pub captured: u32,
    pub failed: u32,
    pub pending: u32,
    /// 見つけたリンクの数（別々の URL）。
    pub links: u32,
    /// 始めた時刻（出す字のまま）。
    pub started: String,
}

impl Crawl {
    /// 取るページの全部（取れた・取れなかった・待ち）。
    pub fn total(&self) -> u32 {
        self.captured + self.failed + self.pending
    }

    /// 済んだ割合（0〜1）。ページが 1 つも無ければ 0。
    pub fn progress(&self) -> f32 {
        match self.total() {
            0 => 0.0,
            total => (self.captured + self.failed) as f32 / total as f32,
        }
    }
}

/// ページ 1 枚の結末。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageState {
    /// 取れた。
    Captured,
    /// 取れなかった。
    Failed,
    /// まだ取っていない。
    Pending,
    /// 取らないと決めた（robots.txt が止めた、など）。
    Skipped,
}

/// クロールの中のページ 1 枚。並びは、親が子より前（起点が頭）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    /// 出す字（作り物のデータは path、capture-ledger のページは、scheme を除いた URL）。
    pub path: String,
    /// 親（このページへのリンクを見つけたページ）の番号。起点には無い。
    pub parent: Option<usize>,
    /// 起点からの深さ（起点は 0）。
    pub depth: u8,
    pub state: PageState,
    /// 取れなかった・取らなかった訳（分かっている時だけ）。
    pub reason: Option<String>,
}

/// ページの結末ごとの数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub captured: u32,
    pub failed: u32,
    pub pending: u32,
    pub skipped: u32,
}

impl Tally {
    /// `pages` を数える。
    pub fn of(pages: &[Page]) -> Self {
        let mut tally = Self::default();
        for page in pages {
            match page.state {
                PageState::Captured => tally.captured += 1,
                PageState::Failed => tally.failed += 1,
                PageState::Pending => tally.pending += 1,
                PageState::Skipped => tally.skipped += 1,
            }
        }
        tally
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crawl(captured: u32, failed: u32, pending: u32) -> Crawl {
        Crawl {
            key: "0000".to_owned(),
            id: "0000".to_owned(),
            origin: "a.example.org/".to_owned(),
            state: CrawlState::Running,
            depth: 1,
            max_depth: 2,
            captured,
            failed,
            pending,
            links: 0,
            started: String::new(),
        }
    }

    #[test]
    fn 済んだ割合は_取れた数と取れなかった数から() {
        assert_eq!(crawl(0, 0, 0).progress(), 0.0);
        assert_eq!(crawl(5, 0, 5).progress(), 0.5);
        assert_eq!(crawl(6, 2, 0).progress(), 1.0);
        assert_eq!(crawl(1, 1, 2).total(), 4);
    }

    #[test]
    fn 結末ごとに数える() {
        let page = |state| Page {
            path: "/".to_owned(),
            parent: None,
            depth: 0,
            state,
            reason: None,
        };
        let pages = [
            page(PageState::Captured),
            page(PageState::Captured),
            page(PageState::Failed),
            page(PageState::Pending),
            page(PageState::Skipped),
        ];
        assert_eq!(
            Tally::of(&pages),
            Tally {
                captured: 2,
                failed: 1,
                pending: 1,
                skipped: 1
            }
        );
    }
}
