//! 定期実行: 予定の一覧の読み方と、状態・回・帯の決め。
//!
//! 決めは、capture-workbench の `public/schedules.js` と同じ。**ここは、判定しない**: 状態の語（`health`）を決めるのは
//! capture-ledger で、ここは、語を、画面が字にできる形に分けるだけ。
//!
//! 定期実行の帯に出すのは、3 つの語（走ったまま・遅れている・直近の回が失敗）だけ。順番待ちは、待っているだけなので、出さない。
//! ページの一部だけ失敗した回は、回の欄に出し、帯には出さない（同じサイトが毎日落ちると、帯が出続け、誰も見なくなる）。
use serde_json::Value;

use crate::changes::Change;
use crate::ledger::{Unreadable, epoch_ms};

/// 一覧の道（予定を作る道も、同じ）。
pub const LIST_PATH: &str = "/api/schedules";

/// 読み直す間（秒）。待っている物（順番待ち・「いま撮る」の頼み・走っている回）が在る時と、無い時。
pub const PACE_FAST: f64 = 5.0;
pub const PACE_SLOW: f64 = 30.0;
/// 予定の読みの、答えを待つ長さの上限（秒）。越えたら、読めなかった事にする（capture-workbench と同じ 15 秒。答えない
/// capture-ledger を待ち続けると、「予定を読めない」の帯も出ない）。
pub const PATIENCE: f64 = 15.0;

/// 走ったままのクロールを締める時に、capture-ledger へ送る理由。**保存されるデータになる**（クロールの行の、失敗の
/// 理由）ので、画面の言語の文でなく、決まった英語の句を送る（capture-workbench と同じ句）。
pub const CLOSE_REASON: &str = "closed from the schedules view";

/// 予定への操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// いま撮る。
    Run,
    /// 止める。
    Pause,
    /// 再開。
    Resume,
    /// 撮り方（capture scripts のバージョン）を、今の物で固定し直す。
    Repin,
    /// 消す。
    Delete,
    /// 走ったままのクロールを、失敗として締める。
    Close,
}

impl Action {
    /// 押す前に、確かめるか（戻せない・走っている物を止める操作）。
    pub fn confirms(self) -> bool {
        matches!(self, Self::Delete | Self::Close)
    }

    /// 送る行き先と、本文（JSON）。`schedule` は予定の id、`crawl` は、締める相手のクロールの id の全体（締める時だけ
    /// 使う）。id が、URL に書ける形（[`crate::screen::is_id`]）でなければ、`None`。
    pub fn request(self, schedule: &str, crawl: Option<&str>) -> Option<(String, String)> {
        use crate::screen::is_id;
        let on_schedule = |verb: &str| {
            is_id(schedule).then(|| (format!("{LIST_PATH}/{schedule}/{verb}"), "{}".to_owned()))
        };
        match self {
            Self::Run => on_schedule("run"),
            Self::Pause => on_schedule("pause"),
            Self::Resume => on_schedule("resume"),
            Self::Repin => on_schedule("repin"),
            Self::Delete => on_schedule("delete"),
            Self::Close => crawl.filter(|crawl| is_id(crawl)).map(|crawl| {
                let body = serde_json::json!({ "reason": CLOSE_REASON }).to_string();
                (format!("/api/crawls/{crawl}/failed"), body)
            }),
        }
    }
}

/// 締める頼みの答え（`{"closed": <真偽>}`）から、締めたかを読む。capture-ledger は、もう終わっているクロール・無い
/// クロールにも、200 で `closed: false` を返す（締めていない）。読めなければ、`None`。
pub fn closed(body: &str) -> Option<bool> {
    serde_json::from_str::<Value>(body)
        .ok()?
        .get("closed")?
        .as_bool()
}

/// cron の見本の式（欄に書き写すだけで、ほかの式も書ける）。
pub const CRON_PRESETS: [&str; 2] = ["0 4 * * *", "0 4 * * 1"];

