//! 経緯の画面の様子と、殻とのつなぎ。
//!
//! 読むのは 3 つ: 経緯の答え（開くたびに 1 度。間を置いた読み直しは、しない）・節目の絵のレコードの位置（絵の項目が
//! 在る取り込みだけ。WACZ の索引を、窓で読む）・失敗の時点の絵（答えが、在ると言う取り込みだけ）。書く道は、無い。
//!
//! 絵は、この画面に出さず、新しいタブで開く。節目の絵は、server の、絵の本文の道（絵の型の答えだけを通す）。失敗の
//! 時点の絵は、WebP と確かめた byte を、ブラウザの中の物（Blob）にして開く。
use capture_deck_core::ledger;
use capture_deck_core::screen::Screen;
use capture_deck_core::trace::{self, Answer, FailureShot, Shot, Sort};
use capture_deck_core::wacz;

use super::{Reading, Topic};
use crate::app::{App, Effect, Refusal, Session, Trouble};
use crate::text;

/// 絵のレコードの位置（WARC の本の path・offset・length）。
pub type Place = (String, u64, u64);

/// 画面で、人がした事（view が立て、殻が受ける）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    /// 節目の絵を、新しいタブで開く（絵のレコードの URI と、撮り始めた時刻）。
    Shot(String, String),
    /// 失敗の時点の絵を、新しいタブで開く。
    FailureShot,
}

/// 経緯の画面の様子。
#[derive(Default)]
pub struct Trace {
    /// 開いているクロールと、ページ。
    pub crawl: String,
    pub page: String,
    /// 経緯の答え。
    pub answer: Reading<Answer>,
    /// どの答えの、絵の位置と、失敗の時点の絵を、訊き始めたか（答えを読み直したら、訊き直す）。
    followed: u32,
    following: u32,
    /// 見つけた、絵の位置（絵のレコードの URI と、撮り始めた時刻の組 → 位置。索引の鍵と同じ組: 同じ時点・同じ文書の
    /// 絵が 2 つ在っても、取り違えない）。
    pub places: Vec<((String, String), Place)>,
    /// 索引の読み（窓 1 つ）と、次に訊く窓の頭・読んだ窓の数。
    index: Reading<()>,
    index_from: u64,
    windows: u32,
    /// 丸ごと読む行（窓が切った、長い行）の番号と、その読み。読めなかった行が在れば、その訳（初めの 1 つ）。
    whole: Vec<u64>,
    whole_line: Reading<()>,
    whole_said: Option<String>,
    /// 続きの窓が在るか（今の窓の、切られた行を、みな読んでから、進む）。
    index_next: Option<u64>,
    /// 絵の位置を、引き終えたか。引けなかった訳。
    pub located: bool,
    pub locate_said: Option<String>,
    /// 失敗の時点の絵。capture-ledger が、無いと言ったか（404）。
    pub failure: Reading<FailureShot>,
    pub failure_missing: bool,
    /// 要求の並べ方・「失敗と、終わらなかった物だけ」・選んだ要求（行の番号）。URL には、載せない。
    pub sort: Sort,
    pub only_trouble: bool,
    pub picked: Option<usize>,
    /// ログの絞り（気を付ける行と、誤りの行だけ）。
    pub log_trouble: bool,
    /// 人がした事。
    pub pick: Option<Pick>,
}

impl Trace {
    /// クロール `crawl` の、ページ `page` の経緯を開く。開くたびに、読み直す（前に読めた物は、答えが届くまで、出した
    /// まま）。
    pub fn open(&mut self, crawl: &str, page: &str) {
        if self.crawl != crawl || self.page != page {
            *self = Self {
                crawl: crawl.to_owned(),
                page: page.to_owned(),
                ..Self::default()
            };
        }
        self.answer.refresh();
    }

    /// 節目の絵の位置を、まだ引いている。
    pub fn locating(&self) -> bool {
        self.following != self.followed
            || self.index.busy()
            || self.whole_line.busy()
            || !self.whole.is_empty()
    }

    /// 絵のレコードの URI `url` と、撮り始めた時刻 `date` の絵の位置（見つかっていれば）。
    pub fn place(&self, url: &str, date: &str) -> Option<&Place> {
        self.places
            .iter()
            .find(|((of, at), _)| of == url && at == date)
            .map(|(_, place)| place)
    }

    /// まだ位置の分からない、絵の項目（URI と、撮り始めた時刻）。
    fn missing(&self) -> Vec<(String, String)> {
        let shots = self
            .answer
            .got
            .as_ref()
            .and_then(trace::screenshots)
            .unwrap_or_default();
        shots
            .into_iter()
            .filter_map(|shot| match shot {
                Shot::Kept { url, date, .. } if self.place(&url, &date).is_none() => {
                    Some((url, date))
                }
                _ => None,
            })
            .collect()
    }

    /// 索引の 1 行（丸ごと）から、まだ分からない絵の位置を、取る。
    fn take_line(&mut self, text: &str) {
        for (url, date) in self.missing() {
            if let Some(place) = trace::place_of(text, &url, &date) {
                self.places.push(((url, date), place));
            }
        }
    }

