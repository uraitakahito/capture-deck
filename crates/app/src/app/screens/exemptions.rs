//! robots.txt の例外の画面の様子と、殻とのつなぎ。
//!
//! 訊くのは、この画面を開いた時だけ（行は、人が手で足す物。間を置いた読み直しは、しない。capture-workbench と同じ）。
//! 開くたびに、一覧（`GET /api/robots-exemptions`）と、名乗りの答え（`GET /api/me`。権限の出し分け）を読み直す。
//! 一覧を読めなかった時は、訳を 1 行で言い、最後に読めた表は、残す。
use capture_deck_core::exemptions::{self, Access, Me, Row};
use capture_deck_core::ledger;
use capture_deck_core::screen::Screen;

use super::{Reading, Topic};
use crate::app::{App, Refusal, Trouble};
use crate::text;

/// 例外の画面の様子。
#[derive(Default)]
pub struct Exemptions {
    /// URL が名指した番号（その行に、印を付ける）。
    pub spot: Option<String>,
    /// 行（状態の順に、並べ替えた物）。
    pub list: Reading<Vec<Row>>,
    /// capture-ledger に、例外の道が無い（古い capture-ledger）。登録の欄を出すかを決めるのに使う。
    pub no_route: bool,
    /// 権限での出し分け（名乗りの答えから）。
    pub access: Access,
    /// 名乗りの答えの読み（読めなかった訳を持つ）。
    pub me: Reading<()>,
    /// この画面が、名乗りの答えを、自分で訊いた事が在る。在れば、起きた時の答え（番号が無く、どちらが新しいかを
    /// 見分けられない）では、権限を書き替えない。
    asked_me: bool,
}

impl Exemptions {
    /// 画面を開く。開くたびに、一覧と、名乗りの答えを、読み直す。
    pub fn open(&mut self, spot: Option<String>) {
        self.spot = spot;
        self.list.refresh();
        self.me.refresh();
    }

    /// URL が名指した番号が、読めた一覧に無い（読めてから、言う）。
    pub fn missing(&self) -> Option<&str> {
        let spot = self.spot.as_deref()?;
        let rows = self.list.got.as_ref()?;
        (!self.list.busy() && self.list.said.is_none() && !rows.iter().any(|row| row.id == spot))
            .then_some(spot)
    }
}

impl App {
    /// 例外の画面を開いていて、読み直すと決まっていれば、訊く。
    pub(in crate::app) fn ask_exemptions(&mut self) {
        if !matches!(self.screen, Some(Screen::Exemptions(_))) {
            return;
        }
        if self.screens.exemptions.list.due() {
            let turn = self.next_turn();
            self.screens.exemptions.list.asked(turn);
            self.read(Topic::Exemptions, turn, exemptions::LIST_PATH.to_owned());
        }
        if self.screens.exemptions.me.due() {
            let turn = self.next_turn();
            let screen = &mut self.screens.exemptions;
            screen.me.asked(turn);
            screen.asked_me = true;
            self.read(Topic::ExemptionsMe, turn, exemptions::ME_PATH.to_owned());
        }
    }

    /// 例外の一覧の答えを受ける。
    pub(in crate::app) fn tell_exemptions(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.exemptions.list.take(turn) {
            return;
        }
        let lang = self.lang;
        let read = match result {
            Ok(body) => exemptions::list(&body)
                .map(exemptions::sorted)
                .map_err(|unreadable| {
                    (
                        false,
                        text::trouble(lang, &Trouble::Unreadable(unreadable.0)),
                    )
                }),
            Err(Refusal::Status { status, body }) if !ledger::asks_login(&body) => {
                let no_route = exemptions::no_route(status, &body);
                Err((no_route, text::exemptions_refused(lang, status, &body)))
            }
            Err(refusal) => Err((false, self.refusal_text(refusal))),
        };
        let screen = &mut self.screens.exemptions;
        match read {
            Ok(rows) => {
                screen.list.got = Some(rows);
                screen.list.said = None;
                screen.no_route = false;
            }
            // 読めなかった: 最後に読めた表は、残す。
            Err((no_route, said)) => {
                screen.list.said = Some(said);
                screen.no_route = no_route;
            }
        }
    }

    /// 例外の画面が訊いた、名乗りの答えを受ける。サインインが切れていれば、サインインへ移る。
    pub(in crate::app) fn tell_exemptions_me(
        &mut self,
        turn: u32,
        result: Result<String, Refusal>,
    ) {
        if !self.screens.exemptions.me.take(turn) {
            return;
        }
        self.learn_exemptions_access(&result);
        if matches!(&result, Err(Refusal::Status { body, .. }) if ledger::asks_login(body)) {
            self.sign_in_again();
        }
    }

    /// 起きた時の名乗りの答え（番号の無い頼み）から、例外の権限を決める。**この画面が、自分で訊いた後は、使わない**:
    /// 番号が無いので、画面の答えより古いかを見分けられず、後から届いた古い答えで、新しい権限を書き替えてしまう。
    pub(in crate::app) fn learn_startup_access(&mut self, result: &Result<String, Refusal>) {
        if !self.screens.exemptions.asked_me {
            self.learn_exemptions_access(result);
        }
    }

    /// 名乗りの答えから、例外の権限を決める。
    ///
    /// 読めなかった時（断り・届かない・JSON の object でない本文）は、権限が無いとは言わずに、訳を 1 行で言う。
    /// サインインへ移れと言う断りの間は、まだ、何も言わない。
    fn learn_exemptions_access(&mut self, result: &Result<String, Refusal>) {
        let lang = self.lang;
        let (access, said) = match result {
            Ok(body) => {
                let access = exemptions::access(Me::Read(body));
                // 通った答えなのに、読めなかった（JSON の object でない）。
                let unreadable = access.note == Some(exemptions::Note::MeFailed);
                let said =
                    unreadable.then(|| text::trouble(lang, &Trouble::Unreadable("me".to_owned())));
                (access, said)
            }
            Err(Refusal::Status { body, .. }) if ledger::asks_login(body) => {
                (exemptions::access(Me::Pending), None)
            }
            Err(Refusal::Status { status, body }) => (
                exemptions::access(Me::Failed),
                Some(text::refused_plain(lang, *status, body)),
            ),
            Err(Refusal::Unreachable) => (
                exemptions::access(Me::Failed),
                Some(text::trouble(lang, &Trouble::Unreachable)),
            ),
        };
        let screen = &mut self.screens.exemptions;
        screen.access = access;
        screen.me.said = said;
    }
}
