//! リンクの構成の画面（`/links/<クロール>[/<ページ>]`）: クロール 1 本で、見つけた URL がどうなったかと、ページの木。
//!
//! capture-ledger の `GET /api/crawls/{id}/links`（構成）と `…/links/{page}`（1 ページの出入りのリンク）の答えを、
//! 画面に出す形にするだけで、数え直しも、判断もしない（どのリンクがどうなったかを決めて残したのは、capture-ledger）。
//! ここが決めるのは、行き先・字と色の種類・木の並べ方・畳み方。決めは、capture-workbench の `public/links.js` と同じ。
//!
//! capture-workbench と、わざと違える所:
//! - 木は、図（箱と線）でなく、**字の並び**で出す（表は、図を描かない。図は、卓と空間が持つ）。並びは、親の後に子
//!   （[`layout`]）。capture-workbench の `layoutOf` は、図の箱の高さを決めるので、子の後に親を返す。行の集まりと、
//!   畳んだ時に隠れる数は、同じ。
//! - 「木に無い辺を全部出す」は、持たない（辺を描く図が無い）。もう行の在るページへのリンクは、選んだページの、
//!   入るリンクと出るリンクで読む。
//! - 字を切る長さは、字（Unicode の符号位置）で数える（capture-workbench は UTF-16 の単位）。
//!
//! 卓と空間が読む、同じ答えの読み方（[`crate::ledger::graph`]）とは、別に持つ: あちらは、描く木と辺だけを読み、
//! 知らない結末のページを断る。こちらは、数の内訳・束・ホストも読み、知らない語は、そのまま出す。
use std::collections::{BTreeSet, HashMap};

use serde_json::Value;

use crate::ledger::Unreadable;
use crate::screen::is_id;

/// 走っているクロールの構成を、読み直す間（秒）。
pub const PACE: f64 = 5.0;

/// 行がこれを超える木は、開いた時に、深さ 1 より下を畳んで出す。
pub const ROWS_OPEN: usize = 60;

/// 選んだページの、入るリンクを出す数の上限。
pub const INS_SHOWN: usize = 8;

/// ページの id の形か（capture-ledger の連番。1〜18 桁の数字）。
pub fn is_page(text: &str) -> bool {
    (1..=18).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// クロール 1 本のリンクの構成を訊く行き先。id の形でなければ、`None`。
pub fn list_path(crawl: &str) -> Option<String> {
    is_id(crawl).then(|| format!("/api/crawls/{crawl}/links"))
}

/// 1 ページの出入りのリンクを訊く行き先。
pub fn page_path(crawl: &str, page: &str) -> Option<String> {
    let list = list_path(crawl)?;
    is_page(page).then(|| format!("{list}/{page}"))
}

/// 色の種類（どの色にするかは、画面が決める）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ok,
    Bad,
    Accent,
    Content,
    Run,
    Depth,
    Muted,
}

impl Kind {
    /// capture-workbench の `.state` の名（並べる試験で使う）。
    pub fn word(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Bad => "bad",
            Self::Accent => "accent",
            Self::Content => "content",
            Self::Run => "run",
            Self::Depth => "depth",
            Self::Muted => "muted",
        }
    }
}

/// リンク 1 本がどうなったか（capture-ledger の `outcome`）。並びは、画面に出す順。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 辿って、行を作った。
    Followed,
    /// もう行の在るページへのリンク。
    Known,
    /// ページの数の上限で、入らなかった。
    MaxPages,
    /// 深さの上限で、入らなかった。
    MaxDepth,
    /// クロールが締まっていて、入らなかった。
    Closed,
    /// 規則で落とした。
    Skip,
    /// nofollow（規則を当てていない）。
    Nofollow,
}

impl Outcome {
    pub const ALL: [Self; 7] = [
        Self::Followed,
        Self::Known,
        Self::MaxPages,
        Self::MaxDepth,
        Self::Closed,
        Self::Skip,
        Self::Nofollow,
    ];

