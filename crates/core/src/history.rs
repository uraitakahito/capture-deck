//! URL の履歴の画面（`/history/<URL>[/<今の id>|/<前の id>/<今の id>]`）: 同じ URL の取り込みの一覧と、選んだ
//! 2 本の差分。
//!
//! 比べるのも、要約するのも、capture-ledger（要約は、Claude の読みで、証拠ではない）。ここが決めるのは、行き先・
//! 行の印（1 つ前から、変わったか）・2 本の選び方。決めは、capture-workbench の `public/history.js` と同じ。
//!
//! capture-workbench と、わざと違える所:
//! - id は、ほかの画面と同じ形の絞り（[`crate::screen::is_id`]。英数字と `-`）で読む（capture-workbench は、UUID の形だけ）。
//! - 画面の path の URL は、[`MAX_URL`] 字まで（長すぎる字を、画面にも、server に訊く行き先にも、組まない）。
use serde_json::Value;

use crate::changes::{Kind, Page, Significance, Summary};
use crate::command::form_encode;
use crate::ledger::{Unreadable, epoch_ms};
use crate::screen::is_id;

/// 履歴を見る URL の長さの上限（字）。
pub const MAX_URL: usize = 2048;

/// capture-ledger に訊く行き先の長さの上限（server の中継が受ける長さ）。URL は、符号にすると長くなる（日本語の 1 字は
/// 9 字）ので、[`MAX_URL`] の内の URL でも、越えうる。越える行き先は、送らない。
pub const MAX_TARGET: usize = crate::command::MAX_CHECK_TARGET;

/// 同じ URL の取り込みの一覧を訊く行き先。`before` は、続きを訊く時に、前の答えの `next` を渡す。
pub fn list_path(url: &str, before: Option<&str>) -> String {
    let mut target = format!("/api/history?url={}", form_encode(url));
    if let Some(before) = before {
        target.push_str("&before=");
        target.push_str(&form_encode(before));
    }
    target
}

/// 2 本の差分を訊く行き先。`after` が「今」、`before` が「前」。id の形でなければ、`None`。
pub fn pair_path(after: &str, before: &str) -> Option<String> {
    (is_id(after) && is_id(before)).then(|| format!("/api/archives/{after}/changes?since={before}"))
}

/// その差分の要約を頼む行き先と、本文（JSON）。
pub fn summary_request(after: &str, before: &str) -> Option<(String, String)> {
    (is_id(after) && is_id(before)).then(|| {
        (
            format!("/api/archives/{after}/changes/summary"),
            serde_json::json!({ "since": before }).to_string(),
        )
    })
}

/// path の 1 区切りとして運べる形にする（ブラウザの `encodeURIComponent` と同じ決め: 英数字と `-_.!~*'()` は
/// そのまま、ほかは UTF-8 の byte を `%XX`）。
pub fn encode_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'0'..=b'9'
            | b'A'..=b'Z'
            | b'a'..=b'z'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(char::from(byte)),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// [`encode_component`] の逆（ブラウザの `decodeURIComponent` と同じ決め）。壊れた符号（`%` の後ろが 16 進 2 字でない・
/// UTF-8 でない byte の並び）は、`None`。
pub fn decode_component(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = text.get(at + 1..at + 3)?;
            if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return None;
            }
            out.push(u8::from_str_radix(hex, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// 履歴を見る URL として、画面の path に書ける字か（空でなく、長すぎない）。`.` と `..` は、path の区切りに書くと、
/// ブラウザが畳んで、別の path に化けるので、受けない。
pub fn is_url(url: &str) -> bool {
    !url.is_empty() && url != "." && url != ".." && url.chars().count() <= MAX_URL
}

/// どこで撮ったか。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    /// 予定（名。予定が消されていれば、無い）。
    Schedule(Option<String>),
    /// 手で始めたクロール。
    Manual,
    /// 分からない（クロールの記録が無い）。
    Unknown,
}

/// 同じ URL の取り込み 1 本。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// アーカイブの id。
    pub id: String,
    /// 撮った時刻（UNIX のミリ秒。読めなければ、無い）。
    pub captured_ms: Option<i64>,
    pub origin: Origin,
    /// 比べられない訳（capture-ledger の語）。
    pub not_comparable: Option<String>,
    /// 文字の digest と、撮り方の digest。
    pub text_sha: Option<String>,
    pub recipe_sha: Option<String>,
    /// 撮った BrowserHive のバージョン。
    pub version: Option<String>,
}

