//! 型で落ちたクロールの、型の誤りと、直し方。
//!
//! capture-ledger の道は 2 つ:
//!
//! - `GET /api/crawls/<id>/diagnostics`: 行に固定した組み合わせを、ts-compile-service に送り直した、型の誤り。Claude
//!   は、呼ばない。capture-ledger が、ts-compile の宛先を持たない配備には、道ごと無い。
//! - `POST /api/crawls/<id>/inline/<名前>/fix`（本文は `{}`）: このクロール専用の script の直し方を、Claude に訊く。
//!   **型の検査に通った案だけ**が、200 で返る。Claude の鍵の無い配備には、道ごと無い。
//!
//! 答えの読み方と、言い方の決めは、capture-workbench の画面の関数（`public/fix.js`）と同じ（並べる試験で確かめる）。
//! 道が無い時の 404 と、行が無い・見えない時の 404 を、見分ける（[`crate::history::route_missing`]）。
use serde_json::Value;

use crate::ledger::Unreadable;
use crate::screen::is_id;

/// 失敗の文が、型の検査で落ちた事を言うか（capture-scheduler の、compile の段の文 `compile 422 CompileFailed: …`。
/// 文の頭か、`]` と空白の後ろに在る）。
pub fn failed_on_types(error: &str) -> bool {
    const MARK: &str = "compile 422 ";
    error.match_indices(MARK).any(|(at, _)| {
        let before = &error[..at];
        before.is_empty() || before.trim_end().ends_with(']')
    })
}

/// 型の誤りを取り直す行き先。クロールの id が、行き先に書ける形でなければ、無い。
pub fn diagnostics_path(crawl: &str) -> Option<String> {
    is_id(crawl).then(|| format!("/api/crawls/{crawl}/diagnostics"))
}

/// 直し方を訊く行き先（`POST`）。クロールの id と、名前が、行き先に書ける形でなければ、無い。
pub fn fix_path(crawl: &str, name: &str) -> Option<String> {
    (is_id(crawl) && crate::run::is_inline_name(name))
        .then(|| format!("/api/crawls/{crawl}/inline/{name}/fix"))
}

/// 直し方を訊く本文（空の JSON。書く道の門は、JSON だけを受ける）。
pub const FIX_BODY: &str = "{}";

/// 答えの欄を、字にする（字なら、そのまま。数などは、JSON の字。無ければ、`undefined`: JavaScript の `String(…)` と
/// 同じ字）。
fn stringed(value: Option<&Value>) -> String {
    match value {
        None => "undefined".to_owned(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

/// 型の誤り 1 件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// 誤りの在る capture script の id（受け皿の型や、lib の誤りには、無い）。
    pub script: Option<String>,
    /// どこ（capture script の id。無ければ、file。それも無ければ、`—`）。
    pub place: String,
    /// 行と列（`2:18`。列が無ければ、行だけ。行が無ければ、`—`）。
    pub at: String,
    pub code: String,
    pub message: String,
}

/// 取り直した、型の誤り。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Diagnosis {
    /// 誤りが在る。
    Errors { typescript: String, rows: Vec<Row> },
    /// 今の組み合わせは、型を通る（ts-compile-service のバージョンが変わった時など）。
    Clean { typescript: String },
}

/// `GET /api/crawls/<id>/diagnostics` の答え（`{"typescript": …, "diagnostics": […]}`）を読む。
pub fn diagnosis(json: &str) -> Result<Diagnosis, Unreadable> {
    let body: Value =
        serde_json::from_str(json).map_err(|_| Unreadable("diagnostics".to_owned()))?;
    let found = body
        .get("diagnostics")
        .and_then(Value::as_array)
        .ok_or_else(|| Unreadable("diagnostics.diagnostics".to_owned()))?;
    let typescript = match body.get("typescript") {
        None | Some(Value::Null) => "?".to_owned(),
        known => stringed(known),
    };
    if found.is_empty() {
        return Ok(Diagnosis::Clean { typescript });
    }
    let rows = found
        .iter()
        .map(|one| {
            let text = |name: &str| one.get(name).and_then(Value::as_str).map(str::to_owned);
            let number = |name: &str| one.get(name).filter(|value| !value.is_null());
            let script = text("script");
            let at = match (number("line"), number("col")) {
                (None, _) => "—".to_owned(),
                (Some(line), None) => stringed(Some(line)),
                (Some(line), Some(col)) => {
                    format!("{}:{}", stringed(Some(line)), stringed(Some(col)))
                }
            };
            Row {
                place: script
                    .clone()
                    .or_else(|| text("file"))
                    .unwrap_or_else(|| "—".to_owned()),
                script,
                at,
                code: stringed(one.get("code")),
                message: stringed(one.get("message")),
            }
        })
        .collect();
    Ok(Diagnosis::Errors { typescript, rows })
}

impl Diagnosis {
    /// 必須の変数が、足りないか（`BH0001`）。TypeScript の誤りではなく、値を渡せば通る。
    pub fn lacks_values(&self) -> bool {
        matches!(self, Self::Errors { rows, .. } if rows.iter().any(|row| row.code == "BH0001"))
    }

    /// その capture script に、型の誤りが在るか（「直し方を訊く」を出すか）。**足りない変数が 1 つでも在れば、出さない**:
    /// capture-ledger の直し方の道は、クロールのどこかに `BH0001` が在れば、Claude を呼ばずに、422 で断る。
    pub fn has_errors_in(&self, script: &str) -> bool {
        !self.lacks_values()
            && matches!(self, Self::Errors { rows, .. }
                if rows.iter().any(|row| row.script.as_deref() == Some(script)))
    }
}

/// 直しの、置き換えた範囲 1 つ（元の行の番号 `from`〜`to` を、`after` に替えた）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub from: u32,
    pub to: u32,
    pub before: Vec<String>,
    pub after: Vec<String>,
}

