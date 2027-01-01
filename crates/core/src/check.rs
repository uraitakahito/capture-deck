//! 検証の報告（wacz-validator の答え）を読む所と、画面に出す形にする決め。
//!
//! 決めは、capture-workbench の検証の画面（`public/check.js`）と同じ:
//! - **数は、rule で数える。** 報告の `summary` は、単位が混ざる（`passed` は rule の数、`failed` は指摘の数）ので、読むのは
//!   かかった時間だけ。
//! - **合格だけを見せない。** 警告の rule が在れば、問題なしと言わない。知らない結果の rule が在る時も、言わない
//!   （検証器が新しく言い始めた事を、黙って消さない）。
//! - rule の説明・指摘の文・出典は、検証器が解いて返した字を、そのまま出す。ここが持つのは、並べ方と、数え方だけ。
use serde_json::Value;

use crate::ledger::Unreadable;

/// rule 1 本の結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// error を 1 件以上出した。
    Failed,
    /// error は無く、warning を 1 件以上出した。
    Warned,
    /// info だけを出した。
    Noted,
    /// 指摘を 1 件も出さなかった。
    Passed,
    /// 走らせなかった（訳は [`NotRun`]）。
    Skipped,
    /// この profile では、走らせない。
    Excluded,
    /// 知らない結果（答えの字のまま）。
    Other(String),
}

impl Outcome {
    fn parse(text: &str) -> Self {
        match text {
            "failed" => Self::Failed,
            "warned" => Self::Warned,
            "noted" => Self::Noted,
            "passed" => Self::Passed,
            "skipped" => Self::Skipped,
            "excluded" => Self::Excluded,
            other => Self::Other(other.to_owned()),
        }
    }

    /// 走らせた rule の結果か（走らせなかったのは、`skipped` と `excluded`）。
    pub fn ran(&self) -> bool {
        !matches!(self, Self::Skipped | Self::Excluded)
    }

    /// 印。知らない結果は `?`。
    pub fn glyph(&self) -> &'static str {
        match self {
            Self::Failed => "✕",
            Self::Warned => "!",
            Self::Noted => "i",
            Self::Passed => "✓",
            Self::Skipped | Self::Excluded => "–",
            Self::Other(_) => "?",
        }
    }

    /// 最初から開いておく rule か（落ちた・警告・知らない結果）。
    pub fn opens_first(&self) -> bool {
        matches!(self, Self::Failed | Self::Warned | Self::Other(_))
    }

    /// 並べる順（重い物が上。知らない結果は、落ちたと警告の間）。
    fn rank(&self) -> u8 {
        match self {
            Self::Failed => 0,
            Self::Other(_) => 1,
            Self::Warned => 2,
            Self::Noted => 3,
            Self::Passed | Self::Skipped | Self::Excluded => 4,
        }
    }
}

/// rule の指摘の数（重さごと）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub error: u64,
    pub warning: u64,
    pub info: u64,
}

impl Counts {
    /// 1 行の字（`error 3 · warning 1`）。0 件の重さは出さない。指摘が無ければ、空。
    pub fn text(&self) -> String {
        [
            ("error", self.error),
            ("warning", self.warning),
            ("info", self.info),
        ]
        .iter()
        .filter(|(_, count)| *count > 0)
        .map(|(name, count)| format!("{name} {count}"))
        .collect::<Vec<_>>()
        .join(" · ")
    }
}

/// 出典（名と URL）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doc {
    pub label: String,
    pub url: String,
}

/// rule 1 本の結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    /// 名（`<範囲>/<短い名>`）。
    pub name: String,
    pub outcome: Outcome,
    pub counts: Counts,
    /// 仕様の強さ（`MUST`・`SHOULD` など。答えの字のまま）。
    pub conformance: String,
    /// 説明（検証器が、頼んだ言語で解いた字）。
    pub description: String,
    pub docs: Vec<Doc>,
    /// 走らせなかった訳。
    pub not_run: Option<NotRun>,
}

/// 走らせなかった訳。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotRun {
    /// この profile では、見ない。
    Excluded,
    /// BrowserHive を名乗らない WACZ なので、見なかった。
    NotDeclared,
    /// 包んだ束なので、外では見なかった（中の WACZ 1 本ずつで見る）。
    MultiWacz,
    /// バージョンの条件（持つ字。分からなければ `?`）の外なので、見なかった。訳の無い答えも、こう読む。
    Version(String),
}

