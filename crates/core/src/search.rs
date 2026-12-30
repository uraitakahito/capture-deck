//! 検索: 語の読み書き（画面の URL と、capture-ledger への問い合わせ）と、答えの読み方。
//!
//! 決めは、capture-workbench の `public/search.js` と同じ: 引いた答えを、行に組む形にするだけで、並べ替えも言い換えも
//! しない。当たりは「アーカイブの 1 時点」で、同じアーカイブが、時点ごとに並ぶ事が在る。返るのは、見てよいアーカイブの
//! 物だけ（絞るのは capture-ledger）。続きを読む道は無い（capture-ledger は、1 度に、決めた数までを返す）。
//!
//! 語は、画面の URL では `?q=` に置く（path に置かない: 語が `.`・`..` の時に、ブラウザが path を畳む）。
use serde_json::Value;

use crate::archives::query_value;
use crate::command::{MAX_CHECK_TARGET, form_encode};
use crate::ledger::{Unreadable, clock, epoch_ms};

/// capture-ledger へ訊く行き先の長さの上限（server が、これより長い行き先を断る）。
pub const MAX_TARGET: usize = MAX_CHECK_TARGET;

/// 語を、URL の `?…` の対にする（`q=<語>`。頭の `?` は付けない。語が空なら、空）。
pub fn query(words: &str) -> String {
    if words.is_empty() {
        String::new()
    } else {
        format!("q={}", form_encode(words))
    }
}

/// 検索の画面の URL。`/search?q=<語>`（語が空なら `/search`）。
pub fn href(words: &str) -> String {
    match query(words).as_str() {
        "" => "/search".to_owned(),
        query => format!("/search?{query}"),
    }
}

/// 画面の URL の `?…` から、語を読む（前後の空白は落とす。無ければ、空）。
pub fn parse(search: &str) -> String {
    query_value(search, "q")
        .unwrap_or_default()
        .trim()
        .to_owned()
}

/// capture-ledger の検索への問い合わせ（path と `?…`）。語は、そのまま `q` に書く（capture-ledger は、空の語を断る）。
pub fn ledger_path(words: &str) -> String {
    format!("/api/search?q={}", form_encode(words))
}

/// 当たり 1 つ（アーカイブの 1 時点）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    /// アーカイブの id。
    pub archive: String,
    /// 時点の名（`after-load` など）。文書の行は、無い。
    pub stage: Option<String>,
    /// 題（無い時は、空）。
    pub title: String,
    /// その行の URL（写しの行では、`urn:` で始まる、写しの URI）。
    pub url: String,
    /// 取り込んだ URL（答えに在る時だけ）。
    pub source: Option<String>,
    /// 撮った時刻（UNIX のミリ秒。読めなければ、無い）と、一覧に出す形の字（UTC。ミリ秒を読めない時に出す）。
    pub captured_ms: Option<i64>,
    pub captured: String,
    /// 当たった所の断片（印の付け方は [`highlight_parts`]）。
    pub highlight: Vec<String>,
    /// 本文を、索引に入れなかった訳（在る時だけ）。
    pub withheld: Option<String>,
    /// 本文を、途中までしか索引に入れていない。
    pub truncated: bool,
}

/// 検索の答えの、読めた物。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub hits: Vec<Hit>,
    /// 見てよい当たりの数（答えに無ければ、行の数）。
    pub total: usize,
}

/// `GET /api/search` の答え（`{"hits": [...], "total": n}`）を読む。並びは、答えのまま。
pub fn found(json: &str) -> Result<Found, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("search".to_owned()))?;
    let hits = body
        .get("hits")
        .and_then(Value::as_array)
        .ok_or_else(|| Unreadable("search.hits".to_owned()))?
        .iter()
        .enumerate()
        .map(|(at, item)| hit(&format!("search.hits[{at}]"), item))
        .collect::<Result<Vec<_>, _>>()?;
    let total = body
        .get("total")
        .and_then(Value::as_u64)
        .and_then(|total| usize::try_from(total).ok())
        .unwrap_or(hits.len());
    Ok(Found { hits, total })
}