impl Row {
    /// 比べられる行か（capture-ledger が訳を言わず、文字の digest を持つ）。
    pub fn comparable(&self) -> bool {
        self.not_comparable.is_none() && self.text_sha.is_some()
    }
}

/// 一覧の答え 1 ページ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing {
    /// capture-ledger が正規の形に直した URL。
    pub url: String,
    /// 取り込み（撮った時刻の新しい順）。
    pub rows: Vec<Row>,
    /// 続きを訊く時に渡す字（続きが無ければ、無い）。
    pub next: Option<String>,
}

/// `GET /api/history` の答えを読む。
pub fn read(json: &str) -> Result<Listing, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("history".to_owned()))?;
    let text =
        |value: &Value, name: &str| value.get(name).and_then(Value::as_str).map(str::to_owned);
    let rows = body
        .get("archives")
        .and_then(Value::as_array)
        .ok_or_else(|| Unreadable("history.archives".to_owned()))?
        .iter()
        .enumerate()
        .map(|(at, row)| {
            let origin = row.get("origin");
            let kind = origin
                .and_then(|origin| origin.get("kind"))
                .and_then(Value::as_str);
            Ok(Row {
                id: text(row, "id")
                    .ok_or_else(|| Unreadable(format!("history.archives[{at}].id")))?,
                captured_ms: row
                    .get("capturedAt")
                    .and_then(Value::as_str)
                    .and_then(epoch_ms),
                origin: match kind {
                    Some("schedule") => {
                        Origin::Schedule(origin.and_then(|origin| text(origin, "scheduleName")))
                    }
                    Some("manual") => Origin::Manual,
                    _ => Origin::Unknown,
                },
                not_comparable: text(row, "notComparable"),
                text_sha: row.get("text").and_then(|inner| text(inner, "sha256")),
                recipe_sha: text(row, "recipeSha256"),
                version: text(row, "browserhiveVersion"),
            })
        })
        .collect::<Result<Vec<_>, Unreadable>>()?;
    Ok(Listing {
        url: text(&body, "url").ok_or_else(|| Unreadable("history.url".to_owned()))?,
        rows,
        next: text(&body, "next"),
    })
}

/// 行の「1 つ前から」。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Since {
    /// 1 つ前の比べられる行と、文字が同じ。
    Same,
    /// 違う。
    Changed,
    /// それより古い、比べられる行が無い。
    First,
    /// 読んだ中には無いが、続きが在る。
    Unknown,
    /// この行が、比べられない（訳）。
    NotComparable(String),
}

impl Since {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Same => Kind::Ok,
            Self::Changed => Kind::Content,
            Self::First | Self::Unknown => Kind::Plain,
            Self::NotComparable(_) => Kind::Bad,
        }
    }

    /// capture-workbench の `marksOf` の `change` の語（並べる試験で使う）。
    pub fn word(&self) -> &'static str {
        match self {
            Self::Same => "same",
            Self::Changed => "changed",
            Self::First => "first",
            Self::Unknown => "unknown",
            Self::NotComparable(_) => "not_comparable",
        }
    }
}

/// 行の印: 1 つ前から変わったかと、撮り方が、ここで替わったか。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowMark {
    pub since: Since,
    /// 1 つ前の、撮り方の分かる行と、撮り方が違う（撮り方の分からない行には、付けない）。
    pub recipe_changed: bool,
}

