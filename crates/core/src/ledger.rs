//! server の答え（JSON）を、画面が描く型に読む。
//!
//! - `GET /healthz`（この server の答え）→ [`Health`]: サインインの設定が在るか・誰としてサインインしているか。
//! - `GET /api/crawls`（capture-ledger の答え。server が中継する）→ [`Crawl`] の並び。
//!
//! 読むのは、画面が出す欄だけ。知らない欄は読み飛ばす（capture-ledger が欄を足しても、読めなくならない）。要る欄が無い・
//! 型が違う時は、どの欄かを言って断る（黙って 0 や空で埋めない）。
use serde_json::Value;

use crate::crawl::{Crawl, CrawlState};

/// 読めなかった訳（どの欄か）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unreadable(pub String);

impl std::fmt::Display for Unreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "cannot read {}", self.0)
    }
}

/// サインインしている人。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Who {
    pub user: String,
    /// 組織（IdP の群）。
    pub groups: Vec<String>,
}

/// `/healthz` の答えのうち、画面が使う所。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Health {
    /// サインインの設定が在るか（無ければ、server は中継しない。画面は、作り物のデータを出す）。
    pub sign_in: bool,
    /// この要求の人（サインインしていなければ無い）。
    pub signed_in: Option<Who>,
}

/// 断りの答え（401 の本文）が、サインインへ移れと言っているか（`{"login": "/login", …}`）。
///
/// server は、セッションが無い・取り直せない時にだけ、`login` を付ける。capture-ledger 自身の 401（取り直した token も
/// 断られた。client を受けない設定、など）には付けない: その時にサインインへ移ると、IdP はサインイン済みなので、
/// 人の手無しに、サインインと画面を回り続ける。
pub fn asks_login(body: &str) -> bool {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|body| body.get("login").map(Value::is_string))
        .unwrap_or(false)
}

/// `/healthz` の答えを読む。
pub fn health(json: &str) -> Result<Health, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("healthz".to_owned()))?;
    let sign_in = match body.get("signIn").and_then(Value::as_str) {
        Some("on") => true,
        Some("off") => false,
        _ => return Err(Unreadable("healthz.signIn".to_owned())),
    };
    let signed_in = match body.get("signedIn") {
        None | Some(Value::Null) => None,
        Some(who) => Some(Who {
            user: who
                .get("user")
                .and_then(Value::as_str)
                .ok_or_else(|| Unreadable("healthz.signedIn.user".to_owned()))?
                .to_owned(),
            groups: who
                .get("groups")
                .and_then(Value::as_array)
                .map(|groups| {
                    groups
                        .iter()
                        .filter_map(|group| group.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default(),
        }),
    };
    Ok(Health { sign_in, signed_in })
}

/// `GET /api/crawls` の答え（`{"crawls": [...]}`）を読む。並びは、答えのまま（新しい順）。
pub fn crawls(json: &str) -> Result<Vec<Crawl>, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("crawls".to_owned()))?;
    let list = body
        .get("crawls")
        .and_then(Value::as_array)
        .ok_or_else(|| Unreadable("crawls".to_owned()))?;
    list.iter()
        .enumerate()
        .map(|(at, item)| crawl(at, item))
        .collect()
}