    /// capture-ledger の語。
    pub fn word(self) -> &'static str {
        match self {
            Self::Followed => "followed",
            Self::Known => "known",
            Self::MaxPages => "max_pages",
            Self::MaxDepth => "max_depth",
            Self::Closed => "closed",
            Self::Skip => "skip",
            Self::Nofollow => "nofollow",
        }
    }

    /// capture-ledger の語から。知らない語は、`None`。
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|each| each.word() == word)
    }

    pub fn kind(self) -> Kind {
        match self {
            Self::Followed => Kind::Ok,
            Self::Known => Kind::Content,
            Self::MaxPages => Kind::Run,
            Self::MaxDepth => Kind::Depth,
            Self::Closed | Self::Skip | Self::Nofollow => Kind::Muted,
        }
    }

    /// 選んだページの欄で、初めから開いて出すか（上限と締めで入らなかった物。capture-workbench と同じ）。
    pub fn opens(self) -> bool {
        matches!(self, Self::MaxPages | Self::MaxDepth | Self::Closed)
    }
}

/// ページの結末（capture-ledger の `state`）の色の種類。知らない語は、[`Kind::Run`]。
pub fn page_kind(state: &str) -> Kind {
    match state {
        "captured" => Kind::Ok,
        "failed" => Kind::Bad,
        "skipped" => Kind::Muted,
        "pending" => Kind::Accent,
        _ => Kind::Run,
    }
}

/// 見つけた別々の URL（起点を除く）が、どうなったか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub captured: u64,
    pub failed: u64,
    pub skipped: u64,
    pub pending: u64,
    pub max_pages: u64,
    pub max_depth: u64,
    pub closed: u64,
    pub skip: u64,
    /// 規則で落とした URL の、ホスト名の数。
    pub hosts: u64,
    pub nofollow: u64,
}

/// 内訳の帯の、区切り 1 つの名。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKey {
    Captured,
    /// 取れなかったページと、見送ったページ（どちらも「行はできたが、撮れていない」）。
    Unfinished,
    Pending,
    MaxPages,
    MaxDepth,
    Closed,
    /// 規則で落とした（[`Split::hosts`] のホストに在る）。
    Skip,
}

impl PartKey {
    /// capture-workbench の `splitOf` の `key`。
    pub fn word(self) -> &'static str {
        match self {
            Self::Captured => "captured",
            Self::Unfinished => "unfinished",
            Self::Pending => "pending",
            Self::MaxPages => "max_pages",
            Self::MaxDepth => "max_depth",
            Self::Closed => "closed",
            Self::Skip => "skip",
        }
    }
}

/// 内訳の帯の、区切り 1 つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub key: PartKey,
    pub kind: Kind,
    pub n: u64,
}

/// 数の内訳の帯。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Split {
    /// 0 でない区切り（出す順）。
    pub parts: Vec<Part>,
    pub total: u64,
    /// 規則で落とした URL の、ホスト名の数。
    pub hosts: u64,
    /// nofollow の数（規則を当てていないので、帯に入れずに、脇で言う。0 なら、言わない）。
    pub nofollow: u64,
}

/// 数の内訳を、帯の区切りにする。リンクの記録が無いクロール（`None`）は、空。
pub fn split(summary: Option<&Summary>) -> Split {
    let Some(summary) = summary else {
        return Split::default();
    };
    let parts: Vec<Part> = [
        (PartKey::Captured, Kind::Ok, summary.captured),
        (
            PartKey::Unfinished,
            Kind::Bad,
            summary.failed + summary.skipped,
        ),
        (PartKey::Pending, Kind::Accent, summary.pending),
        (PartKey::MaxPages, Kind::Run, summary.max_pages),
        (PartKey::MaxDepth, Kind::Depth, summary.max_depth),
        (PartKey::Closed, Kind::Muted, summary.closed),
        (PartKey::Skip, Kind::Muted, summary.skip),
    ]
    .into_iter()
    .filter(|(_, _, n)| *n > 0)
    .map(|(key, kind, n)| Part { key, kind, n })
    .collect();
    Split {
        total: parts.iter().map(|part| part.n).sum(),
        parts,
        hosts: summary.hosts,
        nofollow: summary.nofollow,
    }
}

