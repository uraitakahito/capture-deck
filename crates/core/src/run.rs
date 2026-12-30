//! 表の「新しいクロール」の、走らせるもの（capture scripts）の欄の決め。
//!
//! capture-workbench の画面の関数（`public/start.js`）と同じ決めを、ここに持つ（並べる試験で確かめる）: 起点で選べる
//! capture scripts・既定の顔ぶれ・走る順・送る `scripts`・宣言された変数と、送る `variables`・このクロール専用の script
//! （その場で書く TypeScript）の、型の検査を外す印・大きさ・下敷き。
//!
//! **綴りと長さは、検査しない**（名前・変数の名・値）。読めない物は、capture-ledger が 400 で言う。規則を 2 か所に
//! 持つと、片方だけが変わった日に、画面が通すのに capture-ledger が断る（または逆）形になる。
//!
//! capture-workbench と、わざと違える所:
//!
//! - 起点のホスト名（[`seed_hosts`]）は、`http://` と `https://` の行だけを読み、英字を小文字にするだけ（ブラウザの
//!   `URL` は、日本語のホスト名を punycode に直す）。日本語のホスト名の起点には、サイト用の capture scripts が合わない
//!   （選べない。名指して送れば、capture-ledger が決める）。
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::ledger::Unreadable;
use crate::reading::{Listed, Param};

/// 走る順の中で、このクロール専用の script の位置を指す印。capture script の id にはならない綴り（id は、英小文字で
/// 始まる）。
pub const INLINE_ROW: &str = "@inline";
/// 型の検査を外す印（1 行目に書く。ts-compile-service は、これを見て、構文だけを見る）。
pub const NOCHECK: &str = "// @ts-nocheck";
/// 書きかけの TypeScript を確かめる行き先（`POST`。本文は `{"source": …, "phase": …}`。capture-ledger は、行を立てない）。
pub const CHECK_PATH: &str = "/api/capture-scripts/check";
/// 書きかけの確かめを頼むまでに、欄が止まっているのを待つ長さ（秒）。
pub const SETTLE: f64 = 0.8;
/// capture-ledger が、このクロール専用の script に付ける id の頭（`inline-<名前>`）。
pub const INLINE_PREFIX: &str = "inline-";

/// 起点のホスト名の集合。
pub type Hosts = BTreeSet<String>;

/// 起点の欄から、ホスト名の集合（小文字。port と、名乗りの部分は落とす）。読めない行は、数えない（capture-ledger が
/// 400 で言う）。
pub fn seed_hosts(text: &str) -> Hosts {
    text.lines()
        .filter_map(|line| host_of(line.trim()))
        .collect()
}

fn host_of(line: &str) -> Option<String> {
    let head = |length: usize| line.get(..length).map(str::to_ascii_lowercase);
    let rest = if head(8).as_deref() == Some("https://") {
        &line[8..]
    } else if head(7).as_deref() == Some("http://") {
        &line[7..]
    } else {
        return None;
    };
    let authority = rest.split(['/', '?', '#', '\\']).next()?;
    let host_port = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let host = if host_port.starts_with('[') {
        // IPv6 の字（`[::1]:8080`）は、かっこまで。
        &host_port[..=host_port.find(']')?]
    } else {
        match host_port.rsplit_once(':') {
            Some((host, port)) if port.bytes().all(|byte| byte.is_ascii_digit()) => host,
            _ => host_port,
        }
    };
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

/// その capture script を、この起点で選べるか。対象サイト（`sites`）が無ければ、いつでも。在れば、対象サイトのどれかが、
/// 起点のホスト名に在る時（完全に同じ字。`example.com` と `www.example.com` は、別）。capture-ledger の決まりの写しで、
/// 正は capture-ledger（合わない物を名指せば、400 で断る）。
pub fn on_seed(script: &Listed, hosts: &Hosts) -> bool {
    script.sites.is_empty() || script.sites.iter().any(|site| hosts.contains(site))
}

/// 起点と、capture-ledger の既定（`enabled`）で決まる顔ぶれ（capture-ledger が、`scripts` を省いた頼みに選ぶ物と同じ）。
/// 並びは、capture-ledger の並び。
pub fn default_ids(scripts: &[Listed], hosts: &Hosts) -> Vec<String> {
    scripts
        .iter()
        .filter(|script| script.enabled && on_seed(script, hosts))
        .map(|script| script.id.clone())
        .collect()
}

/// このクロール専用の script（その場で書く TypeScript）の欄。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inline {
    /// 名前（capture-ledger は、`inline-<名前>` の id で走らせる）。
    pub name: String,
    /// 遷移の前に走らせるか（`preload`）。偽なら、読み込みの後（`behavior`）。
    pub preload: bool,
    /// 書いた TypeScript。**削らない**（capture-ledger が打つ sha256 は、書いた字の物）。
    pub source: String,
    /// 中身を、アーカイブに残さないか（`archive: "digest"`）。
    pub hidden: bool,
}

