//! WACZ の中身の画面の様子と、殻とのつなぎ。
//!
//! 読むのは 5 つ: 検証の報告（中のファイルの木を作る。検証の画面と同じ頼みで、覚えた答えが在れば、頼まない）・選んだ
//! ファイルの行の窓・名指した 1 行・WARC のレコードの窓・押したレコード 1 本。書く道は、無い。
//!
//! 木のファイルと、行を押すと、URL に、それを書く（履歴は増やさない。capture-workbench と同じ）。「続きを読む」は、
//! 次の窓を、読めた物の後ろへ足す。
use capture_deck_core::check::Report;
use capture_deck_core::ledger;
use capture_deck_core::screen::{Profile, Screen};
use capture_deck_core::wacz::{self, LineDetail, Lines, RecordDetail, Records, TreeRow};

use super::{Reading, Topic};
use crate::app::{Answer, App, Effect, Refusal, Session, Trouble};
use crate::text;

/// 画面で、人がした事（view が立て、殻が受ける）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    /// 木のファイルを押した（中の path）。
    Entry(String),
    /// 行を押した（0 から）。
    Line(u64),
    /// 行の「続きを読む」。
    MoreLines,
    /// レコードの「続きを読む」。
    MoreRecords,
    /// レコードを押した・索引の行の「このレコードを開く」（WARC の本の path・位置・長さ）。
    Record {
        path: String,
        offset: u64,
        length: u64,
    },
    /// 開いているレコードの絵を、新しいタブで開く。
    Image,
}

/// WACZ の中身の画面の様子。
#[derive(Default)]
pub struct Wacz {
    /// 開いているアーカイブの id。
    pub archive: String,
    /// 検証の報告と、読めなかった訳。
    pub report: Option<Report>,
    pub report_said: Option<String>,
    /// 報告を頼む・頼んで、答えを待っている。
    report_stale: bool,
    report_waiting: bool,
    /// 木の行（報告から作る）。
    pub rows: Vec<TreeRow>,
    /// 選んだ中のファイルと、名指した行。
    pub selected: Option<String>,
    pub named_line: Option<u64>,
    /// 中身を読んでいる（読んだ）ファイル。選んだ物と違えば、読み直す。
    content_of: Option<String>,
    /// 選んだファイルが、この WACZ に無い（報告の一覧に無い・在るはずなのに無い）。
    pub missing: bool,
    /// 行の窓（読めた分の合わせ）と、次に訊く窓の頭。
    pub lines: Reading<Lines>,
    lines_from: u64,
    /// 名指した 1 行と、それが何行目の物か。
    pub line: Reading<LineDetail>,
    line_of: Option<u64>,
    /// レコードの窓（読めた分の合わせ）と、次に訊く窓の頭。種別の絞り（[`wacz::Record::class`] の値）。
    pub records: Reading<Records>,
    records_from: u64,
    pub filter: Option<String>,
    /// 開いたレコード 1 本と、その位置（WARC の本の path・位置・長さ）。
    pub record: Reading<RecordDetail>,
    pub record_at: Option<(String, u64, u64)>,
    /// 人がした事。
    pub pick: Option<Pick>,
    /// 名指した行まで、巻くか（開いた直後の 1 度だけ）。
    pub jump: bool,
}

impl Wacz {
    /// アーカイブ `archive` の、`path`（と `line`）で開く。`known` は、覚えていた検証の報告。
    pub fn open(
        &mut self,
        archive: &str,
        path: Option<String>,
        line: Option<u64>,
        known: Option<Report>,
    ) {
        if self.archive != archive {
            *self = Self {
                archive: archive.to_owned(),
                ..Self::default()
            };
            match known {
                Some(report) => self.set_report(report),
                None => self.report_stale = true,
            }
        } else if self.report.is_none() && !self.report_waiting {
            // 前に読めなかった。開き直したら、頼み直す。
            self.report_stale = true;
        }
        self.jump = line.is_some();
        self.select(path);
        self.named_line = line;
    }

    /// 中のファイル `path` を選ぶ。前と違えば、前のファイルの中身を、すぐ捨てる（次に時が進んだ時に、読み直す）。
    fn select(&mut self, path: Option<String>) {
        if self.selected != path {
            self.selected = path;
            self.drop_content();
            self.content_of = None;
        }
    }

    fn set_report(&mut self, report: Report) {
        self.rows = wacz::tree(&report.entries);
        self.report = Some(report);
        self.report_said = None;
    }

    /// 検証の報告を、これから頼む・待っている。
    pub fn asking(&self) -> bool {
        self.report_stale || self.report_waiting
    }

    /// `archive` の、`profile` の検証の答えを、待っているか。
    pub(in crate::app) fn awaits_report(&self, archive: &str, profile: Profile) -> bool {
        self.report_waiting && self.archive == archive && profile == Profile::Spec
    }

    /// 検証の答えを受ける。
    pub(in crate::app) fn tell_report(&mut self, read: Result<Report, String>) {
        self.report_waiting = false;
        match read {
            Ok(report) => self.set_report(report),
            Err(said) => self.report_said = Some(said),
        }
    }

