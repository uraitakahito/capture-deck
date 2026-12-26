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

#[cfg(test)]
mod tests {
    use super::*;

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
