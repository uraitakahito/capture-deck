//! 作り物のデータ。画面が、起きた時に、中身の形を見せるために出す。サインインの設定が無ければ、そのまま使う。
//!
//! 本物のクロールではない。host は example の物で、数は、ここで作ったページの並びから数える（画面の数どうしが合う）。
//! サインインしていて、capture-ledger のクロールの一覧を読めたら、本物に替える（読めるまでは、ここの物を出す）。
//!
//! 表だけが持つ画面のうち、後から足した物（検索・例外・定期実行・リンクの構成・変化・URL の履歴・Capture scripts）は、サインインの設定が無い時に、ここの作り物の答え（[`answer`]）を、
//! capture-ledger の答えと同じ読み方で読む。
use crate::archives::query_value;
use crate::crawl::{Crawl, CrawlState, Page, PageState, Tally};

/// 決まった並びの数を出す（線形合同法）。同じ種からは、いつも同じ並びが出る。
struct Dice(u32);

impl Dice {
    /// 0 以上 `below` 未満の数。
    fn roll(&mut self, below: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) % below
    }
}

/// 起点の下の節の名。
const SECTIONS: [&str; 7] = [
    "world", "tech", "economy", "politics", "culture", "sports", "archive",
];

/// 走っているクロール（[`crawls`] の頭）のページの並び。親が子より前。
///
/// 深さ 0（起点）と 1 は済み、深さ 2 は途中、深さ 3 は待ち。取れなかったページが 3 つ在る。
pub fn pages() -> Vec<Page> {
    let mut dice = Dice(607);
    let mut pages = vec![Page {
        path: "/".to_owned(),
        key: "/".to_owned(),
        parent: None,
        depth: 0,
        state: PageState::Captured,
        reason: None,
    }];
    // 取れなかったページ（深さ 2 の、何番目か）と、その訳。
    let failures = [(4, "503"), (11, "timeout"), (16, "robots")];
    let mut second = 0;
    for section in SECTIONS {
        let top = pages.len();
        pages.push(Page {
            path: format!("/{section}/"),
            key: format!("/{section}/"),
            parent: Some(0),
            depth: 1,
            state: PageState::Captured,
            reason: None,
        });
        for child in 0..4 + dice.roll(5) {
            let middle = pages.len();
            let reason = failures
                .iter()
                .find(|(at, _)| *at == second)
                .map(|(_, reason)| (*reason).to_owned());
            // 深さ 2 は、前から 6 割ほどが済んでいる。
            let state = match reason {
                Some(_) => PageState::Failed,
                None if second < 24 => PageState::Captured,
                None => PageState::Pending,
            };
            second += 1;
            pages.push(Page {
                path: format!("/{section}/{child:02}/"),
                key: format!("/{section}/{child:02}/"),
                parent: Some(top),
                depth: 2,
                state,
                reason,
            });
            if state != PageState::Captured {
                continue;
            }
            for leaf in 0..1 + dice.roll(5) {
                pages.push(Page {
                    path: format!("/{section}/{child:02}/{leaf:02}.html"),
                    key: format!("/{section}/{child:02}/{leaf:02}.html"),
                    parent: Some(middle),
                    depth: 3,
                    state: PageState::Pending,
                    reason: None,
                });
            }
        }
    }
    pages
}

/// [`many`] が作るページの数の上限。
pub const MANY_MAX: usize = 5000;

/// 数の多い、作り物のページの並び（`count` 枚。[`MANY_MAX`] まで）。親が子より前で、浅い順。
///
/// ページが多い時の、描きの速さと読みやすさを見るための物。起点から、取れたページの下に 2〜7 枚ずつ、浅い方から
/// 順に足していく。およそ 7 割が取れた・2 割強が待ち・残りが、取れなかった・取らない。同じ数には、いつも同じ並びを返す。
///
/// 取れたページの初めの子は、いつも取れたページにする（いちばん深い所に、子を持てるページが、いつも 1 枚は在る。
/// だから、どの数を頼んでも、その数だけ返す）。
pub fn many(count: usize) -> Vec<Page> {
    let count = count.clamp(1, MANY_MAX);
    let mut dice = Dice(607);
    let mut pages = vec![Page {
        path: "/".to_owned(),
        key: "/".to_owned(),
        parent: None,
        depth: 0,
        state: PageState::Captured,
        reason: None,
    }];
    let mut parent = 0;
    while pages.len() < count && parent < pages.len() {
        // 子を持つのは、取れたページだけ。
        if pages[parent].state == PageState::Captured {
            let depth = pages[parent].depth.saturating_add(1);
            for child in 0..2 + dice.roll(6) {
                if pages.len() == count {
                    break;
                }
                let (state, reason) = match dice.roll(100) {
                    _ if child == 0 => (PageState::Captured, None),
                    0..70 => (PageState::Captured, None),
                    70..94 => (PageState::Pending, None),
                    94..97 => (PageState::Failed, Some("503".to_owned())),
                    _ => (PageState::Skipped, Some("robots".to_owned())),
                };
                pages.push(Page {
                    path: format!("/p/{:04}", pages.len()),
                    key: format!("/p/{:04}", pages.len()),
                    parent: Some(parent),
                    depth,
                    state,
                    reason,
                });
            }
        }
        parent += 1;
    }
    pages
}

/// クロールの一覧（新しい順）。頭が、走っているクロール（ページは [`pages`]）。
pub fn crawls() -> Vec<Crawl> {
    let tally = Tally::of(&pages());
    let done = |id: &str, origin: &str, state, captured, failed, links, started: &str| {
        // 辿らなかったクロール（起点の 1 枚だけ・1 枚も取れなかった）の深さは 0。
        let depth = match state {
            CrawlState::SinglePage | CrawlState::Failed => 0,
            _ => 2,
        };
        Crawl {
            key: id.to_owned(),
            id: id.to_owned(),
            origin: origin.to_owned(),
            state,
            depth,
            max_depth: depth,
            captured,
            failed,
            pending: 0,
            links,
            started: started.to_owned(),
            listing: Default::default(),
        }
    };
    vec![
        Crawl {
            key: "7c1e0a42".to_owned(),
            id: "7c1e0a42".to_owned(),
            origin: "news.example.jp/".to_owned(),
            state: CrawlState::Running,
            depth: 2,
            max_depth: 3,
            captured: tally.captured,
            failed: tally.failed,
            pending: tally.pending,
            links: 1204,
            started: "05:41:07".to_owned(),
            listing: Default::default(),
        },
        done(
            "7c1e09f1",
            "docs.example.org/guide/",
            CrawlState::Completed,
            64,
            0,
            312,
            "05:02:33",
        ),
        done(
            "7c1e09b8",
            "shop.example.com/",
            CrawlState::CompletedWithFailures,
            197,
            3,
            2881,
            "04:00:00",
        ),
        done(
            "7c1e0977",
            "blog.example.net/2026/12/",
            CrawlState::SinglePage,
            1,
            0,
            0,
            "03:18:45",
        ),
        done(
            "7c1e0931",
            "city.example.org/",
            CrawlState::Failed,
            0,
            1,
            0,
            "02:47:12",
        ),
        done(
            "7c1e08e0",
            "lab.example.jp/papers/",
            CrawlState::Completed,
            41,
            0,
            207,
            "01:30:09",
        ),
        done(
            "7c1e0862",
            "wiki.example.org/Main",
            CrawlState::Completed,
            200,
            0,
            5430,
            "12-26 22:05",
        ),
        done(
            "7c1e0811",
            "museum.example.jp/",
            CrawlState::Completed,
            88,
            0,
            940,
            "12-26 20:40",
        ),
    ]
}

/// 作り物の、木に無い辺（もう在るページへのリンク）。決まった順で、ページの数のおよそ 1/9。親子の対は、入れない。
pub fn cross(pages: &[Page]) -> Vec<(usize, usize)> {
    let count = pages.len();
    (5..count)
        .step_by(9)
        .filter_map(|from| {
            let to = (from * 7 + 3) % count;
            let tree = pages[from].parent == Some(to) || pages[to].parent == Some(from);
            (from != to && !tree).then_some((from, to))
        })
        .take(400)
        .collect()
}

