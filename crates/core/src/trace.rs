//! 取り込み 1 回の「経緯」の画面（`/trace/<クロールの id>/<ページの id>`）の計算。
//!
//! capture-ledger の `GET /api/crawls/<id>/pages/<page>/trace` の答えを、1 本の時間軸に並べる形にするだけで、数え
//! 直しも、判断もしない。決めは、capture-workbench の `public/timeline.js` と同じ。
//!
//! ## 軸
//!
//! 軸の 0 は、ログの行の `ms` の起点（最初の行の `at − ms`。BrowserHive が、取り込みの要求を受けた時刻）。ログの無い
//! 取り込みでは、取り込みの長さの起点（`timestamp − captureProcessingTimeMs`）。
//!
//! ## 要求
//!
//! 答えの `trace.lines`（1 行 = 1 つの交信。BrowserHive v30.0.0 から）から読む。行は、始まり（`ms`。ログと同じ軸）と、
//! 長さ（`durationMs`）を持つので、要求は、棒になる。
//!
//! ## 絵
//!
//! 節目のスクリーンショット（BrowserHive v30.2.0 から）は、答えの `capture.screenshots` が、時点ごとに述べる。絵
//! そのものは、WACZ の中の WARC の resource レコードで、位置は、索引（CDXJ）を、項目の `url` と `date` で引く。
//! 失敗の時点の絵は、WACZ の外のファイルで、中身は、capture-ledger の別の道から受ける。
//!
//! capture-workbench と、わざと違える所:
//! - **`trace` を持たない古い取り込み**（BrowserHive v30.0.0 より前）の、要求の並びは、出さない（capture-workbench
//!   は、WACZ の中の WARC のレコードを、100 本まで読んで、組み直す）。
//! - 索引の行から読む、絵のレコードの位置は、10 進の数字だけの字と、整数を、数に読む（capture-workbench は、
//!   JavaScript の `Number()` で読む）。
//! - クロールの id は、ほかの画面と同じ形の絞り（capture-workbench は、36 字の UUID の形）。
//! - 失敗の時点の絵は、形式（`image/webp`）と base64 に加えて、中身が WebP の頭（`RIFF`…`WEBP`）を持つ事も
//!   確かめる（capture-workbench は、形式と base64 だけを見て、`<img>` に渡す。こちらは、byte を、新しいタブで開く）。
//! - 絵（節目の絵・失敗の時点の絵）は、画面に出さず、新しいタブで開く。
use serde_json::Value;

use crate::command::form_encode;
use crate::ledger::{Unreadable, epoch_ms};
use crate::links::is_page;
use crate::number::to_fixed;
use crate::screen::is_id;

/// 経緯を訊く行き先。id の形でなければ、`None`。
pub fn trace_path(crawl: &str, page: &str) -> Option<String> {
    (is_id(crawl) && is_page(page)).then(|| format!("/api/crawls/{crawl}/pages/{page}/trace"))
}

/// 失敗の時点の絵を訊く行き先。
pub fn failure_shot_path(crawl: &str, page: &str) -> Option<String> {
    trace_path(crawl, page).map(|path| format!("{path}/failure-screenshot"))
}

/// WACZ の索引（CDXJ）の名。BrowserHive は、圧縮しない 1 本を、ここに書く。
pub const INDEX_PATH: &str = "indexes/index.cdxj";
/// 索引を、1 回に読む行の数（検証の daemon の、行の窓の上限）。
pub const INDEX_COUNT: u64 = 500;
/// 索引を読む窓の数の上限。越えたら、見つかった分だけを出す。
pub const INDEX_WINDOWS_MAX: u32 = 20;

/// 索引の、行の窓を訊く行き先。
pub fn index_lines_path(archive: &str, from: u64) -> Option<String> {
    is_id(archive).then(|| {
        format!(
            "/wacz/{archive}/lines?path={}&from={from}&count={INDEX_COUNT}",
            form_encode(INDEX_PATH)
        )
    })
}

/// 索引の 1 行を、丸ごと訊く行き先（窓が切った、長い行のため）。
pub fn index_line_path(archive: &str, n: u64) -> Option<String> {
    is_id(archive).then(|| {
        format!(
            "/wacz/{archive}/line?path={}&n={n}",
            form_encode(INDEX_PATH)
        )
    })
}

/// 秒の数の字（`3.10`）。10 秒未満は 2 桁、それより上は 1 桁。数でなければ `—`。
pub fn seconds(ms: f64) -> String {
    if !ms.is_finite() {
        return "—".to_owned();
    }
    let seconds = ms / 1000.0;
    to_fixed(seconds, if seconds < 10.0 { 2 } else { 1 })
}

/// 長さの字の、数と単位。1 秒未満は ms（`23`）、それより上は秒（`1.55`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Length {
    Ms(String),
    Seconds(String),
    /// 数でない。
    None,
}

/// 長さの字。要求の長さは、ms の桁が多く、秒では `0.00` が並ぶ。
pub fn length(ms: f64) -> Length {
    if !ms.is_finite() {
        Length::None
    } else if ms < 1000.0 {
        // JavaScript の `Math.round`（ちょうど半分は、大きい方）。
        Length::Ms(format!("{}", (ms + 0.5).floor()))
    } else {
        Length::Seconds(seconds(ms))
    }
}

/// ログの行の `data.step`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepName {
    pub name: String,
    /// 字だったか（段の行は、字の `step` を持つ）。
    pub text: bool,
}

/// ログの 1 行。
#[derive(Clone, Debug, PartialEq)]
pub struct LogLine {
    /// 時刻（答えの字と、epoch のミリ秒）。
    pub at: String,
    pub at_ms: Option<i64>,
    /// 軸の上の位置（ミリ秒）。
    pub ms: Option<f64>,
    pub source: String,
    pub level: String,
    pub msg: String,
    pub dpr: Option<f64>,
    /// `data` が持つ、段の名・スクリプトの名と番号・「終えた」の印（`elapsedMs` が在るか）。
    pub step: Option<StepName>,
    pub script: Option<String>,
    pub index: Option<f64>,
    pub elapsed: bool,
    /// `data` の字（出す時の形。無ければ、無い）。
    pub data: Option<String>,
    pub truncated: bool,
    /// その行を書いた capture script の名（スクリプトの行に、BrowserHive が付ける。中身をアーカイブに残さなかった
    /// script は、別名）。
    pub by: Option<String>,
}

impl LogLine {
    fn ms_or_zero(&self) -> f64 {
        self.ms.unwrap_or(0.0)
    }

    /// 取り込みの段に入った行か（BrowserHive が、段に入るたびに書く info の行）。
    fn is_step(&self) -> bool {
        self.source == "browserhive"
            && self.level == "info"
            && self.step.as_ref().is_some_and(|step| step.text)
            && self.msg.starts_with("step ")
    }
}

/// 待ちの様子（答えの `capture.settle`）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettleFacts {
    pub ended_by: Option<String>,
    pub waited_ms: Option<f64>,
    pub dpr: Option<f64>,
    pub load_at: Option<f64>,
    pub network_quiet_at: Option<f64>,
    pub dom_quiet_at: Option<f64>,
    pub cpu_quiet_at: Option<f64>,
}

/// 絵の項目（答えの `capture.screenshots` の 1 つ。書かれたまま）。
#[derive(Clone, Debug, PartialEq)]
pub struct ShotFacts {
    pub stage: String,
    pub url: Option<String>,
    pub date: Option<String>,
    pub bytes: Option<f64>,
    pub record: Option<String>,
    pub skipped: Option<String>,
}

/// 乱数の記録（答えの `capture.random`）。
#[derive(Clone, Debug, PartialEq)]
pub enum Random {
    /// 記録した（値の行の数・欠けているかもしれないか）。
    Recorded { draws: f64, truncated: bool },
    /// 記録しなかった（理由。無ければ、空の字）。
    NotRecorded { skipped: String },
}

/// 取り込みの答え（答えの `capture`）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Capture {
    pub status: Option<String>,
    pub timestamp: Option<String>,
    pub timestamp_ms: Option<i64>,
    pub processing_ms: Option<f64>,
    pub http_status: Option<u64>,
    pub error: Option<String>,
    pub settle: Option<SettleFacts>,
    /// 絵の欄（欄の無い答えは、無い。「絵を残さなかった」と「欄が無い」は、別）。
    pub screenshots: Option<Vec<ShotFacts>>,
    pub failure_screenshot: bool,
    pub random: Option<Random>,
    pub document_url: Option<String>,
}