/// 行の印（行と同じ並び）。`rows` は新しい順、`more` は、続きが在るか。比べる相手は、1 つ前の**比べられる行**
/// （比べられない行は、飛ばす）。
pub fn marks(rows: &[Row], more: bool) -> Vec<RowMark> {
    rows.iter()
        .enumerate()
        .map(|(at, row)| {
            let older = &rows[at + 1..];
            let recipe_changed = row.recipe_sha.as_ref().is_some_and(|recipe| {
                older
                    .iter()
                    .find_map(|each| each.recipe_sha.as_ref())
                    .is_some_and(|last| last != recipe)
            });
            let since = if row.comparable() {
                match older.iter().find(|each| each.comparable()) {
                    None if more => Since::Unknown,
                    None => Since::First,
                    Some(last) if last.text_sha == row.text_sha => Since::Same,
                    Some(_) => Since::Changed,
                }
            } else {
                Since::NotComparable(
                    row.not_comparable
                        .clone()
                        .unwrap_or_else(|| "no_text".to_owned()),
                )
            };
            RowMark {
                since,
                recipe_changed,
            }
        })
        .collect()
}

/// 選んだ 2 本（「今」と「前」）。「前」だけの形は、無い。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pair {
    pub before: Option<String>,
    pub after: Option<String>,
}

/// 2 本の選びの答え。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picked {
    pub pair: Pair,
    /// 読んだ行に無かった id と、在ったが、比べられない id。
    pub missing: Vec<String>,
    pub unusable: Vec<String>,
    /// 続きを読めば、答えが変わりうるか（名指しの行が、まだ無い・「今」より古い比べられる行が、まだ無い・比べられる
    /// 行が 2 本そろっていない）。呼び手は、続きが在る間だけ、読み足す。
    pub wanting: bool,
}

/// 選ぶ 2 本。`named` は、URL の path が名指した id。
///
/// - 名指しが無ければ、いちばん新しい比べられる行と、その 1 つ前の比べられる行（1 本以下なら、選ばない）。
/// - 「今」だけの名指しなら、その行と、それより古い最初の比べられる行。
/// - 2 本の名指しなら、その 2 本。**「前」は、「今」より古い比べられる行の時だけ**選ぶ（違えば、「今」だけ）。
pub fn pick(rows: &[Row], named: &Pair) -> Picked {
    let Some(after) = named.after.as_deref() else {
        let mut usable = rows.iter().filter(|row| row.comparable());
        return match (usable.next(), usable.next()) {
            (Some(after), Some(before)) => Picked {
                pair: Pair {
                    before: Some(before.id.clone()),
                    after: Some(after.id.clone()),
                },
                ..Picked::default()
            },
            _ => Picked {
                wanting: true,
                ..Picked::default()
            },
        };
    };
    let Some(at) = rows.iter().position(|row| row.id == after) else {
        return Picked {
            missing: vec![after.to_owned()],
            wanting: true,
            ..Picked::default()
        };
    };
    if !rows[at].comparable() {
        return Picked {
            unusable: vec![after.to_owned()],
            ..Picked::default()
        };
    }
    let older = &rows[at + 1..];
    let only_after = |before: Option<String>| Pair {
        before,
        after: Some(after.to_owned()),
    };
    let Some(before) = named.before.as_deref() else {
        let before = older.iter().find(|row| row.comparable());
        return Picked {
            wanting: before.is_none(),
            pair: only_after(before.map(|row| row.id.clone())),
            ..Picked::default()
        };
    };
    match older.iter().find(|row| row.id == before) {
        Some(row) if row.comparable() => Picked {
            pair: only_after(Some(row.id.clone())),
            ..Picked::default()
        },
        Some(_) => Picked {
            pair: only_after(None),
            unusable: vec![before.to_owned()],
            ..Picked::default()
        },
        None => {
            // 読んだ行に在るが、「今」より新しい（か、「今」と同じ）なら、続きを読んでも、出てこない。
            let known = rows.iter().any(|row| row.id == before);
            Picked {
                pair: only_after(None),
                missing: if known {
                    Vec::new()
                } else {
                    vec![before.to_owned()]
                },
                wanting: !known,
                ..Picked::default()
            }
        }
    }
}

/// 「前」に選べる行か。「今」より古い、比べられる行だけ（「今」が無ければ、どれも選べない）。
pub fn may_be_before(rows: &[Row], pair: &Pair, id: &str) -> bool {
    pair.after
        .as_deref()
        .and_then(|after| rows.iter().position(|row| row.id == after))
        .is_some_and(|at| {
            rows[at + 1..]
                .iter()
                .any(|row| row.id == id && row.comparable())
        })
}

