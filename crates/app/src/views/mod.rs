//! 3 つの見せ方。どれも、同じデータ（[`Data`]）を描く。
pub mod archives;
pub mod changes;
pub mod check;
pub mod decided;
pub mod deck;
pub mod exemptions;
pub mod fidelity;
pub mod history;
pub mod links;
pub mod schedules;
pub mod scripts;
pub mod search;
pub mod space;
pub mod start;
pub mod table;
pub mod trace;
pub mod wacz;

use std::collections::VecDeque;

use capture_deck_core::crawl::{Crawl, CrawlState, Page, PageState, StateKind};
use capture_deck_core::effect::{self, Lights};
use capture_deck_core::events::Event;
use capture_deck_core::ring::{self, Spot};
use egui::Color32;

use crate::text::{self, Lang};
use crate::theme::Palette;

/// 見せ方が描くデータ。
pub struct Data {
    /// クロールの一覧（新しい順）。
    pub crawls: Vec<Crawl>,
    /// 見ているクロール（[`Data::watched`]）のページ。
    pub pages: Vec<Page>,
    /// ページの点の場所（`pages` と同じ並び）。
    pub spots: Vec<Spot>,
    /// 正した親の番号（`pages` と同じ並び。[`ring::parents`]）。親子の線は、`pages` の親でなく、これで引く。
    pub parents: Vec<Option<usize>>,
    /// 木に無い辺（もう在るページへのリンク。リンクの在ったページの番号と、行き先のページの番号）と、上限で切られたか。
    pub cross: Vec<(usize, usize)>,
    pub cross_truncated: bool,
    /// capture-ledger の本物のクロールか（違えば、作り物のデータ）。
    pub live: bool,
    /// `pages` が、どのクロールの物か（クロールの id の全体）。まだ読んでいなければ、無い。
    pub pages_of: Option<String>,
    /// 人が選んだクロール（id の全体）。選んでいなければ無い。
    chosen: Option<String>,
    /// 作り物のデータの、頭のクロールのページの数（数の多い並びを頼んだ時。頼んでいなければ無い）。
    sample_pages: Option<usize>,
}

/// 知らせの調子（色を決める）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// うまくいった。
    Ok,
    /// 気を付ける。
    Warn,
    /// うまくいかなかった。
    Bad,
    /// ただの知らせ。
    Plain,
}

/// 卓のコマンドの行の様子。
#[derive(Default)]
pub struct Prompt {
    /// 打った字。
    pub line: String,
    /// 行の上に出す知らせ（読めなかった訳・server の答え）。
    pub said: Option<(Tone, String)>,
    /// 送って、答えを待っている（その間は、行を打てない。二重に送らない）。
    pub busy: bool,
    /// 次に、打てる形で行を描く時に、行へ戻す（focus を当てる）。
    pub refocus: bool,
}

/// 表で、人がした事。
#[derive(Default)]
pub struct TableActs {
    /// クロールの一覧の行で押して選んだクロールの番号。
    pub chosen: Option<usize>,
    /// タブ・行の link で選んだ、移る先の画面。
    pub go: Option<capture_deck_core::screen::Screen>,
    /// ページの表の「続きを読む」を押した。
    pub more: bool,
    /// ページの表で、再生の確かめの「読み直す」を押した。
    pub again: bool,
    /// 「新しいクロール」の「クロールを始める」を押した。
    pub start: bool,
    /// アーカイブの一覧で、「絞る」・「条件を消す」・「読み直す」・「続きを読む」を押した。
    pub filter: bool,
    pub clear: bool,
    pub reload: bool,
    pub more_archives: bool,
    /// アーカイブ 1 つの画面で、絵を開くボタンを押した（アーカイブの id）。
    pub shot: Option<String>,
    /// クロールの様子で、「1 つの WACZ に包んで落とす」を押した（落とす行き先）。
    pub pack: Option<String>,
    /// ページの表で、ログの、気を付ける行・誤りの行の数を押した（移る先は、`go` の経緯の画面。ログを、その行だけに絞る）。
    pub log_trouble: bool,
    /// クロールの詳細で、このクロール専用の script の「欄に戻す」を押した（クロールの id・名前・中身をアーカイブに
    /// 残さなかったか）。
    pub put_back: Option<(String, String, bool)>,
    /// 「欄に戻す」の、置き換えるかの問いに、答えた（置き換えるか）。
    pub put_back_answer: Option<bool>,
    /// 検証の画面で、「検証し直す」を押した。
    pub recheck: bool,
    /// 検証の画面で、仕様の節・出典の link を押した（新しいタブで開く URL）。
    pub open: Option<String>,
}

