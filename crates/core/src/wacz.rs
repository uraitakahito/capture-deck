//! WACZ の中身の画面（`/archive/<アーカイブの id>[/<中のファイル>[:<行>]]`）: 中のファイルの木・行の窓・WARC の
//! レコードの一覧と 1 本。
//!
//! 中身を読むのは、検証の daemon（wacz-validator）で、画面は、server の `/wacz/<id>/…` を通して訊く。ここが決めるのは、
//! 行き先・木の並べ方・印・言い方の分け。決めは、capture-workbench の `public/wacz-view.js` と同じ。
//!
//! **WACZ の中身は、撮った相手の site の物**で、書いた人を信じられない。画面は、字として出すだけで、文書や script
//! として開かない（絵の本文は、server が、絵の型の答えだけを、別のタブへ通す）。
//!
//! capture-workbench と、わざと違える所:
//! - 木の並べ方は、path の字（byte）の順（capture-workbench は、ブラウザの `localeCompare` で、端末の言語で順が
//!   替わりうる。WACZ の中の path は、ASCII の小文字・数字・`-`・`.`・`/` が主で、その範囲では、同じ順になる。`_` と
//!   大文字は、順が違いうる）。
//! - 中のファイルの path の、空・`.`・`..` の区切り（`a//b`・`x/../y`・`a/`）は、画面にしない（capture-workbench は、
//!   受ける）。符号にした形でも、生の `/` で書いた形でも、同じ。
//! - アーカイブの id は、ほかの画面と同じ形の絞り。中のファイルの path は、[`MAX_PATH`] 字まで。行の番号と、数は、
//!   `u64` に収まる数だけ。
//! - 索引の行から取るレコードの位置（[`record_opener`]）は、10 進の数字だけの字を、数に読む（capture-workbench は、
//!   JavaScript の `Number()` で読むので、空の字を 0 に、`1e3`・前後に空白の在る字も、数に読む。負の offset も通す）。
use serde_json::Value;

use crate::check::{Entry, Severity};
use crate::command::form_encode;
use crate::ledger::Unreadable;
use crate::number::to_fixed;
use crate::screen::is_id;

/// 行・レコードの窓の大きさ（1 度に読む数）。
pub const WINDOW: u64 = 200;

/// 中のファイルの path の長さの上限（server の中継と、同じ値）。
pub const MAX_PATH: usize = 4096;

/// 画面の path と、訊く行き先に書ける、中のファイルの path か: [`MAX_PATH`] byte までで、`/` で区切った、どの区切りも、
/// 空・`.`・`..` でない（`a//b`・`x/../y`・`a/` は、書けない。画面の URL に、符号にして書いても、生の `/` で書いても、
/// 同じ物を受ける）。
pub fn is_path(path: &str) -> bool {
    path.len() <= MAX_PATH
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// 行の窓を訊く行き先（`from` 行目から、[`WINDOW`] 行）。
pub fn lines_path(archive: &str, path: &str, from: u64) -> Option<String> {
    (is_id(archive) && is_path(path)).then(|| {
        format!(
            "/wacz/{archive}/lines?path={}&from={from}&count={WINDOW}",
            form_encode(path)
        )
    })
}

/// 1 行を、丸ごと訊く行き先（`n` は、0 から）。
pub fn line_path(archive: &str, path: &str, n: u64) -> Option<String> {
    (is_id(archive) && is_path(path))
        .then(|| format!("/wacz/{archive}/line?path={}&n={n}", form_encode(path)))
}

/// レコードの窓を訊く行き先。
pub fn records_path(archive: &str, path: &str, from: u64) -> Option<String> {
    (is_id(archive) && is_path(path)).then(|| {
        format!(
            "/wacz/{archive}/records?path={}&from={from}&count={WINDOW}",
            form_encode(path)
        )
    })
}

/// レコード 1 本を訊く行き先（`offset` と `length` は、索引の言う範囲のまま。圧縮した 1 かたまりなので、短く切ると、
/// 読めない）。`body` が真なら、本文（絵）の byte の道。
pub fn record_path(archive: &str, path: &str, at: (u64, u64), body: bool) -> Option<String> {
    let (offset, length) = at;
    (is_id(archive) && is_path(path) && length > 0).then(|| {
        format!(
            "/wacz/{archive}/record{}?path={}&offset={offset}&length={length}",
            if body { "/body" } else { "" },
            form_encode(path)
        )
    })
}

/// WARC の本か（レコードの一覧で開く）。
pub fn is_warc(path: &str) -> bool {
    path.ends_with(".warc.gz") || path.ends_with(".warc")
}

/// 木の行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeRow {
    /// 罫線（`├── `・`│   └── ` など）。
    pub connector: String,
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    /// ファイルなら、報告の `entries` の中の位置。
    pub entry: Option<usize>,
}

