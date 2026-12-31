//! アーカイブの一覧: 絞りの条件・画面の URL・capture-ledger への問い合わせ・答えの読み方。
//!
//! capture-workbench の「アーカイブ」と同じ決め（`public/archives.js`）:
//! - 画面の URL は `/archives?url=<字>&since=<日>&until=<日>&complete=<yes|no|unknown>`。日は `YYYY-MM-DD`。
//! - capture-ledger への問い合わせは `GET /api/archives` の `url`・`since`・`until`・`complete` と、続きの `before`・
//!   `beforeId`（前の答えの `next`）。
//! - **日の境は、見ている端末の暦**。「から」の日の 0 時を `since`（含む）、「まで」の日の次の日の 0 時を `until`
//!   （含まない）にして送る。端末の暦の 0 時を知るのは、外の層なので、[`Conditions::ledger_path`] は、その計算を
//!   引数で受ける。
use serde_json::Value;

use crate::command::form_encode;
use crate::fidelity::Fidelity;
use crate::ledger::{Unreadable, clock, epoch_ms};

/// URL の字の長さの上限（capture-ledger の `url` と同じ。UTF-16 の単位で数える）。
pub const URL_FILTER_MAX: usize = 2048;

/// 完全かの絞り（capture-ledger の `complete` と同じ字）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Complete {
    Yes,
    No,
    Unknown,
}

impl Complete {
    /// どの値も（選ぶ欄の並び）。
    pub const ALL: [Self; 3] = [Self::Yes, Self::No, Self::Unknown];

    /// URL と、capture-ledger への問い合わせに書く字。
    pub fn name(self) -> &'static str {
        match self {
            Self::Yes => "yes",
            Self::No => "no",
            Self::Unknown => "unknown",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|value| value.name() == text)
    }
}

/// 絞りの条件。空の字・`None` は、その条件を掛けない。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Conditions {
    /// URL に含む字。
    pub url: String,
    /// この日から（`YYYY-MM-DD`。含む）。
    pub since: String,
    /// この日まで（`YYYY-MM-DD`。含む）。
    pub until: String,
    pub complete: Option<Complete>,
}

impl Conditions {
    /// 画面の URL の `?…` から条件を読む。読めない値（形の違う日・知らない完全か・長すぎる字）は、空にする（画面は
    /// 開き、その条件は掛けない）。URL の字は、前後の空白を落とす。
    pub fn parse(search: &str) -> Self {
        let get = |name: &str| query_value(search, name).unwrap_or_default();
        let url = get("url").trim().to_owned();
        let day = |text: String| if is_day(&text) { text } else { String::new() };
        Self {
            url: if url.encode_utf16().count() <= URL_FILTER_MAX {
                url
            } else {
                String::new()
            },
            since: day(get("since")),
            until: day(get("until")),
            complete: Complete::parse(&get("complete")),
        }
    }

    /// 条件が 1 つでも在るか。
    pub fn any(&self) -> bool {
        !self.url.is_empty()
            || !self.since.is_empty()
            || !self.until.is_empty()
            || self.complete.is_some()
    }

    /// 条件を、URL の `?…` の対にする（頭の `?` は付けない。条件が無ければ空）。並びは決めておく（同じ条件は、同じ字）。
    pub fn query(&self) -> String {
        let mut pairs = Vec::new();
        for (name, value) in [
            ("url", self.url.as_str()),
            ("since", self.since.as_str()),
            ("until", self.until.as_str()),
            ("complete", self.complete.map_or("", Complete::name)),
        ] {
            if !value.is_empty() {
                pairs.push(format!("{name}={}", form_encode(value)));
            }
        }
        pairs.join("&")
    }

    /// 画面の URL。条件の無い時は `/archives`。
    pub fn href(&self) -> String {
        match self.query().as_str() {
            "" => "/archives".to_owned(),
            query => format!("/archives?{query}"),
        }
    }