/// 木のページ 1 枚。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub id: String,
    /// このページへのリンクを見つけたページの id。起点には、無い。
    pub parent: Option<String>,
    pub depth: u32,
    pub url: String,
    pub title: Option<String>,
    /// 結末（capture-ledger の語のまま。色は [`page_kind`]）。
    pub state: String,
    pub reason: Option<String>,
}

/// 行の無い URL を、最初に見つけたページと、入らなかった理由で束ねた数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bundle {
    pub from: String,
    /// 理由（capture-ledger の語のまま）。
    pub outcome: String,
    pub urls: u64,
}

/// 規則で落とした URL の、ホスト名ごとの数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Host {
    pub hostname: String,
    pub urls: u64,
}

/// クロール 1 本のリンクの構成。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Structure {
    /// リンクの記録が在るか。無ければ、木（ページの親）までで、数は無い。
    pub recorded: bool,
    pub summary: Option<Summary>,
    /// ページ（答えの並びのまま）。
    pub pages: Vec<Page>,
    pub bundles: Vec<Bundle>,
    pub hosts: Vec<Host>,
}

/// ページの id（字か、整数）を、字にして返す。
fn id_of(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(id) => Some(id.clone()),
        Value::Number(id) if id.is_i64() || id.is_u64() => Some(id.to_string()),
        _ => None,
    }
}

/// 0 以上の整数の欄。
fn count(item: &Value, name: &str) -> Option<u64> {
    item.get(name).and_then(Value::as_u64)
}

fn text(item: &Value, name: &str) -> Option<String> {
    item.get(name).and_then(Value::as_str).map(str::to_owned)
}

/// 並びの欄。無い・null は、空の並び。
fn items<'a>(body: &'a Value, name: &str) -> &'a [Value] {
    body.get(name)
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
}

/// `GET /api/crawls/{id}/links` の答えを読む。
pub fn read(json: &str) -> Result<Structure, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("links".to_owned()))?;
    let list = body
        .get("pages")
        .and_then(Value::as_array)
        .ok_or_else(|| Unreadable("links.pages".to_owned()))?;
    let pages = list
        .iter()
        .enumerate()
        .map(|(at, item)| {
            let missing = |name: &str| Unreadable(format!("links.pages[{at}].{name}"));
            Ok(Page {
                id: id_of(item.get("id")).ok_or_else(|| missing("id"))?,
                parent: match item.get("parent") {
                    None | Some(Value::Null) => None,
                    Some(parent) => Some(id_of(Some(parent)).ok_or_else(|| missing("parent"))?),
                },
                depth: count(item, "depth")
                    .and_then(|depth| u32::try_from(depth).ok())
                    .ok_or_else(|| missing("depth"))?,
                url: text(item, "url").ok_or_else(|| missing("url"))?,
                title: text(item, "title"),
                state: text(item, "state").ok_or_else(|| missing("state"))?,
                reason: text(item, "reason"),
            })
        })
        .collect::<Result<Vec<_>, Unreadable>>()?;
    let summary = match body.get("summary") {
        None | Some(Value::Null) => None,
        Some(summary) => {
            let n = |name: &str| {
                count(summary, name).ok_or_else(|| Unreadable(format!("links.summary.{name}")))
            };
            Some(Summary {
                captured: n("captured")?,
                failed: n("failed")?,
                skipped: n("skipped")?,
                pending: n("pending")?,
                max_pages: n("maxPages")?,
                max_depth: n("maxDepth")?,
                closed: n("closed")?,
                skip: n("skip")?,
                hosts: n("hosts")?,
                nofollow: n("nofollow")?,
            })
        }
    };
    // 束と、ホストは、読めない行を落とす（木と数は、出せる）。
    let bundles = items(&body, "bundles")
        .iter()
        .filter_map(|item| {
            Some(Bundle {
                from: id_of(item.get("from"))?,
                outcome: text(item, "outcome")?,
                urls: count(item, "urls")?,
            })
        })
        .collect();
    let hosts = items(&body, "hosts")
        .iter()
        .filter_map(|item| {
            Some(Host {
                hostname: text(item, "hostname")?,
                urls: count(item, "urls")?,
            })
        })
        .collect();
    Ok(Structure {
        recorded: body.get("recorded").and_then(Value::as_bool) == Some(true),
        summary,
        pages,
        bundles,
        hosts,
    })
}