/// 「今」を選び直した後の 2 本。「前」が、新しい「今」より古いままなら残し、違えば、それより古い最初の比べられる行に
/// 替える（無ければ、「今」だけ）。比べられない行は、選べない（元のまま）。
pub fn with_after(rows: &[Row], pair: &Pair, after: &str) -> Pair {
    let Some(at) = rows
        .iter()
        .position(|row| row.id == after && row.comparable())
    else {
        return pair.clone();
    };
    let older = &rows[at + 1..];
    let kept = pair.before.as_deref().filter(|before| {
        older
            .iter()
            .any(|row| row.id == *before && row.comparable())
    });
    Pair {
        after: Some(after.to_owned()),
        before: kept.map(str::to_owned).or_else(|| {
            older
                .iter()
                .find(|row| row.comparable())
                .map(|row| row.id.clone())
        }),
    }
}

/// 「前」を選び直した後の 2 本。選べない行なら、元のまま。
pub fn with_before(rows: &[Row], pair: &Pair, before: &str) -> Pair {
    if may_be_before(rows, pair, before) {
        Pair {
            after: pair.after.clone(),
            before: Some(before.to_owned()),
        }
    } else {
        pair.clone()
    }
}

/// 2 本の差分の答え。
#[derive(Clone, Debug, PartialEq)]
pub struct Compared {
    /// 差分の中身（変化の 1 ページと、同じ欄）。`state` は、`same`・`diffed`・`not_comparable`。
    pub page: Page,
    /// 同じと見た訳（`digest`・`lines`）と、比べられない訳。
    pub same_by: Option<String>,
    pub reason: Option<String>,
    pub summary: Option<Summary>,
    /// 撮り方が違うか（どちらかの撮り方が分からなければ、無い）と、比べた行が違うか。
    pub recipe_differs: Option<bool>,
    pub stage_differs: bool,
}

/// 差分の見出しの印。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiffMark {
    Same,
    Changed,
    /// 要約が付けた重さ。
    Significance(Significance),
}

impl DiffMark {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Same => Kind::Ok,
            Self::Changed => Kind::Content,
            Self::Significance(significance) => significance.kind(),
        }
    }
}

impl Compared {
    /// 見出しの印。要約が在れば、Claude の付けた重さ。無ければ「変わった」。同じ 2 本は「同じ」。比べられない答えには、
    /// 無い。
    pub fn mark(&self) -> Option<DiffMark> {
        match self.page.state.as_str() {
            "same" => Some(DiffMark::Same),
            "diffed" => Some(
                self.page
                    .significance
                    .clone()
                    .map_or(DiffMark::Changed, DiffMark::Significance),
            ),
            _ => None,
        }
    }
}

/// `GET /api/archives/{id}/changes` と、要約を頼んだ答え（同じ形）を読む。
pub fn compared(json: &str) -> Result<Compared, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("compare".to_owned()))?;
    let text = |name: &str| body.get(name).and_then(Value::as_str).map(str::to_owned);
    Ok(Compared {
        page: Page::read(&body, "compare")?,
        same_by: text("sameBy"),
        reason: text("reason"),
        summary: Summary::read(body.get("summary")),
        recipe_differs: body.get("recipeDiffers").and_then(Value::as_bool),
        stage_differs: body.get("stageDiffers").and_then(Value::as_bool) == Some(true),
    })
}

