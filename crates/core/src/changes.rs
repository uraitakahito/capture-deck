//! 前回からの変化: 回の変化の様子の読み方と、字にする前の分け方。
//!
//! 決めは、capture-workbench の `public/changes.js` と同じ。変化を比べるのも、要約するのも、capture-ledger（要約は、
//! Claude の読みで、証拠ではない）。ここは、届いた様子を、画面が字にできる形に分けるだけ。
//!
//! 画面（`/changes`・`/changes/<クロール>`・`/changes/<クロール>/<今回の WACZ>`）が読むのは、回の一覧
//! （`GET /api/changes`）と、回 1 本（`GET /api/crawls/{id}/changes`）。回 1 本は、目次（[`toc`]）と、1 ページの差分。
use serde_json::Value;

use crate::ledger::{Unreadable, epoch_ms};
use crate::schedules::Span;
use crate::screen::is_id;

/// 回の一覧を訊く行き先。
pub const LIST_PATH: &str = "/api/changes";

/// 回 1 本の変化を訊く行き先。id の形でなければ、`None`。
pub fn detail_path(crawl: &str) -> Option<String> {
    is_id(crawl).then(|| format!("/api/crawls/{crawl}/changes"))
}

/// 読めなかった訳が、capture-ledger に、変化の道が無い事か（古い capture-ledger）。capture-ledger が自分で書く 404
/// （行が無い・見えない。句は `not found`）は、別。
pub fn no_route(status: u16, body: &str) -> bool {
    status == 404
        && serde_json::from_str::<Value>(body)
            .ok()
            .and_then(|body| body.get("error").and_then(Value::as_str).map(str::to_owned))
            .as_deref()
            != Some("not found")
}

/// 変化の重さ（要約が付けた物）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Significance {
    /// 意味のある変化なし。
    None,
    /// 小さい変化。
    Minor,
    /// 中身の変化。
    Content,
    /// 知らない重さ（届いた字のまま）。
    Other(String),
}

impl Significance {
    /// 答えの字から。
    pub fn read(text: &str) -> Self {
        match text {
            "none" => Self::None,
            "minor" => Self::Minor,
            "content" => Self::Content,
            other => Self::Other(other.to_owned()),
        }
    }
}

/// 回の変化（予定の回の `change`・変化の一覧の 1 行）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// 様子の字（`comparing`・`no_previous`・`unchanged`・`diffed`・`summarizing`・`summarized`・`budget_wait`・
    /// `failed`。知らない字は、そのまま持つ）。
    pub state: String,
    /// 違ったページの数と、比べたページの数。
    pub changed: u64,
    pub compared: u64,
    pub significance: Option<Significance>,
    pub headline: Option<String>,
}

impl Change {
    /// 答えの object から読む。`null`・object でない・`state` が無ければ、`None`（まだ比べていない）。
    pub fn read(value: Option<&Value>) -> Option<Self> {
        let value = value?;
        let number = |name: &str| value.get(name).and_then(Value::as_u64).unwrap_or(0);
        let text = |name: &str| value.get(name).and_then(Value::as_str);
        Some(Self {
            state: text("state")?.to_owned(),
            changed: number("pagesChanged"),
            compared: number("pagesCompared"),
            significance: text("significance").map(Significance::read),
            headline: text("headline").map(str::to_owned),
        })
    }

    /// 要約が、月の上限か失敗で、止まっているか（タブ「変化」に数える）。
    pub fn stalled(&self) -> bool {
        matches!(self.state.as_str(), "budget_wait" | "failed")
    }

