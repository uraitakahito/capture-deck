//! 見せ方。同じ画面（[`crate::screen::Screen`]）を、3 つの見せ方で開ける。
//!
//! URL では `?view=<名>` で運ぶ（path は変えない）。無ければ [`View::default`]。

/// 見せ方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    /// 表: タブと表で見る。
    Table,
    /// 卓: 1 枚の卓で見守る。
    #[default]
    Deck,
    /// 空間: 3D の空間で眺める。
    Space,
}

impl View {
    /// どの見せ方も（切り替えに並べる順）。
    pub const ALL: [Self; 3] = [Self::Table, Self::Deck, Self::Space];

    /// URL に書く名。
    pub fn name(self) -> &'static str {
        match self {
            Self::Table => "table",
            Self::Deck => "deck",
            Self::Space => "space",
        }
    }

    /// 名から引く。知らない名は `None`。
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|view| view.name() == name)
    }

    /// URL の `?…`（頭の `?` は有っても無くてもよい）の `view=` から引く。無い・知らない名なら `None`。
    /// 同じ名が 2 度在れば、初めの物を読む。
    pub fn from_search(search: &str) -> Option<Self> {
        search
            .trim_start_matches('?')
            .split('&')
            .find_map(|pair| pair.strip_prefix("view="))
            .and_then(Self::parse)
    }

    /// この見せ方を選んだ URL の `?…`。
    pub fn search(self) -> String {
        format!("?view={}", self.name())
    }
}

/// URL の `?…` に、`boot=off`（起動の演出を、出さない）が在るか。
pub fn boot_off_from_search(search: &str) -> bool {
    search
        .trim_start_matches('?')
        .split('&')
        .any(|pair| pair == "boot=off")
}

/// URL の `?…` の `motion=`（動きを出すか。`on` か `off`）。無い・知らない字なら `None`（端末の好みに従う）。
/// 同じ名が 2 度在れば、初めの物を読む。
pub fn motion_from_search(search: &str) -> Option<bool> {
    search
        .trim_start_matches('?')
        .split('&')
        .find_map(|pair| pair.strip_prefix("motion="))
        .and_then(|value| match value {
            "on" => Some(true),
            "off" => Some(false),
            _ => None,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 既定は_卓() {
        assert_eq!(View::default(), View::Deck);
    }

    #[test]
    fn 名は_その見せ方に戻る() {
        for view in View::ALL {
            assert_eq!(View::parse(view.name()), Some(view));
            assert_eq!(View::from_search(&view.search()), Some(view));
        }
    }

    #[test]
    fn 引数から_起動の演出を出さない印を読む() {
        assert!(boot_off_from_search("?boot=off"));
        assert!(boot_off_from_search("view=deck&boot=off&motion=on"));
        for search in ["", "?view=deck", "?boot=on", "?boot=offx", "?xboot=off"] {
            assert!(!boot_off_from_search(search), "{search}");
        }
    }

    #[test]
    fn 引数から_見せ方を読む() {
        assert_eq!(View::from_search("?view=table"), Some(View::Table));
        assert_eq!(View::from_search("view=space"), Some(View::Space));
        assert_eq!(View::from_search("?a=1&view=deck&b=2"), Some(View::Deck));
        assert_eq!(
            View::from_search("?view=table&view=space"),
            Some(View::Table)
        );
    }

    #[test]
    fn 無い名と知らない名は_読まない() {
        for search in [
            "",
            "?",
            "?view=",
            "?view=Table",
            "?view=3d",
            "?preview=table",
            "?views=table",
        ] {
            assert_eq!(View::from_search(search), None, "{search}");
        }
    }

    #[test]
    fn url_の引数から_動きを出すかを読む() {
        assert_eq!(motion_from_search("?view=space&motion=off"), Some(false));
        assert_eq!(motion_from_search("motion=on&view=deck"), Some(true));
        // 無い・知らない字は、決めない（端末の好みに従う）。
        for search in ["", "?view=space", "?motion=", "?motion=yes", "?emotion=off"] {
            assert_eq!(motion_from_search(search), None, "{search}");
        }
        // 同じ名が 2 度在れば、初めの物。
        assert_eq!(motion_from_search("?motion=off&motion=on"), Some(false));
    }
}
