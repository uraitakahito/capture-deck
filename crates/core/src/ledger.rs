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
    let seed = item
        .get("seeds")
        .and_then(Value::as_array)
        .ok_or_else(|| missing("seeds"))?
        .first()
        .and_then(Value::as_str)
        .unwrap_or("");
    let (captured, failed, discovered) = (
        count("pagesCaptured")?,
        count("pagesFailed")?,
        count("pagesDiscovered")?,
    );
    let max_depth = u8::try_from(count("maxDepth")?).unwrap_or(u8::MAX);
    let running = match text("state")? {
        "running" => true,
        "succeeded" | "failed" => false,
        _ => return Err(missing("state")),
    };
    let state = if running {
        CrawlState::Running
    } else if text("state")? == "failed" {
        CrawlState::Failed
    } else if failed > 0 {
        CrawlState::CompletedWithFailures
    } else if max_depth == 0 {
        CrawlState::SinglePage
    } else {
        CrawlState::Completed
    };
    Ok(Crawl {
        id: id.chars().take(8).collect(),
        origin: without_scheme(seed).to_owned(),
        state,
        // 今の深さは、一覧の答えに無い。終わった物は上限まで辿ったと見て、走っている物は 0 と出す。
        depth: if running { 0 } else { max_depth },
        max_depth,
        captured,
        failed,
        // 待ちは、走っている間だけ数える（見つけた数は、終わった後は、取った数の分母ではない）。
        pending: if running {
            discovered.saturating_sub(captured.saturating_add(failed))
        } else {
            0
        },
        links: discovered,
        started: clock(text("startedAt")?),
    })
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