/// 予定を作る本文（JSON）。`request` は、クロールを始める本文（JSON の字。クロールを始める時と、同じ物）。名と式は、
/// 前後の空白を落とす。**検査しない**（cron も、頼みの中身も、capture-ledger が見て、文で答える）。`request` が JSON
/// として読めなければ、`None`。
pub fn create_body(name: &str, cron: &str, request: &str) -> Option<String> {
    let request: Value = serde_json::from_str(request).ok()?;
    Some(
        serde_json::json!({ "name": name.trim(), "cron": cron.trim(), "request": request })
            .to_string(),
    )
}

/// 予定を作れた答え（201）から、次の回の時刻（UNIX のミリ秒）を読む。
pub fn created_next_run(body: &str) -> Option<i64> {
    let body: Value = serde_json::from_str(body).ok()?;
    epoch_ms(body.get("nextRunAt")?.as_str()?)
}

/// 予定を作る頼みを、断られた訳の分け。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CreateRefusal {
    /// 同じ名前の予定が在る（409）。
    SameName,
    /// cron の式を読めない（capture-ledger の言う訳）。
    InvalidCron(Option<String>),
    /// 間隔が短すぎる（その式の間隔と、下限。分）。
    TooOften(Option<u64>, Option<u64>),
    /// ほかの断り（クロールを始める時と、同じ断り）。
    Other,
}

/// 断りの答えを、分ける。
pub fn create_refusal(status: u16, body: &str) -> CreateRefusal {
    if status == 409 {
        return CreateRefusal::SameName;
    }
    let body: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    match body.get("error").and_then(Value::as_str) {
        Some("invalid cron") => {
            CreateRefusal::InvalidCron(body.get("hint").and_then(Value::as_str).map(str::to_owned))
        }
        Some("cron runs too often") => {
            let number = |name: &str| body.get(name).and_then(Value::as_u64);
            CreateRefusal::TooOften(number("gapMinutes"), number("minIntervalMinutes"))
        }
        _ => CreateRefusal::Other,
    }
}

/// 予定の状態（capture-ledger が決めた語）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    /// 止めている。
    Paused,
    /// 回が、走ったまま。
    Stuck,
    /// 次の回が、遅れている。
    Overdue,
    /// 直近の回が、失敗した。
    Failing,
    /// 順番待ち。
    Blocked,
    /// 予定どおり（知らない語も、これにする。capture-workbench と同じ）。
    Ok,
}

impl Health {
    fn read(text: &str) -> Self {
        match text {
            "paused" => Self::Paused,
            "stuck" => Self::Stuck,
            "overdue" => Self::Overdue,
            "failing" => Self::Failing,
            "blocked" => Self::Blocked,
            _ => Self::Ok,
        }
    }

    /// 定期実行の帯に出す状態か。
    pub fn in_band(self) -> bool {
        matches!(self, Self::Stuck | Self::Overdue | Self::Failing)
    }
}

/// 予定が固定している capture script 1 つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    pub id: String,
    pub version: u64,
    /// カタログの、いちばん新しいバージョン（このクロール専用の script は、無い）。
    pub latest: Option<u64>,
}

impl Script {
    /// 固定したバージョンより、新しいバージョンが出ているか。
    pub fn newer(&self) -> Option<u64> {
        self.latest.filter(|latest| *latest > self.version)
    }
}

/// 予定の回 1 つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    /// クロールの id の全体。
    pub crawl: String,
    /// 様子（`running`・`succeeded`・`failed`）。
    pub state: String,
    /// 本来の時刻（「いま撮る」の回は、無い）と、始まった時刻（UNIX のミリ秒）。
    pub scheduled_ms: Option<i64>,
    /// 「いま撮る」の回か（本来の時刻が、答えで `null`）。
    pub now_run: bool,
    pub started_ms: Option<i64>,
    /// 1 回にまとめた、欠けた回の数。
    pub missed: u64,
    pub captured: u64,
    pub failed: u64,
    /// 失敗の理由（capture-ledger の字）。
    pub error: Option<String>,
    /// 前回からの変化（まだ比べていなければ、無い）。
    pub change: Option<Change>,
}

/// 回の結果の分け。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunResult {
    Running,
    Failed,
    /// 一部失敗（撮れた数・失敗の数）。
    Partly(u64, u64),
    /// 撮れた数。
    Captured(u64),
}

