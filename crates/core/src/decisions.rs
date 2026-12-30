//! クロール 1 本の「規則が何を決めたか」と、robots.txt の判断（クロールの詳細の中）。
//!
//! capture-ledger の `GET /api/crawls/<id>/decisions` の答えを、数え直すだけで、判断は持たない（決めたのも、残したのも、
//! capture-ledger。robots.txt を読んだのは、capture-scheduler）。決めは、capture-workbench の `public/decisions.js` と
//! `public/robots.js` と同じ。robots.txt の字（行・組）は、相手の site の物なので、訳さず、そのまま出す。
use serde_json::Value;

use crate::ledger::Unreadable;
use crate::screen::is_id;

/// 規則の判断を訊く行き先。id の形でなければ、`None`。
pub fn decisions_path(crawl: &str) -> Option<String> {
    is_id(crawl).then(|| format!("/api/crawls/{crawl}/decisions"))
}

/// 本文の sha256 の形か（小文字の 16 進 64 字）。
pub fn is_sha256(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// 撮った時の robots.txt の本文を訊く行き先（`text/plain` で返る）。id と sha256 の形でなければ、`None`。
pub fn robots_txt_path(crawl: &str, sha256: &str) -> Option<String> {
    (is_id(crawl) && is_sha256(sha256)).then(|| format!("/api/crawls/{crawl}/robots-txt/{sha256}"))
}

/// 規則 1 行が決めた束（段 × 規則 × ホスト名）。
#[derive(Clone, Debug, PartialEq)]
pub struct Decision {
    /// 規則の番号（1 から）。0 は、どれにも当たらずに落とした物。
    pub rule: f64,
    pub action: String,
    pub hostname: String,
    pub links: f64,
    pub samples: Vec<String>,
}

/// robots.txt の、当たった行ごとの数。
#[derive(Clone, Debug, PartialEq)]
pub struct RobotsLine {
    /// 行の番号（無いのは、この版より前の記録。-1 は、当たった行が無い）。
    pub line: Option<f64>,
    /// その行の字。
    pub rule: Option<String>,
    /// 組の頭の `User-agent` の行の番号と、その行の字（2 行以上なら、改行で継いだ物）と、照らした名。
    pub group_line: Option<f64>,
    pub agents: Option<String>,
    pub token: Option<String>,
    /// その行を読んだ本文の sha256（全文を開くのに使う）。
    pub body_sha256: Option<String>,
    pub pages: f64,
    /// 例（最初の 1 本）。
    pub sample: String,
}

/// robots.txt で取らなかったページの束（ホスト名ごと）。
#[derive(Clone, Debug, PartialEq)]
pub struct RobotsRow {
    pub hostname: String,
    pub pages: f64,
    /// そのうち、例外の行の上限で止まった数。
    pub limited: f64,
    pub samples: Vec<String>,
    pub lines: Vec<RobotsLine>,
}

/// robots.txt が断ったが、例外の行で外して撮ったページの束（例外・ホスト名ごと）。
#[derive(Clone, Debug, PartialEq)]
pub struct Overridden {
    pub exemption_id: String,
    pub hostname: String,
    /// 撮れたページの数と、外して撮りに行ったが、撮れなかったページの数（`pages` には、入らない）。
    pub pages: f64,
    pub failed: f64,
    pub sample: String,
    pub lines: Vec<RobotsLine>,
}

/// 段とホストごとに、robots.txt を読んだ結果。
#[derive(Clone, Debug, PartialEq)]
pub struct Fetch {
    pub depth: f64,
    pub hostname: String,
    pub origin: String,
    /// `fetched`・`missing`・`server-error`・`unreachable`・`not-read`（知らない結果は、届いた字のまま）。
    pub outcome: String,
    pub http_status: Option<f64>,
    pub fetched_at: Option<String>,
    pub token: Option<String>,
    /// 撮った時の本文の sha256・大きさ・切ったか（本文を残せなかった読みと、古い capture-ledger では、無い）。
    pub body_sha256: Option<String>,
    pub body_bytes: Option<f64>,
    pub truncated: Option<bool>,
}

/// 規則の判断の答え。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Decided {
    /// 規則（動きと、当てる物。書いた順）。
    pub rules: Vec<(String, String)>,
    pub decisions: Vec<Decision>,
    pub robots: Vec<RobotsRow>,
    pub overridden: Vec<Overridden>,
    pub fetches: Vec<Fetch>,
}