impl Inline {
    /// 書いたか。空白だけなら、書いていない。
    pub fn written(&self) -> bool {
        !self.source.trim().is_empty()
    }

    /// 走る時（capture-ledger の `phase`）。
    pub fn phase(&self) -> &'static str {
        if self.preload { "preload" } else { "behavior" }
    }

    /// 書きかけの確かめの本文。書いていなければ、無い（訊かない）。
    pub fn check_body(&self) -> Option<String> {
        self.written()
            .then(|| json!({ "phase": self.phase(), "source": self.source }).to_string())
    }
}

/// 送る `scripts` の 1 つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    /// 登録済みの capture script（id）。
    Catalog(String),
    /// このクロール専用の script。
    Inline {
        name: String,
        phase: &'static str,
        source: String,
        hidden: bool,
    },
}

impl Item {
    /// capture-ledger へ送る形。「中身をアーカイブに残さない」は、入れた時だけ `archive: "digest"` を送る（外した時は、
    /// 鍵ごと送らない）。
    pub fn json(&self) -> Value {
        match self {
            Self::Catalog(id) => json!({ "catalog": id }),
            Self::Inline {
                name,
                phase,
                source,
                hidden,
            } => {
                let mut inline = json!({ "name": name, "phase": phase, "source": source });
                if *hidden {
                    inline["archive"] = json!("digest");
                }
                json!({ "inline": inline })
            }
        }
    }
}

/// 宣言の種類（capture scripts の `params` の `kind`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// クロールごとの変数（値を、欄に書く）。
    Variable,
    /// シークレット（値は、ここには書かない。Windmill の変数に、人が置く）。
    Secret,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Variable => "variable",
            Self::Secret => "secret",
        }
    }
}

/// シークレットの値を、WARC に残すか。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Keeping {
    /// 隠す（宣言が、残すと言っていない）。
    Hide,
    /// 残す（`archive: "keep"`）。
    Keep,
    /// 知らない値（隠す・残すの、どちらにも倒さずに、そのまま見せる）。
    Other(String),
}

/// 欄に出す宣言 1 つ（同じ名前は、1 つにまとめた物）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declared {
    pub name: String,
    /// 必須か（どれかの宣言が必須なら、必須）。
    pub required: bool,
    /// 説明（最初の宣言の物）。
    pub summary: String,
    /// 選べる値（最初の宣言の `schema.enum`。無ければ、空: 字の欄）。
    pub choices: Vec<String>,
    /// WARC に残すか（シークレットだけ）。
    pub keeping: Option<Keeping>,
    /// 宣言した物の id（このクロール専用の script は [`INLINE_ROW`]）。
    pub by: Vec<String>,
}

fn declared_of<'a>(
    sources: impl Iterator<Item = (&'a str, &'a [Param])>,
    kind: Kind,
) -> Vec<Declared> {
    let mut out: Vec<Declared> = Vec::new();
    for (id, params) in sources {
        for param in params.iter().filter(|param| param.kind == kind.name()) {
            if let Some(seen) = out.iter_mut().find(|seen| seen.name == param.name) {
                seen.required = seen.required || param.required;
                seen.by.push(id.to_owned());
                continue;
            }
            out.push(Declared {
                name: param.name.clone(),
                required: param.required,
                summary: param.summary.clone(),
                choices: param.choices.clone(),
                keeping: (kind == Kind::Secret).then(|| match param.archive.as_deref() {
                    None => Keeping::Hide,
                    Some("keep") => Keeping::Keep,
                    Some(other) => Keeping::Other(other.to_owned()),
                }),
                by: vec![id.to_owned()],
            });
        }
    }
    out
}