/// 指摘の重さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Info,
    /// 知らない重さ（警告と同じに出す）。
    Other,
}

/// 指摘 1 件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    /// 出した rule の名。
    pub rule: String,
    pub severity: Severity,
    /// 文（検証器が、頼んだ言語で解いた字）。
    pub message: String,
    /// 場所の字（`<entry>:<行> @<byte の位置>`。entry が分からなければ、無い）。
    pub place: Option<String>,
    /// 場所の、WACZ の中のファイルの path（分からなければ、無い）と、行（1 始まり。分からなければ、無い）。
    pub entry: Option<String>,
    pub line: Option<u64>,
    /// 仕様の節の URL。
    pub spec_url: Option<String>,
    /// 詳しい物（JSON を、字にした物）。
    pub details: Option<String>,
}

/// WACZ の中のファイル 1 つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    /// 在るか（無いのは、在るはずなのに無い物）。
    pub present: bool,
    /// 伸ばした大きさ（byte）。
    pub size: Option<u64>,
    /// 指摘が在るか。
    pub issues: bool,
    /// ZIP の圧縮の方式の番号（0 = STORE・8 = DEFLATE）。
    pub codec: Option<u64>,
    /// なぜ、在るはずか（`datapackage`・`wacz-spec`。ZIP に在るだけの物は、空）と、仕様の節。
    pub expected_by: Vec<String>,
    pub expected_section: Option<String>,
    /// このファイルの指摘の、いちばん重い物（誤りか、警告。どちらも無ければ、無い）。
    pub worst: Option<Severity>,
}

impl Entry {
    /// 印を付けるか（欠けている・指摘が在る）。
    pub fn flagged(&self) -> bool {
        !self.present || self.issues
    }
}

/// 検証の報告の、画面が出す所。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// 検証器のバージョン。
    pub version: String,
    /// 検証した profile の名（答えの字。無ければ `?`）。
    pub profile: String,
    /// かかった時間（ミリ秒）。
    pub duration_ms: Option<u64>,
    /// rule ごとの結果。持たない報告（古い検証器）は、無い。
    pub rules: Option<Vec<Rule>>,
    pub issues: Vec<Issue>,
    pub entries: Vec<Entry>,
    /// WARC のレコードの数・相手の host の数（答えに在る時だけ）。
    pub records: Option<u64>,
    pub hosts: Option<usize>,
    /// WARC の本の、warcinfo の記録（本の中の順。持たない報告は、空）。
    pub warcinfo: Vec<Warcinfo>,
}

/// 0 以上の整数として読む。
fn whole(value: Option<&Value>) -> Option<u64> {
    value
        .and_then(Value::as_f64)
        .filter(|number| number.fract() == 0.0 && (0.0..=9_007_199_254_740_991.0).contains(number))
        .map(|number| number as u64)
}

/// `POST /wacz/<id>/validate` の答えを読む。
pub fn report(json: &str) -> Result<Report, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("report".to_owned()))?;
    let text =
        |value: &Value, name: &str| value.get(name).and_then(Value::as_str).map(str::to_owned);
    let version = text(&body, "validatorVersion")
        .ok_or_else(|| Unreadable("report.validatorVersion".to_owned()))?;
    let list = |name: &str| {
        body.get(name)
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
    };
    let rules = match body.get("rules").and_then(Value::as_array) {
        None => None,
        Some(rules) => Some(
            rules
                .iter()
                .enumerate()
                .map(|(at, item)| rule(at, item))
                .collect::<Result<Vec<_>, _>>()?,
        ),
    };
    Ok(Report {
        version,
        profile: body
            .get("profile")
            .and_then(|profile| text(profile, "name"))
            .unwrap_or_else(|| "?".to_owned()),
        duration_ms: body
            .get("summary")
            .and_then(|summary| summary.get("durationMs"))
            .and_then(Value::as_f64)
            .filter(|ms| ms.is_finite() && *ms >= 0.0)
            .map(|ms| ms.round() as u64),
        rules,
        issues: list("issues").iter().filter_map(issue).collect(),
        entries: list("entries").iter().filter_map(entry).collect(),
        records: whole(
            body.get("stats")
                .and_then(|stats| stats.get("warcRecordCount")),
        ),
        hosts: body
            .get("stats")
            .and_then(|stats| stats.get("hosts"))
            .and_then(Value::as_array)
            .map(Vec::len),
        warcinfo: list("warcinfo").iter().filter_map(warcinfo).collect(),
    })
}