/// 要求の行の、呼び出し元。
#[derive(Clone, Debug, PartialEq)]
pub struct Initiator {
    pub kind: String,
    pub url: Option<String>,
    pub line: Option<f64>,
}

/// 要求の行の、応答。
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub status: Option<u64>,
    pub protocol: Option<String>,
    pub from_cache: bool,
}

/// 長さの内訳の欄（時間の流れの順）: 名前を引く・繋ぐ・TLS・送る・応答を待つ・受け取る。
pub const TIMING_PARTS: [&str; 6] = [
    "dnsMs",
    "connectMs",
    "tlsMs",
    "sendMs",
    "waitMs",
    "receiveMs",
];

/// 要求の 1 行（答えの `trace.lines` の 1 つ）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TraceLine {
    pub ms: Option<f64>,
    pub duration_ms: Option<f64>,
    pub outcome: String,
    pub end_unobservable: bool,
    pub url: String,
    pub url_cut: bool,
    pub method: Option<String>,
    pub resource_type: Option<String>,
    pub error: Option<String>,
    pub started_at: Option<String>,
    /// 内訳（[`TIMING_PARTS`] の順。数でない欄は、0）。
    pub timing: Option<[f64; 6]>,
    pub initiator: Option<Initiator>,
    pub response: Option<Reply>,
    pub encoded_bytes: Option<f64>,
    pub hop: Option<f64>,
    pub record: Option<String>,
}

impl TraceLine {
    /// 行の種類。結末（`outcome`）に、終わりを観測できない `pending` を、別の種類として足した物。
    ///
    /// `unobservable` は、終わらなかったのではなく、終わりを見られなかった要求（別サイトのフレームの文書・dedicated
    /// worker の script）。「終わらなかった」に数えない。
    pub fn kind(&self) -> &str {
        if self.outcome == "pending" && self.end_unobservable {
            "unobservable"
        } else {
            &self.outcome
        }
    }
}

/// 行の種類の並び（数を出す順）。
pub const REQUEST_KINDS: [&str; 8] = [
    "finished",
    "redirected",
    "failed",
    "pending",
    "unobservable",
    "not-archived",
    "denied",
    "evicted",
];

/// 答えの `trace`。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trace {
    pub lines: Vec<TraceLine>,
    /// 結末ごとの数（`finished`・`redirected`・`failed`・`pending`・`notArchived`・`denied`・`evicted`）。
    pub counts: [f64; 7],
    pub dropped: f64,
}

/// アーカイブ（答えの `archive`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveRef {
    pub id: String,
    /// 保管庫の鍵（その WACZ を見る権限が在る時だけ）。
    pub object_key: Option<String>,
}

/// 経緯の答え。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub page_url: Option<String>,
    /// 読めなかった理由（読めた時は、無い）。
    pub reason: Option<String>,
    pub archive: Option<ArchiveRef>,
    pub capture: Option<Capture>,
    /// ログ（無ければ、無い。BrowserHive v24.0.0 より前）と、上限で捨てた行の数。
    pub log: Option<Vec<LogLine>>,
    pub log_dropped: f64,
    pub trace: Option<Trace>,
}

fn text(value: &Value, name: &str) -> Option<String> {
    value.get(name).and_then(Value::as_str).map(str::to_owned)
}

fn number(value: &Value, name: &str) -> Option<f64> {
    value.get(name).and_then(Value::as_f64)
}

fn flag(value: &Value, name: &str) -> bool {
    value.get(name).and_then(Value::as_bool) == Some(true)
}

fn object<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    value.get(name).filter(|inner| inner.is_object())
}

fn list<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    value
        .get(name)
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
}

/// JavaScript の `String(値)` に近い字（字は、そのまま。ほかは、JSON の字）。
fn shown(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn log_line(line: &Value) -> LogLine {
    // 切られた行では、`data` が字なので、object の時だけ、欄を読む。
    let data = object(line, "data");
    let at = text(line, "at").unwrap_or_default();
    LogLine {
        at_ms: epoch_ms(&at),
        at,
        ms: number(line, "ms"),
        source: text(line, "source").unwrap_or_default(),
        level: text(line, "level").unwrap_or_default(),
        msg: line.get("msg").map(shown).unwrap_or_default(),
        dpr: number(line, "dpr"),
        step: data.and_then(|data| data.get("step")).map(|step| StepName {
            name: shown(step),
            text: step.is_string(),
        }),
        script: data.and_then(|data| text(data, "script")),
        index: data.and_then(|data| number(data, "index")),
        elapsed: data.is_some_and(|data| data.get("elapsedMs").is_some()),
        data: line
            .get("data")
            .filter(|data| !data.is_null())
            .map(|data| match data {
                Value::String(text) => text.clone(),
                other => serde_json::to_string_pretty(other).unwrap_or_default(),
            }),
        truncated: flag(line, "truncated"),
        by: text(line, "script"),
    }
}

fn settle_facts(settle: &Value) -> SettleFacts {
    let at = |part: &str, name: &str| object(settle, part).and_then(|part| number(part, name));
    SettleFacts {
        ended_by: text(settle, "endedBy"),
        waited_ms: number(settle, "waitedMs"),
        dpr: number(settle, "devicePixelRatio"),
        load_at: at("load", "atMs"),
        network_quiet_at: at("network", "quietAtMs"),
        dom_quiet_at: at("dom", "quietAtMs"),
        cpu_quiet_at: at("cpu", "quietAtMs"),
    }
}

/// 答えの `capture.random` を読む。欄の無い答えと、読めない形は、無い。
fn random(capture: &Value) -> Option<Random> {
    let random = object(capture, "random")?;
    match (
        random.get("recorded").and_then(Value::as_bool),
        number(random, "draws"),
    ) {
        (Some(true), Some(draws)) => Some(Random::Recorded {
            draws,
            truncated: flag(random, "truncated"),
        }),
        (Some(false), _) => Some(Random::NotRecorded {
            skipped: text(random, "skipped").unwrap_or_default(),
        }),
        _ => None,
    }
}

fn capture(capture: &Value) -> Capture {
    let timestamp = text(capture, "timestamp");
    Capture {
        status: text(capture, "status"),
        timestamp_ms: timestamp.as_deref().and_then(epoch_ms),
        timestamp,
        processing_ms: number(capture, "captureProcessingTimeMs"),
        http_status: capture.get("httpStatusCode").and_then(Value::as_u64),
        error: object(capture, "errorDetails").and_then(|error| text(error, "message")),
        settle: object(capture, "settle").map(settle_facts),
        screenshots: capture
            .get("screenshots")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter(|item| item.is_object())
                    .filter_map(|item| {
                        Some(ShotFacts {
                            stage: text(item, "stage")?,
                            url: text(item, "url"),
                            date: text(item, "date"),
                            bytes: number(item, "bytes"),
                            record: text(item, "record"),
                            skipped: text(item, "skipped"),
                        })
                    })
                    .collect()
            }),
        failure_screenshot: flag(capture, "failureScreenshot"),
        random: random(capture),
        document_url: object(capture, "document").and_then(|document| text(document, "url")),
    }
}

fn trace_line(line: &Value) -> TraceLine {
    TraceLine {
        ms: number(line, "ms"),
        duration_ms: number(line, "durationMs"),
        outcome: line.get("outcome").map(shown).unwrap_or_default(),
        end_unobservable: flag(line, "endUnobservable"),
        url: text(line, "url").unwrap_or_default(),
        url_cut: flag(line, "urlCut"),
        method: text(line, "method"),
        resource_type: text(line, "resourceType"),
        error: text(line, "error"),
        started_at: text(line, "startedAt"),
        timing: object(line, "timing")
            .map(|timing| TIMING_PARTS.map(|part| number(timing, part).unwrap_or(0.0))),
        initiator: object(line, "initiator").map(|initiator| Initiator {
            kind: initiator.get("type").map(shown).unwrap_or_default(),
            url: text(initiator, "url"),
            line: number(initiator, "line"),
        }),
        response: object(line, "response").map(|response| Reply {
            status: response.get("status").and_then(Value::as_u64),
            protocol: text(response, "protocol"),
            from_cache: flag(response, "fromCache"),
        }),
        encoded_bytes: number(line, "encodedBytes"),
        hop: number(line, "hop"),
        record: text(line, "record"),
    }
}