/// 「走らせるもの」の欄の様子。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    /// 人が動かした、走る順（[`INLINE_ROW`] と、capture script の id の並び）。動かす前は、無い（このクロール専用の
    /// script が先頭で、capture scripts は、capture-ledger の並び）。
    pub moved: Option<Vec<String>>,
    /// 人が付け外しした選び（id → 付けたか）。覚えていない id は、capture-ledger の既定（`enabled`）のとおり。
    pub chosen: BTreeMap<String, bool>,
    /// このクロール専用の script。
    pub inline: Inline,
    /// 人が書いた、クロールごとの変数の値（名前 → 字）。宣言から外れた名前の値も、残す（選び直せば、欄に戻る）。
    pub values: BTreeMap<String, String>,
}

impl Run {
    /// その capture script を、走らせると選んでいるか（人が付け外ししていれば、それに従う）。
    pub fn wants(&self, script: &Listed) -> bool {
        self.chosen
            .get(&script.id)
            .copied()
            .unwrap_or(script.enabled)
    }

    /// 選んだ物（起点に合い、選びの付いた物の id。capture-ledger の並び）。
    pub fn picked(&self, scripts: &[Listed], hosts: &Hosts) -> Vec<String> {
        scripts
            .iter()
            .filter(|script| on_seed(script, hosts) && self.wants(script))
            .map(|script| script.id.clone())
            .collect()
    }

    /// 走る順の並び（[`INLINE_ROW`] と、capture script の id）。人が動かした後は、人の決めた順を保ち、capture-ledger に
    /// 新しく現れた id は、後ろへ足す。選びの外れた行も、順の中に居る（付け直せば、元の位置に戻る）。
    pub fn order(&self, scripts: &[Listed]) -> Vec<String> {
        let ids = || scripts.iter().map(|script| script.id.as_str());
        match &self.moved {
            None => std::iter::once(INLINE_ROW)
                .chain(ids())
                .map(str::to_owned)
                .collect(),
            Some(moved) => moved
                .iter()
                .map(String::as_str)
                .filter(|id| *id == INLINE_ROW || ids().any(|known| known == *id))
                .chain(ids().filter(|id| !moved.iter().any(|row| row == id)))
                .map(str::to_owned)
                .collect(),
        }
    }

    /// 走る物を、走る順に（画面で、番号の付く行）。起点に合って、選びの付いた capture scripts と、読み込みの後に走る
    /// 「このクロール専用の script」。遷移の前に走る「このクロール専用の script」は、入らない（ページの読み込みより
    /// 前に入るので、順を選ぶ意味が無い。送る時は、先頭）。
    pub fn live(&self, scripts: &[Listed], hosts: &Hosts) -> Vec<String> {
        let picked = self.picked(scripts, hosts);
        self.order(scripts)
            .into_iter()
            .filter(|id| {
                if id == INLINE_ROW {
                    self.inline.written() && !self.inline.preload
                } else {
                    picked.contains(id)
                }
            })
            .collect()
    }

    /// 走る物 `id` を、`delta`（-1 か 1）だけ動かした順。相手は、隣の走る物で、間の走らない行（選びの外れた行など）は、
    /// その位置に残る。端を越えるなら、同じ順。
    pub fn moved_by(
        &self,
        scripts: &[Listed],
        hosts: &Hosts,
        id: &str,
        delta: isize,
    ) -> Vec<String> {
        let order = self.order(scripts);
        let live = self.live(scripts, hosts);
        // 走っていない物を名指した時の番号は、capture-workbench と同じく、-1 から数える。
        let at = live
            .iter()
            .position(|row| row == id)
            .map_or(-1, |at| isize::try_from(at).unwrap_or(isize::MAX));
        let Some(other) = usize::try_from(at.saturating_add(delta))
            .ok()
            .and_then(|at| live.get(at))
        else {
            return order;
        };
        order
            .iter()
            .map(|row| {
                if row == id {
                    other.clone()
                } else if row == other {
                    id.to_owned()
                } else {
                    row.clone()
                }
            })
            .collect()
    }

    /// 人が付けたのに、起点に合わなくて走らない capture scripts（サイト用）。走る列に「走らない」で残す（黙って外さ
    /// ない）。既定で入るサイト用の物（人が付け外ししていない物）は、数えない。
    pub fn stranded(&self, scripts: &[Listed], hosts: &Hosts) -> Vec<String> {
        scripts
            .iter()
            .filter(|script| self.chosen.get(&script.id) == Some(&true) && !on_seed(script, hosts))
            .map(|script| script.id.clone())
            .collect()
    }