/// 直した誤り 1 件の訳。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub code: String,
    pub line: String,
    pub why: String,
}

/// 使った回数と、費用（Claude を呼んだ答えにだけ、在る）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spent {
    /// Claude との往復の数。
    pub rounds: Option<u64>,
    /// 費用（ドル）。
    pub usd: Option<f64>,
}

/// 答えから、使った回数と費用を読む。
pub fn spent(body: &str) -> Spent {
    let body: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    Spent {
        rounds: body.get("rounds").and_then(Value::as_u64),
        usd: body
            .get("usage")
            .and_then(|usage| usage.get("usd"))
            .and_then(Value::as_f64),
    }
}

/// 直し方の答え（200）。
#[derive(Clone, Debug, PartialEq)]
pub struct Fixed {
    /// 直した TypeScript（無ければ、欄に戻せない）。
    pub source: Option<String>,
    /// 検査に使った、TypeScript のバージョンと、受け皿の型のバージョン（答えに在れば）。
    pub compiled: Option<(String, String)>,
    pub notes: Vec<Note>,
    pub edits: Vec<Edit>,
    pub spent: Spent,
}

/// 直し方の答え（200 の本文）を読む。
pub fn fixed(json: &str) -> Result<Fixed, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("fix".to_owned()))?;
    if !body.is_object() {
        return Err(Unreadable("fix".to_owned()));
    }
    let list = |value: &Value, name: &str| -> Vec<Value> {
        value
            .get(name)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let lines = |value: &Value, name: &str| -> Vec<String> {
        list(value, name)
            .iter()
            .filter_map(|line| line.as_str().map(str::to_owned))
            .collect()
    };
    let whole = |value: &Value, name: &str| {
        value
            .get(name)
            .and_then(Value::as_u64)
            .and_then(|number| u32::try_from(number).ok())
    };
    Ok(Fixed {
        source: body
            .get("source")
            .and_then(Value::as_str)
            .map(str::to_owned),
        compiled: body
            .get("compiled")
            .filter(|value| !value.is_null())
            .map(|compiled| {
                (
                    stringed(compiled.get("typescript")),
                    stringed(compiled.get("hostTypes")),
                )
            }),
        notes: list(&body, "notes")
            .iter()
            .map(|note| Note {
                code: stringed(note.get("code")),
                line: stringed(note.get("line")),
                why: stringed(note.get("why")),
            })
            .collect(),
        edits: list(&body, "edits")
            .iter()
            .filter_map(|edit| {
                Some(Edit {
                    from: whole(edit, "from")?,
                    to: whole(edit, "to")?,
                    before: lines(edit, "before"),
                    after: lines(edit, "after"),
                })
            })
            .collect(),
        spent: spent(json),
    })
}