/// 表の画面に渡す物（画面ごとの枠）。
pub struct Panes<'a> {
    pub crawl: CrawlPane<'a>,
    pub start: StartPane<'a>,
    pub archives: ArchivesPane<'a>,
    pub archive: ArchivePane<'a>,
    pub check: CheckPane<'a>,
    /// 後から足した画面（検索・例外）の様子。その画面が、欄の字と、人がした事を、ここに書く。
    pub screens: &'a mut crate::app::screens::Screens,
    /// 後から足した画面が読む先（本物・作り物・まだ分からない）。
    pub source: crate::app::screens::Source,
    /// その時刻の、端末の暦の UTC からのずれ（分。クロールの一覧の「始めた時刻」に使う）。
    pub offset: fn(i64) -> i32,
    /// 効果（灯る・脈）。
    pub fx: Fx<'a>,
}

/// 効果（灯る・脈）を、view に渡す形。動きを切っている時は、どの値も 0（view は、色と字だけで言う）。
#[derive(Clone, Copy)]
pub struct Fx<'a> {
    /// 今の時刻（画面が起きてからの秒）。
    pub now: f64,
    /// 動きを出すか。
    pub motion: bool,
    /// 結末が決まって、灯っているページ（鍵は、ページの鍵）。
    pub pages: &'a Lights,
    /// 動いて、灯っているクロール（鍵は、クロールの鍵）。
    pub crawls: &'a Lights,
    /// 人が、いま選んだ物と、選んだ時刻（選びの効果）。
    pub chosen: Option<&'a (Chosen, f64)>,
}

/// 移り: 枠の上から下へ、光の線が 1 度走る（`through` は、進み。0 から 1）。線の後ろに、薄い尾を引く。
pub fn sweep(ctx: &egui::Context, rect: egui::Rect, palette: &Palette, through: f32) {
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("fx-sweep"));
    let painter = ctx.layer_painter(layer);
    let head = rect.top() + rect.height() * through;
    for step in 0..16u8 {
        let at = head - f32::from(step) * 3.0;
        if at < rect.top() {
            break;
        }
        let (width, strength) = match step {
            0 => (2.0, 0.9 - 0.5 * through),
            step => (3.0, 0.14 * (1.0 - f32::from(step) / 16.0)),
        };
        painter.hline(
            rect.x_range(),
            at,
            egui::Stroke::new(width, palette.accent.gamma_multiply(strength)),
        );
    }
}

/// 起動の演出: 地の色の上に、名と、3 つの見せ方の名が、順に灯り、終わりに、下の画面へ溶ける（`through` は、進み。
/// 0 から 1）。
///
/// **押しは、ここで受け止めて、下の画面へ渡さない**: 演出は、初めの 7 割、地の色で画面を覆うので、人は、下のボタンが
/// 見えない。下には、1 度押すだけで書く頼みを送る物（予定の「いま撮る」など）が在る。
pub fn boot(ctx: &egui::Context, lang: Lang, through: f32) {
    let rect = ctx.content_rect();
    egui::Area::new(egui::Id::unique("fx-boot"))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .fade_in(false)
        .show(ctx, |ui| {
            // 画面の全体を、押しを受ける面にする。
            let (rect, _) = ui.allocate_exact_size(rect.size(), egui::Sense::click());
            boot_picture(ui.painter(), rect, lang, through);
        });
}

/// 起動の演出の絵。
fn boot_picture(painter: &egui::Painter, rect: egui::Rect, lang: Lang, through: f32) {
    use capture_deck_core::view::View;
    let deck = crate::theme::of(View::Deck);
    // 終わりの 3 割で、みな薄くして、下の画面へ溶かす。
    let fade = ((1.0 - through) / 0.3).clamp(0.0, 1.0);
    painter.rect_filled(rect, 0.0, deck.bg.gamma_multiply(fade));
    // `from` から `from + over` の間に、0 から 1 へ上がる値。
    let rise = |from: f32, over: f32| ((through - from) / over).clamp(0.0, 1.0);
    let center = rect.center();
    // 名: 初めの 2 割で、浮かび上がる。
    painter.text(
        center + egui::vec2(0.0, -34.0),
        egui::Align2::CENTER_CENTER,
        text::BRAND,
        egui::FontId::monospace(40.0),
        deck.accent.gamma_multiply(rise(0.0, 0.2) * fade),
    );
    // 名の下の線: 中から、左右へ伸びる。
    let half = 190.0 * rise(0.1, 0.35);
    painter.hline(
        (center.x - half)..=(center.x + half),
        center.y,
        egui::Stroke::new(1.5, deck.line.gamma_multiply(fade)),
    );
    // 3 つの見せ方の名: 左から、順に灯る（灯った時に、いちど明るくなって、その見せ方の色に落ち着く）。
    for (index, view) in View::ALL.into_iter().enumerate() {
        let palette = crate::theme::of(view);
        let lit = rise(0.25 + 0.13 * index as f32, 0.12);
        let color = deck
            .mute
            .gamma_multiply(0.45)
            .lerp_to_gamma(palette.accent, lit);
        painter.text(
            center + egui::vec2((index as f32 - 1.0) * 130.0, 36.0),
            egui::Align2::CENTER_CENTER,
            text::view_name(lang, view),
            egui::FontId::proportional(20.0),
            color.gamma_multiply(fade),
        );
    }
}

