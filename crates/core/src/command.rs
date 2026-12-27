//! 卓のコマンドの行: 打った 1 行を読み、クロールを始める要求（本文と鍵）を作る。
//!
//! 文法は 1 つ: `crawl <URL>… [--depth <数>] [--pages <数>]`（と `help`）。数の範囲は、capture-ledger の契約
//! （`POST /api/crawls` の `maxDepth` は 0〜10、`maxPages` は 1〜10000）と同じ。書かない欄は、送らない（既定は
//! capture-ledger が決める。既定の数を、ここに写さない）。
//!
//! 鍵（`Idempotency-Key`）の決まりは、capture-workbench と同じ: **確かな答えを受け取るまで、同じ本文には同じ鍵**。
//! 応答が切れた後に送り直しても、capture-ledger は最初のクロールを返し、2 本目を始めない。

/// 深さの上限（capture-ledger の契約）。
pub const MAX_DEPTH: u8 = 10;
/// ページの数の上限（capture-ledger の契約）。
pub const MAX_PAGES: u32 = 10_000;
/// 起点の URL の長さの上限（字）。
pub const MAX_URL: usize = 2048;
/// 1 度に書ける起点の数の上限。
pub const MAX_SEEDS: usize = 16;

/// 読めた命令。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// クロールを始める。
    Crawl(Start),
    /// 使い方を出す。
    Help,
}

/// クロールを始める要求の中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
    /// 起点の URL（1 つ以上。書いた順）。
    pub seeds: Vec<String>,
    /// 辿る深さの上限（書いた時だけ）。0 は、このページだけ。
    pub max_depth: Option<u8>,
    /// ページの数の上限（書いた時だけ）。
    pub max_pages: Option<u32>,
    /// 辿る規則（動きと、当てる物。書いた順）。空なら、送らない（capture-ledger の既定）。
    pub rules: Vec<(String, String)>,
}

impl Start {
    /// capture-ledger へ送る本文（JSON）。同じ中身には、いつも同じ字を返す（鍵を、本文の字で引くため）。
    pub fn body(&self) -> String {
        // 欄は、名の順に入れる（serde_json の作りに依らず、いつも同じ並びの字になる）。
        let mut body = serde_json::Map::new();
        if let Some(depth) = self.max_depth {
            body.insert("maxDepth".to_owned(), serde_json::json!(depth));
        }
        if let Some(pages) = self.max_pages {
            body.insert("maxPages".to_owned(), serde_json::json!(pages));
        }
        if !self.rules.is_empty() {
            // 規則 1 つは、動きの名を鍵に、当てる物を値に持つ（`{"follow": "same-site"}`）。
            let rules: Vec<_> = self
                .rules
                .iter()
                .map(|(action, pattern)| {
                    let mut rule = serde_json::Map::new();
                    rule.insert(action.clone(), serde_json::json!(pattern));
                    serde_json::Value::Object(rule)
                })
                .collect();
            body.insert("rules".to_owned(), serde_json::json!(rules));
        }
        body.insert("seeds".to_owned(), serde_json::json!(self.seeds));
        serde_json::Value::Object(body).to_string()
    }
}