/// 束を並べる順（枚数 → 深さ → 締まっていた）。知らない理由は、前に置く（capture-workbench と同じ）。
fn bundle_order(outcome: &str) -> usize {
    ["max_pages", "max_depth", "closed"]
        .iter()
        .position(|each| *each == outcome)
        .map_or(0, |at| at + 1)
}

/// 答えを、引きやすい形にした物。番号は、[`Structure::pages`] の中の位置。
struct Index<'a> {
    /// 起点（親が無い。親の行が、このクロールに無いページも、落とさずに、起点と並べる）。
    roots: Vec<usize>,
    /// 親 → 子（入った順）。
    kids: Vec<Vec<usize>>,
    /// 見つけたページ → 束（並べる順）。
    bundles: Vec<Vec<&'a Bundle>>,
}

fn index(structure: &Structure) -> Index<'_> {
    let by_id: HashMap<&str, usize> = structure
        .pages
        .iter()
        .enumerate()
        .map(|(at, page)| (page.id.as_str(), at))
        .collect();
    let mut roots = Vec::new();
    let mut kids = vec![Vec::new(); structure.pages.len()];
    for (at, page) in structure.pages.iter().enumerate() {
        match page
            .parent
            .as_deref()
            .and_then(|parent| by_id.get(parent).copied())
        {
            Some(parent) => kids[parent].push(at),
            None => roots.push(at),
        }
    }
    let mut bundles = vec![Vec::new(); structure.pages.len()];
    for bundle in &structure.bundles {
        if let Some(from) = by_id.get(bundle.from.as_str()) {
            bundles[*from].push(bundle);
        }
    }
    for list in &mut bundles {
        list.sort_by_key(|bundle| bundle_order(&bundle.outcome));
    }
    Index {
        roots,
        kids,
        bundles,
    }
}

/// そのページの下に在るページの数（子・孫…）。
fn descendants(index: &Index<'_>, page: usize) -> usize {
    let mut n = 0;
    let mut stack = vec![page];
    while let Some(at) = stack.pop() {
        n += index.kids[at].len();
        stack.extend(&index.kids[at]);
    }
    n
}

/// 木の行 1 つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// ページ。`page` は [`Structure::pages`] の中の位置。
    Page {
        page: usize,
        depth: u32,
        /// 畳める物（子か束）が在るか。
        foldable: bool,
        /// 畳んでいるか（下のページも、束も、出さない）。
        folded: bool,
        /// 畳んだ時に、隠れているページの数。
        hidden: usize,
    },
    /// 撮らなかった URL の束（見つけたページの子の後ろに、1 つ深く置く）。
    Bundle {
        /// 見つけたページの、[`Structure::pages`] の中の位置。
        from: usize,
        depth: u32,
        outcome: String,
        urls: u64,
    },
}