    /// 字にする前の分け方。
    pub fn said(&self) -> Said<'_> {
        match self.state.as_str() {
            "comparing" => Said::Comparing,
            "no_previous" => Said::NoPrevious,
            "unchanged" => Said::Unchanged,
            "diffed" => Said::Diffed,
            "summarizing" => Said::Summarizing,
            "budget_wait" => Said::BudgetWait,
            "failed" => Said::Failed,
            "summarized" => match (&self.significance, &self.headline) {
                (Some(significance), _) => Said::Summarized(significance),
                (None, Some(headline)) => Said::Headline(headline),
                (None, None) => Said::NoSummary,
            },
            other => Said::Other(other),
        }
    }
}

/// 色の種類（どの色にするかは、画面が決める）。capture-workbench の `.state` の名と、同じ分け。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Ok,
    Warn,
    /// 中身の変化（悪い訳ではないので、[`Kind::Bad`] にしない）。
    Content,
    Run,
    Bad,
}

impl Kind {
    /// capture-workbench の `.state` の名（並べる試験で使う。色の無い物は、空）。
    pub fn word(self) -> &'static str {
        match self {
            Self::Plain => "",
            Self::Ok => "ok",
            Self::Warn => "warn",
            Self::Content => "content",
            Self::Run => "run",
            Self::Bad => "bad",
        }
    }
}

impl Significance {
    /// 重さの色。知らない重さは、色なし。
    pub fn kind(&self) -> Kind {
        match self {
            Self::None => Kind::Ok,
            Self::Minor => Kind::Warn,
            Self::Content => Kind::Content,
            Self::Other(_) => Kind::Plain,
        }
    }
}

impl Change {
    /// 回の変化の色。
    pub fn kind(&self) -> Kind {
        match self.said() {
            Said::Comparing | Said::Summarizing => Kind::Run,
            Said::Unchanged => Kind::Ok,
            Said::Diffed => Kind::Warn,
            Said::BudgetWait | Said::Failed => Kind::Bad,
            Said::Summarized(significance) => significance.kind(),
            Said::NoPrevious | Said::Headline(_) | Said::NoSummary | Said::Other(_) => Kind::Plain,
        }
    }
}

/// 変化の一覧の 1 行・回 1 本の頭。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    /// クロールの id の全体。
    pub crawl: String,
    /// 予定の名（無ければ、予定の id の頭 8 字）。
    pub schedule: String,
    /// 始まった時刻と、本来の時刻（UNIX のミリ秒。読めなければ、無い）。
    pub started_ms: Option<i64>,
    pub scheduled_ms: Option<i64>,
    pub change: Change,
    /// 失敗の訳（capture-ledger の字）。
    pub error: Option<String>,
    /// その回か、前の回の WACZ に、見られない物が在る（要約と重さは、届かない）。
    pub restricted: bool,
}

impl Run {
    fn read(value: &Value, at: &str) -> Result<Self, Unreadable> {
        let text = |name: &str| value.get(name).and_then(Value::as_str);
        let missing = |name: &str| Unreadable(format!("{at}.{name}"));
        let schedule = match (text("scheduleName"), text("scheduleId")) {
            (Some(name), _) => name.to_owned(),
            (None, Some(id)) => id.chars().take(8).collect(),
            (None, None) => String::new(),
        };
        Ok(Self {
            crawl: text("crawlId")
                .ok_or_else(|| missing("crawlId"))?
                .to_owned(),
            schedule,
            started_ms: text("startedAt").and_then(epoch_ms),
            scheduled_ms: text("scheduledFor").and_then(epoch_ms),
            change: Change::read(Some(value)).ok_or_else(|| missing("state"))?,
            error: text("error").map(str::to_owned),
            restricted: value.get("restricted").and_then(Value::as_bool) == Some(true),
        })
    }

    /// 本来の時刻からの遅れ。1 分未満は、言わない（予定の回の表と、同じ決め）。
    pub fn delay(&self) -> Option<Span> {
        let late = self.started_ms? - self.scheduled_ms?;
        (late >= 60_000).then(|| Span::of(late))
    }
}