/// 読めなかった訳。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mistake {
    /// 何も書いていない。
    Empty,
    /// 知らない命令（その語）。
    Unknown(String),
    /// 起点の URL が無い。
    NoUrl,
    /// 起点の URL が、`http://` か `https://` で始まる形でない・長すぎる（その語）。
    BadUrl(String),
    /// 起点が多すぎる。
    TooManySeeds,
    /// 知らない旗（その語）。
    BadFlag(String),
    /// 旗の数が無い・範囲の外（旗と、書いた字）。
    BadNumber { flag: &'static str, value: String },
    /// 同じ旗を 2 度書いた。
    Twice(&'static str),
}

/// 1 行を読む。
pub fn parse(line: &str) -> Result<Command, Mistake> {
    let mut words = line.split_whitespace();
    match words.next() {
        None => Err(Mistake::Empty),
        Some("help" | "?") => Ok(Command::Help),
        Some("crawl") => crawl(words).map(Command::Crawl),
        Some(other) => Err(Mistake::Unknown(other.to_owned())),
    }
}

fn crawl<'a>(mut words: impl Iterator<Item = &'a str>) -> Result<Start, Mistake> {
    let mut start = Start {
        seeds: Vec::new(),
        max_depth: None,
        max_pages: None,
        rules: Vec::new(),
    };
    while let Some(word) = words.next() {
        match word {
            "--depth" => {
                if start.max_depth.is_some() {
                    return Err(Mistake::Twice("--depth"));
                }
                let depth = number("--depth", words.next(), 0, u32::from(MAX_DEPTH))?;
                start.max_depth = Some(u8::try_from(depth).unwrap_or(MAX_DEPTH));
            }
            "--pages" => {
                if start.max_pages.is_some() {
                    return Err(Mistake::Twice("--pages"));
                }
                start.max_pages = Some(number("--pages", words.next(), 1, MAX_PAGES)?);
            }
            flag if flag.starts_with('-') => return Err(Mistake::BadFlag(flag.to_owned())),
            url if is_seed(url) => {
                if start.seeds.len() == MAX_SEEDS {
                    return Err(Mistake::TooManySeeds);
                }
                start.seeds.push(url.to_owned());
            }
            other => return Err(Mistake::BadUrl(other.chars().take(80).collect())),
        }
    }
    if start.seeds.is_empty() {
        return Err(Mistake::NoUrl);
    }
    Ok(start)
}

/// 旗の後ろの数を読む（`least` 以上 `most` 以下の整数）。
fn number(flag: &'static str, word: Option<&str>, least: u32, most: u32) -> Result<u32, Mistake> {
    let value = word.unwrap_or("");
    value
        .parse::<u32>()
        .ok()
        .filter(|number| (least..=most).contains(number))
        .ok_or_else(|| Mistake::BadNumber {
            flag,
            value: value.chars().take(20).collect(),
        })
}

/// 起点として送ってよい形か: `http://` か `https://` で始まり、その後ろに字が在り、見える ASCII だけで、長すぎない。
/// 中身（host の形・辿ってよいか）は、capture-ledger が確かめて、断る時は訳を返す。
fn is_seed(url: &str) -> bool {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    url.len() <= MAX_URL
        && url.bytes().all(|byte| (0x21..=0x7e).contains(&byte))
        && rest.is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
}

/// 辿り方の型（よく使う規則の並び）。capture-workbench の「新しいクロール」の型と、同じ名・同じ規則。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Preset {
    /// 同じサイトを辿る。
    Site,
    /// 同じサイトを辿り、外へは 1 歩だけ撮る。
    SiteAndOneHop,
    /// 同じホストを辿る（既定）。
    #[default]
    Host,
    /// すべて辿る。
    Any,
}

impl Preset {
    /// どの型も（選ぶ欄の並び）。
    pub const ALL: [Self; 4] = [Self::Host, Self::Site, Self::SiteAndOneHop, Self::Any];

    /// この型の規則（動きと、当てる物）。
    pub fn rules(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Site => &[("follow", "same-site")],
            Self::SiteAndOneHop => &[("follow", "same-site"), ("capture", "any")],
            Self::Host => &[("follow", "same-host")],
            Self::Any => &[("follow", "any")],
        }
    }
}

/// 「新しいクロール」の欄に書いた物。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Form {
    /// 起点（1 行に 1 つ）。
    pub seeds: String,
    /// リンクを辿るか（辿らなければ、このページだけ）。
    pub follow: bool,
    /// 辿り方の型（辿る時だけ使う）。
    pub preset: Preset,
    /// 最大の深さ・最大のページ数の欄の字（辿る時だけ使う。空なら、capture-ledger の既定）。
    pub max_depth: String,
    pub max_pages: String,
}