/// 作り物の答え: サインインの設定が無い時に、表だけが持つ画面が、capture-ledger の代わりに読む物。`target` は、
/// 訊く行き先（path と `?…`）。その行き先の作り物が無ければ、`None`。
///
/// 形は、capture-ledger の答えと同じ（画面は、本物と同じ読み方で読む）。中身は、ここで作った物で、host は example の物。
pub fn answer(target: &str) -> Option<String> {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    match path {
        "/api/search" => Some(search_answer(&query_value(query, "q")?)),
        "/api/robots-exemptions" => Some(exemptions_answer()),
        "/api/me" => Some(me_answer()),
        "/api/schedules" => Some(schedules_answer()),
        "/api/changes" => Some(changes_answer()),
        "/api/history" => Some(history_answer(&query_value(query, "url")?)),
        "/api/capture-scripts" => Some(scripts_answer()),
        "/api/host-types" => Some(script_doc(None, 7, HOST_TYPES)),
        "/api/archives" => Some(archives_answer(query)),
        "/api/fidelity/status" => Some(fidelity_status()),
        _ => links_answer(path)
            .or_else(|| script_answer(path))
            .or_else(|| change_answer(path))
            .or_else(|| wacz_answer(path, query))
            .or_else(|| trace_answer(path))
            .or_else(|| archive_answer(path))
            .or_else(|| pair_answer(path, &query_value(query, "since")?)),
    }
}

/// 作り物の capture scripts（id・既定で走るバージョン・対象サイト・既定の顔ぶれに入るか・バージョンの数）。
const SCRIPTS: [(&str, u32, &[&str], bool); 3] = [
    ("autoscroll", 2, &[], true),
    ("consent-banner", 1, &["shop.example.com"], true),
    ("lazy-media", 3, &[], false),
];

/// 作り物の、受け皿の型の本文。
const HOST_TYPES: &str = "// 作り物の host.d.ts（受け皿 __bh の型）\ninterface Host {\n  report(message: string): void;\n  sleep(ms: number): Promise<void>;\n}\ndeclare const __bh: Host;\n";

/// 作り物の、capture script の本文（`id` の `version` のバージョン）。
fn script_source(id: &str, version: u32) -> String {
    format!(
        "// 作り物の capture script: {id} v{version}\nexport const meta = {{ id: \"{id}\" }};\n\nexport default async function run(): Promise<void> {{\n  // ページの下まで、少しずつ進む。\n  for (let step = 0; step < 10; step += 1) {{\n    window.scrollBy(0, 400);\n    await __bh.sleep(200);\n  }}\n  __bh.report(\"{id}: done\");\n}}\n"
    )
}

/// 作り物の、1 つのバージョンの答え（`id` が無ければ、受け皿の型）。
fn script_doc(id: Option<(&str, &[&str], bool)>, version: u32, source: &str) -> String {
    let mut body = serde_json::json!({
        "version": version,
        "sha256": format!("{version:02x}c9956819ffea{:052x}", source.len()),
        "bytes": source.len(),
        "createdAt": "2026-10-14T03:00:00.000Z",
        "source": source,
    });
    if let Some((id, sites, enabled)) = id {
        body["id"] = serde_json::json!(id);
        body["phase"] = serde_json::json!("behavior");
        body["sites"] = serde_json::json!(sites);
        // 作り物の宣言: 既定では走らない 1 本だけが、変数を 1 つ持つ（選ぶと、「クロールごとの値」に欄が出る）。
        body["params"] = if enabled {
            serde_json::json!([])
        } else {
            serde_json::json!([{ "name": "selector", "kind": "variable", "required": false,
                "summary": "読み込みを待つ画像の selector（作り物の説明）" }])
        };
        body["archive"] = serde_json::json!("source");
        body["enabled"] = serde_json::json!(enabled);
        body["options"] = serde_json::json!({});
    }
    body.to_string()
}

/// 作り物の、capture scripts の一覧（`/api/capture-scripts`）。
fn scripts_answer() -> String {
    let scripts: Vec<serde_json::Value> = SCRIPTS
        .iter()
        .map(|(id, version, sites, enabled)| {
            let doc: serde_json::Value = serde_json::from_str(&script_doc(
                Some((id, sites, *enabled)),
                *version,
                &script_source(id, *version),
            ))
            .unwrap_or_default();
            serde_json::json!({
                "id": id, "version": version, "phase": "behavior", "sha256": doc["sha256"],
                "sites": sites, "params": doc["params"], "archive": "source", "enabled": enabled, "category": null,
            })
        })
        .collect();
    serde_json::json!({ "scripts": scripts }).to_string()
}

/// 作り物の、バージョンの一覧（`/api/capture-scripts/<id>/versions`）と、1 つのバージョン（`…/versions/<バージョン>`）。バージョンは、1 から、一覧の
/// バージョンまで（既定の顔ぶれに入るのは、一覧のバージョンだけ）。
fn script_answer(path: &str) -> Option<String> {
    let rest = path.strip_prefix("/api/capture-scripts/")?;
    let (id, tail) = rest.split_once("/versions")?;
    let (id, newest, sites, enabled) = SCRIPTS.iter().find(|(known, ..)| *known == id)?;
    if tail.is_empty() {
        let versions: Vec<serde_json::Value> = (1..=*newest)
            .rev()
            .map(|version| {
                let doc: serde_json::Value = serde_json::from_str(&script_doc(
                    Some((id, sites, *enabled && version == *newest)),
                    version,
                    &script_source(id, version),
                ))
                .unwrap_or_default();
                serde_json::json!({
                    "version": version, "phase": "behavior", "sha256": doc["sha256"], "sites": sites,
                    "params": [], "archive": "source", "enabled": *enabled && version == *newest,
                    "bytes": doc["bytes"], "createdAt": doc["createdAt"],
                })
            })
            .collect();
        return Some(serde_json::json!({ "id": id, "versions": versions }).to_string());
    }
    let version: u32 = tail.strip_prefix('/')?.parse().ok()?;
    (1..=*newest).contains(&version).then(|| {
        script_doc(
            Some((id, sites, *enabled && version == *newest)),
            version,
            &script_source(id, version),
        )
    })
}

/// 作り物の、同じ URL の取り込み（新しい順に 4 本）の、文字の digest。3 本目で、文字が変わっている。4 本目は、
/// 比べられない（方針で、文字を伏せた）。
const HISTORY_TEXTS: [Option<&str>; 4] = [Some("b"), Some("b"), Some("a"), None];

/// 作り物の、URL の履歴（`/api/history?url=`）。どの URL にも、同じ 4 本を返す。続きは、無い。
fn history_answer(url: &str) -> String {
    let rows: Vec<serde_json::Value> = HISTORY_TEXTS
        .iter()
        .enumerate()
        .map(|(at, text)| {
            serde_json::json!({
                "id": id(321 + at),
                "capturedAt": format!("2026-12-{:02}T19:03:20.000Z", 29 - at),
                "objectKey": format!("sample/history-{at}.wacz"),
                "crawlId": id(103 - at.min(3)),
                "origin": if at == 2 {
                    serde_json::json!({ "kind": "manual", "scheduleId": null, "scheduleName": null })
                } else {
                    serde_json::json!({ "kind": "schedule", "scheduleId": id(201), "scheduleName": "news.example.jp（毎日）" })
                },
                "recipeSha256": if at < 2 { "recipe-2" } else { "recipe-1" },
                "browserhiveVersion": if at == 0 { "35.1.2" } else { "35.1.1" },
                "text": text.map(|sha| serde_json::json!({ "stage": null, "sha256": sha, "chars": 1200 })),
                "notComparable": text.is_none().then_some("withheld"),
            })
        })
        .collect();
    serde_json::json!({ "url": url, "archives": rows, "next": null }).to_string()
}

/// 作り物の、2 本の差分（`/api/archives/<今>/changes?since=<前>`）。[`history_answer`] の行どうしだけ。
fn pair_answer(path: &str, since: &str) -> Option<String> {
    let after = path
        .strip_prefix("/api/archives/")?
        .strip_suffix("/changes")?;
    let at = |wanted: &str| (0..HISTORY_TEXTS.len()).find(|at| id(321 + at) == wanted);
    let (after_at, before_at) = (at(after)?, at(since)?);
    let (now, was) = (HISTORY_TEXTS[after_at]?, HISTORY_TEXTS[before_at]?);
    let same = now == was;
    let archive = |at: usize| {
        serde_json::json!({
            "archiveId": id(321 + at), "objectKey": format!("sample/history-{at}.wacz"),
            "sourceUrl": "https://news.example.jp/", "capturedAt": format!("2026-12-{:02}T19:03:20.000Z", 29 - at),
            "browserhiveVersion": if at == 0 { "35.1.2" } else { "35.1.1" },
        })
    };
    Some(
        serde_json::json!({
            "url": "https://news.example.jp/",
            "state": if same { "same" } else { "diffed" },
            "reason": null,
            "sameBy": same.then_some("digest"),
            "added": if same { 0 } else { 2 },
            "removed": if same { 0 } else { 1 },
            "hunks": if same {
                serde_json::json!([])
            } else {
                serde_json::json!([[" 作り物のニュース", "-きのうの見出し", "+きょうの見出し", "+速報: 作り物の出来事"]])
            },
            "recipeDiffers": (after_at < 2) != (before_at < 2),
            "stageDiffers": false,
            "before": archive(before_at),
            "after": archive(after_at),
            "summary": null,
            "significance": null,
            "headline": null,
            "quotes": [],
        })
        .to_string(),
    )
}