/// 人が選んだ物（鍵で言う）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Chosen {
    Crawl(String),
    Page(String),
}

impl Fx<'_> {
    /// そのページの、灯る明るさ（0 から 1）。
    pub fn page(&self, key: &str) -> f32 {
        if self.motion {
            self.pages.level(key, self.now)
        } else {
            0.0
        }
    }

    /// そのクロールの、灯る明るさ（0 から 1）。
    pub fn crawl(&self, key: &str) -> f32 {
        if self.motion {
            self.crawls.level(key, self.now)
        } else {
            0.0
        }
    }

    /// そのクロールを、人がいま選んだ時の、効果の明るさ（1 から 0 へ。選んでいなければ 0）。
    pub fn chose_crawl(&self, key: &str) -> f32 {
        match self.chosen {
            Some((Chosen::Crawl(chosen), since)) if self.motion && chosen == key => {
                effect::lit(*since, self.now)
            }
            _ => 0.0,
        }
    }

    /// そのページを、人がいま選んだ時の、効果の明るさ（1 から 0 へ。選んでいなければ 0）。
    pub fn chose_page(&self, key: &str) -> f32 {
        match self.chosen {
            Some((Chosen::Page(chosen), since)) if self.motion && chosen == key => {
                effect::lit(*since, self.now)
            }
            _ => 0.0,
        }
    }

    /// 選んだ物の枠（`rect`）の外へ、広がりながら消える枠を描く（`level` は、[`Fx::chose_crawl`] の値）。
    pub fn ripple(painter: &egui::Painter, rect: egui::Rect, color: Color32, level: f32) {
        if level > 0.0 {
            painter.rect_stroke(
                rect.expand(2.0 + 10.0 * (1.0 - level)),
                2.0,
                egui::Stroke::new(1.5, color.gamma_multiply(level)),
                egui::StrokeKind::Outside,
            );
        }
    }

    /// 走っている物の、脈の強さ（0 から 1）。`running` でなければ、動きを切っていれば、脈を打たない（`None`）。
    pub fn pulse(&self, running: bool) -> Option<f32> {
        (self.motion && running).then(|| effect::pulse(self.now))
    }

    /// クロールの様子の字の色: 走っていれば、脈を打ち（明るさが、6 割から 10 割を行き来する）、動いた時は、字の色
    /// （`bright`）へ寄せて灯す。
    pub fn state(&self, crawl: &Crawl, color: Color32, bright: Color32) -> Color32 {
        let color = match self.pulse(crawl.state == CrawlState::Running) {
            Some(pulse) => color.gamma_multiply(0.6 + 0.4 * pulse),
            None => color,
        };
        color.lerp_to_gamma(bright, self.crawl(&crawl.key))
    }
}

/// 表の「検証」の画面に渡す物。
#[derive(Clone, Copy)]
pub struct CheckPane<'a> {
    /// 読めた報告（まだなら、無い）。
    pub report: Option<&'a capture_deck_core::check::Report>,
    /// 検証を頼んで、答えを待っている。
    pub asking: bool,
    /// 訳（頼めなかった・読めなかった）。
    pub said: Option<&'a str>,
}

