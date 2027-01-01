//! server の答え（JSON）を、画面が描く型に読む。
//!
//! - `GET /healthz`（この server の答え）→ [`Health`]: サインインの設定が在るか・誰としてサインインしているか。
//! - `GET /api/crawls`（capture-ledger の答え。server が中継する）→ [`Crawl`] の並び。
//! - `GET /api/crawls/{id}/links`（同じく）→ [`Page`] の並び（クロール 1 つのリンクの構成）。
//! - `GET /api/crawls/{id}`（同じく）→ [`Detail`]（クロール 1 つの、一覧に無い欄）。
//! - `GET /api/crawls/{id}/pages`（同じく）→ [`Rows`]（ページの表。続きの印つき）。
//! - `GET /api/me`（同じく）→ クロールを始めてよいか（[`can_submit`]）。
//! - `POST /api/crawls` の答え（同じく）→ 始めたクロールの id（[`crawl_id`]）・断りの文（[`error_text`]）。
//!
//! 読むのは、画面が出す欄だけ。知らない欄は読み飛ばす（capture-ledger が欄を足しても、読めなくならない）。要る欄が無い・
//! 型が違う時は、どの欄かを言って断る（黙って 0 や空で埋めない）。
use serde_json::Value;

use std::collections::HashMap;

use crate::crawl::{Crawl, CrawlState, Listing, Page, PageState};
use crate::fidelity::Fidelity;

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
    /// 書く道の本文の上限（byte。`writeLimit`。答えに無ければ、無い: 画面は、止めない）。
    pub write_limit: Option<usize>,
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
    let write_limit = body
        .get("writeLimit")
        .and_then(Value::as_u64)
        .and_then(|limit| usize::try_from(limit).ok());
    Ok(Health {
        sign_in,
        signed_in,
        write_limit,
    })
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
    // 無い・null でもよい字の欄。
    let optional = |name: &str| item.get(name).and_then(Value::as_str).map(str::to_owned);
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
        key: id.to_owned(),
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
        listing: Listing {
            // 始めた人: 読める名。無ければ、名乗りの id。
            who: optional("requestedByName")
                .or_else(|| optional("requestedBy"))
                .unwrap_or_default(),
            org: optional("orgId").unwrap_or_default(),
            wacz: item
                .get("waczCount")
                .and_then(Value::as_f64)
                .filter(|number| {
                    number.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(number)
                })
                .map_or(0, |number| number as u32),
            started_ms: epoch_ms(text("startedAt")?),
            finished_ms: item
                .get("finishedAt")
                .and_then(Value::as_str)
                .and_then(epoch_ms),
            // 欄の無い古い答えには、但し書きを付けない（capture-workbench の `linksNoteOf` と同じ）。
            links_summed: item.get("linksRecorded").and_then(Value::as_bool) == Some(false)
                && captured > 0,
            // 合本の鍵が在る（書けたバージョンが在る）時だけ、バージョンを持つ。
            pack_rev: item
                .get("replayBundle")
                .filter(|bundle| {
                    bundle
                        .get("key")
                        .and_then(Value::as_str)
                        .is_some_and(|key| !key.is_empty())
                })
                .and_then(|bundle| bundle.get("rev"))
                .and_then(Value::as_u64)
                .filter(|rev| *rev > 0),
        },
    })
}

/// 時刻（RFC 3339。`2026-12-27T00:13:05.123Z`・`2026-12-27T09:13:05+09:00`）を、UNIX のミリ秒にする。読めなければ `None`。
pub fn epoch_ms(stamp: &str) -> Option<i64> {
    let bytes = stamp.as_bytes();
    if bytes.len() < 20 || !stamp.is_ascii() {
        return None;
    }
    let number = |from: usize, to: usize| stamp.get(from..to)?.parse::<i64>().ok();
    let marks = bytes[4] == b'-'
        && bytes[7] == b'-'
        && matches!(bytes[10], b'T' | b't')
        && bytes[13] == b':'
        && bytes[16] == b':';
    if !marks {
        return None;
    }
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    // 秒の小数（在れば）。3 桁までを、ミリ秒として読む。
    let mut at = 19;
    let mut millis = 0;
    if bytes.get(at) == Some(&b'.') {
        let digits = bytes[at + 1..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        if digits == 0 {
            return None;
        }
        let shown = &stamp[at + 1..at + 1 + digits.min(3)];
        millis = shown.parse::<i64>().ok()? * [100, 10, 1][shown.len() - 1];
        at += 1 + digits;
    }
    // 時刻の帯（`Z` か、`+09:00` の形）。
    let offset_minutes = match &stamp[at..] {
        "Z" | "z" => 0,
        zone if zone.len() == 6 && zone.as_bytes()[3] == b':' => {
            let sign = match zone.as_bytes()[0] {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            sign * (zone[1..3].parse::<i64>().ok()? * 60 + zone[4..6].parse::<i64>().ok()?)
        }
        _ => return None,
    };
    // 日付から、1970-01-01 からの日数（グレゴリオ暦）。
    let shifted = if month <= 2 { year - 1 } else { year };
    let era = shifted.div_euclid(400);
    let year_of_era = shifted - era * 400;
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    Some(((days * 24 + hour) * 60 + minute - offset_minutes) * 60_000 + second * 1000 + millis)
}

/// クロール 1 つの、一覧に無い欄（`GET /api/crawls/{id}` の答えから、画面が出す物）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Detail {
    /// 失敗の訳（失敗したクロール。capture-ledger の文）。
    pub error: Option<String>,
    /// ページの数の上限。
    pub max_pages: Option<u32>,
    /// 辿る規則（動きと、当てる物。書いた順）。
    pub rules: Vec<(String, String)>,
    /// 起点（みな）。
    pub seeds: Vec<String>,
    /// いちばん新しい段を、Windmill に投げた様子（欄の無い答えでは、無い）。
    pub dispatch: Option<Dispatch>,
    /// 走らせた capture scripts（並びが、走る順）。
    pub scripts: Vec<Ran>,
    /// ページの JS が受け取った乱数を、記録するクロールか（答えの `recordRandom` が、真の時だけ）。
    pub record_random: bool,
}

/// クロールが走らせた capture script 1 本。登録済みの物は、身元（id とバージョン）だけ。このクロール専用の物は、名前と大きさ
/// （TypeScript は、答えに無い。「欄に戻す」の時に、名前で引く）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ran {
    pub id: String,
    pub version: Option<u32>,
    /// 走る時（`preload` か `behavior`）。
    pub phase: String,
    pub sha256: String,
    /// 対象サイト。
    pub sites: Vec<String>,
    /// 中身を、アーカイブに残さなかったか（`archive` が `digest`）と、アーカイブでの別名。
    pub hidden: bool,
    pub alias: Option<String>,
    /// このクロール専用の script なら、名前と、TypeScript の大きさ（byte）。
    pub inline: Option<(String, u64)>,
}