    /// capture-ledger の一覧への問い合わせ（path と `?…`）。`next` は、前の答えの続きの印。
    ///
    /// `midnight(day, after)` は、`day`（`YYYY-MM-DD`）の `after` 日後の、端末の暦の 0 時を、ISO の字
    /// （`2026-12-26T15:00:00.000Z`）で返す。返せない日の条件は、掛けない。
    pub fn ledger_path(
        &self,
        next: Option<&Next>,
        midnight: impl Fn(&str, i64) -> Option<String>,
    ) -> String {
        let since = Some(&self.since)
            .filter(|day| !day.is_empty())
            .and_then(|day| midnight(day, 0));
        let until = Some(&self.until)
            .filter(|day| !day.is_empty())
            .and_then(|day| midnight(day, 1));
        let mut pairs = Vec::new();
        for (name, value) in [
            ("url", Some(self.url.as_str())),
            ("since", since.as_deref()),
            ("until", until.as_deref()),
            ("complete", self.complete.map(Complete::name)),
            ("before", next.map(|next| next.before.as_str())),
            ("beforeId", next.map(|next| next.before_id.as_str())),
        ] {
            if let Some(value) = value.filter(|value| !value.is_empty()) {
                pairs.push(format!("{name}={}", form_encode(value)));
            }
        }
        match pairs.join("&").as_str() {
            "" => "/api/archives".to_owned(),
            query => format!("/api/archives?{query}"),
        }
    }
}

/// `YYYY-MM-DD` が、暦に在る日か（`2026-02-30` は無い）。年は 0100 から（ブラウザの `Date` の読み方に合わせる）。
pub fn is_day(text: &str) -> bool {
    civil(text).is_some()
}

/// `YYYY-MM-DD` を、年・月・日に読む（暦に在る日だけ）。
fn civil(text: &str) -> Option<(i64, i64, i64)> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let number = |range: std::ops::Range<usize>| {
        let part = &text[range];
        part.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| part.parse::<i64>().ok())
            .flatten()
    };
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    (year >= 100 && (1..=12).contains(&month) && (1..=days_in(year, month)).contains(&day))
        .then_some((year, month, day))
}

fn days_in(year: i64, month: i64) -> i64 {
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// `day` の `after` 日後の、UTC の 0 時（ISO の字）。端末の暦を持たない所（試験・暦が UTC の端末）で使う。
pub fn utc_midnight(day: &str, after: i64) -> Option<String> {
    let (year, month, day) = civil(day)?;
    // 1970-01-01 からの日数にして、足してから、暦へ戻す（Howard Hinnant の days_from_civil・civil_from_days）。
    let shifted = if month <= 2 { year - 1 } else { year };
    let era = shifted.div_euclid(400);
    let year_of_era = shifted.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468 + after;

    let (year, month, day) = civil_of(days);
    Some(format!("{year:04}-{month:02}-{day:02}T00:00:00.000Z"))
}

/// 1970-01-01 からの日数を、年・月・日にする。
pub(crate) fn civil_of(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

/// 時刻（UNIX のミリ秒）を、端末の暦で、一覧に出す形にする（`12-27 09:13+09:00`。UTC なら `12-27 00:13Z`）。
/// `offset_minutes` は、その時刻の、端末の暦の UTC からのずれ（東が正。分）。
///
/// 絞りの日の境が端末の暦なので、表の時刻も、端末の暦で出す（絞った日と、表の日付が揃う）。
pub fn local_clock(at_ms: i64, offset_minutes: i32) -> String {
    let minutes = at_ms.div_euclid(60_000) + i64::from(offset_minutes);
    let (_, month, day) = civil_of(minutes.div_euclid(1440));
    let of_day = minutes.rem_euclid(1440);
    let zone = match offset_minutes {
        0 => "Z".to_owned(),
        offset => format!(
            "{}{:02}:{:02}",
            if offset < 0 { '-' } else { '+' },
            offset.abs() / 60,
            offset.abs() % 60
        ),
    };
    format!(
        "{month:02}-{day:02} {:02}:{:02}{zone}",
        of_day / 60,
        of_day % 60
    )
}

/// 時刻（UNIX のミリ秒）を、端末の暦で、年も付けて出す（`2027-01-26 23:59+09:00`）。年をまたぎうる時刻（期限など）に使う。
pub fn local_date_clock(at_ms: i64, offset_minutes: i32) -> String {
    let minutes = at_ms.div_euclid(60_000) + i64::from(offset_minutes);
    let (year, _, _) = civil_of(minutes.div_euclid(1440));
    format!("{year:04}-{}", local_clock(at_ms, offset_minutes))
}

/// 時刻（UNIX のミリ秒）の、端末の暦の日（`2027-01-26`）。
pub fn local_day(at_ms: i64, offset_minutes: i32) -> String {
    let minutes = at_ms.div_euclid(60_000) + i64::from(offset_minutes);
    let (year, month, day) = civil_of(minutes.div_euclid(1440));
    format!("{year:04}-{month:02}-{day:02}")
}

/// 時刻（UNIX のミリ秒）を、UTC の ISO の字（`2026-12-31T14:59:59.000Z`）にする。
pub fn iso_utc(at_ms: i64) -> String {
    let (seconds, millis) = (at_ms.div_euclid(1000), at_ms.rem_euclid(1000));
    let (year, month, day) = civil_of(seconds.div_euclid(86_400));
    let of_day = seconds.rem_euclid(86_400);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z",
        of_day / 3600,
        of_day % 3600 / 60,
        of_day % 60
    )
}

/// URL の `?…`（頭の `?` は、在っても無くてもよい）から、名 `name` の、初めの対の値を読む。無ければ `None`。
pub(crate) fn query_value(search: &str, name: &str) -> Option<String> {
    search.trim_start_matches('?').split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (form_decode(key) == name).then(|| form_decode(value))
    })
}

