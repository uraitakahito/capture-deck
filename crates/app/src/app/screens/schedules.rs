//! 定期実行の画面の様子と、殻とのつなぎ。
//!
//! 予定は、**画面を開いていなくても、間を置いて読む**（定期実行の帯と、タブの数のため。capture-workbench と同じ）。間は、
//! 待っている物（順番待ち・「いま撮る」の頼み・走っている回）が在れば 5 秒、無ければ 30 秒。読めなかった時は、訳を
//! 帯で言い（読めない事を、「何も起きていない」と取り違えない）、最後に読めた予定は、残す。
//!
//! 答えを、15 秒（[`schedules::PATIENCE`]）待っても来なければ、読めなかった事にして、いつもの間で訊き直す（server の
//! 中継は、capture-ledger の答えを、もっと長く待つ。待ち続けると、「予定を読めない」の帯も出ない）。
//!
//! サインインの設定が無い時（作り物のデータ）は、この画面を開いた時に、1 度だけ、作り物の予定を読む。
//!
//! 書く操作は、予定への操作 6 つ（いま撮る・止める・再開・固定し直す・消す・締める）と、予定を作る事（新しいクロールの
//! 画面の「定期にする」）。守る事は、例外の画面と同じ: 送るのは、サインインしている時だけ・答えを待つ間は、もう
//! 1 度送らない・消すと締めるは、確かめの窓を挟む（窓は、押した時の相手を持つ）。**どの頼みにも、二重を防ぐ鍵が無い**
//! ので、届いたか分からない時（届かない・5xx）は、そう言って、予定を読み直す（送り直す前に、確かめられる）。
use capture_deck_core::ledger;
use capture_deck_core::schedules::{self, Action, Schedule};
use capture_deck_core::screen::Screen;

use super::{Reading, Topic, Writing};
use crate::app::{App, Refusal, Session, Trouble};
use crate::text;
use crate::views::Tone;

/// 定期実行の様子。
#[derive(Default)]
pub struct Schedules {
    /// 予定の一覧。
    pub list: Reading<Vec<Schedule>>,
    /// 最後に訊いた時刻（起きてからの秒）。
    asked_at: Option<f64>,
    /// 書く操作（予定への操作・予定を作る）の様子。
    pub writes: Writes,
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

/// 確かめの窓が持つ相手（開いた時の予定の写し。後ろの一覧が読み直されても、相手を取り違えない）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirm {
    pub action: Action,
    /// 予定の id と、名。
    pub schedule: String,
    pub name: String,
    /// 締める相手のクロールの id の全体（締める時だけ）。
    pub crawl: Option<String>,
}

/// 予定を作る欄（新しいクロールの画面の「定期にする」）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub name: String,
    pub cron: String,
}

impl Default for Draft {
    /// 式の欄の初めの字は、見本の 1 つ目（毎日 04:00）。
    fn default() -> Self {
        Self {
            name: String::new(),
            cron: schedules::CRON_PRESETS[0].to_owned(),
        }
    }
}

/// 定期実行で、人がした事（view が立て、殻が受ける）。
#[derive(Default)]
pub struct Acts {
    /// 予定のボタンを押した（操作と、予定の id）。
    pub act: Option<(Action, String)>,
    /// 確かめの窓で、送ると答えた・やめると答えた。
    pub confirmed: bool,
    pub cancelled: bool,
    /// 「定期にする」を押した。
    pub create: bool,
}

/// 定期実行の、書く操作の様子。画面を離れても、持つ。
#[derive(Default)]
pub struct Writes {
    /// 予定への操作の頼み（同時に 1 つ）と、送った操作。
    pub acting: Writing,
    acted: Option<Action>,
    /// 確かめの窓（開いていれば、相手を持つ）。
    pub confirm: Option<Confirm>,
    /// 予定を作る欄と、その頼み。
    pub draft: Draft,
    pub creating: Writing,
    pub acts: Acts,
}