/// 差分の 1 行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// 足した行か（偽なら、消した行）。
    pub added: bool,
    /// 行の番号（消した行は、元の行の番号。足した行は、直したバージョンの行の番号）。
    pub no: i64,
    pub text: String,
}

/// 差分の、置き換えた範囲 1 つ（見出しの行の番号と、行）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub from: u32,
    pub to: u32,
    pub lines: Vec<Line>,
}

/// 直しの差分を、描く行にする。消した行は、元の行の番号。足した行は、直したバージョンの行の番号で数える（前の範囲で、増えた・
/// 減った行の数を足して）。
pub fn diff(edits: &[Edit]) -> Vec<Hunk> {
    let mut shift: i64 = 0;
    edits
        .iter()
        .map(|edit| {
            let start = i64::from(edit.from) + shift;
            shift += count(&edit.after) - count(&edit.before);
            let removed = edit.before.iter().zip(0..).map(|(text, at)| Line {
                added: false,
                no: i64::from(edit.from) + at,
                text: text.clone(),
            });
            let added = edit.after.iter().zip(0..).map(|(text, at)| Line {
                added: true,
                no: start + at,
                text: text.clone(),
            });
            Hunk {
                from: edit.from,
                to: edit.to,
                lines: removed.chain(added).collect(),
            }
        })
        .collect()
}

fn count(lines: &[String]) -> i64 {
    i64::try_from(lines.len()).unwrap_or(i64::MAX)
}

/// 断りが、誤りではない事を言うか（409: 今の組み合わせは、もう型を通る。画面は、気を付ける色で出す）。
pub fn soft_refusal(status: u16) -> bool {
    status == 409
}