/// 末尾の `/` の有無だけを替えた URL。取り込みが 1 本も無い URL の画面が、「こちらではないか」と出す（capture-ledger は、
/// path の末尾の `/` の有無を、別の URL として扱う）。path が `/` だけの URL と、`http`・`https` の URL として読めない
/// 字は、`None`。query と `#` より後ろは、そのまま残す。
///
/// 字は、書いてあるまま替える（capture-workbench は、ブラウザの `URL` で読んで、正規の形に直してから替える）。
pub fn slash_variant(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if !matches!(scheme, "http" | "https") {
        return None;
    }
    let path_at = rest.find('/')?;
    let (host, tail) = rest.split_at(path_at);
    if host.is_empty() || host.contains(['?', '#']) {
        return None;
    }
    let end = tail.find(['?', '#']).unwrap_or(tail.len());
    let (path, after) = tail.split_at(end);
    if path == "/" {
        return None;
    }
    let swapped = match path.strip_suffix('/') {
        Some(cut) => cut.to_owned(),
        None => format!("{path}/"),
    };
    Some(format!("{scheme}://{host}{swapped}{after}"))
}

/// 読めなかった訳が、capture-ledger に、その道が無い事か（Fastify の既定の文は、`Route GET:… not found`）。行が無い・
/// 見えない 404（句は `not found`）とは、別。
pub fn route_missing(status: u16, body: &str) -> bool {
    status == 404
        && serde_json::from_str::<Value>(body)
            .ok()
            .is_some_and(|body| {
                body.get("message")
                    .and_then(Value::as_str)
                    .is_some_and(|message| message.starts_with("Route "))
            })
}