fn rule(at: usize, item: &Value) -> Result<Rule, Unreadable> {
    let text = |name: &str| item.get(name).and_then(Value::as_str);
    let name = text("rule").ok_or_else(|| Unreadable(format!("report.rules[{at}].rule")))?;
    let outcome = Outcome::parse(text("outcome").unwrap_or(""));
    let count =
        |name: &str| whole(item.get("counts").and_then(|counts| counts.get(name))).unwrap_or(0);
    let not_run = match outcome {
        Outcome::Excluded => Some(NotRun::Excluded),
        Outcome::Skipped => Some(match text("reason") {
            Some("not-declared") => NotRun::NotDeclared,
            Some("multi-wacz-package") => NotRun::MultiWacz,
            _ => NotRun::Version(text("range").unwrap_or("?").to_owned()),
        }),
        _ => None,
    };
    Ok(Rule {
        name: name.to_owned(),
        outcome,
        counts: Counts {
            error: count("error"),
            warning: count("warning"),
            info: count("info"),
        },
        conformance: text("conformance").unwrap_or("").to_owned(),
        description: text("description").unwrap_or("").to_owned(),
        docs: docs(item),
        not_run,
    })
}

/// 出典の一覧（http・https の URL の物だけ）。
fn docs(item: &Value) -> Vec<Doc> {
    item.get("docs")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter_map(|doc| {
            let url = doc
                .get("url")
                .and_then(Value::as_str)
                .filter(|url| is_web(url))?;
            let label = doc.get("label").and_then(Value::as_str).unwrap_or(url);
            Some(Doc {
                label: label.to_owned(),
                url: url.to_owned(),
            })
        })
        .collect()
}

/// 新しいタブで開いてよい URL か（http・https だけ。報告の中の URL を、そのまま開くので、ほかの scheme を通さない）。
pub fn is_web(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// 指摘 1 件を読む。rule の名か、文の無い物は、読まない。
fn issue(item: &Value) -> Option<Issue> {
    let text = |name: &str| item.get(name).and_then(Value::as_str);
    let location = item.get("location");
    let entry = location
        .and_then(|location| location.get("entry"))
        .and_then(Value::as_str);
    // 行は 1 始まり。0 と、整数でない物は、出さない。
    let line = whole(location.and_then(|location| location.get("line"))).filter(|line| *line > 0);
    let place = entry.map(|entry| {
        let offset = whole(location.and_then(|location| location.get("offset")));
        let mut place = entry.to_owned();
        if let Some(line) = line {
            place.push_str(&format!(":{line}"));
        }
        if let Some(offset) = offset {
            place.push_str(&format!(" @{offset}"));
        }
        place
    });
    Some(Issue {
        rule: text("rule")?.to_owned(),
        severity: match text("severity") {
            Some("error") => Severity::Error,
            Some("warning") => Severity::Warning,
            Some("info") => Severity::Info,
            _ => Severity::Other,
        },
        message: text("message")?.to_owned(),
        place,
        entry: entry.map(str::to_owned),
        line: line.filter(|_| entry.is_some()),
        spec_url: text("specUrl").filter(|url| is_web(url)).map(str::to_owned),
        details: item
            .get("details")
            .filter(|details| !details.is_null())
            .and_then(|details| serde_json::to_string_pretty(details).ok()),
    })
}

fn entry(item: &Value) -> Option<Entry> {
    let issues = item
        .get("issues")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let has = |severity: &str| {
        issues
            .iter()
            .any(|issue| issue.get("severity").and_then(Value::as_str) == Some(severity))
    };
    let worst = if has("error") {
        Some(Severity::Error)
    } else if has("warning") {
        Some(Severity::Warning)
    } else {
        None
    };
    Some(Entry {
        path: item.get("path").and_then(Value::as_str)?.to_owned(),
        present: item.get("present").and_then(Value::as_bool)?,
        size: whole(item.get("uncompressedSize")),
        issues: !issues.is_empty(),
        codec: whole(item.get("compressionMethod")),
        expected_by: item
            .get("expectedBy")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .filter_map(|by| by.as_str().map(str::to_owned))
            .collect(),
        expected_section: item
            .get("expectedSection")
            .and_then(Value::as_str)
            .map(str::to_owned),
        worst,
    })
}

/// warcinfo の記録の、欄 1 つ（名前と値は、WARC が書いたまま）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WarcinfoField {
    pub name: String,
    pub value: String,
    /// 名前が、Dublin Core の語か、WARC の warcinfo の欄の時の、表示名と、その定義の URL（検証器が決める）。
    pub label: Option<String>,
    pub reference: Option<String>,
}