fn text(value: &Value, name: &str) -> Option<String> {
    value.get(name).and_then(Value::as_str).map(str::to_owned)
}

fn number(value: &Value, name: &str) -> Option<f64> {
    value.get(name).and_then(Value::as_f64)
}

fn list<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    value
        .get(name)
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
}

fn strings(value: &Value, name: &str) -> Vec<String> {
    list(value, name)
        .iter()
        .filter_map(|item| item.as_str().map(str::to_owned))
        .collect()
}

/// 当たった行ごとの数（並びは、capture-ledger のまま。欄の無い答えは、空）。
fn robots_lines(row: &Value) -> Vec<RobotsLine> {
    list(row, "lines")
        .iter()
        .map(|at| RobotsLine {
            line: number(at, "line"),
            rule: text(at, "rule"),
            group_line: number(at, "groupLine"),
            agents: text(at, "agents"),
            token: text(at, "token"),
            body_sha256: text(at, "bodySha256"),
            pages: number(at, "pages").unwrap_or(0.0),
            sample: strings(at, "samples")
                .into_iter()
                .next()
                .unwrap_or_default(),
        })
        .collect()
}

/// `GET /api/crawls/<id>/decisions` の答えを読む。
pub fn decided(json: &str) -> Result<Decided, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("decisions".to_owned()))?;
    if body.get("decisions").and_then(Value::as_array).is_none() {
        return Err(Unreadable("decisions.decisions".to_owned()));
    }
    Ok(Decided {
        // 規則は、`{"follow": "…"}`・`{"capture": "…"}`・`{"skip": "…"}` のどれか 1 つを持つ物の並び。
        rules: list(&body, "rules")
            .iter()
            .map(|rule| {
                rule.as_object()
                    .and_then(|rule| rule.iter().next())
                    .map(|(action, pattern)| {
                        let pattern = pattern
                            .as_str()
                            .map_or_else(|| pattern.to_string(), str::to_owned);
                        (action.clone(), pattern)
                    })
                    .unwrap_or_default()
            })
            .collect(),
        decisions: list(&body, "decisions")
            .iter()
            .map(|row| Decision {
                rule: number(row, "rule").unwrap_or(-1.0),
                action: text(row, "action").unwrap_or_default(),
                hostname: text(row, "hostname").unwrap_or_default(),
                links: number(row, "links").unwrap_or(0.0),
                samples: strings(row, "samples"),
            })
            .collect(),
        robots: list(&body, "robots")
            .iter()
            .map(|row| RobotsRow {
                hostname: text(row, "hostname").unwrap_or_default(),
                pages: number(row, "pages").unwrap_or(0.0),
                limited: number(row, "limited").unwrap_or(0.0),
                samples: strings(row, "samples"),
                lines: robots_lines(row),
            })
            .collect(),
        overridden: list(&body, "robotsOverridden")
            .iter()
            .map(|row| Overridden {
                exemption_id: match row.get("exemptionId") {
                    Some(Value::String(id)) => id.clone(),
                    Some(other) => other.to_string(),
                    None => String::new(),
                },
                hostname: text(row, "hostname").unwrap_or_default(),
                pages: number(row, "pages").unwrap_or(0.0),
                failed: number(row, "failed").unwrap_or(0.0),
                sample: strings(row, "samples")
                    .into_iter()
                    .next()
                    .unwrap_or_default(),
                lines: robots_lines(row),
            })
            .collect(),
        fetches: list(&body, "robotsFetches")
            .iter()
            .map(|read| Fetch {
                depth: number(read, "depth").unwrap_or(0.0),
                hostname: text(read, "hostname").unwrap_or_default(),
                origin: text(read, "origin").unwrap_or_default(),
                outcome: text(read, "outcome").unwrap_or_default(),
                http_status: number(read, "httpStatus"),
                fetched_at: text(read, "fetchedAt"),
                token: text(read, "token"),
                body_sha256: text(read, "bodySha256"),
                body_bytes: number(read, "bodyBytes"),
                truncated: read.get("truncated").and_then(Value::as_bool),
            })
            .collect(),
    })
}

