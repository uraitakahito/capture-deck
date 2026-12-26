//! 画面の字（日本語と英語）。段 0 は字が少ないので、表に直に持つ。
use capture_deck_core::view::View;

/// 画面の言語。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    Ja,
    En,
}

impl Lang {
    /// `<html lang>` の値（`ja`・`en`・`en-US` など）から引く。どちらでもなければ `None`。
    pub fn parse(id: &str) -> Option<Self> {
        match id.split('-').next()?.to_ascii_lowercase().as_str() {
            "ja" => Some(Self::Ja),
            "en" => Some(Self::En),
            _ => None,
        }
    }
}

/// 上の帯の左に出す名。
pub const BRAND: &str = "CAPTURE//DECK";

/// 見せ方の名（切り替えに出す）。
pub fn view_name(lang: Lang, view: View) -> &'static str {
    match (lang, view) {
        (Lang::Ja, View::Table) => "表",
        (Lang::Ja, View::Deck) => "卓",
        (Lang::Ja, View::Space) => "空間",
        (Lang::En, View::Table) => "Table",
        (Lang::En, View::Deck) => "Deck",
        (Lang::En, View::Space) => "Space",
    }
}

/// 見せ方の説明（切り替えの hover と、骨の画面の見出しに出す）。
pub fn view_about(lang: Lang, view: View) -> &'static str {
    match (lang, view) {
        (Lang::Ja, View::Table) => "タブと表で見る",
        (Lang::Ja, View::Deck) => "1 枚の卓で見守る",
        (Lang::Ja, View::Space) => "3D の空間で眺める",
        (Lang::En, View::Table) => "Tabs and tables",
        (Lang::En, View::Deck) => "One deck to watch over",
        (Lang::En, View::Space) => "A 3D space to look around",
    }
}

/// 言語に合う方の字を選ぶ（字の少ない間は、使う所に 2 つの言語を並べて書く）。
pub fn t(lang: Lang, ja: &'static str, en: &'static str) -> &'static str {
    match lang {
        Lang::Ja => ja,
        Lang::En => en,
    }
}

/// 骨の画面に出す、見えている物が作り物である事の知らせ。
pub fn sample_note(lang: Lang) -> &'static str {
    t(
        lang,
        "作り物のデータ（まだ capture-ledger につないでいない）",
        "Sample data (not connected to capture-ledger yet)",
    )
}

/// クロールの様子の字。
pub fn crawl_state(lang: Lang, state: capture_deck_core::crawl::CrawlState) -> &'static str {
    use capture_deck_core::crawl::CrawlState;
    match state {
        CrawlState::Running => t(lang, "走行中", "Running"),
        CrawlState::Completed => t(lang, "完走", "Completed"),
        CrawlState::CompletedWithFailures => t(lang, "完走・取れずあり", "Completed, some failed"),
        CrawlState::SinglePage => t(lang, "このページだけ", "This page only"),
        CrawlState::Failed => t(lang, "失敗", "Failed"),
    }
}

/// 許しの文の一覧への link の字。
pub fn licenses(lang: Lang) -> &'static str {
    t(lang, "ライセンス", "Licenses")
}

/// 知らない URL を開いた時の知らせ。
pub fn lost(lang: Lang) -> &'static str {
    match lang {
        Lang::Ja => "この URL の画面はありません。",
        Lang::En => "There is no screen at this URL.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 言語は_頭の名で引く() {
        assert_eq!(Lang::parse("ja"), Some(Lang::Ja));
        assert_eq!(Lang::parse("en-US"), Some(Lang::En));
        assert_eq!(Lang::parse("EN"), Some(Lang::En));
        assert_eq!(Lang::parse("fr"), None);
        assert_eq!(Lang::parse(""), None);
    }

    #[test]
    fn 見せ方の名は_言語の中で重ならない() {
        for lang in [Lang::Ja, Lang::En] {
            let names: Vec<_> = View::ALL
                .iter()
                .map(|view| view_name(lang, *view))
                .collect();
            for (i, name) in names.iter().enumerate() {
                assert!(!names[..i].contains(name), "{name}");
            }
        }
    }
}
