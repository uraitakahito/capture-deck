//! 再生の確かめの結果（読み方・行き先）。
//!
//! 確かめるのは capture-ledger（裏で、アーカイブを再生して、撮った時の絵と比べる）。ここは、その答えを読むだけ。
//!
//! - 一覧の行の印: [`Fidelity`]（`GET /api/archives`・`GET /api/crawls/{id}/pages` の行の `fidelity`）
//! - アーカイブ 1 つの詳細: [`Detail`]（`GET /api/archives/{id}/fidelity`）
//! - 比べた絵: [`Picture`]（`GET /api/archives/{id}/fidelity/{試行}/images/{種類}`）
//! - 待ちの様子: [`Status`]（`GET /api/fidelity/status`）
//!
//! **印が無い事は、誤りではない**: 確かめない capture-ledger・機能を入れる前に撮った物・見る許可の無い行・この機能を
//! 知らない古い capture-ledger では、欄が null か、欄そのものが無い。どれも「印が無い」と読む。知らない値も同じ
//! （新しい capture-ledger が値を足しても、一覧が読めなくならない）。
use serde_json::Value;

use crate::ledger::{Unreadable, epoch_ms};
use crate::screen::{is_id, is_uuid};

/// 待ちの様子を訊く行き先。
pub const STATUS_PATH: &str = "/api/fidelity/status";

/// 確かめの結果の印。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fidelity {
    /// 撮った時と、同じ見た目。
    Same,
    /// 違う見た目。
    Differs,
    /// 比べられず、判じられない。
    Undetermined,
    /// まだ確かめていない（待っている）。
    Pending,
    /// 確かめを、終えられなかった。
    Failed,
}

impl Fidelity {
    /// 様子の書き出しに使う名（英語の小文字）。
    pub fn name(self) -> &'static str {
        match self {
            Self::Same => "same",
            Self::Differs => "differs",
            Self::Undetermined => "undetermined",
            Self::Pending => "pending",
            Self::Failed => "failed",
        }
    }

    /// 出す順。
    pub const ALL: [Self; 5] = [
        Self::Same,
        Self::Differs,
        Self::Undetermined,
        Self::Pending,
        Self::Failed,
    ];

    /// 欄 `fidelity`（`{"state": …, "verdict": …}`）を読む。無い・null・知らない値は、印が無い。
    pub fn read(value: Option<&Value>) -> Option<Self> {
        let value = value?;
        let text = |name: &str| value.get(name).and_then(Value::as_str);
        match (text("state")?, text("verdict")) {
            ("waiting", _) => Some(Self::Pending),
            ("failed", _) => Some(Self::Failed),
            ("done", Some("same")) => Some(Self::Same),
            ("done", Some("differs")) => Some(Self::Differs),
            ("done", Some("undetermined")) => Some(Self::Undetermined),
            _ => None,
        }
    }
}

/// 印ごとの数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally([usize; Fidelity::ALL.len()]);

impl Tally {
    /// 印を数える（印の無い物は、数えない）。
    pub fn of(marks: impl IntoIterator<Item = Option<Fidelity>>) -> Self {
        let mut tally = Self::default();
        for mark in marks.into_iter().flatten() {
            tally.0[mark as usize] += 1;
        }
        tally
    }

    pub fn count(&self, mark: Fidelity) -> usize {
        self.0[mark as usize]
    }

    /// 1 つ以上在る印と、その数（[`Fidelity::ALL`] の順）。
    pub fn present(&self) -> impl Iterator<Item = (Fidelity, usize)> {
        Fidelity::ALL
            .into_iter()
            .map(|mark| (mark, self.count(mark)))
            .filter(|(_, count)| *count > 0)
    }
}

/// 比べた絵の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picture {
    /// 撮った時の絵。
    Capture,
    /// 再生した絵。
    Replay,
    /// 違いの絵。
    Diff,
}

impl Picture {
    /// 並べる順。
    pub const ALL: [Self; 3] = [Self::Capture, Self::Replay, Self::Diff];

    /// capture-ledger の語（答えの `pictures` と、行き先の終わり）。
    pub fn name(self) -> &'static str {
        match self {
            Self::Capture => "capture",
            Self::Replay => "replay",
            Self::Diff => "diff",
        }
    }
}

/// アーカイブ 1 つの確かめの、詳細を訊く行き先。id の形でなければ、`None`。
pub fn detail_path(archive: &str) -> Option<String> {
    is_id(archive).then(|| format!("/api/archives/{archive}/fidelity"))
}