fn ran_of(script: &Value) -> Option<Ran> {
    let text = |name: &str| script.get(name).and_then(Value::as_str).map(str::to_owned);
    let inline = script.get("inline").and_then(|inline| {
        let name = inline.get("name")?.as_str()?.to_owned();
        Some((
            name,
            inline.get("bytes").and_then(Value::as_u64).unwrap_or(0),
        ))
    });
    Some(Ran {
        id: text("id")?,
        version: script
            .get("version")
            .and_then(Value::as_u64)
            .and_then(|version| u32::try_from(version).ok()),
        phase: text("phase").unwrap_or_default(),
        sha256: text("sha256").unwrap_or_default(),
        sites: script
            .get("sites")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .filter_map(|site| site.as_str().map(str::to_owned))
            .collect(),
        hidden: text("archive").as_deref() == Some("digest"),
        alias: text("alias"),
        inline,
    })
}

/// いちばん新しい段を、Windmill に投げた様子。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dispatch {
    pub depth: u32,
    /// 送った回数（受け取られた 1 回を含む）。
    pub attempts: u32,
    pub state: String,
    pub last_error: Option<String>,
}

/// 段を送り直した様子。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resend {
    pub depth: u32,
    /// 渡せずに諦めた（送った回数）か、送り直した（その回数）か。
    pub abandoned: bool,
    pub count: u32,
    /// 色（諦めた段は、悪い。送り直しは、気を付ける）。
    pub bad: bool,
    pub error: Option<String>,
}

/// 段を送り直した様子。**1 回で受け取られた段には、何も言わない**。言うのは、送り直した（`attempts` が 2 以上）か、
/// 最後の誤りが残っている時だけ。諦めた段（`abandoned`）は、送り直しの数より先に、「諦めた」と言う。
pub fn resend(dispatch: &Dispatch) -> Option<Resend> {
    let resent = dispatch.attempts.saturating_sub(1);
    if resent == 0 && dispatch.last_error.is_none() {
        return None;
    }
    let abandoned = dispatch.state == "abandoned";
    let gave_up = abandoned && dispatch.last_error.is_some();
    Some(Resend {
        depth: dispatch.depth,
        abandoned: gave_up,
        count: if gave_up { dispatch.attempts } else { resent },
        bad: abandoned,
        error: dispatch.last_error.clone(),
    })
}

/// 1 つの WACZ に包めるのは、この本数まで（capture-ledger の決め。越えるバージョンは、capture-ledger が断る）。
pub const PACK_LIMIT: u32 = 300;
/// これを越える本数では、落とした file を開く時に、待つ事を添える。
pub const PACK_SLOW: u32 = 100;

/// クロールの合本を、1 つの WACZ に包んで落とす行き先（バージョンを、今のバージョンに決める。押した後にバージョンが進んでも、見ていたバージョンを
/// 落とす）。id の形でなければ、`None`。
pub fn pack_path(crawl: &str, rev: u64) -> Option<String> {
    (crate::screen::is_id(crawl) && rev > 0)
        .then(|| format!("/api/crawls/{crawl}/replay-bundle/wacz?rev={rev}"))
}

/// `GET /api/crawls/{id}` の答えを読む。
pub fn detail(json: &str) -> Result<Detail, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("crawl".to_owned()))?;
    if body.get("crawlId").and_then(Value::as_str).is_none() {
        return Err(Unreadable("crawl.crawlId".to_owned()));
    }
    let strings = |name: &str| -> Vec<String> {
        body.get(name)
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|item| item.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    };
    // 規則は、`{"follow": "…"}`・`{"capture": "…"}`・`{"skip": "…"}` のどれか 1 つを持つ物の並び。
    let rules = body
        .get("rules")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|rule| {
                    ["follow", "capture", "skip"]
                        .into_iter()
                        .find_map(|action| {
                            let pattern = rule.get(action)?.as_str()?;
                            Some((action.to_owned(), pattern.to_owned()))
                        })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Detail {
        error: body.get("error").and_then(Value::as_str).map(str::to_owned),
        max_pages: body
            .get("maxPages")
            .and_then(Value::as_f64)
            .filter(|number| number.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(number))
            .map(|number| number as u32),
        rules,
        seeds: strings("seeds"),
        record_random: body.get("recordRandom").and_then(Value::as_bool) == Some(true),
        dispatch: body
            .get("dispatch")
            .filter(|dispatch| dispatch.is_object())
            .map(|dispatch| {
                let whole = |name: &str| {
                    dispatch
                        .get(name)
                        .and_then(Value::as_u64)
                        .and_then(|number| u32::try_from(number).ok())
                        .unwrap_or(0)
                };
                Dispatch {
                    depth: whole("depth"),
                    attempts: whole("attempts"),
                    state: dispatch
                        .get("state")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    last_error: dispatch
                        .get("lastError")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                }
            }),
        scripts: body
            .get("scripts")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .filter_map(ran_of)
            .collect(),
    })
}

/// ページの表の 1 行（`GET /api/crawls/{id}/pages` の `pages[]`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// capture-ledger のページの id。
    pub id: String,
    pub url: String,
    pub depth: u8,
    pub state: PageState,
    /// 取れなかった・取らなかった訳。
    pub reason: Option<String>,
    /// 撮れたアーカイブの id（撮れたページだけ）。
    pub archive: Option<String>,
    /// 撮った時刻（出す字）。
    pub captured: Option<String>,
    /// 走らせたスクリプトの記録の、気を付ける行・誤りの行の数。
    pub warnings: u32,
    pub errors: u32,
    /// 取り込みを頼んだか（答えの `taskId` が在る）。頼んだページだけが、経緯を持つ。
    pub traced: bool,
    /// 再生の確かめの印（確かめた・待っているページだけ）。
    pub fidelity: Option<Fidelity>,
}