/// 表の「アーカイブ」の一覧に渡す物。
pub struct ArchivesPane<'a> {
    /// 絞りの欄（画面が、字を書き替える）。
    pub draft: &'a mut capture_deck_core::archives::Conditions,
    /// 条件を掛けている。
    pub filtered: bool,
    /// URL に条件が在るのに、掛けていない（クロールを始められない人）。
    pub ignored: bool,
    /// 読めた行。
    pub rows: &'a [capture_deck_core::archives::Archive],
    /// 続きが在る。
    pub more: bool,
    /// 初めて読んでいる途中（行が、まだ無い）。
    pub loading: bool,
    /// 続きを読んでいる途中。
    pub more_busy: bool,
    /// 訳（欄を読めない・訊けなかった）。
    pub said: Option<&'a str>,
    /// クロールを始められない人（絞りと続きを使えない）。
    pub viewer: bool,
    /// その時刻の、端末の暦の UTC からのずれ（分）。
    pub offset: fn(i64) -> i32,
    /// 再生の確かめの、待ちの様子（確かめない配備・読めない時は、無い）。
    pub fidelity: Option<capture_deck_core::fidelity::Status>,
}

/// 表の、アーカイブ 1 つの画面に渡す物。
#[derive(Clone, Copy)]
pub struct ArchivePane<'a> {
    /// 読めた物（まだなら、無い）。
    pub archive: Option<&'a capture_deck_core::archives::Archive>,
    pub loading: bool,
    pub said: Option<&'a str>,
    pub offset: fn(i64) -> i32,
}

/// 起点と規則の確かめの様子。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Check {
    /// 確かめる物が無い（辿らない・起点が無い）。
    #[default]
    None,
    /// 訊いている（欄を打ち終えるのを、少し待ってから訊く）。
    Asking,
    /// 行き先が長すぎて、訊けない（字の数）。
    TooLong(usize),
    /// 訊けなかった（訳）。始めるのは止めない（始める時に、capture-ledger が言う）。
    Failed(String),
    /// 読めた答え。
    Read(capture_deck_core::ledger::Checked),
}

/// 表の「新しいクロール」の画面に渡す物。
pub struct StartPane<'a> {
    /// 欄（画面が、字を書き替える）。
    pub form: &'a mut capture_deck_core::command::Form,
    pub check: &'a Check,
    /// 送って、答えを待っている。
    pub busy: bool,
    /// この人が、始めてよいか（まだ訊けていなければ、無い）。
    pub allowed: Option<bool>,
    /// 知らせ（読めなかった訳・server の答え）。
    pub said: Option<&'a (Tone, String)>,
    /// 欄の下の 1 行（TypeScript の行の数・送る本文の大きさ）と、書く道の本文の上限（知らなければ、無い）。
    pub size: Option<capture_deck_core::run::Size>,
    pub limit: Option<usize>,
    /// 登録済みの capture scripts の一覧を、読めていないのに、このクロール専用の script を書いている（始めさせない）。
    pub unread: bool,
}

/// 表のクロールの画面の下の枠に出す、開いているクロールの物（capture-ledger から読めた分）。
#[derive(Clone, Copy, Default)]
pub struct CrawlPane<'a> {
    /// 一覧に無い欄（まだ読めていなければ、無い）。
    pub detail: Option<&'a capture_deck_core::ledger::Detail>,
    /// ページの表（読めた分）。
    pub rows: &'a [capture_deck_core::ledger::Row],
    /// 続きが在る。
    pub more: bool,
    /// 読んでいる途中。
    pub loading: bool,
    /// 再生の確かめが進まないので、訊き直すのをやめた。
    pub gave_up: bool,
    /// 今の時刻（UNIX のミリ秒。かかった時間の「今まで」に使う）。
    pub now_ms: Option<i64>,
    /// 「欄に戻す」の TypeScript を、読んでいるか。読めなかった訳。
    pub back_busy: bool,
    pub back_said: Option<&'a str>,
    /// 「欄に戻す」で、置き換えるかを訊いている物（名前と、欄の書きかけの行の数）。
    pub back_ask: Option<(&'a str, usize)>,
}

/// ページの結末の字。
pub(crate) fn tag_state(lang: Lang, page: &capture_deck_core::crawl::Page) -> String {
    use capture_deck_core::crawl::PageState;
    let state = match page.state {
        PageState::Captured => crate::text::t(lang, "取れた", "captured"),
        PageState::Failed => crate::text::t(lang, "取れず", "failed"),
        PageState::Pending => crate::text::t(lang, "待ち", "pending"),
        PageState::Skipped => crate::text::t(lang, "取らない", "skipped"),
    };
    match &page.reason {
        Some(reason) => format!("{state}（{reason}）"),
        None => state.to_owned(),
    }
}

/// ラベルの字: 結末（取れなかった・取らなかった訳が在れば、訳も）と、出す字。
pub(crate) fn tag_text(lang: Lang, page: &capture_deck_core::crawl::Page) -> String {
    format!("{} {}", tag_state(lang, page), page.path)
}