/// 絵 1 枚の行き先。試行の id が入るので、確かめ直した後も、同じ行き先の絵は替わらない。id が、中継の
/// 通す形（UUID の小文字）でなければ、`None`。
pub fn picture_path(archive: &str, attempt: &str, picture: Picture) -> Option<String> {
    (is_uuid(archive) && is_uuid(attempt)).then(|| {
        format!(
            "/api/archives/{archive}/fidelity/{attempt}/images/{}",
            picture.name()
        )
    })
}

/// 画面が開く絵の、byte の上限。確かめる側は、絵を 1 枚、数百 KiB で返す。それをはるかに越える物は、開かない。
pub const PICTURE_MAX_BYTES: usize = 16 * 1024 * 1024;

/// 画面に描く時の、絵の長い辺の上限。3 枚を並べて見る大きさには、これで足りる（元の大きさの絵は、新しいタブで見る）。
pub const PICTURE_MAX_EDGE: u32 = 1280;

/// WebP の byte か（頭の印だけを見る）。
pub fn is_webp(bytes: &[u8]) -> bool {
    bytes.len() > 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP"
}

/// WebP の byte が、途中で切れているか（頭に書いてある長さに、足りない）。切れた絵を、読めた所までだけ描いて、開けたと
/// 言うブラウザ（Safari の engine の WebKit）が在るので、開かせる前に見る。
pub fn is_cut_short(webp: &[u8]) -> bool {
    let Some(&[a, b, c, d]) = webp.get(4..8).and_then(|size| size.first_chunk::<4>()) else {
        return true;
    };
    // 書いてあるのは、印（RIFF）と、この長さの欄より後ろの byte の数。
    (webp.len() as u64) < u64::from(u32::from_le_bytes([a, b, c, d])) + 8
}

/// `width` × `height` の絵を、比を保って、長い辺が [`PICTURE_MAX_EDGE`] に収まる大きさにする（小さい絵は、そのまま。
/// 辺は、少なくとも 1）。
pub fn fit(width: u32, height: u32) -> (u32, u32) {
    let long = u64::from(width.max(height)).max(1);
    let max = u64::from(PICTURE_MAX_EDGE);
    if long <= max {
        return (width.max(1), height.max(1));
    }
    let shrink = |edge: u32| {
        let edge = (u64::from(edge) * max + long / 2) / long;
        u32::try_from(edge).unwrap_or(PICTURE_MAX_EDGE).max(1)
    };
    (shrink(width), shrink(height))
}

/// 再生で、誤りになった要求 1 つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub status: u16,
    /// query を落とした URL（落とすのは、確かめる側）。
    pub url: String,
    /// 撮った時の状態の番号（記録に在る時だけ）。
    pub recorded: Option<u16>,
}

/// アーカイブ 1 つの、確かめの詳細。
#[derive(Clone, Debug, PartialEq)]
pub struct Detail {
    pub mark: Fidelity,
    /// 今の確かめのバージョンの結果か。`false` なら、前のバージョンの結果で、確かめ直しを待っている。
    pub current: bool,
    /// 確かめのバージョン（ビューアの tag と、判定の決まりのバージョン）。
    pub version: Option<(String, u64)>,
    /// 絵を訊く時に渡す、試行の id（行き先に書ける形の時だけ）。
    pub attempt: Option<String>,
    /// 判定の訳の語（「同じ」には無い）。
    pub reason: Option<String>,
    /// 最後に落ちた訳の語。
    pub error: Option<String>,
    /// 違った画素の数。
    pub different_pixels: Option<u64>,
    /// 比べられた広さの割合と、その内で違った割合（0〜1）。
    pub compared: Option<f64>,
    pub different: Option<f64>,
    /// 再生で誤りになった要求の数。
    pub failed_requests: Option<u64>,
    /// その一覧（確かめる側が、数を絞って返す。形が違えば、空）。
    pub requests: Vec<Request>,
    /// 確かめた時刻（UNIX のミリ秒）。
    pub checked_ms: Option<i64>,
    /// 訊ける絵（[`Picture::ALL`] の順）。
    pub pictures: Vec<Picture>,
}