/// ページの表の 1 ページぶんと、続きの印（無ければ、終わり）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rows {
    pub rows: Vec<Row>,
    pub next: Option<String>,
}

/// `GET /api/crawls/{id}/pages` の答え（`{"pages": [...], "next": …}`）を読む。並びは、答えのまま。
pub fn rows(json: &str) -> Result<Rows, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("pages".to_owned()))?;
    let list = body
        .get("pages")
        .and_then(Value::as_array)
        .ok_or_else(|| Unreadable("pages.pages".to_owned()))?;
    let rows = list
        .iter()
        .enumerate()
        .map(|(at, item)| row(at, item))
        .collect::<Result<Vec<_>, _>>()?;
    // 続きの印は、数字（capture-ledger の決め）。違う形なら、続きは無いと見る（URL に組まない）。
    let next = body
        .get("next")
        .and_then(Value::as_str)
        .filter(|next| {
            !next.is_empty() && next.len() <= 18 && next.bytes().all(|b| b.is_ascii_digit())
        })
        .map(str::to_owned);
    Ok(Rows { rows, next })
}

fn row(at: usize, item: &Value) -> Result<Row, Unreadable> {
    let missing = |name: &str| Unreadable(format!("pages.pages[{at}].{name}"));
    let optional = |name: &str| item.get(name).and_then(Value::as_str).map(str::to_owned);
    let count = |name: &str| {
        item.get("logCounts")
            .and_then(|counts| counts.get(name))
            .and_then(Value::as_f64)
            .filter(|number| number.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(number))
            .map_or(0, |number| number as u32)
    };
    Ok(Row {
        id: id_of(item.get("id")).ok_or_else(|| missing("id"))?,
        url: optional("url").ok_or_else(|| missing("url"))?,
        depth: item
            .get("depth")
            .and_then(Value::as_f64)
            .filter(|depth| depth.fract() == 0.0 && (0.0..=255.0).contains(depth))
            .map(|depth| depth as u8)
            .ok_or_else(|| missing("depth"))?,
        state: match item.get("state").and_then(Value::as_str) {
            Some("captured") => PageState::Captured,
            Some("failed") => PageState::Failed,
            Some("pending") => PageState::Pending,
            Some("skipped") => PageState::Skipped,
            _ => return Err(missing("state")),
        },
        reason: optional("reason"),
        // アーカイブの id は、URL に組める形の時だけ持つ。
        archive: optional("archiveId").filter(|id| crate::screen::is_id(id)),
        captured: optional("capturedAt").map(|stamp| clock(&stamp)),
        warnings: count("warn"),
        errors: count("error"),
        traced: item.get("taskId").is_some_and(|task| !task.is_null()),
        fidelity: Fidelity::read(item.get("fidelity")),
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

/// 起点と規則の確かめの答え（`GET /api/crawl-rules/check`）のうち、画面が出す所。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    /// このまま始められるか（起点が読めて、辿る規則に当たる）。
    pub ok: bool,
    /// 読めない起点（URL の形でない）。
    pub unreadable: Vec<String>,
    /// 読めるが、辿る規則に当たらない起点。
    pub unfollowed: Vec<String>,
    /// 起点のサイト（読めた起点の。重ねない）。
    pub sites: Vec<String>,
    /// 規則ごとの読み（訊いた規則と、同じ並び）。
    pub rules: Vec<RuleCheck>,
}

/// 確かめの答えの、規則 1 つの読み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleCheck {
    /// 当てる物の種類（capture-ledger の語: `scope`・`domain`・`prefix`。読めない物は `invalid`）。
    pub kind: String,
    /// 上の行に覆われて、当たらない時の、その行の番号（1 から）。
    pub covered_by: Option<u64>,
}

/// 規則の表の、行ごとの印。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark {
    /// 印を出さない（まだ答えが無い・答えが、前の表の物）。
    None,
    /// 当てる物を、読めない。
    Invalid,
    /// 上の行（番号は 1 から）に覆われて、当たらない。
    Covered(u64),
    /// 読めた種類（capture-ledger の語）。
    Kind(String),
}

impl Mark {
    /// 始められない訳になる印か。
    pub fn bad(&self) -> bool {
        matches!(self, Self::Invalid | Self::Covered(_))
    }
}

/// 確かめの答えから、行ごとの印を作る（`rows` は、表の行の数）。**答えの規則の数が、表と違えば、印を出さない**
/// （表を変えた直後で、答えが、前の表の物だから）。capture-workbench の `marksOf` と同じ。
pub fn marks(checked: Option<&Checked>, rows: usize) -> Vec<Mark> {
    match checked {
        Some(checked) if checked.rules.len() == rows => checked
            .rules
            .iter()
            .map(|rule| match (rule.kind.as_str(), rule.covered_by) {
                ("invalid", _) => Mark::Invalid,
                (_, Some(by)) => Mark::Covered(by),
                (kind, None) => Mark::Kind(kind.to_owned()),
            })
            .collect(),
        _ => vec![Mark::None; rows],
    }
}

/// `GET /api/crawl-rules/check` の答え（`{"seeds": [...], "rules": [...], "ok": …}`）を読む。
pub fn checked(json: &str) -> Result<Checked, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("check".to_owned()))?;
    let ok = body
        .get("ok")
        .and_then(Value::as_bool)
        .ok_or_else(|| Unreadable("check.ok".to_owned()))?;
    let seeds = body
        .get("seeds")
        .and_then(Value::as_array)
        .ok_or_else(|| Unreadable("check.seeds".to_owned()))?;
    let mut read = Checked {
        ok,
        ..Checked::default()
    };
    for (at, seed) in seeds.iter().enumerate() {
        let missing = |name: &str| Unreadable(format!("check.seeds[{at}].{name}"));
        let url = seed
            .get("url")
            .and_then(Value::as_str)
            .ok_or_else(|| missing("url"))?;
        let valid = seed
            .get("valid")
            .and_then(Value::as_bool)
            .ok_or_else(|| missing("valid"))?;
        if !valid {
            read.unreadable.push(url.to_owned());
            continue;
        }
        if seed.get("followed").and_then(Value::as_bool) == Some(false) {
            read.unfollowed.push(url.to_owned());
        }
        if let Some(site) = seed.get("site").and_then(Value::as_str)
            && !read.sites.iter().any(|known| known == site)
        {
            read.sites.push(site.to_owned());
        }
    }
    // 規則ごとの読み。種類の無い行は、知らない種類として、字のまま出す（行の数を、ずらさない）。
    let rules = body.get("rules").and_then(Value::as_array);
    read.rules = rules
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .map(|rule| RuleCheck {
            kind: rule
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("?")
                .to_owned(),
            covered_by: rule.get("coveredBy").and_then(Value::as_u64),
        })
        .collect();
    Ok(read)
}

