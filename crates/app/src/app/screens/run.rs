//! 表の「新しいクロール」の、走らせるもの（capture scripts）の欄の様子と、殻とのつなぎ。
//!
//! 読むのは 2 つ: 登録済みの capture scripts の一覧（画面を開くたび）と、「欄に戻す」の時の、このクロール専用の script の
//! TypeScript（`GET /api/crawls/<id>/inline/<名前>`）。
//!
//! 書く頼みは 1 つ: 書きかけの TypeScript の確かめ（`POST /api/capture-scripts/check`。capture-ledger は、行を立てない）。
//! **欄が止まってから、訊く**（[`run::SETTLE`] 秒）。走らせるのは 1 本だけで、訊いた後に欄が替わっていれば、答えを捨てて、
//! 訊き直す（行き先が同じで、本文だけが替わる頼みなので、送った本文と、今の欄を、比べる）。
//!
//! 欄に TypeScript を入れる道は 3 つ: 人が書く・Capture scripts の画面の「下敷きにする」・クロールの詳細の「欄に戻す」。
//! 後の 2 つは、欄を埋めてから、「新しいクロール」へ移る。**起点と、capture scripts の選びは、触らない**（下敷きにした
//! 元の capture script だけ、外す: 両方走ると、2 回走る）。
use capture_deck_core::command::{FormMistake, Start};
use capture_deck_core::ledger;
use capture_deck_core::reading::{self, Listed};
use capture_deck_core::run::{self, Checked, Inline, Item, Kind, Run, Size};
use capture_deck_core::screen::Screen;

use super::{Reading, Topic};
use crate::app::{App, Refusal, Session, Trouble};
use crate::text;
use crate::views::Tone;

/// 「欄に戻す」で、読んでいる物。
struct Back {
    name: String,
    hidden: bool,
    target: String,
}

/// 「欄に戻す」を押したが、欄に書きかけが在るので、置き換えるかを訊いている物。
pub struct BackAsk {
    pub crawl: String,
    pub name: String,
    hidden: bool,
    /// 欄の、書きかけの行の数。
    pub lines: usize,
}

/// 「走らせるもの」の欄の様子。
#[derive(Default)]
pub struct RunForm {
    /// 欄（選び・走る順・このクロール専用の script・変数の値）。
    pub run: Run,
    /// 登録済みの capture scripts の一覧。
    pub catalogue: Reading<Vec<Listed>>,
    /// 書きかけの確かめの答え（宣言と、欄が出ない訳）。訊けなかった・読めなかった訳。
    pub checked: Checked,
    pub check_said: Option<String>,
    /// 確かめる本文（欄が替わったら、待ち直す）と、訊く時刻。
    check_for: Option<String>,
    check_due: Option<f64>,
    /// 送った確かめの、番号と本文（走らせるのは、1 本だけ）。
    check_sent: Option<(u32, String)>,
    /// 「欄に戻す」の読みと、読んでいる物。
    back: Reading<()>,
    back_of: Option<Back>,
    /// 欄の上の 1 行（下敷きにした・欄に戻せない）。
    pub said: Option<(Tone, String)>,
    /// 欄を開く（下敷きにした・欄に戻した直後の 1 度。view が、開いてから、下ろす）。
    pub unfold: bool,
    /// 一覧を「読み直す」を押した（view が立て、殻が受ける）。
    pub reload: bool,
}

impl RunForm {
    /// 「新しいクロール」を開く。一覧は、開くたびに読み直す（前に読めた物は、答えが届くまで、出したまま）。
    pub fn open(&mut self) {
        self.catalogue.refresh();
    }

    /// 読めた一覧（まだなら、空）。
    pub fn scripts(&self) -> &[Listed] {
        self.catalogue.got.as_deref().unwrap_or_default()
    }

    /// 書きかけの確かめを、これから訊く・答えを待っている。
    pub fn checking(&self) -> bool {
        self.check_due.is_some() || self.check_sent.is_some()
    }

    /// 「欄に戻す」の TypeScript を、読んでいる。
    pub fn putting_back(&self) -> bool {
        self.back.busy()
    }
}

