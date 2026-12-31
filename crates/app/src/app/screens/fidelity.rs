//! 再生の確かめの、待ちの様子（アーカイブの一覧の上に出す）と、殻とのつなぎ。
//!
//! 行の印は、一覧とページの表の答えに入っているので、ここでは読まない。
use capture_deck_core::fidelity::{self, Status};
use capture_deck_core::screen::Screen;

use super::{Reading, Topic};
use crate::app::{App, Refusal, Session};

/// 確かめは、アーカイブ 1 つに数秒かかり、1 つずつ進む。「まだ」の物と、待ちの様子を、訊き直す間（秒）。
pub const FIDELITY_PACE: f64 = 30.0;

/// 「まだ」の数が変わらないまま、続けて訊き直す回の上限。確かめるサービスが止まっている間と、鍵が合わない間は、「まだ」が
/// 終わらない。そこで、進まなければやめて、「読み直す」を出す。
pub const FIDELITY_TRIES: u32 = 10;

/// 「まだ」の物を、訊き直し続けてよいか。
#[derive(Default)]
pub struct Patience {
    /// 前に読めた時の、「まだ」の数。
    pending: usize,
    /// 数が変わらないまま、続けて読んだ回の数。
    still: u32,
}

impl Patience {
    /// 訊き直して、読めた。
    pub fn seen(&mut self, pending: usize) {
        self.still = if pending == self.pending {
            self.still.saturating_add(1)
        } else {
            0
        };
        self.pending = pending;
    }

    /// 読めている行が増えた（人が、続きを読んだ）。訊き直した回ではないので、進んだとも、進まなかったとも、数えない。
    pub fn grown(&mut self, pending: usize) {
        self.pending = pending;
    }

    /// また訊くか（「まだ」が在り、進まない回が、上限より少ない）。
    pub fn again(&self) -> bool {
        self.pending > 0 && self.still < FIDELITY_TRIES
    }

    /// 進まないので、訊き直すのをやめたか。
    pub fn gave_up(&self) -> bool {
        self.pending > 0 && !self.again()
    }
}

/// 再生の確かめの、待ちの様子。
#[derive(Default)]
pub struct Checks {
    /// 待ちの様子（中の `None` は、確かめない配備）。
    pub status: Reading<Option<Status>>,
    /// 前に訊いた時刻（起きてからの秒）。
    asked_at: f64,
    /// もう訊かない: 確かめない配備か、訊けない人か、この道を知らない capture-ledger（404）。開き直せば、また訊く。
    settled: bool,
}

impl Checks {
    /// アーカイブの一覧を開く。
    pub fn open(&mut self) {
        self.settled = false;
        self.status.refresh();
    }

    /// 出す様子（確かめない配備・読めていない時は、無い）。
    pub fn shown(&self) -> Option<Status> {
        self.status.got.flatten()
    }
}

impl App {
    /// アーカイブの一覧を開いている間、待ちの様子を、間を置いて訊く。答えは、次に訊く時刻。
    pub(in crate::app) fn ask_fidelity(&mut self) -> Option<f64> {
        if self.screen != Some(Screen::Archives) {
            return None;
        }
        let now = self.now;
        let screen = &mut self.screens.fidelity;
        let next = screen.asked_at + FIDELITY_PACE;
        if !screen.status.busy() && !screen.settled && next <= now {
            screen.status.refresh();
        }
        if screen.status.due() {
            let turn = self.next_turn();
            let screen = &mut self.screens.fidelity;
            screen.asked_at = now;
            screen.status.asked(turn);
            self.read(
                Topic::FidelityStatus,
                turn,
                fidelity::STATUS_PATH.to_owned(),
            );
        }
        let screen = &self.screens.fidelity;
        // 作り物の答えは、間を置いて読み直さない。
        let asks_again =
            !screen.status.busy() && !screen.settled && matches!(self.session, Session::In(_));
        asks_again.then_some(screen.asked_at + FIDELITY_PACE)
    }

    /// 待ちの様子の答えを受ける。**おまけの 1 行なので、読めなくても、訳は出さない**（一覧の訳と、紛れる）。
    pub(in crate::app) fn tell_fidelity_status(
        &mut self,
        turn: u32,
        result: Result<String, Refusal>,
    ) {
        if !self.screens.fidelity.status.take(turn) {
            return;
        }
        match result {
            Ok(body) => {
                let read = fidelity::status(&body).ok().flatten();
                let screen = &mut self.screens.fidelity;
                screen.settled = read.is_none();
                screen.status.got = Some(read);
            }
            Err(Refusal::Status { status: 404, .. }) => {
                let screen = &mut self.screens.fidelity;
                screen.settled = true;
                screen.status.got = None;
            }
            // 届かない・502 など: 古い数を残さない。次の間で、また訊く。サインインが切れていれば、移る。
            Err(refusal) => {
                self.screens.fidelity.status.got = None;
                let _ = self.refusal_text(refusal);
            }
        }
    }
}
