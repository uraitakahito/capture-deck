//! URL の path と画面の対応。path は「何を見るか」を言い、見せ方（[`crate::view::View`]）は別に持つ。
//!
//! server は、ここに在る path にだけ画面の HTML を返す。画面は、同じ表で開く物を決める。両方が同じ表を読むので、
//! 片方だけが知っている path は作れない。

/// URL と API に書く id の長さの上限（capture-ledger の id は、36 字の UUID）。
pub const MAX_ID: usize = 64;

/// URL と API に書いてよい id の形か: 英数字と `-` だけで、1 字以上 [`MAX_ID`] 字まで。
///
/// capture-ledger の id（クロール・アーカイブ）は UUID。違う形の字は、画面の path にも、server に訊く行き先にも
/// 組まない（`.`・`/`・`%` を持つ字で、別の道を指させない）。
pub fn is_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_ID
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

/// UUID の形か（8-4-4-4-12 の、16 進の小文字）。server の中継が、この形だけを通す道が在るので、画面の側と、決まりを
/// 1 つにしてある。
pub fn is_uuid(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    let hex = |part: &str| {
        part.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    groups.len() == 5
        && groups
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(part, len)| part.len() == len && hex(part))
}

/// 検証の profile（どの決まりで検証するか）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Profile {
    /// WACZ と WARC の仕様（既定。path には書かない）。
    #[default]
    Spec,
    /// BrowserHive の決まり。
    Browserhive,
}

impl Profile {
    /// 名（path の終わりと、検証の頼みに書く字）。
    pub fn name(self) -> &'static str {
        match self {
            Self::Spec => "spec",
            Self::Browserhive => "browserhive",
        }
    }
}

/// 画面。URL の形は、capture-workbench の同じ画面と合わせてある。
///
/// capture-workbench と、わざと違える所:
/// - アーカイブ 1 つの画面（`/archives/<id>`）は、こちらで決めた（capture-workbench には、この画面が無い）。
/// - id の形でない字の path（`/crawls/a.b`・`/exemptions/x` など）は、画面にしない（server は 404 を返す）。capture-workbench は、
///   その path にも画面を返し、capture-ledger に訊かずに「見つからない」と出す。こちらは、画面の path と、server に
///   訊く行き先を、同じ形の絞り（[`is_id`]）で決めるので、形の違う字を、どちらにも通さない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
    /// クロールの一覧（`/crawls`。入口 `/` も）。
    Crawls,
    /// クロール 1 つ（`/crawls/<id>`）。
    Crawl(String),
    /// 新しいクロール（`/start`）。
    Start,
    /// アーカイブの一覧（`/archives`）。
    Archives,
    /// アーカイブ 1 つ（`/archives/<id>`）。
    Archive(String),
    /// アーカイブの検証（`/check/<id>`。BrowserHive の決まりでは `/check/<id>/browserhive`）。
    Check { archive: String, profile: Profile },
    /// 検索（`/search`。語は、`?q=` に書く。[`crate::search`]）。
    Search,
    /// robots.txt の例外（`/exemptions`。番号を名指すと `/exemptions/<番号>` で、その行に印を付ける）。
    Exemptions(Option<String>),
    /// 定期実行（`/schedules`。予定の一覧）。
    Schedules,
    /// クロール 1 本のリンクの構成（`/links/<クロールの id>`。ページを選ぶと `/links/<クロールの id>/<ページの id>`。
    /// [`crate::links`]）。
    Links { crawl: String, page: Option<String> },
    /// 前回からの変化（`/changes` は、回の一覧。`/changes/<クロールの id>` は、回 1 本。ページを選ぶと
    /// `/changes/<クロールの id>/<今回の WACZ の id>`。[`crate::changes`]）。
    Changes {
        crawl: Option<String>,
        page: Option<String>,
    },
    /// URL の履歴（`/history/<符号にした URL>`。「今」を選ぶと `…/<今の id>`、2 本を選ぶと `…/<前の id>/<今の id>`。
    /// [`crate::history`]）。`url` は、符号を解いた URL。
    History {
        url: String,
        before: Option<String>,
        after: Option<String>,
    },
    /// Capture scripts を読む（`/capture-scripts` は、一覧の頭を開く。`/capture-scripts/<id>[@<バージョン>[~<sha の頭>]][:<行>]`
    /// は、capture script。`/capture-scripts/types/host.d.ts[:<行>]` は、受け皿の型。[`crate::reading`]）。
    Scripts(Option<crate::reading::Target>),
    /// 取り込み 1 回の経緯（`/trace/<クロールの id>/<ページの id>`。[`crate::trace`]）。
    Trace { crawl: String, page: String },
    /// WACZ の中身（`/archive/<アーカイブの id>`。中のファイルを選ぶと `…/<符号にした path>`、行を選ぶと
    /// `…/<符号にした path>:<行（0 から）>`。[`crate::wacz`]）。`path` は、符号を解いた path。
    Wacz {
        archive: String,
        path: Option<String>,
        line: Option<u64>,
    },
}