/// 木を、上から読む順の行にする: ページ、その子（入った順。それぞれの下を先に）、その束。畳んだページ
/// （`collapsed` に id が在る）は、下を出さない。起点から届かないページ（親が、巡っている）は、出さない。
pub fn layout(structure: &Structure, collapsed: &BTreeSet<String>) -> Vec<Row> {
    enum Work<'a> {
        Page(usize),
        Bundle(usize, &'a Bundle),
    }
    let index = index(structure);
    let mut rows = Vec::new();
    let mut stack: Vec<Work<'_>> = index.roots.iter().rev().map(|at| Work::Page(*at)).collect();
    while let Some(work) = stack.pop() {
        match work {
            Work::Bundle(from, bundle) => rows.push(Row::Bundle {
                from,
                depth: structure.pages[from].depth + 1,
                outcome: bundle.outcome.clone(),
                urls: bundle.urls,
            }),
            Work::Page(at) => {
                let page = &structure.pages[at];
                let foldable = !index.kids[at].is_empty() || !index.bundles[at].is_empty();
                let folded = foldable && collapsed.contains(&page.id);
                rows.push(Row::Page {
                    page: at,
                    depth: page.depth,
                    foldable,
                    folded,
                    hidden: if folded { descendants(&index, at) } else { 0 },
                });
                if !folded {
                    // 後に出す物から積む: 束（並べる順の逆）、子（入った順の逆）。
                    stack.extend(
                        index.bundles[at]
                            .iter()
                            .rev()
                            .map(|bundle| Work::Bundle(at, bundle)),
                    );
                    stack.extend(index.kids[at].iter().rev().map(|kid| Work::Page(*kid)));
                }
            }
        }
    }
    rows
}

/// 開いた時に、畳んでおくページの id。みな開いた木の行が [`ROWS_OPEN`] を超える時だけ、深さ 1 以上で、子を持つ
/// ページを畳む（起点は、畳まない）。超えなければ、空。
pub fn folded_at_open(structure: &Structure) -> BTreeSet<String> {
    if layout(structure, &BTreeSet::new()).len() <= ROWS_OPEN {
        return BTreeSet::new();
    }
    let index = index(structure);
    structure
        .pages
        .iter()
        .enumerate()
        .filter(|(at, page)| page.depth >= 1 && !index.kids[*at].is_empty())
        .map(|(_, page)| page.id.clone())
        .collect()
}

/// 深さ 1 以上で、子か束を持つページの id（「深さ 1 より下を畳む」が畳む物）。
pub fn foldable_below_seeds(structure: &Structure) -> BTreeSet<String> {
    let index = index(structure);
    structure
        .pages
        .iter()
        .enumerate()
        .filter(|(at, page)| {
            page.depth >= 1 && (!index.kids[*at].is_empty() || !index.bundles[*at].is_empty())
        })
        .map(|(_, page)| page.id.clone())
        .collect()
}

/// 起点の origin（最初の起点のページの URL の `scheme://host[:port]`）。読めなければ、`None`。
///
/// 見るのは、`http`・`https` の URL だけ（capture-ledger が撮る URL）。字は、URL に書いてあるまま（capture-workbench は
/// ブラウザの `URL` で読むので、大文字の host・既定の port を、正規の形に直す。capture-ledger の URL は、もう
/// 正規の形）。
pub fn origin_of(structure: &Structure) -> Option<String> {
    let root = structure.pages.iter().find(|page| page.parent.is_none())?;
    let (scheme, rest) = root.url.split_once("://")?;
    if !matches!(scheme, "http" | "https") {
        return None;
    }
    let host = rest.split(['/', '?', '#']).next()?;
    (!host.is_empty()).then(|| format!("{scheme}://{host}"))
}

/// 木の行に書く字。起点と同じ origin なら path から、違えば URL のまま。`max` 字で切る。
pub fn label(url: &str, origin: Option<&str>, max: usize) -> String {
    let text = origin
        .and_then(|origin| {
            let rest = url.strip_prefix(origin)?;
            rest.starts_with('/').then_some(rest)
        })
        .unwrap_or(url);
    if text.chars().count() > max {
        let head: String = text.chars().take(max.saturating_sub(1)).collect();
        format!("{head}…")
    } else {
        text.to_owned()
    }
}

/// このページへ入るリンク 1 本。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct In {
    /// リンクの在ったページの id。
    pub from: String,
    pub text: String,
}