/// 作り物の、変化の一覧の 1 行（回 `n`。`day` は、12 月の日）。
fn change_run(
    n: usize,
    day: u32,
    state: &str,
    changed: u32,
    significance: Option<&str>,
) -> serde_json::Value {
    serde_json::json!({
        "crawlId": id(100 + n),
        "scheduleId": id(201),
        "scheduleName": "news.example.jp（毎日）",
        "startedAt": format!("2026-12-{day:02}T19:0{n}:10.000Z"),
        "scheduledFor": format!("2026-12-{day:02}T19:00:00.000Z"),
        "prev": { "crawlId": id(99 + n), "startedAt": format!("2026-12-{:02}T19:00:10.000Z", day - 1), "scheduledFor": null },
        "state": state,
        "pagesCompared": 40,
        "pagesChanged": changed,
        "significance": significance,
        "headline": significance.map(|_| "作り物の要約の 1 行（Claude の読みで、証拠ではない）"),
        "error": null,
        "restricted": false,
    })
}

/// 作り物の、変化の一覧（新しい順に 3 回: 要約つき・変化なし・要約なしの差分）。
fn changes_answer() -> String {
    serde_json::json!({ "runs": [
        change_run(3, 29, "summarized", 3, Some("content")),
        change_run(2, 28, "unchanged", 0, None),
        change_run(1, 27, "diffed", 2, None),
    ] })
    .to_string()
}

/// 作り物の、回 1 本の変化（`/api/crawls/<id>/changes`）。在るのは、[`changes_answer`] の頭の回だけ。
fn change_answer(path: &str) -> Option<String> {
    let crawl = id(103);
    if path != format!("/api/crawls/{crawl}/changes") {
        return None;
    }
    let archive = |n: usize, version: &str| {
        serde_json::json!({
            "archiveId": id(300 + n), "objectKey": format!("sample/{n}.wacz"),
            "sourceUrl": "https://news.example.jp/", "capturedAt": "2026-12-29T19:03:20.000Z",
            "browserhiveVersion": version,
        })
    };
    let page = |n: usize,
                path: &str,
                significance: Option<&str>,
                hunks: serde_json::Value,
                quotes: serde_json::Value| {
        serde_json::json!({
            "url": format!("https://news.example.jp{path}"), "stage": null, "state": "diffed",
            "added": 2, "removed": 1, "hunks": hunks,
            "significance": significance,
            "headline": significance.map(|_| "見出しが差し替わった（作り物の 1 行）"),
            "quotes": quotes,
            "before": archive(n, "35.1.1"), "after": archive(n + 10, "35.1.2"),
        })
    };
    let mut body = change_run(3, 29, "summarized", 3, Some("content"));
    body["summary"] =
        serde_json::json!({ "model": "claude-sample", "promptVersion": 3, "usd": 0.0123 });
    body["pages"] = serde_json::json!([
        page(
            1,
            "/",
            Some("content"),
            serde_json::json!([
                [
                    " 作り物のニュース",
                    "-きのうの見出し",
                    "+きょうの見出し",
                    "+速報: 作り物の出来事"
                ],
                [" フッター", "-© 2026", "+© 2026 news.example.jp"]
            ]),
            serde_json::json!([{ "text": "きょうの見出し", "verified": true }, { "text": "差分に無い字", "verified": false }])
        ),
        page(
            2,
            "/world/",
            Some("minor"),
            serde_json::json!([[" 世界", "-12 件", "+13 件", "+新しい記事の題"]]),
            serde_json::json!([{ "text": "13 件", "verified": true }])
        ),
        page(
            3,
            "/tech/",
            None,
            serde_json::json!([[" 技術", "-古い行", "+新しい行", "+もう 1 行"]]),
            serde_json::json!([])
        ),
    ]);
    body["unchanged"] = serde_json::json!([
        { "url": "https://news.example.jp/about", "stage": null, "before": archive(4, "35.1.2"), "after": archive(14, "35.1.2") },
    ]);
    Some(body.to_string())
}

/// 作り物の、リンクの構成の答え（`/api/crawls/<id>/links` と、`…/links/<ページ>`）。在るのは、走っているクロール
/// （[`crawls`] の頭）の物だけ。ページの id は、[`pages`] の並びの番号に 1 を足した数。
fn links_answer(path: &str) -> Option<String> {
    let head = crawls().into_iter().next()?;
    let rest = path
        .strip_prefix("/api/crawls/")?
        .strip_prefix(head.key.as_str())?
        .strip_prefix("/links")?;
    let pages = pages();
    let host = "https://news.example.jp";
    let id = |at: usize| (at + 1).to_string();
    let cross = cross(&pages);
    // 規則で落とした URL のホストと、その数。
    let hosts = [
        ("ads.example.net", 14),
        ("cdn.example.org", 6),
        ("social.example.com", 3),
    ];
    if rest.is_empty() {
        let tally = Tally::of(&pages);
        let state = |state: PageState| match state {
            PageState::Captured => "captured",
            PageState::Failed => "failed",
            PageState::Pending => "pending",
            PageState::Skipped => "skipped",
        };
        let list: Vec<serde_json::Value> = pages
            .iter()
            .enumerate()
            .map(|(at, page)| {
                serde_json::json!({
                    "id": id(at),
                    "parent": page.parent.map(id),
                    "depth": page.depth,
                    "url": format!("{host}{}", page.path),
                    "title": null,
                    "state": state(page.state),
                    "reason": page.reason,
                })
            })
            .collect();
        return Some(
            serde_json::json!({
                "crawlId": head.key,
                "recorded": true,
                // 起点は、数えない。
                "summary": {
                    "captured": tally.captured.saturating_sub(1),
                    "failed": tally.failed,
                    "skipped": tally.skipped,
                    "pending": tally.pending,
                    "maxPages": 0, "maxDepth": 0, "closed": 0,
                    "skip": hosts.iter().map(|(_, urls)| urls).sum::<u32>(),
                    "hosts": hosts.len(),
                    "nofollow": 9,
                },
                "pages": list,
                "bundles": [],
                "hosts": hosts
                    .iter()
                    .map(|(hostname, urls)| serde_json::json!({ "hostname": hostname, "urls": urls }))
                    .collect::<Vec<_>>(),
                "cross": cross.iter().map(|(from, to)| [id(*from), id(*to)]).collect::<Vec<_>>(),
                "crossTruncated": false,
            })
            .to_string(),
        );
    }
    // 1 ページの、出入りのリンク: 子へは「次の段に入れた」、木に無い辺は「もう行がある」。起点には、規則で落とした
    // リンクと、nofollow のリンクも在る。
    let at = rest
        .strip_prefix('/')?
        .parse::<usize>()
        .ok()?
        .checked_sub(1)
        .filter(|at| *at < pages.len())?;
    let url = |at: usize| format!("{host}{}", pages[at].path);
    let mut out: Vec<serde_json::Value> = Vec::new();
    let mut push = |outcome: &str, to: Option<usize>, url: String| {
        out.push(serde_json::json!({
            "seq": out.len(), "url": url, "text": format!("作り物のリンク {}", out.len() + 1),
            "rule": if outcome == "nofollow" { None } else { Some(1) },
            "outcome": outcome, "to": to.map(id),
        }));
    };
    for (kid, page) in pages.iter().enumerate() {
        if page.parent == Some(at) {
            push("followed", Some(kid), url(kid));
        }
    }
    for (from, to) in &cross {
        if *from == at {
            push("known", Some(*to), url(*to));
        }
    }
    if at == 0 {
        for (hostname, _) in hosts {
            push("skip", None, format!("https://{hostname}/"));
        }
        push("nofollow", None, format!("{host}/login"));
    }
    let mut ins: Vec<serde_json::Value> = Vec::new();
    if let Some(parent) = pages[at].parent {
        ins.push(serde_json::json!({ "from": id(parent), "text": "作り物のリンク" }));
    }
    for (from, to) in &cross {
        if *to == at {
            ins.push(serde_json::json!({ "from": id(*from), "text": "作り物のリンク" }));
        }
    }
    Some(serde_json::json!({ "out": out, "in": ins }).to_string())
}

/// 作り物のアーカイブ 1 つの、確かめの結果。
struct Replay {
    url: &'static str,
    state: &'static str,
    verdict: Option<&'static str>,
    reason: Option<&'static str>,
    pictures: &'static [&'static str],
}