    /// 走る列の行（走る順のまま）: 走る物（番号の付く行。`true`）と、走らない物（[`Run::stranded`]。`false`）。
    pub fn rows(&self, scripts: &[Listed], hosts: &Hosts) -> Vec<(String, bool)> {
        let live = self.live(scripts, hosts);
        let stranded = self.stranded(scripts, hosts);
        self.order(scripts)
            .into_iter()
            .filter_map(|id| {
                let runs = live.contains(&id);
                (runs || stranded.contains(&id)).then_some((id, runs))
            })
            .collect()
    }

    /// 起点で入った、サイト用の capture script か（「起点で足した」の印）。既定に入り、起点に合い、人が付け外しして
    /// いない物。人が選ばなくても走る事を、印で言う。
    pub fn added_by_seed(&self, script: &Listed, hosts: &Hosts) -> bool {
        !script.sites.is_empty()
            && script.enabled
            && on_seed(script, hosts)
            && !self.chosen.contains_key(&script.id)
    }

    /// 送る `scripts`。**既定のまま（走る capture scripts が、既定の顔ぶれと同じ物を、同じ順で、このクロール専用の script
    /// が空）なら、送らない**（`None`）。capture-ledger も、起点から、同じ物を同じ順で選ぶので、省いても、走る物は
    /// 変わらない。
    ///
    /// 送る時は、画面の番号の順で、遷移の前に走る「このクロール専用の script」だけ、先頭に。みな外せば、空の並び
    /// （何も走らせない）。名前は、前後の空白だけ落とす。
    pub fn scripts_of(&self, scripts: &[Listed], hosts: &Hosts) -> Option<Vec<Item>> {
        let live = self.live(scripts, hosts);
        let written = self.inline.written();
        if !written && live == default_ids(scripts, hosts) {
            return None;
        }
        let item = || Item::Inline {
            name: self.inline.name.trim().to_owned(),
            phase: self.inline.phase(),
            source: self.inline.source.clone(),
            hidden: self.inline.hidden,
        };
        let first = (written && self.inline.preload).then(item);
        let rest = live.into_iter().map(|id| {
            if id == INLINE_ROW {
                item()
            } else {
                Item::Catalog(id)
            }
        });
        Some(first.into_iter().chain(rest).collect())
    }

    /// 欄に出す宣言。選んだ capture scripts の宣言の前に、このクロール専用の script が宣言した物（`inline_params`。
    /// 書きかけの確かめの答え）を足す。**欄が空なら、足さない**（消した TypeScript の答えを、残さない）。同じ名前は、
    /// 1 つにまとめる（名前の空間は、1 クロールに 1 つ）。
    pub fn declared(
        &self,
        scripts: &[Listed],
        hosts: &Hosts,
        inline_params: &[Param],
        kind: Kind,
    ) -> Vec<Declared> {
        let picked = self.picked(scripts, hosts);
        let inline = self.inline.written().then_some((INLINE_ROW, inline_params));
        let chosen = scripts
            .iter()
            .filter(|script| picked.contains(&script.id))
            .map(|script| (script.id.as_str(), script.params.as_slice()));
        declared_of(inline.into_iter().chain(chosen), kind)
    }

    /// 送る `variables`: **宣言された名前のうち、欄に値の在る物だけ**。空白だけの欄は、送らない（送れば、capture script
    /// は「無い」ではなく、空の字を読む）。値は、削らない。宣言から外れた名前の値は、送らない。
    pub fn variables(&self, declared: &[Declared]) -> Vec<(String, String)> {
        declared
            .iter()
            .filter_map(|one| {
                let value = self.values.get(&one.name)?;
                (!value.trim().is_empty()).then(|| (one.name.clone(), value.clone()))
            })
            .collect()
    }
}

/// 書きかけの確かめの答えのうち、画面が使う所。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    /// 宣言された変数とシークレット。
    pub params: Vec<Param>,
    /// **欄が出ない訳**になる誤り（code と文）: 宣言を読めない（`BH0002`）・遷移の前では宣言できない（`BH0004`）。
    /// ふつうの型の誤りは、言わない（書いている途中の TypeScript は、たいてい誤りを持ち、走らせれば、compile の段が言う）。
    pub blocking: Vec<(String, String)>,
}