/// `GET /api/crawls/<id>/pages/<page>/trace` の答えを読む。
pub fn answer(json: &str) -> Result<Answer, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("trace".to_owned()))?;
    if !body.is_object() {
        return Err(Unreadable("trace".to_owned()));
    }
    let log = object(&body, "log");
    Ok(Answer {
        page_url: object(&body, "page").and_then(|page| text(page, "url")),
        reason: text(&body, "reason"),
        archive: object(&body, "archive").and_then(|archive| {
            Some(ArchiveRef {
                id: text(archive, "id")?,
                object_key: text(archive, "objectKey"),
            })
        }),
        capture: object(&body, "capture").map(capture),
        log: log
            .filter(|log| log.get("lines").is_some_and(Value::is_array))
            .map(|log| list(log, "lines").iter().map(log_line).collect()),
        log_dropped: log.and_then(|log| number(log, "dropped")).unwrap_or(0.0),
        trace: object(&body, "trace")
            .filter(|trace| trace.get("lines").is_some_and(Value::is_array))
            .map(|trace| {
                let counts = object(trace, "counts");
                let count = |name: &str| {
                    counts
                        .and_then(|counts| number(counts, name))
                        .unwrap_or(0.0)
                };
                Trace {
                    lines: list(trace, "lines").iter().map(trace_line).collect(),
                    counts: [
                        "finished",
                        "redirected",
                        "failed",
                        "pending",
                        "notArchived",
                        "denied",
                        "evicted",
                    ]
                    .map(count),
                    dropped: number(trace, "dropped").unwrap_or(0.0),
                }
            }),
    })
}

impl Answer {
    fn lines(&self) -> &[LogLine] {
        self.log.as_deref().unwrap_or_default()
    }
}

/// 軸。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    /// 軸の 0 の時刻（epoch のミリ秒）。
    pub origin_ms: f64,
    /// 軸の長さ（ミリ秒）。
    pub end_ms: f64,
    /// 起点を、ログの行から取ったか。
    pub from_log: bool,
}

/// 軸。読めなければ、`None`（取り込みの答えが無い）。終わりは、取り込みが終わった時刻（`timestamp`）と、最後の
/// 行の `ms` の、遅い方。
pub fn axis(answer: &Answer) -> Option<Axis> {
    let lines = answer.lines();
    let first = lines.first();
    let first_at = first.and_then(|line| line.at_ms);
    let ended = answer
        .capture
        .as_ref()
        .and_then(|capture| capture.timestamp_ms);
    let processing = answer
        .capture
        .as_ref()
        .and_then(|capture| capture.processing_ms);
    let origin_ms = match (first_at, first.and_then(|line| line.ms), ended, processing) {
        (Some(at), Some(ms), _, _) => at as f64 - ms,
        (_, _, Some(ended), Some(processing)) => ended as f64 - processing,
        _ => return None,
    };
    let last_ms = lines
        .iter()
        .filter_map(|line| line.ms)
        .fold(0.0_f64, f64::max);
    let ended = ended.map_or(0.0, |ended| ended as f64 - origin_ms);
    Some(Axis {
        origin_ms,
        end_ms: last_ms.max(ended).max(1.0),
        from_log: first_at.is_some(),
    })
}

/// 帯（段・細部・スクリプト）。
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    /// 出す字（段の名・細部の文・スクリプトの名）。
    pub text: String,
    /// 細部の帯が、どの段の物か。
    pub step: Option<String>,
    pub dpr: Option<f64>,
    pub from_ms: f64,
    pub to_ms: f64,
    /// スクリプトの帯: 終えた行が無い（時間切れで、放した）・失敗で終えた。
    pub open: bool,
    pub failed: bool,
}

/// 取り込みの段の帯。帯は、次の段の行まで（最後の段は、軸の終わりまで）。
pub fn steps(lines: &[LogLine], end_ms: f64) -> Vec<Bar> {
    let marks: Vec<&LogLine> = lines.iter().filter(|line| line.is_step()).collect();
    marks
        .iter()
        .enumerate()
        .map(|(at, line)| {
            let from_ms = line.ms_or_zero();
            Bar {
                text: line
                    .step
                    .as_ref()
                    .map(|step| step.name.clone())
                    .unwrap_or_default(),
                step: None,
                dpr: None,
                from_ms,
                to_ms: marks
                    .get(at + 1)
                    .map_or_else(|| end_ms.max(from_ms), |next| next.ms_or_zero()),
                open: false,
                failed: false,
            }
        })
        .collect()
}

/// 細部の帯。段の中の目印（debug の行）から。帯は、次の目印か、次の段の行まで。
pub fn details(lines: &[LogLine], end_ms: f64) -> Vec<Bar> {
    let marks: Vec<&LogLine> = lines
        .iter()
        .filter(|line| {
            line.source == "browserhive"
                && (line.is_step() || (line.level == "debug" && line.step.is_some()))
        })
        .collect();
    marks
        .iter()
        .enumerate()
        .filter(|(_, line)| !line.is_step())
        .map(|(at, line)| {
            let from_ms = line.ms_or_zero();
            Bar {
                text: line.msg.clone(),
                step: line.step.as_ref().map(|step| step.name.clone()),
                dpr: line.dpr,
                from_ms,
                to_ms: marks
                    .get(at + 1)
                    .map_or_else(|| end_ms.max(from_ms), |next| next.ms_or_zero()),
                open: false,
                failed: false,
            }
        })
        .collect()
}

/// スクリプトの帯。BrowserHive が書く「始めた」と「終えた」の行（`data.script` と `data.index`）を、対にする。終えた
/// 行の無いスクリプト（時間切れで、放した）は、軸の終わりまでで、`open`。
pub fn scripts(lines: &[LogLine], end_ms: f64) -> Vec<Bar> {
    let mut out: Vec<Bar> = Vec::new();
    // 開いている帯（DPR と番号の鍵 → `out` の中の位置）。
    let mut open: Vec<(String, usize)> = Vec::new();
    for line in lines {
        if line.source != "browserhive" {
            continue;
        }
        let (Some(script), Some(index)) = (&line.script, line.index) else {
            continue;
        };
        let key = format!("{:?} {index}", line.dpr);
        let opened = open.iter().position(|(each, _)| *each == key);
        match opened {
            None if !line.elapsed => {
                open.push((key, out.len()));
                out.push(Bar {
                    text: script.clone(),
                    step: None,
                    dpr: line.dpr,
                    from_ms: line.ms_or_zero(),
                    to_ms: end_ms,
                    open: true,
                    failed: false,
                });
            }
            Some(at) => {
                let (_, bar) = open.remove(at);
                out[bar].to_ms = line.ms_or_zero();
                out[bar].open = false;
                out[bar].failed = line.level == "error" || line.level == "warn";
            }
            None => {}
        }
    }
    out
}

/// console の印。取り込みのページの行と、スクリプトが書いた行。
#[derive(Clone, Debug, PartialEq)]
pub struct ConsoleMark {
    pub ms: f64,
    pub level: String,
    pub source: String,
    pub msg: String,
}

pub fn console(lines: &[LogLine]) -> Vec<ConsoleMark> {
    lines
        .iter()
        .filter(|line| line.source == "page" || line.source == "script")
        .map(|line| ConsoleMark {
            ms: line.ms_or_zero(),
            level: line.level.clone(),
            source: line.source.clone(),
            msg: line.msg.clone(),
        })
        .collect()
}

/// 待ちの印（軸の上の位置）。
#[derive(Clone, Debug, PartialEq)]
pub struct Settle {
    pub from_ms: f64,
    pub to_ms: f64,
    pub ended_by: Option<String>,
    pub load_ms: Option<f64>,
    pub network_quiet_ms: Option<f64>,
    pub cpu_quiet_ms: Option<f64>,
    pub dom_quiet_ms: Option<f64>,
}

/// 字が、`word` で始まり、その後ろが、語の続きでない（正規表現の `^word\b`）。
fn starts_with_word(text: &str, word: &str) -> bool {
    text.strip_prefix(word).is_some_and(|rest| {
        !rest
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    })
}