    /// 絵の位置を引くのを、終える。
    fn stop_locating(&mut self, said: Option<String>) {
        self.located = true;
        self.locate_said = said;
        self.whole.clear();
        self.index_next = None;
    }

    /// 今の窓の行を、読み終えた: 続きの窓へ進むか、終える。
    ///
    /// 丸ごと読む行が読めなかった時は、そこで終え、**読めなかった、と言う**（続きの窓へ進むと、その行に在ったかも
    /// しれない絵を、「索引に記録が無い」と、事実と違う訳で言う事になる）。
    fn window_done(&mut self, lang: text::Lang) {
        if let Some(said) = self.whole_said.take() {
            let said =
                (!self.missing().is_empty()).then(|| text::trace_index_unreadable(lang, &said));
            self.stop_locating(said);
            return;
        }
        match self.index_next.take() {
            Some(next) if !self.missing().is_empty() => {
                if self.windows >= trace::INDEX_WINDOWS_MAX {
                    let lines = u64::from(trace::INDEX_WINDOWS_MAX) * trace::INDEX_COUNT;
                    self.stop_locating(Some(text::trace_index_too_long(lang, lines)));
                } else {
                    self.index_from = next;
                    self.index.refresh();
                }
            }
            _ => self.stop_locating(None),
        }
    }
}

impl App {
    /// 経緯の画面を開いていれば、要る物を訊く。
    pub(in crate::app) fn ask_trace(&mut self) {
        if !matches!(self.screen, Some(Screen::Trace { .. })) {
            return;
        }
        let screen = &mut self.screens.trace;
        let (crawl, page) = (screen.crawl.clone(), screen.page.clone());
        if screen.answer.due() {
            match trace::trace_path(&crawl, &page) {
                Some(target) => {
                    let turn = self.next_turn();
                    self.screens.trace.answer.asked(turn);
                    self.read(Topic::Trace, turn, target);
                }
                None => screen.answer.clear(),
            }
        }
        // 答えが届いたら（読み直した答えも）、絵の位置と、失敗の時点の絵を、訊き始める。
        let screen = &mut self.screens.trace;
        let Some(answer) = &screen.answer.got else {
            return;
        };
        if screen.following != screen.followed {
            screen.followed = screen.following;
            screen.places.clear();
            screen.index.clear();
            screen.whole_line.clear();
            screen.whole.clear();
            screen.whole_said = None;
            screen.index_next = None;
            screen.locate_said = None;
            screen.windows = 0;
            screen.index_from = 0;
            screen.located = !trace::reads_screenshots(answer);
            if !screen.located {
                screen.index.refresh();
            }
            screen.failure.clear();
            screen.failure_missing = false;
            if answer
                .capture
                .as_ref()
                .is_some_and(|capture| capture.failure_screenshot)
            {
                screen.failure.refresh();
            }
        }
        let archive = answer.archive.as_ref().map(|archive| archive.id.clone());
        if screen.index.due() {
            let target = archive
                .as_deref()
                .and_then(|archive| trace::index_lines_path(archive, screen.index_from));
            match target {
                Some(target) => {
                    screen.windows += 1;
                    let turn = self.next_turn();
                    self.screens.trace.index.asked(turn);
                    self.read(Topic::TraceIndex, turn, target);
                }
                None => {
                    screen.index.clear();
                    screen.stop_locating(None);
                }
            }
        }
        // 切られた行を、1 行ずつ、丸ごと読む。
        let screen = &mut self.screens.trace;
        if !screen.index.busy()
            && !screen.whole_line.busy()
            && !screen.located
            && let Some(n) = screen.whole.pop()
        {
            let target = archive
                .as_deref()
                .and_then(|archive| trace::index_line_path(archive, n));
            match target {
                Some(target) => {
                    let turn = self.next_turn();
                    self.screens.trace.whole_line.asked(turn);
                    self.read(Topic::TraceIndexLine, turn, target);
                }
                None => screen.stop_locating(None),
            }
        }
        let screen = &mut self.screens.trace;
        if screen.failure.due() {
            match trace::failure_shot_path(&crawl, &page) {
                Some(target) => {
                    let turn = self.next_turn();
                    self.screens.trace.failure.asked(turn);
                    self.read(Topic::TraceFailure, turn, target);
                }
                None => screen.failure.clear(),
            }
        }
    }

    /// 読みの断りを、訳の字にする（capture-ledger か、server が言った事を、そのまま添える）。
    fn trace_refused(&mut self, refusal: Refusal) -> String {
        match refusal {
            Refusal::Status { status, body } if !ledger::asks_login(&body) => {
                match ledger::error_text(&body) {
                    Some(said) => format!("{status} — {said}"),
                    None => text::trouble(self.lang, &Trouble::Status(status)),
                }
            }
            other => self.refusal_text(other),
        }
    }