impl Screen {
    /// 画面の path の頭の語（どの画面も、このどれかで始まる）。
    pub const HEADS: [&'static str; 13] = [
        "crawls",
        "start",
        "archives",
        "check",
        "search",
        "exemptions",
        "schedules",
        "links",
        "changes",
        "history",
        "capture-scripts",
        "archive",
        "trace",
    ];

    /// path（`?` より前）から画面を引く。`/` は入口で、クロールの一覧を開く。知らない path・id の形でない字は `None`。
    pub fn parse(path: &str) -> Option<Self> {
        if path == "/" {
            return Some(Self::Crawls);
        }
        let parts: Vec<&str> = path.strip_prefix('/')?.split('/').collect();
        let id = |text: &str| is_id(text).then(|| text.to_owned());
        match parts.as_slice() {
            ["crawls"] => Some(Self::Crawls),
            ["crawls", crawl] => id(crawl).map(Self::Crawl),
            ["start"] => Some(Self::Start),
            ["archives"] => Some(Self::Archives),
            ["archives", archive] => id(archive).map(Self::Archive),
            ["check", archive] => id(archive).map(|archive| Self::Check {
                archive,
                profile: Profile::Spec,
            }),
            // 既定の profile を、名で書いた形も受ける（capture-workbench と同じ。[`Screen::path`] は、名を書かない形を返す）。
            ["check", archive, "spec"] => id(archive).map(|archive| Self::Check {
                archive,
                profile: Profile::Spec,
            }),
            ["check", archive, "browserhive"] => id(archive).map(|archive| Self::Check {
                archive,
                profile: Profile::Browserhive,
            }),
            ["search"] => Some(Self::Search),
            ["exemptions"] => Some(Self::Exemptions(None)),
            // 番号は、capture-ledger の連番の形だけ（ほかの字は、画面にしない）。
            ["exemptions", number] => crate::exemptions::is_number(number)
                .then(|| Self::Exemptions(Some((*number).to_owned()))),
            ["schedules"] => Some(Self::Schedules),
            ["changes"] => Some(Self::Changes {
                crawl: None,
                page: None,
            }),
            ["changes", crawl] => id(crawl).map(|crawl| Self::Changes {
                crawl: Some(crawl),
                page: None,
            }),
            ["changes", crawl, page] => {
                id(crawl).zip(id(page)).map(|(crawl, page)| Self::Changes {
                    crawl: Some(crawl),
                    page: Some(page),
                })
            }
            // URL は、符号にして、1 区切りに書く（`/` を残すと、id との境が分からない）。壊れた符号・空の URL は、
            // 画面にしない。
            ["history", url, ids @ ..] if ids.len() <= 2 => {
                let url = crate::history::decode_component(url)
                    .filter(|url| crate::history::is_url(url))?;
                let ids = ids
                    .iter()
                    .map(|each| id(each))
                    .collect::<Option<Vec<_>>>()?;
                let (before, after) = match ids.as_slice() {
                    [] => (None, None),
                    [after] => (None, Some(after.clone())),
                    [before, after] => (Some(before.clone()), Some(after.clone())),
                    _ => return None,
                };
                Some(Self::History { url, before, after })
            }
            ["archive", archive] => id(archive).map(|archive| Self::Wacz {
                archive,
                path: None,
                line: None,
            }),
            // 中のファイルの path は、符号にして、1 区切りに書く（`/` を、生で書いた形も受ける。capture-workbench と同じ。
            // [`Screen::path`] は、符号にした形を返す）。行は、終わりの `:` の後ろの数字。
            ["archive", archive, rest @ ..] => {
                if rest.iter().any(|part| part.is_empty()) {
                    return None;
                }
                let tail = rest.join("/");
                let (coded, line) = match tail.split_once(':') {
                    Some((coded, line)) => {
                        let digits =
                            !line.is_empty() && line.bytes().all(|byte| byte.is_ascii_digit());
                        (
                            coded,
                            Some(digits.then(|| line.parse::<u64>().ok()).flatten()?),
                        )
                    }
                    None => (tail.as_str(), None),
                };
                let path = crate::history::decode_component(coded)
                    .filter(|path| crate::wacz::is_path(path))?;
                id(archive).map(|archive| Self::Wacz {
                    archive,
                    path: Some(path),
                    line,
                })
            }
            ["capture-scripts"] => Some(Self::Scripts(None)),
            ["capture-scripts", rest @ ..] => {
                crate::reading::Target::parse(rest).map(|target| Self::Scripts(Some(target)))
            }
            // ページの id は、capture-ledger の連番の形だけ。
            ["trace", crawl, page] => {
                id(crawl)
                    .filter(|_| crate::links::is_page(page))
                    .map(|crawl| Self::Trace {
                        crawl,
                        page: (*page).to_owned(),
                    })
            }
            ["links", crawl] => id(crawl).map(|crawl| Self::Links { crawl, page: None }),
            // ページの id は、capture-ledger の連番の形だけ。
            ["links", crawl, page] => {
                id(crawl)
                    .filter(|_| crate::links::is_page(page))
                    .map(|crawl| Self::Links {
                        crawl,
                        page: Some((*page).to_owned()),
                    })
            }
            _ => None,
        }
    }

