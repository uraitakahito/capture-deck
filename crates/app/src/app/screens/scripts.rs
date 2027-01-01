//! Capture scripts を読む画面の様子と、殻とのつなぎ。
//!
//! 読むのは 4 つ: 登録済みの capture scripts の一覧（画面を開くたび）・受け皿の型（初めの 1 度）・名指した capture script の
//! バージョンの一覧（id が替わった時）・出す 1 つのバージョンの本文（id とバージョンが替わった時）。書く道は、無い。
//!
//! 何も名指さなければ（`/capture-scripts`）、一覧の頭を開き、URL を、それに書き替える（履歴は増やさない）。行を押すと、
//! URL に、その行を書く（履歴は増やさない。capture-workbench と同じ）。
use capture_deck_core::ledger;
use capture_deck_core::reading::{self, Doc, Entry, Listed, Target};
use capture_deck_core::screen::Screen;

use super::{Reading, Topic};
use crate::app::{App, Effect, Refusal, Trouble};
use crate::text;

/// Capture scripts の画面の様子。
#[derive(Default)]
pub struct Scripts {
    /// 読む物（何も名指していなければ、無い）。
    pub target: Option<Target>,
    /// 登録済みの capture scripts の一覧。
    pub latest: Reading<Vec<Listed>>,
    /// 受け皿の型と、capture-ledger に無かったか（404）。
    pub types: Reading<Doc>,
    pub types_missing: bool,
    types_asked: bool,
    /// 名指した capture script のバージョンの一覧と、それが、どの id の物か。登録が無かったか（404）。
    pub entries: Reading<Vec<Entry>>,
    entries_of: Option<String>,
    pub not_registered: bool,
    /// 出す 1 つのバージョンの本文と、それが、どの id・バージョンの物か。
    pub doc: Reading<Doc>,
    doc_of: Option<(String, u32)>,
    /// 押した行（view が立て、殻が受ける）。
    pub line: Option<u32>,
    /// 名指した行まで、巻くか（開いた直後の 1 度だけ）。
    pub jump: bool,
    /// 「下敷きにする」を押した（偽）・「置き換える」を押した（真）。view が立て、殻が受ける。
    pub template: Option<bool>,
    /// 置き換えるかを訊いている（新しいクロールの欄の、書きかけの行の数）。
    pub replace_ask: Option<usize>,
}

impl Scripts {
    /// 読む物 `target` で開く。一覧と、名指した capture script のバージョンの一覧は、開くたびに読み直す（一覧だけを読み直すと、
    /// 開いている間に登録されたバージョンで、2 つが食い違う。capture-workbench も、開くたびに、バージョンの一覧を読む）。前に読めた
    /// 物は、答えが届くまで、出したまま。読めなかった物（受け皿の型・本文）は、開き直すと、読み直す。
    pub fn open(&mut self, target: Option<Target>) {
        self.latest.refresh();
        if !self.types_asked {
            self.types_asked = true;
            self.types.refresh();
        }
        // 受け皿の型: 前に読めなかった時と、名指したのに、前に無かった時は、訊き直す。
        let named_missing = matches!(target, Some(Target::Types { .. })) && self.types_missing;
        if (named_missing || self.types.said.is_some()) && !self.types.busy() {
            self.types_missing = false;
            self.types.refresh();
        }
        // バージョンの一覧: 同じ id を開き直した時も、読み直す（id が替わった時は、訊く所が、前の物を捨ててから訊く）。
        if let Some(Target::Script { id, .. }) = &target
            && self.entries_of.as_deref() == Some(id.as_str())
            && !self.entries.busy()
        {
            self.entries.refresh();
        }
        // 本文: 前に読めなかった時は、読み直す。
        if self.doc.said.is_some() && !self.doc.busy() {
            self.doc.refresh();
        }
        self.jump = target
            .as_ref()
            .is_some_and(|target| target.line().is_some());
        // 別の物を開いたら、置き換えるかの問いは、下ろす（問いは、開いていたバージョンの物）。
        if self.target != target {
            self.replace_ask = None;
        }
        self.target = target;
    }

    /// 出すバージョン（名指したバージョン・一覧の行のバージョン・バージョンの一覧の頭、の順）。一覧と、バージョンの一覧が、読めてから。
    pub fn shown_version(&self) -> Option<u32> {
        let Some(Target::Script { id, version, .. }) = &self.target else {
            return None;
        };
        let entries = self.entries.got.as_deref()?;
        let latest = self.latest.got.as_deref().unwrap_or_default();
        reading::shown_version(*version, latest, id, entries)
    }
}

