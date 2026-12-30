//! 定期実行の画面の様子と、殻とのつなぎ。
//!
//! 予定は、**画面を開いていなくても、間を置いて読む**（上の帯と、タブの数のため。capture-workbench と同じ）。間は、
//! 待っている物（順番待ち・「いま撮る」の頼み・走っている回）が在れば 5 秒、無ければ 30 秒。読めなかった時は、訳を
//! 帯で言い（読めない事を、「何も起きていない」と取り違えない）、最後に読めた予定は、残す。
//!
//! 答えを、15 秒（[`schedules::PATIENCE`]）待っても来なければ、読めなかった事にして、いつもの間で訊き直す（server の
//! 中継は、capture-ledger の答えを、もっと長く待つ。待ち続けると、「予定を読めない」の帯も出ない）。
//!
//! サインインの設定が無い時（作り物のデータ）は、この画面を開いた時に、1 度だけ、作り物の予定を読む。
use capture_deck_core::ledger;
use capture_deck_core::schedules::{self, Schedule};
use capture_deck_core::screen::Screen;

use super::{Reading, Topic};
use crate::app::{App, Refusal, Session, Trouble};
use crate::text;

/// 定期実行の様子。
#[derive(Default)]
pub struct Schedules {
    /// 予定の一覧。
    pub list: Reading<Vec<Schedule>>,
    /// 最後に訊いた時刻（起きてからの秒）。
    asked_at: Option<f64>,
}

impl Schedules {
    /// 読めた予定（まだなら、空）。
    pub fn rows(&self) -> &[Schedule] {
        self.list.got.as_deref().unwrap_or_default()
    }
}

impl App {
    /// 予定を、間を置いて読む。次に訊く時刻（起きてからの秒）を返す（答えを待っている間・間を置かない時は、無い）。
    pub(in crate::app) fn ask_schedules(&mut self) -> Option<f64> {
        let live = matches!(self.session, Session::In(_));
        let open = self.screen == Some(Screen::Schedules);
        let now = self.now;
        let lang = self.lang;
        let screen = &mut self.screens.schedules;
        // 答えを待つ長さの上限を越えたら、読めなかった事にする（帯が、そう言う）。遅れて届いた答えは、受けない。
        // 次は、いつもの間で、訊き直す。
        let patience = screen.asked_at.map(|at| at + schedules::PATIENCE);
        if live && screen.list.waiting() && patience.is_some_and(|until| until <= now) {
            screen.list.give_up(text::schedules_no_answer(lang));
        }
        if live {
            // 前に訊いてから、間が過ぎていれば、読み直す（答えを待つ間は、数えない）。
            let due = screen
                .asked_at
                .map(|at| at + schedules::pace(screen.rows()));
            if !screen.list.waiting() && due.is_none_or(|due| due <= now) {
                screen.list.refresh();
            }
        } else if open && screen.list.got.is_none() && !screen.list.waiting() {
            // 作り物のデータは、この画面を開いた時に、1 度だけ読む。
            screen.list.refresh();
        }
        if screen.list.due() {
            let turn = self.next_turn();
            let screen = &mut self.screens.schedules;
            screen.list.asked(turn);
            screen.asked_at = Some(now);
            self.read(Topic::Schedules, turn, schedules::LIST_PATH.to_owned());
        }
        // 次に起こしてもらう時刻: 答えを待つ間は、待つ長さの上限。待っていなければ、次に訊く時。
        let screen = &self.screens.schedules;
        let pace = if screen.list.waiting() {
            schedules::PATIENCE
        } else {
            schedules::pace(screen.rows())
        };
        live.then(|| screen.asked_at.map(|at| at + pace)).flatten()
    }

    /// 予定の一覧の答えを受ける。読めなかった時は、訳を持ち、前に読めた予定は、残す。
    pub(in crate::app) fn tell_schedules(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.schedules.list.take(turn) {
            return;
        }
        let lang = self.lang;
        let read = match result {
            Ok(body) => schedules::list(&body)
                .map_err(|unreadable| text::trouble(lang, &Trouble::Unreadable(unreadable.0))),
            Err(Refusal::Status { status, body }) if !ledger::asks_login(&body) => {
                Err(match ledger::error_text(&body) {
                    Some(said) => format!("{status} — {said}"),
                    None => text::trouble(lang, &Trouble::Status(status)),
                })
            }
            Err(refusal) => Err(self.refusal_text(refusal)),
        };
        let list = &mut self.screens.schedules.list;
        match read {
            Ok(rows) => {
                list.got = Some(rows);
                list.said = None;
            }
            Err(said) => list.said = Some(said),
        }
    }

    /// 定期実行の画面を開いた: すぐ読み直す（間を待たない）。
    pub(in crate::app) fn open_schedules(&mut self) {
        let screen = &mut self.screens.schedules;
        if !screen.list.waiting() {
            screen.list.refresh();
        }
    }
}
