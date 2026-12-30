//! URL の履歴の画面の様子と、殻とのつなぎ。
//!
//! 読むのは 2 つ: 同じ URL の取り込みの一覧（開いた時。続きは、「続きを読む」を押した時と、**名指しの行か、比べられる
//! 2 本が見つかるまで**、続きが在る間、自分で読み足す）と、選んだ 2 本の差分（2 本が決まった時。同じ 2 本は、訊き
//! 直さない）。間を置いた読み直しは、しない（capture-workbench と同じ）。
//!
//! 書くのは 1 つ: 「Claude に要約させる」（押した時だけ、Claude を呼ぶ。鍵は無い）。答えを待つ間は、もう 1 度送らず、
//! 2 本を替えた後に届いた、前の 2 本の答えは、番号で捨てる（「今」の id は行き先に、「前」の id は本文に入るので、
//! 行き先だけでは、見分けられない）。
//!
//! 最初の答えで、URL を、capture-ledger が正規の形に直した物に書き替える（履歴は増やさない）。
use capture_deck_core::history::{self, Compared, Pair, Picked, Row};
use capture_deck_core::ledger;
use capture_deck_core::screen::Screen;

use super::{Reading, Topic, Writing};
use crate::app::{App, Effect, Refusal, Session, Trouble};
use crate::text;
use crate::views::Tone;

/// URL の履歴の画面で、人がした事（view が立て、殻が受ける）。
#[derive(Default)]
pub struct Acts {
    /// 「今」・「前」に選んだ行（アーカイブの id）。
    pub after: Option<String>,
    pub before: Option<String>,
    /// 「続きを読む」を押した。
    pub more: bool,
    /// 「Claude に要約させる」を押した。
    pub summarize: bool,
}

/// URL の履歴の画面の様子。
#[derive(Default)]
pub struct History {
    /// 開いている URL（初めは、画面の path の字。答えが届いたら、capture-ledger が正規の形に直した物）。
    pub url: String,
    /// 読めた取り込み（新しい順。続きを、後ろへ足していく）と、続きを訊く時に渡す字。
    pub rows: Vec<Row>,
    pub next: Option<String>,
    /// 1 ページでも、読めたか。
    pub loaded: bool,
    /// 一覧の読み（1 ページぶん）と、その時に渡した、続きの字。
    pub list: Reading<()>,
    asked_before: Option<String>,
    /// 比べる 2 本を探して、自分で、続きを読み足している。
    pub seeking: bool,
    /// URL の path が名指した 2 本。
    pub named: Pair,
    /// 差分と、それが、どの 2 本（今・前）の物か。
    pub compared: Reading<Compared>,
    compared_of: Option<(String, String)>,
    /// 要約の頼み。
    pub summarizing: Writing,
    /// 押した引用の在る行と、その行まで、巻くか。
    pub quote: Option<(usize, usize)>,
    pub jump: bool,
    pub acts: Acts,
}

impl History {
    /// URL `url` の履歴を、`named` の 2 本を名指した形で開く。URL が替わったら、前の物をみな捨てる。
    ///
    /// 同じ URL で、名指しの 2 本だけが替わった時（丸を押した・「戻る」・手で書いた path）は、一覧を引き直さない。
    /// ただし、名指した行が、読んだ中に無く、続きが在れば、続きを読み足す（capture-workbench の `openHistory` と
    /// 同じ）。前の読みが失敗していれば、同じ読みを、もう 1 度頼む（開き直すと、読み直せる）。
    pub fn open(&mut self, url: &str, named: Pair) {
        if self.url != url {
            *self = Self {
                url: url.to_owned(),
                ..Self::default()
            };
            self.list.refresh();
            self.named = named;
            return;
        }
        self.named = named;
        if self.list.busy() {
            return;
        }
        if self.list.said.is_some() {
            self.list.refresh();
        } else if self.loaded {
            self.seek();
        }
    }

    /// 名指しの行か、比べられる 2 本が、まだ見つからず、続きが在れば、続きを読み足すと決める。続きの字が、今
    /// 渡した物と同じなら、読み足さない（capture-ledger が、同じ続きを返し続けても、止まる）。
    fn seek(&mut self) {
        let more = self.next.is_some() && self.next != self.asked_before;
        self.seeking = self.picked().wanting && more;
        if self.seeking {
            self.asked_before.clone_from(&self.next);
            self.list.refresh();
        }
    }

    /// 今の行と、名指しから決まる、2 本の選び。
    pub fn picked(&self) -> Picked {
        history::pick(&self.rows, &self.named)
    }