    /// 中身の読み（行・レコード）を、みな捨てる。
    fn drop_content(&mut self) {
        self.lines.clear();
        self.line.clear();
        self.line_of = None;
        self.records.clear();
        self.filter = None;
        self.record.clear();
        self.record_at = None;
        self.missing = false;
    }
}

impl App {
    /// WACZ の中身の画面を開いていれば、要る物を訊く。
    pub(in crate::app) fn ask_wacz(&mut self) {
        if !matches!(self.screen, Some(Screen::Wacz { .. })) {
            return;
        }
        // 検証の報告。サインインしていれば、検証を頼む。サインインの設定が無ければ、作り物の報告を、同じ道で渡す。
        let screen = &mut self.screens.wacz;
        if screen.report_stale && !screen.report_waiting {
            let archive = screen.archive.clone();
            // 検証の画面が、同じ検証の答えを待っていれば、もう 1 度は頼まない（その答えを、こちらも受ける）。
            let checking = &self.checking;
            let shared = checking.waiting
                && checking.archive == archive
                && checking.profile == Profile::Spec;
            match self.session {
                Session::In(_) => {
                    screen.report_stale = false;
                    screen.report_waiting = true;
                    if !shared {
                        self.effects.push(Effect::Validate {
                            archive,
                            profile: Profile::Spec,
                        });
                    }
                }
                Session::Off => {
                    screen.report_stale = false;
                    screen.report_waiting = true;
                    let target = format!("/wacz/{archive}/validate");
                    let result =
                        capture_deck_core::sample::answer(&target).ok_or(Refusal::Status {
                            status: 404,
                            body: String::new(),
                        });
                    self.tell(Answer::Validated {
                        archive,
                        profile: Profile::Spec,
                        result,
                    });
                }
                Session::Checking | Session::Unknown => {}
            }
        }
        // 中身は、報告が読めてから（選んだファイルが、在るかを見る）。
        let screen = &mut self.screens.wacz;
        let Some(report) = &screen.report else {
            return;
        };
        if screen.content_of != screen.selected {
            screen.content_of.clone_from(&screen.selected);
            let present = screen.selected.as_ref().is_some_and(|path| {
                report
                    .entries
                    .iter()
                    .any(|entry| entry.path == *path && entry.present)
            });
            let warc = screen.selected.as_deref().is_some_and(wacz::is_warc);
            screen.drop_content();
            screen.missing = screen.selected.is_some() && !present;
            if present && warc {
                screen.records_from = 0;
                screen.records.refresh();
            } else if present {
                screen.lines_from = 0;
                screen.lines.refresh();
            }
        }
        let Some(path) = screen.selected.clone().filter(|_| !screen.missing) else {
            return;
        };
        let archive = screen.archive.clone();
        if screen.lines.due() {
            match wacz::lines_path(&archive, &path, screen.lines_from) {
                Some(target) => {
                    let turn = self.next_turn();
                    self.screens.wacz.lines.asked(turn);
                    self.read(Topic::WaczLines, turn, target);
                }
                None => screen.lines.clear(),
            }
        }
        let screen = &mut self.screens.wacz;
        if screen.records.due() {
            match wacz::records_path(&archive, &path, screen.records_from) {
                Some(target) => {
                    let turn = self.next_turn();
                    self.screens.wacz.records.asked(turn);
                    self.read(Topic::WaczRecords, turn, target);
                }
                None => screen.records.clear(),
            }
        }
        // 名指した 1 行（WARC の本は、レコードの一覧で開くので、行は読まない）。行が替わったら、前の物を捨てて、訊く。
        let screen = &mut self.screens.wacz;
        let named = screen.named_line.filter(|_| !wacz::is_warc(&path));
        if screen.line_of != named {
            screen.line_of = named;
            screen.line.clear();
            screen.record.clear();
            screen.record_at = None;
            if named.is_some() {
                screen.line.refresh();
            }
        }
        if screen.line.due() {
            match named.and_then(|n| wacz::line_path(&archive, &path, n)) {
                Some(target) => {
                    let turn = self.next_turn();
                    self.screens.wacz.line.asked(turn);
                    self.read(Topic::WaczLine, turn, target);
                }
                None => screen.line.clear(),
            }
        }
        let screen = &mut self.screens.wacz;
        if screen.record.due() {
            let target = screen
                .record_at
                .as_ref()
                .and_then(|(path, offset, length)| {
                    wacz::record_path(&archive, path, (*offset, *length), false)
                });
            match target {
                Some(target) => {
                    let turn = self.next_turn();
                    self.screens.wacz.record.asked(turn);
                    self.read(Topic::WaczRecord, turn, target);
                }
                None => screen.record.clear(),
            }
        }
    }