/// 木の節（組み立ての間だけ使う）。
struct Node {
    name: String,
    path: String,
    entry: Option<usize>,
    children: Vec<Node>,
}

/// 中のファイルの並びを、`/` で分けて木にし、描く順（深さ優先）の行にする。並びは、path の字の順。
pub fn tree(entries: &[Entry]) -> Vec<TreeRow> {
    let mut order: Vec<usize> = (0..entries.len()).collect();
    order.sort_by(|a, b| entries[*a].path.cmp(&entries[*b].path));
    let mut root = Node {
        name: String::new(),
        path: String::new(),
        entry: None,
        children: Vec::new(),
    };
    for at in order {
        let parts: Vec<&str> = entries[at]
            .path
            .split('/')
            .filter(|part| !part.is_empty())
            .collect();
        let mut node = &mut root;
        for (depth, part) in parts.iter().enumerate() {
            let last = depth + 1 == parts.len();
            let found = node.children.iter().position(|child| child.name == *part);
            let child = match found {
                Some(child) => child,
                None => {
                    node.children.push(Node {
                        name: (*part).to_owned(),
                        path: parts[..=depth].join("/"),
                        entry: last.then_some(at),
                        children: Vec::new(),
                    });
                    node.children.len() - 1
                }
            };
            node = &mut node.children[child];
        }
    }
    let mut rows = Vec::new();
    // 深さ優先。積む物は、節と、その罫線の頭。後に出す子から積む。
    let mut stack: Vec<(&Node, String, bool)> = root
        .children
        .iter()
        .enumerate()
        .rev()
        .map(|(at, child)| (child, String::new(), at + 1 == root.children.len()))
        .collect();
    while let Some((node, prefix, last)) = stack.pop() {
        let is_dir = node.entry.is_none();
        rows.push(TreeRow {
            connector: format!("{prefix}{}", if last { "└── " } else { "├── " }),
            name: node.name.clone(),
            path: node.path.clone(),
            is_dir,
            entry: node.entry,
        });
        if is_dir {
            let below = format!("{prefix}{}", if last { "    " } else { "│   " });
            let count = node.children.len();
            stack.extend(
                node.children
                    .iter()
                    .enumerate()
                    .rev()
                    .map(|(at, child)| (child, below.clone(), at + 1 == count)),
            );
        }
    }
    rows
}

/// ファイルの印。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marker {
    /// 印なし。
    None,
    /// 在るはずなのに、無い（仕様が求める）。
    MissingSpec,
    /// 在るはずなのに、無い（datapackage が挙げている）。
    MissingDatapackage,
    /// 在るはずなのに、無い（訳は、分からない）。
    Missing,
    /// 誤りの指摘が在る。
    Error,
    /// 警告の指摘が在る。
    Warning,
}

impl Marker {
    /// 重さ（capture-workbench の `tone`）。
    pub fn tone(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Warning => "warning",
            _ => "error",
        }
    }
}

