//! クロールの詳細の、型の誤りと、直し方の様子と、殻とのつなぎ。
//!
//! 読むのは 1 つ: 型の検査で落ちたクロールの、取り直した型の誤り（`GET /api/crawls/<id>/diagnostics`。Claude は、
//! 呼ばない）。**取り直せた答えは、使い回す**（行に固定した組み合わせは、変わらない）。取り直せなかった時は、クロール
//! の画面を開き直した時に、もう 1 度訊く。
//!
//! 書く頼みは 1 つ: このクロール専用の script の直し方を、Claude に訊く（`POST …/inline/<名前>/fix`。本文は `{}`）。
//! **押した時だけ、Claude を呼ぶ**。答えを待つ間は、もう 1 度押しても、2 つ目を送らない（待っている事は、画面を離れて
//! も、持つ）。capture-ledger が返すのは、型の検査に通った直しだけで、理由・差分・回数と費用を出し、「直したバージョンを欄に
//! 戻す」で、新しいクロールの欄へ渡す。
use capture_deck_core::fix::{self, Diagnosis, Fixed};
use capture_deck_core::history;
use capture_deck_core::ledger;
use capture_deck_core::run::Inline;
use capture_deck_core::screen::Screen;

use super::{Reading, Topic, Writing};
use crate::app::{App, Refusal, Trouble};
use crate::text;
use crate::views::Tone;

/// 直し方を訊いた答え。
pub enum Answer {
    /// 型の検査に通った直し。
    Fixed(Fixed),
    /// 断り（調子・1 行・断った案の訳）。
    Refused {
        tone: Tone,
        said: String,
        refusals: Vec<String>,
    },
}

/// 型の誤りと、直し方の様子。
#[derive(Default)]
pub struct Fixing {
    /// 型の誤りを取り直した（取り直している）クロールの id。
    pub crawl: String,
    /// 取り直した、型の誤り。capture-ledger に、その道が無かったか（ts-compile の無い配備）。
    pub diagnosis: Reading<Diagnosis>,
    pub no_route: bool,
    /// 直し方の頼み（答えを待っているか）と、訊いた相手（クロールの id と、このクロール専用の script の名前）。
    pub asking: Writing,
    pub asked: Option<(String, String)>,
    /// 訊いた答え。
    pub answer: Option<Answer>,
    /// 「直したバージョンを欄に戻す」を押したが、新しいクロールの欄に書きかけが在るので、置き換えるかを訊いている（欄の、
    /// 書きかけの行の数）。
    pub replace_ask: Option<usize>,
    /// 「直し方を訊く」を押した（名前）・「直したバージョンを欄に戻す」を押した・置き換えるかの問いに答えた（置き換えるか）。
    /// view が立て、殻が受ける。
    pub ask: Option<String>,
    pub apply: bool,
    pub apply_answer: Option<bool>,
}

impl Fixing {
    /// クロールの画面を開く。前に、型の誤りを取り直せなかった時は、もう 1 度訊く。
    pub fn open(&mut self) {
        if (self.diagnosis.said.is_some() || self.no_route) && !self.diagnosis.busy() {
            self.no_route = false;
            self.diagnosis.said = None;
            self.diagnosis.refresh();
        }
    }

    /// クロール `crawl` の、名前 `name` の script の、直し方を訊いた（訊いている）か。
    pub fn asked_of(&self, crawl: &str, name: &str) -> bool {
        self.asked
            .as_ref()
            .is_some_and(|(of, script)| of == crawl && script == name)
    }
}

impl App {
    /// 見ているクロールが、型の検査で落ちていれば、型の誤りを取り直す。
    pub(in crate::app) fn ask_fix(&mut self) {
        if !matches!(self.screen, Some(Screen::Crawls | Screen::Crawl(_))) {
            return;
        }
        let opened = &self.opened;
        let failed = opened
            .detail
            .as_ref()
            .and_then(|detail| detail.error.as_deref())
            .is_some_and(fix::failed_on_types);
        // 開いているクロールの詳細が、見ているクロールの物の時だけ。
        let watched = self.data.watched().map(|crawl| crawl.key.as_str());
        if !failed || watched != Some(opened.crawl.as_str()) {
            return;
        }
        let fixing = &mut self.screens.fixing;
        if fixing.crawl != opened.crawl {
            // 別のクロール: 前の誤りを捨てて、取り直す。直し方の答え（と、待っている頼み）は、訊いた相手ごとに持つ
            // ので、ここでは捨てない。
            fixing.crawl.clone_from(&opened.crawl);
            fixing.diagnosis.clear();
            fixing.no_route = false;
            fixing.diagnosis.refresh();
        }
        if !fixing.diagnosis.due() {
            return;
        }
        let Some(target) = fix::diagnostics_path(&fixing.crawl) else {
            fixing.diagnosis.clear();
            return;
        };
        let turn = self.next_turn();
        self.screens.fixing.diagnosis.asked(turn);
        self.read(Topic::Diagnostics, turn, target);
    }

