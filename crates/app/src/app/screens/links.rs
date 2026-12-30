//! リンクの構成の画面の様子と、殻とのつなぎ。
//!
//! 読むのは 2 つ: クロール 1 本の構成（開いた時。**そのクロールが走っている間だけ**、間を置いて読み直す）と、選んだ
//! ページの出入りのリンク（ページを選んだ時。構成を読み直したら、捨てて読み直す。capture-workbench と同じ）。
//! クロールが走っているかは、クロールの一覧（殻が、もう間を置いて読んでいる）で見る。一覧に無いクロールは、開いた時に
//! 1 度だけ読む。走り終えたのを見たら、終わりの形を、もう 1 度だけ読む（卓と空間の、同じ答えの読みと、同じ決め）。
//!
//! ページを選ぶと、URL を、そのページの形に書き替える（履歴は増やさない。capture-workbench と同じ）。
use std::collections::BTreeSet;

use capture_deck_core::crawl::CrawlState;
use capture_deck_core::links::{self, PageLinks, Structure};
use capture_deck_core::screen::Screen;

use super::{Reading, Topic};
use crate::app::{App, Effect, Refusal, Session, Trouble};
use crate::text;

/// リンクの構成の画面で、人がした事（view が立て、殻が受ける）。
#[derive(Default)]
pub struct Acts {
    /// 木の行・入るリンク・出るリンクで、ページを選んだ（ページの id）。
    pub pick: Option<String>,
    /// 行の、畳む・開くを押した（ページの id）。
    pub toggle: Option<String>,
    /// 「深さ 1 より下を畳む」（真）・「全部開く」（偽）を押した。
    pub fold: Option<bool>,
}

/// リンクの構成の画面の様子。
#[derive(Default)]
pub struct Links {
    /// 開いているクロールの id の全体（開いていなければ、空）。
    pub crawl: String,
    /// 選んだページの id。
    pub spot: Option<String>,
    /// 構成。
    pub list: Reading<Structure>,
    /// 選んだページの、出入りのリンク。
    pub page: Reading<PageLinks>,
    /// 畳んでいるページの id。
    pub collapsed: BTreeSet<String>,
    /// 開いた時の畳み方を、もう決めたか（初めて読めた時に、1 度だけ決める。読み直しでは、人の畳み方を残す）。
    settled: bool,
    /// 構成を、最後に訊いた時刻（起きてからの秒）。
    asked_at: Option<f64>,
    /// 前に見た時、このクロールは、走っていた（走り終えたのを見たら、終わりの形を、もう 1 度だけ読む）。
    was_running: bool,
    pub acts: Acts,
}

impl Links {
    /// クロール `crawl` の構成を、ページ `page` を選んだ形で開く。クロールが替わったら、前の物をみな捨てる。
    pub fn open(&mut self, crawl: &str, page: Option<String>) {
        if self.crawl != crawl {
            *self = Self {
                crawl: crawl.to_owned(),
                ..Self::default()
            };
        }
        self.list.refresh();
        self.choose(page);
    }

    /// ページを選ぶ（`None` は、選ばない）。替わったら、前のページの答えを捨てて、読み直す。替わったかを返す。
    fn choose(&mut self, page: Option<String>) -> bool {
        if self.spot == page {
            return false;
        }
        self.spot = page;
        self.page.clear();
        if self.spot.is_some() {
            self.page.refresh();
        }
        true
    }
}

impl App {
    /// 開いているクロールが、走っているか（クロールの一覧で見る。一覧に無ければ、走っていない事にする）。
    fn links_crawl_running(&self) -> bool {
        let crawl = &self.screens.links.crawl;
        matches!(self.session, Session::In(_))
            && self
                .data
                .crawls
                .iter()
                .any(|each| each.key == *crawl && each.state == CrawlState::Running)
    }

