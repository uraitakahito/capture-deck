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
    /// 一覧の表に出す、そのほかの欄。
    pub listing: Listing,
}

/// クロールの一覧の表に出す欄（capture-ledger の一覧の答えから読む。作り物のデータでは、空）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    /// 始めた人（読める名。無ければ、名乗りの id）。
    pub who: String,
    /// 組織。
    pub org: String,
    /// WACZ の数。
    pub wacz: u32,
    /// 始めた・終わった時刻（UNIX のミリ秒）。読めなければ無い。走っている間は、終わった時刻は無い。
    pub started_ms: Option<i64>,
    pub finished_ms: Option<i64>,
    /// リンクの数が、段ごとに足した延べか（リンクを 1 本ずつ残す前のクロール。別の段で同じ URL が出ると、2 度数える）。
    pub links_summed: bool,
    /// 合本（クロールの WACZ を束ねた物）の、今のバージョン（書けたバージョンが在る時だけ）。1 つの WACZ に包んで落とす時に、名指す。
    pub pack_rev: Option<u64>,
}

/// クロールの様子の大きな分け（色を決める）。capture-workbench の `stateOf` の `kind` と同じ分け。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateKind {
    /// 走っている。
    Run,
    /// 頼んだ物が、みな取れた。
    Ok,
    /// 気を付ける（取れなかった物が在る・打ち切り・リンクなし・知らない訳）。
    Warn,
    /// 失敗した。
    Bad,
}

impl CrawlState {
    /// 大きな分け。
    pub fn kind(self) -> StateKind {
        match self {
            Self::Running => StateKind::Run,
            Self::Completed | Self::SinglePage => StateKind::Ok,
            Self::CompletedWithFailures
            | Self::NoLinks
            | Self::MaxDepth
            | Self::MaxPages
            | Self::Stopped => StateKind::Warn,
            Self::Failed => StateKind::Bad,
        }
    }
}

impl Crawl {
    /// リンクの数の字。1 枚も取れていなければ、数える物が無いので `−`（0 と書くと「リンクが 0 本だった」と読める）。
    /// capture-workbench の `linksOf` と同じ決め。
    pub fn links_text(&self) -> String {
        match self.captured {
            0 => "−".to_owned(),
            _ => self.links.to_string(),
        }
    }

    /// かかった時間の字。終わった時刻が無ければ（走っている）、今（`now_ms`。UNIX のミリ秒）まで。秒に丸め、90 秒
    /// 未満は `Ns`、それ以上は `Nm Ss`。始めた時刻を読めなければ、無い。capture-workbench の `took` と同じ決め。
    pub fn took(&self, now_ms: i64) -> Option<String> {
        let from = self.listing.started_ms?;
        let to = self.listing.finished_ms.unwrap_or(now_ms);
        // 四捨五入（半分は、上へ）。負になる時（時計のずれ）は 0。
        let seconds = (to - from + 500).div_euclid(1000).max(0);
        Some(if seconds < 90 {
            format!("{seconds}s")
        } else {
            format!("{}m {}s", seconds / 60, seconds % 60)
        })
    }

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
    /// 読み直しの前と後で、同じページを見分ける鍵（capture-ledger のページは、ページの id。作り物のデータは path）。
    pub key: String,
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
            listing: Listing::default(),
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
            key: "/".to_owned(),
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

    #[test]
    fn リンクの数と_かかった時間の字() {
        let mut one = crawl(0, 0, 3);
        one.links = 7;
        assert_eq!(one.links_text(), "−");
        one.captured = 1;
        assert_eq!(one.links_text(), "7");

        let took = |from: i64, to: Option<i64>, now: i64| {
            let mut one = crawl(1, 0, 0);
            one.listing.started_ms = Some(from);
            one.listing.finished_ms = to;
            one.took(now).expect("始めた時刻が在る")
        };
        assert_eq!(took(0, Some(0), 0), "0s");
        assert_eq!(took(0, Some(89_499), 0), "89s");
        // 四捨五入で 90 秒になれば、分の形。
        assert_eq!(took(0, Some(89_500), 0), "1m 30s");
        assert_eq!(took(0, Some(3_725_000), 0), "62m 5s");
        // 終わっていなければ、今まで。
        assert_eq!(took(1_000, None, 13_400), "12s");
        // 時計がずれて、負になる時は 0。
        assert_eq!(took(5_000, Some(1_000), 0), "0s");
        // 始めた時刻を読めなければ、無い。
        assert_eq!(crawl(1, 0, 0).took(0), None);
    }

    #[test]
    fn 様子の大きな分け() {
        use CrawlState::{
            Completed, CompletedWithFailures, Failed, MaxDepth, MaxPages, NoLinks, Running,
            SinglePage, Stopped,
        };
        for (state, kind) in [
            (Running, StateKind::Run),
            (Completed, StateKind::Ok),
            (SinglePage, StateKind::Ok),
            (CompletedWithFailures, StateKind::Warn),
            (NoLinks, StateKind::Warn),
            (MaxDepth, StateKind::Warn),
            (MaxPages, StateKind::Warn),
            (Stopped, StateKind::Warn),
            (Failed, StateKind::Bad),
        ] {
            assert_eq!(state.kind(), kind, "{state:?}");
        }
    }
}
