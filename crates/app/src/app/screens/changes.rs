//! 前回からの変化の画面の様子と、殻とのつなぎ。
//!
//! 読むのは 2 つ: 回の一覧（一覧を開くたび）と、回 1 本（開く回が替わった時に、1 度だけ。一覧へ戻ると、開いていた
//! 回を捨てるので、一覧から同じ回を開き直せば、また読む）。間を置いた読み直しは、しない（capture-workbench と同じ）。
//! ページを選ぶ・前後へ移るのは、URL が替わるだけで、読み直さない。
use capture_deck_core::changes::{self, Detail, Run};
use capture_deck_core::ledger;
use capture_deck_core::screen::Screen;

use super::{Reading, Topic};
use crate::app::{App, Refusal, Session, Trouble};
use crate::text;

/// 変化の画面の様子。
#[derive(Default)]
pub struct Changes {
    /// 回の一覧。
    pub list: Reading<Vec<Run>>,
    /// 開いている回（クロールの id の全体）と、その中身。
    pub crawl: Option<String>,
    pub detail: Reading<Detail>,
    /// URL が名指したページ（今回の WACZ の id）。
    pub page: Option<String>,
    /// 押した引用の在る行（差分のかたまりの番号と、行の番号）と、その行まで、巻くか（押した直後の 1 度だけ）。
    pub quote: Option<(usize, usize)>,
    pub jump: bool,
    /// 「URL の履歴を開く」の欄に書いている字。
    pub history_url: String,
}

impl Changes {
    /// 一覧（`crawl` が無い）か、回 1 本を、ページ `page` を名指した形で開く。
    pub fn open(&mut self, crawl: Option<&str>, page: Option<String>) {
        match crawl {
            // 一覧を開いたら、開いていた回を捨てる: 一覧から、同じ回を開き直せば、また読む（読めなかった訳・比べて
            // いる途中の様子を、残さない。capture-workbench と同じ）。
            None => {
                self.list.refresh();
                self.crawl = None;
                self.detail.clear();
                self.quote = None;
            }
            Some(crawl) if self.crawl.as_deref() != Some(crawl) => {
                self.crawl = Some(crawl.to_owned());
                self.detail.clear();
                self.detail.refresh();
                self.quote = None;
            }
            Some(_) => {}
        }
        if self.page != page {
            self.page = page;
            self.quote = None;
        }
    }
}

impl App {
    /// 変化の画面を開いていて、読み直すと決まっていれば、訊く。
    pub(in crate::app) fn ask_changes(&mut self) {
        let Some(Screen::Changes { crawl, .. }) = &self.screen else {
            return;
        };
        let listing = crawl.is_none();
        if listing && self.screens.changes.list.due() {
            let turn = self.next_turn();
            self.screens.changes.list.asked(turn);
            self.read(Topic::Changes, turn, changes::LIST_PATH.to_owned());
        }
        let screen = &mut self.screens.changes;
        if !listing && screen.detail.due() {
            match screen.crawl.as_deref().and_then(changes::detail_path) {
                Some(target) => {
                    let turn = self.next_turn();
                    self.screens.changes.detail.asked(turn);
                    self.read(Topic::Change, turn, target);
                }
                None => screen.detail.clear(),
            }
        }
    }

    /// 断りの訳。capture-ledger に、変化の道が無い 404（古い capture-ledger）は、そう言う。ほかの断りは、状態と、
    /// capture-ledger の言う文。
    fn changes_refused(&mut self, refusal: Refusal) -> String {
        let lang = self.lang;
        match refusal {
            Refusal::Status { status, body } if !ledger::asks_login(&body) => {
                if matches!(self.session, Session::In(_)) && changes::no_route(status, &body) {
                    text::changes_no_route(lang).to_owned()
                } else {
                    match ledger::error_text(&body) {
                        Some(said) => format!("{status} — {said}"),
                        None => text::trouble(lang, &Trouble::Status(status)),
                    }
                }
            }
            other => self.refusal_text(other),
        }
    }

    /// 回の一覧の答えを受ける。読めなかった時は、訳を持ち、前に読めた一覧は、残す。
    pub(in crate::app) fn tell_changes(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.changes.list.take(turn) {
            return;
        }
        let read = match result {
            Ok(body) => changes::list(&body)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            Err(refusal) => Err(self.changes_refused(refusal)),
        };
        let list = &mut self.screens.changes.list;
        match read {
            Ok(runs) => {
                list.got = Some(runs);
                list.said = None;
            }
            Err(said) => list.said = Some(said),
        }
    }

    /// 回 1 本の答えを受ける。
    pub(in crate::app) fn tell_change(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.changes.detail.take(turn) {
            return;
        }
        let read = match result {
            Ok(body) => changes::detail(&body)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            Err(refusal) => Err(self.changes_refused(refusal)),
        };
        let detail = &mut self.screens.changes.detail;
        match read {
            Ok(read) => {
                detail.got = Some(read);
                detail.said = None;
            }
            Err(said) => {
                detail.got = None;
                detail.said = Some(said);
            }
        }
    }
}