/// ファイルの、いちばん重い指摘（と、在るか）から、印を決める。仕様が求める物を、datapackage より先に言う。
pub fn marker(entry: &Entry) -> Marker {
    let by = |name: &str| entry.expected_by.iter().any(|each| each == name);
    if !entry.present {
        return if by("wacz-spec") {
            Marker::MissingSpec
        } else if by("datapackage") {
            Marker::MissingDatapackage
        } else {
            Marker::Missing
        };
    }
    match entry.worst {
        Some(Severity::Error) => Marker::Error,
        Some(Severity::Warning) => Marker::Warning,
        _ => Marker::None,
    }
}

/// 大きさの字（`812 B`・`1.5 KiB`・`2.0 MiB`・`1.2 GiB`）。
pub fn format_bytes(n: u64) -> String {
    const KIB: f64 = 1024.0;
    let size = n as f64;
    if n < 1024 {
        format!("{n} B")
    } else if size < KIB * KIB {
        format!("{} KiB", to_fixed(size / KIB, 1))
    } else if size < KIB * KIB * KIB {
        format!("{} MiB", to_fixed(size / KIB / KIB, 1))
    } else {
        format!("{} GiB", to_fixed(size / KIB / KIB / KIB, 1))
    }
}

/// ZIP の圧縮の方式の名（0 = STORE・8 = DEFLATE・ほか = ?）。
pub fn codec_name(method: Option<u64>) -> &'static str {
    match method {
        Some(0) => "STORE",
        Some(8) => "DEFLATE",
        _ => "?",
    }
}

/// 行の窓の 1 行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// 行の番号（0 から）。
    pub n: u64,
    pub text: String,
    /// 字でない中身。
    pub binary: bool,
    pub bytes: u64,
    /// 長いので、途中で切った。
    pub cut: bool,
}

/// 行の窓。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lines {
    pub lines: Vec<Line>,
    /// 続きを訊く時の、頭の行（続きが無ければ、無い）。
    pub next: Option<u64>,
    /// gzip を伸ばして読んだ。
    pub gunzipped: bool,
}

fn whole(value: Option<&Value>) -> Option<u64> {
    value.and_then(Value::as_u64)
}

fn text(value: &Value, name: &str) -> Option<String> {
    value.get(name).and_then(Value::as_str).map(str::to_owned)
}

fn flag(value: &Value, name: &str) -> bool {
    value.get(name).and_then(Value::as_bool) == Some(true)
}

fn items<'a>(body: &'a Value, name: &str, at: &str) -> Result<&'a [Value], Unreadable> {
    body.get(name)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| Unreadable(format!("{at}.{name}")))
}

/// `GET /wacz/<id>/lines` の答えを読む。
pub fn lines(json: &str) -> Result<Lines, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("lines".to_owned()))?;
    let lines = items(&body, "lines", "lines")?
        .iter()
        .enumerate()
        .map(|(at, line)| {
            Ok(Line {
                n: whole(line.get("n"))
                    .ok_or_else(|| Unreadable(format!("lines.lines[{at}].n")))?,
                text: text(line, "text").unwrap_or_default(),
                binary: flag(line, "binary"),
                bytes: whole(line.get("bytes")).unwrap_or(0),
                cut: flag(line, "cut"),
            })
        })
        .collect::<Result<Vec<_>, Unreadable>>()?;
    Ok(Lines {
        lines,
        next: whole(body.get("next")),
        gunzipped: flag(&body, "gunzipped"),
    })
}

/// 1 行の欄（検証の daemon が、行を割った物）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub label: String,
    pub value: String,
    /// データが名乗った名前か（偽なら、daemon が付けた名前）。
    pub from_json: bool,
}

/// 1 行の、丸ごと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineDetail {
    pub bytes: u64,
    pub cut: bool,
    pub binary: bool,
    pub text: String,
    pub fields: Vec<Field>,
}