/// 待ちの印（`capture.settle`）。待ちの時刻は、待ち始めからの ms なので、待ち始めの行（細部の `settle, dpr=N` の
/// うち、同じ DPR の最後の物）の `ms` を足して、軸に載せる。行が無ければ、`None`（軸に置けない）。
pub fn settle(facts: Option<&SettleFacts>, lines: &[LogLine]) -> Option<Settle> {
    let facts = facts?;
    let start = lines.iter().rfind(|line| {
        line.source == "browserhive"
            && line.level == "debug"
            && starts_with_word(&line.msg, "settle")
            && (facts.dpr.is_none() || line.dpr == facts.dpr)
    })?;
    let waited = facts.waited_ms?;
    let from_ms = start.ms_or_zero();
    let at = |ms: Option<f64>| ms.map(|ms| from_ms + ms);
    Some(Settle {
        from_ms,
        to_ms: from_ms + waited,
        ended_by: facts.ended_by.clone(),
        load_ms: at(facts.load_at),
        network_quiet_ms: at(facts.network_quiet_at),
        cpu_quiet_ms: at(facts.cpu_quiet_at),
        dom_quiet_ms: at(facts.dom_quiet_at),
    })
}

/// 取り込みが止まった段。成功した取り込みでは、`None`。失敗・時間切れの答えは、段の名を運ばないので、ログの最後の
/// 段の行から読む。
pub fn stopped_step(answer: &Answer) -> Option<String> {
    let status = answer.capture.as_ref()?.status.as_deref()?;
    if status == "success" {
        return None;
    }
    let last = answer.lines().iter().rfind(|line| line.is_step())?;
    last.step.as_ref().map(|step| step.name.clone())
}

/// 時点の名（`[a-z][a-z-]*`）で始まる字から、その名と、残りを取る。
fn stage_head(text: &str) -> Option<(&str, &str)> {
    let end = text
        .bytes()
        .position(|byte| !(byte.is_ascii_lowercase() || byte == b'-'))
        .unwrap_or(text.len());
    let (stage, rest) = text.split_at(end);
    stage
        .bytes()
        .next()
        .is_some_and(|byte| byte.is_ascii_lowercase())
        .then_some((stage, rest))
}

/// DOM の写しの印。
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub stage: String,
    pub ms: f64,
    pub dpr: Option<f64>,
    /// 写しのレコードの URI（`urn:browserhive:snapshot:<時点>:<文書の URL>`）。文書の URL の無い答え（方針で伏せた
    /// 文書）では、無い。
    pub uri: Option<String>,
}

/// DOM の写しの印を、ログの行から置く。BrowserHive は、写しを取るたびに、細部の行（`snapshot <時点>`）を書く。
pub fn snapshots(lines: &[LogLine], capture: Option<&Capture>) -> Vec<Snapshot> {
    let document = capture.and_then(|capture| capture.document_url.as_deref());
    lines
        .iter()
        .filter(|line| line.source == "browserhive" && line.level == "debug")
        .filter_map(|line| {
            let (stage, _) = stage_head(line.msg.strip_prefix("snapshot ")?)?;
            Some(Snapshot {
                stage: stage.to_owned(),
                ms: line.ms_or_zero(),
                dpr: line.dpr,
                uri: document.map(|url| format!("urn:browserhive:snapshot:{stage}:{url}")),
            })
        })
        .collect()
}

/// 要求の、軸の上の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// 長さ（`durationMs`）を持つ行。始まりから、終わりまで。
    Bar,
    /// 終わらなかった行（`pending`）。始まりから、軸の終わりまで。
    Open,
    /// 始まりの印だけ。長さを持たない行（方針に当たった・追うのをやめた・終わりを観測できない）。
    Mark,
}

/// 軸に置く要求。
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    /// 行の番号（`trace.lines` の中の位置）。
    pub index: usize,
    pub kind: String,
    pub shape: Shape,
    pub from_ms: f64,
    pub to_ms: f64,
}

/// `trace.lines` を、軸に置く物にする。並びは、行の並びのまま。位置は、行の `ms`（ログの行と同じ軸）。
pub fn requests(trace: Option<&Trace>, end_ms: f64) -> Vec<Request> {
    let lines = trace.map_or(&[][..], |trace| trace.lines.as_slice());
    lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let kind = line.kind().to_owned();
            let from_ms = line.ms.unwrap_or(0.0);
            let (shape, to_ms) = match line.duration_ms {
                Some(duration) => (Shape::Bar, from_ms + duration),
                None if kind == "pending" => (Shape::Open, end_ms.max(from_ms)),
                None => (Shape::Mark, from_ms),
            };
            Request {
                index,
                kind,
                shape,
                from_ms,
                to_ms,
            }
        })
        .collect()
}

/// 結末ごとの数（[`REQUEST_KINDS`] の順）と、合わせた数・上限で捨てた行の数。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counts {
    pub by_kind: [f64; 8],
    pub total: f64,
    pub dropped: f64,
}

/// 結末ごとの数。出どころは、`trace.counts`（上限で捨てた行も、数えてある）。終わりを観測できない行は、`pending`
/// から引いて、別に数える（捨てた行の中の分は、分からないので、残っている行だけ）。
pub fn counts(trace: Option<&Trace>) -> Counts {
    let Some(trace) = trace else {
        return Counts::default();
    };
    let [
        finished,
        redirected,
        failed,
        pending,
        not_archived,
        denied,
        evicted,
    ] = trace.counts;
    let unobservable = trace
        .lines
        .iter()
        .filter(|line| line.kind() == "unobservable")
        .count() as f64;
    let by_kind = [
        finished,
        redirected,
        failed,
        (pending - unobservable).max(0.0),
        unobservable,
        not_archived,
        denied,
        evicted,
    ];
    Counts {
        by_kind,
        total: by_kind.iter().sum(),
        dropped: trace.dropped,
    }
}

/// 要求の並べ方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    /// 始まりの順。
    #[default]
    Start,
    /// 長い順（長さを持たない行は、後ろ）。
    Longest,
}

/// 要求を、並べ替える。
pub fn sorted(requests: &[Request], by: Sort) -> Vec<Request> {
    let by_start =
        |a: &Request, b: &Request| a.from_ms.total_cmp(&b.from_ms).then(a.index.cmp(&b.index));
    let length = |one: &Request| match one.shape {
        Shape::Bar => one.to_ms - one.from_ms,
        _ => -1.0,
    };
    let mut out = requests.to_vec();
    match by {
        Sort::Start => out.sort_by(by_start),
        Sort::Longest => {
            out.sort_by(|a, b| length(b).total_cmp(&length(a)).then_with(|| by_start(a, b)));
        }
    }
    out
}

/// 失敗した行と、終わらなかった行か。終わりを観測できない行は、入れない。
pub fn troubled(one: &Request) -> bool {
    one.kind == "failed" || one.kind == "pending"
}

/// 行の長さの内訳。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    /// [`TIMING_PARTS`] の順。
    pub parts: [f64; 6],
    pub sum_ms: f64,
    /// 長さから、6 つの和を引いた残り（Chromium が、要求を送り出す前の待ちと、BrowserHive が、要求と応答を止めて
    /// いた時間）。
    pub other_ms: f64,
}

/// 行の長さの内訳。`timing` か、長さの無い行は、`None`。
pub fn timing(line: &TraceLine) -> Option<Timing> {
    let (parts, duration) = (line.timing?, line.duration_ms?);
    let sum_ms: f64 = parts.iter().sum();
    Some(Timing {
        parts,
        sum_ms,
        other_ms: (duration - sum_ms).max(0.0),
    })
}

/// 軸の上の位置（%）。軸の外は、端に寄せる。
pub fn percent(ms: f64, end_ms: f64) -> f64 {
    if !ms.is_finite() || end_ms <= 0.0 {
        return 0.0;
    }
    (ms / end_ms * 100.0).clamp(0.0, 100.0)
}

/// 軸の終わりから、この割合より近い目盛りは、置かない（目盛りの字が、軸の外へ、はみ出す）。
pub const TICK_END_MARGIN: f64 = 0.025;

/// 軸の目盛り。4〜8 本になる、切りのよい間（ms）で。
pub fn ticks(end_ms: f64) -> Vec<f64> {
    const STEPS: [f64; 10] = [
        100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0, 20_000.0, 30_000.0, 60_000.0,
    ];
    let step = STEPS
        .into_iter()
        .find(|one| end_ms / one <= 8.0)
        .unwrap_or(120_000.0);
    let last = end_ms * (1.0 - TICK_END_MARGIN);
    let mut out = Vec::new();
    let mut ms = 0.0;
    while ms <= last {
        out.push(ms);
        ms += step;
    }
    out
}