/// このページから出るリンク 1 本。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Out {
    /// どうなったか（capture-ledger の語のまま）。
    pub outcome: String,
    /// 行き先のページの id（行が在れば）。
    pub to: Option<String>,
    pub url: String,
    pub text: String,
}

/// 1 ページの、出入りのリンク。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageLinks {
    pub ins: Vec<In>,
    pub outs: Vec<Out>,
}

/// `GET /api/crawls/{id}/links/{page}` の答えを読む。
pub fn read_page(json: &str) -> Result<PageLinks, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("pageLinks".to_owned()))?;
    let list = |name: &str| {
        body.get(name)
            .and_then(Value::as_array)
            .ok_or_else(|| Unreadable(format!("pageLinks.{name}")))
    };
    let ins = list("in")?
        .iter()
        .enumerate()
        .map(|(at, item)| {
            Ok(In {
                from: id_of(item.get("from"))
                    .ok_or_else(|| Unreadable(format!("pageLinks.in[{at}].from")))?,
                text: text(item, "text").unwrap_or_default(),
            })
        })
        .collect::<Result<Vec<_>, Unreadable>>()?;
    let outs = list("out")?
        .iter()
        .enumerate()
        .map(|(at, item)| {
            let missing = |name: &str| Unreadable(format!("pageLinks.out[{at}].{name}"));
            Ok(Out {
                outcome: text(item, "outcome").ok_or_else(|| missing("outcome"))?,
                to: id_of(item.get("to")),
                url: text(item, "url").ok_or_else(|| missing("url"))?,
                text: text(item, "text").unwrap_or_default(),
            })
        })
        .collect::<Result<Vec<_>, Unreadable>>()?;
    Ok(PageLinks { ins, outs })
}

/// 出るリンクを、どうなったかごとに（[`Outcome::ALL`] の順。0 本の物は、出さない）。
///
/// 知らない語のリンクは、どの組にも入らない（capture-workbench の `groupsOf` と同じ）。落とした数は、[`unknown`]。
pub fn groups(outs: &[Out]) -> Vec<(Outcome, Vec<&Out>)> {
    Outcome::ALL
        .into_iter()
        .map(|outcome| {
            let links: Vec<&Out> = outs
                .iter()
                .filter(|out| out.outcome == outcome.word())
                .collect();
            (outcome, links)
        })
        .filter(|(_, links)| !links.is_empty())
        .collect()
}