/// `GET /wacz/<id>/line` の答えを読む。
pub fn line(json: &str) -> Result<LineDetail, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("line".to_owned()))?;
    if !body.is_object() {
        return Err(Unreadable("line".to_owned()));
    }
    let fields = body
        .get("fields")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter_map(|field| {
            Some(Field {
                label: text(field, "label")?,
                value: match field.get("value")? {
                    Value::String(value) => value.clone(),
                    other => other.to_string(),
                },
                from_json: flag(field, "fromJson"),
            })
        })
        .collect();
    Ok(LineDetail {
        bytes: whole(body.get("bytes")).unwrap_or(0),
        cut: flag(&body, "cut"),
        binary: flag(&body, "binary"),
        text: text(&body, "text").unwrap_or_default(),
        fields,
    })
}

/// 索引（CDXJ）の 1 行の欄から、開くレコードの位置（中の path・offset・length）を取る。`filename` は、`archive/`
/// からの相対（WACZ の慣習）。揃っていなければ、`None`。
pub fn record_opener(fields: &[Field]) -> Option<(String, u64, u64)> {
    let value = |label: &str| {
        fields
            .iter()
            .find(|field| field.label == label)
            .map(|field| field.value.as_str())
    };
    let number = |label: &str| {
        let text = value(label)?;
        (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| text.parse::<u64>().ok())
            .flatten()
    };
    let (filename, offset, length) = (value("filename")?, number("offset")?, number("length")?);
    (length > 0).then(|| (format!("archive/{filename}"), offset, length))
}

/// レコードの一覧の 1 行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// WARC-Type。
    pub kind: String,
    pub uri: Option<String>,
    pub status: Option<u64>,
    pub mime: Option<String>,
    pub content_type: Option<String>,
    /// 索引（CDXJ）が、このレコードを指しているか。
    pub indexed: bool,
    pub offset: u64,
    pub length: u64,
}

impl Record {
    /// 種別。WARC-Type のまま。ただし `resource` は、`WARC-Target-URI` の頭で分ける（BrowserHive の WARC の、DOM の
    /// 写し・枠の写し・節目のスクリーンショット）。頭が、どれでもない resource は、`resource` のまま。
    pub fn class(&self) -> String {
        if self.kind != "resource" {
            return self.kind.clone();
        }
        let uri = self.uri.as_deref().unwrap_or("");
        for (head, class) in [
            ("urn:browserhive:snapshot:", "resource:snapshot"),
            ("urn:browserhive:frame-snapshot:", "resource:frame-snapshot"),
            ("urn:browserhive:screenshot:", "resource:screenshot"),
        ] {
            if uri.starts_with(head) {
                return class.to_owned();
            }
        }
        "resource".to_owned()
    }

    /// 表の、型の欄の字（`mime`。無ければ、`Content-Type`）。
    pub fn mime_text(&self) -> &str {
        self.mime
            .as_deref()
            .or(self.content_type.as_deref())
            .unwrap_or("")
    }
}

/// レコードの窓。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Records {
    pub records: Vec<Record>,
    pub next: Option<u64>,
    /// 本の、レコードの数（分かれば）。
    pub total: Option<u64>,
}

/// `GET /wacz/<id>/records` の答えを読む。
pub fn records(json: &str) -> Result<Records, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("records".to_owned()))?;
    let records = items(&body, "records", "records")?
        .iter()
        .enumerate()
        .map(|(at, record)| {
            let missing = |name: &str| Unreadable(format!("records.records[{at}].{name}"));
            Ok(Record {
                kind: text(record, "type").ok_or_else(|| missing("type"))?,
                uri: text(record, "uri"),
                status: whole(record.get("status")),
                mime: text(record, "mime"),
                content_type: text(record, "contentType"),
                indexed: flag(record, "indexed"),
                offset: whole(record.get("offset")).ok_or_else(|| missing("offset"))?,
                length: whole(record.get("length")).ok_or_else(|| missing("length"))?,
            })
        })
        .collect::<Result<Vec<_>, Unreadable>>()?;
    Ok(Records {
        records,
        next: whole(body.get("next")),
        total: whole(body.get("total")),
    })
}