    /// 経緯の答えを受ける。
    pub(in crate::app) fn tell_trace(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.trace.answer.take(turn) {
            return;
        }
        let read = match result {
            Ok(body) => trace::answer(&body)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            Err(refusal) => Err(self.trace_refused(refusal)),
        };
        let screen = &mut self.screens.trace;
        match read {
            Ok(read) => {
                // 選んだ要求は、行が在る間だけ、持つ。
                let lines = read.trace.as_ref().map_or(0, |trace| trace.lines.len());
                screen.picked = screen.picked.filter(|index| *index < lines);
                screen.answer.got = Some(read);
                screen.answer.said = None;
                screen.following = turn;
            }
            Err(said) => screen.answer.said = Some(said),
        }
    }

    /// 索引の、行の窓の答えを受ける。切られていない行から、絵の位置を取り、切られた行は、要る物だけ、丸ごと読む。
    pub(in crate::app) fn tell_trace_index(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.trace.index.take(turn) {
            return;
        }
        let read = match result {
            Ok(body) => wacz::lines(&body)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            Err(refusal) => Err(self.trace_refused(refusal)),
        };
        let lang = self.lang;
        let screen = &mut self.screens.trace;
        let window = match read {
            Ok(window) => window,
            Err(said) => {
                screen.stop_locating(Some(text::trace_index_unreadable(lang, &said)));
                return;
            }
        };
        for line in &window.lines {
            if line.binary {
                continue;
            }
            if !line.cut {
                screen.take_line(&line.text);
            } else if screen
                .missing()
                .iter()
                .any(|(url, date)| trace::may_hold(&line.text, url, date))
            {
                screen.whole.push(line.n);
            }
        }
        screen.index_next = window.next;
        if screen.whole.is_empty() {
            screen.window_done(lang);
        }
    }

    /// 索引の 1 行（丸ごと）の答えを受ける。読めなかった行は、訳を控えて、飛ばす（残りの行は、読む。みな読んだ後に、
    /// まだ見つからない絵が在れば、読めなかった、と言う）。
    pub(in crate::app) fn tell_trace_index_line(
        &mut self,
        turn: u32,
        result: Result<String, Refusal>,
    ) {
        if !self.screens.trace.whole_line.take(turn) {
            return;
        }
        let read = match result {
            Ok(body) => wacz::line(&body)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            Err(refusal) => Err(self.trace_refused(refusal)),
        };
        let lang = self.lang;
        let screen = &mut self.screens.trace;
        match read {
            Ok(line) if !line.cut && !line.binary => screen.take_line(&line.text),
            // 丸ごと訊いたのに、切れている・字でない行は、読めない行（位置は、取れない）。
            Ok(_) => {}
            Err(said) => {
                screen.whole_said.get_or_insert(said);
            }
        }
        if screen.whole.is_empty() {
            screen.window_done(lang);
        }
    }

    /// 失敗の時点の絵の答えを受ける。404 は、絵が無い。
    pub(in crate::app) fn tell_trace_failure(
        &mut self,
        turn: u32,
        result: Result<String, Refusal>,
    ) {
        if !self.screens.trace.failure.take(turn) {
            return;
        }
        let read = match result {
            Ok(body) => trace::failure_shot(&body)
                .map(Some)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            Err(Refusal::Status { status: 404, body }) if !ledger::asks_login(&body) => Ok(None),
            Err(refusal) => Err(self.trace_refused(refusal)),
        };
        let screen = &mut self.screens.trace;
        match read {
            Ok(shot) => {
                screen.failure_missing = shot.is_none();
                screen.failure.got = shot;
                screen.failure.said = None;
            }
            Err(said) => {
                screen.failure.got = None;
                screen.failure.said = Some(said);
            }
        }
    }

    /// 経緯の画面で、人がした事を行う（描いた後に呼ぶ）。何かしたかを返す。
    pub(in crate::app) fn act_trace(&mut self) -> bool {
        let Some(pick) = self.screens.trace.pick.take() else {
            return false;
        };
        if !matches!(self.screen, Some(Screen::Trace { .. })) {
            return false;
        }
        let screen = &self.screens.trace;
        // 絵は、この画面に出さず、新しいタブで開く。作り物には、絵が無い。
        let live = matches!(self.session, Session::In(_));
        match pick {
            Pick::Shot(url, date) => {
                let archive = screen
                    .answer
                    .got
                    .as_ref()
                    .and_then(|answer| answer.archive.as_ref());
                let target = archive
                    .zip(screen.place(&url, &date))
                    .and_then(|(archive, place)| {
                        wacz::record_path(&archive.id, &place.0, (place.1, place.2), true)
                    });
                if let Some(target) = target.filter(|_| live) {
                    self.effects.push(Effect::Open(target));
                }
            }
            Pick::FailureShot => {
                if let Some(FailureShot::Image(bytes)) = &screen.failure.got {
                    self.effects.push(Effect::OpenBytes {
                        mime: trace::SCREENSHOT_MIME,
                        bytes: bytes.clone(),
                    });
                }
            }
        }
        true
    }
}
