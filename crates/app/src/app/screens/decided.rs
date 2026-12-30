//! クロールの詳細の「規則と robots.txt」の様子と、殻とのつなぎ。
//!
//! 読むのは 2 つ: 規則の判断（この欄を開いた時と、「読み直す」を押した時。見るクロールが替わったら、読み直す）と、
//! 撮った時の robots.txt の本文（「robots.txt を開く」「全文」を押した時）。書く道は、無い。
use capture_deck_core::decisions::{self, RobotsLine};
use capture_deck_core::ledger;
use capture_deck_core::screen::Screen;

use super::{Reading, Topic};
use crate::app::{App, Refusal, Trouble};
use crate::text;

/// クロールの詳細の、右の欄に出す物。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    /// ページの表。
    #[default]
    Pages,
    /// 規則と robots.txt。
    Decided,
}

/// 人がした事（view が立て、殻が受ける）。
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    /// 欄を替えた。
    Tab(Tab),
    /// 「読み直す」。
    Reload,
    /// robots.txt の本文を開く（本文の sha256 と、当たった行。全文を開く時は、行は無い）。`read` は、「全文」を押した、
    /// 読んだ結果の行の番号（頭の 1 行を、その読みから作る。同じ本文を、別のホスト・別の段が読んでいる事が在る）。
    Robots {
        sha256: String,
        hit: Option<RobotsLine>,
        read: Option<usize>,
    },
    /// robots.txt の本文を閉じる。
    CloseRobots,
}

/// 「規則と robots.txt」の様子。
#[derive(Default)]
pub struct Decided {
    pub tab: Tab,
    /// 判断を読んでいる（読んだ）クロール。
    crawl: String,
    pub decided: Reading<decisions::Decided>,
    /// 開いている robots.txt の本文（sha256・当たった行・「全文」を押した、読んだ結果の行の番号）と、その読み。
    pub robots: Option<(String, Option<RobotsLine>, Option<usize>)>,
    pub robots_text: Reading<String>,
    /// 当たった行まで、本文を巻くか（開いた直後の 1 度だけ。view が、巻いてから、下ろす。view は、様子を読むだけ
    /// なので、この印だけ、読む側から書ける形にする）。
    pub robots_jump: std::cell::Cell<bool>,
    pub pick: Option<Pick>,
}

impl Decided {
    /// クロールの画面を開く。「規則と robots.txt」の欄を開いたままなら、判断を読み直す（走っているクロールでは、数が
    /// 進む。前に読めた物は、答えが届くまで、出したまま）。
    pub fn open(&mut self) {
        if self.tab == Tab::Decided {
            self.decided.refresh();
        }
    }
}

impl App {
    /// 見ている、本物のクロールの id（クロールの画面を開いている時）。
    fn decided_crawl(&self) -> Option<String> {
        if !matches!(self.screen, Some(Screen::Crawls | Screen::Crawl(_))) || !self.data.live {
            return None;
        }
        self.data.watched().map(|crawl| crawl.key.clone())
    }

    /// 「規則と robots.txt」を開いていれば、要る物を訊く。
    pub(in crate::app) fn ask_decided(&mut self) {
        let Some(crawl) = self.decided_crawl() else {
            return;
        };
        let screen = &mut self.screens.decided;
        if screen.tab != Tab::Decided {
            return;
        }
        // 見るクロールが替わったら、前の物を捨てて、読む。
        if screen.crawl != crawl {
            screen.crawl.clone_from(&crawl);
            screen.decided.clear();
            screen.decided.refresh();
            screen.robots = None;
            screen.robots_text.clear();
        }
        if screen.decided.due() {
            match decisions::decisions_path(&crawl) {
                Some(target) => {
                    let turn = self.next_turn();
                    self.screens.decided.decided.asked(turn);
                    self.read(Topic::Decided, turn, target);
                }
                None => screen.decided.clear(),
            }
        }
        let screen = &mut self.screens.decided;
        if screen.robots_text.due() {
            let target = screen
                .robots
                .as_ref()
                .and_then(|(sha256, _, _)| decisions::robots_txt_path(&crawl, sha256));
            match target {
                Some(target) => {
                    let turn = self.next_turn();
                    self.screens.decided.robots_text.asked(turn);
                    self.read(Topic::RobotsTxt, turn, target);
                }
                None => screen.robots_text.clear(),
            }
        }
    }

    /// 読みの断りを、訳の字にする。
    fn decided_refused(&mut self, refusal: Refusal) -> String {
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

    /// 規則の判断の答えを受ける。
    pub(in crate::app) fn tell_decided(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.decided.decided.take(turn) {
            return;
        }
        let read = match result {
            Ok(body) => decisions::decided(&body)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            Err(refusal) => Err(self.decided_refused(refusal)),
        };
        let reading = &mut self.screens.decided.decided;
        match read {
            Ok(read) => {
                reading.got = Some(read);
                reading.said = None;
            }
            Err(said) => reading.said = Some(said),
        }
    }

    /// robots.txt の本文（字のまま）の答えを受ける。
    pub(in crate::app) fn tell_robots_txt(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.decided.robots_text.take(turn) {
            return;
        }
        let read = result.map_err(|refusal| self.decided_refused(refusal));
        let reading = &mut self.screens.decided.robots_text;
        match read {
            Ok(body) => {
                reading.got = Some(body);
                reading.said = None;
            }
            Err(said) => {
                reading.got = None;
                reading.said = Some(said);
            }
        }
    }

    /// 「規則と robots.txt」で、人がした事を行う（描いた後に呼ぶ）。何かしたかを返す。
    pub(in crate::app) fn act_decided(&mut self) -> bool {
        let Some(pick) = self.screens.decided.pick.take() else {
            return false;
        };
        let screen = &mut self.screens.decided;
        match pick {
            // 欄を開くたびに、読み直す（前に読めた物は、答えが届くまで、出したまま）。
            Pick::Tab(tab) => {
                screen.tab = tab;
                if tab == Tab::Decided {
                    screen.decided.refresh();
                }
            }
            Pick::Reload => screen.decided.refresh(),
            Pick::Robots { sha256, hit, read } => {
                let wanted = Some((sha256, hit, read));
                if screen.robots != wanted {
                    // 同じ本文を、別の行から開いた時は、読み直さない（頭の 1 行と、印だけが替わる）。
                    let same = screen.robots.as_ref().map(|(sha256, _, _)| sha256)
                        == wanted.as_ref().map(|(sha256, _, _)| sha256);
                    screen.robots_jump.set(true);
                    screen.robots = wanted;
                    if !same || screen.robots_text.got.is_none() {
                        screen.robots_text.clear();
                        screen.robots_text.refresh();
                    }
                }
            }
            Pick::CloseRobots => {
                screen.robots = None;
                screen.robots_text.clear();
            }
        }
        true
    }
}