/// 絵を撮る時点。並びは、取り込みの順（読み込みの後 → capture scripts の後）。
pub const SCREENSHOT_STAGES: [&str; 2] = ["after-load", "after-capture-scripts"];
/// 絵の形式。BrowserHive が残す絵は、WebP だけ。
pub const SCREENSHOT_MIME: &str = "image/webp";
const SCREENSHOT_URN: &str = "urn:browserhive:screenshot:";

/// 時点ごとの、絵の成り行き。
#[derive(Clone, Debug, PartialEq)]
pub enum Shot {
    /// 絵が在る。
    Kept {
        stage: String,
        /// 絵のレコードの URI（`urn:browserhive:screenshot:<時点>:<文書の URL>`）と、撮り始めた時刻（レコードの
        /// `WARC-Date`）。
        url: String,
        date: String,
        bytes: Option<f64>,
        record: Option<String>,
        /// URI の中の、文書の URL と、同じ時点の、DOM の写しの URI。
        document_url: Option<String>,
        snapshot_uri: Option<String>,
        /// 軸の上の位置（軸を組めなければ、無い）。
        ms: Option<f64>,
    },
    /// 絵が無い（残さなかった理由。書かれていなければ、空の字）。
    Skipped { stage: String, skipped: String },
}

impl Shot {
    pub fn stage(&self) -> &str {
        match self {
            Self::Kept { stage, .. } | Self::Skipped { stage, .. } => stage,
        }
    }

    pub fn kept(&self) -> bool {
        matches!(self, Self::Kept { .. })
    }
}

/// 答えの `capture.screenshots` を、時点の順に並べた物。**欄の無い答え（BrowserHive v30.1.0 より前）は、`None`**。
/// 並びは、[`SCREENSHOT_STAGES`] の順（知らない時点は、後ろ。同じ時点は、届いた順）。
pub fn screenshots(answer: &Answer) -> Option<Vec<Shot>> {
    let items = answer.capture.as_ref()?.screenshots.as_ref()?;
    let origin = axis(answer).map(|axis| axis.origin_ms);
    let rank = |stage: &str| {
        SCREENSHOT_STAGES
            .iter()
            .position(|each| *each == stage)
            .unwrap_or(SCREENSHOT_STAGES.len())
    };
    let mut order: Vec<&ShotFacts> = items.iter().collect();
    // 安定な並べ替え（同じ時点は、届いた順のまま）。
    order.sort_by_key(|item| rank(&item.stage));
    Some(
        order
            .into_iter()
            .map(|item| {
                let (Some(url), Some(date)) = (&item.url, &item.date) else {
                    return Shot::Skipped {
                        stage: item.stage.clone(),
                        skipped: item.skipped.clone().unwrap_or_default(),
                    };
                };
                // URI の時点は、答えの `stage` でなく、URI の中の字で読む（古い取り込みの URI は、前の名のまま残る）。
                let named = url
                    .strip_prefix(SCREENSHOT_URN)
                    .and_then(stage_head)
                    .and_then(|(stage, rest)| {
                        let document = rest.strip_prefix(':').filter(|url| !url.is_empty())?;
                        Some((stage, document))
                    });
                Shot::Kept {
                    stage: item.stage.clone(),
                    url: url.clone(),
                    date: date.clone(),
                    bytes: item.bytes,
                    record: item.record.clone(),
                    document_url: named.map(|(_, document)| document.to_owned()),
                    snapshot_uri: named.map(|(stage, document)| {
                        format!("urn:browserhive:snapshot:{stage}:{document}")
                    }),
                    ms: epoch_ms(date)
                        .zip(origin)
                        .map(|(at, origin)| at as f64 - origin),
                }
            })
            .collect(),
    )
}

/// 絵のレコードの位置を、WACZ へ引きに行くか。絵の項目が 1 つも無い取り込み・WACZ の無い取り込み・見る権限の無い
/// WACZ（capture-ledger が、鍵を返さない）では、行かない。
pub fn reads_screenshots(answer: &Answer) -> bool {
    answer
        .archive
        .as_ref()
        .is_some_and(|archive| archive.object_key.is_some())
        && screenshots(answer).is_some_and(|shots| shots.iter().any(Shot::kept))
}

/// 絵の無い時点を、言う行にまとめる（時点 → 理由）。**理由が全部同じで、絵が 1 枚も無ければ、1 行**（時点は、
/// 無い）。理由が、時点ごとに違うか、絵の在る時点と混ざる時は、時点ごとに 1 行。
pub fn skip_lines(shots: &[Shot]) -> Vec<(Option<String>, String)> {
    let skipped: Vec<(&str, &str)> = shots
        .iter()
        .filter_map(|shot| match shot {
            Shot::Skipped { stage, skipped } => Some((stage.as_str(), skipped.as_str())),
            Shot::Kept { .. } => None,
        })
        .collect();
    let Some((_, first)) = skipped.first() else {
        return Vec::new();
    };
    if skipped.len() == shots.len() && skipped.iter().all(|(_, why)| why == first) {
        return vec![(None, (*first).to_owned())];
    }
    skipped
        .into_iter()
        .map(|(stage, why)| (Some(stage.to_owned()), why.to_owned()))
        .collect()
}

/// CDXJ の時刻（14 桁。秒まで。UTC）。読めない時刻は、`None`。
pub fn cdxj_timestamp(date: &str) -> Option<String> {
    let seconds = epoch_ms(date)?.div_euclid(1000);
    let (year, month, day) = crate::archives::civil_of(seconds.div_euclid(86_400));
    let of_day = seconds.rem_euclid(86_400);
    Some(format!(
        "{year:04}{month:02}{day:02}{:02}{:02}{:02}",
        of_day / 3600,
        of_day % 3600 / 60,
        of_day % 60
    ))
}

/// 絵の項目を引く、索引の行の頭（`<鍵> <時刻> `）。BrowserHive は、絵の行の鍵を、絵の URI のまま書く（SURT に
/// しない）ので、項目の `url` と `date` が、そのまま、鍵と時刻になる。
pub fn index_key(url: &str, date: &str) -> String {
    let stamp = cdxj_timestamp(date).unwrap_or_else(|| "undefined".to_owned());
    format!("{url} {stamp} ")
}

/// 索引の 1 行（`<鍵> <時刻> <JSON>`）から、絵のレコードの位置（中の path・offset・length）を読む。`filename` は、
/// `archive/` からの相対。**`mime` が WebP でない行・位置が揃わない行は、`None`**（絵でない物を、開かせない）。
pub fn place_of(line: &str, url: &str, date: &str) -> Option<(String, u64, u64)> {
    let fields: Value = serde_json::from_str(line.strip_prefix(&index_key(url, date))?).ok()?;
    if !fields.is_object() || fields.get("mime").and_then(Value::as_str) != Some(SCREENSHOT_MIME) {
        return None;
    }
    let whole = |name: &str| match fields.get(name)? {
        Value::String(text) => (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| text.parse::<u64>().ok())
            .flatten(),
        other => other.as_u64(),
    };
    let filename = fields.get("filename").and_then(Value::as_str)?;
    let (offset, length) = (whole("offset")?, whole("length")?);
    (!filename.is_empty() && !filename.contains('/') && length > 0)
        .then(|| (format!("archive/{filename}"), offset, length))
}

/// 索引の、切られた行（JSON が閉じていない）を、丸ごと読むか: 頭が、欲しい絵の鍵に合うか、鍵の途中で切れている行
/// だけ。
pub fn may_hold(cut_line: &str, url: &str, date: &str) -> bool {
    let head = index_key(url, date);
    cut_line.starts_with(&head) || head.starts_with(cut_line)
}