/// 作り物のアーカイブ（5 つの印を、1 つずつ）。
const REPLAYS: [Replay; 5] = [
    Replay {
        url: "https://news.example.jp/",
        state: "done",
        verdict: Some("differs"),
        reason: Some("pixels"),
        pictures: &["capture", "replay", "diff"],
    },
    Replay {
        url: "https://news.example.jp/about",
        state: "done",
        verdict: Some("same"),
        reason: None,
        pictures: &["capture", "replay"],
    },
    Replay {
        url: "https://shop.example.com/",
        state: "done",
        verdict: Some("undetermined"),
        reason: Some("too-little-compared"),
        pictures: &["capture", "replay"],
    },
    Replay {
        url: "https://shop.example.com/cart",
        state: "waiting",
        verdict: None,
        reason: None,
        pictures: &[],
    },
    Replay {
        url: "https://docs.example.org/",
        state: "failed",
        verdict: None,
        reason: None,
        pictures: &[],
    },
];

/// 作り物のアーカイブの id（`at` 番目）。試行の id は、その 100 後ろ。
fn replay_id(at: usize) -> String {
    id(401 + at)
}

/// 作り物のアーカイブ 1 つ（一覧の行・1 つの答えの、中身）。
fn archive_row(at: usize) -> serde_json::Value {
    let Replay {
        url,
        state,
        verdict,
        ..
    } = REPLAYS[at];
    serde_json::json!({
        "id": replay_id(at),
        "taskId": format!("sample-{at}"),
        "sourceUrl": url,
        "labels": ["sample"],
        "waczComplete": true,
        "capturedAt": format!("2026-12-29T19:0{}:20.000Z", 5 - at),
        "objectKey": format!("sample/archive-{at}.wacz"),
        "screenshot": null,
        "fidelity": { "state": state, "verdict": verdict },
    })
}

/// 作り物の、アーカイブの一覧（`/api/archives`）。条件が在れば、絞る。続きは、無い。
fn archives_answer(query: &str) -> String {
    let wanted = |name: &str| query_value(query, name).unwrap_or_default();
    let (url, since, until) = (wanted("url"), wanted("since"), wanted("until"));
    // 作り物は、全て、完全な物。
    let complete = matches!(wanted("complete").as_str(), "" | "yes");
    let rows: Vec<_> = (0..REPLAYS.len())
        .map(archive_row)
        .filter(|row| {
            let text = |name: &str| row[name].as_str().unwrap_or_default().to_owned();
            // 時刻は、同じ形（UTC の ISO）の字なので、字のまま比べられる。
            let at = text("capturedAt");
            complete
                && text("sourceUrl").contains(&url)
                && at >= since
                && (until.is_empty() || at < until)
        })
        .collect();
    serde_json::json!({ "archives": rows, "next": null }).to_string()
}

/// 作り物の、アーカイブ 1 つと、その確かめの詳細（`/api/archives/<id>`・`/api/archives/<id>/fidelity`）。
fn archive_answer(path: &str) -> Option<String> {
    let rest = path.strip_prefix("/api/archives/")?;
    let (archive, detail) = match rest.strip_suffix("/fidelity") {
        Some(archive) => (archive, true),
        None => (rest, false),
    };
    let at = (0..REPLAYS.len()).find(|at| replay_id(*at) == archive)?;
    if !detail {
        return Some(serde_json::json!({ "archive": archive_row(at) }).to_string());
    }
    let Replay {
        state,
        verdict,
        reason,
        pictures,
        ..
    } = REPLAYS[at];
    let done = state == "done";
    let differs = verdict == Some("differs");
    let failed: &[serde_json::Value] = &[
        serde_json::json!({ "status": 404, "url": "https://cdn.example.jp/hero.jpg", "recordedStatus": 200 }),
        serde_json::json!({ "status": 404, "url": "https://ads.example.net/pixel" }),
    ];
    let failed = if differs { failed } else { &[] };
    Some(
        serde_json::json!({ "fidelity": {
            "current": true,
            "version": { "viewer": "v0.8.0", "judge": 1 },
            "state": state,
            "attemptId": done.then(|| id(501 + at)),
            "attempts": if state == "failed" { 3 } else { 0 },
            "error": (state == "failed").then_some("timeout"),
            "verdict": verdict,
            "reason": reason,
            "differentPixels": done.then_some(if differs { 408_000 } else { 0 }),
            "comparedRatio": done.then_some(if reason == Some("too-little-compared") { 0.21 } else { 0.98 }),
            "differentRatio": done.then_some(if differs { 0.4066 } else { 0.0 }),
            "failedRequests": done.then_some(failed.len()),
            "details": { "replay": { "requests": { "failed": failed } } },
            "pictures": pictures,
            "checkedAt": done.then_some("2026-12-29T19:12:40.000Z"),
        } })
        .to_string(),
    )
}

/// 作り物の、確かめの待ちの様子（`/api/fidelity/status`）。
fn fidelity_status() -> String {
    let count = |of: &str| REPLAYS.iter().filter(|replay| replay.state == of).count();
    serde_json::json!({
        "enabled": true, "since": "2026-12-01T00:00:00.000Z",
        "version": { "viewer": "v0.8.0", "judge": 1 },
        "reachable": true, "chromium": true, "lastRound": null,
        "waiting": count("waiting"), "failed": count("failed"),
    })
    .to_string()
}

/// 作り物の、比べた絵の行き先（server が配る、静的な file。中継の道とは、分けてある）。再生した絵は、「違いあり」の物
/// だけが、撮った時の絵と違う。
pub fn picture_path(attempt: &str, picture: crate::fidelity::Picture) -> &'static str {
    use crate::fidelity::Picture;
    match picture {
        Picture::Replay if attempt == id(501) => "/sample/fidelity/replay.webp",
        Picture::Capture | Picture::Replay => "/sample/fidelity/capture.webp",
        Picture::Diff => "/sample/fidelity/diff.webp",
    }
}

/// 作り物の id（UUID の形。`n` 番目）。
fn id(n: usize) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}

/// 作り物の、名乗りの答え（組織 `sample` の例外を、見て、編集できる）。
fn me_answer() -> String {
    serde_json::json!({
        "subject": "sample",
        "canSubmit": true,
        "robotsExemptions": {
            "state": "ok",
            "organizations": { "sample": { "view": true, "edit": true, "manage": false, "area": "" } },
        },
    })
    .to_string()
}

/// 作り物の、robots.txt の例外の一覧（効いている行 2 つ・期限切れ 1 つ・取り消し済み 1 つ。登録の新しい順）。
fn exemptions_answer() -> String {
    let row = |id: u32, host: &str, pattern: &str, state: &str, used: u32| {
        serde_json::json!({
            "id": id.to_string(),
            "orgId": "sample",
            "host": host,
            "pathPattern": pattern,
            "scope": if id.is_multiple_of(2) { "links" } else { "seeds" },
            "appliesTo": if id == 4 { "human" } else { "all" },
            "userAgent": "BrowserHive/1.0 (+https://bot.example.org/about)",
            "reason": "相手の許しを得ている（作り物の理由）",
            "dailyLimit": 100 * id,
            "linkLimit": 20,
            "createdBy": "user:sample/alice",
            "createdByName": "alice",
            "createdAt": format!("2026-12-{:02}T02:00:00.000Z", 20 + id),
            "expiresAt": format!("2027-01-{:02}T14:59:59.000Z", 10 + id),
            "revokedAt": (state == "revoked").then_some("2026-12-22T05:00:00.000Z"),
            "revokedBy": (state == "revoked").then_some("user:sample/bob"),
            "revokedByName": (state == "revoked").then_some("bob"),
            "state": state,
            "usedLast24h": used,
        })
    };
    serde_json::json!({ "exemptions": [
        row(4, "news.example.jp", "/archive/", "active", 12),
        row(3, "docs.example.org", "/", "expired", 0),
        row(2, "shop.example.com", "/items/", "active", 1234),
        row(1, "blog.example.net", "/", "revoked", 0),
    ]})
    .to_string()
}