    /// 選んだ 2 本（今・前）が、そろっていれば、それ。
    fn both(&self) -> Option<(String, String)> {
        let pair = self.picked().pair;
        pair.after.zip(pair.before)
    }
}

impl App {
    /// URL の履歴の画面を開いていれば、要る物を訊く。
    pub(in crate::app) fn ask_history(&mut self) {
        if !matches!(self.screen, Some(Screen::History { .. })) {
            return;
        }
        let screen = &mut self.screens.history;
        if screen.list.due() {
            let target = history::list_path(&screen.url, screen.asked_before.as_deref());
            if target.len() > history::MAX_TARGET {
                // server が断る長さの行き先は、送らない。
                screen.list.clear();
                screen.list.said = Some(text::history_too_long(self.lang).to_owned());
                screen.seeking = false;
                return;
            }
            let turn = self.next_turn();
            self.screens.history.list.asked(turn);
            self.read(Topic::History, turn, target);
        }
        // 差分: 2 本が替わったら、前の答えと、要約の頼みの待ちを捨てて、訊く。同じ 2 本は、訊き直さない。
        let screen = &mut self.screens.history;
        let both = if screen.loaded { screen.both() } else { None };
        if screen.compared_of != both {
            screen.compared_of.clone_from(&both);
            screen.compared.clear();
            screen.summarizing = Writing::default();
            screen.quote = None;
            if both.is_some() {
                screen.compared.refresh();
            }
        }
        if screen.compared.due() {
            let target = both
                .as_ref()
                .and_then(|(after, before)| history::pair_path(after, before));
            match target {
                Some(target) => {
                    let turn = self.next_turn();
                    self.screens.history.compared.asked(turn);
                    self.read(Topic::HistoryPair, turn, target);
                }
                None => screen.compared.clear(),
            }
        }
    }