/// 断りの答えの、断った案の訳（`refusals`。字の並び）。
pub fn refusals(body: &str) -> Vec<String> {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|body| body.get("refusals").and_then(Value::as_array).cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|said| said.as_str().map(str::to_owned))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CRAWL: &str = "00000000-0000-4000-8000-000000000001";

    #[test]
    fn 型の検査で落ちた失敗の文を_見分ける() {
        for error in [
            "compile 422 CompileFailed: inline-probe(2,18): error TS2304",
            "[level 0] compile 422 CompileFailed: x",
            "[a]\n compile 422 x",
        ] {
            assert!(failed_on_types(error), "{error}");
        }
        for error in [
            "",
            "the crawl could not start",
            "compile 500 Internal",
            "precompile 422 x",
            "said: compile 422 x",
            "compile 422",
        ] {
            assert!(!failed_on_types(error), "{error}");
        }
    }

    #[test]
    fn 行き先は_id_と名前の形を確かめる() {
        assert_eq!(
            diagnostics_path(CRAWL).as_deref(),
            Some("/api/crawls/00000000-0000-4000-8000-000000000001/diagnostics")
        );
        assert_eq!(diagnostics_path("../x"), None);
        assert_eq!(
            fix_path(CRAWL, "my-script-2").as_deref(),
            Some("/api/crawls/00000000-0000-4000-8000-000000000001/inline/my-script-2/fix")
        );
        for name in ["", "My_Script", "a/b", "..", "a%2Fb"] {
            assert_eq!(fix_path(CRAWL, name), None, "{name}");
        }
        assert_eq!(fix_path("a/b", "probe"), None);
    }

    #[test]
    fn 型の誤りを読み_直し方を訊ける_script_を決める() {
        let read = diagnosis(
            r#"{"typescript":"5.9.3","diagnostics":[
                {"code":"TS2304","message":"Cannot find name 'x'.","line":2,"col":18,"script":"inline-probe"},
                {"code":"TS1005","message":"';' expected.","line":7,"script":"inline-probe"},
                {"code":2322,"message":"lib","file":"lib.dom.d.ts"},
                {"code":"TS1","message":"nowhere"}]}"#,
        )
        .expect("読める");
        let Diagnosis::Errors { typescript, rows } = &read else {
            panic!("誤りが在る");
        };
        assert_eq!(typescript, "5.9.3");
        assert_eq!(
            rows.iter()
                .map(|row| (row.place.as_str(), row.at.as_str(), row.code.as_str()))
                .collect::<Vec<_>>(),
            [
                ("inline-probe", "2:18", "TS2304"),
                ("inline-probe", "7", "TS1005"),
                ("lib.dom.d.ts", "—", "2322"),
                ("—", "—", "TS1")
            ]
        );
        assert!(read.has_errors_in("inline-probe") && !read.has_errors_in("autoscroll"));
        assert!(!read.lacks_values());
        // 必須の変数が足りない行が、1 つでも在れば、直し方は訊けない。
        let lacking = diagnosis(
            r#"{"typescript":"5.9.3","diagnostics":[
                {"code":"BH0001","message":"missing variable query"},
                {"code":"TS2304","message":"x","line":1,"col":1,"script":"inline-probe"}]}"#,
        )
        .expect("読める");
        assert!(lacking.lacks_values() && !lacking.has_errors_in("inline-probe"));
        // 通る組み合わせ。バージョンが無ければ、`?`。
        assert_eq!(
            diagnosis(r#"{"diagnostics":[]}"#),
            Ok(Diagnosis::Clean {
                typescript: "?".to_owned()
            })
        );
        assert!(diagnosis(r#"{"error":"ts-compile unreachable"}"#).is_err());
    }

    #[test]
    fn 直し方の答えを読み_差分の行の番号を_ずらして数える() {
        let read = fixed(
            r#"{"rounds":2,"source":"a\nB\nB2\nd\n","usage":{"usd":0.01234},
                "compiled":{"typescript":"5.9.3","hostTypes":7},
                "notes":[{"code":"TS2304","line":2,"why":"名前を直した"}],
                "edits":[{"from":2,"to":2,"before":["b"],"after":["B","B2"]},{"from":4,"to":5,"before":["d","e"],"after":["d"]}]}"#,
        )
        .expect("読める");
        assert_eq!(read.source.as_deref(), Some("a\nB\nB2\nd\n"));
        assert_eq!(read.compiled, Some(("5.9.3".to_owned(), "7".to_owned())));
        assert_eq!(
            read.spent,
            Spent {
                rounds: Some(2),
                usd: Some(0.01234)
            }
        );
        assert_eq!(
            read.notes,
            [Note {
                code: "TS2304".to_owned(),
                line: "2".to_owned(),
                why: "名前を直した".to_owned()
            }]
        );
        let hunks = diff(&read.edits);
        let lines = |hunk: &Hunk| -> Vec<(bool, i64, String)> {
            hunk.lines
                .iter()
                .map(|line| (line.added, line.no, line.text.clone()))
                .collect()
        };
        assert_eq!((hunks[0].from, hunks[0].to), (2, 2));
        assert_eq!(
            lines(&hunks[0]),
            [
                (false, 2, "b".to_owned()),
                (true, 2, "B".to_owned()),
                (true, 3, "B2".to_owned())
            ]
        );
        // 前の範囲で、1 行増えた: 足した行の番号は、1 つ後ろ。
        assert_eq!(
            lines(&hunks[1]),
            [
                (false, 4, "d".to_owned()),
                (false, 5, "e".to_owned()),
                (true, 5, "d".to_owned())
            ]
        );
        // 欄の欠けた答え。
        let bare = fixed("{}").expect("読める");
        assert_eq!(
            (bare.source, bare.compiled, bare.spent),
            (None, None, Spent::default())
        );
        assert!(fixed("[]").is_err());
        assert_eq!(
            refusals(
                r#"{"error":"no fix passed the checks","refusals":["changes behaviour",1,"adds any"]}"#
            ),
            ["changes behaviour", "adds any"]
        );
        assert_eq!(
            spent(r#"{"error":"claude refused","rounds":3,"usage":{"usd":0.5}}"#),
            Spent {
                rounds: Some(3),
                usd: Some(0.5)
            }
        );
    }
}
