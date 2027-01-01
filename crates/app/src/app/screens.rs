//! 表だけが持つ画面のうち、後から足した物の様子（画面ごとに file を 1 つ）と、その画面が共に使う「読む」の形。
//!
//! 画面は、行き先（path と `?…`）を言って、殻に読ませる（[`Ask::Read`](super::Ask::Read)）。殻は、頼みに番号を振り、
//! 答えに、その番号を付けて返す（[`Answer::Read`](super::Answer::Read)）。画面は、**待っている番号の答えだけ**を
//! 受ける（[`Reading`]）: 語を替えて訊き直した後に、前の語の答えが遅れて届いても、出さない。行き先が同じで、中身だけが
//! 違う頼みも、番号で見分けられる。
//!
//! サインインの設定が無い時は、殻が、作り物の答え（`capture_deck_core::sample::answer`）を、本物と同じ道で渡す。
//! 画面は、どちらの答えも、同じ読み方で読む。
pub mod changes;
pub mod compared;
pub mod decided;
pub mod exemptions;
pub mod fidelity;
pub mod fix;
pub mod history;
pub mod links;
pub mod run;
pub mod schedules;
pub mod scripts;
pub mod search;
pub mod trace;
pub mod wacz;

/// どの画面の、何の読みか（答えを、その画面に渡すための名）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    /// 検索の当たり（`GET /api/search?q=`）。
    Search,
    /// robots.txt の例外の一覧（`GET /api/robots-exemptions`）。
    Exemptions,
    /// 例外の画面が読む、名乗りの答え（`GET /api/me`。権限の出し分け）。
    ExemptionsMe,
    /// 例外を登録する（`POST /api/robots-exemptions`）。
    ExemptionRegister,
    /// 例外を取り消す（`POST /api/robots-exemptions/<番号>/revoke`）。
    ExemptionRevoke,
    /// 予定の一覧（`GET /api/schedules`）。
    Schedules,
    /// 予定への操作（いま撮る・止める・再開・固定し直す・消す・締める）。
    ScheduleAct,
    /// 予定を作る（`POST /api/schedules`）。
    ScheduleCreate,
    /// クロール 1 本のリンクの構成（`GET /api/crawls/<id>/links`。リンクの構成の画面が読む）。
    Links,
    /// 1 ページの、出入りのリンク（`GET /api/crawls/<id>/links/<ページ>`）。
    LinksPage,
    /// 前回からの変化の、回の一覧（`GET /api/changes`）。
    Changes,
    /// 前回からの変化の、回 1 本（`GET /api/crawls/<id>/changes`）。
    Change,
    /// 同じ URL の取り込みの一覧（`GET /api/history?url=`）。
    History,
    /// 選んだ 2 本の差分（`GET /api/archives/<今>/changes?since=<前>`）。
    HistoryPair,
    /// その差分を、Claude に要約させる（`POST /api/archives/<今>/changes/summary`）。
    HistorySummary,
    /// 登録済みの capture scripts の一覧（`GET /api/capture-scripts`）。
    Scripts,
    /// 受け皿の型（`GET /api/host-types`）。
    ScriptTypes,
    /// capture script のバージョンの一覧（`GET /api/capture-scripts/<id>/versions`）。
    ScriptVersions,
    /// capture script の 1 つのバージョンの本文（`GET /api/capture-scripts/<id>/versions/<バージョン>`）。
    Script,
    /// WACZ の中のファイルの、行の窓（`GET /wacz/<id>/lines`）。
    WaczLines,
    /// その 1 行（`GET /wacz/<id>/line`）。
    WaczLine,
    /// WARC の本の、レコードの窓（`GET /wacz/<id>/records`）。
    WaczRecords,
    /// レコード 1 本（`GET /wacz/<id>/record`）。
    WaczRecord,
    /// 取り込み 1 回の経緯（`GET /api/crawls/<id>/pages/<page>/trace`）。
    Trace,
    /// 節目の絵の位置を引く、WACZ の索引の、行の窓（`GET /wacz/<id>/lines`）。
    TraceIndex,
    /// その索引の 1 行（窓が切った、長い行。`GET /wacz/<id>/line`）。
    TraceIndexLine,
    /// 失敗の時点の絵（`GET /api/crawls/<id>/pages/<page>/trace/failure-screenshot`）。
    TraceFailure,
    /// 再生の確かめの、待ちの様子（`GET /api/fidelity/status`。アーカイブの一覧が読む）。
    FidelityStatus,
    /// 再生の確かめの、アーカイブ 1 つの詳細（`GET /api/archives/<id>/fidelity`）。
    Fidelity,
    /// クロール 1 本の、規則の判断（`GET /api/crawls/<id>/decisions`）。
    Decided,
    /// 撮った時の robots.txt の本文（`GET /api/crawls/<id>/robots-txt/<sha256>`。字のまま）。
    RobotsTxt,
    /// 「新しいクロール」が読む、登録済みの capture scripts の一覧（`GET /api/capture-scripts`）。
    RunScripts,
    /// 書きかけの TypeScript の確かめ（`POST /api/capture-scripts/check`）。
    RunCheck,
    /// 「欄に戻す」の、このクロール専用の script の TypeScript（`GET /api/crawls/<id>/inline/<名前>`）。
    RunBack,
    /// 型で落ちたクロールの、取り直した型の誤り（`GET /api/crawls/<id>/diagnostics`）。
    Diagnostics,
    /// このクロール専用の script の直し方を、Claude に訊く（`POST /api/crawls/<id>/inline/<名前>/fix`）。
    Fix,
}