    /// この画面の path。
    pub fn path(&self) -> String {
        match self {
            Self::Crawls => "/crawls".to_owned(),
            Self::Crawl(id) => format!("/crawls/{id}"),
            Self::Start => "/start".to_owned(),
            Self::Archives => "/archives".to_owned(),
            Self::Archive(id) => format!("/archives/{id}"),
            Self::Check {
                archive,
                profile: Profile::Spec,
            } => format!("/check/{archive}"),
            Self::Check { archive, profile } => format!("/check/{archive}/{}", profile.name()),
            Self::Search => "/search".to_owned(),
            Self::Exemptions(None) => "/exemptions".to_owned(),
            Self::Exemptions(Some(number)) => format!("/exemptions/{number}"),
            Self::Schedules => "/schedules".to_owned(),
            Self::Changes { crawl: None, .. } => "/changes".to_owned(),
            Self::Changes {
                crawl: Some(crawl),
                page: None,
            } => format!("/changes/{crawl}"),
            Self::Changes {
                crawl: Some(crawl),
                page: Some(page),
            } => format!("/changes/{crawl}/{page}"),
            Self::History { url, before, after } => {
                let head = format!("/history/{}", crate::history::encode_component(url));
                // 「前」だけの形は、無い（「今」が無ければ、URL だけ）。
                match (before, after) {
                    (_, None) => head,
                    (None, Some(after)) => format!("{head}/{after}"),
                    (Some(before), Some(after)) => format!("{head}/{before}/{after}"),
                }
            }
            Self::Trace { crawl, page } => format!("/trace/{crawl}/{page}"),
            Self::Wacz {
                archive,
                path,
                line,
            } => {
                let mut href = format!("/archive/{archive}");
                // 行だけの形は、無い（中のファイルが無ければ、アーカイブだけ）。
                if let Some(path) = path {
                    href.push('/');
                    href.push_str(&crate::history::encode_component(path));
                    if let Some(line) = line {
                        href.push_str(&format!(":{line}"));
                    }
                }
                href
            }
            Self::Scripts(None) => "/capture-scripts".to_owned(),
            Self::Scripts(Some(target)) => format!("/capture-scripts/{}", target.tail()),
            Self::Links { crawl, page: None } => format!("/links/{crawl}"),
            Self::Links {
                crawl,
                page: Some(page),
            } => format!("/links/{crawl}/{page}"),
        }
    }

