//! 画面の殻: 上の帯（名と、見せ方の切り替え）と、その下の中身。
//!
//! ブラウザに触れる事（URL を書き替える・server に訊く、など）は、ここではしない。頼み（[`Effect`]）にして積み、外の層
//! （wasm の時は `web.rs`、試験では試験の code）が受け取って行う。server の答えは、外の層が [`App::tell`] で渡す。
//!
//! 読み直し: capture-ledger は、変わった事を押し出さない。サインインしている間、画面が、間を置いて訊き直す
//! （[`App::tick`]）。間合いは capture-workbench と同じ: クロールの一覧は、走っている物が在れば 2 秒・無ければ 30 秒。
//! 見ているクロールのリンクの構成は、走っている間だけ 5 秒（終わった後に、もう 1 度だけ訊いて、終わりの形を取る）。
use std::collections::BTreeMap;

use capture_deck_core::crawl::CrawlState;
use capture_deck_core::events;
use capture_deck_core::ledger::{self, Who};
use capture_deck_core::screen::Screen;
use capture_deck_core::view::View;
use egui::{CentralPanel, Panel, RichText, Ui};

use crate::text::{self, Lang};
use crate::theme;
use crate::views::{self, Data, Feed};

/// 許しの文の一覧の URL（server が配る）。
const LICENSES: &str = "/static/licenses.txt";

/// 画面が、外の層に頼む事。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// ブラウザの URL を、この path と `?…` に書き替える（履歴は増やさない）。
    Url(String),
    /// この URL を、新しいタブで開く。
    Open(String),
    /// この URL へ、今のタブで移る（サインイン・サインアウト）。
    Go(String),
    /// server に訊く。答えは [`App::tell`] で受ける。
    Ask(Ask),
}

/// クロールの一覧を訊き直す間（秒）。走っているクロールが在る時と、無い時。
pub const CRAWLS_PACE_BUSY: f64 = 2.0;
pub const CRAWLS_PACE_IDLE: f64 = 30.0;
/// 見ているクロールのリンクの構成を訊き直す間（秒）。
pub const LINKS_PACE: f64 = 5.0;

/// server に訊く事。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// クロールの一覧（`GET /api/crawls`）。
    Crawls,
    /// クロール 1 つのリンクの構成（`GET /api/crawls/{id}/links`）。持つのは、クロールの id の全体。
    Links(String),
}

/// server の答え。本文は、読んだ字のまま渡す（読むのは画面）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// `GET /healthz` の答え（外の層が、起きた時に 1 度訊く）。
    Health(Result<String, Refusal>),
    /// [`Ask::Crawls`] の答え。
    Crawls(Result<String, Refusal>),
    /// [`Ask::Links`] の答え。`crawl` は、訊いたクロールの id の全体。
    Links {
        crawl: String,
        result: Result<String, Refusal>,
    },
}

/// 外の層が、通った答えを受けられなかった形。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 通った答えでない。本文は、読んだ字のまま（サインインへ移れと言っているかを、画面が読む）。
    Status { status: u16, body: String },
    /// 届かない。
    Unreachable,
}

/// server に訊けなかった訳（上の帯に出す）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// サインインしていない（サインインへ、もう 1 度移った後も）。
    SignedOut,
    /// 通った答えでない（状態の番号）。
    Status(u16),
    /// 届かない。
    Unreachable,
    /// 答えを読めない（どの欄か）。
    Unreadable(String),
}

/// 誰として見ているか。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Session {
    /// server に、まだ訊いている。
    Checking,
    /// server に、サインインの設定が無い（作り物のデータを出す）。
    Off,
    /// サインインしている。
    In(Who),
    /// server に訊けなかった。
    Unknown,
}

/// リンクの構成を、最後に訊いた時の控え。
#[derive(Clone, Debug, PartialEq)]
struct LinksAsked {
    /// 訊いたクロールの id の全体。
    crawl: String,
    at: f64,
    /// 訊いた時、そのクロールは走っていたか。
    running: bool,
    /// 答えを、まだ待っている。
    waiting: bool,
    /// 終わった後の形を、読めたか（終わってから訊いた答えを、読めた）。読めるまでは、訊き直す。
    settled: bool,
    /// 終わったクロールを、続けて、訊けなかった・読めなかった回数（読めたら 0 に戻す。走っている間の失敗は、数えない）。
    failures: u32,
}