/// 規則ごとの数。
#[derive(Clone, Debug, PartialEq)]
pub struct Tally {
    /// 規則の番号（1 から）。0 は、どれにも当たらずに落とした物。
    pub rule: usize,
    pub action: String,
    pub pattern: String,
    pub links: f64,
}

/// 規則ごとの数。**段を跨いで足す**（capture-ledger の行は、段 × 規則 × ホスト名で、数は、その段の、別々の URL）。
/// 0 回の規則も、行にする（当たらない規則は、書いた人の意図と違う事を言っている合図）。どれにも当たらずに落とした物
/// （規則 0）が在れば、最後の行に。
pub fn rule_tallies(decided: &Decided) -> Vec<Tally> {
    let sum = |rule: usize| -> f64 {
        decided
            .decisions
            .iter()
            .filter(|row| row.rule == rule as f64)
            .map(|row| row.links)
            .sum()
    };
    let mut tallies: Vec<Tally> = decided
        .rules
        .iter()
        .enumerate()
        .map(|(at, (action, pattern))| Tally {
            rule: at + 1,
            action: action.clone(),
            pattern: pattern.clone(),
            links: sum(at + 1),
        })
        .collect();
    let unmatched = sum(0);
    if unmatched != 0.0 {
        tallies.push(Tally {
            rule: 0,
            action: "skip".to_owned(),
            pattern: String::new(),
            links: unmatched,
        });
    }
    tallies
}

/// 落とした訳。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    /// 規則の番号（0 は、どれにも当たらなかった）。
    Rule(f64),
    /// robots.txt。
    Robots,
}

/// 落とした物の 1 行（ホスト名ごと）。
#[derive(Clone, Debug, PartialEq)]
pub struct Dropped {
    pub why: Why,
    pub hostname: String,
    pub links: f64,
    /// 例（最初の 1 本）。
    pub sample: String,
    /// robots.txt の行のうち、例外の行の上限で止まった数（1 以上の時だけ）。
    pub limited: Option<f64>,
    /// robots.txt の、当たった行。
    pub lines: Vec<RobotsLine>,
}

/// 落とした物。規則で落とした物と、どれにも当たらなかった物と、robots.txt で取らなかったページを、ホスト名ごとに
/// （段を跨いで足し、例は、最初の 1 本）。辿った物と、撮るだけの物は、入れない。
pub fn drops(decided: &Decided) -> Vec<Dropped> {
    let mut rows: Vec<Dropped> = Vec::new();
    for row in decided.decisions.iter().filter(|row| row.action == "skip") {
        let found = rows
            .iter_mut()
            .find(|at| at.why == Why::Rule(row.rule) && at.hostname == row.hostname);
        match found {
            Some(at) => at.links += row.links,
            None => rows.push(Dropped {
                why: Why::Rule(row.rule),
                hostname: row.hostname.clone(),
                links: row.links,
                sample: row.samples.first().cloned().unwrap_or_default(),
                limited: None,
                lines: Vec::new(),
            }),
        }
    }
    rows.extend(decided.robots.iter().map(|row| Dropped {
        why: Why::Robots,
        hostname: row.hostname.clone(),
        links: row.pages,
        sample: row.samples.first().cloned().unwrap_or_default(),
        limited: (row.limited > 0.0).then_some(row.limited),
        lines: row.lines.clone(),
    }));
    rows
}

/// 当たった行 1 つの、頭の字の種類。
#[derive(Clone, Debug, PartialEq)]
pub enum LineHead {
    /// 記録なし（この版より前）。
    Unrecorded,
    /// 当たった行なし（robots.txt と、scheme の違う URL）。
    None,
    /// 行の番号と、その行の字。
    Hit { line: f64, rule: String },
}

