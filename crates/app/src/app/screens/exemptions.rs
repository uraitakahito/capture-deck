//! robots.txt の例外の画面の様子と、殻とのつなぎ。
//!
//! 訊くのは、この画面を開いた時だけ（行は、人が手で足す物。間を置いた読み直しは、しない。capture-workbench と同じ）。
//! 開くたびに、一覧（`GET /api/robots-exemptions`）と、名乗りの答え（`GET /api/me`。権限の出し分け）を読み直す。
//! 一覧を読めなかった時は、訳を 1 行で言い、最後に読めた表は、残す。
//!
//! 書く操作は 2 つ（登録・取り消し）。**送る前に検査しない**（字の決まりも、編集できるかも、capture-ledger が見て、
//! 文で答える。欄とボタンを出すのは、編集できる組織が在る時だけだが、それは、押せない物を隠すだけ）。守る事:
//!
//! - 送るのは、サインインしている時だけ（作り物のデータでは、送らない）。
//! - 答えを待つ間は、同じ頼みを、もう 1 度送らない（待っている事は、画面を離れても、持つ）。
//! - 取り消しは、確かめの窓を挟む。窓は、押した時の行を写して持ち、後ろの一覧が読み直されても、相手を替えない。
//! - 鍵（`Idempotency-Key`）の無い頼みなので、届いたか分からない時（届かない・5xx）は、そう言って、一覧を読み直す
//!   （送り直す前に、もう入っていないかを、見られる）。
use capture_deck_core::exemptions::{self, Access, Fields, Me, Row};
use capture_deck_core::ledger;
use capture_deck_core::screen::Screen;

use super::{Reading, Topic, Writing};
use crate::app::{App, Refusal, Session, Trouble};
use crate::text;
use crate::views::Tone;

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
    /// 書く操作（登録・取り消し）の様子。画面を離れても、持つ。
    pub writes: Writes,
}

impl Exemptions {
    /// 画面を開く。開くたびに、一覧と、名乗りの答えを、読み直す。
    pub fn open(&mut self, spot: Option<String>) {
        self.spot = spot;
        self.list.refresh();
        self.me.refresh();
        self.writes.expiry_offered = false;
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

/// 確かめの窓が持つ相手（開いた時の行の写し。後ろの一覧が読み直されても、相手を取り違えない）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirm {
    pub number: String,
    pub org: String,
    pub host: String,
    pub path_pattern: String,
}

/// 例外の画面で、人がした事（view が立て、殻が受ける）。
#[derive(Default)]
pub struct Acts {
    /// 「登録する」を押した。
    pub register: bool,
    /// 行の「取り消す」を押した（その行の番号）。
    pub ask_revoke: Option<String>,
    /// 確かめの窓で、取り消しを送ると答えた・やめると答えた。
    pub confirmed: bool,
    pub cancelled: bool,
}

/// 例外の、書く操作の様子（登録の欄・取り消しの確かめ・送った頼み）。
#[derive(Default)]
pub struct Writes {
    /// 登録の欄。
    pub fields: Fields,
    /// 登録の頼みと、capture-ledger が名指した欄（その欄の下に、訳を出す）。
    pub registering: Writing,
    pub refused_field: Option<String>,
    /// 取り消しの確かめの窓（開いていれば、相手を持つ）と、取り消しの頼み。
    pub confirm: Option<Confirm>,
    pub revoking: Writing,
    /// 登録の欄で選べる組織と、期限の日の範囲（いちばん早い日・既定の日・いちばん遅い日。今の時刻が分かれば）。
    pub orgs: Vec<String>,
    pub days: Option<(String, String, String)>,
    /// 期限の欄に、既定の日を、もう入れたか（画面を開くたびに、偽に戻す）。入れるのは、開いた時の 1 度だけ:
    /// 描くたびに入れると、欄を空にして打ち直す人の手を、その場で戻してしまう。
    expiry_offered: bool,
    pub acts: Acts,
}

impl App {
    /// 登録の欄を、今の権限と時刻に合わせる（画面を開いている間、描くたびに呼ぶ）: 選べる組織（欄の組織が、選べる
    /// 組織に無ければ、頭の組織）と、期限の日の範囲。期限の欄が空なら、既定の日（30 日後）を入れるが、それは、画面を
    /// 開いた後の 1 度だけ（今の時刻が、まだ分からなければ、分かった時に）。capture-workbench も、欄を組み直す時に
    /// だけ入れる。
    fn sync_exemption_fields(&mut self) {
        let groups: &[String] = match &self.session {
            Session::In(who) => &who.groups,
            _ => &[],
        };
        let screen = &mut self.screens.exemptions;
        let orgs = screen.access.form_orgs(groups);
        let writes = &mut screen.writes;
        if writes.orgs != orgs {
            writes.orgs = orgs.to_vec();
        }
        if !writes.orgs.contains(&writes.fields.org) {
            writes.fields.org = writes.orgs.first().cloned().unwrap_or_default();
        }
        writes.days = self
            .wall_ms
            .map(|now| exemptions::expiry_days(now, (self.calendar.offset)(now)));
        if !writes.expiry_offered
            && let Some((_, default, _)) = &writes.days
        {
            writes.expiry_offered = true;
            if writes.fields.expires.is_empty() {
                writes.fields.expires.clone_from(default);
            }
        }
    }