fn hit(place: &str, item: &Value) -> Result<Hit, Unreadable> {
    let missing = |name: &str| Unreadable(format!("{place}.{name}"));
    let text = |name: &str| item.get(name).and_then(Value::as_str);
    let filled = |name: &str| text(name).filter(|text| !text.is_empty());
    let captured = text("capturedAt").ok_or_else(|| missing("capturedAt"))?;
    Ok(Hit {
        archive: text("archiveId")
            .ok_or_else(|| missing("archiveId"))?
            .to_owned(),
        stage: filled("stage").map(str::to_owned),
        title: text("title").unwrap_or_default().to_owned(),
        url: text("url").ok_or_else(|| missing("url"))?.to_owned(),
        source: filled("sourceUrl").map(str::to_owned),
        captured_ms: epoch_ms(captured),
        captured: clock(captured),
        highlight: item
            .get("highlight")
            .and_then(Value::as_array)
            .map(|lines| {
                lines
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
        withheld: text("textWithheld").map(str::to_owned),
        truncated: item.get("textTruncated").and_then(Value::as_bool) == Some(true),
    })
}

/// 当たった所の断片を、字と、印の付く字に分ける（`(字, 印が付くか)`）。
///
/// `<em>` と `</em>` だけを、印の境として読む。**ほかは、みな、字のまま**（撮った中身は、他人が書いた物。HTML として
/// 解かない）。閉じていない `<em>` は、字のまま。中が空の印は、捨てる。
pub fn highlight_parts(fragment: &str) -> Vec<(&str, bool)> {
    const OPEN: &str = "<em>";
    const CLOSE: &str = "</em>";
    let mut parts = Vec::new();
    let mut at = 0;
    while let Some(open) = fragment[at..].find(OPEN).map(|found| at + found) {
        let inside = open + OPEN.len();
        let Some(close) = fragment[inside..].find(CLOSE).map(|found| inside + found) else {
            break;
        };
        if open > at {
            parts.push((&fragment[at..open], false));
        }
        if close > inside {
            parts.push((&fragment[inside..close], true));
        }
        at = close + CLOSE.len();
    }
    if at < fragment.len() {
        parts.push((&fragment[at..], false));
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 語を_url_と_問い合わせに書いて_読み戻せる() {
        assert_eq!(href(""), "/search");
        assert_eq!(
            href("東京 天気"),
            "/search?q=%E6%9D%B1%E4%BA%AC+%E5%A4%A9%E6%B0%97"
        );
        assert_eq!(ledger_path("a&b=c"), "/api/search?q=a%26b%3Dc");
        for words in ["東京 天気", "a&b=c", "..", "100%", "x+y", "#frag?"] {
            assert_eq!(parse(&format!("?view=table&{}", query(words))), words);
        }
        // 前後の空白は落とす。語が無ければ、空。
        assert_eq!(parse("?q=+a+b++"), "a b");
        assert_eq!(parse("?view=table"), "");
        assert_eq!(parse(""), "");
    }

    #[test]
    fn 答えを_並びのまま読み_数が無ければ_行の数() {
        let json = r#"{"hits":[
            {"archiveId":"a1","stage":"after-load","url":"urn:browserhive:snapshot:after-load:https://example.org/",
             "title":"Example","objectKey":"k","capturedAt":"2026-12-27T00:13:05.000Z","textTruncated":true,
             "textWithheld":null,"highlight":["x <em>y</em>"],"sourceUrl":"https://example.org/"},
            {"archiveId":"a2","stage":null,"url":"https://example.org/b","title":"","objectKey":"k2",
             "capturedAt":"2026-12-26T00:00:00Z","textTruncated":false,"textWithheld":"no-archive"}
        ],"total":7}"#;
        let found = found(json).expect("読める");
        assert_eq!(found.total, 7);
        assert_eq!(found.hits.len(), 2);
        let first = &found.hits[0];
        assert_eq!(first.stage.as_deref(), Some("after-load"));
        assert_eq!(first.source.as_deref(), Some("https://example.org/"));
        assert!(first.truncated);
        assert_eq!(first.highlight, ["x <em>y</em>"]);
        assert!(first.captured_ms.is_some());
        let second = &found.hits[1];
        assert_eq!(second.stage, None);
        assert_eq!(second.source, None);
        assert_eq!(second.withheld.as_deref(), Some("no-archive"));
        assert!(second.highlight.is_empty());

        assert_eq!(super::found(r#"{"hits":[]}"#).expect("読める").total, 0);
        assert_eq!(
            super::found(r#"{"total":1}"#),
            Err(Unreadable("search.hits".to_owned()))
        );
        assert_eq!(
            super::found(r#"{"hits":[{"archiveId":"a"}]}"#),
            Err(Unreadable("search.hits[0].capturedAt".to_owned()))
        );
    }

    #[test]
    fn 断片は_em_だけを印にして_ほかは字のまま() {
        assert_eq!(
            highlight_parts("前 <em>当たり</em> 後"),
            [("前 ", false), ("当たり", true), (" 後", false)]
        );
        // ほかの tag は、字のまま。
        assert_eq!(
            highlight_parts("<b>x</b><em>y</em><script>"),
            [("<b>x</b>", false), ("y", true), ("<script>", false)]
        );
        // 空の印は捨てる。閉じていない印は、字のまま。
        assert_eq!(highlight_parts("a<em></em>b"), [("a", false), ("b", false)]);
        assert_eq!(highlight_parts("a<em>b"), [("a<em>b", false)]);
        assert_eq!(highlight_parts(""), []);
        // 重なった開きは、初めの開きから、初めの閉じまで。
        assert_eq!(
            highlight_parts("<em><em>x</em>y</em>"),
            [("<em>x", true), ("y</em>", false)]
        );
    }
}