/// 卓で、人がした事。
#[derive(Default)]
pub struct Acts {
    /// クロールの列で押して選んだクロールの番号。
    pub chosen: Option<usize>,
    /// コマンドの行で、Enter を押した。
    pub entered: bool,
}

/// 出来事の流れに溜める数の上限（古い物から捨てる）。
pub const FEED_MAX: usize = 200;

/// 出来事の流れ。出来事と、起きたと分かった時刻（画面が起きてからの秒）。
///
/// 中の並びは、頭が、いちばん後に出す物（[`Feed::newest_first`] が、後ろから読む）。
#[derive(Default)]
pub struct Feed(VecDeque<(f64, Event)>);

impl Feed {
    /// 1 度の比べの出来事（出す順に並んでいる）を足す。**足した物どうしの並びは、そのまま**出す（後から足した比べが、
    /// 先に足した比べの上に出る）。[`FEED_MAX`] を越えたら、古い比べの、下に出る物から捨てる。
    pub fn push(&mut self, at: f64, events: Vec<Event>) {
        // 後ろから読んだ時に、渡された順になるように、逆に積む。
        for event in events.into_iter().rev() {
            if self.0.len() == FEED_MAX {
                self.0.pop_front();
            }
            self.0.push_back((at, event));
        }
    }

    /// 溜まっている数。
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// 出す順に見る: 新しい比べが先で、1 度の比べの中は、足された順。
    pub fn newest_first(&self) -> impl Iterator<Item = &(f64, Event)> {
        self.0.iter().rev()
    }
}

impl Data {
    /// クロールの一覧と、見ているクロール（一覧の頭）のページから作る。点の場所と、正した親も決める。
    pub fn new(crawls: Vec<Crawl>, pages: Vec<Page>) -> Self {
        Self {
            pages_of: crawls.first().map(|crawl| crawl.key.clone()),
            crawls,
            spots: ring::layout(&pages),
            parents: ring::parents(&pages),
            // 作り物のデータの、木に無い辺。
            cross: capture_deck_core::sample::cross(&pages),
            cross_truncated: false,
            pages,
            live: false,
            chosen: None,
            sample_pages: None,
        }
    }

    /// 見ているクロールの、一覧の中の番号。人が選んだクロール（一覧に在る間）。選んでいなければ、一覧の頭
    /// （いちばん新しい物。新しいクロールが始まれば、そちらへ移る）。
    pub fn watched_index(&self) -> Option<usize> {
        let chosen = self
            .chosen
            .as_deref()
            .and_then(|chosen| self.crawls.iter().position(|crawl| crawl.key == chosen));
        chosen.or(if self.crawls.is_empty() {
            None
        } else {
            Some(0)
        })
    }

    /// 見ているクロール（表の下の枠・卓の計器と輪・空間が描くクロール）。
    pub fn watched(&self) -> Option<&Crawl> {
        self.crawls.get(self.watched_index()?)
    }

    /// クロール `key`（id の全体）を選ぶ。一覧に、まだ無くてもよい（始めたばかりのクロール。一覧に現れた時から、
    /// 見るクロールになる。それまでは、一覧の頭）。
    pub fn follow(&mut self, key: String) {
        self.chosen = Some(key);
        self.sync_pages();
    }

    /// 選びを解く（いちばん新しいクロールを見る）。
    pub fn unfollow(&mut self) {
        self.chosen = None;
        self.sync_pages();
    }

    /// 人が選んだクロールの id の全体（一覧に在る間だけ）。選んでいなければ無い。
    pub fn chosen(&self) -> Option<&str> {
        let chosen = self.chosen.as_deref()?;
        self.crawls
            .iter()
            .any(|crawl| crawl.key == chosen)
            .then_some(chosen)
    }

    /// 一覧の `index` 番目のクロールを選ぶ（見るクロールを替える）。
    pub fn choose(&mut self, index: usize) {
        if let Some(crawl) = self.crawls.get(index) {
            self.chosen = Some(crawl.key.clone());
            self.sync_pages();
        }
    }

    /// クロールの一覧を、capture-ledger の本物に替える。見ているクロールが替わったら、前のクロールのページを捨てる
    /// （替わっていなければ、ページは残す。一覧は、ページより短い間で読み直す）。
    pub fn set_crawls(&mut self, crawls: Vec<Crawl>) {
        self.live = true;
        self.crawls = crawls;
        self.sync_pages();
    }