/// `GET /api/changes` の答え（`{"runs": [...]}`）を読む。並びは、答えのまま（新しい順）。
pub fn list(json: &str) -> Result<Vec<Run>, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("changes".to_owned()))?;
    body.get("runs")
        .and_then(Value::as_array)
        .ok_or_else(|| Unreadable("changes.runs".to_owned()))?
        .iter()
        .enumerate()
        .map(|(at, run)| Run::read(run, &format!("changes.runs[{at}]")))
        .collect()
}

/// 比べた WACZ の 1 本（前か、今）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveRef {
    pub archive: String,
    /// 撮った BrowserHive のバージョン。
    pub version: Option<String>,
}

impl ArchiveRef {
    fn read(value: Option<&Value>) -> Option<Self> {
        let value = value?;
        Some(Self {
            archive: value.get("archiveId")?.as_str()?.to_owned(),
            version: value
                .get("browserhiveVersion")
                .and_then(Value::as_str)
                .map(str::to_owned),
        })
    }
}

/// Claude が引いた、差分の中の字。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quote {
    pub text: String,
    /// 差分の中に、その字が在ると、capture-ledger が確かめたか。
    pub verified: bool,
}

/// 回の中の、違ったページ 1 枚。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub url: String,
    /// `diffed`（差分あり）か、`prev_missing`（前の回に無い）。
    pub state: String,
    pub significance: Option<Significance>,
    /// 足した行と、消した行の数。
    pub added: u64,
    pub removed: u64,
    /// 差分のかたまり（行の頭 1 字が、`-`（前だけ）・`+`（今だけ）・空白（文脈））。
    pub hunks: Vec<Vec<String>>,
    /// Claude の 1 行（証拠ではない）。
    pub headline: Option<String>,
    pub quotes: Vec<Quote>,
    pub before: Option<ArchiveRef>,
    pub after: Option<ArchiveRef>,
}

impl Page {
    /// 答えの、ページ 1 枚ぶんの欄を読む（回の中のページと、URL の履歴の 2 本の差分が、同じ欄を持つ）。`at` は、
    /// 読めなかった時に言う、欄の在り処。
    pub fn read(page: &Value, at: &str) -> Result<Self, Unreadable> {
        let missing = |name: &str| Unreadable(format!("{at}.{name}"));
        let text =
            |value: &Value, name: &str| value.get(name).and_then(Value::as_str).map(str::to_owned);
        let number = |name: &str| page.get(name).and_then(Value::as_u64).unwrap_or(0);
        let hunks = page
            .get("hunks")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .map(|hunk| {
                hunk.as_array()
                    .map_or(&[][..], Vec::as_slice)
                    .iter()
                    .filter_map(|line| line.as_str().map(str::to_owned))
                    .collect()
            })
            .collect();
        let quotes = page
            .get("quotes")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .filter_map(|quote| {
                Some(Quote {
                    text: quote.get("text")?.as_str()?.to_owned(),
                    verified: quote.get("verified").and_then(Value::as_bool) == Some(true),
                })
            })
            .collect();
        Ok(Page {
            url: text(page, "url").ok_or_else(|| missing("url"))?,
            state: text(page, "state").ok_or_else(|| missing("state"))?,
            significance: text(page, "significance").map(|word| Significance::read(&word)),
            added: number("added"),
            removed: number("removed"),
            hunks,
            headline: text(page, "headline"),
            quotes,
            before: ArchiveRef::read(page.get("before")),
            after: ArchiveRef::read(page.get("after")),
        })
    }

    /// 目次と URL で、このページを名指す id（今回の WACZ の id。無ければ、前の WACZ の id）。
    pub fn id(&self) -> Option<&str> {
        self.after
            .as_ref()
            .or(self.before.as_ref())
            .map(|archive| archive.archive.as_str())
    }

    /// 前と今で、BrowserHive のバージョンが違えば、その 2 つ。
    pub fn versions(&self) -> Option<(&str, &str)> {
        let before = self.before.as_ref()?.version.as_deref()?;
        let after = self.after.as_ref()?.version.as_deref()?;
        (before != after).then_some((before, after))
    }
}

