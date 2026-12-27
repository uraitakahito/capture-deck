//! 出来事: 読み直しの前と後を比べて、変わった事を出来事にする（卓の「出来事の流れ」が出す）。
//!
//! capture-ledger は、起きた事を押し出さない。画面は、間を置いて同じ物を読み直すので、前に読んだ形と比べれば、
//! その間に起きた事が分かる。ここは、比べるだけ（時刻を付ける・溜める・描くのは、画面）。
use std::collections::HashMap;

use crate::crawl::{Crawl, CrawlState, Page, PageState};

/// 1 度の比べで、ページ 1 枚ずつの出来事として出す数の上限。越えた分は、数だけを 1 つの出来事（[`Event::More`]）に
/// まとめる（1 度に何百枚も結末が決まっても、流れを埋め尽くさない）。
pub const PAGE_EVENTS_MAX: usize = 12;

/// 出来事 1 つ。クロールは、短い id で言う。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// 新しいクロールが、一覧に現れた。
    CrawlStarted { crawl: String, origin: String },
    /// 走っていたクロールが、終わった。
    CrawlEnded {
        crawl: String,
        origin: String,
        state: CrawlState,
    },
    /// 走っているクロールの、取れた数・取れなかった数が増えた（増えた分）。
    Progress {
        crawl: String,
        captured: u32,
        failed: u32,
    },
    /// 見ているクロールの、ページ 1 枚の結末が決まった（取れた・取れなかった・取らない）。
    Page {
        state: PageState,
        path: String,
        reason: Option<String>,
    },
    /// 見ているクロールが、新しいページ（待ち）を見つけた（枚数）。
    Found { pages: u32 },
    /// 上限（[`PAGE_EVENTS_MAX`]）を越えて、1 枚ずつは出さなかった、結末の決まったページの数。
    More { pages: u32 },
}

/// クロールの一覧の、前と後を比べる。答えは、**出す順**（上から読む順）: 新しいクロールの出来事が先で、1 つのクロールの
/// 中は、後に起きた事が先（終わった → 現れた・増えた）。
///
/// - 前に無かったクロール: 現れた（もう終わっていれば、終わった、も）。
/// - 走っていたクロール: 取れた数・取れなかった数が増えていれば、増えた分。ほかの様子になっていれば、終わった。
///
/// `watched`（クロールの id の全体）のクロールは、増えた分を出さない（ページ 1 枚ずつの出来事 [`pages`] が、同じ事を
/// 言う）。前に在って後に無いクロール（一覧の外へ押し出された古い物）は、出来事にしない。
pub fn crawls(before: &[Crawl], after: &[Crawl], watched: Option<&str>) -> Vec<Event> {
    let known: HashMap<&str, &Crawl> = before
        .iter()
        .map(|crawl| (crawl.key.as_str(), crawl))
        .collect();
    let mut events = Vec::new();
    // 一覧は、新しい順。
    for crawl in after {
        let ended = || Event::CrawlEnded {
            crawl: crawl.id.clone(),
            origin: crawl.origin.clone(),
            state: crawl.state,
        };
        match known.get(crawl.key.as_str()) {
            None => {
                if crawl.state != CrawlState::Running {
                    events.push(ended());
                }
                events.push(Event::CrawlStarted {
                    crawl: crawl.id.clone(),
                    origin: crawl.origin.clone(),
                });
            }
            Some(old) if old.state == CrawlState::Running => {
                if crawl.state != CrawlState::Running {
                    events.push(ended());
                }
                let captured = crawl.captured.saturating_sub(old.captured);
                let failed = crawl.failed.saturating_sub(old.failed);
                if (captured > 0 || failed > 0) && watched != Some(crawl.key.as_str()) {
                    events.push(Event::Progress {
                        crawl: crawl.id.clone(),
                        captured,
                        failed,
                    });
                }
            }
            Some(_) => {}
        }
    }
    events
}