    /// 登録の欄に `fields` を書いて、「登録する」を押したのと同じ事をする。
    pub fn register_exemption_with(&mut self, fields: Fields) {
        let writes = &mut self.screens.exemptions.writes;
        writes.fields = fields;
        writes.acts.register = true;
        self.act_exemptions();
    }

    /// 番号 `number` の行の「取り消す」を押したのと同じ事をする（確かめの窓が開く）。
    pub fn ask_revoke_exemption(&mut self, number: &str) {
        self.screens.exemptions.writes.acts.ask_revoke = Some(number.to_owned());
        self.act_exemptions();
    }

    /// 確かめの窓で、取り消しを送る（`yes`）・やめる、と答えたのと同じ事をする。
    pub fn answer_revoke_exemption(&mut self, yes: bool) {
        let acts = &mut self.screens.exemptions.writes.acts;
        acts.confirmed = yes;
        acts.cancelled = !yes;
        self.act_exemptions();
    }

    /// 例外の画面で、人がした事を行う（描いた後に呼ぶ）。何かしたかを返す。
    pub(in crate::app) fn act_exemptions(&mut self) -> bool {
        if matches!(self.screen, Some(Screen::Exemptions(_))) {
            self.sync_exemption_fields();
        }
        let acts = std::mem::take(&mut self.screens.exemptions.writes.acts);
        let did = acts.register || acts.ask_revoke.is_some() || acts.confirmed || acts.cancelled;
        if acts.register {
            self.register_exemption();
        }
        if let Some(number) = acts.ask_revoke {
            // 窓は、押した時の行を、写して持つ。出すのは、取り消してよい行だけ（押せない行の番号は、受けない）。
            let screen = &mut self.screens.exemptions;
            let row = screen.list.got.as_ref().and_then(|rows| {
                rows.iter()
                    .find(|row| row.id == number && screen.access.may_revoke(row))
            });
            screen.writes.confirm = row.map(|row| Confirm {
                number: row.id.clone(),
                org: row.org.clone(),
                host: row.host.clone(),
                path_pattern: row.path_pattern.clone(),
            });
        }
        if acts.cancelled {
            self.screens.exemptions.writes.confirm = None;
        }
        if acts.confirmed {
            self.revoke_exemption();
        }
        did
    }

    /// 書く頼みを送らなかった訳（[`App::write`] が、送らなかった時に言う）: サインインの設定が無い（作り物のデータ）か、
    /// server の様子が、まだ分からない・訊けなかった。様子が分からない間は、「作り物」とも「サインインしていない」
    /// とも言い切らない。
    pub(in crate::app) fn not_sent(&self) -> (Tone, String) {
        let text = if matches!(self.session, Session::Off) {
            text::write_sample(self.lang)
        } else {
            text::write_unknown(self.lang)
        };
        (Tone::Warn, text.to_owned())
    }

    /// 登録を頼む。**答えを待つ間は、送らない**。送る前に検査しない（字の決まりは、capture-ledger が、欄を名指して
    /// 言う）。書ける組織が無い人・道の無い capture-ledger では、送らない。
    fn register_exemption(&mut self) {
        let screen = &self.screens.exemptions;
        if screen.writes.registering.busy() || !screen.access.writes() || screen.no_route {
            return;
        }
        let midnight = self.calendar.midnight;
        let body = exemptions::body(&screen.writes.fields, |day| midnight(day, 1));
        let turn = self.next_turn();
        let sent = self.write(
            Topic::ExemptionRegister,
            turn,
            exemptions::LIST_PATH.to_owned(),
            body,
        );
        let said = (!sent).then(|| self.not_sent());
        let writes = &mut self.screens.exemptions.writes;
        writes.refused_field = None;
        if sent {
            writes.registering.sent(turn);
        } else {
            writes.registering.said = said;
        }
    }