/// query の対の字を読む（`application/x-www-form-urlencoded`: `+` は空白、`%XX` は byte。UTF-8 でない byte は、
/// 置き換えの字にする。形の違う `%` は、そのまま）。
fn form_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = |byte: u8| char::from(byte).to_digit(16);
        match bytes[at] {
            b'+' => out.push(b' '),
            b'%' => {
                let pair = bytes
                    .get(at + 1)
                    .zip(bytes.get(at + 2))
                    .and_then(|(high, low)| hex(*high).zip(hex(*low)));
                if let Some((high, low)) = pair {
                    out.push(u8::try_from(high * 16 + low).unwrap_or(b'?'));
                    at += 2;
                } else {
                    out.push(b'%');
                }
            }
            byte => out.push(byte),
        }
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// 続きの印（前の答えの `next`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Next {
    pub before: String,
    pub before_id: String,
}

/// 一覧の 1 行（アーカイブ 1 つ）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Archive {
    pub id: String,
    /// 撮った URL。
    pub url: String,
    pub labels: Vec<String>,
    /// WACZ が完全か。分からない時は、無い（「不完全」と同じに扱わない）。
    pub complete: Option<bool>,
    /// 撮った時刻（一覧に出す形と、UNIX のミリ秒）。
    pub captured: String,
    pub captured_ms: Option<i64>,
    /// 取り込みの id・保管庫の鍵（答えに在る時だけ）。
    pub task: Option<String>,
    pub object_key: Option<String>,
    /// 読み込みの後の絵。
    pub screenshot: Shot,
    /// 再生の確かめの印（確かめた・待っている物だけ）。
    pub fidelity: Option<Fidelity>,
}

/// 読み込みの後の絵の様子（capture-workbench の `lookOf` と同じ読み方）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Shot {
    /// 絵は無い（欄が無い・`null`・形の違う値）。
    #[default]
    None,
    /// 絵が在る（開ける）。
    Taken,
    /// 撮らなかった（訳の字）。**訳が在れば、大きさの欄が在っても、絵にしない**。
    Skipped(String),
    /// 傷が在る（訳の字）。
    Problem(String),
}

impl Shot {
    fn read(value: Option<&Value>) -> Self {
        let Some(shot) = value.filter(|shot| shot.get("stage").is_some_and(Value::is_string))
        else {
            return Self::None;
        };
        let text = |name: &str| shot.get(name).and_then(Value::as_str);
        if let Some(why) = text("skipped") {
            Self::Skipped(why.chars().take(80).collect())
        } else if let Some(problem) = text("problem") {
            Self::Problem(problem.chars().take(80).collect())
        } else if shot.get("bytes").is_some_and(Value::is_number) {
            Self::Taken
        } else {
            Self::None
        }
    }
}

/// 一覧の答えの、読めた物。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Archives {
    pub rows: Vec<Archive>,
    pub next: Option<Next>,
}

/// 続きの印に使える字の長さの上限（時刻と id。長い物は、続きが無いと見る）。
const NEXT_MAX: usize = 64;