    /// 見ているクロールが、`pages` のクロールと違えば、前のクロールのページを捨てる（本物のページは、画面が訊き直す。
    /// 作り物のデータでは、一覧の頭に戻った時に、作り物のページを戻す）。
    fn sync_pages(&mut self) {
        let watched = self.watched_index();
        let key = watched.map(|index| self.crawls[index].key.clone());
        if key == self.pages_of {
            return;
        }
        if !self.live && watched == Some(0) {
            self.pages_of = key;
            self.replace_pages(match self.sample_pages {
                Some(pages) => capture_deck_core::sample::many(pages),
                None => capture_deck_core::sample::pages(),
            });
        } else {
            self.pages_of = None;
            self.replace_pages(Vec::new());
        }
    }

    /// クロール `crawl`（id の全体）のページを替える。見ているクロールの物でなければ、何もしない。
    pub fn set_pages(&mut self, crawl: &str, pages: Vec<Page>) {
        if self.watched().map(|watched| watched.key.as_str()) != Some(crawl) {
            return;
        }
        self.pages_of = Some(crawl.to_owned());
        // 読み直しても変わっていない事が多い。変わった時だけ、置き直す。
        if self.pages != pages {
            self.replace_pages(pages);
        }
    }

    fn replace_pages(&mut self, pages: Vec<Page>) {
        self.spots = ring::layout(&pages);
        self.parents = ring::parents(&pages);
        // 木に無い辺は、ページの番号で言うので、ページを替えたら、捨てる（作り物のデータは、作り直す。本物は、
        // [`Data::set_cross`] が、続けて入れる）。
        self.cross = if self.live {
            Vec::new()
        } else {
            capture_deck_core::sample::cross(&pages)
        };
        self.cross_truncated = false;
        self.pages = pages;
    }

    /// クロール `crawl`（id の全体）の、木に無い辺を替える。見ているクロールの物でなければ、何もしない。番号が、
    /// ページの数の外の辺は、落とす。
    pub fn set_cross(&mut self, crawl: &str, cross: Vec<(usize, usize)>, truncated: bool) {
        if self.pages_of.as_deref() != Some(crawl) || !self.pages_loaded() {
            return;
        }
        let count = self.pages.len();
        self.cross = cross
            .into_iter()
            .filter(|(from, to)| *from < count && *to < count)
            .collect();
        self.cross_truncated = truncated;
    }

    /// 見ているクロールのページを、読めているか。
    pub fn pages_loaded(&self) -> bool {
        self.pages_of.is_some()
            && self.watched().map(|crawl| crawl.key.as_str()) == self.pages_of.as_deref()
    }

    /// 見えている物の出どころの知らせ（作り物か、capture-ledger の本物か）。
    pub fn note(&self, lang: Lang) -> String {
        if self.live {
            let pages = self.pages_loaded().then_some(self.pages.len());
            text::live_note(lang, self.crawls.len(), pages)
        } else {
            text::sample_note(lang).to_owned()
        }
    }

    /// 数の多い、作り物のデータ（頭のクロールのページが `pages` 枚。描きの速さと読みやすさを見るための物）。
    pub fn sample_of(pages: usize) -> Self {
        let pages = capture_deck_core::sample::many(pages);
        let mut crawls = capture_deck_core::sample::crawls();
        // 頭のクロールの数を、作ったページに合わせる。
        if let Some(crawl) = crawls.first_mut() {
            let tally = capture_deck_core::crawl::Tally::of(&pages);
            crawl.captured = tally.captured;
            crawl.failed = tally.failed;
            crawl.pending = tally.pending;
            crawl.links = u32::try_from(pages.len() - 1).unwrap_or(u32::MAX);
        }
        Self {
            sample_pages: Some(pages.len()),
            ..Self::new(crawls, pages)
        }
    }

    /// 作り物のデータ（起きた時に出す。クロールの一覧を読めたら、本物に替える）。
    pub fn sample() -> Self {
        Self::new(
            capture_deck_core::sample::crawls(),
            capture_deck_core::sample::pages(),
        )
    }
}

/// ページの数に合わせた、点・線・光の細さ（1 が、そのまま。数が多いほど小さく、0.4 まで）。
///
/// 400 枚までは、そのまま。越えたら、点の広さの合計がおよそ同じになるように、数の平方根で細くする（千枚で 0.63、
/// 2,500 枚より多ければ 0.4）。
pub fn density(pages: usize) -> f32 {
    (400.0 / pages.max(1) as f32).sqrt().clamp(0.4, 1.0)
}

/// クロールの様子の色。
pub fn state_color(palette: &Palette, state: CrawlState) -> Color32 {
    match state.kind() {
        // 緑は、頼んだ物がみな取れた時だけ。打ち切り・リンクなし・取れない物ありは、気を付ける色。
        StateKind::Run | StateKind::Warn => palette.warn,
        StateKind::Ok => palette.ok,
        StateKind::Bad => palette.bad,
    }
}