    /// 確かめの窓の相手の取り消しを、頼む。**答えを待つ間は、送らない**。窓を開いた後に、権限か、行の様子が変わって
    /// いたら（名乗りの答え・一覧が読み直された）、送らずに、そう言う: 今の一覧に、その番号の行が在れば、その行で、
    /// 無ければ、窓の持つ組織で、見直す。
    fn revoke_exemption(&mut self) {
        let lang = self.lang;
        let screen = &mut self.screens.exemptions;
        let Some(confirm) = screen.writes.confirm.take() else {
            return;
        };
        if screen.writes.revoking.busy() || !exemptions::is_number(&confirm.number) {
            return;
        }
        let row = screen
            .list
            .got
            .as_ref()
            .and_then(|rows| rows.iter().find(|row| row.id == confirm.number));
        let may = match row {
            Some(row) => screen.access.may_revoke(row),
            None => screen.access.may_edit(&confirm.org),
        };
        if !may {
            let said = text::revoke_no_longer(lang, &confirm.number);
            screen.writes.revoking.said = Some((Tone::Warn, said));
            return;
        }
        let turn = self.next_turn();
        let target = exemptions::revoke_path(&confirm.number);
        let sent = self.write(Topic::ExemptionRevoke, turn, target, "{}".to_owned());
        let said = (!sent).then(|| self.not_sent());
        let revoking = &mut self.screens.exemptions.writes.revoking;
        if sent {
            revoking.sent(turn);
        } else {
            revoking.said = said;
        }
    }

    /// 書く頼みを断られた訳の字と、届いたか分からない断りか（届かない・5xx。鍵の無い頼みなので、送り直す前に、
    /// 一覧を読み直す）。サインインが切れていれば、サインインへ移る。
    fn write_refused(&mut self, refusal: Refusal) -> (String, exemptions::Refused, bool) {
        match refusal {
            Refusal::Status { status, body } if !ledger::asks_login(&body) => {
                let named = exemptions::refused(&body);
                let said = text::exemptions_refused(self.lang, status, &body);
                let said = match (&named.number, &named.user_agent) {
                    (Some(number), _) => {
                        format!("{said}: {}", text::exemption_ref(self.lang, number))
                    }
                    (None, Some(user_agent)) => format!("{said}: {user_agent}"),
                    (None, None) => said,
                };
                // 権限を決められなかった 503 は、capture-ledger が、何もせずに断った物（届いたかは、分かっている）。
                let unsure = status >= 500 && exemptions::Undecided::of_refusal(&body).is_none();
                (said, named, unsure)
            }
            Refusal::Unreachable => (
                text::trouble(self.lang, &Trouble::Unreachable),
                exemptions::Refused::default(),
                true,
            ),
            other => (
                self.refusal_text(other),
                exemptions::Refused::default(),
                false,
            ),
        }
    }

    /// 登録の答えを受ける。通ったら、行ごとに変わる欄（ホスト・理由）を空にして、一覧を読み直す。
    pub(in crate::app) fn tell_exemption_registered(
        &mut self,
        turn: u32,
        result: Result<String, Refusal>,
    ) {
        if !self.screens.exemptions.writes.registering.take(turn) {
            return;
        }
        let lang = self.lang;
        match result {
            Ok(body) => {
                let number = exemptions::registered(&body);
                let screen = &mut self.screens.exemptions;
                screen.writes.registering.said = Some((
                    Tone::Ok,
                    text::exemption_registered(lang, number.as_deref()),
                ));
                screen.writes.refused_field = None;
                // 同じ行を 2 度送らないように、行ごとに変わる欄だけ、空にする。
                screen.writes.fields.host.clear();
                screen.writes.fields.reason.clear();
                screen.list.refresh();
            }
            Err(refusal) => {
                let (said, named, unsure) = self.write_refused(refusal);
                let screen = &mut self.screens.exemptions;
                let said = if unsure {
                    // 届いたか分からない: 送り直す前に、一覧で確かめられるように、読み直す。
                    screen.list.refresh();
                    text::write_unsure(lang, &said)
                } else {
                    said
                };
                screen.writes.registering.said = Some((Tone::Bad, said));
                screen.writes.refused_field = named.field;
            }
        }
    }

    /// 取り消しの答えを受ける。通っても、断られても、一覧を読み直す。
    pub(in crate::app) fn tell_exemption_revoked(
        &mut self,
        turn: u32,
        result: Result<String, Refusal>,
    ) {
        if !self.screens.exemptions.writes.revoking.take(turn) {
            return;
        }
        let lang = self.lang;
        let said = match result {
            Ok(_) => (Tone::Ok, text::exemption_revoke_done(lang).to_owned()),
            Err(refusal) => {
                let (said, _, unsure) = self.write_refused(refusal);
                let said = if unsure {
                    text::write_unsure(lang, &said)
                } else {
                    said
                };
                (Tone::Bad, said)
            }
        };
        let screen = &mut self.screens.exemptions;
        screen.writes.revoking.said = Some(said);
        screen.list.refresh();
    }
}