/// 終わったクロールのリンクの構成を、続けて読めない時に、訊き直す間を延ばす段の上限。間は、[`LINKS_PACE`] の 2 倍ずつ
/// 延び、16 倍（80 秒）で止まる（ずっと読めないクロールに、5 秒おきに訊き続けない）。
const LINKS_BACKOFF_STEPS: u32 = 4;

/// server に訊けなかった訳。訊いた物ごとに持つ（片方が通っても、もう片方の訳を消さない）。
#[derive(Default)]
struct Troubles {
    /// 誰として見ているかを訊けなかった・サインインが切れた。
    session: Option<Trouble>,
    /// クロールの一覧を訊けなかった。
    crawls: Option<Trouble>,
    /// 見ているクロールのリンクの構成を訊けなかった。
    links: Option<Trouble>,
}

impl Troubles {
    /// 上の帯に出す訳（1 つ。サインインの事・一覧・リンクの構成の順）。
    fn first(&self) -> Option<&Trouble> {
        self.session
            .as_ref()
            .or(self.crawls.as_ref())
            .or(self.links.as_ref())
    }
}

/// 画面。
pub struct App {
    lang: Lang,
    /// 開いた path（`?` より前）。
    path: String,
    /// path から引いた画面。知らない path なら無い。
    screen: Option<Screen>,
    view: View,
    /// 見た目を当てた見せ方（替わったら、当て直す）。
    styled: Option<View>,
    effects: Vec<Effect>,
    /// 描くデータ（server に訊くまでと、サインインの設定が無い時は、作り物）。
    data: Data,
    session: Session,
    /// server に訊けなかった訳（上の帯に出す）。
    troubles: Troubles,
    /// サインインへ移る頼みを、もう積んだか。1 度のページの読み込みで、移るのは 1 度まで（何かの食い違いで、
    /// サインインと画面を回り続けない）。
    sent_to_sign_in: bool,
    /// 出来事の流れ（読み直しの前と後を比べて、溜める）。
    feed: Feed,
    /// 卓のコマンドの行に打った字。
    command: String,
    /// 今の時刻（秒。[`App::tick`] が受けた、いちばん新しい値）。
    now: f64,
    /// クロールの一覧を、最後に訊いた時刻。
    crawls_asked: Option<f64>,
    /// クロールの一覧の答えを、まだ待っている。
    crawls_waiting: bool,
    links_asked: Option<LinksAsked>,
}

impl App {
    /// `path` と `search`（URL の `?…`）を開いた画面。見せ方は `?view=` から。無ければ既定。
    ///
    /// `?sample=<数>` が在れば、作り物のデータの、頭のクロールのページを、その数にする（ページが多い時の描きを見るため。
    /// 本物のデータを読んだら、本物に替わる）。
    pub fn new(lang: Lang, path: &str, search: &str) -> Self {
        Self {
            lang,
            path: path.to_owned(),
            screen: Screen::parse(path),
            view: View::from_search(search).unwrap_or_default(),
            styled: None,
            effects: Vec::new(),
            data: match sample_size(search) {
                Some(pages) => Data::sample_of(pages),
                None => Data::sample(),
            },
            session: Session::Checking,
            troubles: Troubles::default(),
            sent_to_sign_in: false,
            feed: Feed::default(),
            command: String::new(),
            now: 0.0,
            crawls_asked: None,
            crawls_waiting: false,
            links_asked: None,
        }
    }

    /// 今の見せ方。
    pub fn view(&self) -> View {
        self.view
    }

