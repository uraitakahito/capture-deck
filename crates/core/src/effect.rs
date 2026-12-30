//! 効果: 「灯る」（変わった物が、短く光って落ち着く）と、「脈」（走っている物が、ゆっくり明るさを行き来する）。
//!
//! 持つのは、**始まった時刻**だけ（[`Lights`]）。明るさは、描く時に、今の時刻から計算する（[`lit`]・[`pulse`]。純な関数）。
//! だから、画面は、効果が動いている間だけ描き直せばよく（[`Lights::any`]）、止まっている時は、何もしない。
//!
//! - 灯る: 読み直しの前と後を比べて、変わった物の鍵を出す（[`settled`]・[`moved`]。出来事の流れ [`crate::events`] と
//!   同じ比べ方）。
//! - 脈: 続く効果なので、画面は、[`PULSE_PACE`] おきにだけ描き直す（毎回は、描かない）。
//!
//! 動きを切っている時に、灯さない・脈を打たせないのは、画面の側の決め。
use std::collections::HashMap;

use crate::crawl::{Crawl, CrawlState, Page, PageState};

/// 灯った物が、落ち着くまでの長さ（秒）。
pub const LIT_SECONDS: f64 = 1.2;
/// 脈の、1 往復の長さ（秒）。
pub const PULSE_SECONDS: f64 = 2.4;
/// 脈だけが動いている時に、描き直す間（秒）。
pub const PULSE_PACE: f64 = 0.15;
/// 移り（見せ方・画面を替えた時に、上から下へ 1 度走る線）の長さ（秒）。
pub const SWEEP_SECONDS: f64 = 0.3;
/// 起動の演出（起きた時に 1 度。名と、3 つの見せ方の名が、順に灯る）の長さ（秒）。
pub const BOOT_SECONDS: f64 = 1.4;
/// 1 度の比べで灯す数の上限（何百枚も、1 度に結末が決まった時に、画面中を光らせない）。
pub const LIT_MAX: usize = 200;

/// `since` に灯った物の、`now` の明るさ（1 から 0 へ。初めに速く、後はゆっくり落ちる）。灯る前と、落ち着いた後は 0。
pub fn lit(since: f64, now: f64) -> f32 {
    // 落ち着いたかの境は、[`Lights::any`] が捨てる境と、同じ式で見る。
    let age = now - since;
    if !(0.0..LIT_SECONDS).contains(&age) {
        return 0.0;
    }
    let rest = (1.0 - age / LIT_SECONDS) as f32;
    rest * rest
}

/// `since` に始まった、長さ `seconds` の動きの、`now` の進み（0 から 1）。始まる前と、終わった後は `None`。
pub fn through(since: f64, seconds: f64, now: f64) -> Option<f32> {
    let age = now - since;
    (0.0..seconds)
        .contains(&age)
        .then(|| (age / seconds) as f32)
}

/// 脈の、`now` の強さ（0 から 1 を、滑らかに行き来する。[`PULSE_SECONDS`] で 1 往復）。
pub fn pulse(now: f64) -> f32 {
    let turn = (now / PULSE_SECONDS).fract() * std::f64::consts::TAU;
    (0.5 - 0.5 * turn.cos()) as f32
}

/// 灯っている物（鍵と、灯った時刻）と、次に時刻を知った時に灯す物。
///
/// 読み直しの答えを受けた時（[`Lights::light`]）は、画面が、今の時刻を知らない事が在る（前に描いた時の時刻しか
/// 持たない）。だから、灯す時刻は、次に時刻を渡された時（[`Lights::any`]。描く回の頭）に決める。
#[derive(Clone, Debug, Default)]
pub struct Lights {
    since: HashMap<String, f64>,
    fresh: Vec<String>,
}

impl Lights {
    /// `keys` を灯す（時刻は、次の [`Lights::any`] が決める。もう灯っている物は、灯し直す）。
    pub fn light(&mut self, keys: impl IntoIterator<Item = String>) {
        self.fresh.extend(keys);
    }

    /// `key` の、`now` の明るさ（灯っていなければ 0）。
    pub fn level(&self, key: &str, now: f64) -> f32 {
        self.since.get(key).map_or(0.0, |since| lit(*since, now))
    }