impl App {
    /// 定期実行で、人がした事を行う（描いた後に呼ぶ）。何かしたかを返す。
    pub(in crate::app) fn act_schedules(&mut self) -> bool {
        let acts = std::mem::take(&mut self.screens.schedules.writes.acts);
        let did = acts.act.is_some() || acts.confirmed || acts.cancelled || acts.create;
        if let Some((action, id)) = acts.act {
            // 読めた一覧に在る予定だけを、相手にする。締める相手は、その時の一覧が言うクロール。
            let screen = &mut self.screens.schedules;
            let found = screen
                .rows()
                .iter()
                .find(|each| each.id == id)
                .map(|each| Confirm {
                    action,
                    schedule: each.id.clone(),
                    name: each.name.clone(),
                    crawl: each.closable_crawl().map(str::to_owned),
                });
            match found {
                // 戻せない操作・走っている物を止める操作は、確かめの窓を挟む（窓は、押した時の相手を持つ）。
                Some(confirm) if action.confirms() => screen.writes.confirm = Some(confirm),
                Some(confirm) => self.send_schedule_action(&confirm),
                None => {}
            }
        }
        if acts.cancelled {
            self.screens.schedules.writes.confirm = None;
        }
        // ほかの操作の答えを待つ間は、窓の操作も送れない。窓は、開いたまま残す（確かめた操作を、何も言わずに
        // 捨てない。窓の「送る」も、その間は押せない）。
        if acts.confirmed
            && !self.screens.schedules.writes.acting.busy()
            && let Some(confirm) = self.screens.schedules.writes.confirm.take()
        {
            self.send_schedule_action(&confirm);
        }
        if acts.create {
            self.create_schedule();
        }
        did
    }

    /// 予定への操作を、送る。**答えを待つ間は、送らない**。
    fn send_schedule_action(&mut self, confirm: &Confirm) {
        if self.screens.schedules.writes.acting.busy() {
            return;
        }
        let Some((target, body)) = confirm
            .action
            .request(&confirm.schedule, confirm.crawl.as_deref())
        else {
            return;
        };
        let turn = self.next_turn();
        let sent = self.write(Topic::ScheduleAct, turn, target, body);
        let said = (!sent).then(|| self.not_sent());
        let writes = &mut self.screens.schedules.writes;
        if sent {
            writes.acting.sent(turn);
            writes.acted = Some(confirm.action);
        } else {
            writes.acting.said = said;
        }
    }

    /// 書く頼みを断られた訳の字と、状態と本文（在れば）と、届いたか分からない断りか（届かない・5xx）。サインインが
    /// 切れていれば、サインインへ移る。
    fn schedule_refused(&mut self, refusal: Refusal) -> (String, Option<(u16, String)>, bool) {
        let lang = self.lang;
        match refusal {
            Refusal::Status { status, body } if !ledger::asks_login(&body) => {
                let said = match ledger::error_text(&body) {
                    Some(said) => format!("{status} — {said}"),
                    None => text::trouble(lang, &Trouble::Status(status)),
                };
                (said, Some((status, body)), status >= 500)
            }
            Refusal::Unreachable => (text::trouble(lang, &Trouble::Unreachable), None, true),
            other => (self.refusal_text(other), None, false),
        }
    }

    /// 予定への操作の答えを受ける。通っても、断られても、予定と、クロールの一覧を、読み直す（走る物が、変わる）。
    pub(in crate::app) fn tell_schedule_acted(
        &mut self,
        turn: u32,
        result: Result<String, Refusal>,
    ) {
        if !self.screens.schedules.writes.acting.take(turn) {
            return;
        }
        let lang = self.lang;
        let action = self.screens.schedules.writes.acted.take();
        let said = match result {
            // 締める頼みは、もう終わっているクロールにも、200 を返す（`closed: false`）。その時は、締めたと言わない。
            Ok(body)
                if action == Some(Action::Close) && schedules::closed(&body) == Some(false) =>
            {
                (Tone::Warn, text::schedule_not_closed(lang).to_owned())
            }
            Ok(_) => (Tone::Ok, text::schedule_done(lang, action).to_owned()),
            Err(refusal) => {
                let (said, _, unsure) = self.schedule_refused(refusal);
                // 鍵の無い頼みなので、届いたか分からない時は、そう言う（一覧は、下で読み直す）。
                let said = if unsure {
                    text::write_unsure(lang, &said)
                } else {
                    said
                };
                (Tone::Bad, said)
            }
        };
        let screen = &mut self.screens.schedules;
        screen.writes.acting.said = Some(said);
        screen.list.refresh();
        if matches!(self.session, Session::In(_)) && !self.crawls_waiting {
            self.ask_crawls();
        }
    }