fn crawl(at: usize, item: &Value) -> Result<Crawl, Unreadable> {
    let missing = |name: &str| Unreadable(format!("crawls[{at}].{name}"));
    let text = |name: &str| {
        item.get(name)
            .and_then(Value::as_str)
            .ok_or_else(|| missing(name))
    };
    // 数は、0 以上の整数として読む（契約は number。小数や負の数は、読めない物として断る）。
    let count = |name: &str| {
        item.get(name)
            .and_then(Value::as_f64)
            .filter(|number| number.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(number))
            .map(|number| number as u32)
            .ok_or_else(|| missing(name))
    };
    let id = text("crawlId")?;
    let seeds = item
        .get("seeds")
        .and_then(Value::as_array)
        .ok_or_else(|| missing("seeds"))?;
    let seed = seeds.first().and_then(Value::as_str).unwrap_or("");
    let (captured, failed, discovered) = (
        count("pagesCaptured")?,
        count("pagesFailed")?,
        count("pagesDiscovered")?,
    );
    let max_depth = u8::try_from(count("maxDepth")?).unwrap_or(u8::MAX);
    let state = match text("state")? {
        "running" => CrawlState::Running,
        "failed" => CrawlState::Failed,
        "succeeded" => ended(
            max_depth,
            failed,
            item.get("stopReason").and_then(Value::as_str),
        ),
        _ => return Err(missing("state")),
    };
    let running = state == CrawlState::Running;
    // 今の深さ: 最後に走った段の深さ（`lastJob.depth`）。無ければ（古い記録・まだ段が無い）、終わった物は上限まで
    // 辿ったと見て、走っている物は 0 と出す。
    let depth = item
        .get("lastJob")
        .and_then(|job| job.get("depth"))
        .and_then(Value::as_f64)
        .filter(|depth| depth.fract() == 0.0 && (0.0..=255.0).contains(depth))
        .map_or(if running { 0 } else { max_depth }, |depth| depth as u8);
    // 見つけた数は、リンクの記録が在るクロールでは「起点を除いた、別々の URL の数」。取れた数・取れなかった数は起点を
    // 含むので、待ちを数える時は、起点の数を足す。
    let recorded = item.get("linksRecorded").and_then(Value::as_bool) == Some(true);
    let wanted = if recorded {
        discovered.saturating_add(u32::try_from(seeds.len()).unwrap_or(u32::MAX))
    } else {
        discovered
    };
    Ok(Crawl {
        id: id.chars().take(8).collect(),
        origin: without_scheme(seed).to_owned(),
        state,
        depth,
        max_depth,
        captured,
        failed,
        // 待ちは、走っている間だけ数える（見つけた数は、終わった後は、取った数の分母ではない）。
        pending: if running {
            wanted.saturating_sub(captured.saturating_add(failed))
        } else {
            0
        },
        links: discovered,
        started: clock(text("startedAt")?),
    })
}

/// 終わった（`succeeded`）クロールの様子。capture-workbench の `stateOf`（`public/format.js`）と同じ順で読む:
/// 辿らないと頼んだ物は「1 枚だけ」・リンクが無かった・みな辿った・深さの上限・ページ数の上限・知らない訳。
/// 緑（[`CrawlState::Completed`]・[`CrawlState::SinglePage`]）は、頼んだ物がみな取れた時だけ。
fn ended(max_depth: u8, failed: u32, stop_reason: Option<&str>) -> CrawlState {
    let whole = failed == 0;
    match (max_depth, stop_reason) {
        (0, _) if whole => CrawlState::SinglePage,
        (0, _) => CrawlState::CompletedWithFailures,
        (_, Some("no_links")) => CrawlState::NoLinks,
        (_, Some("completed")) if whole => CrawlState::Completed,
        (_, Some("completed")) => CrawlState::CompletedWithFailures,
        (_, Some("max_depth")) => CrawlState::MaxDepth,
        (_, Some("max_pages")) => CrawlState::MaxPages,
        _ => CrawlState::Stopped,
    }
}

/// URL から、scheme（`https://`）を除く。
fn without_scheme(url: &str) -> &str {
    url.split_once("://").map_or(url, |(_, rest)| rest)
}