/// 要約の断り（429）の、この月に使った額と、上限。両方が数の時だけ。
pub fn budget(body: &str) -> Option<(f64, f64)> {
    let body: Value = serde_json::from_str(body).ok()?;
    Some((
        body.get("spentUsd")?.as_f64()?,
        body.get("budgetUsd")?.as_f64()?,
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// 行（id・文字の digest・撮り方の digest・比べられない訳）。
    fn row(id: &str, text: Option<&str>, recipe: Option<&str>, reason: Option<&str>) -> Value {
        json!({
            "id": id, "capturedAt": "2026-12-30T00:00:00.000Z", "objectKey": "k", "crawlId": null,
            "origin": { "kind": "manual", "scheduleId": null, "scheduleName": null },
            "recipeSha256": recipe, "browserhiveVersion": "35.1.2",
            "text": text.map(|sha| json!({ "stage": null, "sha256": sha, "chars": 10 })),
            "notComparable": reason,
        })
    }

    /// 新しい順に: a（x）・b（比べられない）・c（x）・d（y）・e（digest が無い）・f（y）。
    fn rows() -> Vec<Row> {
        let body = json!({ "url": "https://example.com/", "next": null, "archives": [
            row("a", Some("x"), Some("r2"), None),
            row("b", Some("x"), None, Some("withheld")),
            row("c", Some("x"), Some("r2"), None),
            row("d", Some("y"), Some("r1"), None),
            row("e", None, None, None),
            row("f", Some("y"), Some("r1"), None),
        ] });
        read(&body.to_string()).expect("読める").rows
    }

    fn named(before: Option<&str>, after: Option<&str>) -> Pair {
        Pair {
            before: before.map(str::to_owned),
            after: after.map(str::to_owned),
        }
    }

    #[test]
    fn 行き先と_path_の符号() {
        assert_eq!(
            list_path("https://example.com/a b?q=1", None),
            "/api/history?url=https%3A%2F%2Fexample.com%2Fa+b%3Fq%3D1"
        );
        assert_eq!(
            list_path("https://example.com/", Some("2026-12-30T00:00:00.000Z")),
            "/api/history?url=https%3A%2F%2Fexample.com%2F&before=2026-12-30T00%3A00%3A00.000Z"
        );
        assert_eq!(
            pair_path("a-1", "b-2").as_deref(),
            Some("/api/archives/a-1/changes?since=b-2")
        );
        assert_eq!(pair_path("a/1", "b"), None);
        assert_eq!(
            summary_request("a-1", "b-2"),
            Some((
                "/api/archives/a-1/changes/summary".to_owned(),
                r#"{"since":"b-2"}"#.to_owned()
            ))
        );
        assert_eq!(summary_request("a", "b.c"), None);
        let url = "https://example.com/a b/日本?q=1&r=(x)*'!~._-";
        let coded = encode_component(url);
        assert_eq!(
            coded,
            "https%3A%2F%2Fexample.com%2Fa%20b%2F%E6%97%A5%E6%9C%AC%3Fq%3D1%26r%3D(x)*'!~._-"
        );
        assert_eq!(decode_component(&coded).as_deref(), Some(url));
        // 小文字の 16 進も読む。壊れた符号は、読まない。
        assert_eq!(decode_component("a%2fb").as_deref(), Some("a/b"));
        for broken in ["%", "%2", "%zz", "%E6%97", "%ff"] {
            assert_eq!(decode_component(broken), None, "{broken}");
        }
        assert!(is_url("x") && !is_url("") && !is_url(".") && !is_url(".."));
        assert!(!is_url(&"a".repeat(MAX_URL + 1)));
    }

    #[test]
    fn 行の印は_1_つ前の比べられる行と比べる() {
        let rows = rows();
        assert!(rows[0].comparable() && !rows[1].comparable() && !rows[4].comparable());
        let said = |more: bool| -> Vec<(&'static str, bool)> {
            marks(&rows, more)
                .iter()
                .map(|mark| (mark.since.word(), mark.recipe_changed))
                .collect()
        };
        assert_eq!(
            said(false),
            [
                ("same", false),
                ("not_comparable", false),
                ("changed", true),
                ("same", false),
                ("not_comparable", false),
                ("first", false),
            ]
        );
        // 続きが在れば、いちばん古い比べられる行は、「続きを読むと分かる」。
        assert_eq!(said(true)[5], ("unknown", false));
        let all = marks(&rows, false);
        assert_eq!(all[1].since, Since::NotComparable("withheld".to_owned()));
        // 訳の無い、比べられない行（digest が無い）は、「文字の記録が無い」。
        assert_eq!(all[4].since, Since::NotComparable("no_text".to_owned()));
        assert_eq!(all[2].since.kind(), Kind::Content);
    }

    #[test]
    fn 選ぶ_2_本() {
        let rows = rows();
        // 名指しが無ければ、新しい方から、比べられる 2 本。
        assert_eq!(
            pick(&rows, &named(None, None)).pair,
            named(Some("c"), Some("a"))
        );
        // 「今」だけ: それより古い、最初の比べられる行。
        assert_eq!(
            pick(&rows, &named(None, Some("c"))).pair,
            named(Some("d"), Some("c"))
        );
        let last = pick(&rows, &named(None, Some("f")));
        assert_eq!((last.pair, last.wanting), (named(None, Some("f")), true));
        // 2 本: 「前」は、「今」より古い比べられる行の時だけ。
        assert_eq!(
            pick(&rows, &named(Some("f"), Some("a"))).pair,
            named(Some("f"), Some("a"))
        );
        let newer = pick(&rows, &named(Some("a"), Some("c")));
        assert_eq!(
            (newer.pair, newer.wanting, newer.missing.len()),
            (named(None, Some("c")), false, 0)
        );
        let unusable = pick(&rows, &named(Some("e"), Some("a")));
        assert_eq!(
            (unusable.pair, unusable.unusable),
            (named(None, Some("a")), vec!["e".to_owned()])
        );
        // 読んだ行に無い id は、続きを読めば、出てきうる。
        let gone = pick(&rows, &named(Some("z"), Some("a")));
        assert_eq!((gone.missing, gone.wanting), (vec!["z".to_owned()], true));
        let no_after = pick(&rows, &named(None, Some("z")));
        assert_eq!((no_after.pair, no_after.wanting), (Pair::default(), true));
        // 比べられない「今」は、選ばない。
        let bad_after = pick(&rows, &named(None, Some("b")));
        assert_eq!(
            (bad_after.pair, bad_after.unusable, bad_after.wanting),
            (Pair::default(), vec!["b".to_owned()], false)
        );
        // 比べられる行が 1 本以下なら、選ばない。
        assert!(pick(&rows[4..], &named(None, None)).wanting);
    }

    #[test]
    fn 選び直す() {
        let rows = rows();
        let pair = named(Some("d"), Some("a"));
        assert!(may_be_before(&rows, &pair, "f") && may_be_before(&rows, &pair, "c"));
        assert!(!may_be_before(&rows, &pair, "a") && !may_be_before(&rows, &pair, "e"));
        assert!(!may_be_before(&rows, &Pair::default(), "f"));
        assert_eq!(with_before(&rows, &pair, "f"), named(Some("f"), Some("a")));
        assert_eq!(with_before(&rows, &pair, "b"), pair);
        // 「今」を古い方へ: 「前」が、まだ古ければ、残す。違えば、次の比べられる行。
        assert_eq!(with_after(&rows, &pair, "c"), named(Some("d"), Some("c")));
        assert_eq!(with_after(&rows, &pair, "d"), named(Some("f"), Some("d")));
        assert_eq!(with_after(&rows, &pair, "f"), named(None, Some("f")));
        assert_eq!(with_after(&rows, &pair, "b"), pair);
        assert_eq!(with_after(&rows, &pair, "z"), pair);
    }

    #[test]
    fn 差分の答えと_見出しの印() {
        let answer = |state: &str, significance: Option<&str>| {
            compared(
                &json!({
                    "url": "https://example.com/", "state": state, "reason": (state == "not_comparable").then_some("too_large"),
                    "sameBy": (state == "same").then_some("lines"), "added": 1, "removed": 0, "hunks": [["+x"]],
                    "recipeDiffers": null, "stageDiffers": true,
                    "before": { "archiveId": "b" }, "after": { "archiveId": "a" },
                    "summary": significance.map(|_| json!({ "model": "m", "promptVersion": 1, "usd": 0.01 })),
                    "significance": significance, "headline": null, "quotes": [],
                })
                .to_string(),
            )
            .expect("読める")
        };
        assert_eq!(answer("same", None).mark(), Some(DiffMark::Same));
        assert_eq!(answer("same", None).same_by.as_deref(), Some("lines"));
        assert_eq!(answer("diffed", None).mark(), Some(DiffMark::Changed));
        assert_eq!(
            answer("diffed", Some("minor")).mark(),
            Some(DiffMark::Significance(Significance::Minor))
        );
        let odd = answer("not_comparable", None);
        assert_eq!(
            (odd.mark(), odd.reason.as_deref()),
            (None, Some("too_large"))
        );
        assert_eq!((odd.recipe_differs, odd.stage_differs), (None, true));
        assert!(answer("diffed", Some("content")).summary.is_some());
        assert_eq!(compared("{}"), Err(Unreadable("compare.url".to_owned())));
    }

    #[test]
    fn 末尾の_slash_だけを替えた_url() {
        for (url, want) in [
            (
                "https://example.com/group",
                Some("https://example.com/group/"),
            ),
            (
                "https://example.com/group/",
                Some("https://example.com/group"),
            ),
            (
                "http://example.com/a/b?q=1#top",
                Some("http://example.com/a/b/?q=1#top"),
            ),
            ("https://example.com/", None),
            ("https://example.com", None),
            ("https://example.com/?q=1", None),
            ("ftp://example.com/a", None),
            ("not a url", None),
        ] {
            assert_eq!(slash_variant(url).as_deref(), want, "{url}");
        }
    }

    #[test]
    fn 道の無い_404_と_要約の上限を読む() {
        assert!(route_missing(
            404,
            r#"{"message":"Route GET:/api/history not found","error":"Not Found"}"#
        ));
        assert!(!route_missing(404, r#"{"error":"not found"}"#));
        assert!(!route_missing(404, ""));
        assert!(!route_missing(400, r#"{"message":"Route x"}"#));
        assert_eq!(
            budget(r#"{"error":"claude budget exhausted","spentUsd":1.25,"budgetUsd":5}"#),
            Some((1.25, 5.0))
        );
        assert_eq!(budget(r#"{"spentUsd":"1"}"#), None);
        // 読めない一覧は、欄を名指す。
        assert_eq!(read("{}"), Err(Unreadable("history.archives".to_owned())));
        assert_eq!(
            read(r#"{"archives":[{}]}"#),
            Err(Unreadable("history.archives[0].id".to_owned()))
        );
        assert_eq!(
            read(r#"{"archives":[]}"#),
            Err(Unreadable("history.url".to_owned()))
        );
    }
}
