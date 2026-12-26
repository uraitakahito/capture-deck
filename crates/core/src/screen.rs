//! URL の path と画面の対応。path は「何を見るか」を言い、見せ方（[`crate::view::View`]）は別に持つ。
//!
//! server は、ここに在る path にだけ画面の HTML を返す。画面は、同じ表で開く物を決める。両方が同じ表を読むので、
//! 片方だけが知っている path は作れない。

/// 画面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// クロールの一覧。
    Crawls,
}

impl Screen {
    /// どの画面も。
    pub const ALL: [Self; 1] = [Self::Crawls];

    /// path（`?` より前）から画面を引く。`/` は入口で、クロールの一覧を開く。知らない path は `None`。
    pub fn parse(path: &str) -> Option<Self> {
        match path {
            "/" | "/crawls" => Some(Self::Crawls),
            _ => None,
        }
    }

    /// この画面の path。
    pub fn path(self) -> &'static str {
        match self {
            Self::Crawls => "/crawls",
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

    #[test]
    fn 画面の_path_の頭の語は_server_の道の名を取らない() {
        for screen in Screen::ALL {
            let head = screen.path().trim_start_matches('/').split('/').next();
            let head = head.expect("頭の語");
            assert!(!SERVER_HEADS.contains(&head), "{}", screen.path());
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
    fn 入口とクロールの一覧は_同じ画面を開く() {
        assert_eq!(Screen::parse("/"), Some(Screen::Crawls));
        assert_eq!(Screen::parse("/crawls"), Some(Screen::Crawls));
    }

    #[test]
    fn 知らない_path_は_画面にしない() {
        for path in [
            "",
            "/crawls/",
            "/Crawls",
            "/api/crawls",
            "/static/boot.js",
            "//crawls",
        ] {
            assert_eq!(Screen::parse(path), None, "{path}");
        }
    }

    #[test]
    fn どの画面の_path_も_その画面に戻る() {
        for screen in Screen::ALL {
            assert_eq!(Screen::parse(screen.path()), Some(screen));
        }
    }
}
