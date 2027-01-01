//! Capture scripts を読む画面（`/capture-scripts[/…]`）: 登録済みの capture scripts の一覧・バージョンの並び・1 つのバージョンの本文と、
//! 受け皿の型（`host.d.ts`）。
//!
//! 読むだけ。capture scripts を取り込むのも、既定のバージョンを決めるのも、capture-ledger。ここが決めるのは、URL の形・
//! 行き先・一覧の組・どのバージョンを出すか・そのバージョンと既定の関係の言い方。決めは、capture-workbench の `public/reading.js` と
//! 同じ。
//!
//! capture-workbench と、わざと違える所:
//! - capture scripts の id は、ほかの画面と同じ形の絞り（[`crate::screen::is_id`]。英数字と `-`）で読む（capture-workbench は、
//!   `/@:~` のほかの字を、符号を解いて受ける）。capture-ledger の id は、小文字の英数字と `-` だけ。
//! - バージョンと行の番号は、`u32` に収まる数だけ。
use serde_json::Value;

use crate::ledger::{Unreadable, epoch_ms};
use crate::screen::is_id;

/// 登録済みの capture scripts の一覧を訊く行き先と、受け皿の型を訊く行き先。
pub const LIST_PATH: &str = "/api/capture-scripts";
pub const TYPES_PATH: &str = "/api/host-types";

/// バージョンの一覧を訊く行き先。id の形でなければ、`None`。
pub fn versions_path(id: &str) -> Option<String> {
    is_id(id).then(|| format!("{LIST_PATH}/{id}/versions"))
}

/// 1 つのバージョンを訊く行き先。
pub fn version_path(id: &str, version: u32) -> Option<String> {
    Some(format!("{}/{version}", versions_path(id)?))
}

/// 読む物。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// 受け皿の型（`host.d.ts`）。
    Types { line: Option<u32> },
    /// capture script。バージョンを省けば、「いま既定で走るバージョン」。`sha` は、「このクロールが走らせた物」の sha256 の頭
    /// （クロールの「読む」だけが付ける。バージョンの番号は、消して足し直すと、別の中身に使い回される）。
    Script {
        id: String,
        version: Option<u32>,
        sha: Option<String>,
        line: Option<u32>,
    },
}

/// 数字だけの字を、数にする。
fn number(text: &str) -> Option<u32> {
    (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

impl Target {
    /// 画面の path の、`/capture-scripts/` より後ろ（`<id>[@<バージョン>[~<sha の頭>]][:<行>]`・`types/host.d.ts[:<行>]`）。
    /// バージョンが無ければ、sha は書かない。
    pub fn tail(&self) -> String {
        let (mut tail, line) = match self {
            Self::Types { line } => ("types/host.d.ts".to_owned(), line),
            Self::Script {
                id,
                version,
                sha,
                line,
            } => {
                let mut tail = id.clone();
                if let Some(version) = version {
                    tail.push_str(&format!("@{version}"));
                    if let Some(sha) = sha {
                        tail.push_str(&format!("~{sha}"));
                    }
                }
                (tail, line)
            }
        };
        if let Some(line) = line {
            tail.push_str(&format!(":{line}"));
        }
        tail
    }

    /// [`Target::tail`] の逆。`parts` は、path の `/capture-scripts/` より後ろを、`/` で分けた物。合わなければ、`None`。
    pub fn parse(parts: &[&str]) -> Option<Self> {
        let (last, types) = match parts {
            ["types", last] => (*last, true),
            [last] => (*last, false),
            _ => return None,
        };
        // 行（`:<数字>`）を、後ろから外す。
        let (head, line) = match last.split_once(':') {
            Some((head, line)) => (head, Some(number(line)?)),
            None => (last, None),
        };
        if types {
            return (head == "host.d.ts").then_some(Self::Types { line });
        }
        let (id, version, sha) = match head.split_once('@') {
            None => (head, None, None),
            Some((id, rest)) => match rest.split_once('~') {
                None => (id, Some(number(rest)?), None),
                Some((version, sha)) => {
                    let hex = (6..=64).contains(&sha.len())
                        && sha
                            .bytes()
                            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
                    (
                        id,
                        Some(number(version)?),
                        Some(hex.then(|| sha.to_owned())?),
                    )
                }
            },
        };
        is_id(id).then(|| Self::Script {
            id: id.to_owned(),
            version,
            sha,
            line,
        })
    }

    /// 行だけを替えた物。
    pub fn with_line(&self, line: Option<u32>) -> Self {
        match self {
            Self::Types { .. } => Self::Types { line },
            Self::Script {
                id, version, sha, ..
            } => Self::Script {
                id: id.clone(),
                version: *version,
                sha: sha.clone(),
                line,
            },
        }
    }

    /// 名指した行。
    pub fn line(&self) -> Option<u32> {
        match self {
            Self::Types { line } | Self::Script { line, .. } => *line,
        }
    }
}

/// 一覧の 1 行（id ごとに 1 つ。既定で走るバージョンか、無ければ、いちばん新しいバージョン）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub id: String,
    pub version: u32,
    pub sha256: String,
    /// 対象サイト（在れば、起点がそのサイトの時だけ、既定で走る）。
    pub sites: Vec<String>,
    /// 既定の顔ぶれに入るか。
    pub enabled: bool,
    /// 宣言した、クロールごとの値（変数とシークレット）。
    pub params: Vec<Param>,
}

/// capture script が宣言した、クロールごとの値 1 つ（capture-scripts の `catalog.json` の `params`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Param {
    pub name: String,
    /// 種類（`variable` か `secret`。知らない字は、そのまま持つ: どちらの欄にも出ない）。
    pub kind: String,
    pub required: bool,
    /// 説明（無ければ、空）。
    pub summary: String,
    /// 選べる値（`schema.enum`。無ければ、空）。
    pub choices: Vec<String>,
    /// シークレットの値を、WARC に残すか（`keep`。宣言が言わなければ、無い: 隠す）。
    pub archive: Option<String>,
}