/// [`groups`] のどの組にも入らないリンク（知らない語）の数。画面は、黙って落とさずに、数を言う。
pub fn unknown(outs: &[Out]) -> usize {
    outs.iter()
        .filter(|out| Outcome::parse(&out.outcome).is_none())
        .count()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn page(id: &str, parent: Option<&str>, depth: u32) -> Value {
        json!({
            "id": id, "parent": parent, "depth": depth,
            "url": format!("https://example.com/{id}"), "title": null,
            "state": "captured", "reason": null, "out": null, "in": null,
        })
    }

    /// 起点 1・その子 2 と 3・2 の子 4。束は、1 に 2 つ・2 に 1 つ。
    fn small() -> Structure {
        let json = json!({
            "crawlId": "c", "recorded": true,
            "summary": {
                "captured": 3, "failed": 1, "skipped": 2, "pending": 0, "maxPages": 5,
                "maxDepth": 0, "closed": 0, "skip": 7, "hosts": 2, "nofollow": 4,
            },
            "pages": [page("1", None, 0), page("2", Some("1"), 1), page("3", Some("1"), 1), page("4", Some("2"), 2)],
            "bundles": [
                { "from": "1", "outcome": "closed", "urls": 1 },
                { "from": "1", "outcome": "max_pages", "urls": 5 },
                { "from": "2", "outcome": "max_depth", "urls": 9 },
                { "from": "nowhere", "outcome": "closed", "urls": 3 },
            ],
            "hosts": [{ "hostname": "ads.example.net", "urls": 6 }, { "hostname": "cdn.example.org", "urls": 1 }],
            "cross": [["3", "2"]], "crossTruncated": false,
        });
        read(&json.to_string()).expect("読める")
    }

    /// 行を、短い字にする（`p<id>`・畳んでいれば `+<隠れた数>`・束は `b<見つけたページ>:<理由>`）。
    fn keys(structure: &Structure, rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|row| match row {
                Row::Page {
                    page,
                    folded,
                    hidden,
                    ..
                } => {
                    let id = &structure.pages[*page].id;
                    if *folded {
                        format!("p{id}+{hidden}")
                    } else {
                        format!("p{id}")
                    }
                }
                Row::Bundle { from, outcome, .. } => {
                    format!("b{}:{outcome}", structure.pages[*from].id)
                }
            })
            .collect()
    }

    #[test]
    fn 行き先は_id_の形の時だけ組む() {
        assert_eq!(list_path("c-1").as_deref(), Some("/api/crawls/c-1/links"));
        assert_eq!(
            page_path("c-1", "42").as_deref(),
            Some("/api/crawls/c-1/links/42")
        );
        assert_eq!(list_path("a/b"), None);
        assert_eq!(page_path("c-1", "4x"), None);
        assert_eq!(page_path("c-1", ""), None);
        assert_eq!(page_path("c-1", "1234567890123456789"), None);
        assert_eq!(page_path("../x", "1"), None);
    }

    #[test]
    fn 内訳の帯は_0_の区切りを出さず_取れなかったと見送ったを_1_つにする() {
        let structure = small();
        let split = split(structure.summary.as_ref());
        let parts: Vec<(&str, &str, u64)> = split
            .parts
            .iter()
            .map(|part| (part.key.word(), part.kind.word(), part.n))
            .collect();
        assert_eq!(
            parts,
            [
                ("captured", "ok", 3),
                ("unfinished", "bad", 3),
                ("max_pages", "run", 5),
                ("skip", "muted", 7),
            ]
        );
        assert_eq!((split.total, split.hosts, split.nofollow), (18, 2, 4));
        assert_eq!(super::split(None), Split::default());
    }

    #[test]
    fn 木は_親の後に子_その後に束を並べ_畳んだページの下を出さない() {
        let structure = small();
        let open = layout(&structure, &BTreeSet::new());
        assert_eq!(
            keys(&structure, &open),
            [
                "p1",
                "p2",
                "p4",
                "b2:max_depth",
                "p3",
                "b1:max_pages",
                "b1:closed"
            ]
        );
        // 束は、見つけたページより 1 つ深い。
        assert!(matches!(
            open[3],
            Row::Bundle {
                depth: 2,
                urls: 9,
                ..
            }
        ));
        // 畳むと、下のページも、束も、出さない。隠れたページの数を持つ。
        let folded = layout(&structure, &BTreeSet::from(["2".to_owned()]));
        assert_eq!(
            keys(&structure, &folded),
            ["p1", "p2+1", "p3", "b1:max_pages", "b1:closed"]
        );
        let root = layout(&structure, &BTreeSet::from(["1".to_owned()]));
        assert_eq!(keys(&structure, &root), ["p1+3"]);
        // 畳める物の無いページは、畳んだ事にしない。
        let leaf = layout(&structure, &BTreeSet::from(["3".to_owned()]));
        assert_eq!(leaf, open);
        assert_eq!(
            foldable_below_seeds(&structure),
            BTreeSet::from(["2".to_owned()])
        );
        assert_eq!(folded_at_open(&structure), BTreeSet::new());
    }

    #[test]
    fn 親の行が無いページは起点と並べ_巡る親は出さない() {
        let json = json!({
            "recorded": false, "summary": null,
            "pages": [page("1", None, 0), page("5", Some("gone"), 2), page("6", Some("7"), 1), page("7", Some("6"), 1)],
        });
        let structure = read(&json.to_string()).expect("読める");
        assert!(!structure.recorded && structure.summary.is_none());
        assert_eq!(
            keys(&structure, &layout(&structure, &BTreeSet::new())),
            ["p1", "p5"]
        );
    }

    #[test]
    fn 行が多い木は_開いた時に_深さ_1_より下を畳む() {
        // 起点 1 枚・深さ 1 が 10 枚・それぞれの下に 6 枚（71 行）。
        let mut pages = vec![page("1", None, 0)];
        for top in 0..10 {
            let id = format!("{}", 10 + top);
            pages.push(page(&id, Some("1"), 1));
            for leaf in 0..6 {
                pages.push(page(&format!("{}", 100 + top * 10 + leaf), Some(&id), 2));
            }
        }
        let structure = read(&json!({ "pages": pages }).to_string()).expect("読める");
        let folded = folded_at_open(&structure);
        assert_eq!(folded.len(), 10);
        let rows = layout(&structure, &folded);
        assert_eq!(rows.len(), 11);
        assert!(matches!(
            rows[1],
            Row::Page {
                folded: true,
                hidden: 6,
                ..
            }
        ));
    }

    #[test]
    fn 行の字は_起点と同じ_origin_なら_path_から() {
        let structure = small();
        let origin = origin_of(&structure);
        assert_eq!(origin.as_deref(), Some("https://example.com"));
        let origin = origin.as_deref();
        assert_eq!(label("https://example.com/a/b?c=1", origin, 60), "/a/b?c=1");
        assert_eq!(
            label("https://example.com.evil.test/a", origin, 60),
            "https://example.com.evil.test/a"
        );
        assert_eq!(
            label("https://other.example/a", origin, 60),
            "https://other.example/a"
        );
        assert_eq!(label("https://example.com/abcdefghij", origin, 6), "/abcd…");
        assert_eq!(
            label("https://example.com/日本語のページ", origin, 5),
            "/日本語…"
        );
        assert_eq!(
            label("https://example.com/a", None, 60),
            "https://example.com/a"
        );
    }

    #[test]
    fn 出るリンクは_どうなったかごとに_決まった順で組にする() {
        let json = json!({
            "in": [{ "from": "1", "text": "top" }, { "from": 9, "text": "" }],
            "out": [
                { "seq": 0, "url": "https://example.com/a", "text": "A", "rule": 1, "outcome": "skip", "to": null },
                { "seq": 1, "url": "https://example.com/b", "text": "B", "rule": 1, "outcome": "followed", "to": "4" },
                { "seq": 2, "url": "https://example.com/c", "text": "C", "rule": null, "outcome": "new-word", "to": null },
                { "seq": 3, "url": "https://example.com/d", "text": "D", "rule": 1, "outcome": "followed", "to": 5 },
            ],
        });
        let links = read_page(&json.to_string()).expect("読める");
        assert_eq!(links.ins[1].from, "9");
        let groups = groups(&links.outs);
        let shape: Vec<(Outcome, Vec<&str>)> = groups
            .iter()
            .map(|(outcome, links)| {
                (
                    *outcome,
                    links.iter().map(|out| out.text.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(
            shape,
            [
                (Outcome::Followed, vec!["B", "D"]),
                (Outcome::Skip, vec!["A"])
            ]
        );
        assert_eq!(links.outs[3].to.as_deref(), Some("5"));
        assert_eq!(unknown(&links.outs), 1);
        assert!(Outcome::MaxDepth.opens() && !Outcome::Followed.opens());
        assert_eq!(read_page("{}"), Err(Unreadable("pageLinks.in".to_owned())));
    }

    #[test]
    fn 読めない答えは_欄を名指す() {
        assert_eq!(read("x"), Err(Unreadable("links".to_owned())));
        assert_eq!(read("{}"), Err(Unreadable("links.pages".to_owned())));
        assert_eq!(
            read(r#"{"pages":[{"id":"1","depth":0,"url":"https://example.com/"}]}"#),
            Err(Unreadable("links.pages[0].state".to_owned()))
        );
        assert_eq!(page_kind("failed"), Kind::Bad);
        assert_eq!(page_kind("new-word"), Kind::Run);
    }
}