/// 読んだ窓の行を、種別（[`Record::class`]）ごとに数える。並びは、窓に、初めて出た順。数は、読んだ窓の中の数で、
/// WARC の全体の数ではない。
pub fn class_counts(rows: &[Record]) -> Vec<(String, usize)> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for row in rows {
        let class = row.class();
        match counts.iter_mut().find(|(known, _)| *known == class) {
            Some((_, count)) => *count += 1,
            None => counts.push((class, 1)),
        }
    }
    counts
}

/// レコード 1 本の本文。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    /// 字（途中で切ったか）。
    Text { content: String, truncated: bool },
    /// 絵（型と、大きさ）。
    Image { mime: String, bytes: u64 },
    /// 字でも絵でもない中身。
    Binary { mime: Option<String>, bytes: u64 },
    /// 知らない種類（daemon の語のまま）。
    Other(String),
}

/// レコード 1 本。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordDetail {
    /// WARC の見出し（名前と値）。
    pub warc: Vec<(String, String)>,
    /// HTTP の状態と、見出し（HTTP の応答・要求を持つレコードだけ）。
    pub http_status: Option<String>,
    pub http: Vec<(String, String)>,
    pub body: Option<Body>,
}

/// 見出しの並び（`[{name, value}]`）を読む。
fn headers(value: Option<&Value>) -> Vec<(String, String)> {
    value
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter_map(|header| Some((text(header, "name")?, text(header, "value")?)))
        .collect()
}