    /// server の答えを受ける。
    ///
    /// - `/healthz`: サインインの設定が無ければ、作り物のデータのまま。サインインしていれば、名を出し、クロールの一覧を
    ///   訊く。設定は在るのにサインインしていなければ（セッションが切れた）、サインインへ移る。
    /// - クロールの一覧: 読めたら、描くデータを本物に替える（選んでいたクロールは、id で追う）。前に読んだ本物の一覧と
    ///   比べて、変わった事を、出来事の流れに足す。
    /// - リンクの構成: 見ているクロールの物なら、ページを替える。もう見ていないクロールの答えは、捨てる。同じクロールの
    ///   ページを前に読んでいれば、比べて、変わった事を、出来事の流れに足す。
    /// - 断りの答え: **本文が、サインインへ移れと言っている時だけ**（`login` の欄。server が、セッションが無い・取り直せない
    ///   時に付ける）、サインインへ移る。ほかの断り（capture-ledger 自身の 401 も）は、訳を上の帯に出して、前のデータを残す。
    pub fn tell(&mut self, answer: Answer) {
        match answer {
            Answer::Health(Ok(body)) => match ledger::health(&body) {
                Ok(health) => match (health.sign_in, health.signed_in) {
                    (false, _) => self.session = Session::Off,
                    (true, Some(who)) => {
                        self.session = Session::In(who);
                        self.ask_crawls();
                    }
                    (true, None) => self.sign_in_again(),
                },
                Err(error) => {
                    self.session = Session::Unknown;
                    self.troubles.session = Some(Trouble::Unreadable(error.0));
                }
            },
            Answer::Crawls(result) => {
                self.crawls_waiting = false;
                match result.map(|body| ledger::crawls(&body)) {
                    Ok(Ok(crawls)) => {
                        // 初めて本物を読んだ時は、比べる前の形が無い（作り物と比べない）。
                        if self.data.live {
                            let watched = self
                                .data
                                .watched()
                                .filter(|_| self.data.pages_loaded())
                                .map(|crawl| crawl.key.as_str());
                            let events = events::crawls(&self.data.crawls, &crawls, watched);
                            self.feed.push(self.now, events);
                        }
                        self.data.set_crawls(crawls);
                        self.troubles.crawls = None;
                    }
                    Ok(Err(error)) => {
                        self.troubles.crawls = Some(Trouble::Unreadable(error.0));
                    }
                    Err(refusal) => {
                        if let Some(trouble) = self.refused(refusal) {
                            self.troubles.crawls = Some(trouble);
                        }
                    }
                }
            }
            Answer::Links { crawl, result } => {
                // いちばん新しく訊いた物の答えだけを受ける（見るクロールを替えた後に届いた、前の答えは捨てる）。
                let read = result.map(|body| ledger::links(&body));
                match &mut self.links_asked {
                    Some(asked) if asked.crawl == crawl && asked.waiting => {
                        asked.waiting = false;
                        // 終わってから訊いた答えを読めたら、終わった後の形が取れた。
                        let read = matches!(read, Ok(Ok(_)));
                        asked.settled = !asked.running && read;
                        // 数えるのは、終わってから訊いた答えの失敗だけ（走っている間は、間を延ばさない。走っている間の
                        // 失敗を、終わった後の初めの間に持ち越さない）。
                        if read {
                            asked.failures = 0;
                        } else if !asked.running {
                            asked.failures = asked.failures.saturating_add(1);
                        }
                    }
                    _ => return,
                }
                match read {
                    Ok(Ok(pages)) => {
                        // 同じクロールのページを、前に読んでいる時だけ比べる（初めて読んだ時は、みな「前から在った」）。
                        if self.data.pages_of.as_deref() == Some(crawl.as_str()) {
                            let events = events::pages(&self.data.pages, &pages);
                            self.feed.push(self.now, events);
                        }
                        self.data.set_pages(&crawl, pages);
                        self.troubles.links = None;
                    }
                    Ok(Err(error)) => {
                        self.troubles.links = Some(Trouble::Unreadable(error.0));
                    }
                    Err(refusal) => {
                        if let Some(trouble) = self.refused(refusal) {
                            self.troubles.links = Some(trouble);
                        }
                    }
                }
            }
            Answer::Health(Err(refusal)) => {
                self.session = Session::Unknown;
                if let Some(trouble) = self.refused(refusal) {
                    self.troubles.session = Some(trouble);
                }
            }
        }
    }

    /// 時を進める。`now` は、起きてからの秒。訊き直す時が来ていれば、頼みを積む。
    ///
    /// 答えは、次に何かを訊く時までの秒（描き直しを、その時に頼むため）。待つ時が無い時（サインインしていない・
    /// サインインへ移る所・答えを待っているだけ）は、無い。答えが届けば、外の層が描き直しを頼み、また時が進む。
    pub fn tick(&mut self, now: f64) -> Option<f64> {
        self.now = now;
        if !matches!(self.session, Session::In(_)) || self.sent_to_sign_in {
            return None;
        }
        let busy = self
            .data
            .crawls
            .iter()
            .any(|crawl| crawl.state == CrawlState::Running);
        let crawls_pace = if busy {
            CRAWLS_PACE_BUSY
        } else {
            CRAWLS_PACE_IDLE
        };
        let mut next: Option<f64> = None;
        let mut wait_until =
            |due: f64| next = Some(next.map_or(due - now, |next| next.min(due - now)));
        if !self.crawls_waiting {
            match self.crawls_asked.map(|at| at + crawls_pace) {
                Some(due) if due > now => wait_until(due),
                _ => self.ask_crawls(),
            }
        }
        match self.links_due() {
            Some(due) if due > now => wait_until(due),
            Some(_) => self.ask_links(),
            None => {}
        }
        next
    }