    /// 断りの答えを、字にする（状態の数と、capture-ledger の言った訳）。
    fn fix_refused(&mut self, refusal: Refusal) -> String {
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

    /// 取り直した、型の誤りの答えを受ける。道の無い 404 は、「この配備では、取り直せない」。
    pub(in crate::app) fn tell_diagnostics(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.fixing.diagnosis.take(turn) {
            return;
        }
        let read = match result {
            Ok(body) => fix::diagnosis(&body)
                .map(Some)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            Err(Refusal::Status { status, body }) if history::route_missing(status, &body) => {
                Ok(None)
            }
            Err(refusal) => Err(self.fix_refused(refusal)),
        };
        let fixing = &mut self.screens.fixing;
        match read {
            Ok(found) => {
                fixing.no_route = found.is_none();
                fixing.diagnosis.got = found;
                fixing.diagnosis.said = None;
            }
            Err(said) => {
                fixing.diagnosis.got = None;
                fixing.diagnosis.said = Some(said);
            }
        }
    }

    /// 直し方を訊いた答えを受ける。
    pub(in crate::app) fn tell_fix(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.fixing.asking.take(turn) {
            return;
        }
        let lang = self.lang;
        let answer = match result {
            Ok(body) => match fix::fixed(&body) {
                Ok(fixed) => Answer::Fixed(fixed),
                Err(unreadable) => Answer::Refused {
                    tone: Tone::Bad,
                    said: text::trouble(lang, &Trouble::Unreadable(unreadable.0)),
                    refusals: Vec::new(),
                },
            },
            Err(Refusal::Status { status, body }) if !ledger::asks_login(&body) => {
                let said = if history::route_missing(status, &body) {
                    text::fix_no_route(lang).to_owned()
                } else {
                    let budget = history::budget(&body).filter(|_| status == 429);
                    let said = ledger::error_text(&body);
                    text::fix_refused(lang, status, said.as_deref(), budget, &fix::spent(&body))
                };
                Answer::Refused {
                    tone: if fix::soft_refusal(status) {
                        Tone::Warn
                    } else {
                        Tone::Bad
                    },
                    said,
                    refusals: fix::refusals(&body),
                }
            }
            Err(refusal) => Answer::Refused {
                tone: Tone::Bad,
                said: self.refusal_text(refusal),
                refusals: Vec::new(),
            },
        };
        self.screens.fixing.answer = Some(answer);
    }

    /// クロールの詳細で、「直し方を訊く」「直したバージョンを欄に戻す」を押した事を行う（描いた後に呼ぶ）。何かしたかを返す。
    pub(in crate::app) fn act_fix(&mut self) -> bool {
        let asked = self.screens.fixing.ask.take();
        let apply = std::mem::take(&mut self.screens.fixing.apply);
        let answer = self.screens.fixing.apply_answer.take();
        if let Some(name) = &asked {
            self.ask_for_fix(name);
        }
        if apply {
            self.apply_fix(false);
        }
        match answer {
            Some(true) => self.apply_fix(true),
            Some(false) => self.screens.fixing.replace_ask = None,
            None => {}
        }
        asked.is_some() || apply || answer.is_some()
    }

    /// 見ているクロールの、このクロール専用の script `name` の直し方を、Claude に訊く。**答えを待つ間は、送らない**。
    /// サインインしていない時・作り物のデータの時は、送らずに、そう言う。
    pub fn ask_for_fix(&mut self, name: &str) {
        if self.screens.fixing.asking.busy() {
            return;
        }
        let crawl = self.screens.fixing.crawl.clone();
        let Some(target) = fix::fix_path(&crawl, name) else {
            return;
        };
        let turn = self.next_turn();
        let sent = self.write(Topic::Fix, turn, target, fix::FIX_BODY.to_owned());
        let not_sent = (!sent).then(|| self.not_sent());
        let fixing = &mut self.screens.fixing;
        fixing.asked = Some((crawl, name.to_owned()));
        fixing.replace_ask = None;
        match not_sent {
            None => {
                fixing.asking.sent(turn);
                fixing.answer = None;
            }
            Some((tone, said)) => {
                fixing.answer = Some(Answer::Refused {
                    tone,
                    said,
                    refusals: Vec::new(),
                });
            }
        }
    }

    /// 直したバージョンを、新しいクロールの、このクロール専用の script の欄に入れて、その画面へ移る。名前と、走る時と、「中身を
    /// アーカイブに残さない」は、元のクロールのまま。TypeScript だけを、直した物にする。
    ///
    /// **書きかけを、黙って消さない**: 欄が空でなければ、置き換えるかを訊く（`replace` は、「置き換える」を押した時
    /// だけ、真）。
    fn apply_fix(&mut self, replace: bool) {
        let written = &self.screens.run.run.inline;
        if !replace && written.written() {
            let lines = written.source.split('\n').count();
            self.screens.fixing.replace_ask = Some(lines);
            return;
        }
        self.screens.fixing.replace_ask = None;
        let fixing = &self.screens.fixing;
        let (Some((crawl, name)), Some(Answer::Fixed(fixed))) = (&fixing.asked, &fixing.answer)
        else {
            return;
        };
        let Some(source) = fixed.source.clone() else {
            return;
        };
        // 元のクロールの詳細から、走る時と、アーカイブに残さなかったかを取る（開いているクロールが、訊いた相手の時）。
        let ran = self
            .opened
            .detail
            .as_ref()
            .filter(|_| self.opened.crawl == *crawl)
            .and_then(|detail| {
                detail.scripts.iter().find(|ran| {
                    ran.inline
                        .as_ref()
                        .is_some_and(|(inline, _)| inline == name)
                })
            });
        let Some(ran) = ran else {
            return;
        };
        let inline = Inline {
            name: name.clone(),
            preload: ran.phase == "preload",
            source,
            hidden: ran.hidden,
        };
        self.fill_inline(inline);
    }
}