impl Run {
    /// 回の結果。
    pub fn result(&self) -> RunResult {
        match self.state.as_str() {
            "running" => RunResult::Running,
            "failed" => RunResult::Failed,
            _ if self.failed > 0 => RunResult::Partly(self.captured, self.failed),
            _ => RunResult::Captured(self.captured),
        }
    }

    /// 本来の時刻からの遅れ。1 分未満と、「いま撮る」の回は、言わない。
    pub fn delay(&self) -> Option<Span> {
        let late = self.started_ms? - self.scheduled_ms?;
        (late >= 60_000).then(|| Span::of(late))
    }
}

/// 長さ。分・時間・日の、どれか 1 つで言う（遅れの大きさが分かれば、足りる）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span {
    Minutes(i64),
    Hours(i64),
    Days(i64),
}

impl Span {
    /// ミリ秒から。負の長さは、0 分。
    pub fn of(ms: i64) -> Self {
        let minutes = ms.div_euclid(60_000);
        if minutes < 60 {
            return Self::Minutes(minutes.max(0));
        }
        let hours = minutes / 60;
        if hours < 48 {
            Self::Hours(hours)
        } else {
            Self::Days(hours / 24)
        }
    }
}

/// cron の式の、言い方。よく使う形だけを言葉にし、ほかの形は、式のまま。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cron {
    /// 毎日（時・分）。
    Daily(u8, u8),
    /// 毎週（曜日の番号。0 が日曜・時・分）。
    Weekly(u8, u8, u8),
    /// 式のまま。
    Raw(String),
}

impl Cron {
    /// 式を読む（`<分> <時> * * <*|曜日>` の形だけを、言葉にする）。
    pub fn read(cron: &str) -> Self {
        let raw = || Self::Raw(cron.to_owned());
        let parts: Vec<&str> = cron.split(' ').collect();
        let [minute, hour, "*", "*", weekday] = parts.as_slice() else {
            return raw();
        };
        // 1〜2 桁の数字だけ（範囲は、見ない。capture-workbench と同じ）。
        let number = |text: &str| {
            ((1..=2).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit()))
                .then(|| text.parse::<u8>().ok())
                .flatten()
        };
        let (Some(minute), Some(hour)) = (number(minute), number(hour)) else {
            return raw();
        };
        match *weekday {
            "*" => Self::Daily(hour, minute),
            day if day.len() == 1 && matches!(day.as_bytes()[0], b'0'..=b'6') => {
                Self::Weekly(day.as_bytes()[0] - b'0', hour, minute)
            }
            _ => raw(),
        }
    }
}

/// 予定 1 つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Schedule {
    pub id: String,
    pub name: String,
    pub health: Health,
    pub cron: String,
    pub timezone: String,
    /// 次の回の時刻と、待っている「いま撮る」の頼みの時刻（UNIX のミリ秒）。
    pub next_run_ms: Option<i64>,
    pub run_requested_ms: Option<i64>,
    /// 「いま撮る」の頼みが、待っているか。
    pub run_requested: bool,
    /// 起点の数。
    pub seeds: usize,
    pub max_depth: u64,
    /// 動いているか（止めていれば、偽）。
    pub enabled: bool,
    pub scripts: Vec<Script>,
    /// 塞いでいる、走行中のクロールの id の全体。
    pub blocked_by: Option<String>,
    /// 直近の回（新しい順）。
    pub runs: Vec<Run>,
}

impl Schedule {
    /// 待っている物の時刻。頼みが在れば、期限と頼みの、早い方。
    fn due_ms(&self) -> Option<i64> {
        match (self.next_run_ms, self.run_requested_ms) {
            (Some(next), Some(asked)) if self.run_requested => Some(next.min(asked)),
            (next, _) => next,
        }
    }

    /// 回が、走ったままの長さ（`now_ms` は、今の時刻）。
    pub fn stuck_for(&self, now_ms: i64) -> Span {
        let started = self.runs.first().and_then(|run| run.started_ms);
        Span::of(now_ms - started.unwrap_or(now_ms))
    }