/// ページの結末の色（待ちは、枠の線の色）。
pub fn page_color(palette: &Palette, state: PageState) -> Color32 {
    match state {
        PageState::Captured => palette.ok,
        PageState::Failed => palette.bad,
        PageState::Pending => palette.line,
        PageState::Skipped => palette.mute,
    }
}

/// 済んだ印（済んだ状態の字の頭に置く）。
pub const SETTLED_MARK: &str = "●";

/// 済んだ物の、印の色と字の色。`lit` は灯る明るさ（0 から 1。[`Fx::crawl`]）: 灯っている間は、印を字の色へ、字を見せ方
/// の色へ寄せる（済んだ瞬間に、状態の字が短く光る）。落ち着けば、印は取れたの色・字はふつうの字の色。
pub fn settled_colors(palette: &Palette, lit: f32) -> (Color32, Color32) {
    (
        palette.ok.lerp_to_gamma(palette.fg, lit),
        palette.fg.lerp_to_gamma(palette.accent, lit),
    )
}

/// 表の見せ方の、様子の字を描く。済んだ物（`settled` が灯る明るさを持つ）は、字をふつうの字の色で描き、頭に小さな印を
/// 取れたの色で置く（色の字で目を引くのは、気を付ける物と落ちた物だけにする。色は [`settled_colors`]）。済んでいない物
/// は、字を `color` で描く。印は、字と別のラベルにする（字のラベルで、画面の試験が引けるように）。
pub fn state_text(
    ui: &mut egui::Ui,
    palette: &Palette,
    text: egui::RichText,
    settled: Option<f32>,
    color: Color32,
) {
    match settled {
        Some(lit) => {
            let (mark, ink) = settled_colors(palette, lit);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(SETTLED_MARK).color(mark).small());
                ui.label(text.color(ink));
            });
        }
        None => {
            ui.label(text.color(color));
        }
    }
}

#[cfg(test)]
mod tests {
    use capture_deck_core::crawl::{Page, PageState};

    #[test]
    fn 済んだ物は_落ち着けば印だけが取れたの色で_灯る間は字も光る() {
        let palette = crate::theme::of(capture_deck_core::view::View::Table);
        assert_eq!(
            super::settled_colors(palette, 0.0),
            (palette.ok, palette.fg)
        );
        // 灯っている間は、字がふつうの字の色から離れる（済んだ瞬間が見える）。
        let (mark, ink) = super::settled_colors(palette, 1.0);
        assert_eq!((mark, ink), (palette.fg, palette.accent));
        assert_ne!(super::settled_colors(palette, 0.5).1, palette.fg);
    }

    use super::*;
    use crate::theme;