    /// 待っていた物を `now` に灯し、落ち着いた物を捨てて、まだ灯っている物が在るかを返す。
    pub fn any(&mut self, now: f64) -> bool {
        for key in self.fresh.drain(..) {
            self.since.insert(key, now);
        }
        self.since.retain(|_, since| now - *since < LIT_SECONDS);
        !self.since.is_empty()
    }

    /// `now` に、灯っている数（時刻を待っている物も、数える）。
    pub fn count(&self, now: f64) -> usize {
        let lit = self
            .since
            .iter()
            .filter(|(key, since)| now - **since < LIT_SECONDS && !self.fresh.contains(key));
        lit.count() + self.fresh.len()
    }

    /// みな消す（動きを切った時）。
    pub fn clear(&mut self) {
        self.since.clear();
        self.fresh.clear();
    }
}

/// ページの読み直しの前と後を比べて、灯すページの鍵を出す: **結末が、取れた・取れなかったに決まったページ**（前は、
/// 違う様子だった物と、前に無くて、もう決まっている物）。[`LIT_MAX`] まで。
pub fn settled(before: &[Page], after: &[Page]) -> Vec<String> {
    let known: HashMap<&str, PageState> = before
        .iter()
        .map(|page| (page.key.as_str(), page.state))
        .collect();
    after
        .iter()
        .filter(|page| matches!(page.state, PageState::Captured | PageState::Failed))
        .filter(|page| known.get(page.key.as_str()) != Some(&page.state))
        .take(LIT_MAX)
        .map(|page| page.key.clone())
        .collect()
}