    /// 次の回の、遅れの長さ。
    pub fn late_by(&self, now_ms: i64) -> Span {
        Span::of(now_ms - self.due_ms().unwrap_or(now_ms))
    }

    /// 「締める」の相手（クロールの id の全体）。止まった回か、遅れの元の、走行中のクロール。走っているだけ
    /// （順番待ち）のクロールは、締めさせない。
    pub fn closable_crawl(&self) -> Option<&str> {
        matches!(self.health, Health::Stuck | Health::Overdue)
            .then_some(self.blocked_by.as_deref())
            .flatten()
    }

    /// 待っている物が在るか（「いま撮る」の頼み・順番待ち・走っている回）。在る間は、速く読み直す。
    fn waiting(&self) -> bool {
        self.run_requested
            || self.health == Health::Blocked
            || self.runs.first().is_some_and(|run| run.state == "running")
    }

    /// 直近の回の、失敗の理由の 1 行（帯に添える。長ければ、切る）。
    pub fn last_error(&self) -> Option<String> {
        let error = self.runs.first()?.error.as_deref()?;
        if error.is_empty() {
            return None;
        }
        let line = error.split('\n').next().unwrap_or_default();
        Some(if line.encode_utf16().count() > 120 {
            let head = String::from_utf16_lossy(&line.encode_utf16().take(120).collect::<Vec<_>>());
            format!("{head}…")
        } else {
            line.to_owned()
        })
    }
}

/// `GET /api/schedules` の答え（`{"schedules": [...]}`）を読む。並びは、答えのまま。
pub fn list(json: &str) -> Result<Vec<Schedule>, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("schedules".to_owned()))?;
    body.get("schedules")
        .and_then(Value::as_array)
        .ok_or_else(|| Unreadable("schedules.schedules".to_owned()))?
        .iter()
        .enumerate()
        .map(|(at, item)| schedule(&format!("schedules.schedules[{at}]"), item))
        .collect()
}