/// 回の中の、同じだったページ 1 枚。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Same {
    pub url: String,
    pub before: Option<ArchiveRef>,
    pub after: Option<ArchiveRef>,
}

/// 要約の出どころ（どの model・どの指示のバージョン・いくら掛かったか）。
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    pub model: String,
    pub prompt_version: String,
    pub usd: f64,
}

impl Summary {
    /// 答えの `summary` の欄を読む。無い・object でなければ、`None`（要約が無い）。
    pub fn read(value: Option<&Value>) -> Option<Self> {
        let summary = value.filter(|summary| summary.is_object())?;
        // model とバージョンは、字でも数でも、字にして持つ。
        let word = |name: &str| match summary.get(name) {
            Some(Value::String(text)) => text.clone(),
            Some(Value::Null) | None => String::new(),
            Some(other) => other.to_string(),
        };
        Some(Self {
            model: word("model"),
            prompt_version: word("promptVersion"),
            usd: summary.get("usd").and_then(Value::as_f64).unwrap_or(0.0),
        })
    }
}

/// 回 1 本の変化。
#[derive(Clone, Debug, PartialEq)]
pub struct Detail {
    pub run: Run,
    /// 前の回の、始まった時刻（UNIX のミリ秒）。
    pub prev_started_ms: Option<i64>,
    pub summary: Option<Summary>,
    pub pages: Vec<Page>,
    pub unchanged: Vec<Same>,
}

/// `GET /api/crawls/{id}/changes` の答えを読む。
pub fn detail(json: &str) -> Result<Detail, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("change".to_owned()))?;
    let run = Run::read(&body, "change")?;
    let items = |name: &str| {
        body.get(name)
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
    };
    let text =
        |value: &Value, name: &str| value.get(name).and_then(Value::as_str).map(str::to_owned);
    let pages = items("pages")
        .iter()
        .enumerate()
        .map(|(at, page)| Page::read(page, &format!("change.pages[{at}]")))
        .collect::<Result<Vec<_>, Unreadable>>()?;
    // 同じだったページ（古い capture-ledger には、無い）。URL の無い行は、落とす。
    let unchanged = items("unchanged")
        .iter()
        .filter_map(|page| {
            Some(Same {
                url: text(page, "url")?,
                before: ArchiveRef::read(page.get("before")),
                after: ArchiveRef::read(page.get("after")),
            })
        })
        .collect();
    let summary = Summary::read(body.get("summary"));
    Ok(Detail {
        run,
        prev_started_ms: body
            .get("prev")
            .and_then(|prev| prev.get("startedAt"))
            .and_then(Value::as_str)
            .and_then(epoch_ms),
        summary,
        pages,
        unchanged,
    })
}

/// 目次の行が指す物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    /// 違ったページ（[`Detail::pages`] の中の位置）。
    Changed(usize),
    /// 同じだったページ（[`Detail::unchanged`] の中の位置）。
    Same(usize),
}

/// 目次の行の、言い方の分け。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark {
    /// 前の回に無い（差分を作れなかった）。
    PrevMissing,
    /// 差分だけ（要約が無い）。
    DiffOnly,
    /// 要約の重さ。
    Significance(Significance),
    /// 同じ。
    Same,
}

impl Mark {
    pub fn kind(&self) -> Kind {
        match self {
            Self::PrevMissing => Kind::Bad,
            Self::DiffOnly | Self::Same => Kind::Plain,
            Self::Significance(significance) => significance.kind(),
        }
    }
}

/// 目次の行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TocRow {
    /// URL の path で、このページを名指す id（今回の WACZ の id）。
    pub id: Option<String>,
    pub url: String,
    pub mark: Mark,
    pub entry: Entry,
    /// 並べる順（小さいほど上）と、足した行と消した行の数。
    rank: u8,
    size: u64,
}