/// WARC の本の、warcinfo の記録 1 件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warcinfo {
    /// どの本（WACZ の中の path）の、何件目か。
    pub entry: String,
    pub index: u64,
    pub date: Option<String>,
    pub content_type: Option<String>,
    /// 本文を、欄に分けた物。分けなかった記録（型が違う・大きすぎる）は、無い。
    pub fields: Option<Vec<WarcinfoField>>,
}

fn warcinfo(item: &Value) -> Option<Warcinfo> {
    let text =
        |value: &Value, name: &str| value.get(name).and_then(Value::as_str).map(str::to_owned);
    let fields = item.get("fields").and_then(Value::as_array).map(|fields| {
        fields
            .iter()
            .filter_map(|field| {
                Some(WarcinfoField {
                    name: text(field, "name")?,
                    value: text(field, "value")?,
                    label: text(field, "label"),
                    // 定義の URL は、http・https の物だけを持つ。
                    reference: text(field, "ref").filter(|url| is_web(url)),
                })
            })
            .collect()
    });
    Some(Warcinfo {
        entry: text(item, "entry")?,
        index: whole(item.get("index"))?,
        date: text(item, "date"),
        content_type: text(item, "contentType"),
        fields,
    })
}

/// 指摘の場所を開く、WACZ の中身の画面（中のファイルと、行が分かれば、その行。報告の行は 1 始まりで、画面の行は
/// 0 始まり）。場所の無い指摘と、URL に書けない形の id・path は、`None`。byte の位置で開く URL は、無い。
pub fn place_screen(archive: &str, issue: &Issue) -> Option<crate::screen::Screen> {
    let entry = issue.entry.as_deref()?;
    (crate::screen::is_id(archive) && crate::wacz::is_path(entry)).then(|| {
        crate::screen::Screen::Wacz {
            archive: archive.to_owned(),
            path: Some(entry.to_owned()),
            line: issue.line.map(|line| line - 1),
        }
    })
}

/// 結果ごとの rule の数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub failed: usize,
    pub warned: usize,
    pub noted: usize,
    pub passed: usize,
    pub skipped: usize,
    pub excluded: usize,
    /// 知らない結果（黙って捨てない）。
    pub other: usize,
}

/// 結果ごとに数える。
pub fn tally(rules: &[Rule]) -> Tally {
    let mut tally = Tally::default();
    for rule in rules {
        *match rule.outcome {
            Outcome::Failed => &mut tally.failed,
            Outcome::Warned => &mut tally.warned,
            Outcome::Noted => &mut tally.noted,
            Outcome::Passed => &mut tally.passed,
            Outcome::Skipped => &mut tally.skipped,
            Outcome::Excluded => &mut tally.excluded,
            Outcome::Other(_) => &mut tally.other,
        } += 1;
    }
    tally
}

/// 1 本の検証の結論。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// rule ごとの結果を持たない報告（検証器が古い）。
    Stale,
    /// 落ちた rule が在る（その数）。
    Failed(usize),
    /// 警告の rule か、知らない結果の rule が在る（合わせた数）。
    Warned(usize),
    /// 問題なし。
    Ok,
}