impl App {
    /// Capture scripts の画面を開いていれば、要る物を訊く。
    pub(in crate::app) fn ask_scripts(&mut self) {
        if !matches!(self.screen, Some(Screen::Scripts(_))) {
            return;
        }
        if self.screens.scripts.latest.due() {
            let turn = self.next_turn();
            self.screens.scripts.latest.asked(turn);
            self.read(Topic::Scripts, turn, reading::LIST_PATH.to_owned());
        }
        if self.screens.scripts.types.due() {
            let turn = self.next_turn();
            self.screens.scripts.types.asked(turn);
            self.read(Topic::ScriptTypes, turn, reading::TYPES_PATH.to_owned());
        }
        let screen = &mut self.screens.scripts;
        let settled = screen.latest.got.is_some() && !screen.types.busy();
        // 何も名指していない: 一覧の頭（無ければ、受け皿の型）を開き、URL を、それに書き替える。
        if screen.target.is_none() && settled {
            let latest = screen.latest.got.as_deref().unwrap_or_default();
            let chosen = match reading::first(latest) {
                Some(first) => Some(Target::Script {
                    id: first.id.clone(),
                    version: None,
                    sha: None,
                    line: None,
                }),
                None => screen
                    .types
                    .got
                    .is_some()
                    .then_some(Target::Types { line: None }),
            };
            if let Some(chosen) = chosen {
                screen.target = Some(chosen.clone());
                let here = Screen::Scripts(Some(chosen));
                self.path = here.path();
                self.screen = Some(here);
                self.effects
                    .push(Effect::Url(format!("{}{}", self.path, self.query())));
            }
        }
        let screen = &mut self.screens.scripts;
        let Some(Target::Script { id, .. }) = screen.target.clone() else {
            return;
        };
        // バージョンの一覧: id が替わったら、前の物を捨てて、訊く。
        if screen.entries_of.as_deref() != Some(id.as_str()) {
            screen.entries_of = Some(id.clone());
            screen.entries.clear();
            screen.entries.refresh();
            screen.not_registered = false;
            screen.doc.clear();
            screen.doc_of = None;
        }
        if screen.entries.due() {
            match reading::versions_path(&id) {
                Some(target) => {
                    let turn = self.next_turn();
                    self.screens.scripts.entries.asked(turn);
                    self.read(Topic::ScriptVersions, turn, target);
                }
                None => screen.entries.clear(),
            }
        }
        // 出す 1 つのバージョン: 一覧が読めてから決める（バージョンを省いた時は、一覧の行のバージョン）。バージョンの一覧に在るバージョンだけ、訊く。
        let screen = &mut self.screens.scripts;
        if screen.latest.got.is_none() && screen.latest.busy() {
            return;
        }
        let shown = screen.shown_version().filter(|version| {
            screen
                .entries
                .got
                .as_ref()
                .is_some_and(|entries| entries.iter().any(|entry| entry.version == *version))
        });
        let wanted = shown.map(|version| (id.clone(), version));
        if screen.entries.got.is_some() && screen.doc_of != wanted {
            screen.doc_of.clone_from(&wanted);
            screen.doc.clear();
            if wanted.is_some() {
                screen.doc.refresh();
            }
        }
        if screen.doc.due() {
            match wanted.and_then(|(id, version)| reading::version_path(&id, version)) {
                Some(target) => {
                    let turn = self.next_turn();
                    self.screens.scripts.doc.asked(turn);
                    self.read(Topic::Script, turn, target);
                }
                None => screen.doc.clear(),
            }
        }
    }

    /// 読みの断りを、「無い」（404）か、訳の字に分ける。
    fn script_refused(&mut self, refusal: Refusal) -> Result<(), String> {
        match refusal {
            Refusal::Status { status: 404, body } if !ledger::asks_login(&body) => Ok(()),
            Refusal::Status { status, body } if !ledger::asks_login(&body) => {
                Err(match ledger::error_text(&body) {
                    Some(said) => format!("{status} — {said}"),
                    None => text::trouble(self.lang, &Trouble::Status(status)),
                })
            }
            other => Err(self.refusal_text(other)),
        }
    }