/// `GET /api/me` の答えから、この人がクロールを始めてよいか（`canSubmit`）を読む。
pub fn can_submit(json: &str) -> Result<bool, Unreadable> {
    serde_json::from_str::<Value>(json)
        .ok()
        .and_then(|body| body.get("canSubmit").and_then(Value::as_bool))
        .ok_or_else(|| Unreadable("me.canSubmit".to_owned()))
}

/// `POST /api/crawls` の答え（始めた 202・走っている 409）から、クロールの id の全体（`crawlId`）を読む。無ければ `None`。
pub fn crawl_id(json: &str) -> Option<String> {
    serde_json::from_str::<Value>(json)
        .ok()?
        .get("crawlId")?
        .as_str()
        .map(str::to_owned)
}

/// 断りの答えの本文から、人に見せる文を読む。capture-ledger が自分で書く答えは `error` に、Fastify が自分で返す答え
/// （schema の 400 など）は `message` に、言いたい事を持つ（読む順は、capture-workbench と同じ: `message` が先）。
/// 長い文は、200 字で切る。JSON でない・どちらも無ければ `None`。
pub fn error_text(json: &str) -> Option<String> {
    let body: Value = serde_json::from_str(json).ok()?;
    let said = body
        .get("message")
        .and_then(Value::as_str)
        .or_else(|| body.get("error").and_then(Value::as_str))?;
    Some(said.chars().take(200).collect())
}

/// `GET /api/crawls/{id}/links` の答え（`{"pages": [...], …}`）を読む。
///
/// 答えの `pages` は、ページの id の順に並び、親を、親のページの id で言う。ここで、画面の決まりの並び（親が子より前。
/// [`Page`]）に直す: 浅い順に並べ替え（同じ深さの中は、答えの順のまま）、親を、並べ替えた後の番号にする。親の id が
/// 答えに無い・自分より前に無いページは、親なしで返す（置き方 [`crate::ring`] が、起点の子として置く）。
///
/// 読むのは、ページの木と、木に無い辺（`cross`）。数のまとめ（`summary`）は、まだ読まない。
///
/// 起点が 2 つ以上のクロール（`seeds` が複数）では、深さ 0 のページが、頭にいくつも並ぶ（どれも親なし）。置き方
/// （[`crate::ring`]）は、それらをみな起点として、持ち場を分けて置く。
pub fn graph(json: &str) -> Result<Graph, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("links".to_owned()))?;
    let list = body
        .get("pages")
        .and_then(Value::as_array)
        .ok_or_else(|| Unreadable("links.pages".to_owned()))?;
    // (id, 親の id, ページ)。親の番号は、並べ替えた後に入れる。
    let mut read = list
        .iter()
        .enumerate()
        .map(|(at, item)| page(at, item))
        .collect::<Result<Vec<_>, _>>()?;
    read.sort_by_key(|(_, _, page)| page.depth);
    let index: HashMap<&str, usize> = read
        .iter()
        .enumerate()
        .map(|(at, (id, _, _))| (id.as_str(), at))
        .collect();
    let parents: Vec<Option<usize>> = read
        .iter()
        .enumerate()
        .map(|(at, (_, parent, _))| {
            parent
                .as_deref()
                .and_then(|parent| index.get(parent).copied())
                .filter(|parent| *parent < at)
        })
        .collect();
    // 木に無い辺（もう行が在るページへのリンク）。`[リンクの在ったページの id, 行き先のページの id]` を、並べ替えた後の
    // 番号の対にする。知らない id・自分への辺・重なった辺・親子の辺（木の辺と同じ対）は、落とす。親子の辺は、
    // 子から親へ戻るリンク（ナビなど）も落とすので、残る数は、答えの `cross` の数より少ない事が在る（画面の数の字が、
    // 「親子の間は除く」と言う）。
    let mut cross: Vec<(usize, usize)> = Vec::new();
    let pairs = body
        .get("cross")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    for pair in pairs.iter().take(CROSS_MAX) {
        let end = |at: usize| {
            pair.get(at)
                .and_then(|id| id_of(Some(id)))
                .and_then(|id| index.get(id.as_str()).copied())
        };
        let (Some(from), Some(to)) = (end(0), end(1)) else {
            continue;
        };
        let tree = parents[from] == Some(to) || parents[to] == Some(from);
        if from != to && !tree && !cross.contains(&(from, to)) {
            cross.push((from, to));
        }
    }
    let cross_truncated = body.get("crossTruncated").and_then(Value::as_bool) == Some(true)
        || pairs.len() > CROSS_MAX;
    let pages = read
        .iter()
        .zip(&parents)
        .map(|((_, _, page), parent)| Page {
            parent: *parent,
            ..page.clone()
        })
        .collect();
    Ok(Graph {
        pages,
        cross,
        cross_truncated,
    })
}

/// 木に無い辺を読む数の上限（capture-ledger の上限と同じ）。
pub const CROSS_MAX: usize = 2000;

/// リンクの構成の答えの、読めた物。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Graph {
    /// ページ（親が子より前）。
    pub pages: Vec<Page>,
    /// 木に無い辺（リンクの在ったページの番号と、行き先のページの番号）。答えの並びのまま。
    pub cross: Vec<(usize, usize)>,
    /// 木に無い辺が、上限で切られている。
    pub cross_truncated: bool,
}

/// リンクの構成の答えの、ページだけ（[`graph`] の `pages`）。
pub fn links(json: &str) -> Result<Vec<Page>, Unreadable> {
    graph(json).map(|graph| graph.pages)
}