/// 書きかけの確かめの答え（`{"params": […], "diagnostics": […]}`）を読む。
pub fn checked(json: &str) -> Result<Checked, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("check".to_owned()))?;
    let params = body
        .get("params")
        .and_then(Value::as_array)
        .ok_or_else(|| Unreadable("check.params".to_owned()))?;
    let text = |value: &Value, name: &str| match value.get(name) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    };
    let blocking = body
        .get("diagnostics")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .map(|one| (text(one, "code"), text(one, "message")))
        .filter(|(code, _)| code == "BH0002" || code == "BH0004")
        .collect();
    Ok(Checked {
        params: params.iter().filter_map(Param::read).collect(),
        blocking,
    })
}

/// 欄の下の 1 行の中身。行の数は、TypeScript の物。大きさは、送る本文の物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub lines: usize,
    pub bytes: usize,
    /// 上限に対する割合（上限を知らなければ、無い）。
    pub percent: Option<u32>,
    /// 上限を越えたか（越えたら、始められない）。
    pub over: bool,
}

/// 欄の下の 1 行。`bytes` は、送る本文の大きさ（server の門と同じ数え方: JSON にして、UTF-8 で数えた byte）。`limit` は、
/// 書く道の上限（`/healthz` の `writeLimit`。知らなければ、止めない: 門が 413 で言う）。
pub fn size_of(source: &str, bytes: usize, limit: Option<usize>) -> Size {
    let percent = limit.filter(|limit| *limit > 0).map(|limit| {
        // 四捨五入（JavaScript の `Math.round`）。
        let rounded = (bytes as u128 * 200 + limit as u128) / (limit as u128 * 2);
        u32::try_from(rounded.min(100)).unwrap_or(100)
    });
    Size {
        lines: if source.is_empty() {
            0
        } else {
            source.split('\n').count()
        },
        bytes,
        percent,
        over: limit.is_some_and(|limit| bytes > limit),
    }
}

/// 1 行目が、型の検査を外す印か。行の頭と終わりの空白は、許す。2 行目より後の印は、数えない。
pub fn has_nocheck(source: &str) -> bool {
    source.split('\n').next().unwrap_or_default().trim() == NOCHECK
}

/// 「型を検査しない」の選びに合わせて、1 行目の印を足し引きした TypeScript。**ほかの行は、触らない**（見えている物が、
/// 送る物）。
pub fn with_nocheck(source: &str, on: bool) -> String {
    if on == has_nocheck(source) {
        return source.to_owned();
    }
    if on {
        return format!("{NOCHECK}\n{source}");
    }
    source
        .split_once('\n')
        .map_or_else(String::new, |(_, rest)| rest.to_owned())
}

/// capture script 1 本を、このクロール専用の script の下敷きにした TypeScript と、替えた行の番号（1 から）。
///
/// **替えるのは、1 つの形だけ**: `__bh.opts["<id>"]` の id を、`inline-<名前>` に。capture-ledger は、このクロール専用の
/// script を `inline-<名前>` の id で走らせ、設定も、その id の下に置くので、替えないと、元の id の設定を読む。ほかの
/// 綴り（ログの字・コメント・`__bh.` の無い `opts["…"]`・別の id）は、触らない。
pub fn as_template(source: &str, from_id: &str, name: &str) -> (String, Vec<usize>) {
    let from = format!("__bh.opts[\"{from_id}\"]");
    let into = format!("__bh.opts[\"{INLINE_PREFIX}{name}\"]");
    let mut changed = Vec::new();
    let lines: Vec<String> = source
        .split('\n')
        .enumerate()
        .map(|(at, line)| {
            let out = line.replace(&from, &into);
            if out != line {
                changed.push(at + 1);
            }
            out
        })
        .collect();
    (lines.join("\n"), changed)
}

/// 下敷きにした時の、このクロール専用の script の名前: 欄に書いてあれば、それ（前後の空白を落とす）。無ければ、
/// `my-<元の id>`。
pub fn template_name(written: &str, from_id: &str) -> String {
    match written.trim() {
        "" => format!("my-{from_id}"),
        name => name.to_owned(),
    }
}

/// クロール 1 本の、このクロール専用の script を引く行き先（`GET /api/crawls/<id>/inline/<名前>`。「欄に戻す」）。
/// クロールの id と、名前が、行き先に書ける形でなければ、無い。
pub fn inline_path(crawl: &str, name: &str) -> Option<String> {
    (crate::screen::is_id(crawl) && is_inline_name(name))
        .then(|| format!("/api/crawls/{crawl}/inline/{name}"))
}