    /// 一覧の答えを受ける。capture-ledger は、クロールを始められない人に、空の一覧（古いバージョンは、404）を返す。それは、
    /// 読めなかった事にしない（見る権限が無いかは、名乗りの答えで言う）。
    pub(in crate::app) fn tell_scripts(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.scripts.latest.take(turn) {
            return;
        }
        let read = match result {
            Ok(body) => reading::list(&body)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            // 古い capture-ledger は、始められない人に、404（句は `not found`）を返した。空の一覧に読む。道の無い 404 は、
            // 読めなかった事にする。
            Err(Refusal::Status { status: 404, body })
                if ledger::error_text(&body).as_deref() == Some("not found") =>
            {
                Ok(Vec::new())
            }
            Err(Refusal::Status { status, body }) if !ledger::asks_login(&body) => {
                Err(match ledger::error_text(&body) {
                    Some(said) => format!("{status} — {said}"),
                    None => text::trouble(self.lang, &Trouble::Status(status)),
                })
            }
            Err(refusal) => Err(self.refusal_text(refusal)),
        };
        let latest = &mut self.screens.scripts.latest;
        match read {
            Ok(list) => {
                latest.got = Some(list);
                latest.said = None;
            }
            Err(said) => latest.said = Some(said),
        }
    }

    /// 受け皿の型の答えを受ける。404 は、capture-ledger に、まだ無い。
    pub(in crate::app) fn tell_script_types(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.scripts.types.take(turn) {
            return;
        }
        let read = match result {
            Ok(body) => reading::doc(&body)
                .map(Some)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            Err(refusal) => self.script_refused(refusal).map(|()| None),
        };
        let screen = &mut self.screens.scripts;
        match read {
            Ok(types) => {
                screen.types_missing = types.is_none();
                screen.types.got = types;
                screen.types.said = None;
            }
            Err(said) => screen.types.said = Some(said),
        }
    }

    /// バージョンの一覧の答えを受ける。404 は、その id の登録が無い。
    pub(in crate::app) fn tell_script_versions(
        &mut self,
        turn: u32,
        result: Result<String, Refusal>,
    ) {
        if !self.screens.scripts.entries.take(turn) {
            return;
        }
        let read = match result {
            Ok(body) => reading::versions(&body)
                .map(Some)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            Err(refusal) => self.script_refused(refusal).map(|()| None),
        };
        let screen = &mut self.screens.scripts;
        match read {
            Ok(entries) => {
                screen.not_registered = entries.is_none();
                screen.entries.got = entries;
                screen.entries.said = None;
            }
            Err(said) => {
                screen.entries.got = None;
                screen.entries.said = Some(said);
            }
        }
    }

    /// 1 つのバージョンの本文の答えを受ける。
    pub(in crate::app) fn tell_script(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.scripts.doc.take(turn) {
            return;
        }
        let read = match result {
            Ok(body) => reading::doc(&body)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            Err(refusal) => Err(match self.script_refused(refusal) {
                Ok(()) => text::links_not_found(self.lang).to_owned(),
                Err(said) => said,
            }),
        };
        let doc = &mut self.screens.scripts.doc;
        match read {
            Ok(read) => {
                doc.got = Some(read);
                doc.said = None;
            }
            Err(said) => {
                doc.got = None;
                doc.said = Some(said);
            }
        }
    }

    /// Capture scripts の画面で、人がした事を行う（描いた後に呼ぶ）。何かしたかを返す。
    pub(in crate::app) fn act_scripts(&mut self) -> bool {
        // 「下敷きにする」: 開いている 1 つのバージョンを、新しいクロールの、このクロール専用の script の欄に写す。
        if let Some(replace) = self.screens.scripts.template.take() {
            if matches!(self.screen, Some(Screen::Scripts(_))) {
                self.put_template(replace);
            }
            return true;
        }
        let Some(line) = self.screens.scripts.line.take() else {
            return false;
        };
        // 行を押した: URL に、その行を書く（履歴は増やさない）。
        let screen = &mut self.screens.scripts;
        if let Some(target) = &screen.target
            && matches!(self.screen, Some(Screen::Scripts(_)))
        {
            let target = target.with_line(Some(line));
            screen.target = Some(target.clone());
            let here = Screen::Scripts(Some(target));
            self.path = here.path();
            self.screen = Some(here);
            self.effects
                .push(Effect::Url(format!("{}{}", self.path, self.query())));
        }
        true
    }

    /// Capture scripts の画面で、本文の `line` 行目を押したのと同じ事をする。
    pub fn pick_script_line(&mut self, line: u32) {
        self.screens.scripts.line = Some(line);
        self.act_scripts();
    }
}