/// 作り物の、予定の一覧（予定どおり・直近の回が失敗・止めている、の 3 つ）。
fn schedules_answer() -> String {
    let run = |n: usize, day: u32, state: &str, failed: u32, change: serde_json::Value| {
        serde_json::json!({
            "crawlId": id(100 + n),
            "state": state,
            "scheduledFor": format!("2026-12-{day:02}T19:00:00.000Z"),
            "startedAt": format!("2026-12-{day:02}T19:0{n}:10.000Z"),
            "finishedAt": format!("2026-12-{day:02}T19:20:00.000Z"),
            "scheduleMissed": if n == 2 { 2 } else { 0 },
            "runRequestedByName": null,
            "pagesCaptured": 40 - failed,
            "pagesFailed": failed,
            "error": (state == "failed").then_some("the flow failed without saying why"),
            "errorKey": null,
            "errorParams": null,
            "change": change,
        })
    };
    let change = |state: &str, changed: u32, significance: Option<&str>| {
        serde_json::json!({
            "state": state, "pagesCompared": 40, "pagesChanged": changed,
            "significance": significance, "headline": significance.map(|_| "作り物の要約の 1 行"),
        })
    };
    let schedule = |n: usize, name: &str, health: &str, cron: &str, runs: serde_json::Value| {
        serde_json::json!({
            "id": id(200 + n),
            "name": name,
            "orgId": "sample",
            "cron": cron,
            "timezone": "Asia/Tokyo",
            "enabled": health != "paused",
            "health": health,
            "blockedBy": null,
            "nextRunAt": "2026-12-31T19:00:00.000Z",
            "runRequestedAt": null,
            "runRequestedBy": null,
            "runRequestedByName": null,
            "seeds": ["https://news.example.jp/"],
            "maxDepth": 2,
            "maxPages": 200,
            "scripts": [{ "id": "autoscroll", "version": 2, "latest": if n == 1 { 3 } else { 2 } }],
            "outdated": n == 1,
            "pinnedAt": "2026-12-01T00:00:00.000Z",
            "createdBy": "user:sample/alice",
            "createdByName": "alice",
            "createdAt": "2026-12-01T00:00:00.000Z",
            "recentRuns": runs,
        })
    };
    serde_json::json!({ "schedules": [
        schedule(1, "news-daily", "ok", "0 4 * * *", serde_json::json!([
            run(1, 29, "succeeded", 0, change("summarized", 3, Some("content"))),
            run(2, 28, "succeeded", 2, change("unchanged", 0, None)),
            run(3, 27, "succeeded", 0, change("no_previous", 0, None)),
        ])),
        schedule(2, "shop-weekly", "failing", "30 5 * * 1", serde_json::json!([
            run(4, 28, "failed", 0, serde_json::Value::Null),
        ])),
        schedule(3, "docs-paused", "paused", "15 */6 * * *", serde_json::json!([])),
    ]})
    .to_string()
}

/// 作り物の、検索の答え。語を、断片の印の中に入れる（何を訊いても、同じ 4 件が当たる）。
fn search_answer(words: &str) -> String {
    let hit = |n: usize, stage: Option<&str>, path: &str, title: &str, day: u32| {
        let source = format!("https://news.example.jp{path}");
        let url = match stage {
            Some(stage) => format!("urn:browserhive:snapshot:{stage}:{source}"),
            None => source.clone(),
        };
        serde_json::json!({
            "archiveId": id(n),
            "stage": stage,
            "url": url,
            "title": title,
            "objectKey": format!("sample/{}.wacz", id(n)),
            "capturedAt": format!("2026-12-{day:02}T03:15:00.000Z"),
            "sourceUrl": source,
            "textTruncated": n == 3,
            "textWithheld": (n == 4).then_some("no-archive"),
            "highlight": if n == 4 {
                serde_json::json!([])
            } else {
                serde_json::json!([format!("…作り物の本文の中の <em>{words}</em> の辺り…")])
            },
        })
    };
    serde_json::json!({
        "hits": [
            hit(1, Some("after-load"), "/world/01/", "World 01", 27),
            hit(1, Some("after-capture-scripts"), "/world/01/", "World 01", 27),
            hit(3, None, "/tech/03/00.html", "", 26),
            hit(4, Some("after-load"), "/economy/01/", "Economy 01", 25),
        ],
        "total": 4,
    })
    .to_string()
}

/// 作り物の WACZ の、索引の行の数（行の窓 1 つより多くして、「続きを読む」が出るようにする）。
const WACZ_INDEX_LINES: u64 = 230;

/// 作り物の WACZ の、ページの一覧（`pages/pages.jsonl`）。
const WACZ_PAGES: [&str; 3] = [
    r#"{"format":"json-pages-1.0","id":"pages","title":"All Pages"}"#,
    r#"{"id":"p1","url":"https://news.example.jp/","ts":"2026-12-29T19:03:20Z","title":"作り物のニュース"}"#,
    r#"{"id":"p2","url":"https://news.example.jp/world/01/","ts":"2026-12-29T19:03:24Z","title":"World 01"}"#,
];

/// 作り物の WACZ の、`datapackage.json`。
const WACZ_DATAPACKAGE: [&str; 9] = [
    "{",
    r#"  "profile": "data-package","#,
    r#"  "wacz_version": "1.1.1","#,
    r#"  "software": "BrowserHive 35.1.2 (sample)","#,
    r#"  "created": "2026-12-29T19:03:30Z","#,
    r#"  "resources": ["#,
    r#"    { "name": "data.warc.gz", "path": "archive/data.warc.gz", "bytes": 48213 }"#,
    "  ]",
    "}",
];

/// 作り物の WACZ の、WARC のレコード（種別・URI・状態・型・索引が指すか・位置・長さ）。
type SampleRecord = (
    &'static str,
    Option<&'static str>,
    Option<u16>,
    Option<&'static str>,
    bool,
    u64,
    u64,
);
const WACZ_RECORDS: [SampleRecord; 9] = [
    ("warcinfo", None, None, None, false, 0, 300),
    (
        "response",
        Some("https://news.example.jp/"),
        Some(200),
        Some("text/html"),
        true,
        300,
        900,
    ),
    (
        "request",
        Some("https://news.example.jp/"),
        None,
        None,
        false,
        1200,
        220,
    ),
    (
        "response",
        Some("https://news.example.jp/style.css"),
        Some(200),
        Some("text/css"),
        true,
        1420,
        640,
    ),
    (
        "response",
        Some("https://news.example.jp/missing.png"),
        Some(404),
        Some("text/plain"),
        true,
        2060,
        180,
    ),
    (
        "resource",
        Some("urn:browserhive:snapshot:after-load:https://news.example.jp/"),
        None,
        Some("text/html"),
        true,
        2240,
        1500,
    ),
    (
        "resource",
        Some("urn:browserhive:frame-snapshot:after-load:1:https://news.example.jp/frame"),
        None,
        Some("text/html"),
        true,
        3740,
        400,
    ),
    (
        "resource",
        Some("urn:browserhive:screenshot:after-load:https://news.example.jp/"),
        None,
        Some("image/webp"),
        true,
        4140,
        41_000,
    ),
    (
        "metadata",
        Some("https://news.example.jp/"),
        None,
        Some("application/warc-fields"),
        false,
        45_140,
        260,
    ),
];

/// 作り物の、索引の `n` 行目（指すレコードは、索引が指す物を、順に回す）。
fn wacz_index_line(n: u64) -> (String, SampleRecord) {
    let indexed: Vec<SampleRecord> = WACZ_RECORDS
        .iter()
        .copied()
        .filter(|record| record.4)
        .collect();
    let record = indexed[(n as usize) % indexed.len()];
    let url = record.1.unwrap_or_default();
    let line = format!(
        "jp,example,news)/{n:03} 2026122919{:04} {}",
        n % 6000,
        serde_json::json!({
            "url": url, "mime": record.3, "status": record.2.map(|status| status.to_string()),
            "length": record.6.to_string(), "offset": record.5.to_string(), "filename": "data.warc.gz",
        })
    );
    (line, record)
}

/// 作り物の WACZ の、行で読む中のファイルの、行の数と、`n` 行目。
fn wacz_text_line(path: &str, n: u64) -> Option<(u64, String)> {
    let fixed = |lines: &[&str]| {
        lines
            .get(n as usize)
            .map(|line| (lines.len() as u64, (*line).to_owned()))
    };
    match path {
        "pages/pages.jsonl" => fixed(&WACZ_PAGES),
        "datapackage.json" => fixed(&WACZ_DATAPACKAGE),
        "datapackage-digest.json" => fixed(&[
            r#"{"path":"datapackage.json","hash":"sha256:5a1c0de0000000000000000000000000000000000000000000000000000000aa"}"#,
        ]),
        "indexes/index.cdx.gz" => {
            (n < WACZ_INDEX_LINES).then(|| (WACZ_INDEX_LINES, wacz_index_line(n).0))
        }
        // 経緯の画面が、節目の絵の位置を引く索引（絵の行だけ）。
        "indexes/index.cdxj" => fixed(&[TRACE_SHOT_LINE]),
        _ => None,
    }
}