impl Param {
    /// 宣言 1 つを読む。名前の無い物は、読まない。
    pub fn read(value: &Value) -> Option<Self> {
        let choices = value
            .get("schema")
            .and_then(|schema| schema.get("enum"))
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .filter_map(|choice| choice.as_str().map(str::to_owned))
            .collect();
        Some(Self {
            name: text(value, "name")?,
            kind: text(value, "kind").unwrap_or_default(),
            required: value.get("required").and_then(Value::as_bool) == Some(true),
            summary: text(value, "summary").unwrap_or_default(),
            choices,
            archive: text(value, "archive"),
        })
    }
}

fn params_of(value: &Value) -> Vec<Param> {
    value
        .get("params")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter_map(Param::read)
        .collect()
}

fn text(value: &Value, name: &str) -> Option<String> {
    value.get(name).and_then(Value::as_str).map(str::to_owned)
}

fn version_of(value: &Value) -> Option<u32> {
    value
        .get("version")
        .and_then(Value::as_u64)
        .and_then(|version| u32::try_from(version).ok())
}

fn sites_of(value: &Value) -> Vec<String> {
    value
        .get("sites")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter_map(|site| site.as_str().map(str::to_owned))
        .collect()
}

/// `GET /api/capture-scripts` の答え（`{"scripts": [...]}`）を読む。
pub fn list(json: &str) -> Result<Vec<Listed>, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("scripts".to_owned()))?;
    body.get("scripts")
        .and_then(Value::as_array)
        .ok_or_else(|| Unreadable("scripts.scripts".to_owned()))?
        .iter()
        .enumerate()
        .map(|(at, script)| {
            let missing = |name: &str| Unreadable(format!("scripts.scripts[{at}].{name}"));
            Ok(Listed {
                id: text(script, "id").ok_or_else(|| missing("id"))?,
                version: version_of(script).ok_or_else(|| missing("version"))?,
                sha256: text(script, "sha256").unwrap_or_default(),
                sites: sites_of(script),
                enabled: script.get("enabled").and_then(Value::as_bool) == Some(true),
                params: params_of(script),
            })
        })
        .collect()
}

/// 一覧の組: 既定で走るバージョン（対象サイトが無い）・サイト用・既定では走らないバージョン。並びは、答えのまま。
pub fn groups(latest: &[Listed]) -> [Vec<&Listed>; 3] {
    [
        latest
            .iter()
            .filter(|script| script.enabled && script.sites.is_empty())
            .collect(),
        latest
            .iter()
            .filter(|script| script.enabled && !script.sites.is_empty())
            .collect(),
        latest.iter().filter(|script| !script.enabled).collect(),
    ]
}

/// 何も名指さない時に開く、一覧の頭（対象サイトの無い、既定で走るバージョンが先。無ければ、答えの頭）。
pub fn first(latest: &[Listed]) -> Option<&Listed> {
    latest
        .iter()
        .find(|script| script.enabled && script.sites.is_empty())
        .or_else(|| latest.first())
}

