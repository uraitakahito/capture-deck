//! 画面の字（日本語と英語）。字が少ないので、表に直に持つ。
use capture_deck_core::view::View;

use crate::app::Trouble;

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

    /// 言語の名（`ja`・`en`）。server への頼みの `Accept-Language` に書く（capture-ledger が、誤りの文をこの言語で返す）。
    pub fn id(self) -> &'static str {
        match self {
            Self::Ja => "ja",
            Self::En => "en",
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

/// 見えているクロールが、capture-ledger の本物である事の知らせ。`pages` は、見ているクロールの、読めたページの数
/// （まだ読めていなければ、無い）。
pub fn live_note(lang: Lang, crawls: usize, pages: Option<usize>) -> String {
    match (lang, pages) {
        (Lang::Ja, Some(pages)) => {
            format!("capture-ledger のクロール {crawls} 件・見ているクロールのページ {pages} 枚")
        }
        (Lang::Ja, None) => format!("capture-ledger のクロール {crawls} 件"),
        (Lang::En, Some(pages)) => {
            format!("{crawls} crawls from capture-ledger, {pages} pages in the watched crawl")
        }
        (Lang::En, None) => format!("{crawls} crawls from capture-ledger"),
    }
}

/// 出来事の時刻の字（画面が起きてからの分と秒。`+03:07`）。
pub fn stamp(at: f64) -> String {
    let seconds = at.max(0.0) as u64;
    format!("+{:02}:{:02}", seconds / 60, seconds % 60)
}

/// 出来事の字。
pub fn event(lang: Lang, event: &capture_deck_core::events::Event) -> String {
    use capture_deck_core::crawl::PageState;
    use capture_deck_core::events::Event;
    match (lang, event) {
        (Lang::Ja, Event::CrawlStarted { crawl, origin }) => format!("{crawl} 始まった {origin}"),
        (Lang::En, Event::CrawlStarted { crawl, origin }) => format!("{crawl} started {origin}"),
        (_, Event::CrawlEnded { crawl, state, .. }) => {
            format!("{crawl} {}", crawl_state(lang, *state))
        }
        (
            Lang::Ja,
            Event::Progress {
                crawl,
                captured,
                failed,
            },
        ) => match failed {
            0 => format!("{crawl} 取れた +{captured}"),
            _ => format!("{crawl} 取れた +{captured}・取れず +{failed}"),
        },
        (
            Lang::En,
            Event::Progress {
                crawl,
                captured,
                failed,
            },
        ) => match failed {
            0 => format!("{crawl} captured +{captured}"),
            _ => format!("{crawl} captured +{captured}, failed +{failed}"),
        },
        (
            _,
            Event::Page {
                state,
                path,
                reason,
            },
        ) => {
            let what = match state {
                PageState::Captured => t(lang, "取れた", "captured"),
                PageState::Failed => t(lang, "取れず", "failed"),
                PageState::Skipped => t(lang, "取らない", "skipped"),
                PageState::Pending => t(lang, "待ち", "pending"),
            };
            match reason {
                Some(reason) => format!("{what} {path}（{reason}）"),
                None => format!("{what} {path}"),
            }
        }
        (Lang::Ja, Event::Found { pages }) => format!("ページを見つけた +{pages}"),
        (Lang::En, Event::Found { pages }) => format!("found pages +{pages}"),
        (Lang::Ja, Event::More { pages }) => format!("ほか {pages} 枚の結末が決まった"),
        (Lang::En, Event::More { pages }) => format!("{pages} more pages settled"),
    }
}

/// サインアウトの link。
pub fn sign_out(lang: Lang) -> &'static str {
    t(lang, "サインアウト", "Sign out")
}

/// server に訊けなかった時の知らせ。
pub fn trouble(lang: Lang, trouble: &Trouble) -> String {
    match (lang, trouble) {
        (Lang::Ja, Trouble::SignedOut) => "サインインが切れた".to_owned(),
        (Lang::En, Trouble::SignedOut) => "Signed out".to_owned(),
        (Lang::Ja, Trouble::Status(status)) => format!("server が {status} で答えた"),
        (Lang::En, Trouble::Status(status)) => format!("The server answered {status}"),
        (Lang::Ja, Trouble::Unreachable) => "server に届かない".to_owned(),
        (Lang::En, Trouble::Unreachable) => "Cannot reach the server".to_owned(),
        (Lang::Ja, Trouble::Unreadable(what)) => format!("server の答えを読めない（{what}）"),
        (Lang::En, Trouble::Unreadable(what)) => {
            format!("Cannot read the server's answer ({what})")
        }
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
        CrawlState::NoLinks => t(lang, "リンクなし", "No links"),
        CrawlState::MaxDepth => t(lang, "深さの上限で打ち切り", "Stopped at the depth limit"),
        CrawlState::MaxPages => t(
            lang,
            "ページ数の上限で打ち切り",
            "Stopped at the page limit",
        ),
        CrawlState::Stopped => t(lang, "止まった", "Stopped"),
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