/// 当たった行 1 つの、頭と、組の注（組の頭の行の番号・`User-agent` の行（2 行以上なら ` / ` で継ぐ）・照らした名）。
/// 番号の無い行と、当たった行が無い時は、注も無い。
pub fn line_text(line: &RobotsLine) -> (LineHead, Option<(f64, String, String)>) {
    match line.line {
        None => (LineHead::Unrecorded, None),
        Some(at) if at == -1.0 => (LineHead::None, None),
        Some(at) => (
            LineHead::Hit {
                line: at,
                rule: line.rule.clone().unwrap_or_default(),
            },
            line.group_line.map(|group| {
                let agents = line.agents.as_deref().unwrap_or("");
                (
                    group,
                    agents.split('\n').collect::<Vec<_>>().join(" / "),
                    line.token.clone().unwrap_or_default(),
                )
            }),
        ),
    }
}

/// robots.txt の本文の 1 行の印。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Plain,
    /// この行で、断られた。
    Hit,
    /// 当たった行の組の、`User-agent` の行。
    Group,
}

/// 本文を、行に分け、当たった行と、組の `User-agent` の行に、印を付ける（行の番号は、1 から）。行は、`\r\n`・`\r`・
/// `\n` で分ける（capture-ledger が持つ行の番号は、この分け方の、物理の行）。組の印は、組の頭の行から、当たった行の
/// 前までの、字が、組の `User-agent` の行のどれかと同じ行。`hit` の無い時（全文を開いた時）は、印を付けない。本文の
/// 終わりの改行の後の、空の行は、出さない。
pub fn robots_txt_lines<'a>(
    text: &'a str,
    hit: Option<&RobotsLine>,
) -> Vec<(usize, &'a str, Mark)> {
    let mut lines: Vec<&str> = Vec::new();
    let mut rest = text;
    loop {
        match rest.find(['\r', '\n']) {
            Some(at) => {
                lines.push(&rest[..at]);
                let crlf = rest[at..].starts_with("\r\n");
                rest = &rest[at + if crlf { 2 } else { 1 }..];
            }
            None => {
                lines.push(rest);
                break;
            }
        }
    }
    if lines.len() > 1 && lines.last() == Some(&"") {
        lines.pop();
    }
    let hit_line = hit.and_then(|hit| hit.line).filter(|line| *line > 0.0);
    let agents: Vec<&str> = hit
        .and_then(|hit| hit.agents.as_deref())
        .unwrap_or("")
        .split('\n')
        .filter(|agent| !agent.is_empty())
        .collect();
    let from = hit.and_then(|hit| hit.group_line);
    lines
        .into_iter()
        .enumerate()
        .map(|(at, line)| {
            let n = (at + 1) as f64;
            let mark = match (hit_line, from) {
                (Some(hit), _) if n == hit => Mark::Hit,
                (Some(hit), Some(from))
                    if n >= from && n < hit && agents.contains(&line.trim()) =>
                {
                    Mark::Group
                }
                _ => Mark::Plain,
            };
            (at + 1, line, mark)
        })
        .collect()
}

/// robots.txt を読んだ結果の、画面の色（読めずに全部撮った時は `bad`、読まなかった時は `warn`。ほかは、無い）。
pub fn fetch_tone(outcome: &str) -> Option<&'static str> {
    match outcome {
        "server-error" | "unreachable" => Some("bad"),
        "not-read" => Some("warn"),
        _ => None,
    }
}