/// 結論を決める。
pub fn verdict(report: &Report) -> Verdict {
    let Some(rules) = &report.rules else {
        return Verdict::Stale;
    };
    let tally = tally(rules);
    if tally.failed > 0 {
        Verdict::Failed(tally.failed)
    } else if tally.warned > 0 || tally.other > 0 {
        Verdict::Warned(tally.warned + tally.other)
    } else {
        Verdict::Ok
    }
}

/// 頭の帯の部品。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Band {
    Failed,
    Warned,
    Other,
    Noted,
    Passed,
    /// 見なかった（走らせなかった rule を、1 つにまとめる）。
    NotRun,
    /// rule の全部の数。
    Total,
}

/// 頭の帯（部品と、その数）。0 の部品は出さない。最後は、いつも全部の数。
pub fn band(rules: &[Rule]) -> Vec<(Band, usize)> {
    let tally = tally(rules);
    let mut parts: Vec<_> = [
        (Band::Failed, tally.failed),
        (Band::Warned, tally.warned),
        (Band::Other, tally.other),
        (Band::Noted, tally.noted),
        (Band::Passed, tally.passed),
        (Band::NotRun, tally.skipped + tally.excluded),
    ]
    .into_iter()
    .filter(|(_, count)| *count > 0)
    .collect();
    parts.push((Band::Total, rules.len()));
    parts
}

/// rule の範囲（名の `/` の前。`cdxj/warc-offsets` → `cdxj`）。
pub fn area_of(rule: &str) -> &str {
    rule.split_once('/').map_or(rule, |(area, _)| area)
}

/// 範囲ごとの rule の束。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group<'a> {
    pub area: &'a str,
    pub rules: Vec<&'a Rule>,
}

/// rule を、範囲ごとに束ねる。答えは、走らせた rule の束と、走らせなかった rule の束。
///
/// 範囲の並びは、報告に最初に出た順。束の中は、走らせた rule を重い順に、同じ結果の中は、報告の順に。
pub fn groups(rules: &[Rule]) -> (Vec<Group<'_>>, Vec<Group<'_>>) {
    let mut order: Vec<&str> = Vec::new();
    for rule in rules {
        if !order.contains(&area_of(&rule.name)) {
            order.push(area_of(&rule.name));
        }
    }
    let bundle = |ran: bool| {
        order
            .iter()
            .map(|area| {
                let mut picked: Vec<&Rule> = rules
                    .iter()
                    .filter(|rule| area_of(&rule.name) == *area && rule.outcome.ran() == ran)
                    .collect();
                // 並べ替えは、同じ順位の物の順を保つ（報告の順）。
                picked.sort_by_key(|rule| rule.outcome.rank());
                Group {
                    area,
                    rules: picked,
                }
            })
            .filter(|group| !group.rules.is_empty())
            .collect::<Vec<_>>()
    };
    (bundle(true), bundle(false))
}

/// この rule の指摘（報告の並びのまま）。
pub fn issues_of<'a>(report: &'a Report, rule: &'a str) -> impl Iterator<Item = &'a Issue> {
    report.issues.iter().filter(move |issue| issue.rule == rule)
}