    /// リンクの構成の画面を開いていれば、要る物を訊く。次に訊く時刻（起きてからの秒）を返す（間を置かない時は、無い）。
    pub(in crate::app) fn ask_links_screen(&mut self) -> Option<f64> {
        if !matches!(self.screen, Some(Screen::Links { .. })) {
            return None;
        }
        let running = self.links_crawl_running();
        let now = self.now;
        let screen = &mut self.screens.links;
        let due = screen.asked_at.map(|at| at + links::PACE);
        if running && !screen.list.waiting() && due.is_some_and(|due| due <= now) {
            screen.list.refresh();
        }
        // 走り終えたのを見た: 終わりの形を、もう 1 度だけ読む。走っているかは、別の時計（クロールの一覧）で知るので、
        // 最後に読んだ構成は、走っている途中の物かもしれない（撮り終えたページが「まだ」のまま、数も途中のまま残る）。
        // 答えを待つ間に終わった時も、その答えは、途中の物かもしれないので、読み直す。
        if screen.was_running && !running {
            screen.list.refresh();
        }
        screen.was_running = running;
        if screen.list.due() {
            match links::list_path(&screen.crawl) {
                Some(target) => {
                    let turn = self.next_turn();
                    let screen = &mut self.screens.links;
                    screen.list.asked(turn);
                    screen.asked_at = Some(now);
                    self.read(Topic::Links, turn, target);
                }
                None => screen.list.clear(),
            }
        }
        let screen = &mut self.screens.links;
        if screen.page.due() {
            let target = screen
                .spot
                .as_deref()
                .and_then(|page| links::page_path(&screen.crawl, page));
            match target {
                Some(target) => {
                    let turn = self.next_turn();
                    self.screens.links.page.asked(turn);
                    self.read(Topic::LinksPage, turn, target);
                }
                None => screen.page.clear(),
            }
        }
        let screen = &self.screens.links;
        (running && !screen.list.waiting())
            .then(|| screen.asked_at.map(|at| at + links::PACE))
            .flatten()
    }

    /// 断りの訳。404 は、そのクロール（ページ）が無い。ほかは、いつもの訳。
    fn links_refused(&mut self, refusal: Refusal) -> String {
        match refusal {
            Refusal::Status { status: 404, .. } if matches!(self.session, Session::In(_)) => {
                text::links_not_found(self.lang).to_owned()
            }
            other => self.refusal_text(other),
        }
    }

    /// 構成の答えを受ける。読めなかった時は、訳を持ち、前に読めた構成は、残す（走っている間の読み直しで、消さない）。
    pub(in crate::app) fn tell_links_screen(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.links.list.take(turn) {
            return;
        }
        let read = match result {
            Ok(body) => links::read(&body)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            Err(refusal) => Err(self.links_refused(refusal)),
        };
        let screen = &mut self.screens.links;
        match read {
            Ok(structure) => {
                if !screen.settled {
                    screen.settled = true;
                    screen.collapsed = links::folded_at_open(&structure);
                }
                // 読み直した後は、選んだページの出入りも、読み直す（前の答えは、出したまま）。
                if screen.list.got.is_some() && screen.spot.is_some() {
                    screen.page.refresh();
                }
                screen.list.got = Some(structure);
                screen.list.said = None;
            }
            Err(said) => screen.list.said = Some(said),
        }
    }

    /// 選んだページの、出入りのリンクの答えを受ける。
    pub(in crate::app) fn tell_links_page(&mut self, turn: u32, result: Result<String, Refusal>) {
        if !self.screens.links.page.take(turn) {
            return;
        }
        let read = match result {
            Ok(body) => links::read_page(&body)
                .map_err(|unreadable| text::trouble(self.lang, &Trouble::Unreadable(unreadable.0))),
            Err(refusal) => Err(self.links_refused(refusal)),
        };
        let page = &mut self.screens.links.page;
        match read {
            Ok(links) => {
                page.got = Some(links);
                page.said = None;
            }
            Err(said) => {
                page.got = None;
                page.said = Some(said);
            }
        }
    }

    /// リンクの構成の画面で、人がした事を行う（描いた後に呼ぶ）。何かしたかを返す。
    pub(in crate::app) fn act_links(&mut self) -> bool {
        let acts = std::mem::take(&mut self.screens.links.acts);
        let did = acts.pick.is_some() || acts.toggle.is_some() || acts.fold.is_some();
        let screen = &mut self.screens.links;
        if let Some(id) = acts.toggle
            && !screen.collapsed.remove(&id)
        {
            screen.collapsed.insert(id);
        }
        match (acts.fold, &screen.list.got) {
            (Some(true), Some(structure)) => {
                screen.collapsed = links::foldable_below_seeds(structure);
            }
            (Some(false), _) => screen.collapsed.clear(),
            _ => {}
        }
        // 選べるのは、読めた構成に在るページだけ。選んだら、URL を、そのページの形に書き替える（履歴は増やさない）。
        if let Some(id) = acts.pick
            && links::is_page(&id)
            && matches!(self.screen, Some(Screen::Links { .. }))
            && screen
                .list
                .got
                .as_ref()
                .is_some_and(|structure| structure.pages.iter().any(|page| page.id == id))
            && screen.choose(Some(id.clone()))
        {
            let here = Screen::Links {
                crawl: screen.crawl.clone(),
                page: Some(id),
            };
            self.path = here.path();
            self.screen = Some(here);
            self.effects
                .push(Effect::Url(format!("{}{}", self.path, self.query())));
        }
        did
    }

    /// リンクの構成の画面で、ページ `id` を選んだのと同じ事をする。
    pub fn pick_link_page(&mut self, id: &str) {
        self.screens.links.acts.pick = Some(id.to_owned());
        self.act_links();
    }
}