/// その id で、既定の顔ぶれに入るバージョン。既定に入らない id と、一覧に無い id は、`None`。
pub fn default_version(latest: &[Listed], id: &str) -> Option<u32> {
    latest
        .iter()
        .find(|script| script.id == id)
        .filter(|script| script.enabled)
        .map(|script| script.version)
}

/// バージョンの一覧の 1 行（新しい順）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub version: u32,
    pub enabled: bool,
    pub sha256: String,
}

/// `GET /api/capture-scripts/{id}/versions` の答えを読む。
pub fn versions(json: &str) -> Result<Vec<Entry>, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("versions".to_owned()))?;
    body.get("versions")
        .and_then(Value::as_array)
        .ok_or_else(|| Unreadable("versions.versions".to_owned()))?
        .iter()
        .enumerate()
        .map(|(at, entry)| {
            Ok(Entry {
                version: version_of(entry)
                    .ok_or_else(|| Unreadable(format!("versions.versions[{at}].version")))?,
                enabled: entry.get("enabled").and_then(Value::as_bool) == Some(true),
                sha256: text(entry, "sha256").unwrap_or_default(),
            })
        })
        .collect()
}

/// 出すバージョン: 名指したバージョン。無ければ、一覧（`latest`）の、その id の行のバージョン。それも無ければ、バージョンの一覧の頭（いちばん新しいバージョン）。
pub fn shown_version(
    named: Option<u32>,
    latest: &[Listed],
    id: &str,
    entries: &[Entry],
) -> Option<u32> {
    named
        .or_else(|| {
            latest
                .iter()
                .find(|script| script.id == id)
                .map(|script| script.version)
        })
        .or_else(|| entries.first().map(|entry| entry.version))
}

/// 1 つのバージョンの中身（と、受け皿の型。型は、id・phase・設定・対象サイトを持たない）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doc {
    pub id: Option<String>,
    pub version: u32,
    /// `preload`（遷移の前）か、`behavior`。
    pub phase: Option<String>,
    pub source: String,
    pub bytes: u64,
    pub sha256: String,
    /// 取り込んだ時刻（UNIX のミリ秒）。
    pub created_ms: Option<i64>,
    /// 中身を、アーカイブに残さないバージョンか（`archive` が `digest`）。
    pub hidden: bool,
    /// 渡す値（JSON の字）。空の object・無い時は、`None`（既定のまま。値は、コードの中）。
    pub options: Option<String>,
    pub sites: Vec<String>,
    /// 無効なバージョンか（欄が無ければ、無い）。
    pub enabled: Option<bool>,
}

/// `GET /api/capture-scripts/{id}/versions/{version}` と、`GET /api/host-types` の答えを読む。
pub fn doc(json: &str) -> Result<Doc, Unreadable> {
    let body: Value = serde_json::from_str(json).map_err(|_| Unreadable("script".to_owned()))?;
    let missing = |name: &str| Unreadable(format!("script.{name}"));
    let options = body
        .get("options")
        .filter(|options| options.as_object().is_none_or(|object| !object.is_empty()))
        .filter(|options| !options.is_null())
        .map(Value::to_string);
    Ok(Doc {
        id: text(&body, "id"),
        version: version_of(&body).ok_or_else(|| missing("version"))?,
        phase: text(&body, "phase"),
        source: text(&body, "source").ok_or_else(|| missing("source"))?,
        bytes: body.get("bytes").and_then(Value::as_u64).unwrap_or(0),
        sha256: text(&body, "sha256").unwrap_or_default(),
        created_ms: body
            .get("createdAt")
            .and_then(Value::as_str)
            .and_then(epoch_ms),
        hidden: body.get("archive").and_then(Value::as_str) == Some("digest"),
        options,
        sites: sites_of(&body),
        enabled: body.get("enabled").and_then(Value::as_bool),
    })
}

/// 行に分ける。最後の改行の後ろの、空の 1 行は、数えない（`wc -l` と同じ）。
pub fn lines(source: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = source.split('\n').collect();
    if lines.len() > 1 && lines.last() == Some(&"") {
        lines.pop();
    }
    lines
}

/// このバージョンと、既定の顔ぶれの関係。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    /// 無効（名指せば走るが、既定では走らない）。
    Disabled,
    /// 既定で走るバージョン。
    Default,
    /// 起点に、対象サイトが在れば、既定で走るバージョン。
    DefaultOnSites(Vec<String>),
    /// この id は、既定に入っていない。
    NotDefault,
    /// 既定で走るのは、別のバージョン。
    Other(u32),
}