/// `GET /api/archives` の答え（`{"archives": [...], "next": …}`）を読む。並びは、答えのまま（撮った時刻の新しい順）。
pub fn list(json: &str) -> Result<Archives, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("archives".to_owned()))?;
    let rows = body
        .get("archives")
        .and_then(Value::as_array)
        .ok_or_else(|| Unreadable("archives.archives".to_owned()))?
        .iter()
        .enumerate()
        .map(|(at, item)| archive(&format!("archives.archives[{at}]"), item))
        .collect::<Result<Vec<_>, _>>()?;
    // 続きの印は、形が違えば、無いと見る（続きを出さない）。
    let part = |name: &str| {
        body.get("next")
            .and_then(|next| next.get(name))
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty() && text.len() <= NEXT_MAX)
            .map(str::to_owned)
    };
    let next = part("before")
        .zip(part("beforeId"))
        .map(|(before, before_id)| Next { before, before_id });
    Ok(Archives { rows, next })
}

/// `GET /api/archives/{id}` の答え（`{"archive": {...}}`）を読む。
pub fn one(json: &str) -> Result<Archive, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("archive".to_owned()))?;
    let item = body
        .get("archive")
        .ok_or_else(|| Unreadable("archive.archive".to_owned()))?;
    archive("archive.archive", item)
}