/// クロールの一覧の前と後を比べて、灯すクロールの鍵を出す: 新しく現れた物・走っていて、数（取れた・取れなかった）が
/// 増えた物・走っていて、終わった物。
pub fn moved(before: &[Crawl], after: &[Crawl]) -> Vec<String> {
    let known: HashMap<&str, &Crawl> = before
        .iter()
        .map(|crawl| (crawl.key.as_str(), crawl))
        .collect();
    after
        .iter()
        .filter(|crawl| match known.get(crawl.key.as_str()) {
            None => true,
            Some(old) => {
                old.state == CrawlState::Running
                    && (crawl.state != CrawlState::Running
                        || crawl.captured > old.captured
                        || crawl.failed > old.failed)
            }
        })
        .map(|crawl| crawl.key.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 灯った物は_初めがいちばん明るく_落ち着くと消える() {
        assert_eq!(lit(10.0, 10.0), 1.0);
        // 落ちる一方。
        let levels: Vec<f32> = (0..=12)
            .map(|step| lit(10.0, 10.0 + f64::from(step) * 0.1))
            .collect();
        assert!(
            levels.windows(2).all(|pair| pair[0] >= pair[1]),
            "{levels:?}"
        );
        // 初めに速く落ちる（半分の時に、半分より暗い）。
        assert!(lit(10.0, 10.0 + LIT_SECONDS / 2.0) < 0.5);
        // 灯る前と、落ち着いた後は、0。
        assert_eq!(lit(10.0, 9.9), 0.0);
        assert_eq!(lit(0.0, LIT_SECONDS), 0.0);
        assert_eq!(lit(10.0, 99.0), 0.0);
    }

    #[test]
    fn 動きの進みは_始まりから終わりまでだけ在る() {
        assert_eq!(through(5.0, 2.0, 5.0), Some(0.0));
        assert_eq!(through(5.0, 2.0, 6.0), Some(0.5));
        assert_eq!(through(5.0, 2.0, 4.9), None);
        assert_eq!(through(5.0, 2.0, 7.0), None);
        assert_eq!(through(0.0, SWEEP_SECONDS, SWEEP_SECONDS), None);
    }

    #[test]
    fn 脈は_0_と_1_の間を_決めた長さで行き来する() {
        assert!(pulse(0.0).abs() < 1e-6);
        assert!((pulse(PULSE_SECONDS / 2.0) - 1.0).abs() < 1e-6);
        assert!(pulse(PULSE_SECONDS).abs() < 1e-6);
        assert!((pulse(PULSE_SECONDS / 4.0) - 0.5).abs() < 1e-6);
        assert!((0..100).all(|step| (0.0..=1.0).contains(&pulse(f64::from(step) * 0.07))));
    }

    #[test]
    fn 灯っている物は_次に知った時刻で灯り_落ち着いたら捨てる() {
        let mut lights = Lights::default();
        assert!(!lights.any(0.0));
        // 灯す時刻は、次に時刻を渡された時に決まる（それまでは、明るさが無い。数には、入る）。
        lights.light(["a".to_owned(), "b".to_owned()]);
        assert_eq!((lights.level("a", 1.0), lights.count(1.0)), (0.0, 2));
        assert!(lights.any(1.0));
        assert_eq!(lights.level("a", 1.0), 1.0);
        assert_eq!(lights.level("nobody", 1.0), 0.0);
        // b を灯し直す。
        lights.light(["b".to_owned()]);
        assert_eq!(lights.count(1.5), 2);
        assert!(lights.any(1.5));
        // a は落ち着き、灯し直した b は、まだ灯っている。
        assert_eq!(lights.count(1.0 + LIT_SECONDS), 1);
        assert!(lights.any(1.0 + LIT_SECONDS));
        assert!(lights.level("b", 1.0 + LIT_SECONDS) > 0.0);
        assert!(!lights.any(1.5 + LIT_SECONDS));
        assert_eq!(lights.count(1.5 + LIT_SECONDS), 0);
        lights.light(["c".to_owned()]);
        lights.clear();
        assert_eq!(lights.count(9.0), 0);
        assert!(!lights.any(9.0));
    }

    fn page(key: &str, state: PageState) -> Page {
        Page {
            key: key.to_owned(),
            path: key.to_owned(),
            parent: None,
            depth: 0,
            state,
            reason: None,
        }
    }

    #[test]
    fn 結末が決まったページだけを灯す() {
        let before = [
            page("root", PageState::Captured),
            page("a", PageState::Pending),
            page("b", PageState::Pending),
            page("c", PageState::Pending),
            page("d", PageState::Failed),
        ];
        let after = [
            page("root", PageState::Captured),
            page("a", PageState::Captured),
            page("b", PageState::Failed),
            page("c", PageState::Skipped),
            page("d", PageState::Failed),
            page("new-pending", PageState::Pending),
            page("new-captured", PageState::Captured),
        ];
        assert_eq!(settled(&before, &after), ["a", "b", "new-captured"]);
        assert_eq!(settled(&after, &after), [] as [&str; 0]);
        // 1 度に灯す数には、上限が在る。
        let many: Vec<Page> = (0..LIT_MAX + 50)
            .map(|at| page(&format!("p{at}"), PageState::Captured))
            .collect();
        assert_eq!(settled(&[], &many).len(), LIT_MAX);
    }

    fn crawl(key: &str, state: CrawlState, captured: u32, failed: u32) -> Crawl {
        Crawl {
            key: key.to_owned(),
            id: key.to_owned(),
            origin: format!("{key}.example.com/"),
            state,
            depth: 0,
            max_depth: 2,
            captured,
            failed,
            pending: 0,
            links: 0,
            started: String::new(),
            listing: Default::default(),
        }
    }

    #[test]
    fn 動いたクロールだけを灯す() {
        let before = [
            crawl("still", CrawlState::Running, 3, 0),
            crawl("more", CrawlState::Running, 3, 0),
            crawl("failed-more", CrawlState::Running, 3, 0),
            crawl("ended", CrawlState::Running, 3, 0),
            crawl("old", CrawlState::Completed, 9, 0),
        ];
        let after = [
            crawl("new", CrawlState::Running, 0, 0),
            crawl("still", CrawlState::Running, 3, 0),
            crawl("more", CrawlState::Running, 4, 0),
            crawl("failed-more", CrawlState::Running, 3, 1),
            crawl("ended", CrawlState::Completed, 3, 0),
            // 終わっていたクロールは、数が違っても、灯さない。
            crawl("old", CrawlState::Completed, 10, 0),
        ];
        assert_eq!(
            moved(&before, &after),
            ["new", "more", "failed-more", "ended"]
        );
        assert_eq!(moved(&after, &after), [] as [&str; 0]);
    }
}