impl App {
    /// 今の欄の、送る `scripts` と `variables`。
    fn run_parts(&self) -> (Option<Vec<Item>>, Vec<(String, String)>) {
        let pane = &self.screens.run;
        let hosts = run::seed_hosts(&self.form.seeds);
        let scripts = pane.scripts();
        let declared = pane
            .run
            .declared(scripts, &hosts, &pane.checked.params, Kind::Variable);
        (
            pane.run.scripts_of(scripts, &hosts),
            pane.run.variables(&declared),
        )
    }

    /// 登録済みの capture scripts の一覧を、読めていない（まだ・読めなかった）のに、このクロール専用の script を
    /// 書いているか。**その間は、始めさせない**（「定期にする」も）: 送る `scripts` は、読めた一覧から組むので、一覧が
    /// 無いまま送ると、書いた 1 本だけの並びになり、既定の capture scripts（起点に合うサイト用の物も）が、黙って外れる。
    /// 書いていなければ、`scripts` を送らないので（capture-ledger が、既定を選ぶ）、止めない。
    pub(in crate::app) fn run_unread(&self) -> bool {
        let pane = &self.screens.run;
        pane.run.inline.written() && (pane.catalogue.got.is_none() || pane.catalogue.said.is_some())
    }

    /// 表の「新しいクロール」の欄から、クロールを始める要求の中身（基本の欄に、走らせるものと、変数を足した物）。
    /// 「クロールを始める」と「定期にする」が、同じ物を送る。
    pub(in crate::app) fn start_of_form(&self) -> Result<Start, FormMistake> {
        let mut start = self.form.start()?;
        (start.scripts, start.variables) = self.run_parts();
        Ok(start)
    }

    /// 欄の下の 1 行（TypeScript の行の数・送る本文の大きさ・上限に対する割合）。基本の欄が読めない時（起点が無い・
    /// 数でない字）も、読める分で数える。
    pub(in crate::app) fn start_size(&self) -> Size {
        let start = self.start_of_form().unwrap_or_else(|_| {
            let (scripts, variables) = self.run_parts();
            Start {
                seeds: self.form.seed_list(),
                max_depth: None,
                max_pages: None,
                rules: None,
                user_agent: None,
                scripts,
                variables,
                record_random: self.form.record_random,
            }
        });
        run::size_of(
            &self.screens.run.run.inline.source,
            start.body().len(),
            self.write_limit,
        )
    }

    /// 「走らせるもの」の欄の読みと、書きかけの確かめを、進める。答えは、次に起きる時刻（確かめを訊く時）。
    pub(in crate::app) fn ask_run(&mut self) -> Option<f64> {
        if self.screen == Some(Screen::Start) && self.screens.run.catalogue.due() {
            let turn = self.next_turn();
            self.screens.run.catalogue.asked(turn);
            self.read(Topic::RunScripts, turn, reading::LIST_PATH.to_owned());
        }
        if self.screens.run.back.due() {
            match self
                .screens
                .run
                .back_of
                .as_ref()
                .map(|back| back.target.clone())
            {
                Some(target) => {
                    let turn = self.next_turn();
                    self.screens.run.back.asked(turn);
                    self.read(Topic::RunBack, turn, target);
                }
                None => self.screens.run.back.clear(),
            }
        }
        self.sync_run_check();
        let now = self.now;
        let pane = &mut self.screens.run;
        // 答えを待っている間は、次を送らない（答えが届いた回の時計が、送る）。
        if pane.check_sent.is_some() {
            return None;
        }
        match (pane.check_due, pane.check_for.clone()) {
            (Some(due), Some(body)) if due <= now => {
                pane.check_due = None;
                let turn = self.next_turn();
                let target = run::CHECK_PATH.to_owned();
                if self.write(Topic::RunCheck, turn, target, body.clone()) {
                    self.screens.run.check_sent = Some((turn, body));
                }
                None
            }
            (due, _) => due,
        }
    }