/// 作り物の、WACZ の中身を読む道の答え（`/wacz/<id>/<op>`。どの id にも、同じ中身を返す）。
fn wacz_answer(path: &str, query: &str) -> Option<String> {
    let (archive, op) = path.strip_prefix("/wacz/")?.split_once('/')?;
    if !crate::screen::is_id(archive) {
        return None;
    }
    let number = |name: &str| query_value(query, name)?.parse::<u64>().ok();
    match op {
        "validate" => Some(wacz_report()),
        "lines" => {
            let entry = query_value(query, "path")?;
            let (from, count) = (number("from")?, number("count")?);
            let (total, _) = wacz_text_line(&entry, 0)?;
            let until = from.saturating_add(count).min(total);
            let lines: Vec<serde_json::Value> = (from..until)
                .filter_map(|n| {
                    let (_, text) = wacz_text_line(&entry, n)?;
                    Some(serde_json::json!({
                        "n": n, "bytes": text.len(), "text": text, "binary": false, "cut": false,
                    }))
                })
                .collect();
            Some(
                serde_json::json!({
                    "lines": lines,
                    "next": (until < total).then_some(until),
                    "gunzipped": entry.ends_with(".gz"),
                })
                .to_string(),
            )
        }
        "line" => {
            let entry = query_value(query, "path")?;
            let n = number("n")?;
            let (_, text) = wacz_text_line(&entry, n)?;
            // 索引の行は、頭の 2 つ（鍵・時刻）と、JSON の欄。JSON の 1 行は、JSON の欄。ほかは、欄に分けない。
            let json_at = text
                .find('{')
                .filter(|_| !entry.ends_with("datapackage.json"));
            let mut fields = Vec::new();
            if let Some(at) = json_at {
                let mut heads = text[..at].split_whitespace();
                for label in ["urlkey", "timestamp"] {
                    if let Some(value) = heads.next() {
                        fields.push(serde_json::json!({ "label": label, "value": value, "fromJson": false }));
                    }
                }
                if let Ok(serde_json::Value::Object(object)) = serde_json::from_str(&text[at..]) {
                    for (label, value) in object {
                        let value = match value {
                            serde_json::Value::String(value) => value,
                            other => other.to_string(),
                        };
                        fields.push(
                            serde_json::json!({ "label": label, "value": value, "fromJson": true }),
                        );
                    }
                }
            }
            Some(
                serde_json::json!({
                    "bytes": text.len(), "cut": false, "binary": false, "text": text, "fields": fields,
                })
                .to_string(),
            )
        }
        "records" => {
            (query_value(query, "path")? == "archive/data.warc.gz").then_some(())?;
            let from = number("from")?;
            let records: Vec<serde_json::Value> = WACZ_RECORDS
                .iter()
                .skip(from as usize)
                .map(|(kind, uri, status, mime, indexed, offset, length)| {
                    serde_json::json!({
                        "type": kind, "uri": uri, "status": status, "mime": mime,
                        "indexed": indexed, "offset": offset, "length": length,
                    })
                })
                .collect();
            Some(
                serde_json::json!({ "records": records, "next": null, "total": WACZ_RECORDS.len() })
                    .to_string(),
            )
        }
        "record" => {
            (query_value(query, "path")? == "archive/data.warc.gz").then_some(())?;
            let (offset, length) = (number("offset")?, number("length")?);
            let (kind, uri, status, mime, ..) = WACZ_RECORDS
                .iter()
                .copied()
                .find(|record| (record.5, record.6) == (offset, length))?;
            let mut warc = vec![
                serde_json::json!({ "name": "WARC-Type", "value": kind }),
                serde_json::json!({ "name": "WARC-Date", "value": "2026-12-29T19:03:20Z" }),
            ];
            if let Some(uri) = uri {
                warc.push(serde_json::json!({ "name": "WARC-Target-URI", "value": uri }));
            }
            let body = match mime {
                Some(image) if image.starts_with("image/") => {
                    serde_json::json!({ "kind": "image", "mime": image, "byteLength": length })
                }
                Some("text/html") => serde_json::json!({
                    "kind": "text", "truncated": false, "mime": "text/html", "byteLength": 96,
                    "content": "<!doctype html>\n<title>作り物のニュース</title>\n<h1>きょうの見出し</h1>\n",
                }),
                _ => serde_json::json!({
                    "kind": "text", "truncated": false, "byteLength": 44,
                    "content": "software: BrowserHive 35.1.2 (sample)\r\n",
                }),
            };
            let mut answer = serde_json::json!({ "warc": warc, "body": body });
            if let Some(status) = status {
                answer["http"] = serde_json::json!({
                    "status": format!("HTTP/1.1 {status}"),
                    "headers": [{ "name": "content-type", "value": mime }],
                });
            }
            Some(answer.to_string())
        }
        _ => None,
    }
}

/// 作り物の、節目の絵の、索引の行（作り物の WACZ の、絵のレコードを指す）。
const TRACE_SHOT_LINE: &str = r#"urn:browserhive:screenshot:after-load:https://news.example.jp/ 20261229190321 {"mime":"image/webp","filename":"data.warc.gz","offset":"4140","length":"41000"}"#;

/// 作り物の、経緯の答え（`/api/crawls/<クロール>/pages/<ページ>/trace`。どのページにも、同じ中身を返す）。
fn trace_answer(path: &str) -> Option<String> {
    let (crawl, page) = path
        .strip_prefix("/api/crawls/")?
        .strip_suffix("/trace")?
        .split_once("/pages/")?;
    if !crate::screen::is_id(crawl) || !crate::links::is_page(page) {
        return None;
    }
    let at = |ms: u32| format!("2026-12-29T19:03:{:02}.{:03}Z", 20 + ms / 1000, ms % 1000);
    let line = |ms: u32, source: &str, level: &str, msg: &str, data: serde_json::Value| serde_json::json!({ "at": at(ms), "ms": ms, "source": source, "level": level, "msg": msg, "data": data });
    let step = |name: &str| serde_json::json!({ "step": name });
    let request = |ms: u32,
                   duration: Option<u32>,
                   outcome: &str,
                   url: &str,
                   status: Option<u16>| {
        let mut request = serde_json::json!({
            "id": format!("r{ms}"), "hop": 0, "kind": "request", "method": "GET", "url": url, "outcome": outcome,
            "startedAt": at(ms), "ms": ms, "resourceType": "Document",
        });
        if let Some(duration) = duration {
            request["durationMs"] = duration.into();
            request["timing"] = serde_json::json!({
                "dnsMs": 4, "connectMs": 12, "tlsMs": 18, "sendMs": 1, "waitMs": duration / 2, "receiveMs": duration / 5,
            });
            request["encodedBytes"] = (duration * 37).into();
        }
        if let Some(status) = status {
            request["response"] =
                serde_json::json!({ "status": status, "protocol": "h2", "fromCache": false });
        }
        request
    };
    Some(
        serde_json::json!({
            "page": { "url": "https://news.example.jp/" },
            "archive": { "id": id(321), "objectKey": "sample/history-0.wacz" },
            "reason": null,
            "capture": {
                "status": "success", "timestamp": at(4200), "captureProcessingTimeMs": 4200, "httpStatusCode": 200,
                "failureScreenshot": false,
                "document": { "url": "https://news.example.jp/" },
                "random": { "recorded": true, "draws": 14, "truncated": false },
                "settle": {
                    "strategy": "quiet", "endedBy": "network-quiet", "waitedMs": 900, "devicePixelRatio": 1,
                    "load": { "atMs": 250 }, "network": { "quietAtMs": 820 }, "dom": { "quietAtMs": 600 }, "cpu": {},
                },
                "screenshots": [
                    { "stage": "after-load", "url": "urn:browserhive:screenshot:after-load:https://news.example.jp/",
                      "date": at(1400), "bytes": 41000, "record": "<urn:uuid:00000000-0000-4000-8000-000000004140>" },
                    { "stage": "after-capture-scripts", "skipped": "task-budget" },
                ],
            },
            "log": { "dropped": 0, "lines": [
                line(0, "browserhive", "info", "step navigate", step("navigate")),
                line(40, "browserhive", "debug", "goto", step("navigate")),
                { "at": at(420), "ms": 420, "source": "browserhive", "level": "debug", "msg": "settle, dpr=1", "dpr": 1, "data": step("navigate") },
                line(900, "page", "warn", "作り物の警告: 画像が遅い", serde_json::Value::Null),
                line(1340, "browserhive", "debug", "snapshot after-load", step("navigate")),
                line(1500, "browserhive", "info", "step capture-scripts", step("capture-scripts")),
                line(1520, "browserhive", "debug", "run autoscroll", serde_json::json!({ "script": "autoscroll", "index": 0 })),
                line(2300, "script", "log", "作り物の capture script の行", serde_json::Value::Null),
                line(3100, "browserhive", "debug", "done autoscroll", serde_json::json!({ "script": "autoscroll", "index": 0, "elapsedMs": 1580 })),
                line(3200, "browserhive", "debug", "snapshot after-capture-scripts", step("capture-scripts")),
                line(3300, "browserhive", "info", "step package", step("package")),
            ] },
            "trace": {
                "dropped": 0,
                "counts": { "finished": 4, "redirected": 1, "failed": 1, "pending": 2, "notArchived": 1, "denied": 0, "evicted": 0 },
                "lines": [
                    request(60, Some(180), "redirected", "http://news.example.jp/", Some(301)),
                    request(250, Some(310), "finished", "https://news.example.jp/", Some(200)),
                    request(580, Some(140), "finished", "https://news.example.jp/style.css", Some(200)),
                    request(600, Some(1250), "finished", "https://news.example.jp/hero.jpg", Some(200)),
                    request(640, Some(90), "failed", "https://news.example.jp/missing.png", Some(404)),
                    request(700, None, "not-archived", "https://ads.example.net/pixel", None),
                    request(1600, Some(400), "finished", "https://news.example.jp/more.json", Some(200)),
                    request(2400, None, "pending", "https://news.example.jp/stream", None),
                    { "id": "r2500", "hop": 0, "kind": "request", "method": "GET", "url": "https://frame.example.org/",
                      "outcome": "pending", "endUnobservable": true, "startedAt": at(2500), "ms": 2500 },
                ],
            },
        })
        .to_string(),
    )
}