/// ページ 1 枚を読む。答えは、(id, 親の id, ページ)。
fn page(at: usize, item: &Value) -> Result<(String, Option<String>, Page), Unreadable> {
    let missing = |name: &str| Unreadable(format!("links.pages[{at}].{name}"));
    let id = id_of(item.get("id")).ok_or_else(|| missing("id"))?;
    let parent = match item.get("parent") {
        None | Some(Value::Null) => None,
        Some(parent) => Some(id_of(Some(parent)).ok_or_else(|| missing("parent"))?),
    };
    let depth = item
        .get("depth")
        .and_then(Value::as_f64)
        .filter(|depth| depth.fract() == 0.0 && (0.0..=255.0).contains(depth))
        .map(|depth| depth as u8)
        .ok_or_else(|| missing("depth"))?;
    let url = item
        .get("url")
        .and_then(Value::as_str)
        .ok_or_else(|| missing("url"))?;
    let state = match item.get("state").and_then(Value::as_str) {
        Some("captured") => PageState::Captured,
        Some("failed") => PageState::Failed,
        Some("pending") => PageState::Pending,
        Some("skipped") => PageState::Skipped,
        _ => return Err(missing("state")),
    };
    let reason = item
        .get("reason")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let page = Page {
        path: without_scheme(url).to_owned(),
        key: id.clone(),
        parent: None,
        depth,
        state,
        reason,
    };
    Ok((id, parent, page))
}

/// ページの id（字か、整数）を、字にして返す。
fn id_of(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(id) => Some(id.clone()),
        Value::Number(id) if id.is_i64() || id.is_u64() => Some(id.to_string()),
        _ => None,
    }
}

/// URL から、scheme（`https://`）を除く。
fn without_scheme(url: &str) -> &str {
    url.split_once("://").map_or(url, |(_, rest)| rest)
}