/// 時刻（`2026-12-27T00:13:05.123Z`）を、一覧に出す形（`12-27 00:13Z`）にする。形が違えば、そのまま。
fn clock(stamp: &str) -> String {
    let fits = stamp.len() >= 16
        && stamp.is_char_boundary(16)
        && stamp.as_bytes()[10] == b'T'
        && stamp.as_bytes()[4] == b'-'
        && stamp.as_bytes()[13] == b':';
    if fits {
        format!("{} {}Z", &stamp[5..10], &stamp[11..16])
    } else {
        stamp.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// capture-ledger の答えの形の、作り物のクロール 1 つ（画面が読まない欄も持つ）。
    fn item(state: &str, captured: u32, failed: u32, discovered: u32, max_depth: u32) -> Value {
        serde_json::json!({
            "crawlId": "5b0c0003-6a1e-4000-8000-000000000003",
            "orgId": "acme",
            "seeds": ["https://example.com/docs/", "https://example.org/"],
            "state": state,
            "maxDepth": max_depth,
            "pagesCaptured": captured,
            "pagesFailed": failed,
            "pagesDiscovered": discovered,
            "startedAt": "2026-12-27T00:13:05.123Z",
            "finishedAt": null,
            "stopReason": if state == "succeeded" { Value::from("completed") } else { Value::Null },
            "lastJob": null,
            "linksRecorded": false,
            "requestedByName": "alice",
            "waczCount": 3,
            "anUnknownField": { "added": "later" },
        })
    }

    fn read(items: &[Value]) -> Result<Vec<Crawl>, Unreadable> {
        crawls(&serde_json::json!({ "crawls": items }).to_string())
    }

    #[test]
    fn クロールの一覧を読む() {
        let read = read(&[item("running", 12, 1, 40, 2)]).unwrap();
        assert_eq!(
            read,
            [Crawl {
                id: "5b0c0003".to_owned(),
                origin: "example.com/docs/".to_owned(),
                state: CrawlState::Running,
                depth: 0,
                max_depth: 2,
                captured: 12,
                failed: 1,
                pending: 27,
                links: 40,
                started: "12-27 00:13Z".to_owned(),
            }]
        );
        assert_eq!(crawls(r#"{"crawls":[]}"#).unwrap(), []);
    }

    #[test]
    fn 状態を_画面の様子に読む() {
        let state = |item: Value| read(&[item]).unwrap()[0].state;
        assert_eq!(state(item("running", 0, 0, 0, 2)), CrawlState::Running);
        assert_eq!(
            state(item("succeeded", 10, 0, 10, 2)),
            CrawlState::Completed
        );
        assert_eq!(
            state(item("succeeded", 9, 1, 10, 2)),
            CrawlState::CompletedWithFailures
        );
        assert_eq!(state(item("succeeded", 1, 0, 1, 0)), CrawlState::SinglePage);
        assert_eq!(state(item("failed", 0, 1, 1, 2)), CrawlState::Failed);
        assert_eq!(state(item("failed", 0, 0, 0, 0)), CrawlState::Failed);
    }

    #[test]
    fn 待ちは_走っている間だけ数える() {
        let pending = |item: Value| read(&[item]).unwrap()[0].pending;
        assert_eq!(pending(item("running", 3, 1, 10, 2)), 6);
        // 見つけた数が、取った数より少なくても（数え方の違う古い記録）、負にしない。
        assert_eq!(pending(item("running", 8, 4, 10, 2)), 0);
        assert_eq!(pending(item("succeeded", 3, 0, 10, 2)), 0);
        let done = &read(&[item("succeeded", 3, 0, 10, 2)]).unwrap()[0];
        assert_eq!((done.depth, done.max_depth, done.links), (2, 2, 10));
    }

    #[test]
    fn 止まった訳を読み_打ち切りとリンクなしを_完走と言わない() {
        let state = |reason: Value, failed: u32, max_depth: u32| {
            let mut item = item("succeeded", 5, failed, 20, max_depth);
            item["stopReason"] = reason;
            read(&[item]).unwrap()[0].state
        };
        let reason = |text: &str| Value::from(text);
        assert_eq!(state(reason("completed"), 0, 2), CrawlState::Completed);
        assert_eq!(
            state(reason("completed"), 1, 2),
            CrawlState::CompletedWithFailures
        );
        assert_eq!(state(reason("no_links"), 0, 2), CrawlState::NoLinks);
        assert_eq!(state(reason("max_depth"), 0, 2), CrawlState::MaxDepth);
        assert_eq!(state(reason("max_pages"), 0, 2), CrawlState::MaxPages);
        // 取れなかったページが在っても、打ち切りは打ち切りと言う。
        assert_eq!(state(reason("max_depth"), 3, 2), CrawlState::MaxDepth);
        // 辿らないと頼んだ物は、訳に依らず「1 枚だけ」（取れなかったら、取れない物あり）。
        assert_eq!(state(reason("max_depth"), 0, 0), CrawlState::SinglePage);
        assert_eq!(
            state(reason("completed"), 1, 0),
            CrawlState::CompletedWithFailures
        );
        // 知らない訳・訳の無い古い記録は、完走と言わない。
        assert_eq!(state(reason("paused_by_moon"), 0, 2), CrawlState::Stopped);
        assert_eq!(state(Value::Null, 0, 2), CrawlState::Stopped);
    }

    #[test]
    fn 今の深さは_最後に走った段の深さ_無ければ決めに倒す() {
        let depth = |state: &str, job: Value| {
            let mut item = item(state, 5, 0, 20, 3);
            item["lastJob"] = job;
            read(&[item]).unwrap()[0].depth
        };
        let job = |depth: Value| serde_json::json!({ "id": "j-1", "depth": depth });
        assert_eq!(depth("running", job(Value::from(1))), 1);
        assert_eq!(depth("succeeded", job(Value::from(2))), 2);
        // 無い時: 走っている物は 0、終わった物は上限。
        assert_eq!(depth("running", Value::Null), 0);
        assert_eq!(depth("running", job(Value::Null)), 0);
        assert_eq!(depth("succeeded", Value::Null), 3);
        assert_eq!(depth("succeeded", job(Value::from(-1))), 3);
        assert_eq!(depth("succeeded", job(Value::from(1.5))), 3);
    }

    #[test]
    fn リンクの記録が在るクロールの待ちは_起点の数を足して数える() {
        let mut recorded = item("running", 3, 1, 10, 2);
        recorded["linksRecorded"] = Value::from(true);
        // 見つけた 10（起点を除く）+ 起点 2 − 取れた 3 − 取れなかった 1。
        assert_eq!(read(&[recorded]).unwrap()[0].pending, 8);
    }

    #[test]
    fn サインインへ移れと言う断りを見分ける() {
        assert!(asks_login(r#"{"error":"not signed in","login":"/login"}"#));
        assert!(asks_login(
            r#"{"error":"sign-in expired","login":"/login"}"#
        ));
        // capture-ledger 自身の 401 には、login が無い。
        assert!(!asks_login(r#"{"error":"unauthenticated"}"#));
        assert!(!asks_login(r#"{"login":null}"#));
        assert!(!asks_login(r#"{"login":true}"#));
        assert!(!asks_login("[]"));
        assert!(!asks_login(""));
        assert!(!asks_login("<html>"));
    }

    #[test]
    fn 要る欄が無い_型が違う時は_どの欄かを言って断る() {
        for (name, value) in [
            ("crawlId", serde_json::json!(7)),
            ("state", serde_json::json!("paused")),
            ("pagesCaptured", serde_json::json!("12")),
            ("pagesFailed", serde_json::json!(-1)),
            ("pagesDiscovered", serde_json::json!(1.5)),
            ("maxDepth", Value::Null),
            ("startedAt", Value::Null),
            ("seeds", serde_json::json!("https://example.com/")),
        ] {
            let mut broken = item("running", 1, 0, 1, 1);
            broken[name] = value;
            let error = read(&[item("running", 1, 0, 1, 1), broken]).unwrap_err();
            assert_eq!(error, Unreadable(format!("crawls[1].{name}")), "{name}");
        }
        for json in ["", "[]", "{}", r#"{"crawls":{}}"#, "not json"] {
            assert_eq!(crawls(json), Err(Unreadable("crawls".to_owned())), "{json}");
        }
    }

    #[test]
    fn 起点が無いクロールと_形の違う時刻は_そのまま出す() {
        let mut odd = item("succeeded", 1, 0, 1, 0);
        odd["seeds"] = serde_json::json!([]);
        odd["startedAt"] = serde_json::json!("yesterday");
        odd["crawlId"] = serde_json::json!("abc");
        let read = &read(&[odd]).unwrap()[0];
        assert_eq!(
            (
                read.id.as_str(),
                read.origin.as_str(),
                read.started.as_str()
            ),
            ("abc", "", "yesterday")
        );
        assert_eq!(without_scheme("example.com/a"), "example.com/a");
        assert_eq!(clock("2026-12-27T00:13"), "12-27 00:13Z");
        assert_eq!(
            clock("2026年12月27日 朝の 9 時ごろ"),
            "2026年12月27日 朝の 9 時ごろ"
        );
    }

    #[test]
    fn healthz_を読む() {
        let on = r#"{"ok":true,"version":"0.1.0","signIn":"on","signedIn":{"user":"alice","groups":["acme"]},"writeLimit":1048576}"#;
        assert_eq!(
            health(on).unwrap(),
            Health {
                sign_in: true,
                signed_in: Some(Who {
                    user: "alice".to_owned(),
                    groups: vec!["acme".to_owned()],
                }),
            }
        );
        let off = r#"{"ok":true,"signIn":"off","signedIn":null}"#;
        assert_eq!(
            health(off).unwrap(),
            Health {
                sign_in: false,
                signed_in: None
            }
        );
        let nobody = r#"{"ok":true,"signIn":"on"}"#;
        assert_eq!(
            health(nobody).unwrap(),
            Health {
                sign_in: true,
                signed_in: None
            }
        );
        for (json, field) in [
            ("{}", "healthz.signIn"),
            (r#"{"signIn":true}"#, "healthz.signIn"),
            (
                r#"{"signIn":"on","signedIn":{"groups":[]}}"#,
                "healthz.signedIn.user",
            ),
            ("<html>", "healthz"),
        ] {
            assert_eq!(health(json), Err(Unreadable(field.to_owned())), "{json}");
        }
    }
}