/// `GET /api/archives/{id}/fidelity` の答え（`{"fidelity": {...} | null}`）を読む。確かめない物は `None`。
///
/// 印が読めない詳細は、読めない答えとして断る（一覧と違い、ここでは「無い」と言うと、うそになる）。
pub fn detail(json: &str) -> Result<Option<Detail>, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("fidelity".to_owned()))?;
    let item = body
        .get("fidelity")
        .ok_or_else(|| Unreadable("fidelity.fidelity".to_owned()))?;
    if item.is_null() {
        return Ok(None);
    }
    let mark = Fidelity::read(Some(item)).ok_or_else(|| Unreadable("fidelity.state".to_owned()))?;
    let text = |name: &str| item.get(name).and_then(Value::as_str).map(str::to_owned);
    // 割合は、0〜1 の数だけ（外れた値を、% にして出さない）。
    let ratio = |name: &str| {
        item.get(name)
            .and_then(Value::as_f64)
            .filter(|ratio| (0.0..=1.0).contains(ratio))
    };
    Ok(Some(Detail {
        mark,
        // 欄が無ければ、今のバージョンの物と見る（「確かめ直しを待っている」と、言い過ぎない）。
        current: item.get("current").and_then(Value::as_bool) != Some(false),
        version: item.get("version").and_then(version),
        attempt: text("attemptId").filter(|id| is_uuid(id)),
        reason: text("reason"),
        error: text("error"),
        different_pixels: item.get("differentPixels").and_then(whole),
        compared: ratio("comparedRatio"),
        different: ratio("differentRatio"),
        failed_requests: item.get("failedRequests").and_then(whole),
        requests: requests(item.get("details")),
        checked_ms: text("checkedAt").as_deref().and_then(epoch_ms),
        pictures: pictures(item.get("pictures")),
    }))
}

/// 0 以上の整数。`Double` の欄は、`3.0` の形でも届きうる。
fn whole(value: &Value) -> Option<u64> {
    value
        .as_f64()
        .filter(|number| number.fract() == 0.0 && (0.0..=9_007_199_254_740_991.0).contains(number))
        .map(|number| number as u64)
}

fn version(value: &Value) -> Option<(String, u64)> {
    let viewer = value.get("viewer").and_then(Value::as_str)?;
    Some((viewer.to_owned(), value.get("judge").and_then(whole)?))
}

fn pictures(value: Option<&Value>) -> Vec<Picture> {
    let listed = value
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    Picture::ALL
        .into_iter()
        .filter(|picture| listed.iter().any(|name| name == picture.name()))
        .collect()
}

/// `details.replay.requests.failed` を読む。**`details` の中身は、確かめのバージョンで替わりうる**ので、形の違う物は、誤りに
/// せずに飛ばす（数は、`failedRequests` に在る）。
fn requests(details: Option<&Value>) -> Vec<Request> {
    let status = |value: Option<&Value>| {
        value
            .and_then(whole)
            .and_then(|status| u16::try_from(status).ok())
    };
    details
        .and_then(|details| details.pointer("/replay/requests/failed"))
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter_map(|item| {
            Some(Request {
                status: status(item.get("status"))?,
                url: item.get("url").and_then(Value::as_str)?.to_owned(),
                recorded: status(item.get("recordedStatus")),
            })
        })
        .collect()
}

/// 確かめの、待ちの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    /// まだ判定の無いアーカイブの数。
    pub waiting: u64,
    /// 判定を出せなかったアーカイブの数。
    pub failed: u64,
    /// 確かめる側（capture-fidelity と、その Chromium）に届いているか。まだ訊いていなければ、無い。
    pub reachable: Option<bool>,
}