fn schedule(place: &str, item: &Value) -> Result<Schedule, Unreadable> {
    let missing = |name: &str| Unreadable(format!("{place}.{name}"));
    let text = |name: &str| item.get(name).and_then(Value::as_str);
    let need = |name: &str| text(name).map(str::to_owned).ok_or_else(|| missing(name));
    let list = |name: &str| item.get(name).and_then(Value::as_array);
    let scripts = list("scripts")
        .map(|scripts| {
            scripts
                .iter()
                .filter_map(|script| {
                    Some(Script {
                        id: script.get("id")?.as_str()?.to_owned(),
                        version: script.get("version")?.as_u64()?,
                        latest: script.get("latest").and_then(Value::as_u64),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let runs = list("recentRuns")
        .map(|runs| runs.iter().filter_map(run).collect())
        .unwrap_or_default();
    Ok(Schedule {
        id: need("id")?,
        name: need("name")?,
        health: Health::read(text("health").unwrap_or_default()),
        cron: need("cron")?,
        timezone: text("timezone").unwrap_or_default().to_owned(),
        next_run_ms: text("nextRunAt").and_then(epoch_ms),
        run_requested_ms: text("runRequestedAt").and_then(epoch_ms),
        run_requested: item.get("runRequestedAt").is_some_and(|at| !at.is_null()),
        seeds: list("seeds").map_or(0, Vec::len),
        max_depth: item.get("maxDepth").and_then(Value::as_u64).unwrap_or(0),
        enabled: item.get("enabled").and_then(Value::as_bool) != Some(false),
        scripts,
        blocked_by: item
            .get("blockedBy")
            .and_then(|by| by.get("crawlId"))
            .and_then(Value::as_str)
            .map(str::to_owned),
        runs,
    })
}

fn run(item: &Value) -> Option<Run> {
    let text = |name: &str| item.get(name).and_then(Value::as_str);
    let number = |name: &str| item.get(name).and_then(Value::as_u64).unwrap_or(0);
    Some(Run {
        crawl: text("crawlId")?.to_owned(),
        state: text("state").unwrap_or_default().to_owned(),
        scheduled_ms: text("scheduledFor").and_then(epoch_ms),
        now_run: item.get("scheduledFor").is_none_or(Value::is_null),
        started_ms: text("startedAt").and_then(epoch_ms),
        missed: number("scheduleMissed"),
        captured: number("pagesCaptured"),
        failed: number("pagesFailed"),
        error: text("error").map(str::to_owned),
        change: Change::read(item.get("change")),
    })
}

/// 定期実行の帯に出す予定（走ったまま・遅れている・直近の回が失敗）。並びは、一覧のまま。
pub fn in_band(schedules: &[Schedule]) -> impl Iterator<Item = &Schedule> {
    schedules
        .iter()
        .filter(|schedule| schedule.health.in_band())
}

/// タブに出す数（帯に出ている予定の数）。
pub fn trouble_count(schedules: &[Schedule]) -> usize {
    in_band(schedules).count()
}

/// タブ「変化」に出す数: 直近の回の要約が、月の上限か失敗で、止まっている予定の数。
pub fn stalled_count(schedules: &[Schedule]) -> usize {
    schedules
        .iter()
        .filter(|schedule| {
            schedule
                .runs
                .first()
                .and_then(|run| run.change.as_ref())
                .is_some_and(Change::stalled)
        })
        .count()
}

/// 次に読み直すまでの間（秒）。待っている物が在れば、速く。
pub fn pace(schedules: &[Schedule]) -> f64 {
    if schedules.iter().any(Schedule::waiting) {
        PACE_FAST
    } else {
        PACE_SLOW
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, health: &str) -> Value {
        serde_json::json!({
            "id": "5b0c0003-6a1e-4000-8000-000000000003", "name": name, "orgId": "acme",
            "cron": "0 4 * * *", "timezone": "Asia/Tokyo", "enabled": health != "paused",
            "health": health, "blockedBy": null, "nextRunAt": "2026-12-31T19:00:00.000Z",
            "runRequestedAt": null, "seeds": ["https://example.com/"], "maxDepth": 2, "maxPages": 30,
            "scripts": [{ "id": "autoscroll", "version": 2, "latest": 3 }, { "id": "inline-x", "version": 1, "latest": null }],
            "recentRuns": [],
        })
    }

    #[test]
    fn 一覧を読んで_帯と数と間を決める() {
        let mut stuck = item("b", "stuck");
        stuck["blockedBy"] =
            serde_json::json!({ "crawlId": "c-1", "startedAt": "2026-12-30T00:00:00.000Z" });
        stuck["recentRuns"] = serde_json::json!([{
            "crawlId": "c-1", "state": "running", "scheduledFor": "2026-12-30T19:00:00.000Z",
            "startedAt": "2026-12-30T19:03:00.000Z", "scheduleMissed": 2, "pagesCaptured": 5, "pagesFailed": 0,
            "error": null, "change": { "state": "budget_wait", "pagesChanged": 1, "pagesCompared": 4 },
        }]);
        let json = serde_json::json!({ "schedules": [item("a", "ok"), stuck, item("c", "blocked"), item("d", "new-word")] })
            .to_string();
        let read = list(&json).expect("読める");
        assert_eq!(read.len(), 4);
        assert_eq!(read[0].scripts[0].newer(), Some(3));
        assert_eq!(read[0].scripts[1].newer(), None);
        assert_eq!(read[0].seeds, 1);
        assert!(read[0].enabled);
        // 知らない語は、予定どおり。
        assert_eq!(read[3].health, Health::Ok);
        assert_eq!(
            in_band(&read)
                .map(|each| each.name.as_str())
                .collect::<Vec<_>>(),
            ["b"]
        );
        assert_eq!(trouble_count(&read), 1);
        assert_eq!(stalled_count(&read), 1);
        // 走っている回・順番待ちが在れば、速く読み直す。
        assert!((pace(&read) - PACE_FAST).abs() < f64::EPSILON);
        assert!((pace(&read[..1]) - PACE_SLOW).abs() < f64::EPSILON);
        assert_eq!(read[1].closable_crawl(), Some("c-1"));
        assert_eq!(read[2].closable_crawl(), None);
        let run = &read[1].runs[0];
        assert_eq!(run.result(), RunResult::Running);
        assert_eq!(run.delay(), Some(Span::Minutes(3)));
        assert!(!run.now_run);
        assert_eq!(
            list(r#"{"schedules":[{"id":"x"}]}"#),
            Err(Unreadable("schedules.schedules[0].name".to_owned()))
        );
    }

    #[test]
    fn 操作の行き先と本文_予定を作る本文_断りの分け() {
        let id = "5b0c0003-6a1e-4000-8000-000000000003";
        let empty = "{}".to_owned();
        assert_eq!(
            Action::Run.request(id, None),
            Some((format!("/api/schedules/{id}/run"), empty.clone()))
        );
        assert_eq!(
            Action::Delete.request(id, None),
            Some((format!("/api/schedules/{id}/delete"), empty))
        );
        // 締めるのは、クロールの道。理由は、決まった英語の句。
        assert_eq!(
            Action::Close.request(id, Some("c-1")),
            Some((
                "/api/crawls/c-1/failed".to_owned(),
                r#"{"reason":"closed from the schedules view"}"#.to_owned()
            ))
        );
        assert_eq!(Action::Close.request(id, None), None);
        assert_eq!(closed(r#"{"closed":true}"#), Some(true));
        assert_eq!(closed(r#"{"closed":false}"#), Some(false));
        assert_eq!(closed("{}"), None);
        assert_eq!(closed("<html>"), None);
        // id の形でない字は、行き先に組まない。
        assert_eq!(Action::Pause.request("a/b", None), None);
        assert_eq!(Action::Close.request(id, Some("../x")), None);
        assert!(Action::Delete.confirms() && Action::Close.confirms());
        assert!(!Action::Run.confirms() && !Action::Repin.confirms());

        let request = r#"{"maxDepth":0,"seeds":["https://example.com/"]}"#;
        let body: Value =
            serde_json::from_str(&create_body(" nightly ", " 0 4 * * * ", request).expect("本文"))
                .expect("JSON");
        assert_eq!(
            body,
            serde_json::json!({
                "name": "nightly", "cron": "0 4 * * *",
                "request": { "maxDepth": 0, "seeds": ["https://example.com/"] },
            })
        );
        assert_eq!(create_body("n", "c", "not json"), None);
        assert!(created_next_run(r#"{"nextRunAt":"2026-12-31T19:00:00.000Z"}"#).is_some());
        assert_eq!(created_next_run("{}"), None);
        assert_eq!(create_refusal(409, "{}"), CreateRefusal::SameName);
        assert_eq!(
            create_refusal(400, r#"{"error":"invalid cron","hint":"5 fields"}"#),
            CreateRefusal::InvalidCron(Some("5 fields".to_owned()))
        );
        assert_eq!(
            create_refusal(
                400,
                r#"{"error":"cron runs too often","gapMinutes":5,"minIntervalMinutes":60}"#
            ),
            CreateRefusal::TooOften(Some(5), Some(60))
        );
        assert_eq!(
            create_refusal(400, r#"{"error":"seeds"}"#),
            CreateRefusal::Other
        );
    }

    #[test]
    fn 長さと_cron_の言い方() {
        for (ms, span) in [
            (-5, Span::Minutes(0)),
            (59_999, Span::Minutes(0)),
            (60_000, Span::Minutes(1)),
            (59 * 60_000, Span::Minutes(59)),
            (60 * 60_000, Span::Hours(1)),
            (47 * 3_600_000, Span::Hours(47)),
            (48 * 3_600_000, Span::Days(2)),
        ] {
            assert_eq!(Span::of(ms), span, "{ms}");
        }
        assert_eq!(Cron::read("0 4 * * *"), Cron::Daily(4, 0));
        assert_eq!(Cron::read("30 13 * * 1"), Cron::Weekly(1, 13, 30));
        for raw in [
            "*/5 * * * *",
            "0 4 1 * *",
            "0 4 * * 7",
            "0 4 * *",
            "0  4 * * *",
            "000 4 * * *",
        ] {
            assert_eq!(Cron::read(raw), Cron::Raw(raw.to_owned()), "{raw}");
        }
    }
}