/// `GET /wacz/<id>/record` の答えを読む。
pub fn record(json: &str) -> Result<RecordDetail, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("record".to_owned()))?;
    if body.get("warc").and_then(Value::as_array).is_none() {
        return Err(Unreadable("record.warc".to_owned()));
    }
    let http = body.get("http").filter(|http| http.is_object());
    let content = body
        .get("body")
        .filter(|content| content.is_object())
        .map(|content| {
            let bytes = whole(content.get("byteLength")).unwrap_or(0);
            match content.get("kind").and_then(Value::as_str) {
                Some("text") => Body::Text {
                    content: text(content, "content").unwrap_or_default(),
                    truncated: flag(content, "truncated"),
                },
                Some("image") => Body::Image {
                    mime: text(content, "mime").unwrap_or_default(),
                    bytes,
                },
                Some("binary") => Body::Binary {
                    mime: text(content, "mime"),
                    bytes,
                },
                other => Body::Other(other.unwrap_or("?").to_owned()),
            }
        });
    Ok(RecordDetail {
        warc: headers(body.get("warc")),
        http_status: http.and_then(|http| match http.get("status") {
            Some(Value::String(status)) => Some(status.clone()),
            Some(Value::Number(status)) => Some(status.to_string()),
            _ => None,
        }),
        http: headers(http.and_then(|http| http.get("headers"))),
        body: content,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn entries(paths: &[&str]) -> Vec<Entry> {
        let list: Vec<Value> = paths
            .iter()
            .map(|path| json!({ "path": path, "present": true, "expectedBy": [], "issues": [] }))
            .collect();
        crate::check::report(
            &json!({ "validatorVersion": "0", "entries": list, "issues": [] }).to_string(),
        )
        .expect("報告を読める")
        .entries
    }

    #[test]
    fn 中のファイルを_木の行にする() {
        let entries = entries(&[
            "pages/pages.jsonl",
            "datapackage.json",
            "archive/data.warc.gz",
            "indexes/index.cdx.gz",
            "archive/extra/more.warc",
            "datapackage-digest.json",
        ]);
        let rows = tree(&entries);
        let shape: Vec<String> = rows
            .iter()
            .map(|row| format!("{}{}", row.connector, row.name))
            .collect();
        assert_eq!(
            shape,
            [
                "├── archive",
                "│   ├── data.warc.gz",
                "│   └── extra",
                "│       └── more.warc",
                "├── datapackage-digest.json",
                "├── datapackage.json",
                "├── indexes",
                "│   └── index.cdx.gz",
                "└── pages",
                "    └── pages.jsonl",
            ]
        );
        // 行は、path と、報告の中の位置を持つ。
        assert_eq!(rows[1].path, "archive/data.warc.gz");
        assert_eq!(rows[1].entry, Some(2));
        assert!(rows[0].is_dir && rows[0].entry.is_none());
        assert_eq!(rows[3].path, "archive/extra/more.warc");
        assert!(tree(&[]).is_empty());
    }

    #[test]
    fn 印は_在るはずの訳と_いちばん重い指摘で決まる() {
        let read = |entry: Value| {
            crate::check::report(
                &json!({ "validatorVersion": "0", "entries": [entry], "issues": [] }).to_string(),
            )
            .expect("報告を読める")
            .entries
            .remove(0)
        };
        let missing = |by: Value| {
            read(json!({ "path": "a", "present": false, "expectedBy": by, "issues": [] }))
        };
        assert_eq!(
            marker(&missing(json!(["datapackage", "wacz-spec"]))),
            Marker::MissingSpec
        );
        assert_eq!(
            marker(&missing(json!(["datapackage"]))),
            Marker::MissingDatapackage
        );
        assert_eq!(marker(&missing(json!([]))), Marker::Missing);
        let with = |issues: Value| {
            read(json!({ "path": "a", "present": true, "expectedBy": [], "issues": issues }))
        };
        assert_eq!(
            marker(&with(
                json!([{ "severity": "warning" }, { "severity": "error" }])
            )),
            Marker::Error
        );
        assert_eq!(
            marker(&with(json!([{ "severity": "warning" }]))),
            Marker::Warning
        );
        assert_eq!(marker(&with(json!([{ "severity": "info" }]))), Marker::None);
        assert_eq!(marker(&with(json!([]))), Marker::None);
        assert_eq!(
            (
                Marker::Missing.tone(),
                Marker::Warning.tone(),
                Marker::None.tone()
            ),
            ("error", "warning", "none")
        );
    }

    #[test]
    fn 大きさ_圧縮の名_本の見分け() {
        for (n, want) in [
            (0, "0 B"),
            (1023, "1023 B"),
            (1024, "1.0 KiB"),
            // ちょうど半分（1.25）は、大きい方へ（capture-workbench の `toFixed` と同じ）。
            (1280, "1.3 KiB"),
            (1536, "1.5 KiB"),
            (1_048_576, "1.0 MiB"),
            (5_000_000, "4.8 MiB"),
            (1_073_741_824, "1.0 GiB"),
        ] {
            assert_eq!(format_bytes(n), want);
        }
        assert_eq!(
            (
                codec_name(Some(0)),
                codec_name(Some(8)),
                codec_name(Some(9)),
                codec_name(None)
            ),
            ("STORE", "DEFLATE", "?", "?")
        );
        assert!(is_warc("archive/data.warc.gz") && is_warc("a.warc"));
        assert!(!is_warc("indexes/index.cdx.gz") && !is_warc("warc.txt"));
    }

    #[test]
    fn 行き先は_id_と_path_の形の時だけ組む() {
        assert_eq!(
            lines_path("a-1", "pages/pages.jsonl", 200).as_deref(),
            Some("/wacz/a-1/lines?path=pages%2Fpages.jsonl&from=200&count=200")
        );
        assert_eq!(
            line_path("a-1", "indexes/index.cdx", 7).as_deref(),
            Some("/wacz/a-1/line?path=indexes%2Findex.cdx&n=7")
        );
        assert_eq!(
            records_path("a-1", "archive/data.warc.gz", 0).as_deref(),
            Some("/wacz/a-1/records?path=archive%2Fdata.warc.gz&from=0&count=200")
        );
        assert_eq!(
            record_path("a-1", "archive/data.warc.gz", (120, 456), false).as_deref(),
            Some("/wacz/a-1/record?path=archive%2Fdata.warc.gz&offset=120&length=456")
        );
        assert_eq!(
            record_path("a-1", "archive/a b.warc", (0, 1), true).as_deref(),
            Some("/wacz/a-1/record/body?path=archive%2Fa+b.warc&offset=0&length=1")
        );
        assert_eq!(record_path("a-1", "a.warc", (0, 0), false), None);
        assert_eq!(lines_path("a/1", "x", 0), None);
        assert_eq!(lines_path("a-1", "", 0), None);
        assert_eq!(line_path("a-1", "..", 0), None);
        // 空・`.`・`..` の区切りを持つ path は、書けない。
        for path in ["a//b", "x/../y", "a/", "/a", "a/./b", ".", "a/.."] {
            assert!(!is_path(path), "{path}");
        }
        for path in [
            "a",
            "a/b",
            "a.b/..c",
            "archive/data 1.warc.gz",
            "日本語/あ.txt",
        ] {
            assert!(is_path(path), "{path}");
        }
        assert_eq!(records_path("a-1", &"x".repeat(MAX_PATH + 1), 0), None);
    }

    #[test]
    fn 行の窓と_1_行を読み_索引の行から_レコードの位置を取る() {
        let window = lines(
            &json!({ "lines": [
                { "n": 0, "text": "{\"format\":\"json-pages-1.0\"}", "binary": false, "bytes": 30, "cut": false },
                { "n": 1, "text": "長い行の頭", "binary": false, "bytes": 90000, "cut": true },
                { "n": 2, "text": "", "binary": true, "bytes": 12, "cut": false },
            ], "next": 200, "gunzipped": true })
            .to_string(),
        )
        .expect("読める");
        assert_eq!(
            (window.lines.len(), window.next, window.gunzipped),
            (3, Some(200), true)
        );
        assert!(window.lines[1].cut && window.lines[2].binary);
        assert_eq!(
            lines(r#"{"lines":[],"next":null}"#).expect("読める").next,
            None
        );
        assert_eq!(lines("{}"), Err(Unreadable("lines.lines".to_owned())));
        let detail = line(
            &json!({ "bytes": 120, "cut": false, "binary": false, "text": "com,example)/ 2026 {…}", "fields": [
                { "label": "urlkey", "value": "com,example)/", "fromJson": false },
                { "label": "filename", "value": "data.warc.gz", "fromJson": true },
                { "label": "offset", "value": "120", "fromJson": true },
                { "label": "length", "value": 456, "fromJson": true },
            ] })
            .to_string(),
        )
        .expect("読める");
        assert_eq!(detail.fields.len(), 4);
        assert!(!detail.fields[0].from_json && detail.fields[1].from_json);
        assert_eq!(
            record_opener(&detail.fields),
            Some(("archive/data.warc.gz".to_owned(), 120, 456))
        );
        // 揃っていない・長さが 0・数でない字は、開けない。
        assert_eq!(record_opener(&detail.fields[..3]), None);
        let bad = |length: &str| {
            let mut fields = detail.fields.clone();
            fields[3].value = length.to_owned();
            record_opener(&fields)
        };
        assert_eq!(
            (bad("0"), bad("-1"), bad("1.5"), bad("")),
            (None, None, None, None)
        );
        assert_eq!(line("[]"), Err(Unreadable("line".to_owned())));
    }

    #[test]
    fn レコードの一覧を読み_種別で数える() {
        let window = records(
            &json!({ "records": [
                { "type": "warcinfo", "indexed": false, "offset": 0, "length": 300 },
                { "type": "response", "uri": "https://example.com/", "status": 200, "mime": "text/html", "indexed": true, "offset": 300, "length": 900 },
                { "type": "request", "uri": "https://example.com/", "indexed": false, "offset": 1200, "length": 200 },
                { "type": "resource", "uri": "urn:browserhive:snapshot:after-load:https://example.com/", "contentType": "text/html", "indexed": true, "offset": 1400, "length": 500 },
                { "type": "resource", "uri": "urn:browserhive:frame-snapshot:after-load:1:https://example.com/f", "indexed": true, "offset": 1900, "length": 100 },
                { "type": "resource", "uri": "urn:browserhive:screenshot:after-load:https://example.com/", "mime": "image/webp", "indexed": true, "offset": 2000, "length": 4000 },
                { "type": "resource", "uri": "urn:other:thing", "indexed": true, "offset": 6000, "length": 10 },
                { "type": "response", "uri": "https://example.com/a.css", "status": 404, "indexed": true, "offset": 6010, "length": 90 },
            ], "next": null, "total": 8 })
            .to_string(),
        )
        .expect("読める");
        assert_eq!(
            (window.records.len(), window.next, window.total),
            (8, None, Some(8))
        );
        let classes: Vec<String> = window.records.iter().map(Record::class).collect();
        assert_eq!(
            classes,
            [
                "warcinfo",
                "response",
                "request",
                "resource:snapshot",
                "resource:frame-snapshot",
                "resource:screenshot",
                "resource",
                "response",
            ]
        );
        // 数は、窓に初めて出た順。
        let counts = class_counts(&window.records);
        assert_eq!(counts[1], ("response".to_owned(), 2));
        assert_eq!(counts.len(), 7);
        assert_eq!(window.records[3].mime_text(), "text/html");
        assert_eq!(window.records[0].mime_text(), "");
        assert_eq!(
            records(r#"{"records":[{"type":"response","offset":1}]}"#),
            Err(Unreadable("records.records[0].length".to_owned()))
        );
    }

    #[test]
    fn レコード_1_本を読む() {
        let read = |body: Value| {
            record(
                &json!({
                    "warc": [{ "name": "WARC-Type", "value": "response" }, { "name": "WARC-Target-URI", "value": "https://example.com/" }],
                    "http": { "status": 200, "headers": [{ "name": "content-type", "value": "text/html" }] },
                    "body": body,
                })
                .to_string(),
            )
            .expect("読める")
        };
        let text = read(
            json!({ "kind": "text", "content": "<html>…", "truncated": true, "mime": "text/html", "byteLength": 90000 }),
        );
        assert_eq!(text.warc.len(), 2);
        assert_eq!(text.http_status.as_deref(), Some("200"));
        assert_eq!(
            text.http,
            [("content-type".to_owned(), "text/html".to_owned())]
        );
        assert_eq!(
            text.body,
            Some(Body::Text {
                content: "<html>…".to_owned(),
                truncated: true
            })
        );
        assert_eq!(
            read(json!({ "kind": "image", "mime": "image/webp", "byteLength": 4000 })).body,
            Some(Body::Image {
                mime: "image/webp".to_owned(),
                bytes: 4000
            })
        );
        assert_eq!(
            read(json!({ "kind": "binary", "byteLength": 12 })).body,
            Some(Body::Binary {
                mime: None,
                bytes: 12
            })
        );
        assert_eq!(
            read(json!({ "kind": "video" })).body,
            Some(Body::Other("video".to_owned()))
        );
        // HTTP を持たないレコード（warcinfo・metadata など）。
        let plain =
            record(r#"{"warc":[{"name":"WARC-Type","value":"warcinfo"}]}"#).expect("読める");
        assert_eq!(
            (plain.http_status, plain.http.len(), plain.body),
            (None, 0, None)
        );
        assert_eq!(record("{}"), Err(Unreadable("record.warc".to_owned())));
    }
}