    /// 今の欄の中身で、予定を作る。**送る前に検査しない**（cron も、頼みの中身も、capture-ledger が見て、文で答える）。
    /// 本文の頼みは、クロールを始める時と、同じ物。答えを待つ間・起点が無い時・始められない人は、送らない。
    fn create_schedule(&mut self) {
        let lang = self.lang;
        if self.screens.schedules.writes.creating.busy() || self.form.seed_list().is_empty() {
            return;
        }
        let said = if self.can_submit == Some(false) {
            Some((Tone::Bad, text::start_not_allowed(lang).to_owned()))
        } else if matches!(self.session, crate::app::Session::In(_)) && self.run_unread() {
            // 一覧を読めていないのに、このクロール専用の script を書いている: 予定に、狭い顔ぶれが残り続けるので、作らない。
            Some((Tone::Bad, text::run_unread(lang).to_owned()))
        } else {
            match self.start_of_form() {
                Err(mistake) => Some((Tone::Bad, text::form_mistake(lang, &mistake))),
                Ok(start) => {
                    let draft = &self.screens.schedules.writes.draft;
                    let body = schedules::create_body(&draft.name, &draft.cron, &start.body());
                    // 上限を越えた本文は、送らない（「クロールを始める」と同じ。server の門が、413 で断る大きさ）。
                    let too_large = body.as_ref().and_then(|body| {
                        let limit = self.write_limit.filter(|limit| body.len() > *limit)?;
                        Some(text::start_too_large(lang, body.len(), limit))
                    });
                    if let Some(said) = too_large {
                        self.screens.schedules.writes.creating.said = Some((Tone::Bad, said));
                        return;
                    }
                    let turn = self.next_turn();
                    let sent = body.is_some_and(|body| {
                        self.write(
                            Topic::ScheduleCreate,
                            turn,
                            schedules::LIST_PATH.to_owned(),
                            body,
                        )
                    });
                    if sent {
                        self.screens.schedules.writes.creating.sent(turn);
                        None
                    } else {
                        Some(self.not_sent())
                    }
                }
            }
        };
        if said.is_some() {
            self.screens.schedules.writes.creating.said = said;
        }
    }

    /// 予定を作る頼みの答えを受ける。作れたら、名の欄を空にして、予定を読み直す。
    pub(in crate::app) fn tell_schedule_created(
        &mut self,
        turn: u32,
        result: Result<String, Refusal>,
    ) {
        if !self.screens.schedules.writes.creating.take(turn) {
            return;
        }
        let lang = self.lang;
        let offset = self.calendar.offset;
        let said = match result {
            Ok(body) => {
                let next = schedules::created_next_run(&body)
                    .map(|at| capture_deck_core::archives::local_clock(at, offset(at)));
                let screen = &mut self.screens.schedules;
                screen.writes.draft.name.clear();
                screen.list.refresh();
                (Tone::Ok, text::schedule_created(lang, next.as_deref()))
            }
            Err(refusal) => {
                let (said, raw, unsure) = self.schedule_refused(refusal);
                let said = match raw {
                    Some((status, body)) => text::schedule_create_refused(
                        lang,
                        &schedules::create_refusal(status, &body),
                        &said,
                    ),
                    None => said,
                };
                if unsure {
                    // 届いたか分からない: 送り直す前に、予定の一覧で確かめられるように、読み直す。
                    self.screens.schedules.list.refresh();
                    (Tone::Bad, text::write_unsure(lang, &said))
                } else {
                    (Tone::Bad, said)
                }
            }
        };
        self.screens.schedules.writes.creating.said = Some(said);
    }

    /// 予定 `id` の、操作 `action` のボタンを押したのと同じ事をする（確かめる操作は、窓が開く）。
    pub fn act_on_schedule(&mut self, action: Action, id: &str) {
        self.screens.schedules.writes.acts.act = Some((action, id.to_owned()));
        self.act_schedules();
    }

    /// 定期実行の確かめの窓で、送る（`yes`）・やめる、と答えたのと同じ事をする。
    pub fn answer_schedule_confirm(&mut self, yes: bool) {
        let acts = &mut self.screens.schedules.writes.acts;
        acts.confirmed = yes;
        acts.cancelled = !yes;
        self.act_schedules();
    }

    /// 「定期にする」の欄に、名と式を書いて、押したのと同じ事をする。
    pub fn make_schedule(&mut self, name: &str, cron: &str) {
        let writes = &mut self.screens.schedules.writes;
        writes.draft = Draft {
            name: name.to_owned(),
            cron: cron.to_owned(),
        };
        writes.acts.create = true;
        self.act_schedules();
    }
}