    /// このクロール専用の script の欄と、書きかけの確かめの様子を合わせる: 欄が替わっていたら、確かめを頼む時を、
    /// 決め直す（欄を消したら、前の答えも消す）。頼む時が替わったかを返す。
    ///
    /// 時計（[`App::ask_run`]）のほかに、**欄を描いた直後にも呼ぶ**: 描く回は、時計を先に進めてから、欄を描くので、
    /// その回に書いた字は、次の回まで、時計に見えない。描いた直後に時を決めて、描き直しを頼まないと、書き終えて
    /// 手を止めた人には、確かめが、いつまでも始まらない。
    pub(in crate::app) fn sync_run_check(&mut self) -> bool {
        // 書きかけの確かめは、サインインしている時だけ（作り物のデータでは、訊く先が無い）。
        let live = matches!(self.session, Session::In(_));
        let now = self.now;
        let pane = &mut self.screens.run;
        let current = pane.run.inline.check_body().filter(|_| live);
        if current == pane.check_for {
            return false;
        }
        match &current {
            // 欄を消した: 消した TypeScript の答えを、残さない。
            None => {
                pane.check_due = None;
                pane.checked = Checked::default();
                pane.check_said = None;
            }
            Some(_) => pane.check_due = Some(now + run::SETTLE),
        }
        pane.check_for = current;
        true
    }

    /// 断りの答えを、字にする（状態の数と、capture-ledger の言った訳）。
    fn run_refused(&mut self, refusal: Refusal) -> String {
        match refusal {
            Refusal::Status { status, body } if !ledger::asks_login(&body) => {
                match ledger::error_text(&body) {
                    Some(said) => format!("{status} — {said}"),
                    None => text::trouble(self.lang, &Trouble::Status(status)),
                }
            }
            refusal => self.refusal_text(refusal),
        }
    }

    /// 登録済みの capture scripts の一覧の答えを受ける。
    pub(in crate::app) fn tell_run_scripts(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.run.catalogue.take(turn) {
            return;
        }
        let read = match result {
            Ok(body) => reading::list(&body)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            // 古い capture-ledger は、始められない人に、404（句は `not found`）を返した。空の一覧に読む。
            Err(Refusal::Status { status: 404, body })
                if ledger::error_text(&body).as_deref() == Some("not found") =>
            {
                Ok(Vec::new())
            }
            Err(refusal) => Err(self.run_refused(refusal)),
        };
        let catalogue = &mut self.screens.run.catalogue;
        match read {
            Ok(list) => {
                catalogue.got = Some(list);
                catalogue.said = None;
            }
            Err(said) => catalogue.said = Some(said),
        }
    }

    /// 書きかけの確かめの答えを受ける。訊いた後に、欄が替わっていれば、答えは、前の TypeScript の物なので、捨てる
    /// （今の欄の確かめは、次の回の時計が、送る）。
    pub(in crate::app) fn tell_run_check(&mut self, turn: u32, result: Result<String, Refusal>) {
        let pane = &mut self.screens.run;
        let Some((_, sent)) = pane.check_sent.take_if(|(waiting, _)| *waiting == turn) else {
            return;
        };
        if pane.check_for.as_deref() != Some(sent.as_str()) {
            return;
        }
        let read = match result {
            Ok(body) => run::checked(&body)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            Err(refusal) => Err(self.run_refused(refusal)),
        };
        let pane = &mut self.screens.run;
        match read {
            Ok(checked) => {
                pane.checked = checked;
                pane.check_said = None;
            }
            Err(said) => {
                pane.checked = Checked::default();
                pane.check_said = Some(said);
            }
        }
    }

    /// クロール `crawl` の、このクロール専用の script `name` を、欄に戻す: TypeScript を読んでから、欄に入れて、「新しい
    /// クロール」へ移る（直して、撮り直すため）。`hidden` は、元のクロールが、中身をアーカイブに残さなかったか（戻し
    /// 忘れると、撮り直したアーカイブに、中身が残る）。
    ///
    /// **書きかけを、黙って消さない**: 欄が空でなければ、置き換えるかを訊く（[`App::answer_put_back`] が、答えを受ける）。
    pub fn put_back(&mut self, crawl: &str, name: &str, hidden: bool) {
        let inline = &self.screens.run.run.inline;
        if inline.written() {
            self.back_said = None;
            self.back_ask = Some(BackAsk {
                crawl: crawl.to_owned(),
                name: name.to_owned(),
                hidden,
                lines: inline.source.split('\n').count(),
            });
            return;
        }
        self.put_back_now(crawl, name, hidden);
    }