/// 中のファイルのうち、印を付ける物の数。
pub fn flagged_entries(entries: &[Entry]) -> usize {
    entries.iter().filter(|entry| entry.flagged()).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule_item(name: &str, outcome: &str) -> Value {
        serde_json::json!({
            "rule": name,
            "outcome": outcome,
            "counts": { "error": u8::from(outcome == "failed"), "warning": u8::from(outcome == "warned"), "info": 0 },
            "conformance": "MUST",
            "descriptionKey": "rules.x",
            "description": format!("{name} の説明"),
            "docs": [{ "label": "WACZ §5", "url": "https://example.com/spec#5" }],
        })
    }

    fn answer(rules: &[Value]) -> Value {
        serde_json::json!({
            "validatorVersion": "0.63.0",
            "profile": { "name": "spec" },
            "source": { "kind": "http", "url": "https://example.com/a.wacz" },
            "summary": { "passed": 1, "failed": 2, "warnings": 0, "info": 0, "durationMs": 41.6 },
            "issues": [
                {
                    "rule": "cdxj/offsets", "severity": "error", "messageKey": "x", "message": "位置が合わない",
                    "location": { "entry": "indexes/index.cdx", "line": 3, "offset": 120 },
                    "specUrl": "https://example.com/spec#cdxj", "details": { "want": 1 },
                },
                { "rule": "cdxj/offsets", "severity": "warning", "message": "並びが違う", "location": { "entry": "indexes/index.cdx", "line": 0 } },
                { "rule": "package/files", "severity": "fatal", "message": "場所の無い指摘", "specUrl": "javascript:alert(1)" },
                { "rule": "no-message", "severity": "info" },
            ],
            "entries": [
                { "path": "datapackage.json", "present": true, "uncompressedSize": 812, "compressionMethod": 0, "expectedBy": [], "issues": [] },
                { "path": "indexes/index.cdx", "present": true, "uncompressedSize": 90, "compressionMethod": 8, "expectedBy": ["datapackage"], "issues": [{ "rule": "cdxj/offsets", "severity": "warning" }, { "rule": "cdxj/offsets", "severity": "error" }] },
                { "path": "pages/pages.jsonl", "present": false, "expectedBy": ["datapackage", "wacz-spec"], "expectedSection": "5.2.3", "issues": [] },
            ],
            "warcinfo": [
                { "entry": "archive/data.warc.gz", "index": 1, "date": "2026-12-01T00:00:00Z", "contentType": "application/warc-fields", "fields": [
                    { "name": "software", "value": "BrowserHive/35", "label": "WARC software", "ref": "https://example.com/warc#software" },
                    { "name": "x-own", "value": "1", "ref": "javascript:alert(1)" },
                    { "name": "no-value" },
                ] },
                { "entry": "archive/data.warc.gz", "index": 9, "contentType": "text/plain" },
                { "index": 3 },
            ],
            "rules": rules,
            "stats": { "warcRecordCount": 12, "warcArchiveBytes": 3456, "hosts": ["example.com", "example.org"] },
        })
    }

    fn read(rules: &[Value]) -> Report {
        report(&answer(rules).to_string()).unwrap()
    }

    #[test]
    fn 報告を読む() {
        let mut skipped = rule_item("browserhive/profile", "skipped");
        skipped["reason"] = serde_json::json!("profile-version");
        skipped["range"] = serde_json::json!(">=1.11.0");
        let read = read(&[rule_item("cdxj/offsets", "failed"), skipped]);
        assert_eq!(
            (
                read.version.as_str(),
                read.profile.as_str(),
                read.duration_ms
            ),
            ("0.63.0", "spec", Some(42))
        );
        assert_eq!((read.records, read.hosts), (Some(12), Some(2)));
        let rules = read.rules.as_ref().unwrap();
        assert_eq!(
            rules[0],
            Rule {
                name: "cdxj/offsets".to_owned(),
                outcome: Outcome::Failed,
                counts: Counts {
                    error: 1,
                    warning: 0,
                    info: 0
                },
                conformance: "MUST".to_owned(),
                description: "cdxj/offsets の説明".to_owned(),
                docs: vec![Doc {
                    label: "WACZ §5".to_owned(),
                    url: "https://example.com/spec#5".to_owned()
                }],
                not_run: None,
            }
        );
        assert_eq!(
            rules[1].not_run,
            Some(NotRun::Version(">=1.11.0".to_owned()))
        );
        // 指摘: 場所は「entry:行 @位置」。行 0 は出さない。http・https でない URL は、持たない。文の無い物は、読まない。
        assert_eq!(read.issues.len(), 3);
        assert_eq!(
            read.issues[0],
            Issue {
                rule: "cdxj/offsets".to_owned(),
                severity: Severity::Error,
                message: "位置が合わない".to_owned(),
                place: Some("indexes/index.cdx:3 @120".to_owned()),
                entry: Some("indexes/index.cdx".to_owned()),
                line: Some(3),
                spec_url: Some("https://example.com/spec#cdxj".to_owned()),
                details: Some("{\n  \"want\": 1\n}".to_owned()),
            }
        );
        assert_eq!(read.issues[1].place.as_deref(), Some("indexes/index.cdx"));
        // 場所から、WACZ の中身の画面を開ける（行は、0 始まりに直す）。場所の無い指摘は、開けない。
        let opens: Vec<Option<String>> = read
            .issues
            .iter()
            .map(|issue| place_screen("a-1", issue).map(|screen| screen.path()))
            .collect();
        assert_eq!(
            opens,
            [
                Some("/archive/a-1/indexes%2Findex.cdx:2".to_owned()),
                Some("/archive/a-1/indexes%2Findex.cdx".to_owned()),
                None
            ]
        );
        assert_eq!(place_screen("a.1", &read.issues[0]), None);
        assert_eq!(
            (
                read.issues[2].severity,
                &read.issues[2].place,
                &read.issues[2].spec_url
            ),
            (Severity::Other, &None, &None)
        );
        assert_eq!(issues_of(&read, "cdxj/offsets").count(), 2);
        assert_eq!(issues_of(&read, "cdxj").count(), 0);
        // 中のファイル: 欠けた物と、指摘の在る物に、印。
        assert_eq!(read.entries.len(), 3);
        assert_eq!(
            (read.entries[0].size, read.entries[0].flagged()),
            (Some(812), false)
        );
        assert_eq!(flagged_entries(&read.entries), 2);
        // 圧縮の方式・在るはずの訳・いちばん重い指摘（誤りが、警告より先）。
        assert_eq!(
            (read.entries[0].codec, read.entries[0].worst),
            (Some(0), None)
        );
        assert_eq!(
            (
                read.entries[1].codec,
                read.entries[1].worst,
                read.entries[1].expected_by.as_slice()
            ),
            (
                Some(8),
                Some(Severity::Error),
                &["datapackage".to_owned()][..]
            )
        );
        assert_eq!(
            (
                read.entries[2].expected_by.len(),
                read.entries[2].expected_section.as_deref(),
                read.entries[2].codec
            ),
            (2, Some("5.2.3"), None)
        );
        // warcinfo: 本と、何件目かの無い物は、読まない。定義の URL は、http・https の物だけ。値の無い欄は、読まない。
        assert_eq!(read.warcinfo.len(), 2);
        let first = &read.warcinfo[0];
        assert_eq!(
            (first.entry.as_str(), first.index, first.date.as_deref()),
            ("archive/data.warc.gz", 1, Some("2026-12-01T00:00:00Z"))
        );
        let fields = first.fields.as_deref().expect("欄に分けた");
        assert_eq!(fields.len(), 2);
        assert_eq!(
            (fields[0].label.as_deref(), fields[0].reference.as_deref()),
            (
                Some("WARC software"),
                Some("https://example.com/warc#software")
            )
        );
        assert_eq!((&fields[1].label, &fields[1].reference), (&None, &None));
        assert_eq!(
            (
                &read.warcinfo[1].fields,
                read.warcinfo[1].content_type.as_deref()
            ),
            (&None, Some("text/plain"))
        );
    }

    #[test]
    fn 走らせなかった訳を分ける() {
        let item = |outcome: &str, reason: Option<&str>, range: Option<&str>| {
            let mut item = rule_item("a/b", outcome);
            if let Some(reason) = reason {
                item["reason"] = serde_json::json!(reason);
            }
            if let Some(range) = range {
                item["range"] = serde_json::json!(range);
            }
            item
        };
        let read = read(&[
            item("excluded", None, None),
            item("skipped", Some("not-declared"), None),
            item("skipped", Some("multi-wacz-package"), None),
            item("skipped", Some("profile-version"), Some(">=2")),
            // 訳の無い、前のバージョンの答えは、バージョンの条件の外と読む。
            item("skipped", None, None),
            item("passed", Some("not-declared"), None),
        ]);
        let said: Vec<_> = read
            .rules
            .unwrap()
            .into_iter()
            .map(|rule| rule.not_run)
            .collect();
        assert_eq!(
            said,
            [
                Some(NotRun::Excluded),
                Some(NotRun::NotDeclared),
                Some(NotRun::MultiWacz),
                Some(NotRun::Version(">=2".to_owned())),
                Some(NotRun::Version("?".to_owned())),
                None,
            ]
        );
    }

    #[test]
    fn 結論は_落ちた_警告_問題なしの順に決める() {
        let of = |outcomes: &[&str]| {
            let rules: Vec<_> = outcomes
                .iter()
                .map(|outcome| rule_item("a/b", outcome))
                .collect();
            verdict(&read(&rules))
        };
        assert_eq!(
            of(&["passed", "failed", "warned", "failed"]),
            Verdict::Failed(2)
        );
        // 知らない結果は、警告に数える（問題なしと言わない）。
        assert_eq!(
            of(&["passed", "warned", "brand-new", "other"]),
            Verdict::Warned(3)
        );
        assert_eq!(of(&["passed", "noted", "skipped", "excluded"]), Verdict::Ok);
        assert_eq!(of(&[]), Verdict::Ok);
        // rule ごとの結果を持たない報告は、検証器が古い。
        let mut stale = answer(&[]);
        stale.as_object_mut().unwrap().remove("rules");
        assert_eq!(
            verdict(&report(&stale.to_string()).unwrap()),
            Verdict::Stale
        );
    }

    #[test]
    fn 帯は_0_の部品を出さず_最後に全部の数を出す() {
        let rules: Vec<_> = ["failed", "passed", "passed", "skipped", "excluded", "new"]
            .iter()
            .map(|outcome| rule_item("a/b", outcome))
            .collect();
        assert_eq!(
            band(read(&rules).rules.as_ref().unwrap()),
            [
                (Band::Failed, 1),
                (Band::Other, 1),
                (Band::Passed, 2),
                (Band::NotRun, 2),
                (Band::Total, 6)
            ]
        );
        assert_eq!(band(&[]), [(Band::Total, 0)]);
    }

    #[test]
    fn rule_を範囲ごとに束ね_重い順に並べる() {
        let rules = [
            rule_item("package/a", "passed"),
            rule_item("cdxj/a", "warned"),
            rule_item("package/b", "failed"),
            rule_item("cdxj/b", "new"),
            rule_item("package/c", "skipped"),
            rule_item("cdxj/c", "warned"),
            rule_item("lonely", "excluded"),
            rule_item("package/d", "noted"),
        ];
        let read = read(&rules);
        let (ran, not_run) = groups(read.rules.as_ref().unwrap());
        let names = |groups: &[Group<'_>]| -> Vec<(String, Vec<String>)> {
            groups
                .iter()
                .map(|group| {
                    (
                        group.area.to_owned(),
                        group.rules.iter().map(|rule| rule.name.clone()).collect(),
                    )
                })
                .collect()
        };
        let own = |area: &str, rules: &[&str]| {
            (
                area.to_owned(),
                rules
                    .iter()
                    .map(|rule| (*rule).to_owned())
                    .collect::<Vec<_>>(),
            )
        };
        // 範囲は、最初に出た順。束の中は、落ちた → 知らない結果 → 警告 → info だけ → 通った。同じ結果は、報告の順。
        assert_eq!(
            names(&ran),
            [
                own("package", &["package/b", "package/d", "package/a"]),
                own("cdxj", &["cdxj/b", "cdxj/a", "cdxj/c"]),
            ]
        );
        assert_eq!(
            names(&not_run),
            [own("package", &["package/c"]), own("lonely", &["lonely"])]
        );
    }

    #[test]
    fn 指摘の数を_1_行の字にする() {
        let text = |error, warning, info| {
            Counts {
                error,
                warning,
                info,
            }
            .text()
        };
        assert_eq!(text(3, 1, 0), "error 3 · warning 1");
        assert_eq!(text(0, 0, 2), "info 2");
        assert_eq!(text(0, 0, 0), "");
    }

    #[test]
    fn 読めない報告は_どの欄かを言う() {
        assert_eq!(report("<html>"), Err(Unreadable("report".to_owned())));
        assert_eq!(
            report("{}"),
            Err(Unreadable("report.validatorVersion".to_owned()))
        );
        assert_eq!(
            report(r#"{"validatorVersion":"1","rules":[{"outcome":"passed"}]}"#),
            Err(Unreadable("report.rules[0].rule".to_owned()))
        );
        // 欄の少ない報告も、読める分を読む。
        let thin = report(r#"{"validatorVersion":"1","rules":[{"rule":"a"}]}"#).unwrap();
        assert_eq!(thin.profile, "?");
        assert_eq!(
            thin.rules.unwrap()[0].outcome,
            Outcome::Other(String::new())
        );
    }
}