    /// 読みの断りの訳。capture-ledger に、その道が無い 404 は、そう言う。ほかは、状態と、capture-ledger の言う文。
    fn history_refused(&mut self, refusal: Refusal) -> String {
        let lang = self.lang;
        match refusal {
            Refusal::Status { status, body } if !ledger::asks_login(&body) => {
                if matches!(self.session, Session::In(_)) && history::route_missing(status, &body) {
                    text::history_no_route(lang).to_owned()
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

    /// 一覧の答え（1 ページ）を受ける。続きの答えは、後ろへ足す。名指しの行か、比べられる 2 本が、まだ見つからず、
    /// 続きが在れば、続きを読み足す。
    pub(in crate::app) fn tell_history(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.history.list.take(turn) {
            return;
        }
        let read = match result {
            Ok(body) => history::read(&body)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            Err(refusal) => Err(self.history_refused(refusal)),
        };
        let screen = &mut self.screens.history;
        let listing = match read {
            Ok(listing) => listing,
            Err(said) => {
                screen.list.said = Some(said);
                screen.seeking = false;
                return;
            }
        };
        screen.list.said = None;
        if screen.asked_before.is_none() {
            screen.rows.clear();
        }
        screen.rows.extend(listing.rows);
        screen.next = listing.next;
        screen.loaded = true;
        // 続きを読めば、選びが変わりうる間は、読み足す。
        screen.seek();
        // URL を、capture-ledger が正規の形に直した物に、書き替える（履歴は増やさない）。
        if listing.url != screen.url && history::is_url(&listing.url) {
            screen.url.clone_from(&listing.url);
            if let Some(Screen::History { before, after, .. }) = self.screen.clone() {
                let here = Screen::History {
                    url: listing.url,
                    before,
                    after,
                };
                self.path = here.path();
                self.screen = Some(here);
                self.effects
                    .push(Effect::Url(format!("{}{}", self.path, self.query())));
            }
        }
    }

    /// 2 本の差分の答えを受ける。
    pub(in crate::app) fn tell_history_pair(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.history.compared.take(turn) {
            return;
        }
        let read = match result {
            Ok(body) => history::compared(&body)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            Err(refusal) => Err(self.history_refused(refusal)),
        };
        let compared = &mut self.screens.history.compared;
        match read {
            Ok(read) => {
                compared.got = Some(read);
                compared.said = None;
            }
            Err(said) => {
                compared.got = None;
                compared.said = Some(said);
            }
        }
    }

    /// URL の履歴の画面で、人がした事を行う（描いた後に呼ぶ）。何かしたかを返す。
    pub(in crate::app) fn act_history(&mut self) -> bool {
        let acts = std::mem::take(&mut self.screens.history.acts);
        let did = acts.after.is_some() || acts.before.is_some() || acts.more || acts.summarize;
        let screen = &mut self.screens.history;
        // 2 本を選び直す: URL が、その 2 本を名指す形に進む（「戻る」で、前の 2 本へ戻れる）。
        let now = screen.picked().pair;
        let chosen = match (acts.after, acts.before) {
            (Some(after), _) => Some(history::with_after(&screen.rows, &now, &after)),
            (None, Some(before)) => Some(history::with_before(&screen.rows, &now, &before)),
            (None, None) => None,
        };
        if acts.more && screen.next.is_some() && !screen.list.busy() {
            screen.asked_before.clone_from(&screen.next);
            screen.list.refresh();
        }
        let url = screen.url.clone();
        if let Some(pair) = chosen.filter(|pair| *pair != now)
            && matches!(self.screen, Some(Screen::History { .. }))
        {
            self.go(Screen::History {
                url,
                before: pair.before,
                after: pair.after,
            });
        }
        if acts.summarize {
            self.summarize_history();
        }
        did
    }

    /// 選んだ 2 本の差分を、Claude に要約させる。**答えを待つ間は、送らない**。差分が在る時だけ。
    fn summarize_history(&mut self) {
        let screen = &self.screens.history;
        let diffed = screen
            .compared
            .got
            .as_ref()
            .is_some_and(|compared| compared.page.state == "diffed");
        if screen.summarizing.busy() || !diffed {
            return;
        }
        let Some((target, body)) = screen
            .compared_of
            .as_ref()
            .and_then(|(after, before)| history::summary_request(after, before))
        else {
            return;
        };
        let turn = self.next_turn();
        let sent = self.write(Topic::HistorySummary, turn, target, body);
        let said = (!sent).then(|| self.not_sent());
        let summarizing = &mut self.screens.history.summarizing;
        if sent {
            summarizing.sent(turn);
        } else {
            summarizing.said = said;
        }
    }

    /// 要約の答えを受ける。通れば、差分を、要約の付いた答えに替える。2 本を替えた後に届いた答えは、受けない。
    pub(in crate::app) fn tell_history_summary(
        &mut self,
        turn: u32,
        result: Result<String, Refusal>,
    ) {
        if !self.screens.history.summarizing.take(turn) {
            return;
        }
        let lang = self.lang;
        let said = match result {
            Ok(body) => match history::compared(&body) {
                Ok(read) => {
                    let compared = &mut self.screens.history.compared;
                    compared.got = Some(read);
                    compared.said = None;
                    None
                }
                Err(unreadable) => Some(text::trouble(lang, &Trouble::Unreadable(unreadable.0))),
            },
            Err(Refusal::Status { status, body }) if !ledger::asks_login(&body) => {
                // 道の無い 404 は、Claude の鍵の無い配備。429 は、月の上限（使った額と、上限を添える）。
                let said = ledger::error_text(&body);
                Some(if history::route_missing(status, &body) {
                    text::history_summary_no_route(lang).to_owned()
                } else {
                    text::history_summary_refused(
                        lang,
                        status,
                        said.as_deref(),
                        history::budget(&body).filter(|_| status == 429),
                    )
                })
            }
            Err(refusal) => Some(self.refusal_text(refusal)),
        };
        self.screens.history.summarizing.said = said.map(|said| (Tone::Bad, said));
    }

    /// URL の履歴の画面で、行を「今」（`after` が真）か「前」に選んだのと同じ事をする。
    pub fn pick_history(&mut self, id: &str, after: bool) {
        let acts = &mut self.screens.history.acts;
        if after {
            acts.after = Some(id.to_owned());
        } else {
            acts.before = Some(id.to_owned());
        }
        self.act_history();
    }

    /// 変化の一覧の「URL の履歴を開く」の欄に `url` を書いて、「開く」を押したのと同じ事をする。
    pub fn open_history(&mut self, url: &str) {
        let url = url.trim();
        if history::is_url(url) {
            self.go(Screen::History {
                url: url.to_owned(),
                before: None,
                after: None,
            });
        }
    }

    /// URL の履歴の画面で、「続きを読む」を押したのと同じ事をする。
    pub fn more_history(&mut self) {
        self.screens.history.acts.more = true;
        self.act_history();
    }

    /// URL の履歴の画面で、「Claude に要約させる」を押したのと同じ事をする。
    pub fn summarize(&mut self) {
        self.screens.history.acts.summarize = true;
        self.act_history();
    }
}