    /// 読みの断りを、訳の字にする（検証の daemon か、server が言った事を、そのまま添える）。
    fn wacz_refused(&mut self, refusal: Refusal) -> String {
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

    /// 答えを、`read` で読む（読めなければ、訳の字）。
    fn wacz_read<T>(
        &mut self,
        result: Result<String, Refusal>,
        read: fn(&str) -> Result<T, ledger::Unreadable>,
    ) -> Result<T, String> {
        match result {
            Ok(body) => read(&body)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            Err(refusal) => Err(self.wacz_refused(refusal)),
        }
    }

    /// 行の窓の答えを受ける。頭の窓は、置き替える。続きの窓は、後ろへ足す。
    pub(in crate::app) fn tell_wacz_lines(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.wacz.lines.take(turn) {
            return;
        }
        let read = self.wacz_read(result, wacz::lines);
        let screen = &mut self.screens.wacz;
        match (read, &mut screen.lines.got) {
            (Ok(window), Some(got)) if screen.lines_from > 0 => {
                got.lines.extend(window.lines);
                got.next = window.next;
                screen.lines.said = None;
            }
            (Ok(window), _) => {
                screen.lines.got = Some(window);
                screen.lines.said = None;
            }
            (Err(said), _) => screen.lines.said = Some(said),
        }
    }

    /// レコードの窓の答えを受ける。頭の窓は、置き替える。続きの窓は、後ろへ足す。
    pub(in crate::app) fn tell_wacz_records(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.wacz.records.take(turn) {
            return;
        }
        let read = self.wacz_read(result, wacz::records);
        let screen = &mut self.screens.wacz;
        match (read, &mut screen.records.got) {
            (Ok(window), Some(got)) if screen.records_from > 0 => {
                got.records.extend(window.records);
                got.next = window.next;
                got.total = window.total.or(got.total);
                screen.records.said = None;
            }
            (Ok(window), _) => {
                screen.records.got = Some(window);
                screen.records.said = None;
            }
            (Err(said), _) => screen.records.said = Some(said),
        }
    }

    /// 1 行の答えを受ける。
    pub(in crate::app) fn tell_wacz_line(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.wacz.line.take(turn) {
            return;
        }
        let read = self.wacz_read(result, wacz::line);
        let line = &mut self.screens.wacz.line;
        match read {
            Ok(read) => {
                line.got = Some(read);
                line.said = None;
            }
            Err(said) => {
                line.got = None;
                line.said = Some(said);
            }
        }
    }

    /// レコード 1 本の答えを受ける。
    pub(in crate::app) fn tell_wacz_record(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.wacz.record.take(turn) {
            return;
        }
        let read = self.wacz_read(result, wacz::record);
        let record = &mut self.screens.wacz.record;
        match read {
            Ok(read) => {
                record.got = Some(read);
                record.said = None;
            }
            Err(said) => {
                record.got = None;
                record.said = Some(said);
            }
        }
    }

    /// 今の選び（ファイルと行）を、URL に書く（履歴は増やさない）。
    fn remember_wacz(&mut self) {
        let screen = &self.screens.wacz;
        let here = Screen::Wacz {
            archive: screen.archive.clone(),
            path: screen.selected.clone(),
            line: screen.selected.as_ref().and(screen.named_line),
        };
        self.path = here.path();
        self.screen = Some(here);
        self.effects
            .push(Effect::Url(format!("{}{}", self.path, self.query())));
    }

    /// WACZ の中身の画面で、人がした事を行う（描いた後に呼ぶ）。何かしたかを返す。
    pub(in crate::app) fn act_wacz(&mut self) -> bool {
        let Some(pick) = self.screens.wacz.pick.take() else {
            return false;
        };
        if !matches!(self.screen, Some(Screen::Wacz { .. })) {
            return false;
        }
        let screen = &mut self.screens.wacz;
        match pick {
            // URL に書ける path の時だけ、選ぶ。
            Pick::Entry(path) if wacz::is_path(&path) => {
                screen.select(Some(path));
                screen.named_line = None;
                screen.jump = false;
                self.remember_wacz();
            }
            Pick::Entry(_) => {}
            Pick::Line(n) => {
                screen.named_line = Some(n);
                screen.jump = false;
                self.remember_wacz();
            }
            // 続きは、続きが在り、答えを待っていない時だけ。
            Pick::MoreLines => {
                let next = screen.lines.got.as_ref().and_then(|got| got.next);
                if let Some(next) = next.filter(|_| !screen.lines.busy()) {
                    screen.lines_from = next;
                    screen.lines.refresh();
                }
            }
            Pick::MoreRecords => {
                let next = screen.records.got.as_ref().and_then(|got| got.next);
                if let Some(next) = next.filter(|_| !screen.records.busy()) {
                    screen.records_from = next;
                    screen.records.refresh();
                }
            }
            Pick::Record {
                path,
                offset,
                length,
            } => {
                screen.record_at = Some((path, offset, length));
                screen.record.clear();
                screen.record.refresh();
            }
            // 絵は、この画面に出さず、新しいタブで開く（server が、絵の型の答えだけを通す）。作り物には、絵が無い。
            Pick::Image => {
                let target = screen
                    .record_at
                    .as_ref()
                    .and_then(|(path, offset, length)| {
                        wacz::record_path(&screen.archive, path, (*offset, *length), true)
                    });
                if let Some(target) = target.filter(|_| matches!(self.session, Session::In(_))) {
                    self.effects.push(Effect::Open(target));
                }
            }
        }
        true
    }
}