impl TocRow {
    /// 同じだったページか。
    pub fn same(&self) -> bool {
        matches!(self.entry, Entry::Same(_))
    }
}

/// 回の目次。違ったページと、同じだったページを、1 列に。並びは、重さの順（中身の変化 → 小さい変化 → 変化なし →
/// 要約の無い差分 → 前の回に無い → 同じ）で、同じ順の中は、URL の順（要約の無い差分だけは、足した行と消した行の
/// 多い順）。
pub fn toc(detail: &Detail) -> Vec<TocRow> {
    let changed = detail.pages.iter().enumerate().map(|(at, page)| {
        let (rank, mark) = match (page.state.as_str(), &page.significance) {
            ("prev_missing", _) => (5, Mark::PrevMissing),
            (_, None) => (4, Mark::DiffOnly),
            (_, Some(significance)) => {
                let rank = match significance {
                    Significance::Content => 1,
                    Significance::Minor => 2,
                    Significance::None => 3,
                    Significance::Other(_) => 4,
                };
                (rank, Mark::Significance(significance.clone()))
            }
        };
        TocRow {
            id: page.id().map(str::to_owned),
            url: page.url.clone(),
            mark,
            entry: Entry::Changed(at),
            rank,
            size: page.added + page.removed,
        }
    });
    let same = detail
        .unchanged
        .iter()
        .enumerate()
        .map(|(at, page)| TocRow {
            id: page
                .after
                .as_ref()
                .or(page.before.as_ref())
                .map(|archive| archive.archive.clone()),
            url: page.url.clone(),
            mark: Mark::Same,
            entry: Entry::Same(at),
            rank: 6,
            size: 0,
        });
    let mut rows: Vec<TocRow> = changed.chain(same).collect();
    // 並べ替えは、安定（同じ順・同じ URL の行は、答えの並びのまま）。URL は、UTF-16 の単位の順（capture-workbench の
    // 字の比べと、同じ順）。
    rows.sort_by(|a, b| {
        a.rank
            .cmp(&b.rank)
            .then_with(|| {
                if a.rank == 4 {
                    b.size.cmp(&a.size)
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .then_with(|| a.url.encode_utf16().cmp(b.url.encode_utf16()))
    });
    rows
}

/// 右に出す行の、目次の中の位置と、名指したのに無かったか。名指しが目次に在れば、それ。無ければ、「同じ」でない
/// 先頭（みな同じなら、無い）。
pub fn pick(toc: &[TocRow], page: Option<&str>) -> (Option<usize>, bool) {
    let named = page.and_then(|page| toc.iter().position(|row| row.id.as_deref() == Some(page)));
    match named {
        Some(at) => (Some(at), false),
        None => (toc.iter().position(|row| !row.same()), page.is_some()),
    }
}

/// 前と次のページ（目次の中の位置）と、何番目か（1 から）・違ったページの数。「同じ」は、飛ばす。「同じ」を開いている
/// 時は、番号が無い。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Neighbors {
    pub prev: Option<usize>,
    pub next: Option<usize>,
    pub index: Option<usize>,
    pub total: usize,
}

pub fn neighbors(toc: &[TocRow], at: Option<usize>) -> Neighbors {
    let changed: Vec<usize> = (0..toc.len()).filter(|at| !toc[*at].same()).collect();
    let place = at.and_then(|at| changed.iter().position(|each| *each == at));
    Neighbors {
        prev: place
            .filter(|place| *place > 0)
            .map(|place| changed[place - 1]),
        next: place.and_then(|place| changed.get(place + 1).copied()),
        index: place.map(|place| place + 1),
        total: changed.len(),
    }
}

/// 差分の行を、頭の記号（`-`・`+`・空白）と、その後の字に分ける。
pub fn hunk_line(line: &str) -> (char, &str) {
    let mut letters = line.chars();
    match letters.next() {
        Some(sign @ ('-' | '+')) => (sign, letters.as_str()),
        Some(_) => (' ', letters.as_str()),
        None => (' ', ""),
    }
}

/// 引用を含む、最初の足した行か消した行（かたまりの番号と、行の番号）。無ければ、`None`（照らしで外れた引用）。
pub fn quote_line(hunks: &[Vec<String>], quote: &str) -> Option<(usize, usize)> {
    hunks.iter().enumerate().find_map(|(h, hunk)| {
        hunk.iter().enumerate().find_map(|(l, line)| {
            let (sign, text) = hunk_line(line);
            (sign != ' ' && text.contains(quote)).then_some((h, l))
        })
    })
}

/// 回の変化の、言い方の分け（字と色は、画面が決める）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said<'a> {
    /// 比べている。
    Comparing,
    /// 初回（前の回が無い）。
    NoPrevious,
    /// 変化なし。
    Unchanged,
    /// 差分あり（要約なし）。
    Diffed,
    /// 差分あり（要約している）。
    Summarizing,
    /// 差分あり（要約が、月の上限で止まっている）。
    BudgetWait,
    /// 差分あり（要約に失敗した）。
    Failed,
    /// 要約が付いた（重さ）。
    Summarized(&'a Significance),
    /// 要約は付いたが、重さが無い（1 行の文だけ）。
    Headline(&'a str),
    /// 要約なし。
    NoSummary,
    /// 知らない様子（届いた字のまま）。
    Other(&'a str),
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn page(
        url: &str,
        state: &str,
        significance: Option<&str>,
        size: (u64, u64),
        after: Option<&str>,
    ) -> Value {
        json!({
            "url": url, "stage": null, "state": state, "added": size.0, "removed": size.1,
            "hunks": [[" same", "-old line", "+new line"], ["+tail"]],
            "significance": significance, "headline": significance.map(|_| "要約の 1 行"),
            "quotes": [{ "text": "new", "verified": true }, { "text": "gone", "verified": false }],
            "before": { "archiveId": format!("b-{url}"), "browserhiveVersion": "35.1.1" },
            "after": after.map(|id| json!({ "archiveId": id, "browserhiveVersion": "35.1.2" })),
        })
    }

    fn sample() -> Detail {
        let body = json!({
            "crawlId": "c-1", "scheduleId": "5b0c0003-6a1e", "scheduleName": null,
            "startedAt": "2026-12-30T19:05:00.000Z", "scheduledFor": "2026-12-30T19:00:00.000Z",
            "prev": { "crawlId": "c-0", "startedAt": "2026-12-29T19:00:10.000Z", "scheduledFor": null },
            "state": "summarized", "pagesCompared": 9, "pagesChanged": 5,
            "significance": "content", "headline": "回の 1 行", "error": null, "restricted": false,
            "summary": { "model": "claude", "promptVersion": 3, "usd": 0.0123 },
            "pages": [
                page("https://example.com/z", "diffed", Some("minor"), (1, 1), Some("a-z")),
                page("https://example.com/big", "diffed", None, (9, 9), Some("a-big")),
                page("https://example.com/new", "prev_missing", None, (0, 0), Some("a-new")),
                page("https://example.com/a", "diffed", Some("content"), (2, 0), Some("a-a")),
                page("https://example.com/small", "diffed", None, (1, 0), None),
                page("https://example.com/none", "diffed", Some("none"), (1, 1), Some("a-none")),
            ],
            "unchanged": [
                { "url": "https://example.com/same-b", "before": { "archiveId": "b-s2" }, "after": { "archiveId": "a-s2" } },
                { "url": "https://example.com/same-a", "before": { "archiveId": "b-s1" }, "after": { "archiveId": "a-s1" } },
            ],
        });
        detail(&body.to_string()).expect("読める")
    }

    #[test]
    fn 回の一覧と_回_1_本を読む() {
        let runs = list(
            &json!({ "runs": [
                { "crawlId": "c-2", "scheduleId": "5b0c0003-6a1e", "scheduleName": "毎朝", "startedAt": "2026-12-30T19:00:20.000Z",
                  "scheduledFor": "2026-12-30T19:00:00.000Z", "state": "unchanged", "pagesCompared": 4, "pagesChanged": 0,
                  "significance": null, "headline": null, "error": null, "restricted": true },
                { "crawlId": "c-1", "scheduleId": "5b0c0003-6a1e", "scheduleName": null, "startedAt": "2026-12-29T20:30:00.000Z",
                  "scheduledFor": "2026-12-29T19:00:00.000Z", "state": "failed", "pagesCompared": 4, "pagesChanged": 1,
                  "error": "claude failed" },
            ] })
            .to_string(),
        )
        .expect("読める");
        assert_eq!(runs[0].schedule, "毎朝");
        assert!(runs[0].restricted);
        // 1 分未満の遅れは、言わない。
        assert_eq!(runs[0].delay(), None);
        assert_eq!(runs[0].change.kind(), Kind::Ok);
        // 名の無い予定は、id の頭 8 字。
        assert_eq!(runs[1].schedule, "5b0c0003");
        assert_eq!(runs[1].delay(), Some(Span::Hours(1)));
        assert_eq!(runs[1].change.kind(), Kind::Bad);
        assert_eq!(runs[1].error.as_deref(), Some("claude failed"));
        assert_eq!(list("{}"), Err(Unreadable("changes.runs".to_owned())));
        assert_eq!(
            list(r#"{"runs":[{"crawlId":"c"}]}"#),
            Err(Unreadable("changes.runs[0].state".to_owned()))
        );

        let detail = sample();
        assert_eq!(detail.run.crawl, "c-1");
        assert_eq!(detail.run.delay(), Some(Span::Minutes(5)));
        assert!(detail.prev_started_ms.is_some());
        let summary = detail.summary.as_ref().expect("要約の出どころ");
        assert_eq!(
            (summary.model.as_str(), summary.prompt_version.as_str()),
            ("claude", "3")
        );
        assert_eq!(detail.pages[0].versions(), Some(("35.1.1", "35.1.2")));
        assert_eq!(detail.pages[4].versions(), None);
        // 今回の WACZ が無いページは、前の WACZ の id で名指す。
        assert_eq!(detail.pages[4].id(), Some("b-https://example.com/small"));
        assert_eq!(detail.pages[0].quotes.len(), 2);
        assert_eq!(
            detail_path("c-1").as_deref(),
            Some("/api/crawls/c-1/changes")
        );
        assert_eq!(detail_path("a/b"), None);
    }

    #[test]
    fn 目次は_重さの順に並べ_名指しと_前後を引く() {
        let detail = sample();
        let toc = toc(&detail);
        let urls: Vec<&str> = toc
            .iter()
            .map(|row| row.url.trim_start_matches("https://example.com/"))
            .collect();
        // 中身の変化 → 小さい変化 → 変化なし → 要約の無い差分（行の多い順）→ 前の回に無い → 同じ（URL の順）。
        assert_eq!(
            urls,
            ["a", "z", "none", "big", "small", "new", "same-a", "same-b"]
        );
        assert_eq!(toc[0].mark, Mark::Significance(Significance::Content));
        assert_eq!(toc[3].mark, Mark::DiffOnly);
        assert_eq!(toc[5].mark.kind(), Kind::Bad);
        assert!(toc[6].same() && !toc[5].same());
        // 名指しが在れば、それ。無ければ、先頭（名指したのに無い、と言う）。
        assert_eq!(pick(&toc, Some("a-z")), (Some(1), false));
        assert_eq!(pick(&toc, Some("a-s1")), (Some(6), false));
        assert_eq!(pick(&toc, None), (Some(0), false));
        assert_eq!(pick(&toc, Some("gone")), (Some(0), true));
        // みな同じなら、右に出す行が無い。
        let same_only: Vec<TocRow> = toc.iter().filter(|row| row.same()).cloned().collect();
        assert_eq!(pick(&same_only, None), (None, false));
        // 前と次は、「同じ」を飛ばす。「同じ」を開いている時は、番号が無い。
        assert_eq!(
            neighbors(&toc, Some(0)),
            Neighbors {
                prev: None,
                next: Some(1),
                index: Some(1),
                total: 6
            }
        );
        assert_eq!(
            neighbors(&toc, Some(5)),
            Neighbors {
                prev: Some(4),
                next: None,
                index: Some(6),
                total: 6
            }
        );
        assert_eq!(
            neighbors(&toc, Some(6)),
            Neighbors {
                prev: None,
                next: None,
                index: None,
                total: 6
            }
        );
        assert_eq!(neighbors(&toc, None).total, 6);
    }

    #[test]
    fn 差分の行を分け_引用の在る行を引く() {
        assert_eq!(hunk_line("-old"), ('-', "old"));
        assert_eq!(hunk_line("+新しい"), ('+', "新しい"));
        assert_eq!(hunk_line(" same"), (' ', "same"));
        assert_eq!(hunk_line("xodd"), (' ', "odd"));
        assert_eq!(hunk_line(""), (' ', ""));
        let hunks = sample().pages[0].hunks.clone();
        assert_eq!(quote_line(&hunks, "new"), Some((0, 2)));
        assert_eq!(quote_line(&hunks, "tail"), Some((1, 0)));
        // 文脈の行だけに在る字は、当てない。
        assert_eq!(quote_line(&hunks, "same"), None);
        assert_eq!(quote_line(&hunks, "gone"), None);
    }

    #[test]
    fn 変化の道が無い_404_を見分ける() {
        assert!(no_route(
            404,
            r#"{"message":"Route GET:/api/changes not found","error":"Not Found"}"#
        ));
        assert!(no_route(404, ""));
        assert!(!no_route(404, r#"{"error":"not found"}"#));
        assert!(!no_route(403, "{}"));
    }

    #[test]
    fn 回の変化を読んで_言い方に分ける() {
        let read = |json: &str| Change::read(serde_json::from_str::<Value>(json).ok().as_ref());
        assert_eq!(read("null"), None);
        assert_eq!(read("{}"), None);
        let diffed =
            read(r#"{"state":"diffed","pagesChanged":2,"pagesCompared":9}"#).expect("読める");
        assert_eq!((diffed.changed, diffed.compared), (2, 9));
        assert_eq!(diffed.said(), Said::Diffed);
        assert!(!diffed.stalled());
        let waiting =
            read(r#"{"state":"budget_wait","pagesChanged":1,"pagesCompared":1}"#).expect("読める");
        assert!(waiting.stalled());
        let content = read(
            r#"{"state":"summarized","pagesChanged":1,"pagesCompared":3,"significance":"content","headline":"h"}"#,
        )
        .expect("読める");
        assert_eq!(content.said(), Said::Summarized(&Significance::Content));
        let headline =
            read(r#"{"state":"summarized","significance":null,"headline":"h"}"#).expect("読める");
        assert_eq!(headline.said(), Said::Headline("h"));
        let none = read(r#"{"state":"summarized"}"#).expect("読める");
        assert_eq!(none.said(), Said::NoSummary);
        let later = read(r#"{"state":"later"}"#).expect("読める");
        assert_eq!(later.said(), Said::Other("later"));
        let odd = read(r#"{"state":"summarized","significance":"huge"}"#).expect("読める");
        assert_eq!(
            odd.said(),
            Said::Summarized(&Significance::Other("huge".to_owned()))
        );
    }
}