impl Standing {
    /// capture-workbench の `.state` の名（並べる試験で使う）。
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Disabled | Self::NotDefault => "warn",
            Self::Default | Self::DefaultOnSites(_) => "ok",
            Self::Other(_) => "muted",
        }
    }
}

/// `default` は、[`default_version`] の答え。
pub fn standing(doc: &Doc, default: Option<u32>) -> Standing {
    if doc.enabled == Some(false) {
        return Standing::Disabled;
    }
    match default {
        Some(version) if version == doc.version && doc.sites.is_empty() => Standing::Default,
        Some(version) if version == doc.version => Standing::DefaultOnSites(doc.sites.clone()),
        Some(version) => Standing::Other(version),
        None => Standing::NotDefault,
    }
}

/// URL の sha256 の頭（クロールの「読む」が付ける）が、開いたバージョンと食い違うか（バージョンの番号が、別の中身に使い回された）。
pub fn sha_mismatch(doc: &Doc, sha: Option<&str>) -> bool {
    sha.is_some_and(|sha| !doc.sha256.starts_with(sha))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn script(id: &str, version: Option<u32>, sha: Option<&str>, line: Option<u32>) -> Target {
        Target::Script {
            id: id.to_owned(),
            version,
            sha: sha.map(str::to_owned),
            line,
        }
    }

    #[test]
    fn 読む物の_path_を組んで_読み戻す() {
        for (tail, target) in [
            ("types/host.d.ts", Target::Types { line: None }),
            ("types/host.d.ts:12", Target::Types { line: Some(12) }),
            ("autoscroll", script("autoscroll", None, None, None)),
            ("autoscroll:7", script("autoscroll", None, None, Some(7))),
            ("autoscroll@2", script("autoscroll", Some(2), None, None)),
            (
                "autoscroll@2~c9956819ff",
                script("autoscroll", Some(2), Some("c9956819ff"), None),
            ),
            (
                "inline-x@10~abcdef:300",
                script("inline-x", Some(10), Some("abcdef"), Some(300)),
            ),
        ] {
            assert_eq!(target.tail(), tail);
            let parts: Vec<&str> = tail.split('/').collect();
            assert_eq!(Target::parse(&parts), Some(target), "{tail}");
        }
        // バージョンが無ければ、sha は書かない。
        assert_eq!(script("a", None, Some("abcdef"), None).tail(), "a");
        for tail in [
            "",
            "types/other.d.ts",
            "types/host.d.ts:",
            "types/host.d.ts:x",
            "a/b",
            "a.b",
            "a@",
            "a@x",
            "a@1~",
            "a@1~abc",
            "a@1~ABCDEF",
            "a@1~abcdeg",
            "a:",
            "a:1:2",
            "a@1@2",
            "a~abcdef",
            "a@99999999999",
            "a%20b",
        ] {
            let parts: Vec<&str> = tail.split('/').collect();
            assert_eq!(Target::parse(&parts), None, "{tail}");
        }
        // `types` だけの区切りは、その名の capture script（受け皿の型は、`types/host.d.ts`）。
        assert_eq!(
            Target::parse(&["types"]),
            Some(script("types", None, None, None))
        );
        let target = script("a", Some(1), Some("abcdef"), Some(3));
        assert_eq!(target.with_line(Some(9)).tail(), "a@1~abcdef:9");
        assert_eq!(target.with_line(None).line(), None);
        assert_eq!(
            version_path("a-b", 3).as_deref(),
            Some("/api/capture-scripts/a-b/versions/3")
        );
        assert_eq!(versions_path("a/b"), None);
    }

    fn latest() -> Vec<Listed> {
        list(
            &json!({ "scripts": [
                { "id": "site-only", "version": 4, "sha256": "s4", "sites": ["example.com"], "enabled": true },
                { "id": "autoscroll", "version": 2, "sha256": "a2", "sites": [], "enabled": true },
                { "id": "off", "version": 9, "sha256": "o9", "sites": [], "enabled": false },
                { "id": "consent", "version": 1, "sha256": "c1", "sites": [], "enabled": true },
            ] })
            .to_string(),
        )
        .expect("読める")
    }

    #[test]
    fn 一覧を組に分け_頭と_既定のバージョンを引く() {
        let latest = latest();
        let ids = |group: &[&Listed]| -> Vec<String> {
            group.iter().map(|script| script.id.clone()).collect()
        };
        let [anywhere, on_sites, off] = groups(&latest);
        assert_eq!(ids(&anywhere), ["autoscroll", "consent"]);
        assert_eq!(ids(&on_sites), ["site-only"]);
        assert_eq!(ids(&off), ["off"]);
        // 頭は、対象サイトの無い、既定で走るバージョン。
        assert_eq!(
            first(&latest).map(|script| script.id.as_str()),
            Some("autoscroll")
        );
        assert_eq!(
            first(&latest[..1]).map(|script| script.id.as_str()),
            Some("site-only")
        );
        assert_eq!(first(&[]), None);
        assert_eq!(default_version(&latest, "autoscroll"), Some(2));
        assert_eq!(default_version(&latest, "off"), None);
        assert_eq!(default_version(&latest, "gone"), None);
        assert_eq!(list("{}"), Err(Unreadable("scripts.scripts".to_owned())));
        assert_eq!(
            list(r#"{"scripts":[{"id":"a"}]}"#),
            Err(Unreadable("scripts.scripts[0].version".to_owned()))
        );
    }

    #[test]
    fn 出すバージョンと_既定との関係() {
        let latest = latest();
        let entries = versions(
            &json!({ "id": "autoscroll", "versions": [
                { "version": 3, "enabled": false, "sha256": "a3" },
                { "version": 2, "enabled": true, "sha256": "a2" },
            ] })
            .to_string(),
        )
        .expect("読める");
        // 名指したバージョン → 一覧の行のバージョン → バージョンの一覧の頭。
        assert_eq!(
            shown_version(Some(3), &latest, "autoscroll", &entries),
            Some(3)
        );
        assert_eq!(
            shown_version(None, &latest, "autoscroll", &entries),
            Some(2)
        );
        assert_eq!(shown_version(None, &latest, "gone", &entries), Some(3));
        assert_eq!(shown_version(None, &latest, "gone", &[]), None);
        let read = |enabled: Option<bool>, version: u32, sites: &[&str]| {
            doc(&json!({
                "id": "x", "version": version, "phase": "behavior", "source": "a\nb\n", "bytes": 4,
                "sha256": "c9956819ffea0000", "createdAt": "2026-10-14T03:00:00.000Z", "archive": "source",
                "options": {}, "sites": sites, "enabled": enabled,
            })
            .to_string())
            .expect("読める")
        };
        assert_eq!(
            standing(&read(Some(false), 2, &[]), Some(2)),
            Standing::Disabled
        );
        assert_eq!(
            standing(&read(Some(true), 2, &[]), Some(2)),
            Standing::Default
        );
        assert_eq!(
            standing(&read(Some(true), 2, &["example.com"]), Some(2)),
            Standing::DefaultOnSites(vec!["example.com".to_owned()])
        );
        assert_eq!(
            standing(&read(Some(true), 1, &[]), Some(2)),
            Standing::Other(2)
        );
        assert_eq!(standing(&read(None, 1, &[]), None), Standing::NotDefault);
        assert_eq!(Standing::Other(2).kind(), "muted");
        let one = read(Some(true), 2, &[]);
        assert_eq!((one.options.as_deref(), one.hidden), (None, false));
        assert!(!sha_mismatch(&one, None) && !sha_mismatch(&one, Some("c99568")));
        assert!(sha_mismatch(&one, Some("abcdef")));
    }

    #[test]
    fn 本文を行に分け_設定と_受け皿の型を読む() {
        assert_eq!(lines("a\nb\n"), ["a", "b"]);
        assert_eq!(lines("a\nb"), ["a", "b"]);
        assert_eq!(lines("a\n\n"), ["a", ""]);
        assert_eq!(lines(""), [""]);
        assert_eq!(lines("\n"), [""]);
        let given = doc(
            r#"{"id":"x","version":1,"source":"s","archive":"digest","options":{"step":200},"sites":["a.example"]}"#,
        )
        .expect("読める");
        assert_eq!(given.options.as_deref(), Some(r#"{"step":200}"#));
        assert!(given.hidden);
        // 受け皿の型は、id も phase も持たない。
        let types = doc(r#"{"version":7,"sha256":"t7","bytes":120,"createdAt":"2026-10-14T03:00:00.000Z","source":"declare const __bh: Host;\n"}"#)
            .expect("読める");
        assert_eq!(
            (types.id, types.phase, types.version, types.bytes),
            (None, None, 7, 120)
        );
        assert!(types.created_ms.is_some());
        assert_eq!(doc("{}"), Err(Unreadable("script.version".to_owned())));
        assert_eq!(
            doc(r#"{"version":1}"#),
            Err(Unreadable("script.source".to_owned()))
        );
    }
}
