//! 音: 出来事ごとに、短く鳴らす音（合成する音の、音符の並び）。
//!
//! 音の file は、持たない。鳴らす層（ブラウザでは Web Audio）が、ここの音符を、sine の音として合成する。どれも、
//! 0.5 秒より短く、続く音は無い。鳴らすかは、人が決める（初めは、鳴らさない。[`from_search`]）。
use crate::crawl::{Crawl, CrawlState};

/// 鳴らす音（何が起きたか）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    /// 見せ方か、画面を替えた。
    Switch,
    /// クロールか、ページを選んだ。
    Choose,
    /// 頼んだクロールが、始まった。
    Started,
    /// 走っていたクロールが、取れなかったページ無しで、終わった。
    Ended,
    /// 走っていたクロールが、失敗したか、取れなかったページを残して、終わった。
    Failed,
    /// 頼みを断られた（届いたか分からない時も）。
    Refused,
}

/// 音符 1 つ: 周波数（Hz）・始め（音の頭からの秒）・長さ（秒）・強さ（0 から 1）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    pub hz: f32,
    pub at: f64,
    pub length: f64,
    pub peak: f32,
}

const fn note(hz: f32, at: f64, length: f64, peak: f32) -> Note {
    Note {
        hz,
        at,
        length,
        peak,
    }
}

// 音ごとの、音符の並び。
const SWITCH: &[Note] = &[note(660.0, 0.0, 0.07, 0.10)];
const CHOOSE: &[Note] = &[note(880.0, 0.0, 0.05, 0.08)];
const STARTED: &[Note] = &[note(523.0, 0.0, 0.14, 0.14), note(784.0, 0.10, 0.20, 0.14)];
const ENDED: &[Note] = &[note(659.0, 0.0, 0.18, 0.16), note(880.0, 0.14, 0.30, 0.16)];
const FAILED: &[Note] = &[note(440.0, 0.0, 0.18, 0.16), note(330.0, 0.16, 0.30, 0.16)];
const REFUSED: &[Note] = &[note(220.0, 0.0, 0.22, 0.16)];

impl Sound {
    /// この音の、音符の並び。よい知らせは上がり、悪い知らせは下がる。操作の音（替えた・選んだ）は、1 音で、小さい。
    pub fn notes(self) -> &'static [Note] {
        match self {
            Self::Switch => SWITCH,
            Self::Choose => CHOOSE,
            Self::Started => STARTED,
            Self::Ended => ENDED,
            Self::Failed => FAILED,
            Self::Refused => REFUSED,
        }
    }
}

/// URL の `?…` の `sound=`（音を鳴らすか。`on` か `off`）。無い・知らない字なら `None`（鳴らさない）。
/// 同じ名が 2 度在れば、初めの物を読む。
pub fn from_search(search: &str) -> Option<bool> {
    search
        .trim_start_matches('?')
        .split('&')
        .find_map(|pair| pair.strip_prefix("sound="))
        .and_then(|value| match value {
            "on" => Some(true),
            "off" => Some(false),
            _ => None,
        })
}

/// クロールの一覧の前と後を比べて、鳴らす音を決める: **前に走っていて、後で終わっているクロール**が在れば、その音
/// （1 つでも、失敗か、取れなかったページを残した物が在れば [`Sound::Failed`]。無ければ [`Sound::Ended`]）。
/// 取れなかったページを残したかは、様子（[`CrawlState::CompletedWithFailures`]）と、取れなかった数の両方で見る
/// （深さやページの数の上限で打ち切ったクロールは、様子が言わない）。
/// 前に無かったクロール（開いた時にもう終わっていた物・一覧に後から現れた物）では、鳴らさない。
pub fn finished(before: &[Crawl], after: &[Crawl]) -> Option<Sound> {
    let mut ended = after
        .iter()
        .filter(|crawl| crawl.state != CrawlState::Running)
        .filter(|crawl| {
            before
                .iter()
                .any(|old| old.key == crawl.key && old.state == CrawlState::Running)
        })
        .peekable();
    ended.peek()?;
    let bad = |crawl: &Crawl| {
        crawl.failed > 0
            || matches!(
                crawl.state,
                CrawlState::Failed | CrawlState::CompletedWithFailures
            )
    };
    Some(if ended.any(bad) {
        Sound::Failed
    } else {
        Sound::Ended
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 音は_どれも短く_小さい() {
        for sound in [
            Sound::Switch,
            Sound::Choose,
            Sound::Started,
            Sound::Ended,
            Sound::Failed,
            Sound::Refused,
        ] {
            let notes = sound.notes();
            assert!(!notes.is_empty(), "{sound:?}");
            for note in notes {
                assert!(note.at + note.length <= 0.5, "{sound:?}");
                assert!(note.peak > 0.0 && note.peak <= 0.2, "{sound:?}");
                assert!((100.0..2000.0).contains(&note.hz), "{sound:?}");
            }
        }
        // よい知らせは上がり、悪い知らせは下がる。
        let rises = |sound: Sound| sound.notes()[1].hz > sound.notes()[0].hz;
        assert!(rises(Sound::Started) && rises(Sound::Ended) && !rises(Sound::Failed));
    }

    #[test]
    fn 引数から_音を鳴らすかを読む() {
        assert_eq!(from_search("?sound=on"), Some(true));
        assert_eq!(from_search("view=deck&sound=off"), Some(false));
        assert_eq!(from_search("?sound=on&sound=off"), Some(true));
        for search in ["", "?view=deck", "?sound=loud", "?xsound=on"] {
            assert_eq!(from_search(search), None, "{search}");
        }
    }

    fn crawl(key: &str, state: CrawlState) -> Crawl {
        Crawl {
            key: key.to_owned(),
            id: key.to_owned(),
            origin: format!("{key}.example.com/"),
            state,
            depth: 0,
            max_depth: 2,
            captured: 1,
            failed: 0,
            pending: 0,
            links: 0,
            started: String::new(),
            listing: Default::default(),
        }
    }

    #[test]
    fn 走っていたクロールが終わった時だけ_鳴らす() {
        let before = [
            crawl("a", CrawlState::Running),
            crawl("b", CrawlState::Running),
            crawl("old", CrawlState::Completed),
        ];
        // まだ走っている。
        assert_eq!(finished(&before, &before), None);
        // a が、取れなかったページ無しで終わった。
        let ended = [
            crawl("a", CrawlState::MaxPages),
            crawl("b", CrawlState::Running),
            crawl("old", CrawlState::Completed),
        ];
        assert_eq!(finished(&before, &ended), Some(Sound::Ended));
        // 2 つ終わり、片方が、取れなかったページを残した。
        let mixed = [
            crawl("a", CrawlState::Completed),
            crawl("b", CrawlState::CompletedWithFailures),
        ];
        assert_eq!(finished(&before, &mixed), Some(Sound::Failed));
        assert_eq!(
            finished(&before, &[crawl("a", CrawlState::Failed)]),
            Some(Sound::Failed)
        );
        // 上限で打ち切ったクロールも、取れなかったページを残していれば、悪い終わり（様子は、それを言わない）。
        let mut cut = crawl("a", CrawlState::MaxPages);
        cut.failed = 2;
        assert_eq!(finished(&before, &[cut]), Some(Sound::Failed));
        // 前に無かったクロール（もう終わっている）と、前から終わっていたクロールでは、鳴らさない。
        let appeared = [
            crawl("new", CrawlState::Completed),
            crawl("a", CrawlState::Running),
            crawl("old", CrawlState::Failed),
        ];
        assert_eq!(finished(&before, &appeared), None);
        assert_eq!(finished(&[], &ended), None);
    }
}