    /// クロールの一覧を訊く。
    fn ask_crawls(&mut self) {
        self.crawls_asked = Some(self.now);
        self.crawls_waiting = true;
        self.effects.push(Effect::Ask(Ask::Crawls));
    }

    /// 見ているクロールのリンクの構成を、次に訊く時刻。訊かない時は、無い。
    ///
    /// - 本物のクロールを見ていて、その id が、server に訊ける形（英数字と `-`）の時だけ訊く。
    /// - まだ訊いていない・見るクロールが替わった: すぐ。
    /// - 走っている・終わった後の形を、まだ読めていない（走っていた時の答えしか無い・訊けなかった・読めなかった）:
    ///   前に訊いてから [`LINKS_PACE`] 秒の後（終わった後に、続けて読めない時は、間を 2 倍ずつ、80 秒まで延ばす）。
    /// - 終わっていて、終わった後の形を読めている: 訊かない。
    fn links_due(&self) -> Option<f64> {
        let crawl = self.data.watched().filter(|_| self.data.live)?;
        if !askable(&crawl.key) {
            return None;
        }
        match &self.links_asked {
            Some(asked) if asked.crawl == crawl.key => {
                let running = crawl.state == CrawlState::Running;
                // 走っている間は、いつも同じ間。終わった後は、続けて読めない回数だけ、間を延ばす。
                let pace = if running {
                    LINKS_PACE
                } else {
                    LINKS_PACE * f64::from(1u32 << asked.failures.min(LINKS_BACKOFF_STEPS))
                };
                (!asked.waiting && (running || !asked.settled)).then_some(asked.at + pace)
            }
            _ => Some(self.now),
        }
    }

    /// 見ているクロールのリンクの構成を訊く。
    fn ask_links(&mut self) {
        let Some(crawl) = self.data.watched() else {
            return;
        };
        // 同じクロールを訊き直す時は、続けて読めなかった回数を引き継ぐ。見るクロールが替わったら、前のクロールの訳は消す。
        let failures = match &self.links_asked {
            Some(asked) if asked.crawl == crawl.key => asked.failures,
            _ => {
                self.troubles.links = None;
                0
            }
        };
        self.links_asked = Some(LinksAsked {
            crawl: crawl.key.clone(),
            at: self.now,
            running: crawl.state == CrawlState::Running,
            waiting: true,
            settled: false,
            failures,
        });
        self.effects
            .push(Effect::Ask(Ask::Links(crawl.key.clone())));
    }

    /// 断りの答えを受ける。サインインへ移れと言っていれば、移る。ほかは、訳を返す（訊いた物の訳として、持つ）。
    fn refused(&mut self, refusal: Refusal) -> Option<Trouble> {
        match refusal {
            Refusal::Status { body, .. } if ledger::asks_login(&body) => {
                self.sign_in_again();
                None
            }
            Refusal::Status { status, .. } => Some(Trouble::Status(status)),
            Refusal::Unreachable => Some(Trouble::Unreachable),
        }
    }

    /// サインインへ移る。済んだら、今の path と見せ方へ戻す。2 度目からは、移らずに、訳を出す。
    fn sign_in_again(&mut self) {
        if self.sent_to_sign_in {
            self.troubles.session = Some(Trouble::SignedOut);
            return;
        }
        self.sent_to_sign_in = true;
        let here = format!("{}{}", self.path, self.view.search());
        self.effects
            .push(Effect::Go(format!("/login?back={}", percent(&here))));
    }