    /// 表だけが持つ画面か（卓と空間は、クロールを見る画面だけを持つ。ほかの画面は、表で開く）。
    pub fn table_only(&self) -> bool {
        !matches!(self, Self::Crawls | Self::Crawl(_))
    }

    /// path が長すぎて、サインインの後の戻り先（[`MAX_BACK`] 字まで）に書けない時に、代わりに戻す画面。長い字（URL・
    /// WACZ の中のファイルの path）を path に持つ画面は、それを開いた元の画面。ほかの画面は、その画面のまま（path は、
    /// 長くならない）。
    pub fn shorter(&self) -> Self {
        match self {
            // URL の履歴は、変化の画面から開く。
            Self::History { .. } => Self::Changes {
                crawl: None,
                page: None,
            },
            // WACZ の中のファイルの path は、長くなりうる。アーカイブだけを名指す形へ戻す。
            Self::Wacz { archive, .. } => Self::Wacz {
                archive: archive.clone(),
                path: None,
                line: None,
            },
            other => other.clone(),
        }
    }
}

/// server が、画面でない物に使う path の頭の語（サインインの道・生きているかの道・配る物・上流への中継）。
/// **画面の path は、この語で始めない**: 始めると、その道が画面に取られる（サインインの後の戻り先にもなる）。
pub const SERVER_HEADS: [&str; 7] = [
    "login", "callback", "logout", "healthz", "static", "api", "wacz",
];

/// サインインの後に戻す先として覚える長さの上限（state と一緒にメモリに持つので、際限なく受けない）。
pub const MAX_BACK: usize = 2000;