/// 作り物の、検証の報告（中のファイル・指摘・warcinfo）。
fn wacz_report() -> String {
    let rule = |name: &str, outcome: &str, description: &str| {
        serde_json::json!({
            "rule": name, "outcome": outcome, "conformance": "MUST", "description": description,
            "counts": { "error": u8::from(outcome == "failed"), "warning": u8::from(outcome == "warned"), "info": 0 },
            "docs": [],
        })
    };
    let file = |path: &str, size: u64, codec: u8, by: &[&str], issues: serde_json::Value| {
        serde_json::json!({
            "path": path, "present": true, "uncompressedSize": size, "compressionMethod": codec,
            "expectedBy": by, "issues": issues,
        })
    };
    serde_json::json!({
        "validatorVersion": "0.63.0",
        "profile": { "name": "spec" },
        "summary": { "durationMs": 42 },
        "rules": [
            rule("package/files", "failed", "datapackage が挙げたファイルが、みな在る（作り物）"),
            rule("cdxj/sorted", "warned", "索引の行が、並んでいる（作り物）"),
            rule("warc/records", "passed", "WARC のレコードを、読める（作り物）"),
        ],
        "issues": [
            {
                "rule": "package/files", "severity": "error",
                "message": "作り物の指摘: datapackage が挙げたファイルが無い",
                "location": { "entry": "pages/extraPages.jsonl" },
            },
            {
                "rule": "cdxj/sorted", "severity": "warning",
                "message": "作り物の指摘: 行が並んでいない",
                "location": { "entry": "indexes/index.cdx.gz", "line": 2 },
            },
        ],
        "entries": [
            file("datapackage.json", 412, 8, &["wacz-spec"], serde_json::json!([])),
            file("datapackage-digest.json", 105, 8, &[], serde_json::json!([])),
            file("archive/data.warc.gz", 48_213, 0, &["datapackage", "wacz-spec"], serde_json::json!([])),
            file(
                "indexes/index.cdx.gz", 31_744, 0, &["datapackage", "wacz-spec"],
                serde_json::json!([{ "rule": "cdxj/sorted", "severity": "warning" }]),
            ),
            file("pages/pages.jsonl", 263, 8, &["datapackage", "wacz-spec"], serde_json::json!([])),
            {
                "path": "pages/extraPages.jsonl", "present": false, "expectedBy": ["datapackage"],
                "issues": [{ "rule": "package/files", "severity": "error" }],
            },
        ],
        "stats": { "warcRecordCount": WACZ_RECORDS.len(), "hosts": ["news.example.jp"] },
        "warcinfo": [{
            "entry": "archive/data.warc.gz", "index": 1, "date": "2026-12-29T19:03:20Z",
            "contentType": "application/warc-fields",
            "fields": [
                { "name": "software", "value": "BrowserHive 35.1.2 (sample)", "label": "WARC software", "ref": "https://iipc.github.io/warc-specifications/specifications/warc-format/warc-1.1/#warcinfo" },
                { "name": "format", "value": "WARC File Format 1.1", "label": "WARC format", "ref": "https://iipc.github.io/warc-specifications/specifications/warc-format/warc-1.1/#warcinfo" },
                { "name": "x-sample", "value": "作り物" },
            ],
        }],
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 作り物のアーカイブは_5_つの印を持ち_詳細も_本物と同じ読み方で読める() {
        use crate::fidelity::{self, Fidelity, Picture};
        let ask = |target: &str| answer(target).expect("作り物が在る");
        let listed = crate::archives::list(&ask("/api/archives")).expect("読める");
        let marks: Vec<_> = listed.rows.iter().filter_map(|row| row.fidelity).collect();
        for mark in Fidelity::ALL {
            assert!(marks.contains(&mark), "{mark:?}");
        }
        for row in &listed.rows {
            let one = crate::archives::one(&ask(&format!("/api/archives/{}", row.id)));
            assert_eq!(one.expect("読める"), *row);
            let path = fidelity::detail_path(&row.id).expect("組める");
            let detail = fidelity::detail(&ask(&path))
                .expect("読める")
                .expect("在る");
            assert_eq!(Some(detail.mark), row.fidelity);
            // 絵の在る物には、試行の id が在る。
            assert!(detail.pictures.is_empty() || detail.attempt.is_some());
            assert_eq!(
                detail.pictures.contains(&Picture::Diff),
                detail.mark == Fidelity::Differs
            );
        }
        let status = fidelity::status(&ask("/api/fidelity/status")).expect("読める");
        assert_eq!(
            status.map(|status| (status.waiting, status.failed)),
            Some((1, 1))
        );
        // 条件で絞れる。知らない id には、答えない。
        let count = |query: &str| {
            let json = ask(&format!("/api/archives?{query}"));
            crate::archives::list(&json).expect("読める").rows.len()
        };
        assert_eq!(count("url=shop.example.com"), 2);
        assert_eq!(count("complete=no"), 0);
        assert_eq!(count("until=2026-12-01T00%3A00%3A00.000Z"), 0);
        assert!(answer(&format!("/api/archives/{}", id(1))).is_none());
    }

    #[test]
    fn 作り物の_wacz_は_本物と同じ読み方で読める() {
        const ID: &str = "00000000-0000-4000-8000-000000000321";
        let ask = |tail: &str| answer(&format!("/wacz/{ID}/{tail}"));
        let report = crate::check::report(&ask("validate").expect("作り物が在る")).expect("読める");
        assert_eq!(report.entries.len(), 6);
        assert_eq!(report.warcinfo.len(), 1);
        assert_eq!(crate::wacz::tree(&report.entries).len(), 9);
        // 行の窓: 索引は、窓 1 つより多い。続きも読める。
        let path = |name: &str, from: u64| {
            let target = crate::wacz::lines_path(ID, name, from).expect("組める");
            answer(&target).and_then(|json| crate::wacz::lines(&json).ok())
        };
        let head = path("indexes/index.cdx.gz", 0).expect("読める");
        assert_eq!(
            (head.lines.len(), head.next, head.gunzipped),
            (200, Some(200), true)
        );
        let rest = path("indexes/index.cdx.gz", 200).expect("読める");
        assert_eq!(
            (rest.lines.len(), rest.next, rest.lines[0].n),
            (30, None, 200)
        );
        assert_eq!(path("pages/pages.jsonl", 0).expect("読める").lines.len(), 3);
        assert!(path("pages/extraPages.jsonl", 0).is_none());
        // 索引の 1 行から、レコードを開ける。
        let line = answer(&crate::wacz::line_path(ID, "indexes/index.cdx.gz", 0).expect("組める"))
            .and_then(|json| crate::wacz::line(&json).ok())
            .expect("読める");
        assert!(!line.fields[0].from_json && line.fields.iter().any(|field| field.from_json));
        let (entry, offset, length) = crate::wacz::record_opener(&line.fields).expect("位置が在る");
        assert_eq!(
            (entry.as_str(), offset, length),
            ("archive/data.warc.gz", 300, 900)
        );
        let record =
            answer(&crate::wacz::record_path(ID, &entry, (offset, length), false).expect("組める"))
                .and_then(|json| crate::wacz::record(&json).ok())
                .expect("読める");
        assert_eq!(record.http_status.as_deref(), Some("HTTP/1.1 200"));
        assert!(matches!(record.body, Some(crate::wacz::Body::Text { .. })));
        // datapackage.json の行は、欄に分けない。
        let plain = answer(&crate::wacz::line_path(ID, "datapackage.json", 1).expect("組める"))
            .and_then(|json| crate::wacz::line(&json).ok())
            .expect("読める");
        assert!(plain.fields.is_empty() && plain.text.contains("data-package"));
        // レコードの一覧と、絵のレコード。
        let records =
            answer(&crate::wacz::records_path(ID, "archive/data.warc.gz", 0).expect("組める"))
                .and_then(|json| crate::wacz::records(&json).ok())
                .expect("読める");
        assert_eq!(
            (records.records.len(), records.total, records.next),
            (9, Some(9), None)
        );
        let shot = &records.records[7];
        assert_eq!(shot.class(), "resource:screenshot");
        let image = answer(
            &crate::wacz::record_path(
                ID,
                "archive/data.warc.gz",
                (shot.offset, shot.length),
                false,
            )
            .expect("組める"),
        )
        .and_then(|json| crate::wacz::record(&json).ok())
        .expect("読める");
        assert!(matches!(image.body, Some(crate::wacz::Body::Image { .. })));
        // 経緯の画面が引く、節目の絵の、索引の行。
        let index = answer(&crate::trace::index_lines_path(ID, 0).expect("組める"))
            .and_then(|json| crate::wacz::lines(&json).ok())
            .expect("読める");
        assert_eq!(index.lines.len(), 1);
        // id の形でない字・知らない道・無い位置には、答えない。
        assert!(answer("/wacz/a.b/validate").is_none());
        assert!(ask("unknown").is_none());
        assert!(ask("record?path=archive%2Fdata.warc.gz&offset=1&length=1").is_none());
    }

    #[test]
    fn 作り物の答えは_本物と同じ読み方で読める() {
        let json = answer("/api/search?q=%E5%A4%A9%E6%B0%97+a").expect("作り物が在る");
        let found = crate::search::found(&json).expect("読める");
        assert_eq!(found.total, 4);
        assert_eq!(found.hits.len(), 4);
        // 語は、断片の印の中に入る。
        assert_eq!(
            crate::search::highlight_parts(&found.hits[0].highlight[0])[1],
            ("天気 a", true)
        );
        assert!(found.hits.iter().all(|hit| hit.captured_ms.is_some()));
        // 例外の一覧と、名乗りの答えも、本物と同じ読み方で読める。
        let rows =
            crate::exemptions::list(&answer("/api/robots-exemptions").expect("作り物が在る"))
                .expect("読める");
        assert_eq!(rows.len(), 4);
        assert!(crate::exemptions::has_used(&rows));
        let me = answer("/api/me").expect("作り物が在る");
        let access = crate::exemptions::access(crate::exemptions::Me::Read(&me));
        assert!(access.table && access.writes());
        // 予定の一覧も、本物と同じ読み方で読める。
        let schedules = crate::schedules::list(&answer("/api/schedules").expect("作り物が在る"))
            .expect("読める");
        assert_eq!(schedules.len(), 3);
        assert_eq!(crate::schedules::trouble_count(&schedules), 1);
        assert_eq!(schedules[0].runs.len(), 3);
        // 語の無い問い合わせ・知らない行き先には、作り物が無い。
        assert_eq!(answer("/api/search"), None);
        assert_eq!(answer("/api/unknown"), None);
    }

    #[test]
    fn ページは_親が前に在り_深さが親より_1_つ深い() {
        let pages = pages();
        assert_eq!(pages[0].parent, None);
        assert_eq!(pages[0].depth, 0);
        for (index, page) in pages.iter().enumerate().skip(1) {
            let parent = page.parent.expect("起点のほかは親を持つ");
            assert!(parent < index, "{index}");
            assert_eq!(page.depth, pages[parent].depth + 1, "{index}");
        }
    }

    #[test]
    fn 取れなかったページは_3_つで_訳を持つ() {
        let pages = pages();
        let failed: Vec<_> = pages
            .iter()
            .filter(|page| page.state == PageState::Failed)
            .collect();
        assert_eq!(failed.len(), 3);
        for page in &pages {
            assert_eq!(page.reason.is_some(), page.state == PageState::Failed);
        }
    }

    #[test]
    fn 待ちのページの下に_ページは無い() {
        let pages = pages();
        for page in &pages {
            if let Some(parent) = page.parent {
                assert_eq!(pages[parent].state, PageState::Captured, "{}", page.path);
            }
        }
    }

    #[test]
    fn 同じ並びを_いつも返す() {
        assert_eq!(pages(), pages());
        assert!(pages().len() > 80);
    }

    #[test]
    fn 走っているクロールの数は_ページの数と合う() {
        let crawls = crawls();
        let running = &crawls[0];
        assert_eq!(running.state, CrawlState::Running);
        assert_eq!(running.total() as usize, pages().len());
        let tally = Tally::of(&pages());
        assert_eq!(running.failed, tally.failed);
        assert_eq!(running.pending, tally.pending);
    }

    #[test]
    fn 辿らなかったクロールの深さは_0() {
        for crawl in crawls() {
            let flat = matches!(crawl.state, CrawlState::SinglePage | CrawlState::Failed);
            assert_eq!(crawl.max_depth == 0, flat, "{}", crawl.id);
            assert!(crawl.depth <= crawl.max_depth, "{}", crawl.id);
        }
    }

    #[test]
    fn host_は_example_の物だけ() {
        for crawl in crawls() {
            let host = crawl.origin.split('/').next().unwrap_or_default();
            assert!(
                [
                    ".example.jp",
                    ".example.org",
                    ".example.com",
                    ".example.net"
                ]
                .iter()
                .any(|tail| host.ends_with(tail)),
                "{host}"
            );
        }
    }

    #[test]
    fn 数の多い並びは_頼んだ数だけ在り_親が子より前で_浅い順() {
        // どの数を頼んでも、その数だけ返す（途中で、子を持てるページが尽きない）。
        for count in 1..=400 {
            assert_eq!(many(count).len(), count);
        }
        for count in [1, 2, 130, 1500, MANY_MAX] {
            let pages = many(count);
            assert_eq!(pages.len(), count);
            assert_eq!(pages[0].parent, None);
            for (index, page) in pages.iter().enumerate().skip(1) {
                let parent = page.parent.expect("起点のほかは、親を持つ");
                assert!(parent < index);
                assert_eq!(page.depth, pages[parent].depth + 1);
                assert_eq!(pages[parent].state, PageState::Captured);
                assert!(page.depth >= pages[index - 1].depth);
            }
        }
        // 上限を越えた数・0 は、範囲に収める。同じ数には、同じ並び。
        assert_eq!(many(MANY_MAX + 1).len(), MANY_MAX);
        assert_eq!(many(0).len(), 1);
        assert_eq!(many(1500), many(1500));
        // 結末は、4 つとも在る。
        let tally = Tally::of(&many(1500));
        assert!(
            tally.captured > 900 && tally.pending > 200 && tally.failed > 10 && tally.skipped > 10
        );
    }

    #[test]
    fn 作り物の経緯は_本物と同じ読み方で読め_絵の位置を_作り物の_wacz_から引ける() {
        const CRAWL: &str = "00000000-0000-4000-8000-000000000001";
        let target = crate::trace::trace_path(CRAWL, "7").expect("組める");
        let read = crate::trace::answer(&answer(&target).expect("作り物が在る")).expect("読める");
        let axis = crate::trace::axis(&read).expect("軸を組める");
        assert_eq!((axis.end_ms, axis.from_log), (4200.0, true));
        let lines = read.log.as_deref().expect("ログ");
        assert_eq!(crate::trace::steps(lines, axis.end_ms).len(), 3);
        assert_eq!(crate::trace::scripts(lines, axis.end_ms).len(), 1);
        assert!(
            crate::trace::settle(
                read.capture
                    .as_ref()
                    .and_then(|capture| capture.settle.as_ref()),
                lines
            )
            .is_some()
        );
        assert_eq!(
            crate::trace::requests(read.trace.as_ref(), axis.end_ms).len(),
            9
        );
        assert_eq!(crate::trace::counts(read.trace.as_ref()).total, 9.0);
        // 節目の絵: 1 枚は在り、1 枚は残さなかった。在る絵の位置は、索引の行から引ける。
        assert!(crate::trace::reads_screenshots(&read));
        let shots = crate::trace::screenshots(&read).expect("欄が在る");
        let crate::trace::Shot::Kept { url, date, .. } = &shots[0] else {
            panic!("絵が在る");
        };
        let archive = &read.archive.as_ref().expect("archive").id;
        let index = answer(&crate::trace::index_lines_path(archive, 0).expect("組める"))
            .and_then(|json| crate::wacz::lines(&json).ok())
            .expect("読める");
        assert_eq!(
            crate::trace::place_of(&index.lines[0].text, url, date),
            Some(("archive/data.warc.gz".to_owned(), 4140, 41_000))
        );
        // id の形でない字には、答えない。
        assert!(answer("/api/crawls/a.b/pages/7/trace").is_none());
        assert!(answer(&format!("/api/crawls/{CRAWL}/pages/x/trace")).is_none());
    }
}