    /// 「欄に戻す」の、置き換えるかの問いに、答える（`replace` なら、TypeScript を読んで、欄を置き換える）。
    pub fn answer_put_back(&mut self, replace: bool) {
        let Some(ask) = self.back_ask.take() else {
            return;
        };
        if replace {
            self.put_back_now(&ask.crawl, &ask.name, ask.hidden);
        }
    }

    fn put_back_now(&mut self, crawl: &str, name: &str, hidden: bool) {
        let Some(target) = run::inline_path(crawl, name) else {
            return;
        };
        let pane = &mut self.screens.run;
        pane.back.clear();
        pane.back.refresh();
        pane.back_of = Some(Back {
            name: name.to_owned(),
            hidden,
            target,
        });
        self.back_said = None;
    }

    /// 「欄に戻す」の TypeScript の答えを受ける。
    pub(in crate::app) fn tell_run_back(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.run.back.take(turn) {
            return;
        }
        let Some(back) = self.screens.run.back_of.take() else {
            return;
        };
        let read = match result {
            Ok(body) => run::inline_back(&body)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            Err(refusal) => Err(self.run_refused(refusal)),
        };
        match read {
            Ok((preload, source)) => {
                self.fill_inline(Inline {
                    name: back.name,
                    preload,
                    source,
                    hidden: back.hidden,
                });
            }
            Err(said) => self.back_said = Some(said),
        }
    }

    /// このクロール専用の script の欄に `inline` を入れて、「新しいクロール」へ移る。前の知らせは、消す（入れた
    /// TypeScript の物ではない）。
    pub(in crate::app) fn fill_inline(&mut self, inline: Inline) {
        let pane = &mut self.screens.run;
        pane.run.inline = inline;
        pane.said = None;
        pane.unfold = true;
        self.prompt.said = None;
        if self.screen != Some(Screen::Start) {
            self.go(Screen::Start);
        }
    }

    /// Capture scripts の画面で開いている 1 つのバージョンを、このクロール専用の script の下敷きにする。**書きかけを、黙って消さ
    /// ない**: 欄が空でなければ、置き換えるかを訊く（`replace` は、「置き換える」を押した時だけ、真）。
    pub fn put_template(&mut self, replace: bool) {
        let lang = self.lang;
        let doc = self.screens.scripts.doc.got.as_ref();
        let Some((id, doc)) = doc.and_then(|doc| Some((doc.id.clone()?, doc))) else {
            return;
        };
        let inline = &self.screens.run.run.inline;
        if !replace && inline.written() {
            let lines = inline.source.split('\n').count();
            self.screens.scripts.replace_ask = Some(lines);
            return;
        }
        self.screens.scripts.replace_ask = None;
        let name = run::template_name(&inline.name, &id);
        let (source, changed) = run::as_template(&doc.source, &id, &name);
        let said = text::run_template(lang, (&id, doc.version), &changed, &name, doc);
        let filled = Inline {
            preload: doc.phase.as_deref() == Some("preload"),
            source,
            // 隠すバージョンの写しなら、入れる。残すバージョンの写しでは、書き手が先に入れた選びを、消さない。
            hidden: inline.hidden || doc.hidden,
            name,
        };
        // 元を外す（両方走ると、2 回走る）。
        self.screens.run.run.chosen.insert(id, false);
        self.fill_inline(filled);
        self.screens.run.said = Some((Tone::Plain, said));
    }

    /// 「走らせるもの」の欄（選び・走る順・このクロール専用の script・変数の値）に、`run` を書いたのと同じ事をする。
    pub fn fill_run(&mut self, run: Run) {
        self.screens.run.run = run;
    }

    /// 「走らせるもの」の欄の、今の中身。
    pub fn run_form(&self) -> &Run {
        &self.screens.run.run
    }

    /// 「走らせるもの」の欄で、人がした事を行う（描いた後に呼ぶ）。何かしたかを返す。
    pub(in crate::app) fn act_run(&mut self) -> bool {
        let pane = &mut self.screens.run;
        if !std::mem::take(&mut pane.reload) {
            return false;
        }
        pane.catalogue.refresh();
        true
    }
}