/// 本文の sha256 から、その本文を読んだ、最初の読み（全文の頭の 1 行に使う）。
pub fn fetch_of<'a>(decided: &'a Decided, sha256: &str) -> Option<&'a Fetch> {
    decided
        .fetches
        .iter()
        .find(|read| read.body_sha256.as_deref() == Some(sha256))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn sample() -> Decided {
        decided(
            &json!({
                "crawlId": "c",
                "rules": [{ "follow": "https://example.com/**" }, { "skip": "**/private/**" }, { "capture": "**.pdf" }],
                "decisions": [
                    { "depth": 0, "rule": 1, "action": "follow", "hostname": "example.com", "links": 5, "samples": ["https://example.com/a"] },
                    { "depth": 1, "rule": 1, "action": "follow", "hostname": "example.com", "links": 7, "samples": [] },
                    { "depth": 0, "rule": 2, "action": "skip", "hostname": "example.com", "links": 2, "samples": ["https://example.com/private/x"] },
                    { "depth": 1, "rule": 2, "action": "skip", "hostname": "example.com", "links": 3, "samples": ["https://example.com/private/y"] },
                    { "depth": 1, "rule": 0, "action": "skip", "hostname": "other.example", "links": 4, "samples": [] },
                ],
                "robots": [{
                    "hostname": "example.com", "pages": 6, "limited": 2, "samples": ["https://example.com/admin/"],
                    "lines": [
                        { "line": 4, "rule": "Disallow: /admin/", "groupLine": 2, "agents": "User-agent: *\nUser-agent: bot", "token": "*", "bodySha256": "a".repeat(64), "pages": 5, "samples": ["https://example.com/admin/1", "https://example.com/admin/2"] },
                        { "line": -1, "rule": null, "groupLine": null, "agents": null, "token": null, "bodySha256": null, "pages": 1, "samples": [] },
                        { "line": null, "pages": 0 },
                    ],
                }],
                "robotsOverridden": [{ "exemptionId": 7, "hostname": "example.com", "pages": 3, "samples": ["https://example.com/admin/ok"], "lines": [] }],
                "robotsFetches": [
                    { "depth": 0, "hostname": "example.com", "origin": "https://example.com", "outcome": "fetched", "httpStatus": 200,
                      "fetchedAt": "2026-12-01T00:00:00.000Z", "userAgent": "ua", "token": "*", "bodySha256": "a".repeat(64), "bodyBytes": 120, "truncated": false },
                    { "depth": 1, "hostname": "other.example", "origin": "https://other.example", "outcome": "server-error", "httpStatus": 503,
                      "fetchedAt": null, "userAgent": "ua", "token": "*", "bodySha256": null, "bodyBytes": null, "truncated": null },
                ],
            })
            .to_string(),
        )
        .expect("読める")
    }

    #[test]
    fn 行き先は_id_と_sha256_の形の時だけ組む() {
        assert_eq!(
            decisions_path("a-1").as_deref(),
            Some("/api/crawls/a-1/decisions")
        );
        assert_eq!(decisions_path("a.1"), None);
        let sha = "0123456789abcdef".repeat(4);
        assert_eq!(
            robots_txt_path("a-1", &sha),
            Some(format!("/api/crawls/a-1/robots-txt/{sha}"))
        );
        assert_eq!(robots_txt_path("a-1", &sha[..63]), None);
        assert_eq!(robots_txt_path("a-1", &sha.to_uppercase()), None);
        assert_eq!(robots_txt_path("a-1", &format!("{}/", &sha[..63])), None);
        assert_eq!(robots_txt_path("a/1", &sha), None);
    }

    #[test]
    fn 規則ごとの数は_段を跨いで足し_当たらない規則も行にする() {
        let read = sample();
        let tallies = rule_tallies(&read);
        assert_eq!(
            tallies
                .iter()
                .map(|tally| (
                    tally.rule,
                    tally.action.as_str(),
                    tally.pattern.as_str(),
                    tally.links
                ))
                .collect::<Vec<_>>(),
            [
                (1, "follow", "https://example.com/**", 12.0),
                (2, "skip", "**/private/**", 5.0),
                // 当たらない規則も、行にする。
                (3, "capture", "**.pdf", 0.0),
                // どれにも当たらずに落とした物は、最後。
                (0, "skip", "", 4.0),
            ]
        );
        // 当たらなかった物が無ければ、その行は、無い。
        let mut none = read.clone();
        none.decisions.retain(|row| row.rule != 0.0);
        assert_eq!(rule_tallies(&none).len(), 3);
    }

    #[test]
    fn 落とした物は_ホスト名ごとに足し_robots_の束を後ろに継ぐ() {
        let read = sample();
        let rows = drops(&read);
        assert_eq!(
            rows.iter()
                .map(|row| (
                    row.why,
                    row.hostname.as_str(),
                    row.links,
                    row.sample.as_str(),
                    row.limited
                ))
                .collect::<Vec<_>>(),
            [
                (
                    Why::Rule(2.0),
                    "example.com",
                    5.0,
                    "https://example.com/private/x",
                    None
                ),
                (Why::Rule(0.0), "other.example", 4.0, "", None),
                (
                    Why::Robots,
                    "example.com",
                    6.0,
                    "https://example.com/admin/",
                    Some(2.0)
                ),
            ]
        );
        // robots.txt の、当たった行: 例は、最初の 1 本。
        let lines = &rows[2].lines;
        assert_eq!(lines.len(), 3);
        assert_eq!(
            (lines[0].pages, lines[0].sample.as_str()),
            (5.0, "https://example.com/admin/1")
        );
        assert_eq!(
            line_text(&lines[0]),
            (
                LineHead::Hit {
                    line: 4.0,
                    rule: "Disallow: /admin/".to_owned()
                },
                Some((
                    2.0,
                    "User-agent: * / User-agent: bot".to_owned(),
                    "*".to_owned()
                ))
            )
        );
        assert_eq!(line_text(&lines[1]), (LineHead::None, None));
        assert_eq!(line_text(&lines[2]), (LineHead::Unrecorded, None));
        // 上限で止まった数が 0 なら、持たない。
        let mut free = read.clone();
        free.robots[0].limited = 0.0;
        assert_eq!(drops(&free)[2].limited, None);
        // 外して撮った物は、落とした物に混ぜない。撮れなかった数の無い行は、0。
        assert_eq!(read.overridden.len(), 1);
        assert_eq!(
            (
                read.overridden[0].exemption_id.as_str(),
                read.overridden[0].pages,
                read.overridden[0].failed
            ),
            ("7", 3.0, 0.0)
        );
        // 読んだ結果と、本文の sha256 から引く読み。
        assert_eq!(read.fetches.len(), 2);
        assert_eq!(read.fetches[1].outcome, "server-error");
        let sha = "a".repeat(64);
        assert_eq!(fetch_of(&read, &sha).map(|read| read.depth), Some(0.0));
        assert_eq!(fetch_of(&read, "none"), None);
        // 欄の無い答え（古い capture-ledger）も読む。`decisions` の無い答えは、読めない。
        let old = decided(r#"{"crawlId":"c","rules":[],"decisions":[]}"#).expect("読める");
        assert!(old.robots.is_empty() && old.overridden.is_empty() && old.fetches.is_empty());
        assert_eq!(
            decided("{}"),
            Err(Unreadable("decisions.decisions".to_owned()))
        );
    }

    #[test]
    fn robots_txt_の本文を行に分け_当たった行と_組の行に印を付ける() {
        let body = "# comment\r\nUser-agent: *\rUser-agent: bot\nCrawl-delay: 1\n  User-agent: *  \nDisallow: /admin/\nAllow: /\n";
        let hit = RobotsLine {
            line: Some(6.0),
            rule: Some("Disallow: /admin/".to_owned()),
            group_line: Some(2.0),
            agents: Some("User-agent: *\nUser-agent: bot".to_owned()),
            token: Some("*".to_owned()),
            body_sha256: None,
            pages: 1.0,
            sample: String::new(),
        };
        let lines = robots_txt_lines(body, Some(&hit));
        assert_eq!(
            lines
                .iter()
                .map(|(n, _, mark)| (*n, *mark))
                .collect::<Vec<_>>(),
            [
                (1, Mark::Plain),
                (2, Mark::Group),
                (3, Mark::Group),
                // 組の中の、`User-agent` でない行には、付けない。
                (4, Mark::Plain),
                // 前後の空白を除いた字が、同じ行。
                (5, Mark::Group),
                (6, Mark::Hit),
                (7, Mark::Plain),
            ]
        );
        assert_eq!(lines[2].1, "User-agent: bot");
        // 全文を開いた時（当たった行が無い）は、印を付けない。
        assert!(
            robots_txt_lines(body, None)
                .iter()
                .all(|(_, _, mark)| *mark == Mark::Plain)
        );
        // 終わりの改行の後の、空の行は、出さない。空の本文は、空の 1 行。
        assert_eq!(robots_txt_lines("a\n", None).len(), 1);
        assert_eq!(robots_txt_lines("a\n\n", None).len(), 2);
        assert_eq!(robots_txt_lines("", None), [(1, "", Mark::Plain)]);
        // 番号の無い行・当たった行の無い時（-1）は、印を付けない。
        let none = RobotsLine {
            line: Some(-1.0),
            ..hit.clone()
        };
        assert!(
            robots_txt_lines(body, Some(&none))
                .iter()
                .all(|(_, _, mark)| *mark == Mark::Plain)
        );
    }
}