/// このクロール専用の script の名前として、行き先に書ける形か（英小文字で始まる、英小文字・数字・`-` の 57 字まで。
/// capture-ledger の決まりと同じ形）。
pub fn is_inline_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    name.len() <= 57
        && bytes.next().is_some_and(|byte| byte.is_ascii_lowercase())
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// 「欄に戻す」の答え（`{"name": …, "phase": …, "source": …}`）から、走る時が遷移の前か（`preload`）と、TypeScript。
pub fn inline_back(json: &str) -> Result<(bool, String), Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("inline".to_owned()))?;
    let source = body
        .get("source")
        .and_then(Value::as_str)
        .ok_or_else(|| Unreadable("inline.source".to_owned()))?;
    let preload = body.get("phase").and_then(Value::as_str) == Some("preload");
    Ok((preload, source.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(id: &str, sites: &[&str], enabled: bool) -> Listed {
        Listed {
            id: id.to_owned(),
            version: 1,
            sha256: String::new(),
            sites: sites.iter().map(|site| (*site).to_owned()).collect(),
            enabled,
            params: Vec::new(),
        }
    }

    fn param(name: &str, kind: &str, required: bool) -> Param {
        Param {
            name: name.to_owned(),
            kind: kind.to_owned(),
            required,
            summary: String::new(),
            choices: Vec::new(),
            archive: None,
        }
    }

    fn catalogue() -> Vec<Listed> {
        vec![
            script("autoscroll", &[], true),
            script("consent", &["shop.example.com"], true),
            script("lazy", &[], false),
        ]
    }

    #[test]
    fn 起点のホスト名は_小文字で_port_と名乗りを落とす() {
        let hosts = seed_hosts(
            " https://Example.COM:8443/a?b#c \nexample.org\nhttp://user:pw@shop.example.com\n\nHTTPS://[::1]:8080/x\nftp://files.example.com/\nhttps://\n",
        );
        assert_eq!(
            hosts.into_iter().collect::<Vec<_>>(),
            ["[::1]", "example.com", "shop.example.com"]
        );
    }

    #[test]
    fn 既定のままなら_scripts_を送らない() {
        let scripts = catalogue();
        let none = Hosts::new();
        let shop = seed_hosts("https://shop.example.com/");
        let run = Run::default();
        // 起点に合わないサイト用の物は、既定に入らない。合えば、入る（「起点で足した」）。
        assert_eq!(default_ids(&scripts, &none), ["autoscroll"]);
        assert_eq!(default_ids(&scripts, &shop), ["autoscroll", "consent"]);
        assert!(run.added_by_seed(&scripts[1], &shop) && !run.added_by_seed(&scripts[1], &none));
        assert_eq!(run.scripts_of(&scripts, &none), None);
        assert_eq!(run.scripts_of(&scripts, &shop), None);
        // カタログが無くても（読めていなくても）、送らない。
        assert_eq!(run.scripts_of(&[], &none), None);
    }

    #[test]
    fn 選びを替えると_走る順のとおりに送り_みな外すと_空の並びを送る() {
        let scripts = catalogue();
        let hosts = Hosts::new();
        let mut run = Run::default();
        run.chosen.insert("lazy".to_owned(), true);
        assert_eq!(
            run.scripts_of(&scripts, &hosts),
            Some(vec![
                Item::Catalog("autoscroll".to_owned()),
                Item::Catalog("lazy".to_owned())
            ])
        );
        // 順を動かす: lazy を、上へ。
        run.moved = Some(run.moved_by(&scripts, &hosts, "lazy", -1));
        assert_eq!(run.live(&scripts, &hosts), ["lazy", "autoscroll"]);
        // 端を越える動きは、同じ順。
        assert_eq!(
            run.moved_by(&scripts, &hosts, "lazy", -1),
            run.order(&scripts)
        );
        // 人が付けたのに、起点に合わない物は、走らない行として、順の中の、その位置に残る（動かしたのは、隣の走る物と
        // だけ。間の走らない行は、動かない）。
        run.chosen.insert("consent".to_owned(), true);
        assert_eq!(run.stranded(&scripts, &hosts), ["consent"]);
        assert_eq!(
            run.rows(&scripts, &hosts),
            [
                ("lazy".to_owned(), true),
                ("consent".to_owned(), false),
                ("autoscroll".to_owned(), true)
            ]
        );
        // みな外す: 何も走らせない（空の並びを送る）。
        let mut none = Run::default();
        none.chosen.insert("autoscroll".to_owned(), false);
        assert_eq!(none.scripts_of(&scripts, &hosts), Some(Vec::new()));
    }

    #[test]
    fn このクロール専用の_script_は_遷移の前なら先頭に_読み込みの後なら走る順の位置に送る() {
        let scripts = catalogue();
        let hosts = Hosts::new();
        let mut run = Run {
            inline: Inline {
                name: " probe ".to_owned(),
                preload: false,
                source: "  (() => {})();\n".to_owned(),
                hidden: true,
            },
            ..Run::default()
        };
        let item = Item::Inline {
            name: "probe".to_owned(),
            phase: "behavior",
            source: "  (() => {})();\n".to_owned(),
            hidden: true,
        };
        assert_eq!(
            run.scripts_of(&scripts, &hosts),
            Some(vec![item.clone(), Item::Catalog("autoscroll".to_owned())])
        );
        assert_eq!(
            item.json(),
            json!({ "inline": { "name": "probe", "phase": "behavior", "source": "  (() => {})();\n", "archive": "digest" } })
        );
        // 走る順を、後ろへ。
        run.moved = Some(run.moved_by(&scripts, &hosts, INLINE_ROW, 1));
        assert_eq!(run.live(&scripts, &hosts), ["autoscroll", INLINE_ROW]);
        // 遷移の前に走らせる: 走る順には入らず、送る時は、先頭。
        run.inline.preload = true;
        run.inline.hidden = false;
        assert_eq!(run.live(&scripts, &hosts), ["autoscroll"]);
        let sent = run.scripts_of(&scripts, &hosts).expect("送る");
        assert_eq!(
            sent[0].json(),
            json!({ "inline": { "name": "probe", "phase": "preload", "source": "  (() => {})();\n" } })
        );
        assert_eq!(sent[1], Item::Catalog("autoscroll".to_owned()));
        // 空白だけの欄は、書いていない。
        run.inline.source = " \n".to_owned();
        assert_eq!(run.inline.check_body(), None);
        assert_eq!(run.scripts_of(&scripts, &hosts), None);
    }

    #[test]
    fn 宣言は_同じ名前を_1_つにまとめ_値の在る変数だけを送る() {
        let mut scripts = catalogue();
        scripts[0].params = vec![
            param("query", "variable", false),
            param("token", "secret", false),
        ];
        scripts[2].params = vec![
            param("query", "variable", true),
            param("depth", "variable", false),
            Param {
                archive: Some("keep".to_owned()),
                ..param("token", "secret", true)
            },
        ];
        let hosts = Hosts::new();
        let mut run = Run::default();
        // 選んでいない物（lazy）の宣言は、出ない。
        let declared = run.declared(&scripts, &hosts, &[], Kind::Variable);
        assert_eq!(
            declared
                .iter()
                .map(|one| (one.name.as_str(), one.required))
                .collect::<Vec<_>>(),
            [("query", false)]
        );
        run.chosen.insert("lazy".to_owned(), true);
        let declared = run.declared(&scripts, &hosts, &[], Kind::Variable);
        assert_eq!(
            declared
                .iter()
                .map(|one| (one.name.as_str(), one.required, one.by.clone()))
                .collect::<Vec<_>>(),
            [
                (
                    "query",
                    true,
                    vec!["autoscroll".to_owned(), "lazy".to_owned()]
                ),
                ("depth", false, vec!["lazy".to_owned()])
            ]
        );
        // シークレットの「WARC に残すか」は、最初の宣言の物。
        let secrets = run.declared(&scripts, &hosts, &[], Kind::Secret);
        assert_eq!(
            secrets
                .iter()
                .map(|one| (one.name.as_str(), one.required, one.keeping.clone()))
                .collect::<Vec<_>>(),
            [("token", true, Some(Keeping::Hide))]
        );
        // このクロール専用の script の宣言は、書いた時だけ、頭に足す。
        let inline = [param("depth", "variable", true)];
        assert_eq!(
            run.declared(&scripts, &hosts, &inline, Kind::Variable)
                .len(),
            2
        );
        run.inline.source = "(() => {})();".to_owned();
        let declared = run.declared(&scripts, &hosts, &inline, Kind::Variable);
        assert_eq!(
            declared
                .iter()
                .map(|one| (one.name.as_str(), one.required))
                .collect::<Vec<_>>(),
            [("depth", true), ("query", true)]
        );
        // 送るのは、宣言された名前のうち、値の在る物だけ（空白だけの欄・宣言に無い名前は、送らない。値は、削らない）。
        run.values.insert("query".to_owned(), " 語 ".to_owned());
        run.values.insert("depth".to_owned(), "  ".to_owned());
        run.values.insert("gone".to_owned(), "x".to_owned());
        assert_eq!(
            run.variables(&declared),
            [("query".to_owned(), " 語 ".to_owned())]
        );
    }

    #[test]
    fn 書きかけの確かめの答えは_宣言と_欄が出ない訳だけを取る() {
        let read = checked(
            r#"{"params":[{"name":"query","kind":"variable","required":true,"summary":"語","schema":{"enum":["a","b"]}},{"kind":"secret"}],
                "diagnostics":[{"code":"TS2304","message":"Cannot find name"},{"code":"BH0002","message":"cannot read defineParams"},{"code":"BH0004","message":"preload cannot declare"}]}"#,
        )
        .expect("読める");
        assert_eq!(read.params.len(), 1);
        assert_eq!(
            (
                read.params[0].name.as_str(),
                read.params[0].required,
                read.params[0].choices.as_slice()
            ),
            ("query", true, &["a".to_owned(), "b".to_owned()][..])
        );
        assert_eq!(
            read.blocking,
            [
                ("BH0002".to_owned(), "cannot read defineParams".to_owned()),
                ("BH0004".to_owned(), "preload cannot declare".to_owned())
            ]
        );
        assert!(checked(r#"{"error":"ts-compile unreachable"}"#).is_err());
    }

    #[test]
    fn 大きさの行は_行の数と_上限に対する割合を言う() {
        assert_eq!(
            size_of("", 10, None),
            Size {
                lines: 0,
                bytes: 10,
                percent: None,
                over: false
            }
        );
        let size = size_of("a\nb\n", 1234, Some(1000));
        assert_eq!((size.lines, size.percent, size.over), (3, Some(100), true));
        // 割合は、四捨五入（0.5 は、上へ）。
        assert_eq!(size_of("a", 5, Some(1000)).percent, Some(1));
        assert_eq!(size_of("a", 4, Some(1000)).percent, Some(0));
        assert!(!size_of("a", 1000, Some(1000)).over);
    }

    #[test]
    fn 型の検査を外す印は_1_行目だけを足し引きする() {
        assert!(has_nocheck("  // @ts-nocheck \nx"));
        assert!(!has_nocheck("x\n// @ts-nocheck"));
        assert_eq!(with_nocheck("x\ny", true), "// @ts-nocheck\nx\ny");
        assert_eq!(with_nocheck("// @ts-nocheck\nx\ny", false), "x\ny");
        assert_eq!(with_nocheck("// @ts-nocheck", false), "");
        assert_eq!(with_nocheck("x", false), "x");
        assert_eq!(with_nocheck("// @ts-nocheck\nx", true), "// @ts-nocheck\nx");
    }

    #[test]
    fn 下敷きは_設定を読む_id_だけを替える() {
        let source = "const o = __bh.opts[\"autoscroll\"];\n// opts[\"autoscroll\"]\n__bh.opts[\"other\"]; __bh.opts[\"autoscroll\"].x; __bh.opts[\"autoscroll\"]";
        let (out, changed) = as_template(source, "autoscroll", "mine");
        assert_eq!(
            out,
            "const o = __bh.opts[\"inline-mine\"];\n// opts[\"autoscroll\"]\n__bh.opts[\"other\"]; __bh.opts[\"inline-mine\"].x; __bh.opts[\"inline-mine\"]"
        );
        assert_eq!(changed, [1, 3]);
        assert_eq!(template_name("  ", "autoscroll"), "my-autoscroll");
        assert_eq!(template_name(" mine ", "autoscroll"), "mine");
    }

    #[test]
    fn 欄に戻す行き先は_id_と名前の形を確かめる() {
        let crawl = "00000000-0000-4000-8000-000000000001";
        assert_eq!(
            inline_path(crawl, "probe-2").as_deref(),
            Some("/api/crawls/00000000-0000-4000-8000-000000000001/inline/probe-2")
        );
        for name in ["", "Probe", "2x", "a/b", "a?b", &"a".repeat(58)] {
            assert_eq!(inline_path(crawl, name), None, "{name}");
        }
        assert_eq!(inline_path("../x", "probe"), None);
        assert_eq!(
            inline_back(r#"{"name":"probe","phase":"preload","source":"x\n","sha256":"…"}"#),
            Ok((true, "x\n".to_owned()))
        );
        assert!(inline_back(r#"{"phase":"behavior"}"#).is_err());
    }
}