/// クロール 1 つのページの、前と後を比べる。答えは、**出す順**（上から読む順。気を付けて見る物が先）。
///
/// ページは、鍵（[`Page::key`]。capture-ledger のページの id）で突き合わせる。出す字（scheme を除いた URL）が同じ
/// ページ（`http://…` と `https://…`）が 1 つのクロールに在っても、別のページとして比べる。
///
/// - 新しい待ちのページ: 枚数を、1 つの出来事に（[`Event::Found`]）。
/// - 結末が決まった（前に無かった物も）・結末が替わったページ: 1 枚ずつ。取れなかった・取らない・取れた、の順に並べ、
///   [`PAGE_EVENTS_MAX`] を越えた分は、数だけ（[`Event::More`]）。
pub fn pages(before: &[Page], after: &[Page]) -> Vec<Event> {
    let known: HashMap<&str, PageState> = before
        .iter()
        .map(|page| (page.key.as_str(), page.state))
        .collect();
    let mut found = 0u32;
    let mut settled: Vec<&Page> = Vec::new();
    for page in after {
        match (known.get(page.key.as_str()), page.state) {
            (None, PageState::Pending) => found += 1,
            (Some(old), state) if *old == state => {}
            (_, PageState::Pending) => {}
            _ => settled.push(page),
        }
    }
    // 気を付けて見る物を先に。
    settled.sort_by_key(|page| match page.state {
        PageState::Failed => 0,
        PageState::Skipped => 1,
        PageState::Captured | PageState::Pending => 2,
    });
    let mut events = Vec::new();
    if found > 0 {
        events.push(Event::Found { pages: found });
    }
    events.extend(
        settled
            .iter()
            .take(PAGE_EVENTS_MAX)
            .map(|page| Event::Page {
                state: page.state,
                path: page.path.clone(),
                reason: page.reason.clone(),
            }),
    );
    let more = settled.len().saturating_sub(PAGE_EVENTS_MAX);
    if more > 0 {
        events.push(Event::More {
            pages: u32::try_from(more).unwrap_or(u32::MAX),
        });
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crawl(key: &str, state: CrawlState, captured: u32, failed: u32) -> Crawl {
        Crawl {
            key: format!("{key}-full"),
            id: key.to_owned(),
            origin: format!("{key}.example.com/"),
            state,
            depth: 0,
            max_depth: 2,
            captured,
            failed,
            pending: 0,
            links: 0,
            started: String::new(),
            listing: Default::default(),
        }
    }

    fn page(path: &str, state: PageState) -> Page {
        Page {
            path: path.to_owned(),
            key: path.to_owned(),
            parent: None,
            depth: 1,
            state,
            reason: None,
        }
    }

    #[test]
    fn 変わっていなければ_出来事は無い() {
        let list = [
            crawl("b", CrawlState::Running, 3, 1),
            crawl("a", CrawlState::Completed, 9, 0),
        ];
        assert_eq!(crawls(&list, &list, None), []);
        let tree = [
            page("/", PageState::Captured),
            page("/a", PageState::Pending),
        ];
        assert_eq!(pages(&tree, &tree), []);
        assert_eq!(crawls(&[], &[], None), []);
        assert_eq!(pages(&[], &[]), []);
    }

    #[test]
    fn クロールが現れた_進んだ_終わった() {
        let before = [
            crawl("b", CrawlState::Running, 3, 1),
            crawl("a", CrawlState::Running, 9, 0),
            crawl("old", CrawlState::Completed, 5, 0),
        ];
        let after = [
            // 新しく現れて、もう終わっている。
            crawl("d", CrawlState::SinglePage, 1, 0),
            // 新しく現れて、走っている。
            crawl("c", CrawlState::Running, 0, 0),
            // 進んだ。
            crawl("b", CrawlState::Running, 7, 2),
            // 進んで、終わった。
            crawl("a", CrawlState::CompletedWithFailures, 12, 1),
            // 終わった物の数が変わっても、出来事にしない。
            crawl("old", CrawlState::Completed, 6, 0),
        ];
        let started = |key: &str| Event::CrawlStarted {
            crawl: key.to_owned(),
            origin: format!("{key}.example.com/"),
        };
        let ended = |key: &str, state| Event::CrawlEnded {
            crawl: key.to_owned(),
            origin: format!("{key}.example.com/"),
            state,
        };
        let progress = |key: &str, captured, failed| Event::Progress {
            crawl: key.to_owned(),
            captured,
            failed,
        };
        // 出す順: 新しいクロールの出来事が先。1 つのクロールの中は、後に起きた事が先。
        assert_eq!(
            crawls(&before, &after, None),
            [
                ended("d", CrawlState::SinglePage),
                started("d"),
                started("c"),
                progress("b", 4, 1),
                ended("a", CrawlState::CompletedWithFailures),
                progress("a", 3, 1),
            ]
        );
        // 見ているクロールは、増えた分を出さない（終わった事は出す）。
        assert_eq!(
            crawls(&before, &after, Some("a-full")),
            [
                ended("d", CrawlState::SinglePage),
                started("d"),
                started("c"),
                progress("b", 4, 1),
                ended("a", CrawlState::CompletedWithFailures),
            ]
        );
        // 一覧の外へ押し出された物は、出来事にしない。
        assert_eq!(crawls(&before, &before[..1], None), []);
    }

    #[test]
    fn ページを見つけた_結末が決まった() {
        let before = [
            page("/", PageState::Captured),
            page("/a", PageState::Pending),
            page("/b", PageState::Pending),
            page("/c", PageState::Pending),
            page("/d", PageState::Failed),
        ];
        let mut skipped = page("/c", PageState::Skipped);
        skipped.reason = Some("robots".to_owned());
        let after = [
            page("/", PageState::Captured),
            page("/a", PageState::Captured),
            page("/b", PageState::Failed),
            skipped,
            // 取り直して、取れた。
            page("/d", PageState::Captured),
            // 新しい待ち 2 枚と、前に無かった、もう取れている 1 枚。
            page("/e", PageState::Pending),
            page("/f", PageState::Pending),
            page("/g", PageState::Captured),
        ];
        let settled = |state, path: &str, reason: Option<&str>| Event::Page {
            state,
            path: path.to_owned(),
            reason: reason.map(str::to_owned),
        };
        assert_eq!(
            pages(&before, &after),
            [
                Event::Found { pages: 2 },
                settled(PageState::Failed, "/b", None),
                settled(PageState::Skipped, "/c", Some("robots")),
                settled(PageState::Captured, "/a", None),
                settled(PageState::Captured, "/d", None),
                settled(PageState::Captured, "/g", None),
            ]
        );
    }

    #[test]
    fn 出す字が同じページも_鍵が違えば_別のページとして比べる() {
        // scheme だけが違う 2 枚（出す字は同じ）。鍵は、ページの id。
        let twin = |key: &str, state| Page {
            key: key.to_owned(),
            ..page("example.com/", state)
        };
        let before = [
            twin("1", PageState::Captured),
            twin("2", PageState::Pending),
        ];
        // 2 枚目だけ、結末が決まった。
        let after = [twin("1", PageState::Captured), twin("2", PageState::Failed)];
        assert_eq!(
            pages(&before, &after),
            [Event::Page {
                state: PageState::Failed,
                path: "example.com/".to_owned(),
                reason: None
            }]
        );
        // 鍵が同じなら、出す字が替わっても、同じページ。
        let moved = [
            twin("1", PageState::Captured),
            Page {
                path: "example.com/moved".to_owned(),
                ..twin("2", PageState::Pending)
            },
        ];
        assert_eq!(pages(&before, &moved), []);
    }

    #[test]
    fn 結末の決まったページが多い時は_上限までを出し_残りは数だけ() {
        let before: Vec<Page> = (0..40)
            .map(|at| page(&format!("/{at}"), PageState::Pending))
            .collect();
        let after: Vec<Page> = (0..40)
            .map(|at| {
                let state = if at == 39 {
                    PageState::Failed
                } else {
                    PageState::Captured
                };
                page(&format!("/{at}"), state)
            })
            .collect();
        let events = pages(&before, &after);
        assert_eq!(events.len(), PAGE_EVENTS_MAX + 1);
        // 取れなかったページは、後ろに在っても、先に出る。
        assert_eq!(
            events[0],
            Event::Page {
                state: PageState::Failed,
                path: "/39".to_owned(),
                reason: None
            }
        );
        assert_eq!(
            events[PAGE_EVENTS_MAX],
            Event::More {
                pages: (40 - PAGE_EVENTS_MAX) as u32
            }
        );
    }
}