/// base64 の字を、byte に解く。base64 でない字は、`None`（`A-Za-z0-9+/` と、終わりの `=` 2 つまで）。
pub fn base64_bytes(text: &str) -> Option<Vec<u8>> {
    let body = text.trim_end_matches('=');
    let pad = text.len() - body.len();
    if body.is_empty() || pad > 2 || !(body.len() + pad).is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(body.len() * 3 / 4);
    let (mut bits, mut held) = (0_u32, 0_u32);
    for byte in body.bytes() {
        let six = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        held = held << 6 | u32::from(six);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// 失敗の時点の絵の答え（`{ contentType, base64 }`）から、出す物。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FailureShot {
    /// WebP の絵（byte）。
    Image(Vec<u8>),
    /// 形式が、WebP でない（答えの言う形式）。
    NotWebp(String),
    /// 中身が、base64 でないか、WebP の頭を持たない。
    Invalid,
}

/// 失敗の時点の絵の答えを読む。**形式が WebP でない答え・base64 でない字・WebP の頭（`RIFF`…`WEBP`）を持たない
/// 中身は、出さない**（絵は、取り込みのページの中身で、形式を確かめずに開くと、絵でない物を、画面の origin で
/// 開く事になる）。
pub fn failure_shot(json: &str) -> Result<FailureShot, Unreadable> {
    let body: Value =
        serde_json::from_str(json).map_err(|_| Unreadable("failure-screenshot".to_owned()))?;
    let kind = body.get("contentType").map(shown).unwrap_or_default();
    if kind != SCREENSHOT_MIME {
        return Ok(FailureShot::NotWebp(kind.chars().take(80).collect()));
    }
    let bytes = body
        .get("base64")
        .and_then(Value::as_str)
        .and_then(base64_bytes)
        .filter(|bytes| bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP");
    Ok(bytes.map_or(FailureShot::Invalid, FailureShot::Image))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const CRAWL: &str = "5b0c0003-6a1e-4000-8000-000000000003";

    fn line(ms: f64, source: &str, level: &str, msg: &str, data: Value) -> Value {
        json!({ "at": "2026-12-01T00:00:10.000Z", "ms": ms, "source": source, "level": level, "msg": msg, "data": data })
    }

    fn read(body: Value) -> Answer {
        answer(&body.to_string()).expect("読める")
    }

    fn sample() -> Answer {
        read(json!({
            "page": { "url": "https://example.com/" },
            "archive": { "id": "a-1", "objectKey": "k" },
            "reason": null,
            "capture": {
                "status": "timeout", "timestamp": "2026-12-01T00:00:14.000Z", "captureProcessingTimeMs": 4000,
                "failureScreenshot": true, "document": { "url": "https://example.com/doc" },
                "errorDetails": { "type": "timeout", "message": "took too long" },
                "settle": { "endedBy": "network-quiet", "waitedMs": 500, "devicePixelRatio": 1,
                    "load": { "atMs": 100 }, "network": { "quietAtMs": 400 }, "dom": {}, "cpu": { "quietAtMs": 450 } },
                "random": { "recorded": true, "draws": 12, "truncated": true },
                "screenshots": [
                    { "stage": "after-capture-scripts", "skipped": "failed" },
                    { "stage": "after-load", "url": "urn:browserhive:screenshot:after-load:https://example.com/doc", "date": "2026-12-01T00:00:11.500Z", "bytes": 4096, "record": "<urn:uuid:1>" },
                ],
            },
            "log": { "dropped": 2, "lines": [
                { "at": "2026-12-01T00:00:10.100Z", "ms": 100, "source": "browserhive", "level": "info", "msg": "step navigate", "data": { "step": "navigate" } },
                line(300.0, "browserhive", "debug", "settle, dpr=1", json!({ "step": "navigate" })),
                { "at": "x", "ms": 350, "source": "browserhive", "level": "debug", "msg": "settle, dpr=2", "dpr": 2, "data": { "step": "navigate" } },
                { "at": "x", "ms": 360, "source": "browserhive", "level": "debug", "msg": "settle, dpr=1", "dpr": 1, "data": { "step": "navigate" } },
                line(900.0, "page", "warn", "console text", Value::Null),
                line(1000.0, "browserhive", "info", "step capture-scripts", json!({ "step": "capture-scripts" })),
                line(1100.0, "browserhive", "debug", "run script", json!({ "script": "autoscroll", "index": 0 })),
                line(1200.0, "browserhive", "debug", "snapshot after-load taken", json!({ "step": "capture-scripts" })),
                line(1500.0, "browserhive", "warn", "script done", json!({ "script": "autoscroll", "index": 0, "elapsedMs": 400 })),
                line(1600.0, "browserhive", "debug", "run script", json!({ "script": "late", "index": 1 })),
                line(1700.0, "script", "log", "from script", json!("cut text")),
            ] },
            "trace": { "dropped": 3,
                "counts": { "finished": 2, "redirected": 1, "failed": 1, "pending": 2, "notArchived": 1, "denied": 0, "evicted": 0 },
                "lines": [
                    { "ms": 200, "durationMs": 300, "outcome": "finished", "url": "https://example.com/", "method": "GET",
                      "timing": { "dnsMs": 10, "connectMs": 20, "waitMs": 100, "receiveMs": 50 },
                      "response": { "status": 200, "protocol": "h2", "fromCache": true }, "encodedBytes": 1234, "hop": 0 },
                    { "ms": 150, "outcome": "pending", "url": "https://example.com/slow" },
                    { "ms": 150, "outcome": "pending", "endUnobservable": true, "url": "https://frame.example/" },
                    { "ms": 600, "durationMs": 900, "outcome": "failed", "url": "https://example.com/x", "error": "net::ERR" },
                    { "ms": 700, "outcome": "not-archived", "url": "https://example.com/skip", "urlCut": true },
                ] },
        }))
    }

    #[test]
    fn 行き先は_id_の形の時だけ組む() {
        assert_eq!(
            trace_path(CRAWL, "42").as_deref(),
            Some("/api/crawls/5b0c0003-6a1e-4000-8000-000000000003/pages/42/trace")
        );
        assert_eq!(
            failure_shot_path(CRAWL, "42").as_deref(),
            Some(
                "/api/crawls/5b0c0003-6a1e-4000-8000-000000000003/pages/42/trace/failure-screenshot"
            )
        );
        assert_eq!(trace_path("a.b", "42"), None);
        assert_eq!(trace_path(CRAWL, "x"), None);
        assert_eq!(trace_path(CRAWL, ""), None);
        assert_eq!(
            index_lines_path("a-1", 500).as_deref(),
            Some("/wacz/a-1/lines?path=indexes%2Findex.cdxj&from=500&count=500")
        );
        assert_eq!(
            index_line_path("a-1", 7).as_deref(),
            Some("/wacz/a-1/line?path=indexes%2Findex.cdxj&n=7")
        );
        assert_eq!(index_lines_path("a/1", 0), None);
    }

    #[test]
    fn 秒と長さの字() {
        for (ms, want) in [
            (0.0, "0.00"),
            (3100.0, "3.10"),
            (125.0, "0.13"),
            (9994.0, "9.99"),
            (9999.0, "10.00"),
            (10_000.0, "10.0"),
            (65_432.0, "65.4"),
        ] {
            assert_eq!(seconds(ms), want, "{ms}");
        }
        assert_eq!(seconds(f64::NAN), "—");
        assert_eq!(length(23.4), Length::Ms("23".to_owned()));
        assert_eq!(length(0.5), Length::Ms("1".to_owned()));
        assert_eq!(length(999.4), Length::Ms("999".to_owned()));
        assert_eq!(length(999.5), Length::Ms("1000".to_owned()));
        assert_eq!(length(1550.0), Length::Seconds("1.55".to_owned()));
        assert_eq!(length(f64::INFINITY), Length::None);
    }

    #[test]
    fn 軸は_ログの行か_取り込みの長さから組む() {
        // ログの最初の行の `at − ms` が、起点。終わりは、取り込みが終わった時刻と、最後の行の、遅い方。
        let read = sample();
        let axis = axis(&read).expect("軸を組める");
        let origin = epoch_ms("2026-12-01T00:00:10.000Z").expect("時刻") as f64;
        assert_eq!(
            (axis.origin_ms, axis.end_ms, axis.from_log),
            (origin, 4000.0, true)
        );
        // ログが無ければ、取り込みの長さから。
        let bare = read_capture_only();
        let axis = super::axis(&bare).expect("軸を組める");
        assert_eq!((axis.end_ms, axis.from_log), (4000.0, false));
        // どちらも無ければ、組めない。
        assert_eq!(super::axis(&Answer::default()), None);
        // 最後の行が、終わった時刻より遅ければ、行まで。短い取り込みでも、長さは 1 以上。
        let late = read_lines(json!([line(
            9000.0,
            "browserhive",
            "info",
            "step x",
            json!({ "step": "x" })
        )]));
        assert_eq!(super::axis(&late).expect("軸").end_ms, 9000.0);
        let tiny = read_lines(json!([line(0.0, "page", "log", "m", Value::Null)]));
        assert_eq!(super::axis(&tiny).expect("軸").end_ms, 1.0);
    }

    fn read_lines(lines: Value) -> Answer {
        read(json!({ "log": { "lines": lines } }))
    }

    #[test]
    fn 段_細部_スクリプト_console_待ち_写しを_ログから読む() {
        let read = sample();
        let lines = read.log.as_deref().expect("ログ");
        let end = 4000.0;
        // 段: 次の段の行まで。最後の段は、軸の終わりまで。
        let spans = |bars: &[Bar]| -> Vec<(String, f64, f64)> {
            bars.iter()
                .map(|bar| (bar.text.clone(), bar.from_ms, bar.to_ms))
                .collect()
        };
        assert_eq!(
            spans(&steps(lines, end)),
            [
                ("navigate".to_owned(), 100.0, 1000.0),
                ("capture-scripts".to_owned(), 1000.0, 4000.0)
            ]
        );
        // 細部: 次の目印か、次の段の行まで。スクリプトの行（`step` を持たない）は、入らない。
        assert_eq!(
            spans(&details(lines, end)),
            [
                ("settle, dpr=1".to_owned(), 300.0, 350.0),
                ("settle, dpr=2".to_owned(), 350.0, 360.0),
                ("settle, dpr=1".to_owned(), 360.0, 1000.0),
                ("snapshot after-load taken".to_owned(), 1200.0, 4000.0),
            ]
        );
        assert_eq!(details(lines, end)[1].dpr, Some(2.0));
        assert_eq!(details(lines, end)[0].step.as_deref(), Some("navigate"));
        // スクリプト: 始めた行と、終えた行の対。warn・error で終えた物は、失敗。終えた行の無い物は、軸の終わりまで。
        let bars = scripts(lines, end);
        assert_eq!(
            bars.iter()
                .map(|bar| (
                    bar.text.as_str(),
                    bar.from_ms,
                    bar.to_ms,
                    bar.open,
                    bar.failed
                ))
                .collect::<Vec<_>>(),
            [
                ("autoscroll", 1100.0, 1500.0, false, true),
                ("late", 1600.0, 4000.0, true, false)
            ]
        );
        // console: 取り込みのページの行と、スクリプトが書いた行。
        assert_eq!(
            console(lines)
                .iter()
                .map(|mark| (mark.ms, mark.source.as_str(), mark.level.as_str()))
                .collect::<Vec<_>>(),
            [(900.0, "page", "warn"), (1700.0, "script", "log")]
        );
        // スクリプトの行は、書いた capture script の名を持つ。
        let named = read_lines(json!([
            { "at": "x", "ms": 1, "source": "script", "level": "log", "msg": "m", "script": "hidden-1" },
            { "at": "x", "ms": 2, "source": "page", "level": "log", "msg": "m" },
        ]));
        let named = named.log.expect("ログ");
        assert_eq!(
            (named[0].by.as_deref(), named[1].by.as_deref()),
            (Some("hidden-1"), None)
        );
        // 切られた行の `data`（字）は、欄として読まない。出す字としては、持つ。
        assert_eq!(lines[10].data.as_deref(), Some("cut text"));
        assert_eq!(lines[10].step, None);
        // 待ち: 同じ DPR の、最後の待ち始めの行に、待ちの時刻を足す。
        let capture = read.capture.as_ref().expect("取り込みの答え");
        let wait = settle(capture.settle.as_ref(), lines).expect("待ち");
        assert_eq!(
            (
                wait.from_ms,
                wait.to_ms,
                wait.load_ms,
                wait.network_quiet_ms,
                wait.dom_quiet_ms
            ),
            (360.0, 860.0, Some(460.0), Some(760.0), None)
        );
        assert_eq!(wait.ended_by.as_deref(), Some("network-quiet"));
        // DPR の無い待ちは、最後の待ち始めの行。待ち始めの行が無ければ、置けない。
        let any = SettleFacts {
            waited_ms: Some(10.0),
            ..SettleFacts::default()
        };
        assert_eq!(settle(Some(&any), lines).expect("待ち").from_ms, 360.0);
        assert_eq!(settle(Some(&any), &lines[..1]), None);
        assert_eq!(settle(None, lines), None);
        // `settled` で始まる行は、待ち始めの行でない（語の境）。
        assert!(
            starts_with_word("settle, dpr=1", "settle") && starts_with_word("settle", "settle")
        );
        assert!(!starts_with_word("settled", "settle") && !starts_with_word("settle_x", "settle"));
        // 写し: 細部の行から。URI は、取り込みの答えの、文書の URL で組む。
        let shots = snapshots(lines, Some(capture));
        assert_eq!(shots.len(), 1);
        assert_eq!(
            (
                shots[0].stage.as_str(),
                shots[0].ms,
                shots[0].uri.as_deref()
            ),
            (
                "after-load",
                1200.0,
                Some("urn:browserhive:snapshot:after-load:https://example.com/doc")
            )
        );
        assert_eq!(snapshots(lines, None)[0].uri, None);
        // 止まった段: 成功でない取り込みの、最後の段。
        assert_eq!(stopped_step(&read).as_deref(), Some("capture-scripts"));
        let mut ok = read.clone();
        ok.capture.as_mut().expect("答え").status = Some("success".to_owned());
        assert_eq!(stopped_step(&ok), None);
    }

    #[test]
    fn 要求を_軸に置き_数え_並べ替え_内訳を出す() {
        let read = sample();
        let trace = read.trace.as_ref();
        let list = requests(trace, 4000.0);
        assert_eq!(
            list.iter()
                .map(|one| (one.kind.as_str(), one.shape, one.from_ms, one.to_ms))
                .collect::<Vec<_>>(),
            [
                ("finished", Shape::Bar, 200.0, 500.0),
                ("pending", Shape::Open, 150.0, 4000.0),
                ("unobservable", Shape::Mark, 150.0, 150.0),
                ("failed", Shape::Bar, 600.0, 1500.0),
                ("not-archived", Shape::Mark, 700.0, 700.0),
            ]
        );
        // 数: 終わりを観測できない行は、`pending` から引いて、別に数える。
        let tally = counts(trace);
        assert_eq!(tally.by_kind, [2.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0]);
        assert_eq!((tally.total, tally.dropped), (7.0, 3.0));
        assert_eq!(counts(None), Counts::default());
        // 並べ方: 始まりの順（同じ時刻は、行の順）・長い順（長さを持たない行は、後ろ）。
        let order =
            |by: Sort| -> Vec<usize> { sorted(&list, by).iter().map(|one| one.index).collect() };
        assert_eq!(order(Sort::Start), [1, 2, 0, 3, 4]);
        assert_eq!(order(Sort::Longest), [3, 0, 1, 2, 4]);
        assert_eq!(
            list.iter()
                .filter(|one| troubled(one))
                .map(|one| one.index)
                .collect::<Vec<_>>(),
            [1, 3]
        );
        // 内訳: 6 つの欄と、残り。`timing` か、長さの無い行は、無い。
        let lines = &trace.expect("trace").lines;
        let parts = timing(&lines[0]).expect("内訳");
        assert_eq!(parts.parts, [10.0, 20.0, 0.0, 0.0, 100.0, 50.0]);
        assert_eq!((parts.sum_ms, parts.other_ms), (180.0, 120.0));
        assert_eq!(timing(&lines[1]), None);
        assert_eq!(timing(&lines[3]), None);
        assert!(lines[4].url_cut && lines[0].response.as_ref().expect("応答").from_cache);
    }

    #[test]
    fn 目盛りと_軸の上の位置() {
        assert_eq!(ticks(3040.0), [0.0, 500.0, 1000.0, 1500.0, 2000.0, 2500.0]);
        assert_eq!(
            ticks(800.0),
            [0.0, 100.0, 200.0, 300.0, 400.0, 500.0, 600.0, 700.0]
        );
        assert_eq!(ticks(1.0), [0.0]);
        assert_eq!(ticks(1_000_000.0).len(), 9);
        assert_eq!(percent(500.0, 2000.0), 25.0);
        assert_eq!(percent(-5.0, 2000.0), 0.0);
        assert_eq!(percent(5000.0, 2000.0), 100.0);
        assert_eq!(percent(f64::NAN, 2000.0), 0.0);
        assert_eq!(percent(5.0, 0.0), 0.0);
    }

    #[test]
    fn 絵の項目を_時点の順に並べ_索引の行から_位置を読む() {
        let read = sample();
        let shots = screenshots(&read).expect("欄が在る");
        // 並びは、時点の順。絵の在る項目は、文書の URL・同じ時点の写しの URI・軸の上の位置を持つ。
        assert_eq!(shots.len(), 2);
        let Shot::Kept {
            stage,
            url,
            date,
            bytes,
            document_url,
            snapshot_uri,
            ms,
            ..
        } = &shots[0]
        else {
            panic!("絵が在る");
        };
        assert_eq!(
            (stage.as_str(), *bytes, *ms),
            ("after-load", Some(4096.0), Some(1500.0))
        );
        assert_eq!(document_url.as_deref(), Some("https://example.com/doc"));
        assert_eq!(
            snapshot_uri.as_deref(),
            Some("urn:browserhive:snapshot:after-load:https://example.com/doc")
        );
        assert_eq!(
            shots[1],
            Shot::Skipped {
                stage: "after-capture-scripts".to_owned(),
                skipped: "failed".to_owned()
            }
        );
        assert!(reads_screenshots(&read));
        // 絵の在る時点と混ざる時は、時点ごとに 1 行。全部が同じ理由なら、1 行。
        assert_eq!(
            skip_lines(&shots),
            [(
                Some("after-capture-scripts".to_owned()),
                "failed".to_owned()
            )]
        );
        let none = |why: &str, stage: &str| Shot::Skipped {
            stage: stage.to_owned(),
            skipped: why.to_owned(),
        };
        assert_eq!(
            skip_lines(&[none("disabled", "a"), none("disabled", "b")]),
            [(None, "disabled".to_owned())]
        );
        assert_eq!(
            skip_lines(&[none("disabled", "a"), none("secret", "b")]).len(),
            2
        );
        assert!(skip_lines(&shots[..1]).is_empty());
        // 欄の無い答えは、無い。鍵の無い WACZ・絵の無い取り込みでは、WACZ へ行かない。
        assert_eq!(screenshots(&read_capture_only()), None);
        let mut closed = read.clone();
        closed.archive.as_mut().expect("archive").object_key = None;
        assert!(!reads_screenshots(&closed));
        // 索引の行の頭は、絵の URI と、14 桁の時刻。
        assert_eq!(cdxj_timestamp(date).as_deref(), Some("20261201000011"));
        assert_eq!(cdxj_timestamp("x"), None);
        let head = index_key(url, date);
        assert_eq!(
            head,
            "urn:browserhive:screenshot:after-load:https://example.com/doc 20261201000011 "
        );
        let row = |fields: Value| format!("{head}{fields}");
        let found = row(
            json!({ "mime": "image/webp", "filename": "data.warc.gz", "offset": "2000", "length": 4096 }),
        );
        assert_eq!(
            place_of(&found, url, date),
            Some(("archive/data.warc.gz".to_owned(), 2000, 4096))
        );
        // WebP でない行・位置が揃わない行・ほかの鍵の行は、読まない。
        for fields in [
            json!({ "mime": "text/html", "filename": "data.warc.gz", "offset": "0", "length": "1" }),
            json!({ "mime": "image/webp", "filename": "sub/data.warc.gz", "offset": "0", "length": "1" }),
            json!({ "mime": "image/webp", "filename": "", "offset": "0", "length": "1" }),
            json!({ "mime": "image/webp", "filename": "data.warc.gz", "offset": "0", "length": "0" }),
            json!({ "mime": "image/webp", "filename": "data.warc.gz", "offset": "x", "length": "1" }),
            json!({ "mime": "image/webp", "filename": "data.warc.gz", "length": "1" }),
            json!([]),
        ] {
            assert_eq!(place_of(&row(fields.clone()), url, date), None, "{fields}");
        }
        assert_eq!(place_of(&found, "urn:other", date), None);
        assert_eq!(place_of(&format!("{head}{{"), url, date), None);
        // 切られた行は、頭が鍵に合うか、鍵の途中で切れている時だけ、丸ごと読む。
        assert!(may_hold(&format!("{head}{{\"mime\":\"ima"), url, date));
        assert!(may_hold(&head[..20], url, date));
        assert!(!may_hold(
            "urn:browserhive:screenshot:after-capture",
            url,
            date
        ));
    }

    fn read_capture_only() -> Answer {
        read(json!({ "capture": {
            "status": "success", "timestamp": "2026-12-01T00:00:14.000Z", "captureProcessingTimeMs": 4000,
        } }))
    }

    #[test]
    fn 乱数の記録と_読めない理由を読む() {
        let capture = sample().capture.expect("取り込みの答え");
        assert_eq!(
            capture.random,
            Some(Random::Recorded {
                draws: 12.0,
                truncated: true
            })
        );
        let of = |random: Value| {
            read(json!({ "capture": { "random": random } }))
                .capture
                .expect("答え")
                .random
        };
        assert_eq!(
            of(json!({ "recorded": false, "skipped": "withheld" })),
            Some(Random::NotRecorded {
                skipped: "withheld".to_owned()
            })
        );
        assert_eq!(
            of(json!({ "recorded": false })),
            Some(Random::NotRecorded {
                skipped: String::new()
            })
        );
        assert_eq!(of(json!({ "recorded": true })), None);
        assert_eq!(of(json!("x")), None);
        assert_eq!(read_capture_only().capture.expect("答え").random, None);
        // 読めなかった答え: 理由が在り、取り込みの答え・ログ・trace が無い。
        let refused = read(
            json!({ "page": { "url": "https://example.com/" }, "reason": "not-captured", "capture": null, "log": null, "trace": null }),
        );
        assert_eq!(refused.reason.as_deref(), Some("not-captured"));
        assert!(refused.capture.is_none() && refused.log.is_none() && refused.trace.is_none());
        assert_eq!(axis(&refused), None);
        assert_eq!(answer("[]"), Err(Unreadable("trace".to_owned())));
        // 失敗の時点の絵が在るか・取り込みの誤りの文。
        assert!(capture.failure_screenshot);
        assert_eq!(capture.error.as_deref(), Some("took too long"));
    }

    #[test]
    fn 失敗の時点の絵は_webp_と確かめた物だけを出す() {
        // `RIFF` + 長さ 4 byte + `WEBP` + 中身。
        let webp = "UklGRgAAAABXRUJQVlA4";
        let Ok(FailureShot::Image(bytes)) =
            failure_shot(&json!({ "contentType": "image/webp", "base64": webp }).to_string())
        else {
            panic!("絵として読める");
        };
        assert_eq!(
            (&bytes[..4], &bytes[8..12], bytes.len()),
            (&b"RIFF"[..], &b"WEBP"[..], 15)
        );
        let of = |body: Value| failure_shot(&body.to_string());
        assert_eq!(
            of(json!({ "contentType": "image/svg+xml", "base64": webp })),
            Ok(FailureShot::NotWebp("image/svg+xml".to_owned()))
        );
        assert_eq!(
            of(json!({ "base64": webp })),
            Ok(FailureShot::NotWebp(String::new()))
        );
        // base64 でない字・WebP の頭を持たない中身。
        for bad in ["<svg/>", "UklGRg", "AAAAAAAAAAAAAAAAAAAA", ""] {
            assert_eq!(
                of(json!({ "contentType": "image/webp", "base64": bad })),
                Ok(FailureShot::Invalid),
                "{bad}"
            );
        }
        assert_eq!(
            of(json!({ "contentType": "image/webp" })),
            Ok(FailureShot::Invalid)
        );
        assert_eq!(
            failure_shot("x"),
            Err(Unreadable("failure-screenshot".to_owned()))
        );
        // base64 を解く。
        assert_eq!(base64_bytes("TWFu").as_deref(), Some(&b"Man"[..]));
        assert_eq!(base64_bytes("TWE=").as_deref(), Some(&b"Ma"[..]));
        assert_eq!(base64_bytes("TQ==").as_deref(), Some(&b"M"[..]));
        assert_eq!(base64_bytes("TQ="), None);
        assert_eq!(base64_bytes("T*=="), None);
        assert_eq!(base64_bytes("===="), None);
    }
}