    /// 積んだ頼みを、取り出す。
    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    /// 画面の様子（`<body>` の `data-` に書く。ブラウザの試験が読む）。
    pub fn status(&self) -> BTreeMap<&'static str, String> {
        let screen = match self.screen {
            Some(Screen::Crawls) => "crawls",
            None => "lost",
        };
        let session = match self.session {
            Session::Checking => "checking",
            Session::Off => "off",
            Session::In(_) => "in",
            Session::Unknown => "unknown",
        };
        BTreeMap::from([
            ("screen", screen.to_owned()),
            ("view", self.view.name().to_owned()),
            ("session", session.to_owned()),
            (
                "data",
                if self.data.live { "live" } else { "sample" }.to_owned(),
            ),
            ("crawls", self.data.crawls.len().to_string()),
            ("pages", self.data.pages.len().to_string()),
            (
                "watched",
                self.data
                    .watched()
                    .map(|crawl| crawl.id.clone())
                    .unwrap_or_default(),
            ),
            ("events", self.feed.len().to_string()),
        ])
    }

    /// 描く。時も進める（訊き直す時が来たら、頼みを積み、次の時に描き直しを頼む）。
    pub fn ui(&mut self, ui: &mut Ui) {
        let now = ui.input(|input| input.time);
        if let Some(wait) = self.tick(now) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(wait));
        }
        if self.styled != Some(self.view) {
            theme::apply(ui.ctx(), self.view);
            self.styled = Some(self.view);
            // この回の `ui` は、替える前の見た目を持って作られている。今の回から新しい見た目で描き、
            // 次の回も描かせる（描き直しを頼まないと、入力が来るまで前の色の絵が残る）。
            ui.set_style(ui.ctx().global_style());
            ui.ctx().request_repaint();
        }
        let palette = theme::of(self.view);
        let mut chosen = self.view;
        Panel::top("bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(text::BRAND).color(palette.accent).strong());
                ui.separator();
                for view in View::ALL {
                    let name = text::view_name(self.lang, view);
                    let about = text::view_about(self.lang, view);
                    let button = ui.selectable_label(view == self.view, name);
                    if button.on_hover_text(about).clicked() {
                        chosen = view;
                    }
                }
                // 右の端に、画面に入っている第三者のソフトウェアの許しの文の一覧への link。
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = RichText::new(text::licenses(self.lang))
                        .color(palette.mute)
                        .small();
                    if ui.link(label).clicked() {
                        self.effects.push(Effect::Open(LICENSES.to_owned()));
                    }
                    // サインインしている人の名と組織、サインアウトの link。
                    if let Session::In(who) = &self.session {
                        ui.separator();
                        if ui.link(text::sign_out(self.lang)).clicked() {
                            self.effects.push(Effect::Go("/logout".to_owned()));
                        }
                        let groups = who.groups.join(", ");
                        ui.label(RichText::new(groups).color(palette.mute).small());
                        ui.label(RichText::new(&who.user).color(palette.accent));
                    }
                    // server に訊けなかった訳。
                    if let Some(trouble) = self.troubles.first() {
                        ui.separator();
                        ui.label(
                            RichText::new(text::trouble(self.lang, trouble)).color(palette.bad),
                        );
                    }
                });
            });
        });
        // 表の行・卓の列で押して選んだクロールの番号。
        let mut pressed = None;
        CentralPanel::default().show(ui, |ui| match self.screen {
            Some(Screen::Crawls) => match self.view {
                View::Table => {
                    pressed = views::table::show(ui, self.lang, palette, &self.data);
                }
                View::Deck => {
                    pressed = views::deck::show(
                        ui,
                        self.lang,
                        palette,
                        &self.data,
                        &self.feed,
                        &mut self.command,
                    );
                }
                View::Space => views::space::show(ui, self.lang, palette, &self.data),
            },
            None => {
                ui.label(text::lost(self.lang));
            }
        });
        if let Some(index) = pressed {
            // 見るクロールを替える。本物なら、次の回の時計が、そのクロールのページを訊く。
            self.data.choose(index);
            ui.ctx().request_repaint();
        }
        if chosen != self.view {
            self.view = chosen;
            self.effects
                .push(Effect::Url(format!("{}{}", self.path, chosen.search())));
            // 色の組が替わるので、すぐ描き直す。
            ui.ctx().request_repaint();
        }
    }
}

/// URL の `?…` の `sample=<数>`（作り物のページの数）。無い・数でなければ `None`。
fn sample_size(search: &str) -> Option<usize> {
    search
        .trim_start_matches('?')
        .split('&')
        .find_map(|pair| pair.strip_prefix("sample="))
        .and_then(|size| size.parse().ok())
}

/// クロールの id が、server に訊ける形か（英数字と `-` だけ。capture-ledger の id は UUID）。違う形の id を、URL に
/// 組まない（server も、読む道の行き先を、形で絞っている）。
fn askable(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 64
        && key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

/// URL の値として運べる形にする（英数字と `-._~` のほかを `%XX` に）。
fn percent(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}