/// サインインの後に戻してよい先か。`href` は、path と、付いていれば `?…`。
///
/// 戻してよいのは、この画面の path だけ（[`Screen::parse`] が知る path）。よそへ回さず、`Location` に書けない字を
/// 持ち込まない:
/// - 印字できる ASCII だけ（空白・改行・ASCII の外の字を持たない。`%` の符号はそのまま通る）
/// - `/` 1 つで始まり、`//`・`\`・`#` を持たない（別の host・scheme へ化けない）
/// - path の区切りが `.`・`..`（符号にした `%2e` も）でない（ブラウザが畳んで、別の path に化ける）
/// - [`MAX_BACK`] 字まで
pub fn is_back_path(href: &str) -> bool {
    if href.len() > MAX_BACK || !href.bytes().all(|byte| (0x21..=0x7e).contains(&byte)) {
        return false;
    }
    if !href.starts_with('/') || href.starts_with("//") || href.contains('\\') || href.contains('#')
    {
        return false;
    }
    let path = href.split('?').next().unwrap_or(href);
    let dots = |part: &str| {
        let part = part.to_ascii_lowercase().replace("%2e", ".");
        part == "." || part == ".."
    };
    Screen::parse(path).is_some() && !path.split('/').any(dots)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "5b0c0003-6a1e-4000-8000-000000000003";

    /// どの形の画面も 1 つずつ。
    fn every() -> Vec<Screen> {
        vec![
            Screen::Crawls,
            Screen::Crawl(ID.to_owned()),
            Screen::Start,
            Screen::Archives,
            Screen::Archive(ID.to_owned()),
            Screen::Check {
                archive: ID.to_owned(),
                profile: Profile::Spec,
            },
            Screen::Check {
                archive: ID.to_owned(),
                profile: Profile::Browserhive,
            },
            Screen::Search,
            Screen::Exemptions(None),
            Screen::Exemptions(Some("42".to_owned())),
            Screen::Schedules,
            Screen::Links {
                crawl: ID.to_owned(),
                page: None,
            },
            Screen::Links {
                crawl: ID.to_owned(),
                page: Some("42".to_owned()),
            },
            Screen::Changes {
                crawl: None,
                page: None,
            },
            Screen::Changes {
                crawl: Some(ID.to_owned()),
                page: None,
            },
            Screen::Changes {
                crawl: Some(ID.to_owned()),
                page: Some(ID.to_owned()),
            },
            Screen::History {
                url: "https://example.com/a b/日本?q=1".to_owned(),
                before: None,
                after: None,
            },
            Screen::History {
                url: "https://example.com/".to_owned(),
                before: None,
                after: Some(ID.to_owned()),
            },
            Screen::History {
                url: "https://example.com/".to_owned(),
                before: Some(ID.to_owned()),
                after: Some(ID.to_owned()),
            },
            Screen::Scripts(None),
            Screen::Scripts(Some(crate::reading::Target::Types { line: Some(12) })),
            Screen::Scripts(Some(crate::reading::Target::Script {
                id: "autoscroll".to_owned(),
                version: Some(2),
                sha: Some("c9956819ff".to_owned()),
                line: Some(7),
            })),
            Screen::Wacz {
                archive: ID.to_owned(),
                path: None,
                line: None,
            },
            Screen::Wacz {
                archive: ID.to_owned(),
                path: Some("archive/data 1.warc.gz".to_owned()),
                line: None,
            },
            Screen::Wacz {
                archive: ID.to_owned(),
                path: Some("indexes/index.cdx".to_owned()),
                line: Some(0),
            },
            Screen::Trace {
                crawl: ID.to_owned(),
                page: "42".to_owned(),
            },
        ]
    }

    #[test]
    fn 画面の_path_の頭の語は_server_の道の名を取らない() {
        for head in Screen::HEADS {
            assert!(!SERVER_HEADS.contains(&head), "{head}");
        }
        // どの画面の path も、頭の語の一覧のどれかで始まる。
        for screen in every() {
            let path = screen.path();
            let head = path.trim_start_matches('/').split('/').next();
            assert!(Screen::HEADS.contains(&head.expect("頭の語")), "{path}");
        }
    }

    #[test]
    fn 画面の_path_は_戻り先にできる() {
        for href in [
            "/",
            "/crawls",
            "/crawls?view=table",
            "/crawls?view=deck&q=%E6%97%A5%E6%9C%AC",
            "/?view=space",
            "/crawls/5b0c0003-6a1e-4000-8000-000000000003?view=deck",
            "/start",
            "/archives?url=example.com&complete=yes",
            "/archives/5b0c0003-6a1e-4000-8000-000000000003",
            "/check/5b0c0003-6a1e-4000-8000-000000000003/browserhive",
            "/search",
            "/search?view=table&q=%E6%9D%B1%E4%BA%AC+%E5%A4%A9%E6%B0%97",
            "/exemptions",
            "/exemptions/42?view=table",
            "/schedules",
            "/links/5b0c0003-6a1e-4000-8000-000000000003",
            "/links/5b0c0003-6a1e-4000-8000-000000000003/42?view=table",
            "/changes",
            "/changes/5b0c0003-6a1e-4000-8000-000000000003",
            "/changes/5b0c0003-6a1e-4000-8000-000000000003/5b0c0003-6a1e-4000-8000-000000000004?view=table",
            "/history/https%3A%2F%2Fexample.com%2Fa%20b%2F%E6%97%A5%E6%9C%AC%3Fq%3D1",
            "/history/https%3A%2F%2Fexample.com%2F/5b0c0003-6a1e-4000-8000-000000000003?view=table",
            "/history/https%3A%2F%2Fexample.com%2F/5b0c0003-6a1e-4000-8000-000000000003/5b0c0003-6a1e-4000-8000-000000000004",
            "/capture-scripts",
            "/capture-scripts/autoscroll",
            "/capture-scripts/autoscroll@2~c9956819ff:7?view=table",
            "/capture-scripts/types/host.d.ts:12",
            "/archive/5b0c0003-6a1e-4000-8000-000000000003",
            "/archive/5b0c0003-6a1e-4000-8000-000000000003/archive%2Fdata.warc.gz?view=table",
            "/archive/5b0c0003-6a1e-4000-8000-000000000003/pages%2Fpages.jsonl:12",
            "/archive/5b0c0003-6a1e-4000-8000-000000000003/archive/data.warc.gz",
            "/trace/5b0c0003-6a1e-4000-8000-000000000003/42",
            "/trace/5b0c0003-6a1e-4000-8000-000000000003/123456789012345678?view=table",
        ] {
            assert!(is_back_path(href), "{href}");
        }
    }

    #[test]
    fn よそ_api_壊れた字は_戻り先にしない() {
        for href in [
            "",
            "crawls",
            "//evil.example/",
            "//evil.example/crawls",
            "https://evil.example/",
            "https://evil.example/crawls",
            "/\\evil.example/",
            "/crawls\\x",
            "/crawls#x",
            "/crawls\r\nx",
            "/crawls x",
            "/crawls?q=日本",
            "/logout",
            "/login",
            "/callback",
            "/api/crawls",
            "/static/boot.js",
            "/healthz",
            "/crawls/..",
            "/./crawls",
            "/%2e%2e/crawls",
            "/crawls/%2E",
            "/crawls/a%2Fb",
            "/archives/..%2f..%2fapi",
            "/check/../api/crawls",
            "/check/5b0c0003-6a1e-4000-8000-000000000003/other",
            "/start/x",
            "/search/x",
            "/search/..",
            "/exemptions/0",
            "/exemptions/x",
            "/exemptions/42/revoke",
            "/schedules/x",
            "/links",
            "/links/a.b",
            "/links/5b0c0003-6a1e-4000-8000-000000000003/x",
            "/links/5b0c0003-6a1e-4000-8000-000000000003/42/more",
            "/links/5b0c0003-6a1e-4000-8000-000000000003/1234567890123456789",
            "/changes/",
            "/changes/a.b",
            "/changes/5b0c0003-6a1e-4000-8000-000000000003/a.b",
            "/changes/5b0c0003-6a1e-4000-8000-000000000003/x/y",
            "/history",
            "/history/",
            "/history/%zz",
            "/history/%E6%97",
            "/history/https%3A%2F%2Fexample.com%2F/a.b",
            "/history/https%3A%2F%2Fexample.com%2F/a/b/c",
            "/history/https://example.com/",
            "/capture-scripts/",
            "/capture-scripts/a.b",
            "/capture-scripts/a@x",
            "/capture-scripts/types/other.d.ts",
            "/capture-scripts/a/b",
            "/archive",
            "/archive/",
            "/archive/a.b",
            "/archive/5b0c0003-6a1e-4000-8000-000000000003/",
            "/archive/5b0c0003-6a1e-4000-8000-000000000003/%zz",
            "/archive/5b0c0003-6a1e-4000-8000-000000000003/a:",
            "/archive/5b0c0003-6a1e-4000-8000-000000000003/a:x",
            "/archive/5b0c0003-6a1e-4000-8000-000000000003/a:1:2",
            "/archive/5b0c0003-6a1e-4000-8000-000000000003/a//b",
            "/archive/5b0c0003-6a1e-4000-8000-000000000003/..",
            // 符号にした形でも、空・`.`・`..` の区切りは、画面にしない。
            "/archive/5b0c0003-6a1e-4000-8000-000000000003/a%2F%2Fb",
            "/archive/5b0c0003-6a1e-4000-8000-000000000003/x%2F..%2Fy",
            "/archive/5b0c0003-6a1e-4000-8000-000000000003/a%2F",
            "/archive/5b0c0003-6a1e-4000-8000-000000000003/%2Fa:3",
            "/trace",
            "/trace/5b0c0003-6a1e-4000-8000-000000000003",
            "/trace/5b0c0003-6a1e-4000-8000-000000000003/",
            "/trace/5b0c0003-6a1e-4000-8000-000000000003/x",
            "/trace/5b0c0003-6a1e-4000-8000-000000000003/1234567890123456789",
            "/trace/a.b/42",
            "/trace/5b0c0003-6a1e-4000-8000-000000000003/42/more",
        ] {
            assert!(!is_back_path(href), "{href:?}");
        }
    }

    #[test]
    fn 戻り先は_決めた長さまで() {
        let fits = format!("/crawls?q={}", "a".repeat(MAX_BACK - "/crawls?q=".len()));
        assert_eq!(fits.len(), MAX_BACK);
        assert!(is_back_path(&fits));
        assert!(!is_back_path(&format!("{fits}a")));
    }

    #[test]
    fn wacz_の中のファイルの_path_は_生の区切りでも読む() {
        // WACZ の中のファイルの path は、`/` を生で書いた形も読む。組む時は、符号にした形。
        let raw = Screen::parse(&format!("/archive/{ID}/pages/pages.jsonl:3"));
        assert_eq!(
            raw,
            Some(Screen::Wacz {
                archive: ID.to_owned(),
                path: Some("pages/pages.jsonl".to_owned()),
                line: Some(3),
            })
        );
        assert_eq!(
            raw.map(|screen| screen.path()),
            Some(format!("/archive/{ID}/pages%2Fpages.jsonl:3"))
        );
        // path の長さは、server の WACZ の道が受ける長さ（4,096 byte）まで。
        let long = "a".repeat(crate::wacz::MAX_PATH);
        assert!(Screen::parse(&format!("/archive/{ID}/{long}")).is_some());
        assert!(Screen::parse(&format!("/archive/{ID}/{long}a")).is_none());
    }

    #[test]
    fn 入口とクロールの一覧は_同じ画面を開く() {
        assert_eq!(Screen::parse("/"), Some(Screen::Crawls));
        assert_eq!(Screen::parse("/crawls"), Some(Screen::Crawls));
    }

    #[test]
    fn 知らない_path_は_画面にしない() {
        let long = format!("/crawls/{}", "a".repeat(MAX_ID + 1));
        for path in [
            "",
            "/crawls/",
            "/Crawls",
            "/api/crawls",
            "/static/boot.js",
            "//crawls",
            "/crawls/a/b",
            "/crawls/a.b",
            "/crawls/a_b",
            "/crawls/a%20b",
            "/crawls/日本",
            "/start/",
            "/archives/",
            "/check",
            "/check/",
            "/check/a/other",
            "/check/a/spec/",
            "/check/a/browserhive/",
            long.as_str(),
        ] {
            assert_eq!(Screen::parse(path), None, "{path}");
        }
        // id は、英数字と - だけ。上限の長さまで。
        let most = "a".repeat(MAX_ID);
        assert_eq!(
            Screen::parse(&format!("/crawls/{most}")),
            Some(Screen::Crawl(most))
        );
    }

    #[test]
    fn どの画面の_path_も_その画面に戻る() {
        for screen in every() {
            assert_eq!(Screen::parse(&screen.path()), Some(screen.clone()));
        }
        // 既定の profile を、名で書いた path も、同じ画面を開く。
        assert_eq!(
            Screen::parse(&format!("/check/{ID}/spec")),
            Some(Screen::Check {
                archive: ID.to_owned(),
                profile: Profile::Spec
            })
        );
        // 既定の profile は、path に書かない。
        assert_eq!(
            Screen::Check {
                archive: ID.to_owned(),
                profile: Profile::Spec
            }
            .path(),
            format!("/check/{ID}")
        );
        // 表だけが持つ画面。
        let table_only: Vec<bool> = every().iter().map(Screen::table_only).collect();
        assert_eq!(
            table_only,
            [
                false, false, true, true, true, true, true, true, true, true, true, true, true,
                true, true, true, true, true, true, true, true, true, true, true, true, true
            ]
        );
    }

    #[test]
    fn 長い_path_の画面の_代わりの戻り先は_開いた元の画面() {
        // 長い字を path に持つ画面だけが、代わりの画面を持つ。ほかの画面は、その画面のまま。
        for screen in every() {
            let shorter = screen.shorter();
            match screen {
                Screen::History { .. } => assert_eq!(shorter.path(), "/changes"),
                Screen::Wacz { archive, .. } => {
                    assert_eq!(shorter.path(), format!("/archive/{archive}"));
                }
                other => assert_eq!(shorter, other),
            }
            // 代わりの画面は、もう替わらない。
            assert_eq!(shorter.shorter(), shorter);
        }
    }
}