/// 画面が読む先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// サインインしていて、capture-ledger の本物を読む。
    Live,
    /// サインインの設定が無い。作り物の答えを読む。
    Sample,
    /// まだ、どちらとも分からない（server の様子を訊いている・読めなかった）。訊かないので、「読んでいる」とも
    /// 「作り物」とも、言わない。
    Unknown,
}

/// 読み 1 つの様子: 読めた物・訳・読み直すか・待っている頼みの番号。
#[derive(Debug)]
pub struct Reading<T> {
    /// 読めた物（まだなら、無い）。
    pub got: Option<T>,
    /// 訳（訊けなかった・読めなかった）。
    pub said: Option<String>,
    /// 読み直す（次に時が進んだ時に、訊く）。
    stale: bool,
    /// 待っている頼みの番号。
    waiting: Option<u32>,
}

impl<T> Default for Reading<T> {
    fn default() -> Self {
        Self {
            got: None,
            said: None,
            stale: false,
            waiting: None,
        }
    }
}

impl<T> Reading<T> {
    /// 読み直す、と決める。
    pub fn refresh(&mut self) {
        self.stale = true;
    }

    /// 訊く時か。答えを待っている間でも、読み直すと決まれば、訊き直す（前の頼みの答えは、番号が違うので、受けない）。
    pub fn due(&self) -> bool {
        self.stale
    }

    /// `turn` 番の頼みを出した。
    pub fn asked(&mut self, turn: u32) {
        self.stale = false;
        self.waiting = Some(turn);
    }

    /// `turn` 番の答えを受ける。待っている番号の答えでなければ、受けない（`false`）。
    pub fn take(&mut self, turn: u32) -> bool {
        let ours = self.waiting == Some(turn);
        if ours {
            self.waiting = None;
        }
        ours
    }

    /// これから訊く・答えを待っている。
    pub fn busy(&self) -> bool {
        self.stale || self.waiting.is_some()
    }

    /// 答えを待っている（頼みを出して、まだ、答えを受けていない）。
    pub fn waiting(&self) -> bool {
        self.waiting.is_some()
    }

    /// 答えを待つのを、やめる（読めなかった事にする）。訳を持ち、前に読めた物は、残す。待っていた答えが、後から届い
    /// ても、受けない。
    pub fn give_up(&mut self, said: String) {
        self.waiting = None;
        self.said = Some(said);
    }

    /// 読めた物・訳・待ちを、みな捨てる（待っていた答えが後から届いても、受けない）。
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// 書く頼み 1 つの様子: 待っている頼みの番号と、答えの字。
///
/// **答えを待つ間は、同じ頼みを、もう 1 度送らない**（[`Writing::busy`] を見てから送る）。待っている事は、画面を
/// 離れても、持つ（様子は、殻が持ち続ける）。
#[derive(Debug, Default)]
pub struct Writing {
    /// 答えの字（通った・断られた・送らなかった）と、その調子。
    pub said: Option<(crate::views::Tone, String)>,
    /// 待っている頼みの番号。
    waiting: Option<u32>,
}

impl Writing {
    /// 答えを待っている。
    pub fn busy(&self) -> bool {
        self.waiting.is_some()
    }

    /// `turn` 番の頼みを送った（前の答えの字は、消す）。
    pub fn sent(&mut self, turn: u32) {
        self.waiting = Some(turn);
        self.said = None;
    }

    /// `turn` 番の答えを受ける。待っている番号の答えでなければ、受けない（`false`）。
    pub fn take(&mut self, turn: u32) -> bool {
        let ours = self.waiting == Some(turn);
        if ours {
            self.waiting = None;
        }
        ours
    }
}

/// 後から足した画面の様子の、まとめ。
#[derive(Default)]
pub struct Screens {
    pub search: search::Search,
    pub exemptions: exemptions::Exemptions,
    pub schedules: schedules::Schedules,
    pub links: links::Links,
    pub changes: changes::Changes,
    pub history: history::History,
    pub scripts: scripts::Scripts,
    pub wacz: wacz::Wacz,
    pub trace: trace::Trace,
    pub decided: decided::Decided,
    pub run: run::RunForm,
    pub fixing: fix::Fixing,
    pub fidelity: fidelity::Checks,
    pub compared: compared::Compared,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 待っている番号の答えだけを受ける() {
        let mut reading = Reading::<u8>::default();
        assert!(!reading.due() && !reading.busy());
        reading.refresh();
        assert!(reading.due());
        reading.asked(1);
        assert!(!reading.due() && reading.busy());
        // 答えを待つ間に、読み直すと決まれば、訊き直す。前の番号の答えは、受けない。
        reading.refresh();
        assert!(reading.due());
        reading.asked(2);
        assert!(!reading.take(1));
        assert!(reading.busy());
        assert!(reading.take(2));
        assert!(!reading.busy());
        // 同じ答えが 2 度届いても、2 度目は受けない。
        assert!(!reading.take(2));
        // 捨てた後に届いた答えも、受けない。
        reading.refresh();
        reading.asked(3);
        reading.clear();
        assert!(!reading.take(3));
        // 待つのをやめた後に届いた答えも、受けない。前に読めた物は、残す。
        reading.got = Some(7);
        reading.refresh();
        reading.asked(4);
        reading.give_up("答えが来ない".to_owned());
        assert!(!reading.busy() && !reading.take(4));
        assert_eq!(
            (reading.got, reading.said.as_deref()),
            (Some(7), Some("答えが来ない"))
        );
    }
}