    /// 動きを出している時の効果（灯っている物は、渡された物）。
    fn moving(lights: &Lights) -> Fx<'_> {
        Fx {
            now: 1.0,
            motion: true,
            pages: lights,
            crawls: lights,
            chosen: None,
        }
    }

    /// 親の番号が決まりに合わない（範囲の外・自分自身・自分より後ろ・無い）ページの並び。
    fn broken() -> Vec<Page> {
        let page = |parent, depth, state| Page {
            path: "/".to_owned(),
            key: "/".to_owned(),
            parent,
            depth,
            state,
            reason: None,
        };
        vec![
            page(None, 0, PageState::Captured),
            page(Some(99), 1, PageState::Captured),
            page(Some(2), 1, PageState::Failed),
            page(Some(5), 2, PageState::Pending),
            page(None, 2, PageState::Pending),
            page(Some(1), 3, PageState::Captured),
        ]
    }

    #[test]
    fn 決まりに合わない親の番号でも_卓と空間を描ける() {
        let data = Data::new(capture_deck_core::sample::crawls(), broken());
        assert_eq!(
            data.parents,
            [None, Some(0), Some(0), Some(0), Some(0), Some(1)]
        );
        let palette = theme::of(capture_deck_core::view::View::Deck);
        let mut prompt = Prompt::default();
        let feed = Feed::default();
        let lights = Lights::default();
        egui::__run_test_ui(|ui| {
            deck::show(
                ui,
                Lang::Ja,
                palette,
                &data,
                &feed,
                &mut prompt,
                &moving(&lights),
            );
        });
        egui::__run_test_ui(|ui| {
            space::show(
                ui,
                Lang::Ja,
                palette,
                &data,
                &mut space::SpaceState::default(),
                &moving(&lights),
            );
        });
    }

    #[test]
    fn 出来事の流れは_新しい比べを先に_比べの中は足した順に出す() {
        let found = |pages| Event::Found { pages };
        let mut feed = Feed::default();
        feed.push(1.0, vec![found(1), found(2)]);
        feed.push(2.0, vec![found(3), found(4), found(5)]);
        feed.push(3.0, Vec::new());
        let shown: Vec<_> = feed.newest_first().cloned().collect();
        assert_eq!(
            shown,
            [
                (2.0, found(3)),
                (2.0, found(4)),
                (2.0, found(5)),
                (1.0, found(1)),
                (1.0, found(2)),
            ]
        );
        // 1 度の比べで、取れなかったページは、取れたページより上に出る（比べが作った順のまま）。
        let page = |path: &str, state| Page {
            path: path.to_owned(),
            key: path.to_owned(),
            parent: None,
            depth: 1,
            state,
            reason: None,
        };
        let before = [
            page("/a", PageState::Pending),
            page("/b", PageState::Pending),
        ];
        let after = [
            page("/a", PageState::Captured),
            page("/b", PageState::Failed),
            page("/c", PageState::Pending),
        ];
        let events = capture_deck_core::events::pages(&before, &after);
        let mut feed = Feed::default();
        feed.push(1.0, events.clone());
        let shown: Vec<_> = feed
            .newest_first()
            .map(|(_, event)| event.clone())
            .collect();
        assert_eq!(shown, events);
        let at = |state| {
            shown
                .iter()
                .position(
                    |event| matches!(event, Event::Page { state: found, .. } if *found == state),
                )
                .expect("その結末の出来事")
        };
        assert!(at(PageState::Failed) < at(PageState::Captured));

        // 上限を越えたら、古い比べの、下に出る物から捨てる。
        let mut feed = Feed::default();
        feed.push(1.0, (0..FEED_MAX as u32).map(found).collect());
        feed.push(2.0, vec![found(1000), found(1001)]);
        assert_eq!(feed.len(), FEED_MAX);
        let shown: Vec<_> = feed
            .newest_first()
            .map(|(_, event)| event.clone())
            .collect();
        assert_eq!(shown[..3], [found(1000), found(1001), found(0)]);
        assert_eq!(shown[FEED_MAX - 1], found(FEED_MAX as u32 - 3));
    }

    #[test]
    fn ページが多いほど_点を細くする() {
        assert_eq!(density(0), 1.0);
        assert_eq!(density(400), 1.0);
        assert!((density(1000) - 0.632).abs() < 1e-3);
        assert_eq!(density(2500), 0.4);
        assert_eq!(density(100_000), 0.4);
    }

    #[test]
    fn ページが無くても_描ける() {
        let data = Data::new(capture_deck_core::sample::crawls(), Vec::new());
        let palette = theme::of(capture_deck_core::view::View::Space);
        let mut prompt = Prompt::default();
        let feed = Feed::default();
        let lights = Lights::default();
        egui::__run_test_ui(|ui| {
            deck::show(
                ui,
                Lang::Ja,
                palette,
                &data,
                &feed,
                &mut prompt,
                &moving(&lights),
            );
        });
        egui::__run_test_ui(|ui| {
            space::show(
                ui,
                Lang::Ja,
                palette,
                &data,
                &mut space::SpaceState::default(),
                &moving(&lights),
            );
        });
        egui::__run_test_ui(|ui| {
            table::show(
                ui,
                Lang::Ja,
                palette,
                &data,
                &capture_deck_core::screen::Screen::Crawls,
                Panes {
                    crawl: CrawlPane::default(),
                    start: StartPane {
                        form: &mut capture_deck_core::command::Form::default(),
                        check: &Check::None,
                        busy: false,
                        allowed: None,
                        said: None,
                        size: None,
                        limit: None,
                        unread: false,
                    },
                    archives: ArchivesPane {
                        draft: &mut capture_deck_core::archives::Conditions::default(),
                        filtered: false,
                        ignored: false,
                        rows: &[],
                        more: false,
                        loading: false,
                        more_busy: false,
                        said: None,
                        viewer: false,
                        offset: |_| 0,
                        fidelity: None,
                    },
                    archive: ArchivePane {
                        archive: None,
                        loading: false,
                        said: None,
                        offset: |_| 0,
                    },
                    check: CheckPane {
                        report: None,
                        asking: false,
                        said: None,
                    },
                    screens: &mut crate::app::screens::Screens::default(),
                    source: crate::app::screens::Source::Sample,
                    offset: |_| 0,
                    fx: moving(&lights),
                },
            );
        });
    }
}