/// 時刻（`2026-12-27T00:13:05.123Z`）を、一覧に出す形（`12-27 00:13Z`）にする。形が違えば、そのまま。
pub(crate) fn clock(stamp: &str) -> String {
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
                key: "5b0c0003-6a1e-4000-8000-000000000003".to_owned(),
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
                listing: Listing {
                    who: "alice".to_owned(),
                    org: "acme".to_owned(),
                    wacz: 3,
                    started_ms: Some(1_798_330_385_123),
                    finished_ms: None,
                    links_summed: true,
                    pack_rev: None,
                },
            }]
        );
        assert_eq!(crawls(r#"{"crawls":[]}"#).unwrap(), []);
        // 合本のバージョンは、合本の鍵が在る（書けたバージョンが在る）時だけ、持つ。
        let packed = |bundle: Value| {
            let mut one = item("succeeded", 3, 0, 5, 2);
            one["replayBundle"] = bundle;
            crawls(&serde_json::json!({ "crawls": [one] }).to_string()).unwrap()[0]
                .listing
                .pack_rev
        };
        assert_eq!(
            packed(serde_json::json!({ "key": "replay/a.json", "rev": 12 })),
            Some(12)
        );
        assert_eq!(packed(serde_json::json!({ "key": null, "rev": 12 })), None);
        assert_eq!(packed(serde_json::json!({ "key": "", "rev": 12 })), None);
        assert_eq!(packed(serde_json::json!({ "key": "k", "rev": 0 })), None);
        assert_eq!(packed(Value::Null), None);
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
                write_limit: Some(1_048_576),
            }
        );
        let off = r#"{"ok":true,"signIn":"off","signedIn":null}"#;
        assert_eq!(
            health(off).unwrap(),
            Health {
                sign_in: false,
                signed_in: None,
                write_limit: None,
            }
        );
        let nobody = r#"{"ok":true,"signIn":"on"}"#;
        assert_eq!(
            health(nobody).unwrap(),
            Health {
                sign_in: true,
                signed_in: None,
                write_limit: None,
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

    /// capture-ledger の答えの形の、作り物のページ 1 枚（画面が読まない欄も持つ）。
    fn link(id: &str, parent: Option<&str>, depth: u32, url: &str, state: &str) -> Value {
        serde_json::json!({
            "id": id,
            "parent": parent,
            "depth": depth,
            "url": url,
            "title": null,
            "state": state,
            "reason": null,
            "out": null,
            "in": null,
        })
    }

    fn graph(pages: &[Value]) -> String {
        serde_json::json!({
            "crawlId": "5b0c0003-6a1e-4000-8000-000000000003",
            "recorded": false,
            "summary": null,
            "pages": pages,
            "bundles": [],
            "hosts": [],
            "cross": [["p2", "p1"]],
            "crossTruncated": false,
        })
        .to_string()
    }

    #[test]
    fn リンクの構成を読み_親が子より前に並べ直す() {
        // 答えは id の順。子（p1）が、親（p3）と起点（p9）より前に在る。
        let mut skipped = link(
            "p4",
            Some("p9"),
            1,
            "https://example.com/private/",
            "skipped",
        );
        skipped["reason"] = serde_json::json!("robots");
        let read = links(&graph(&[
            link("p1", Some("p3"), 2, "https://example.com/a/b", "pending"),
            link("p3", Some("p9"), 1, "https://example.com/a/", "captured"),
            skipped,
            link("p5", Some("p9"), 1, "https://example.org/", "failed"),
            link("p9", None, 0, "https://example.com/", "captured"),
        ]))
        .unwrap();
        // 鍵は、ページの id（出す字ではない）。
        let page = |key: &str, path: &str, parent, depth, state, reason: Option<&str>| Page {
            path: path.to_owned(),
            key: key.to_owned(),
            parent,
            depth,
            state,
            reason: reason.map(str::to_owned),
        };
        assert_eq!(
            read,
            [
                page("p9", "example.com/", None, 0, PageState::Captured, None),
                page(
                    "p3",
                    "example.com/a/",
                    Some(0),
                    1,
                    PageState::Captured,
                    None
                ),
                page(
                    "p4",
                    "example.com/private/",
                    Some(0),
                    1,
                    PageState::Skipped,
                    Some("robots")
                ),
                page("p5", "example.org/", Some(0), 1, PageState::Failed, None),
                page(
                    "p1",
                    "example.com/a/b",
                    Some(1),
                    2,
                    PageState::Pending,
                    None
                ),
            ]
        );
        // 置き方の決まり（親は、自分より前）に合う。
        assert_eq!(
            crate::ring::parents(&read),
            read.iter().map(|page| page.parent).collect::<Vec<_>>()
        );
    }

    #[test]
    fn 木に無い辺を読む() {
        let mut body: Value = serde_json::from_str(&graph(&[
            link("p1", Some("p3"), 2, "https://example.com/a/b", "captured"),
            link("p3", Some("p9"), 1, "https://example.com/a/", "captured"),
            link("p5", Some("p9"), 1, "https://example.org/", "failed"),
            link("p9", None, 0, "https://example.com/", "captured"),
        ]))
        .unwrap();
        // 並べ替えた後の番号: p9 = 0・p3 = 1・p5 = 2・p1 = 3。
        body["cross"] = serde_json::json!([
            ["p1", "p5"],
            ["p5", "p1"],
            ["p1", "p5"],
            ["p1", "p1"],
            ["p3", "p9"],
            ["p9", "p3"],
            ["p1", "gone"],
            ["p1"],
            "p1",
            ["p5", "p9"],
        ]);
        let read = super::graph(&body.to_string()).unwrap();
        assert_eq!(read.pages.len(), 4);
        // 重なった辺・自分への辺・親子の辺（どちら向きも）・知らない id・形の違う物は、落とす。向きは、残す。
        assert_eq!(read.cross, [(3, 2), (2, 3)]);
        assert!(!read.cross_truncated);
        // p5 → p9 は、親子の辺（p5 の親が p9）なので、落ちている。
        assert_eq!(read.pages[2].parent, Some(0));
        // 切られた印を読む。`cross` が無い答えも、読める。
        body["crossTruncated"] = serde_json::json!(true);
        assert!(super::graph(&body.to_string()).unwrap().cross_truncated);
        body.as_object_mut().unwrap().remove("cross");
        assert_eq!(super::graph(&body.to_string()).unwrap().cross, []);
        // ページだけを読む道は、今までどおり。
        assert_eq!(links(&body.to_string()).unwrap(), read.pages);
    }

    #[test]
    fn 親が答えに無い_自分より前に無いページは_親なしで返す() {
        let read = links(&graph(&[
            link("a", None, 0, "https://example.com/", "captured"),
            // 親の id が、答えに無い。
            link("b", Some("gone"), 1, "https://example.com/b", "captured"),
            // 親が、自分と同じ深さで、自分より後ろに並ぶ。
            link("c", Some("d"), 1, "https://example.com/c", "captured"),
            link("d", Some("a"), 1, "https://example.com/d", "captured"),
            // 自分を親と言う。
            link("e", Some("e"), 2, "https://example.com/e", "captured"),
        ]))
        .unwrap();
        assert_eq!(
            read.iter().map(|page| page.parent).collect::<Vec<_>>(),
            [None, None, None, Some(0), None]
        );
        // id は、整数でも読む。
        let mut numbered = link("", None, 0, "https://example.com/", "captured");
        numbered["id"] = serde_json::json!(7);
        let mut child = link("", None, 1, "https://example.com/x", "captured");
        child["id"] = serde_json::json!(8);
        child["parent"] = serde_json::json!(7);
        let read = links(&graph(&[child, numbered])).unwrap();
        assert_eq!(read[1].parent, Some(0));
        assert_eq!(links(&graph(&[])).unwrap(), []);
    }

    #[test]
    fn リンクの構成を読めない時は_どの欄かを言う() {
        let good = || link("a", None, 0, "https://example.com/", "captured");
        let broken = |name: &str, value: Value| {
            let mut page = good();
            page[name] = value;
            links(&graph(&[good(), page]))
        };
        for (name, value) in [
            ("id", serde_json::json!(null)),
            ("id", serde_json::json!(1.5)),
            ("parent", serde_json::json!(true)),
            ("depth", serde_json::json!(-1)),
            ("depth", serde_json::json!(256)),
            ("depth", serde_json::json!("1")),
            ("url", serde_json::json!(null)),
            ("state", serde_json::json!("archived")),
            ("state", serde_json::json!(null)),
        ] {
            assert_eq!(
                broken(name, value.clone()),
                Err(Unreadable(format!("links.pages[1].{name}"))),
                "{name} = {value}"
            );
        }
        assert_eq!(links("<html>"), Err(Unreadable("links".to_owned())));
        assert_eq!(links("{}"), Err(Unreadable("links.pages".to_owned())));
        assert_eq!(
            links(r#"{"pages":{}}"#),
            Err(Unreadable("links.pages".to_owned()))
        );
    }

    #[test]
    fn 始めてよいかと_始めた答えと_断りの文を読む() {
        assert_eq!(
            can_submit(r#"{"subject":"alice","canSubmit":true}"#),
            Ok(true)
        );
        assert_eq!(can_submit(r#"{"canSubmit":false}"#), Ok(false));
        for json in ["{}", r#"{"canSubmit":"yes"}"#, "<html>"] {
            assert_eq!(
                can_submit(json),
                Err(Unreadable("me.canSubmit".to_owned())),
                "{json}"
            );
        }
        assert_eq!(
            crawl_id(r#"{"crawlId":"5b0c0003-6a1e-4000-8000-000000000003"}"#).as_deref(),
            Some("5b0c0003-6a1e-4000-8000-000000000003")
        );
        assert_eq!(crawl_id(r#"{"crawlId":7}"#), None);
        assert_eq!(crawl_id("<html>"), None);
        // 断りの文: message が先、無ければ error。
        assert_eq!(
            error_text(
                r#"{"error":"Bad Request","message":"body/seeds must NOT have fewer than 1 items"}"#
            )
            .as_deref(),
            Some("body/seeds must NOT have fewer than 1 items")
        );
        assert_eq!(
            error_text(r#"{"error":"seed is not allowed"}"#).as_deref(),
            Some("seed is not allowed")
        );
        assert_eq!(error_text(r#"{"error":7}"#), None);
        assert_eq!(error_text("<html>"), None);
        let long = serde_json::json!({ "error": "あ".repeat(500) }).to_string();
        assert_eq!(error_text(&long).unwrap().chars().count(), 200);
    }

    #[test]
    fn 時刻を_unix_のミリ秒にする() {
        for (stamp, want) in [
            ("1970-01-01T00:00:00Z", Some(0)),
            ("2026-12-27T00:13:05.123Z", Some(1_798_330_385_123)),
            ("2026-12-27T00:13:05Z", Some(1_798_330_385_000)),
            ("2026-12-27T00:13:05.1Z", Some(1_798_330_385_100)),
            ("2026-12-27T00:13:05.123456Z", Some(1_798_330_385_123)),
            // 時刻の帯。
            ("2026-12-27T09:13:05.123+09:00", Some(1_798_330_385_123)),
            ("2026-12-26T19:13:05.123-05:00", Some(1_798_330_385_123)),
            // うるう年の 2 月 29 日と、その次の日。
            ("2024-02-29T00:00:00Z", Some(1_709_164_800_000)),
            ("2024-03-01T00:00:00Z", Some(1_709_251_200_000)),
            // 読めない形。
            ("", None),
            ("yesterday", None),
            ("2026-12-27", None),
            ("2026-12-27T00:13:05", None),
            ("2026-13-27T00:13:05Z", None),
            ("2026-12-27T24:13:05Z", None),
            ("2026-12-27T00:13:05.Z", None),
            ("2026-12-27T00:13:05+0900", None),
            ("2026年12月27日T00:13:05Z", None),
        ] {
            assert_eq!(epoch_ms(stamp), want, "{stamp}");
        }
    }

    #[test]
    fn クロール_1_つの答えと_ページの表を読む() {
        let one = serde_json::json!({
            "crawlId": "5b0c0003-6a1e-4000-8000-000000000003",
            "seeds": ["https://example.com/", "https://example.org/"],
            "error": "the crawl could not start",
            "maxPages": 30,
            "rules": [{ "follow": "scope:site" }, { "skip": "prefix:https://example.com/private/" }, { "other": "x" }],
            "failures": [],
            "anUnknownField": 1,
        });
        assert_eq!(
            detail(&one.to_string()).unwrap(),
            Detail {
                error: Some("the crawl could not start".to_owned()),
                max_pages: Some(30),
                rules: vec![
                    ("follow".to_owned(), "scope:site".to_owned()),
                    (
                        "skip".to_owned(),
                        "prefix:https://example.com/private/".to_owned()
                    ),
                ],
                seeds: vec![
                    "https://example.com/".to_owned(),
                    "https://example.org/".to_owned()
                ],
                dispatch: None,
                scripts: Vec::new(),
                record_random: false,
            }
        );
        // 乱数を記録するクロールかは、真の時だけ（ほかの形は、記録しない方に読む）。
        for (said, want) in [
            ("true", true),
            ("false", false),
            ("\"true\"", false),
            ("1", false),
        ] {
            let answer = format!(r#"{{"crawlId":"c","recordRandom":{said}}}"#);
            assert_eq!(detail(&answer).unwrap().record_random, want, "{said}");
        }
        // 走らせた capture scripts: 登録済みの物は、身元だけ。このクロール専用の物は、名前と大きさ。
        let ran = serde_json::json!({ "crawlId": "c", "scripts": [
            { "id": "autoscroll", "version": 2, "phase": "behavior", "sha256": "ab12", "sites": ["shop.example.com"], "archive": "source", "alias": null },
            { "id": "inline-probe", "version": 1, "phase": "preload", "sha256": "cd34", "sites": [], "archive": "digest", "alias": "hidden-1",
              "inline": { "name": "probe", "phase": "preload", "bytes": 120 } },
            { "version": 3 },
        ] });
        let scripts = detail(&ran.to_string()).unwrap().scripts;
        assert_eq!(scripts.len(), 2);
        assert_eq!(
            (
                scripts[0].id.as_str(),
                scripts[0].version,
                scripts[0].hidden,
                &scripts[0].inline
            ),
            ("autoscroll", Some(2), false, &None)
        );
        assert_eq!(scripts[0].sites, ["shop.example.com"]);
        assert_eq!(
            (
                scripts[1].phase.as_str(),
                scripts[1].hidden,
                scripts[1].alias.as_deref(),
                &scripts[1].inline
            ),
            (
                "preload",
                true,
                Some("hidden-1"),
                &Some(("probe".to_owned(), 120))
            )
        );
        // 段を、Windmill に投げた様子: 1 回で受け取られた段には、何も言わない。送り直しは、その回数。諦めた段は、
        // 送った回数。
        let sent = |dispatch: Value| {
            detail(&serde_json::json!({ "crawlId": "a", "dispatch": dispatch }).to_string())
                .unwrap()
                .dispatch
                .as_ref()
                .and_then(resend)
        };
        assert_eq!(
            sent(
                serde_json::json!({ "depth": 2, "attempts": 1, "state": "accepted", "lastError": null })
            ),
            None
        );
        assert_eq!(
            sent(
                serde_json::json!({ "depth": 2, "attempts": 3, "state": "accepted", "lastError": null })
            ),
            Some(Resend {
                depth: 2,
                abandoned: false,
                count: 2,
                bad: false,
                error: None
            })
        );
        assert_eq!(
            sent(
                serde_json::json!({ "depth": 1, "attempts": 4, "state": "abandoned", "lastError": "503" })
            ),
            Some(Resend {
                depth: 1,
                abandoned: true,
                count: 4,
                bad: true,
                error: Some("503".to_owned())
            })
        );
        // 1 回目で、誤りだけが残っている段も、言う（送り直しは 0 回）。
        assert_eq!(
            sent(serde_json::json!({ "depth": 0, "attempts": 1, "state": "pending", "lastError": "timeout" }))
                .map(|resend| (resend.count, resend.abandoned, resend.error)),
            Some((0, false, Some("timeout".to_owned())))
        );
        // 1 つの WACZ に包んで落とす行き先。
        assert_eq!(
            pack_path("a-1", 12).as_deref(),
            Some("/api/crawls/a-1/replay-bundle/wacz?rev=12")
        );
        assert_eq!(pack_path("a.1", 12), None);
        assert_eq!(pack_path("a-1", 0), None);
        // 欄が無くても読む（一覧に無い欄は、みな、在れば出す物）。
        assert_eq!(detail(r#"{"crawlId":"a"}"#).unwrap(), Detail::default());
        assert_eq!(detail("{}"), Err(Unreadable("crawl.crawlId".to_owned())));
        assert_eq!(detail("<html>"), Err(Unreadable("crawl".to_owned())));

        let page = serde_json::json!({
            "pages": [
                {
                    "id": "41", "url": "https://example.com/", "depth": 0, "state": "captured", "reason": null,
                    "taskId": "t1", "archiveId": "5b0c0003-6a1e-4000-8000-00000000000a",
                    "capturedAt": "2026-12-27T00:13:05.123Z",
                    "logCounts": { "debug": 1, "info": 2, "warn": 3, "error": 4, "dropped": 0 },
                    "screenshot": null, "fidelity": { "state": "done", "verdict": "differs" },
                },
                {
                    "id": 42, "url": "https://example.com/private/", "depth": 1, "state": "skipped",
                    "reason": "robots", "archiveId": null, "capturedAt": null, "logCounts": null,
                },
                // アーカイブの id が、URL に組める形でない: 持たない。
                { "id": "43", "url": "https://example.com/x", "depth": 1, "state": "failed", "archiveId": "../x" },
            ],
            "next": "43",
        });
        let read = rows(&page.to_string()).unwrap();
        assert_eq!(read.next.as_deref(), Some("43"));
        assert_eq!(
            read.rows[0],
            Row {
                id: "41".to_owned(),
                url: "https://example.com/".to_owned(),
                depth: 0,
                state: PageState::Captured,
                reason: None,
                archive: Some("5b0c0003-6a1e-4000-8000-00000000000a".to_owned()),
                captured: Some("12-27 00:13Z".to_owned()),
                warnings: 3,
                errors: 4,
                traced: true,
                fidelity: Some(Fidelity::Differs),
            }
        );
        // 再生の確かめの欄が無い行（この機能を知らない capture-ledger）も、読める。
        assert!(read.rows[1].fidelity.is_none() && read.rows[2].fidelity.is_none());
        // 取り込みを頼んでいないページ（`taskId` が無い・null）は、経緯を持たない。
        assert!(!read.rows[1].traced && !read.rows[2].traced);
        assert_eq!(
            (
                read.rows[1].id.as_str(),
                read.rows[1].state,
                read.rows[1].reason.as_deref()
            ),
            ("42", PageState::Skipped, Some("robots"))
        );
        assert_eq!(read.rows[2].archive, None);
        // 続きの印は、数字だけ。違う形・null は、続き無し。
        for next in [
            serde_json::json!(null),
            serde_json::json!("a/b"),
            serde_json::json!(""),
            serde_json::json!(7),
        ] {
            let body = serde_json::json!({ "pages": [], "next": next });
            assert_eq!(rows(&body.to_string()).unwrap(), Rows::default(), "{next}");
        }
        // 読めない欄は、どの欄かを言う。
        assert_eq!(rows("{}"), Err(Unreadable("pages.pages".to_owned())));
        assert_eq!(
            rows(
                r#"{"pages":[{"id":"1","url":"https://example.com/","depth":0,"state":"archived"}]}"#
            ),
            Err(Unreadable("pages.pages[0].state".to_owned()))
        );
    }

    #[test]
    fn 起点と規則の確かめの答えを読む() {
        let answer = serde_json::json!({
            "ok": false,
            "seeds": [
                { "url": "https://example.com/", "valid": true, "site": "example.com", "followed": true },
                { "url": "https://www.example.com/a", "valid": true, "site": "example.com", "followed": true },
                { "url": "https://example.org/", "valid": true, "site": "example.org", "followed": false },
                { "url": "not a url", "valid": false },
            ],
            "rules": [{ "rule": 0, "action": "follow", "kind": "scope", "pattern": "same-site" }],
        });
        assert_eq!(
            checked(&answer.to_string()).unwrap(),
            Checked {
                ok: false,
                unreadable: vec!["not a url".to_owned()],
                unfollowed: vec!["https://example.org/".to_owned()],
                sites: vec!["example.com".to_owned(), "example.org".to_owned()],
                rules: vec![RuleCheck {
                    kind: "scope".to_owned(),
                    covered_by: None,
                }],
            }
        );
        // 行ごとの印: 読めない・覆われている・読めた種類。答えの規則の数が、表と違えば、出さない。
        let answer = serde_json::json!({
            "ok": false, "seeds": [],
            "rules": [
                { "rule": 1, "action": "follow", "kind": "scope", "pattern": "same-site" },
                { "rule": 2, "action": "skip", "kind": "domain", "pattern": "example.com", "coveredBy": 1 },
                { "rule": 3, "action": "capture", "kind": "invalid", "pattern": "Bad Host", "coveredBy": 1 },
                { "rule": 4, "action": "capture", "pattern": "x" },
            ],
        });
        let read = checked(&answer.to_string()).unwrap();
        assert_eq!(
            marks(Some(&read), 4),
            [
                Mark::Kind("scope".to_owned()),
                Mark::Covered(1),
                Mark::Invalid,
                Mark::Kind("?".to_owned()),
            ]
        );
        assert!(Mark::Covered(1).bad() && Mark::Invalid.bad());
        assert!(!Mark::Kind("scope".to_owned()).bad() && !Mark::None.bad());
        assert_eq!(marks(Some(&read), 3), vec![Mark::None; 3]);
        assert_eq!(marks(None, 2), vec![Mark::None; 2]);
        assert_eq!(marks(None, 0), []);
        assert_eq!(
            checked(r#"{"ok":true,"seeds":[],"rules":[]}"#).unwrap(),
            Checked {
                ok: true,
                ..Checked::default()
            }
        );
        for (json, field) in [
            ("<html>", "check"),
            (r#"{"seeds":[]}"#, "check.ok"),
            (r#"{"ok":true}"#, "check.seeds"),
            (
                r#"{"ok":true,"seeds":[{"valid":true}]}"#,
                "check.seeds[0].url",
            ),
            (
                r#"{"ok":true,"seeds":[{"url":"x"}]}"#,
                "check.seeds[0].valid",
            ),
        ] {
            assert_eq!(checked(json), Err(Unreadable(field.to_owned())), "{json}");
        }
    }
}