fn archive(place: &str, item: &Value) -> Result<Archive, Unreadable> {
    let missing = |name: &str| Unreadable(format!("{place}.{name}"));
    let text = |name: &str| item.get(name).and_then(Value::as_str);
    let captured = text("capturedAt").ok_or_else(|| missing("capturedAt"))?;
    Ok(Archive {
        id: text("id").ok_or_else(|| missing("id"))?.to_owned(),
        url: text("sourceUrl")
            .ok_or_else(|| missing("sourceUrl"))?
            .to_owned(),
        labels: item
            .get("labels")
            .and_then(Value::as_array)
            .map(|labels| {
                labels
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
        complete: item.get("waczComplete").and_then(Value::as_bool),
        captured: clock(captured),
        captured_ms: epoch_ms(captured),
        task: text("taskId").map(str::to_owned),
        object_key: text("objectKey").map(str::to_owned),
        screenshot: Shot::read(item.get("screenshot")),
        fidelity: Fidelity::read(item.get("fidelity")),
    })
}

/// 頭のページを読み直した時の、「続きで読んだ行」。続きを読んだ後に、新しいアーカイブが入ると、前の頭の終わりの行が、
/// 新しい頭から押し出される。続きは、前の頭の印の後ろから読んであるので、押し出された行は、どちらにも無くなる。
/// 前の頭に在って、新しい頭に無い行を、続きの頭へ移して残す（新しい頭と重なる行は、落とす）。
pub fn carry_rows(
    previous_head: Vec<Archive>,
    head: &[Archive],
    later: Vec<Archive>,
) -> Vec<Archive> {
    let outside = |row: &Archive| !head.iter().any(|known| known.id == row.id);
    join_rows(
        previous_head.into_iter().filter(outside).collect(),
        later.into_iter().filter(outside).collect(),
    )
}

/// 読んだ行を継ぐ。`head` と重なった行（同じ id）は、`head` の方を残す。並びは `head` → `later`。
/// （1 つの答えの中の重なりは、見ない。capture-workbench の `joinRows` と同じ。）
pub fn join_rows(head: Vec<Archive>, later: Vec<Archive>) -> Vec<Archive> {
    let count = head.len();
    let mut rows = head;
    for row in later {
        if !rows[..count].iter().any(|known| known.id == row.id) {
            rows.push(row);
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 年の付いた時刻は_端末の暦の年で出す() {
        // UTC の 12-31 15:00 は、+09:00 では、次の年の 01-01 の 0 時。
        let at = epoch_ms("2026-12-31T15:00:00.000Z").expect("時刻");
        assert_eq!(local_date_clock(at, 540), "2027-01-01 00:00+09:00");
        assert_eq!(local_date_clock(at, 0), "2026-12-31 15:00Z");
        // 西の暦では、前の年に残る。
        let new_year = epoch_ms("2027-01-01T03:00:00.000Z").expect("時刻");
        assert_eq!(local_date_clock(new_year, -300), "2026-12-31 22:00-05:00");
    }

    #[test]
    fn 画面の_url_から条件を読む() {
        let read = Conditions::parse(
            "?view=table&url=+example.com%2Fa+b+&since=2026-12-01&until=2026-12-27&complete=no",
        );
        assert_eq!(
            read,
            Conditions {
                url: "example.com/a b".to_owned(),
                since: "2026-12-01".to_owned(),
                until: "2026-12-27".to_owned(),
                complete: Some(Complete::No),
            }
        );
        assert!(read.any());
        // 読めない値は、空にする（その条件は掛けない）。
        let long = "x".repeat(URL_FILTER_MAX + 1);
        for search in [
            "",
            "?",
            "?since=2026-02-30&until=12-27&complete=maybe",
            "?since=2026-1-01&until=0099-01-01",
            &format!("?url={long}"),
        ] {
            assert_eq!(Conditions::parse(search), Conditions::default(), "{search}");
        }
        // 同じ名が 2 つ在れば、初めの物。日本語の字も読む。形の違う % は、そのまま。
        let read = Conditions::parse("url=%E6%97%A5%E6%9C%AC&url=x&complete=unknown");
        assert_eq!(read.url, "日本");
        assert_eq!(read.complete, Some(Complete::Unknown));
        assert_eq!(Conditions::parse("url=100%&since=").url, "100%");
        assert_eq!(Conditions::parse("url=%zz").url, "%zz");
    }

    #[test]
    fn 暦に在る日だけを_日と読む() {
        for day in ["2026-12-27", "2024-02-29", "2000-02-29", "0100-01-01"] {
            assert!(is_day(day), "{day}");
        }
        for day in [
            "2026-02-29",
            "1900-02-29",
            "2026-13-01",
            "2026-00-10",
            "2026-04-31",
            "2026-12-00",
            "2026-12-7",
            "20261227",
            "2026/12/27",
            "2026-12-27 ",
            "+026-12-27",
            "２０２６-12-27",
            "",
        ] {
            assert!(!is_day(day), "{day}");
        }
    }

    #[test]
    fn 画面の_url_を組む() {
        assert_eq!(Conditions::default().href(), "/archives");
        let all = Conditions {
            url: "example.com/a b?x=1&y=日本".to_owned(),
            since: "2026-12-01".to_owned(),
            until: "2026-12-27".to_owned(),
            complete: Some(Complete::Yes),
        };
        assert_eq!(
            all.href(),
            "/archives?url=example.com%2Fa+b%3Fx%3D1%26y%3D%E6%97%A5%E6%9C%AC&since=2026-12-01&until=2026-12-27&complete=yes"
        );
        // 組んだ URL を読むと、同じ条件に戻る。
        assert_eq!(
            Conditions::parse(all.href().trim_start_matches("/archives")),
            all
        );
    }

    #[test]
    fn capture_ledger_への問い合わせを組む() {
        assert_eq!(
            Conditions::default().ledger_path(None, utc_midnight),
            "/api/archives"
        );
        let all = Conditions {
            url: "example.com".to_owned(),
            since: "2026-12-01".to_owned(),
            until: "2026-12-31".to_owned(),
            complete: Some(Complete::Unknown),
        };
        let next = Next {
            before: "2026-12-20T01:02:03.456Z".to_owned(),
            before_id: "5b0c0003-6a1e-4000-8000-000000000003".to_owned(),
        };
        // 「まで」は、次の日の 0 時（含まない）。
        assert_eq!(
            all.ledger_path(Some(&next), utc_midnight),
            "/api/archives?url=example.com&since=2026-12-01T00%3A00%3A00.000Z&until=2027-01-01T00%3A00%3A00.000Z&complete=unknown&before=2026-12-20T01%3A02%3A03.456Z&beforeId=5b0c0003-6a1e-4000-8000-000000000003"
        );
        // 端末の暦の 0 時は、外の層が決める（日本時間なら、前の日の 15 時）。
        let tokyo = |day: &str, after: i64| {
            utc_midnight(day, after - 1).map(|stamp| stamp.replace("T00:", "T15:"))
        };
        let since = Conditions {
            since: "2026-12-27".to_owned(),
            ..Conditions::default()
        };
        assert_eq!(
            since.ledger_path(None, tokyo),
            "/api/archives?since=2026-12-26T15%3A00%3A00.000Z"
        );
    }

    #[test]
    fn 日を足して_utc_の_0_時にする() {
        for (day, after, want) in [
            ("2026-12-27", 0, "2026-12-27T00:00:00.000Z"),
            ("2026-12-31", 1, "2027-01-01T00:00:00.000Z"),
            ("2024-02-28", 1, "2024-02-29T00:00:00.000Z"),
            ("2026-02-28", 1, "2026-03-01T00:00:00.000Z"),
            ("2026-03-01", -1, "2026-02-28T00:00:00.000Z"),
            ("1970-01-01", 0, "1970-01-01T00:00:00.000Z"),
            ("1969-12-31", 1, "1970-01-01T00:00:00.000Z"),
        ] {
            assert_eq!(
                utc_midnight(day, after).as_deref(),
                Some(want),
                "{day} {after}"
            );
        }
        assert_eq!(utc_midnight("2026-02-30", 0), None);
    }

    #[test]
    fn 時刻を_端末の暦の字にする() {
        // 2026-12-27T00:13:05.123Z
        let at = 1_798_330_385_123;
        assert_eq!(local_clock(at, 0), "12-27 00:13Z");
        assert_eq!(local_clock(at, 540), "12-27 09:13+09:00");
        assert_eq!(local_clock(at, -300), "12-26 19:13-05:00");
        assert_eq!(local_clock(at, 345), "12-27 05:58+05:45");
        // 年をまたぐ・1970 より前。
        assert_eq!(local_clock(1_798_761_540_000, 540), "01-01 08:59+09:00");
        assert_eq!(local_clock(-60_000, 0), "12-31 23:59Z");
    }

    fn item(at: usize) -> Value {
        serde_json::json!({
            "id": format!("{at:08x}-6a1e-4000-8000-000000000003"),
            "taskId": format!("task-{at}"),
            "sourceUrl": format!("https://example.com/page-{at}"),
            "labels": ["crawl", "docs"],
            "waczComplete": true,
            "capturedAt": "2026-12-27T00:13:05.123Z",
            "objectKey": format!("archives/{at}.wacz"),
            "screenshot": { "stage": "after-load", "bytes": 4096 },
        })
    }

    #[test]
    fn 絵の欄は_大きさが在る時だけ_絵と読む() {
        let shot = |value: Value| {
            let mut item = item(0);
            item["screenshot"] = value;
            archive("x", &item).unwrap().screenshot
        };
        assert_eq!(
            shot(serde_json::json!({ "stage": "after-load", "bytes": 1 })),
            Shot::Taken
        );
        // 撮らなかった・傷が在る時は、絵にしない（大きさの欄が在っても）。
        assert_eq!(
            shot(serde_json::json!({ "stage": "after-load", "skipped": "too-large", "bytes": 9 })),
            Shot::Skipped("too-large".to_owned())
        );
        assert_eq!(
            shot(serde_json::json!({ "stage": "after-load", "problem": "digest mismatch" })),
            Shot::Problem("digest mismatch".to_owned())
        );
        // 欄が無い・null・形の違う値は、絵が無い。
        for value in [
            Value::Null,
            serde_json::json!("after-load"),
            serde_json::json!({ "bytes": 1 }),
            serde_json::json!({ "stage": "after-load" }),
            serde_json::json!({ "stage": "after-load", "bytes": "1" }),
        ] {
            assert_eq!(shot(value.clone()), Shot::None, "{value}");
        }
        let mut gone = item(0);
        gone.as_object_mut().unwrap().remove("screenshot");
        assert_eq!(archive("x", &gone).unwrap().screenshot, Shot::None);
    }

    #[test]
    fn 一覧の答えを読む() {
        let mut second = item(1);
        second["waczComplete"] = Value::Null;
        second["screenshot"] = Value::Null;
        second["fidelity"] = serde_json::json!({ "state": "waiting", "verdict": null });
        second["labels"] = serde_json::json!([]);
        second.as_object_mut().unwrap().remove("taskId");
        second.as_object_mut().unwrap().remove("objectKey");
        let answer = serde_json::json!({
            "archives": [item(0), second],
            "next": { "before": "2026-12-27T00:13:05.123Z", "beforeId": "00000001-6a1e-4000-8000-000000000003" },
        });
        let read = list(&answer.to_string()).unwrap();
        assert_eq!(
            read.rows[0],
            Archive {
                id: "00000000-6a1e-4000-8000-000000000003".to_owned(),
                url: "https://example.com/page-0".to_owned(),
                labels: vec!["crawl".to_owned(), "docs".to_owned()],
                complete: Some(true),
                captured: "12-27 00:13Z".to_owned(),
                captured_ms: Some(1_798_330_385_123),
                task: Some("task-0".to_owned()),
                object_key: Some("archives/0.wacz".to_owned()),
                screenshot: Shot::Taken,
                fidelity: None,
            }
        );
        // 完全かが分からない（null）は、無い。不完全（false）とは別。
        assert_eq!(read.rows[1].complete, None);
        assert_eq!(read.rows[1].screenshot, Shot::None);
        assert_eq!(read.rows[1].fidelity, Some(Fidelity::Pending));
        assert_eq!(
            (read.rows[1].task.as_ref(), read.rows[1].labels.len()),
            (None, 0)
        );
        assert_eq!(
            read.next,
            Some(Next {
                before: "2026-12-27T00:13:05.123Z".to_owned(),
                before_id: "00000001-6a1e-4000-8000-000000000003".to_owned(),
            })
        );
        // 続きの印の形が違えば、続きは無い。
        for next in [
            serde_json::json!(null),
            serde_json::json!("x"),
            serde_json::json!({ "before": "x" }),
            serde_json::json!({ "before": 1, "beforeId": "x" }),
            serde_json::json!({ "before": "", "beforeId": "x" }),
            serde_json::json!({ "before": "x".repeat(65), "beforeId": "x" }),
        ] {
            let answer = serde_json::json!({ "archives": [], "next": next });
            assert_eq!(
                list(&answer.to_string()).unwrap(),
                Archives::default(),
                "{next}"
            );
        }
        assert_eq!(list(r#"{"archives":[]}"#).unwrap(), Archives::default());
    }

    #[test]
    fn 読めない答えは_どの欄かを言う() {
        for (json, field) in [
            ("<html>", "archives"),
            ("{}", "archives.archives"),
            (r#"{"archives":[{}]}"#, "archives.archives[0].capturedAt"),
            (
                r#"{"archives":[{"capturedAt":"2026-12-27T00:13:05Z"}]}"#,
                "archives.archives[0].id",
            ),
            (
                r#"{"archives":[{"capturedAt":"2026-12-27T00:13:05Z","id":"a"}]}"#,
                "archives.archives[0].sourceUrl",
            ),
        ] {
            assert_eq!(list(json), Err(Unreadable(field.to_owned())), "{json}");
        }
        assert_eq!(one("x"), Err(Unreadable("archive".to_owned())));
        assert_eq!(one("{}"), Err(Unreadable("archive.archive".to_owned())));
        let answer = serde_json::json!({ "archive": item(2) });
        assert_eq!(
            one(&answer.to_string()).unwrap().url,
            "https://example.com/page-2"
        );
    }

    #[test]
    fn 頭を読み直した時は_押し出された行を_続きへ移して残す() {
        let row = |at: usize| archive("x", &item(at)).unwrap();
        let ids = |rows: &[Archive]| -> Vec<String> {
            rows.iter().map(|row| row.id[..8].to_owned()).collect()
        };
        // 前の頭は 1・2・3、続きは 4・5。新しいアーカイブ 0 が入って、新しい頭は 0・1・2（3 が押し出された）。
        let later = carry_rows(
            vec![row(1), row(2), row(3)],
            &[row(0), row(1), row(2)],
            vec![row(4), row(5)],
        );
        assert_eq!(ids(&later), ["00000003", "00000004", "00000005"]);
        // 新しい頭と重なる行は、続きから落とす。変わっていなければ、続きは、そのまま。
        let later = carry_rows(
            vec![row(1), row(2)],
            &[row(1), row(2), row(4)],
            vec![row(4), row(5)],
        );
        assert_eq!(ids(&later), ["00000005"]);
        assert_eq!(carry_rows(vec![row(1)], &[row(1)], vec![]), []);
    }

    #[test]
    fn 行を継ぐ時は_重なった行を_1_つにする() {
        let row = |at: usize| archive("x", &item(at)).unwrap();
        let joined = join_rows(vec![row(0), row(1)], vec![row(1), row(2)]);
        let ids: Vec<_> = joined.iter().map(|row| &row.id[..8]).collect();
        assert_eq!(ids, ["00000000", "00000001", "00000002"]);
    }
}