/// 欄を読めなかった訳。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormMistake {
    /// 起点が無い。
    NoSeeds,
    /// 最大の深さが、0〜[`MAX_DEPTH`] の数でない（書いた字）。
    BadDepth(String),
    /// 最大のページ数が、1〜[`MAX_PAGES`] の数でない（書いた字）。
    BadPages(String),
}

impl Form {
    /// 起点の欄から、送る起点（前後の空白を落とし、空の行を除く。URL の形は、capture-ledger が確かめる）。
    pub fn seed_list(&self) -> Vec<String> {
        self.seeds
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// 欄から、クロールを始める要求の中身を作る。capture-workbench の `startBody` と同じ決め:
    /// 「このページだけ」なら、深さ 0 だけを送る（規則も、上限も送らない）。「辿る」なら、型の規則を必ず送り、深さと
    /// ページ数は、書いた時だけ送る。
    pub fn start(&self) -> Result<Start, FormMistake> {
        let seeds = self.seed_list();
        if seeds.is_empty() {
            return Err(FormMistake::NoSeeds);
        }
        if !self.follow {
            return Ok(Start {
                seeds,
                max_depth: Some(0),
                max_pages: None,
                rules: Vec::new(),
            });
        }
        // 数の範囲は、capture-ledger の決め（深さ 0〜10・ページ数 1〜10000）。capture-workbench は、書いた字を数にして、
        // そのまま送る（範囲の外は、capture-ledger が断る）。こちらは、範囲の外と、数でない字を、送る前に断る。
        let number = |text: &str, least: u32, most: u32| match text.trim() {
            "" => Ok(None),
            text => text
                .parse::<u32>()
                .ok()
                .filter(|number| (least..=most).contains(number))
                .map(Some)
                .ok_or(()),
        };
        let max_depth = number(&self.max_depth, 0, u32::from(MAX_DEPTH))
            .map_err(|()| FormMistake::BadDepth(self.max_depth.trim().chars().take(20).collect()))?
            .map(|depth| u8::try_from(depth).unwrap_or(MAX_DEPTH));
        let max_pages = number(&self.max_pages, 1, MAX_PAGES).map_err(|()| {
            FormMistake::BadPages(self.max_pages.trim().chars().take(20).collect())
        })?;
        Ok(Start {
            seeds,
            max_depth,
            max_pages,
            rules: self
                .preset
                .rules()
                .iter()
                .map(|(action, pattern)| ((*action).to_owned(), (*pattern).to_owned()))
                .collect(),
        })
    }

    /// 起点と規則の確かめの行き先（`GET /api/crawl-rules/check?seed=…&rule=<動き>:<当てる物>…`）。辿らない時・起点が
    /// 無い時は、確かめる物が無い（`None`）。
    pub fn check_target(&self) -> Option<String> {
        let seeds = self.seed_list();
        if !self.follow || seeds.is_empty() {
            return None;
        }
        let mut pairs: Vec<String> = seeds
            .iter()
            .map(|seed| format!("seed={}", form_encode(seed)))
            .collect();
        pairs.extend(self.preset.rules().iter().map(|(action, pattern)| {
            format!("rule={}", form_encode(&format!("{action}:{pattern}")))
        }));
        Some(format!("/api/crawl-rules/check?{}", pairs.join("&")))
    }
}

/// 確かめの行き先の長さの上限（server の中継が、読む道の行き先を、この長さで断る）。越える時は、送らない。
pub const MAX_CHECK_TARGET: usize = 8 * 1024;

/// query の値として運べる形にする（`application/x-www-form-urlencoded`。ブラウザの `URLSearchParams` と同じ決め:
/// 英数字と `*-._` はそのまま、空白は `+`、ほかは UTF-8 の byte を `%XX`）。
pub(crate) fn form_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'*' | b'-' | b'.' | b'_' => {
                out.push(char::from(byte));
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// 送った要求の控え: 本文と、その鍵。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub body: String,
    pub key: String,
}

/// 本文 `body` を送る時の鍵。前に送った控え（`held`）が同じ本文なら、同じ鍵。違う本文・控えが無ければ、`make` で
/// 新しい鍵を作る（capture-ledger は、同じ鍵の違う本文を断る）。
pub fn key_for(held: Option<Held>, body: &str, make: impl FnOnce() -> String) -> Held {
    match held {
        Some(held) if held.body == body => held,
        _ => Held {
            body: body.to_owned(),
            key: make(),
        },
    }
}

/// 答えの後も、控えを持ち続けるか。**届いたか分からない間だけ**（届かない＝`None`・5xx）。始めた（202）・走っている
/// （409）・断り（4xx）は確かな答えで、次に送る物は、新しい要求として送る。
pub fn keeps_key(status: Option<u16>) -> bool {
    status.is_none_or(|status| status >= 500)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(seeds: &[&str], max_depth: Option<u8>, max_pages: Option<u32>) -> Command {
        Command::Crawl(Start {
            seeds: seeds.iter().map(|seed| (*seed).to_owned()).collect(),
            max_depth,
            max_pages,
            rules: Vec::new(),
        })
    }

    #[test]
    fn クロールを始める命令を読む() {
        assert_eq!(
            parse("crawl https://example.com/"),
            Ok(start(&["https://example.com/"], None, None))
        );
        assert_eq!(
            parse("  crawl   https://example.com/docs  --depth 0 "),
            Ok(start(&["https://example.com/docs"], Some(0), None))
        );
        // 旗は、URL の前でも後ろでもよい。起点は、いくつも書ける。
        assert_eq!(
            parse("crawl --pages 10000 http://example.org https://example.com/a?b=1 --depth 10"),
            Ok(start(
                &["http://example.org", "https://example.com/a?b=1"],
                Some(10),
                Some(10_000)
            ))
        );
        assert_eq!(parse("help"), Ok(Command::Help));
        assert_eq!(parse("?"), Ok(Command::Help));
    }

    #[test]
    fn 読めない命令は_訳を言う() {
        let number = |flag, value: &str| {
            Err(Mistake::BadNumber {
                flag,
                value: value.to_owned(),
            })
        };
        for (line, want) in [
            ("", Err(Mistake::Empty)),
            ("   ", Err(Mistake::Empty)),
            (
                "start https://example.com/",
                Err(Mistake::Unknown("start".to_owned())),
            ),
            ("crawl", Err(Mistake::NoUrl)),
            ("crawl --depth 1", Err(Mistake::NoUrl)),
            (
                "crawl example.com",
                Err(Mistake::BadUrl("example.com".to_owned())),
            ),
            (
                "crawl ftp://example.com/",
                Err(Mistake::BadUrl("ftp://example.com/".to_owned())),
            ),
            (
                "crawl https://",
                Err(Mistake::BadUrl("https://".to_owned())),
            ),
            (
                "crawl https:///path",
                Err(Mistake::BadUrl("https:///path".to_owned())),
            ),
            (
                "crawl https://例.example/",
                Err(Mistake::BadUrl("https://例.example/".to_owned())),
            ),
            (
                "crawl https://example.com/ --deep 2",
                Err(Mistake::BadFlag("--deep".to_owned())),
            ),
            ("crawl https://example.com/ --depth", number("--depth", "")),
            (
                "crawl https://example.com/ --depth 11",
                number("--depth", "11"),
            ),
            (
                "crawl https://example.com/ --depth -1",
                number("--depth", "-1"),
            ),
            (
                "crawl https://example.com/ --depth two",
                number("--depth", "two"),
            ),
            (
                "crawl https://example.com/ --pages 0",
                number("--pages", "0"),
            ),
            (
                "crawl https://example.com/ --pages 10001",
                number("--pages", "10001"),
            ),
            (
                "crawl https://example.com/ --pages 1.5",
                number("--pages", "1.5"),
            ),
            (
                "crawl https://example.com/ --depth 1 --depth 2",
                Err(Mistake::Twice("--depth")),
            ),
            (
                "crawl https://example.com/ --pages 1 --pages 1",
                Err(Mistake::Twice("--pages")),
            ),
        ] {
            assert_eq!(parse(line), want, "{line}");
        }
        // 長すぎる URL・多すぎる起点。
        let long = format!("crawl https://example.com/{}", "a".repeat(MAX_URL));
        assert!(matches!(parse(&long), Err(Mistake::BadUrl(_))));
        let many = format!("crawl{}", " https://example.com/".repeat(MAX_SEEDS + 1));
        assert_eq!(parse(&many), Err(Mistake::TooManySeeds));
        let most = format!("crawl{}", " https://example.com/".repeat(MAX_SEEDS));
        assert!(parse(&most).is_ok());
    }

    #[test]
    fn 本文は_書いた欄だけを持ち_同じ中身には同じ字() {
        let body = |line: &str| match parse(line) {
            Ok(Command::Crawl(start)) => start.body(),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            body("crawl https://example.com/"),
            r#"{"seeds":["https://example.com/"]}"#
        );
        // 旗の順が違っても、同じ字。
        let full = r#"{"maxDepth":2,"maxPages":50,"seeds":["https://example.com/","https://example.org/"]}"#;
        assert_eq!(
            body("crawl https://example.com/ https://example.org/ --depth 2 --pages 50"),
            full
        );
        assert_eq!(
            body("crawl --pages 50 --depth 2 https://example.com/ https://example.org/"),
            full
        );
        // 0 も、書いたら送る（このページだけ）。
        assert_eq!(
            body("crawl https://example.com/ --depth 0"),
            r#"{"maxDepth":0,"seeds":["https://example.com/"]}"#
        );
    }

    #[test]
    fn 鍵は_同じ本文なら同じ_違う本文なら作り直す() {
        let mut made = 0;
        let mut make = || {
            made += 1;
            format!("key-{made}")
        };
        let first = key_for(None, "a", &mut make);
        assert_eq!(first.key, "key-1");
        // 同じ本文を送り直す: 同じ鍵（新しく作らない）。
        let again = key_for(Some(first.clone()), "a", &mut make);
        assert_eq!(again, first);
        // 本文が変わった: 新しい鍵。
        let other = key_for(Some(first), "b", &mut make);
        assert_eq!(
            other,
            Held {
                body: "b".to_owned(),
                key: "key-2".to_owned()
            }
        );
    }

    #[test]
    fn 控えを持ち続けるのは_届いたか分からない間だけ() {
        for status in [None, Some(500), Some(502), Some(503), Some(599)] {
            assert!(keeps_key(status), "{status:?}");
        }
        for status in [
            Some(202),
            Some(200),
            Some(400),
            Some(401),
            Some(403),
            Some(409),
            Some(422),
        ] {
            assert!(!keeps_key(status), "{status:?}");
        }
    }

    fn form(seeds: &str, follow: bool) -> Form {
        Form {
            seeds: seeds.to_owned(),
            follow,
            ..Form::default()
        }
    }

    #[test]
    fn 欄から_始める要求の本文を作る() {
        // このページだけ: 深さ 0 だけ（規則も、上限も送らない。上限の欄に字が残っていても）。
        let mut page = form(
            "  https://example.com/  \n\n https://example.org/a\n",
            false,
        );
        page.max_depth = "3".to_owned();
        page.max_pages = "x".to_owned();
        assert_eq!(
            page.start().unwrap().body(),
            r#"{"maxDepth":0,"seeds":["https://example.com/","https://example.org/a"]}"#
        );
        // 辿る: 型の規則を必ず送る。深さとページ数は、書いた時だけ。
        let mut follow = form("https://example.com/", true);
        assert_eq!(
            follow.start().unwrap().body(),
            r#"{"rules":[{"follow":"same-host"}],"seeds":["https://example.com/"]}"#
        );
        follow.preset = Preset::SiteAndOneHop;
        follow.max_depth = " 3 ".to_owned();
        follow.max_pages = "50".to_owned();
        assert_eq!(
            follow.start().unwrap().body(),
            r#"{"maxDepth":3,"maxPages":50,"rules":[{"follow":"same-site"},{"capture":"any"}],"seeds":["https://example.com/"]}"#
        );
        // 起点は、形を見ない（確かめるのは、capture-ledger）。
        assert_eq!(
            form("example.com", false).start().unwrap().seeds,
            ["example.com"]
        );
    }

    #[test]
    fn 欄を読めない時は_訳を言う() {
        assert_eq!(form("", true).start(), Err(FormMistake::NoSeeds));
        assert_eq!(form(" \n  \n", false).start(), Err(FormMistake::NoSeeds));
        for (depth, pages, want) in [
            ("-1", "", FormMistake::BadDepth("-1".to_owned())),
            ("11", "", FormMistake::BadDepth("11".to_owned())),
            ("two", "", FormMistake::BadDepth("two".to_owned())),
            ("", "0", FormMistake::BadPages("0".to_owned())),
            ("", "10001", FormMistake::BadPages("10001".to_owned())),
            ("", "1.5", FormMistake::BadPages("1.5".to_owned())),
        ] {
            let mut one = form("https://example.com/", true);
            one.max_depth = depth.to_owned();
            one.max_pages = pages.to_owned();
            assert_eq!(one.start(), Err(want), "{depth} {pages}");
        }
        // 辿る時の深さ 0 も、書いたとおりに送る（規則も送る。capture-workbench と同じ）。
        let mut zero = form("https://example.com/", true);
        zero.max_depth = "0".to_owned();
        assert_eq!(
            zero.start().unwrap().body(),
            r#"{"maxDepth":0,"rules":[{"follow":"same-host"}],"seeds":["https://example.com/"]}"#
        );
        // 端の数は、受ける。
        let mut edge = form("https://example.com/", true);
        edge.max_depth = "10".to_owned();
        edge.max_pages = "10000".to_owned();
        let start = edge.start().unwrap();
        assert_eq!((start.max_depth, start.max_pages), (Some(10), Some(10_000)));
    }

    #[test]
    fn 型の規則は_capture_workbench_の型と同じ() {
        assert_eq!(Preset::default(), Preset::Host);
        assert_eq!(Preset::Site.rules(), [("follow", "same-site")]);
        assert_eq!(
            Preset::SiteAndOneHop.rules(),
            [("follow", "same-site"), ("capture", "any")]
        );
        assert_eq!(Preset::Host.rules(), [("follow", "same-host")]);
        assert_eq!(Preset::Any.rules(), [("follow", "any")]);
        // どの型も、「撮って辿る」を 1 本持つ（無いと、capture-ledger が断る）。
        for preset in Preset::ALL {
            assert!(preset.rules().iter().any(|(action, _)| *action == "follow"));
        }
    }

    #[test]
    fn 確かめの行き先を組む() {
        let mut one = form(
            "https://example.com/a b?q=1&r=日本\nhttps://example.org/",
            true,
        );
        one.preset = Preset::SiteAndOneHop;
        assert_eq!(
            one.check_target().as_deref(),
            Some(
                "/api/crawl-rules/check?seed=https%3A%2F%2Fexample.com%2Fa+b%3Fq%3D1%26r%3D%E6%97%A5%E6%9C%AC&seed=https%3A%2F%2Fexample.org%2F&rule=follow%3Asame-site&rule=capture%3Aany"
            )
        );
        // 辿らない時・起点が無い時は、確かめる物が無い。
        assert_eq!(form("https://example.com/", false).check_target(), None);
        assert_eq!(form("", true).check_target(), None);
    }
}