/// `GET /api/fidelity/status` の答えを読む。確かめない配備（`enabled` が真でない）は `None`。
pub fn status(json: &str) -> Result<Option<Status>, Unreadable> {
    let body: Value =
        serde_json::from_str(json).map_err(|_| Unreadable("fidelity status".to_owned()))?;
    let flag = |name: &str| body.get(name).and_then(Value::as_bool);
    if flag("enabled").ok_or_else(|| Unreadable("fidelity status.enabled".to_owned()))? {
        let count = |name: &str| {
            body.get(name)
                .and_then(whole)
                .ok_or_else(|| Unreadable(format!("fidelity status.{name}")))
        };
        Ok(Some(Status {
            waiting: count("waiting")?,
            failed: count("failed")?,
            // サービスに届いても、その先の Chromium に届いていなければ、確かめは進まない。
            reachable: flag("reachable").map(|service| service && flag("chromium") != Some(false)),
        }))
    } else {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ARCHIVE: &str = "5b0c0003-6a1e-4000-8000-000000000003";
    const ATTEMPT: &str = "5b0c0003-6a1e-4000-8000-0000000000a1";

    #[test]
    fn 行の欄を_印に読む() {
        let mark = |value: Value| Fidelity::read(Some(&value));
        for (state, verdict, expected) in [
            ("done", json!("same"), Fidelity::Same),
            ("done", json!("differs"), Fidelity::Differs),
            ("done", json!("undetermined"), Fidelity::Undetermined),
            ("waiting", Value::Null, Fidelity::Pending),
            ("failed", Value::Null, Fidelity::Failed),
        ] {
            assert_eq!(
                mark(json!({ "state": state, "verdict": verdict })),
                Some(expected)
            );
        }
        // 無い・null・知らない値・形の違う値は、印が無い（行は、読める）。
        assert_eq!(Fidelity::read(None), None);
        for value in [
            Value::Null,
            json!("done"),
            json!({}),
            json!({ "state": "done", "verdict": null }),
            json!({ "state": "done", "verdict": "close" }),
            json!({ "state": "paused", "verdict": null }),
            json!({ "state": 1, "verdict": "same" }),
        ] {
            assert_eq!(mark(value.clone()), None, "{value}");
        }
    }

    #[test]
    fn 印を数える() {
        let tally = Tally::of([
            Some(Fidelity::Failed),
            None,
            Some(Fidelity::Same),
            Some(Fidelity::Differs),
            Some(Fidelity::Same),
        ]);
        assert_eq!(
            tally.present().collect::<Vec<_>>(),
            [
                (Fidelity::Same, 2),
                (Fidelity::Differs, 1),
                (Fidelity::Failed, 1)
            ]
        );
        assert_eq!(tally.count(Fidelity::Pending), 0);
        assert_eq!(Tally::of([None, None]).present().count(), 0);
        // 数の置き場は、印の並びと同じ（並びを替えたら、数え間違える）。
        for (at, mark) in Fidelity::ALL.into_iter().enumerate() {
            assert_eq!(mark as usize, at);
        }
    }

    #[test]
    fn 行き先は_id_の形の時だけ組む() {
        assert_eq!(
            detail_path(ARCHIVE).as_deref(),
            Some("/api/archives/5b0c0003-6a1e-4000-8000-000000000003/fidelity")
        );
        assert_eq!(
            picture_path(ARCHIVE, ATTEMPT, Picture::Diff),
            Some(format!(
                "/api/archives/{ARCHIVE}/fidelity/{ATTEMPT}/images/diff"
            ))
        );
        for bad in ["", "..", "a/b", "a%2f", "a?b"] {
            assert_eq!(detail_path(bad), None, "{bad}");
            assert_eq!(picture_path(ARCHIVE, bad, Picture::Capture), None, "{bad}");
            assert_eq!(picture_path(bad, ATTEMPT, Picture::Capture), None, "{bad}");
        }
    }

    fn answer() -> Value {
        json!({ "fidelity": {
            "state": "done", "current": true, "version": { "viewer": "v0.8.0", "judge": 1 },
            "attemptId": ATTEMPT, "attempts": 0, "error": null, "verdict": "differs", "reason": "pixels",
            "differentPixels": 1200.0, "comparedRatio": 0.98, "differentRatio": 0.0123, "failedRequests": 2,
            "details": { "replay": { "requests": { "total": 9, "failedCount": 2, "failed": [
                { "status": 404, "url": "https://example.com/a.png", "recordedStatus": 200 },
                { "status": 404, "url": "https://example.com/b.js" },
            ] } } },
            "checkedAt": "2026-12-27T00:13:05.123Z",
            // 並びは、答えの順でなく、出す順にする。知らない種類は、飛ばす。
            "pictures": ["diff", "heatmap", "replay", "capture"],
        } })
    }

    #[test]
    fn 詳細の答えを読む() {
        let read = detail(&answer().to_string()).unwrap().unwrap();
        assert_eq!(
            read,
            Detail {
                mark: Fidelity::Differs,
                current: true,
                version: Some(("v0.8.0".to_owned(), 1)),
                attempt: Some(ATTEMPT.to_owned()),
                reason: Some("pixels".to_owned()),
                error: None,
                different_pixels: Some(1200),
                compared: Some(0.98),
                different: Some(0.0123),
                failed_requests: Some(2),
                requests: vec![
                    Request {
                        status: 404,
                        url: "https://example.com/a.png".to_owned(),
                        recorded: Some(200),
                    },
                    Request {
                        status: 404,
                        url: "https://example.com/b.js".to_owned(),
                        recorded: None,
                    },
                ],
                checked_ms: Some(1_798_330_385_123),
                pictures: vec![Picture::Capture, Picture::Replay, Picture::Diff],
            }
        );
        // 確かめない物。
        assert_eq!(detail(r#"{"fidelity":null}"#), Ok(None));
    }

    #[test]
    fn 詳細の_省ける欄は_形が違えば無い物と読む() {
        // 待っている間は、数も絵も無い。
        let waiting =
            json!({ "fidelity": { "state": "waiting", "verdict": null, "attemptId": null } });
        let read = detail(&waiting.to_string()).unwrap().unwrap();
        assert_eq!((read.mark, read.current), (Fidelity::Pending, true));
        assert!(read.attempt.is_none() && read.pictures.is_empty() && read.requests.is_empty());

        let mut odd = answer();
        let item = &mut odd["fidelity"];
        item["current"] = json!(false);
        item["attemptId"] = json!("../x");
        item["version"] = json!({ "viewer": "v0.8.0" });
        item["comparedRatio"] = json!(1.5);
        item["differentPixels"] = json!(-1);
        item["details"]["replay"]["requests"]["failed"] = json!([{ "status": "404", "url": "https://example.com/" }, 7, { "status": 500, "url": "https://example.com/c" }]);
        item["pictures"] = json!("capture");
        let read = detail(&odd.to_string()).unwrap().unwrap();
        assert!(!read.current);
        assert_eq!(
            (
                read.attempt,
                read.version,
                read.compared,
                read.different_pixels
            ),
            (None, None, None, None)
        );
        assert_eq!(read.requests.len(), 1);
        assert!(read.pictures.is_empty());
        // `details` の形が、丸ごと替わっても、ほかは読める。
        for details in [Value::Null, json!([]), json!({ "replay": 1 })] {
            let mut body = answer();
            body["fidelity"]["details"] = details;
            let read = detail(&body.to_string()).unwrap().unwrap();
            assert_eq!((read.failed_requests, read.requests.len()), (Some(2), 0));
        }
    }

    #[test]
    fn 読めない詳細は_どの欄かを言う() {
        for (json, field) in [
            ("<html>", "fidelity"),
            ("{}", "fidelity.fidelity"),
            (r#"{"fidelity":{"state":"paused"}}"#, "fidelity.state"),
        ] {
            assert_eq!(detail(json), Err(Unreadable(field.to_owned())), "{json}");
        }
    }

    #[test]
    fn 待ちの様子を読む() {
        let body = |reachable: Value, chromium: Value| {
            json!({ "enabled": true, "waiting": 3, "failed": 1.0, "reachable": reachable, "chromium": chromium })
                .to_string()
        };
        let read = |json: &str| status(json).unwrap().unwrap();
        assert_eq!(
            read(&body(json!(true), json!(true))),
            Status {
                waiting: 3,
                failed: 1,
                reachable: Some(true),
            }
        );
        // サービスか、その先の Chromium の、どちらかに届かなければ、届いていない。まだ訊いていなければ、分からない。
        assert_eq!(
            read(&body(json!(false), Value::Null)).reachable,
            Some(false)
        );
        assert_eq!(
            read(&body(json!(true), json!(false))).reachable,
            Some(false)
        );
        assert_eq!(read(&body(Value::Null, Value::Null)).reachable, None);
        // 確かめない配備。
        assert_eq!(
            status(r#"{"enabled":false,"waiting":0,"failed":0}"#),
            Ok(None)
        );
        for (json, field) in [
            ("x", "fidelity status"),
            ("{}", "fidelity status.enabled"),
            (r#"{"enabled":true}"#, "fidelity status.waiting"),
        ] {
            assert_eq!(status(json), Err(Unreadable(field.to_owned())), "{json}");
        }
    }

    #[test]
    fn 絵を開く前に_webp_かと_描く大きさを決める() {
        assert!(is_webp(b"RIFF\x10\0\0\0WEBPVP8 "));
        for other in [
            &b""[..],
            b"RIFF",
            b"RIFF\x10\0\0\0WAVEfmt ",
            b"\x89PNG\r\n\x1a\n.....",
        ] {
            assert!(!is_webp(other));
        }
        // 頭に書いてある長さは、後ろの 8 byte。
        assert!(!is_cut_short(b"RIFF\x08\0\0\0WEBPVP8 "));
        assert!(!is_cut_short(b"RIFF\x08\0\0\0WEBPVP8 more"));
        assert!(is_cut_short(b"RIFF\x08\0\0\0WEBPVP8"));
        assert!(is_cut_short(b"RIFF\xff\xff\xff\xffWEBPVP8 "));
        assert!(is_cut_short(b"RIFF"));
        for (from, to) in [
            ((1280, 800), (1280, 800)),
            ((2560, 1600), (1280, 800)),
            ((800, 2560), (400, 1280)),
            ((640, 1), (640, 1)),
            // 細長い絵でも、辺が 0 にならない。
            ((16383, 1), (1280, 1)),
            ((0, 0), (1, 1)),
        ] {
            assert_eq!(fit(from.0, from.1), to, "{from:?}");
        }
    }
}
