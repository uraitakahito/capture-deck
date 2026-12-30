//! 検索の画面の様子と、殻とのつなぎ。
//!
//! 訊くのは、「検索」を押した時と、語を持つ URL で開いた時だけ（間を置いた読み直しは、しない。capture-workbench と
//! 同じ: 検索の答えない capture-ledger で、周りの読み直しを巻き込まない）。同じ語の URL へ戻っただけでは、訊き直さない。
//! 同じ語でも、押せば訊き直す（索引は、後から増える）。
use capture_deck_core::ledger;
use capture_deck_core::screen::Screen;
use capture_deck_core::search::{self, Found};

use super::{Reading, Topic};
use crate::app::{App, Effect, Refusal, Session, Trouble};
use crate::text;

/// 検索の画面の様子。
#[derive(Default)]
pub struct Search {
    /// 掛けている語（URL の `?q=` と同じ。無ければ、空）。
    pub words: String,
    /// 欄に書いている字。
    pub draft: String,
    /// 当たり。
    pub reading: Reading<Found>,
    /// 「検索」を押した（view が立て、殻が受ける）。
    pub submitted: bool,
}

impl Search {
    /// URL の語で開く。語が替わっていたら、欄を合わせ、前の当たりを捨てて、読み直す。
    pub fn open(&mut self, words: String) {
        if words == self.words {
            return;
        }
        self.draft.clone_from(&words);
        self.words = words;
        self.reading.clear();
        if !self.words.is_empty() {
            self.reading.refresh();
        }
    }

    /// 欄の語（前後の空白を落とす）を掛ける。語が替わったかを返す。
    fn submit(&mut self) -> bool {
        let words = self.draft.trim().to_owned();
        let changed = words != self.words;
        self.words = words;
        self.reading.clear();
        if !self.words.is_empty() {
            self.reading.refresh();
        }
        changed
    }
}

impl App {
    /// 検索の画面を開いていて、読み直すと決まっていれば、訊く。
    pub(in crate::app) fn ask_search(&mut self) {
        if self.screen != Some(Screen::Search) || !self.screens.search.reading.due() {
            return;
        }
        let target = search::ledger_path(&self.screens.search.words);
        if target.len() > search::MAX_TARGET {
            // server が断る長さの行き先は、送らない。
            let reading = &mut self.screens.search.reading;
            reading.clear();
            reading.said = Some(text::search_too_long(self.lang).to_owned());
            return;
        }
        let turn = self.next_turn();
        self.screens.search.reading.asked(turn);
        self.read(Topic::Search, turn, target);
    }

    /// 検索の答えを受ける。
    pub(in crate::app) fn tell_search(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.search.reading.take(turn) {
            return;
        }
        let read = match result {
            Ok(body) => search::found(&body)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            Err(refusal) => Err(self.search_refused(refusal)),
        };
        let reading = &mut self.screens.search.reading;
        match read {
            Ok(found) => {
                reading.got = Some(found);
                reading.said = None;
            }
            Err(said) => {
                reading.got = None;
                reading.said = Some(said);
            }
        }
    }

    /// 検索を断られた訳。503 は、検索の索引が答えない。404 は、capture-ledger に検索の道が無い（capture-workbench の
    /// `searchFailure` と同じ分け方）。capture-ledger の言う文が在れば、添える。ほかは、いつもの訳。
    fn search_refused(&mut self, refusal: Refusal) -> String {
        let live = matches!(self.session, Session::In(_));
        match refusal {
            Refusal::Status { status: 503, body } => {
                text::search_unavailable(self.lang, ledger::error_text(&body).as_deref())
            }
            Refusal::Status { status: 404, body } if live => {
                text::search_no_route(self.lang, ledger::error_text(&body).as_deref())
            }
            other => self.refusal_text(other),
        }
    }

    /// 検索の欄に `words` を書いて、「検索する」を押したのと同じ事をする。
    pub fn search(&mut self, words: &str) {
        let search = &mut self.screens.search;
        search.draft = words.to_owned();
        search.submitted = true;
        self.act_search();
    }

    /// 検索の画面で、人がした事を行う（描いた後に呼ぶ）。何かしたかを返す。
    pub(in crate::app) fn act_search(&mut self) -> bool {
        if !std::mem::take(&mut self.screens.search.submitted) {
            return false;
        }
        // 語が替わったら、URL を進める（「戻る」で、前の語へ戻れる）。同じ語なら、URL はそのままで、訊き直すだけ。
        if self.screens.search.submit() {
            self.path = Screen::Search.path();
            self.effects
                .push(Effect::Visit(format!("{}{}", self.path, self.query())));
        }
        true
    }
}
