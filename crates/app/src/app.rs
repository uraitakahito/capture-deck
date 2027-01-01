//! 画面の殻: 上の帯（名と、見せ方の切り替え）と、その下の中身。
//!
//! ブラウザに触れる事（URL を書き替える・server に訊く、など）は、ここではしない。頼み（[`Effect`]）にして積み、外の層
//! （wasm の時は `web.rs`、試験では試験の code）が受け取って行う。server の答えは、外の層が [`App::tell`] で渡す。
//!
//! 読み直し: capture-ledger は、変わった事を押し出さない。サインインしている間、画面が、間を置いて訊き直す
//! （[`App::tick`]）。間合いは capture-workbench と同じ: クロールの一覧は、走っている物が在れば 2 秒・無ければ 30 秒。
//! 見ているクロールのリンクの構成は、走っている間だけ 5 秒（終わった後に、もう 1 度だけ訊いて、終わりの形を取る）。
pub(crate) mod screens;

use std::collections::BTreeMap;

use capture_deck_core::archives::{self, Archive, Conditions, Next};
use capture_deck_core::check;
use capture_deck_core::command::{self, Command, Form, Held, MAX_CHECK_TARGET, Mistake, Start};
use capture_deck_core::crawl::CrawlState;
use capture_deck_core::effect::{self, Lights};
use capture_deck_core::events;
use capture_deck_core::fidelity::{Fidelity, Tally};
use capture_deck_core::ledger::{self, Who};
use capture_deck_core::screen::{MAX_BACK, Profile, Screen, is_id};
use capture_deck_core::sound::{self, Sound};
use capture_deck_core::tabs as core_tabs;
use capture_deck_core::view::{View, boot_off_from_search, motion_from_search};
use egui::{CentralPanel, Panel, RichText, Ui};

pub use self::screens::Topic;
pub use self::screens::compared::{Bitmap, Unopened};
use self::screens::fidelity::Patience;
pub use self::screens::fidelity::{FIDELITY_PACE, FIDELITY_TRIES};
use self::screens::{Screens, Source};
use crate::text::{self, Lang};
use crate::theme;
use crate::views::{
    self, ArchivePane, ArchivesPane, Check, CheckPane, Chosen, CrawlPane, Data, Feed, Fx, Panes,
    Prompt, StartPane, Tone,
};

/// 起動の演出の様子。
#[derive(Clone, Copy, Debug, PartialEq)]
enum Boot {
    /// 始めていない（外の層が、始めると言っていない）。
    Idle,
    /// 次に描く時に、始める。
    Pending,
    /// 出している（始めた時刻）。
    Running(f64),
    /// 終わった（もう出さない）。
    Done,
}

/// 許しの文の一覧の URL（server が配る）。
const LICENSES: &str = "/static/licenses.txt";

/// 上の帯の並び。
///
/// 帯は、左から今の順（名・見せ方・タブ・右の端）で描く。右の端の組（訊けなかった訳・動き・音・名乗りかライセンス）の
/// 幅は、前の回に描いた組の幅を覚えて使い、タブに残す幅を決める（Tab の focus の順を、見た目の左から右の順に保つ。
/// 右を先に作ると、順が逆に成る）。幅が替わった回は、その回の絵を捨てて描き直す（違う並びを、画面に出さない）。
#[derive(Clone, Copy, Debug, Default)]
struct Bar {
    /// 前の回に描いた、右の端の組の幅（点）。
    right: f32,
    /// 並べたタブの数と、「その他」に入れたタブの数（表の時だけ。ほかの見せ方では 0）。
    shown: usize,
    more: usize,
    /// 「その他」に、今の画面のタブが入った（「その他」を灯している）。
    more_on: bool,
    /// 最後に並べたタブ（か「その他」）の右の端から、右の端の組（帯の右の端に寄せた時）の左の端までの幅（点）。負なら、
    /// タブが組の場所に食い込み、組が帯の外へ押し出されている。タブが無ければ無い。
    gap: Option<f32>,
}

/// 画面が、外の層に頼む事。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// ブラウザの URL を、この path と `?…` に書き替える（履歴は増やさない）。
    Url(String),
    /// ブラウザの URL を、この path と `?…` に進める（履歴を増やす。ブラウザの「戻る」で、前の画面へ戻れる）。
    Visit(String),
    /// この URL を、新しいタブで開く。
    Open(String),
    /// この byte を、`mime` の型の物として、新しいタブで開く（型は、画面が確かめた、絵の型）。
    OpenBytes { mime: &'static str, bytes: Vec<u8> },
    /// この URL へ、今のタブで移る（サインイン・サインアウト）。
    Go(String),
    /// この音を鳴らす（人が、音を入れている時だけ出す。鳴らせない時は、外の層が、黙る）。
    Sound(Sound),
    /// server に訊く。答えは [`App::tell`] で受ける。
    Ask(Ask),
    /// クロールを始める（`POST /api/crawls`）。`body` は本文（JSON）、`key` は鍵（`Idempotency-Key`）。答えは
    /// [`Answer::Started`] で受ける。
    Start { body: String, key: String },
    /// アーカイブ 1 つを、検証器に検証させる（`POST /wacz/{id}/validate`）。答えは [`Answer::Validated`] で受ける。
    Validate { archive: String, profile: Profile },
    /// 後から足した画面の、書く頼み（`POST <target>`。本文は JSON。**鍵（`Idempotency-Key`）は、付けない**）。
    /// `topic` は、どの画面の何の頼みか。`turn` は、頼みの番号。答えは [`Answer::Wrote`] で受ける。
    Write {
        topic: Topic,
        turn: u32,
        target: String,
        body: String,
    },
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
    /// この人が、クロールを始めてよいか（`GET /api/me`）。
    Me,
    /// クロール 1 つの、一覧に無い欄（`GET /api/crawls/{id}`）。`crawl` は、クロールの id の全体。`turn` は、頼みの
    /// 番号（答えに、そのまま載せて返す。古い頼みの答えを、画面が見分ける）。
    Crawl { crawl: String, turn: u32 },
    /// クロール 1 つのページの表（`GET /api/crawls/{id}/pages`）。`after` は、続きの印（無ければ、頭から）。`turn` は、
    /// 頼みの番号。
    Rows {
        crawl: String,
        after: Option<String>,
        turn: u32,
    },
    /// 起点と規則の確かめ（`GET /api/crawl-rules/check?…`）。持つのは、行き先（path と `?…`）。
    Check(String),
    /// アーカイブの一覧（`GET /api/archives?…`）。持つのは、行き先（path と `?…`）。
    Archives(String),
    /// アーカイブ 1 つ（`GET /api/archives/{id}`）。持つのは、アーカイブの id。
    Archive(String),
    /// 比べた絵 1 枚。持つのは、行き先（path）。答えは [`Answer::Picture`] で受ける。
    Picture(String),
    /// 後から足した画面の読み（`GET <target>`。[`screens`]）。`topic` は、どの画面の何の読みか。`turn` は、頼みの番号
    /// （答えに、そのまま載せて返す）。`target` は、行き先（path と `?…`）。
    Read {
        topic: Topic,
        turn: u32,
        target: String,
    },
}

/// 端末の暦（外の層が渡す。渡さなければ、UTC）。
#[derive(Clone, Copy)]
pub struct Calendar {
    /// `day`（`YYYY-MM-DD`）の `after` 日後の、端末の暦の 0 時（ISO の字）。
    pub midnight: fn(&str, i64) -> Option<String>,
    /// その時刻（UNIX のミリ秒）の、端末の暦の UTC からのずれ（東が正。分）。
    pub offset: fn(i64) -> i32,
}

impl Default for Calendar {
    fn default() -> Self {
        Self {
            midnight: archives::utc_midnight,
            offset: |_| 0,
        }
    }
}

/// アーカイブの一覧の様子。
#[derive(Default)]
struct Shelf {
    /// 掛けている条件（URL の `?…` と同じ）。
    conds: Conditions,
    /// 絞りの欄に書いている字。
    draft: Conditions,
    /// 頭のページの行・続きで読んだ行と、その 2 つを継いだ、出す行。
    head: Vec<Archive>,
    later: Vec<Archive>,
    rows: Vec<Archive>,
    /// 続きの印。続きを読んだ後は、続きの答えの印を持ち続ける（頭を読み直しても、替えない）。
    next: Option<Next>,
    read_on: bool,
    /// 答えを待っている行き先と、それが続きか。
    waiting: Option<(String, bool)>,
    /// 頭を読み直す（画面を開いた・条件を替えた・「読み直す」を押した・前に読んでから、間が過ぎた）。
    stale: bool,
    /// 頭を、最後に訊いた時刻。
    asked_at: f64,
    /// 「続きを読む」を押した（頭の答えを待っている間に押されたら、その後で訊く）。
    want_more: bool,
    /// 訳（欄を読めない・訊けなかった）。
    said: Option<String>,
}

/// 検証の画面の様子。
#[derive(Default)]
struct Checking {
    /// 検証するアーカイブの id と、profile。
    archive: String,
    profile: Profile,
    /// 読めた報告。
    report: Option<check::Report>,
    /// 検証を頼んで、答えを待っている。
    waiting: bool,
    /// 検証を頼む（まだ答えを持たない・「検証し直す」を押した）。
    stale: bool,
    said: Option<String>,
}

/// 覚えておく検証の答えの数（profile を切り替えて戻った時に、頼み直さない）。
const CHECKS_KEPT: usize = 8;

/// 開いているアーカイブ 1 つの様子。
#[derive(Default)]
struct Viewing {
    id: String,
    archive: Option<Archive>,
    waiting: bool,
    /// 読み直す（画面を開いた）。
    stale: bool,
    said: Option<String>,
}

/// 「新しいクロール」の欄を打ち終えてから、起点と規則を確かめるまでの間（秒）。打つたびには訊かない。
pub const CHECK_DELAY: f64 = 0.3;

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
    /// [`Ask::Me`] の答え。
    Me(Result<String, Refusal>),
    /// [`Ask::Crawl`] の答え。`crawl` は、訊いたクロールの id の全体。
    Crawl {
        crawl: String,
        turn: u32,
        result: Result<String, Refusal>,
    },
    /// [`Ask::Rows`] の答え。`turn` は、頼みに載っていた番号。
    Rows {
        crawl: String,
        turn: u32,
        result: Result<String, Refusal>,
    },
    /// [`Effect::Start`] の答え。
    Started(Result<String, Refusal>),
    /// [`Ask::Check`] の答え。`target` は、訊いた行き先。
    Check {
        target: String,
        result: Result<String, Refusal>,
    },
    /// [`Ask::Archives`] の答え。`target` は、訊いた行き先。
    Archives {
        target: String,
        result: Result<String, Refusal>,
    },
    /// 比べた絵 1 枚の答え（[`Ask::Picture`]）。`target` は、訊いた行き先。
    Picture {
        target: String,
        result: Result<Bitmap, Unopened>,
    },
    /// [`Ask::Archive`] の答え。`id` は、訊いたアーカイブの id。
    Archive {
        id: String,
        result: Result<String, Refusal>,
    },
    /// [`Effect::Validate`] の答え。
    Validated {
        archive: String,
        profile: Profile,
        result: Result<String, Refusal>,
    },
    /// [`Ask::Read`] の答え。`topic` と `turn` は、頼みに載っていた物。
    Read {
        topic: Topic,
        turn: u32,
        result: Result<String, Refusal>,
    },
    /// [`Effect::Write`] の答え。`topic` と `turn` は、頼みに載っていた物。
    Wrote {
        topic: Topic,
        turn: u32,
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

/// ページの表を、1 度に読む行の数（capture-ledger の既定）。「続きを読む」で、この数ずつ増やす。
pub const ROWS_PAGE: usize = 100;

/// 表のクロールの画面で開いている、クロール 1 つの詳細とページの表。
#[derive(Default)]
struct Opened {
    /// クロールの id の全体。
    crawl: String,
    detail: Option<ledger::Detail>,
    /// 読めたページの表（頭から）と、続きの印。
    rows: Vec<ledger::Row>,
    next: Option<String>,
    /// 頭から読み直している途中の行（読み終えたら、`rows` と入れ替える。途中で表を空にしない）。
    filling: Option<Vec<ledger::Row>>,
    /// 読み直しで、読む行の数（今、出している数。少なくとも [`ROWS_PAGE`]）。
    want: usize,
    /// 最後に訊いた時刻と、答えを待っている物。
    asked_at: f64,
    waiting_detail: bool,
    waiting_rows: bool,
    /// 終わった後の形を、読めたか（終わってから訊いた答えを、詳細もページも読めた）。
    settled: bool,
    /// 訊いた時、そのクロールは走っていたか。
    running: bool,
    /// 今の頼みの番号（詳細と、ページの表の頭から続きまでが、同じ番号）。違う番号の答えは、古い頼みの物なので捨てる
    /// （クロールを替えて戻った時に、前の頼みの答えが遅れて届く事が在る）。
    turn: u32,
    /// 終わった後に、続けて読めなかった回の数（訊き直す間を延ばす。走っている間の失敗は、数えない）と、今の回を、
    /// もう数えたか。
    failures: u32,
    failed: bool,
    /// 終わった後に、再生の確かめを待つ行を、訊き直し続けてよいか。
    patience: Patience,
}

/// server に訊けなかった訳。訊いた物ごとに持つ（片方が通っても、もう片方の訳を消さない）。
#[derive(Default)]
struct Troubles {
    /// 誰として見ているかを訊けなかった・サインインが切れた。
    session: Option<Trouble>,
    /// クロールの一覧を訊けなかった。
    crawls: Option<Trouble>,
    /// 見ているクロールのリンクの構成を訊けなかった。
    links: Option<Trouble>,
    /// 開いているクロールの詳細・ページの表を訊けなかった。
    opened: Option<Trouble>,
}

impl Troubles {
    /// 上の帯に出す訳（1 つ。サインインの事・一覧・リンクの構成・表で開いたクロールの順）。
    fn first(&self) -> Option<&Trouble> {
        self.session
            .as_ref()
            .or(self.crawls.as_ref())
            .or(self.links.as_ref())
            .or(self.opened.as_ref())
    }
}

/// 画面。
pub struct App {
    lang: Lang,
    /// 開いた path（`?` より前）。
    path: String,
    /// path から引いた画面。知らない path なら無い。
    screen: Option<Screen>,
    /// URL の `?…` のうち、画面を移っても残す対（`sample=<数>`。無ければ空）。
    keep: String,
    /// 端末の好みが「動きを減らす」か（外の層が渡す）。
    reduced: bool,
    /// 動きを出すかを、人が決めた値（URL の `motion=`・上の帯の切り替え）。決めていなければ、端末の好みに従う。
    motion_set: Option<bool>,
    /// 音を鳴らすかを、人が決めた値（URL の `sound=`・上の帯の切り替え）。決めていなければ、鳴らさない。
    sound_set: Option<bool>,
    /// 次に描く時の、場面の替えの音を、鳴らさない（答えが、画面を移した時。その答えの音と、重ねない）。
    hush_switch: bool,
    /// 空間のカメラの様子。
    space: views::space::SpaceState,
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
    /// 効果: 結末が決まって、灯っているページと、動いて、灯っているクロール（動きを切っている間は、灯さない）。
    lit_pages: Lights,
    lit_crawls: Lights,
    /// 効果: 前に描いた場面（[`App::scene`]）と、移り（場面が替わった時に、1 度走る線）が始まった時刻。
    scene: Option<(View, &'static str)>,
    swept: Option<f64>,
    /// 効果: 人が、いま選んだ物と、選んだ時刻。
    chosen: Option<(Chosen, f64)>,
    /// 起動の演出の様子。
    boot: Boot,
    /// 上の帯の並び（右の端の幅と、タブを幾つ並べたか）。
    bar: Bar,
    /// 起動の演出を、出してよいか（URL に `boot=off` が無い）。
    boot_allowed: bool,
    /// 卓のコマンドの行。
    prompt: Prompt,
    /// 表の「新しいクロール」の欄。
    form: Form,
    /// 起点と規則の確かめの様子と、それが指す行き先（欄が替わったら、確かめ直す）。
    check: Check,
    check_for: Option<String>,
    /// 確かめを訊く時刻（欄を打ち終えるのを待つ）。訊いたら、無い。
    check_due: Option<f64>,
    /// この人が、クロールを始めてよいか（まだ訊けていなければ、無い）。
    can_submit: Option<bool>,
    /// 書く道の本文の上限（byte。`/healthz` の `writeLimit`。知らなければ、無い）。
    write_limit: Option<usize>,
    /// クロールの詳細の「欄に戻す」で、TypeScript を読めなかった訳（押し直すと、消す）。
    back_said: Option<String>,
    /// 「欄に戻す」で、置き換えるかを訊いている物（新しいクロールの欄に、書きかけが在る時）。
    back_ask: Option<screens::run::BackAsk>,
    /// クロールを始める要求の控え（届いたか分からない間だけ持つ。同じ本文を送り直す時に、同じ鍵を使う）。
    held: Option<Held>,
    /// 鍵の種（外の層が、起きた時に、推し当てられない字を渡す）。鍵は、種と、作った順の番号から作る。
    key_seed: Option<String>,
    /// 作った鍵の数。
    keys_made: u32,
    /// 今の時刻（秒。[`App::tick`] が受けた、いちばん新しい値）。
    now: f64,
    /// クロールの一覧を、最後に訊いた時刻。
    crawls_asked: Option<f64>,
    /// クロールの一覧の答えを、まだ待っている。
    crawls_waiting: bool,
    links_asked: Option<LinksAsked>,
    /// 表のクロールの画面で開いている、クロール 1 つの詳細とページの表。
    opened: Opened,
    /// 開いているクロールへの頼みに振った番号の、いちばん新しい物（開くクロールを替えても、戻さない）。
    turns: u32,
    /// 今の時刻（UNIX のミリ秒。外の層が渡す。かかった時間の「今まで」に使う）。
    wall_ms: Option<i64>,
    /// 端末の暦。
    calendar: Calendar,
    /// アーカイブの一覧と、開いているアーカイブ 1 つ。
    shelf: Shelf,
    viewing: Viewing,
    /// 検証の画面と、覚えた答え（アーカイブの id と profile ごと。新しい物が後ろ）。
    checking: Checking,
    checked: Vec<(String, Profile, check::Report)>,
    /// 後から足した画面（検索・例外）の様子。
    screens: Screens,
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
            screen: None,
            keep: sample_size(search).map_or_else(String::new, |pages| format!("sample={pages}")),
            reduced: false,
            motion_set: motion_from_search(search),
            sound_set: sound::from_search(search),
            hush_switch: false,
            space: views::space::SpaceState::default(),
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
            lit_pages: Lights::default(),
            lit_crawls: Lights::default(),
            scene: None,
            swept: None,
            chosen: None,
            boot: Boot::Idle,
            bar: Bar::default(),
            boot_allowed: !boot_off_from_search(search),
            prompt: Prompt::default(),
            form: Form::default(),
            check: Check::None,
            check_for: None,
            check_due: None,
            can_submit: None,
            held: None,
            write_limit: None,
            back_said: None,
            back_ask: None,
            key_seed: None,
            keys_made: 0,
            now: 0.0,
            crawls_asked: None,
            crawls_waiting: false,
            links_asked: None,
            opened: Opened::default(),
            turns: 0,
            wall_ms: None,
            calendar: Calendar::default(),
            shelf: Shelf::default(),
            viewing: Viewing::default(),
            checking: Checking::default(),
            checked: Vec::new(),
            screens: Screens::default(),
        }
        .opened(path, search)
    }

    /// `path` と `search` の画面を開いた形にする（作った時）。
    fn opened(mut self, path: &str, search: &str) -> Self {
        let screen = Screen::parse(path);
        self.read_conditions(screen.as_ref(), search);
        self.show(screen);
        // `?pick=<数>`: 作り物のデータの、その番号のページを、空間で選んだ形で開く（写しと、見た目の確かめのため。
        // 本物のデータは、まだ読めていないので、効かない）。画面を開いた後に読む（開く前に読むと、替える前の
        // クロールのページを選んでしまう）。選ぶのは、URL の言うクロールのページを描いている時だけ: クロールの一覧
        // （いちばん新しいクロールを見る）と、名指したクロールを、実際に見ている時。名指した id が一覧に無い時は、
        // 一覧の頭を見ている（[`Data::follow`]）ので、選ばない。ページを描かない画面（表だけが持つ画面）でも、選ばない。
        let shows_named = match &self.screen {
            Some(Screen::Crawls) => true,
            Some(Screen::Crawl(id)) => self.data.watched().is_some_and(|crawl| crawl.key == *id),
            _ => false,
        };
        if shows_named && let Some(index) = number_in(search, "pick=") {
            self.pick_page(index);
        }
        self
    }

    /// URL の `?…` から、その画面の条件を読む: アーカイブの一覧なら、絞りの条件（替わったら、読めた行を捨てる）。
    /// 検索なら、語（替わったら、前の当たりを捨てて、読み直す）。
    fn read_conditions(&mut self, screen: Option<&Screen>, search: &str) {
        match screen {
            Some(Screen::Archives) => {
                let conds = Conditions::parse(search);
                if conds != self.shelf.conds {
                    self.shelf = Shelf::default();
                }
                self.shelf.draft = conds.clone();
                self.shelf.conds = conds;
            }
            Some(Screen::Search) => {
                let words = capture_deck_core::search::parse(search);
                self.screens.search.open(words);
            }
            _ => {}
        }
    }

    /// 端末の暦を渡す（外の層が、起きた時に 1 度）。
    pub fn set_calendar(&mut self, calendar: Calendar) {
        self.calendar = calendar;
    }

    /// ブラウザの URL が替わった（「戻る」「進む」）。`path` と `search`（`?…`）の画面と見せ方を開く。頼みは積まない
    /// （URL は、もう替わっている）。
    pub fn open(&mut self, path: &str, search: &str) {
        self.path = path.to_owned();
        if let Some(view) = View::from_search(search) {
            self.view = view;
        }
        // 動きの設定も、URL に在れば、それに合わせる（無ければ、今のまま）。
        if let Some(sound) = sound::from_search(search) {
            self.sound_set = Some(sound);
        }
        if let Some(motion) = motion_from_search(search) {
            self.motion_set = Some(motion);
        }
        let screen = Screen::parse(path);
        self.read_conditions(screen.as_ref(), search);
        self.show(screen);
    }

    /// 画面を替える（URL は触らない）。URL と、画面の様子を合わせる:
    /// - クロール 1 つの画面なら、そのクロールを、見るクロールにする。クロールの一覧なら、選びを解く。
    /// - 表だけが持つ画面なら、見せ方を表にする（そこから別の画面へ移っても、表のまま）。
    /// - アーカイブの一覧・アーカイブ 1 つなら、開くたびに、読み直す。
    fn show(&mut self, screen: Option<Screen>) {
        if !matches!(screen, Some(Screen::Archive(_))) {
            self.screens.compared.close();
        }
        match &screen {
            Some(Screen::Crawl(id)) => {
                self.data.follow(id.clone());
                self.screens.decided.open();
                self.screens.fixing.open();
            }
            Some(Screen::Crawls) => {
                self.data.unfollow();
                self.screens.decided.open();
                self.screens.fixing.open();
            }
            Some(Screen::Archives) => {
                self.shelf.stale = true;
                self.screens.fidelity.open();
            }
            Some(Screen::Archive(id)) => {
                if self.viewing.id != *id {
                    // 一覧で読めている行が在れば、訊いた答えが届くまで、それを出す。
                    let known = self.shelf.rows.iter().find(|row| row.id == *id).cloned();
                    self.viewing = Viewing {
                        id: id.clone(),
                        archive: known,
                        ..Viewing::default()
                    };
                }
                self.viewing.stale = true;
                self.screens.compared.open(id);
            }
            Some(Screen::Check { archive, profile }) => {
                let checking = &self.checking;
                if checking.archive != *archive || checking.profile != *profile {
                    // 覚えた答えが在れば、頼まずに出す（profile を切り替えて戻った時）。
                    let known = self
                        .checked
                        .iter()
                        .find(|(id, of, _)| id == archive && of == profile)
                        .map(|(_, _, report)| report.clone());
                    self.checking = Checking {
                        archive: archive.clone(),
                        profile: *profile,
                        stale: known.is_none(),
                        report: known,
                        ..Checking::default()
                    };
                }
            }
            Some(Screen::Exemptions(spot)) => self.screens.exemptions.open(spot.clone()),
            Some(Screen::Schedules) => self.open_schedules(),
            Some(Screen::Start) => self.screens.run.open(),
            Some(Screen::Links { crawl, page }) => self.screens.links.open(crawl, page.clone()),
            Some(Screen::Scripts(target)) => self.screens.scripts.open(target.clone()),
            Some(Screen::Trace { crawl, page }) => self.screens.trace.open(crawl, page),
            Some(Screen::Wacz {
                archive,
                path,
                line,
            }) => {
                // 検証の画面が覚えた報告（仕様の profile）が在れば、頼まずに使う。
                let known = self
                    .checked
                    .iter()
                    .find(|(id, of, _)| id == archive && *of == Profile::Spec)
                    .map(|(_, _, report)| report.clone());
                self.screens.wacz.open(archive, path.clone(), *line, known);
            }
            Some(Screen::Changes { crawl, page }) => {
                self.screens.changes.open(crawl.as_deref(), page.clone());
            }
            Some(Screen::History { url, before, after }) => {
                let named = capture_deck_core::history::Pair {
                    before: before.clone(),
                    after: after.clone(),
                };
                self.screens.history.open(url, named);
            }
            _ => {}
        }
        if screen.as_ref().is_some_and(Screen::table_only) {
            self.view = View::Table;
        }
        self.screen = screen;
    }

    /// 画面 `screen` へ移る: 画面を替え、ブラウザの URL を進める（履歴を増やす）。
    ///
    /// クロールの一覧へ移る時に、人が選んだクロールが在れば、そのクロールの画面へ移る（選んだ物を保ち、URL にも書く）。
    fn go(&mut self, screen: Screen) {
        let screen = match (screen, self.data.chosen()) {
            (Screen::Crawls, Some(key)) if is_id(key) => Screen::Crawl(key.to_owned()),
            (screen, _) => screen,
        };
        self.show(Some(screen.clone()));
        self.path = screen.path();
        self.effects
            .push(Effect::Visit(format!("{}{}", self.path, self.query())));
    }

    /// 今の URL の `?…`（見せ方と、アーカイブの一覧なら絞りの条件・検索なら語と、残す対）。
    fn query(&self) -> String {
        self.query_with(true)
    }

    /// 今の URL の `?…`。`conditions` が偽なら、画面に固有の条件（アーカイブの絞り・検索の語）を、書かない（見せ方・
    /// 動きの設定・残す対は、書く）。
    fn query_with(&self, conditions: bool) -> String {
        let mut query = self.view.search();
        if conditions && self.screen == Some(Screen::Archives) && self.shelf.conds.any() {
            query.push('&');
            query.push_str(&self.shelf.conds.query());
        }
        if conditions
            && self.screen == Some(Screen::Search)
            && !self.screens.search.words.is_empty()
        {
            query.push('&');
            query.push_str(&capture_deck_core::search::query(
                &self.screens.search.words,
            ));
        }
        // 動きの設定は、人が決めた時だけ書く（決めていなければ、端末の好みに従う）。
        if let Some(motion) = self.motion_set {
            query.push_str(if motion { "&motion=on" } else { "&motion=off" });
        }
        // 音の設定も、人が決めた時だけ書く（決めていなければ、鳴らさない）。
        if let Some(sound) = self.sound_set {
            query.push_str(if sound { "&sound=on" } else { "&sound=off" });
        }
        if !self.keep.is_empty() {
            query.push('&');
            query.push_str(&self.keep);
        }
        query
    }

    /// 空間で、`index` 番目のページの点を押して選んだのと同じ事をする。
    pub fn pick_page(&mut self, index: usize) {
        self.space.picked = self.data.pages.get(index).map(|page| page.key.clone());
    }

    /// 起動の演出を始める（外の層が、画面を起こした時に 1 度だけ呼ぶ。端末の好みを渡した後に）。次に描く時から、
    /// 名と、3 つの見せ方の名が、順に灯る（[`effect::BOOT_SECONDS`]）。押すか、キーを打つと、すぐ終わる（押しは、
    /// 下の画面へ渡さない）。URL に
    /// `boot=off` が在る時・動きを切っている時・もう 1 度始めた後は、出さない。
    ///
    /// この殻を、外の層なしで作った時（試験）は、呼ばない限り、演出は出ない。
    pub fn start_boot(&mut self) {
        if self.boot == Boot::Idle && self.boot_allowed {
            self.boot = Boot::Pending;
        }
    }

    /// 起動の演出の進み（0 から 1）。出していなければ `None`。始める時刻は、ここで渡された時刻（描く回の頭）。
    fn boot_through(&mut self, now: f64) -> Option<f32> {
        if self.boot == Boot::Pending {
            self.boot = if self.motion() {
                Boot::Running(now)
            } else {
                Boot::Done
            };
        }
        let Boot::Running(since) = self.boot else {
            return None;
        };
        let through = effect::through(since, effect::BOOT_SECONDS, now).filter(|_| self.motion());
        if through.is_none() {
            self.boot = Boot::Done;
        }
        through
    }

    /// 端末の好みが「動きを減らす」かを渡す（外の層が、起きた時に 1 度）。
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced = reduced;
    }

    /// 動き（空間の自動の回り・卓の掃く線）を出すか。人が決めていれば、その値。決めていなければ、端末の好み。
    pub fn motion(&self) -> bool {
        self.motion_set.unwrap_or(!self.reduced)
    }

    /// 脈を打つ物が、今の画面に在るか: 動きを出していて、走っているクロールが在り、クロールを出す画面（卓・空間と、表の
    /// クロールの画面）を見ている。
    fn pulsing(&self) -> bool {
        let shown = match self.shown_view() {
            View::Deck | View::Space => true,
            View::Table => matches!(self.screen, Some(Screen::Crawls | Screen::Crawl(_))),
        };
        shown
            && self.motion()
            && self
                .data
                .crawls
                .iter()
                .any(|crawl| crawl.state == CrawlState::Running)
    }

    /// 効果のために、次に描くまでの間（秒）。灯っている物・移り・選びの効果が在る間は、続けて描く（0）。脈だけなら、[`effect::PULSE_PACE`]
    /// おき（毎回は、描かない）。動く効果が無ければ、`None`（描き直しを、頼まない）。動きを切っている時は、灯っている
    /// 物を消す。答えで灯した物は、ここで渡された時刻に灯る。
    pub fn effect_wait(&mut self, now: f64) -> Option<f64> {
        if !self.motion() {
            self.lit_pages.clear();
            self.lit_crawls.clear();
            (self.swept, self.chosen) = (None, None);
            return None;
        }
        // 終わった移りと、落ち着いた選びの効果を、片付ける。
        if self
            .swept
            .is_some_and(|since| effect::through(since, effect::SWEEP_SECONDS, now).is_none())
        {
            self.swept = None;
        }
        if self
            .chosen
            .as_ref()
            .is_some_and(|(_, since)| now - since >= effect::LIT_SECONDS)
        {
            self.chosen = None;
        }
        let (pages, crawls) = (self.lit_pages.any(now), self.lit_crawls.any(now));
        if pages || crawls || self.swept.is_some() || self.chosen.is_some() {
            Some(0.0)
        } else {
            self.pulsing().then_some(effect::PULSE_PACE)
        }
    }

    /// 音を鳴らすか。人が決めていれば、その値。決めていなければ、鳴らさない。
    pub fn sound(&self) -> bool {
        self.sound_set.unwrap_or(false)
    }

    /// 音を鳴らすかを、切り替える。鳴らさない形に戻った時は、決めていない形に戻す（URL に書かない）。入れた時は、
    /// 確かめの音を 1 つ鳴らす。
    fn toggle_sound(&mut self) {
        self.sound_set = (!self.sound()).then_some(true);
        self.effects
            .push(Effect::Url(format!("{}{}", self.path, self.query())));
        self.chime(Sound::Choose);
    }

    /// 音を入れていれば、この音を鳴らす頼みを積む。
    fn chime(&mut self, sound: Sound) {
        if self.sound() {
            self.effects.push(Effect::Sound(sound));
        }
    }

    /// 動きを出すかを、切り替える。端末の好みと同じ値に戻った時は、決めていない形に戻す（URL に書かない）。
    fn toggle_motion(&mut self) {
        let next = !self.motion();
        self.motion_set = (next == self.reduced).then_some(next);
        self.effects
            .push(Effect::Url(format!("{}{}", self.path, self.query())));
    }

    /// 訊けなかった訳を、字にする（サインインが切れていれば、サインインへ移る）。
    fn refusal_text(&mut self, refusal: Refusal) -> String {
        let trouble = self.refused(refusal).unwrap_or(Trouble::SignedOut);
        text::trouble(self.lang, &trouble)
    }

    /// アーカイブの一覧の絞りの欄を読んで、条件を掛ける。読めない欄が在れば、掛けずに、訳を出す。
    fn apply_filter(&mut self) {
        let draft = &self.shelf.draft;
        let (since, until) = (draft.since.trim(), draft.until.trim());
        let url = draft.url.trim();
        if let Some(day) = [since, until]
            .into_iter()
            .find(|day| !day.is_empty() && !archives::is_day(day))
        {
            self.shelf.said = Some(text::filter_bad_day(self.lang, day));
            return;
        }
        if url.encode_utf16().count() > archives::URL_FILTER_MAX {
            self.shelf.said = Some(text::filter_long_url(self.lang).to_owned());
            return;
        }
        let conds = Conditions {
            url: url.to_owned(),
            since: since.to_owned(),
            until: until.to_owned(),
            complete: draft.complete,
        };
        if conds != self.shelf.conds {
            self.shelf = Shelf {
                conds: conds.clone(),
                ..Shelf::default()
            };
            self.path = Screen::Archives.path();
            self.effects
                .push(Effect::Visit(format!("{}{}", self.path, self.query())));
        }
        self.shelf.draft = conds;
        self.shelf.said = None;
        self.shelf.stale = true;
    }

    /// クロールを始められない人か（分かっている時だけ）。capture-ledger は、始められない人が絞ると、空の一覧で答える
    /// ので、その人には、条件も、続きも送らない（capture-workbench と同じ）。
    fn viewer(&self) -> bool {
        self.can_submit == Some(false)
    }

    /// capture-ledger へ送る条件（始められない人なら、無し）。
    fn sent_conditions(&self) -> Conditions {
        if self.viewer() {
            Conditions::default()
        } else {
            self.shelf.conds.clone()
        }
    }

    /// アーカイブの一覧・アーカイブ 1 つ・検証の画面が、読み直しを待っていれば、訊く（検証は、頼む）。一覧は、頭が先で、
    /// 押してあった「続き」は、その後。サインインの設定が無い時は、一覧と 1 つだけ、作り物の答えを読む。
    fn ask_archives(&mut self) {
        let ask = match &self.screen {
            Some(Screen::Archives) if self.shelf.stale && self.shelf.waiting.is_none() => {
                let target = self
                    .sent_conditions()
                    .ledger_path(None, self.calendar.midnight);
                self.shelf.stale = false;
                self.shelf.asked_at = self.now;
                self.shelf.waiting = Some((target.clone(), false));
                Ask::Archives(target)
            }
            Some(Screen::Archives) if self.shelf.want_more && self.shelf.waiting.is_none() => {
                self.shelf.want_more = false;
                // 続きが在り、始められる人の時だけ。
                let Some(next) = self.shelf.next.as_ref().filter(|_| !self.viewer()) else {
                    return;
                };
                let target = self
                    .shelf
                    .conds
                    .ledger_path(Some(next), self.calendar.midnight);
                self.shelf.waiting = Some((target.clone(), true));
                Ask::Archives(target)
            }
            Some(Screen::Archive(id)) if self.viewing.stale && !self.viewing.waiting => {
                self.viewing.stale = false;
                self.viewing.waiting = true;
                Ask::Archive(id.clone())
            }
            Some(Screen::Check { archive, profile })
                if self.checking.stale
                    && !self.checking.waiting
                    && self.session != Session::Off =>
            {
                self.checking.stale = false;
                self.checking.waiting = true;
                self.effects.push(Effect::Validate {
                    archive: archive.clone(),
                    profile: *profile,
                });
                return;
            }
            _ => return,
        };
        if self.session != Session::Off {
            self.effects.push(Effect::Ask(ask));
            return;
        }
        let read = |target: &str| {
            capture_deck_core::sample::answer(target).ok_or(Refusal::Status {
                status: 404,
                body: String::new(),
            })
        };
        match ask {
            Ask::Archives(target) => {
                let result = read(&target);
                self.tell(Answer::Archives { target, result });
            }
            Ask::Archive(id) => {
                let result = read(&format!("/api/archives/{id}"));
                self.tell(Answer::Archive { id, result });
            }
            _ => {}
        }
    }

    /// 頼みに振る、新しい番号。
    fn next_turn(&mut self) -> u32 {
        self.turns += 1;
        self.turns
    }

    /// 後から足した画面の読みを、頼む。`turn` は、画面が待つと決めた番号（[`App::next_turn`] で振り、画面の様子に
    /// 控えてから、呼ぶ）。
    ///
    /// サインインしていれば、server に訊く。サインインの設定が無ければ、作り物の答えを、本物と同じ道（[`App::tell`]）で
    /// 渡す（作り物の無い行き先は、404 の断りにする）。
    ///
    /// **呼ぶのは、[`App::ask_screens`] の中から**（時計が、サインインしている時と、サインインの設定が無い時にだけ
    /// 呼ぶ）。server の様子が、まだ分からない間に呼んでも、何も訊かない（作り物も出さない）。
    fn read(&mut self, topic: Topic, turn: u32, target: String) {
        match self.session {
            Session::In(_) => self.effects.push(Effect::Ask(Ask::Read {
                topic,
                turn,
                target,
            })),
            Session::Off => {
                let result = capture_deck_core::sample::answer(&target).ok_or(Refusal::Status {
                    status: 404,
                    body: String::new(),
                });
                self.tell(Answer::Read {
                    topic,
                    turn,
                    result,
                });
            }
            Session::Checking | Session::Unknown => {}
        }
    }

    /// 後から足した画面の、書く頼みを、送る。送ったかを返す。
    ///
    /// **送るのは、サインインしている時だけ**。サインインの設定が無い時（作り物のデータ）と、server の様子が、まだ
    /// 分からない間は、送らない（`false`。呼んだ画面が、そう言う）。
    fn write(&mut self, topic: Topic, turn: u32, target: String, body: String) -> bool {
        let live = matches!(self.session, Session::In(_));
        if live {
            self.effects.push(Effect::Write {
                topic,
                turn,
                target,
                body,
            });
        }
        live
    }

    /// 後から足した画面の読みを、進める: 今、開いている画面が、読み直しを待っていれば、訊く。間を置いて読む物
    /// （予定）は、開いていなくても、時が来たら訊く。答えは、次に訊く時刻（起きてからの秒。無ければ、待つ時が無い）。
    fn ask_screens(&mut self) -> Option<f64> {
        self.ask_search();
        self.ask_exemptions();
        self.ask_changes();
        self.ask_history();
        self.ask_scripts();
        self.ask_wacz();
        self.ask_trace();
        self.ask_decided();
        self.ask_fix();
        // 時を待つ読みが 5 つ（予定・リンクの構成・書きかけの TypeScript の確かめ・再生の確かめの待ちの様子と、詳細）。
        // いちばん早い時刻に、起こしてもらう。
        let waits = [
            self.ask_run(),
            self.ask_links_screen(),
            self.ask_schedules(),
            self.ask_fidelity(),
            self.ask_compared(),
        ];
        waits.into_iter().flatten().reduce(f64::min)
    }

    /// 後から足した画面で、人がした事を行う（描いた後に呼ぶ）。何かしたかを返す。
    fn act_screens(&mut self) -> bool {
        // どちらも行う（片方が何かしても、もう片方を飛ばさない）。
        let searched = self.act_search();
        let exempted = self.act_exemptions();
        let scheduled = self.act_schedules();
        let linked = self.act_links();
        let compared = self.act_history();
        let read = self.act_scripts();
        let dug = self.act_wacz();
        let traced = self.act_trace();
        let decided = self.act_decided();
        let ran = self.act_run();
        let fixed = self.act_fix();
        let looked = self.act_compared();
        searched
            || exempted
            || scheduled
            || linked
            || compared
            || read
            || dug
            || traced
            || decided
            || ran
            || fixed
            || looked
    }

    /// 今、描く見せ方。表だけが持つ画面（新しいクロール・アーカイブ・検証）は、選んだ見せ方に依らず、表で開く。
    fn shown_view(&self) -> View {
        match &self.screen {
            Some(screen) if screen.table_only() => View::Table,
            _ => self.view,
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
                Ok(health) => {
                    self.write_limit = health.write_limit;
                    match (health.sign_in, health.signed_in) {
                        (false, _) => self.session = Session::Off,
                        (true, Some(who)) => {
                            self.session = Session::In(who);
                            self.ask_crawls();
                            self.effects.push(Effect::Ask(Ask::Me));
                        }
                        (true, None) => self.sign_in_again(),
                    }
                }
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
                            if self.motion() {
                                self.lit_crawls
                                    .light(effect::moved(&self.data.crawls, &crawls));
                            }
                            // 走っていたクロールが終わった: 音（初めて読んだ一覧では、鳴らさない）。
                            if let Some(ended) = sound::finished(&self.data.crawls, &crawls) {
                                self.chime(ended);
                            }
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
                let read = result.map(|body| ledger::graph(&body));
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
                    Ok(Ok(graph)) => {
                        let pages = graph.pages;
                        // 同じクロールのページを、前に読んでいる時だけ比べる（初めて読んだ時は、みな「前から在った」）。
                        if self.data.pages_of.as_deref() == Some(crawl.as_str()) {
                            let events = events::pages(&self.data.pages, &pages);
                            self.feed.push(self.now, events);
                            if self.motion() {
                                self.lit_pages
                                    .light(effect::settled(&self.data.pages, &pages));
                            }
                        }
                        self.data.set_pages(&crawl, pages);
                        self.data
                            .set_cross(&crawl, graph.cross, graph.cross_truncated);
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
            // 始めてよいかを訊けなかった時は、分からないまま（始める時に、capture-ledger が断れば、その訳を出す）。
            Answer::Me(result) => {
                // 同じ答えで、例外の画面の権限（タブを出すか・書けるか）も決める。
                self.learn_startup_access(&result);
                self.can_submit = result.ok().and_then(|body| ledger::can_submit(&body).ok());
                // 始められない人と分かった: 絞りの条件を付けて訊いていたら、条件を外して、読み直す（付けた答えは、空）。
                if self.viewer() && self.shelf.conds.any() {
                    let conds = self.shelf.conds.clone();
                    self.shelf = Shelf {
                        draft: conds.clone(),
                        conds,
                        stale: true,
                        ..Shelf::default()
                    };
                }
            }
            Answer::Started(result) => self.started(result),
            Answer::Check { target, result } => {
                // 欄が替わった後に届いた、前の答えは捨てる。
                if self.check_for.as_deref() != Some(target.as_str()) || self.check != Check::Asking
                {
                    return;
                }
                self.check = match result.map(|body| ledger::checked(&body)) {
                    Ok(Ok(read)) => Check::Read(read),
                    Ok(Err(error)) => {
                        Check::Failed(text::trouble(self.lang, &Trouble::Unreadable(error.0)))
                    }
                    Err(refusal) => {
                        let trouble = self.refused(refusal).unwrap_or(Trouble::SignedOut);
                        Check::Failed(text::trouble(self.lang, &trouble))
                    }
                };
            }
            Answer::Validated {
                archive,
                profile,
                result,
            } => {
                // 頼んだ画面が待っている検証の答えだけを受ける（検証の画面と、WACZ の中身の画面）。
                let checking = &self.checking;
                let for_check =
                    checking.archive == archive && checking.profile == profile && checking.waiting;
                let for_wacz = self.screens.wacz.awaits_report(&archive, profile);
                if !for_check && !for_wacz {
                    return;
                }
                let lang = self.lang;
                let read = match result.map(|body| check::report(&body)) {
                    Ok(Ok(report)) => Ok(report),
                    Ok(Err(error)) => Err(text::trouble(lang, &Trouble::Unreadable(error.0))),
                    Err(Refusal::Status { status, body }) if !ledger::asks_login(&body) => {
                        // 検証できなかった訳（server か、検証器が言った事）を、そのまま添える。
                        let said = ledger::error_text(&body);
                        Err(text::check_refused(lang, status, said.as_deref()))
                    }
                    Err(refusal) => Err(self.refusal_text(refusal)),
                };
                // 覚えるのは、本物の報告だけ（作り物の WACZ の報告を、検証の画面に、本物のように出さない）。
                if let Ok(report) = &read
                    && matches!(self.session, Session::In(_))
                {
                    self.checked
                        .retain(|(id, of, _)| !(*id == archive && *of == profile));
                    self.checked.push((archive, profile, report.clone()));
                    if self.checked.len() > CHECKS_KEPT {
                        self.checked.remove(0);
                    }
                }
                if for_check {
                    self.checking.waiting = false;
                    match &read {
                        Ok(report) => {
                            self.checking.report = Some(report.clone());
                            self.checking.said = None;
                        }
                        Err(said) => self.checking.said = Some(said.clone()),
                    }
                }
                if for_wacz {
                    self.screens.wacz.tell_report(read);
                }
            }
            Answer::Read {
                topic,
                turn,
                result,
            } => match topic {
                Topic::Search => self.tell_search(turn, result),
                Topic::Exemptions => self.tell_exemptions(turn, result),
                Topic::ExemptionsMe => self.tell_exemptions_me(turn, result),
                Topic::Schedules => self.tell_schedules(turn, result),
                Topic::FidelityStatus => self.tell_fidelity_status(turn, result),
                Topic::Fidelity => self.tell_compared(turn, result),
                Topic::Links => self.tell_links_screen(turn, result),
                Topic::LinksPage => self.tell_links_page(turn, result),
                Topic::Changes => self.tell_changes(turn, result),
                Topic::Change => self.tell_change(turn, result),
                Topic::History => self.tell_history(turn, result),
                Topic::HistoryPair => self.tell_history_pair(turn, result),
                Topic::Scripts => self.tell_scripts(turn, result),
                Topic::ScriptTypes => self.tell_script_types(turn, result),
                Topic::ScriptVersions => self.tell_script_versions(turn, result),
                Topic::Script => self.tell_script(turn, result),
                Topic::WaczLines => self.tell_wacz_lines(turn, result),
                Topic::WaczLine => self.tell_wacz_line(turn, result),
                Topic::WaczRecords => self.tell_wacz_records(turn, result),
                Topic::WaczRecord => self.tell_wacz_record(turn, result),
                Topic::Trace => self.tell_trace(turn, result),
                Topic::TraceIndex => self.tell_trace_index(turn, result),
                Topic::TraceIndexLine => self.tell_trace_index_line(turn, result),
                Topic::TraceFailure => self.tell_trace_failure(turn, result),
                Topic::Decided => self.tell_decided(turn, result),
                Topic::RobotsTxt => self.tell_robots_txt(turn, result),
                Topic::RunScripts => self.tell_run_scripts(turn, result),
                Topic::RunBack => self.tell_run_back(turn, result),
                Topic::Diagnostics => self.tell_diagnostics(turn, result),
                // 書く頼みの名に、読みの答えは来ない。
                Topic::RunCheck
                | Topic::Fix
                | Topic::ExemptionRegister
                | Topic::ExemptionRevoke
                | Topic::ScheduleAct
                | Topic::ScheduleCreate
                | Topic::HistorySummary => {}
            },
            Answer::Wrote {
                topic,
                turn,
                result,
            } => match topic {
                Topic::ExemptionRegister => self.tell_exemption_registered(turn, result),
                Topic::ExemptionRevoke => self.tell_exemption_revoked(turn, result),
                Topic::ScheduleAct => self.tell_schedule_acted(turn, result),
                Topic::ScheduleCreate => self.tell_schedule_created(turn, result),
                Topic::HistorySummary => self.tell_history_summary(turn, result),
                Topic::RunCheck => self.tell_run_check(turn, result),
                Topic::Fix => self.tell_fix(turn, result),
                // 読みの名に、書く頼みの答えは来ない。
                Topic::RunScripts
                | Topic::RunBack
                | Topic::Diagnostics
                | Topic::Search
                | Topic::Exemptions
                | Topic::ExemptionsMe
                | Topic::Schedules
                | Topic::Links
                | Topic::LinksPage
                | Topic::Changes
                | Topic::Change
                | Topic::History
                | Topic::HistoryPair
                | Topic::Scripts
                | Topic::ScriptTypes
                | Topic::ScriptVersions
                | Topic::Script
                | Topic::WaczLines
                | Topic::WaczLine
                | Topic::WaczRecords
                | Topic::WaczRecord
                | Topic::Trace
                | Topic::TraceIndex
                | Topic::TraceIndexLine
                | Topic::TraceFailure
                | Topic::FidelityStatus
                | Topic::Fidelity
                | Topic::Decided
                | Topic::RobotsTxt => {}
            },
            Answer::Picture { target, result } => self.tell_picture(&target, result),
            Answer::Archives { target, result } => {
                // 条件を替えた後に届いた、前の答えは捨てる。
                let more = match &self.shelf.waiting {
                    Some((waiting, more)) if *waiting == target => *more,
                    _ => return,
                };
                self.shelf.waiting = None;
                match result.map(|body| archives::list(&body)) {
                    Ok(Ok(read)) => {
                        let shelf = &mut self.shelf;
                        if more {
                            // 続き: 後ろに継ぐ（頭と重なる行は、落とす）。
                            let later = std::mem::take(&mut shelf.later);
                            shelf.later = archives::carry_rows(later, &shelf.head, read.rows);
                            shelf.next = read.next;
                            shelf.read_on = true;
                        } else {
                            // 頭: 続きを読んだ後なら、前の頭から押し出された行を、続きへ移して残す（印は、続きの物の
                            // まま）。続きを読んでいなければ、印は、頭の答えの物。
                            let previous = std::mem::replace(&mut shelf.head, read.rows);
                            if shelf.read_on {
                                let later = std::mem::take(&mut shelf.later);
                                shelf.later = archives::carry_rows(previous, &shelf.head, later);
                            } else {
                                shelf.next = read.next;
                            }
                        }
                        shelf.rows = archives::join_rows(shelf.head.clone(), shelf.later.clone());
                        shelf.said = None;
                    }
                    Ok(Err(error)) => {
                        let trouble = Trouble::Unreadable(error.0);
                        self.shelf.said = Some(text::trouble(self.lang, &trouble));
                    }
                    Err(refusal) => self.shelf.said = Some(self.refusal_text(refusal)),
                }
            }
            Answer::Archive { id, result } => {
                if self.viewing.id != id || !self.viewing.waiting {
                    return;
                }
                self.viewing.waiting = false;
                match result.map(|body| archives::one(&body)) {
                    Ok(Ok(archive)) => {
                        self.viewing.archive = Some(archive);
                        self.viewing.said = None;
                    }
                    Ok(Err(error)) => {
                        let trouble = Trouble::Unreadable(error.0);
                        self.viewing.said = Some(text::trouble(self.lang, &trouble));
                    }
                    Err(refusal) => self.viewing.said = Some(self.refusal_text(refusal)),
                }
            }
            Answer::Crawl {
                crawl,
                turn,
                result,
            } => {
                // 今の頼みの答えだけを受ける（前のクロール・前の頼みの答えは、捨てる）。
                let opened = &self.opened;
                if opened.crawl != crawl || opened.turn != turn || !opened.waiting_detail {
                    return;
                }
                self.opened.waiting_detail = false;
                match result.map(|body| ledger::detail(&body)) {
                    Ok(Ok(detail)) => {
                        self.opened.detail = Some(detail);
                        self.troubles.opened = None;
                    }
                    Ok(Err(error)) => {
                        self.opened_failed();
                        self.troubles.opened = Some(Trouble::Unreadable(error.0));
                    }
                    Err(refusal) => {
                        self.opened_failed();
                        if let Some(trouble) = self.refused(refusal) {
                            self.troubles.opened = Some(trouble);
                        }
                    }
                }
            }
            Answer::Rows {
                crawl,
                turn,
                result,
            } => {
                let opened = &self.opened;
                if opened.crawl != crawl || opened.turn != turn || !opened.waiting_rows {
                    return;
                }
                match result.map(|body| ledger::rows(&body)) {
                    Ok(Ok(page)) => self.take_rows(page),
                    Ok(Err(error)) => {
                        self.stop_rows();
                        self.troubles.opened = Some(Trouble::Unreadable(error.0));
                    }
                    Err(refusal) => {
                        self.stop_rows();
                        if let Some(trouble) = self.refused(refusal) {
                            self.troubles.opened = Some(trouble);
                        }
                    }
                }
            }
        }
    }

    /// 今の時刻を渡す（外の層が、描く前に）。`unix_ms` は、UNIX のミリ秒。
    pub fn set_wall(&mut self, unix_ms: i64) {
        self.wall_ms = Some(unix_ms);
    }

    /// ページの表の 1 ページぶんを受ける。頭から読み直している途中なら、溜めて、足りなければ続きを訊き、読み終えたら
    /// 入れ替える。「続きを読む」の答えなら、後ろに足す。
    fn take_rows(&mut self, page: ledger::Rows) {
        let opened = &mut self.opened;
        let grown = opened.filling.is_none();
        match opened.filling.take() {
            Some(mut filling) => {
                filling.extend(page.rows);
                match page.next {
                    Some(after) if filling.len() < opened.want => {
                        opened.filling = Some(filling);
                        self.effects.push(Effect::Ask(Ask::Rows {
                            crawl: opened.crawl.clone(),
                            after: Some(after),
                            turn: opened.turn,
                        }));
                        return;
                    }
                    next => {
                        opened.rows = filling;
                        opened.next = next;
                    }
                }
            }
            None => {
                opened.rows.extend(page.rows);
                opened.next = page.next;
            }
        }
        opened.waiting_rows = false;
        let marks = Tally::of(opened.rows.iter().map(|row| row.fidelity));
        let pending = marks.count(Fidelity::Pending);
        if grown {
            opened.patience.grown(pending);
        } else {
            opened.patience.seen(pending);
        }
        self.troubles.opened = None;
    }

    /// ページの表の読みを、途中でやめる（訊けなかった・読めなかった）。前に読めた行は、残す。
    fn stop_rows(&mut self) {
        self.opened.filling = None;
        self.opened.waiting_rows = false;
        self.opened_failed();
    }

    /// 開いているクロールの今の回が、読めなかった。終わった後の形は、まだ取れていない。終わってから訊いた回なら、
    /// 続けて読めなかった数に入れる（1 回に 1 度。詳細とページの両方が読めなくても、1 つ）。
    fn opened_failed(&mut self) {
        let opened = &mut self.opened;
        opened.settled = false;
        if !opened.running && !opened.failed {
            opened.failed = true;
            opened.failures = opened.failures.saturating_add(1);
        }
    }

    /// 開いているクロールのページの表の、続きを読む（「続きを読む」を押した）。
    fn more_rows(&mut self) {
        let opened = &mut self.opened;
        if opened.waiting_rows {
            return;
        }
        if let Some(after) = opened.next.clone() {
            opened.want = opened.rows.len() + ROWS_PAGE;
            opened.waiting_rows = true;
            self.effects.push(Effect::Ask(Ask::Rows {
                crawl: opened.crawl.clone(),
                after: Some(after),
                turn: opened.turn,
            }));
        }
    }

    /// 表のクロールの画面で開くクロール（見ているクロール）。本物のデータで、id が server に訊ける形の時だけ。
    fn opening(&self) -> Option<&capture_deck_core::crawl::Crawl> {
        let on_crawls = matches!(self.screen, Some(Screen::Crawls | Screen::Crawl(_)));
        if !on_crawls || self.shown_view() != View::Table || !self.data.live {
            return None;
        }
        self.data.watched().filter(|crawl| is_id(&crawl.key))
    }

    /// 開いているクロールの詳細とページの表を、次に訊く時刻。訊かない時は、無い。
    ///
    /// - 開くクロールが替わった: すぐ（前のクロールの物は捨てる）。
    /// - 走っている・終わった後の形を、まだ読めていない: 前に訊いてから [`LINKS_PACE`] 秒の後（答えを待つ間は、訊かない）。
    ///   終わった後に、続けて読めない時は、間を 2 倍ずつ、80 秒まで延ばす（リンクの構成と、同じ決め）。
    /// - 終わった後の形を読めたが、再生の確かめを待つ行が在る: 前に訊いてから [`FIDELITY_PACE`] 秒の後（確かめは、
    ///   クロールが終わった後にも、裏で進む）。進まなければ、やめる（[`Patience`]）。
    fn opened_due(&self) -> Option<f64> {
        let crawl = self.opening()?;
        if self.opened.crawl != crawl.key {
            return Some(self.now);
        }
        let waiting = self.opened.waiting_detail || self.opened.waiting_rows;
        let running = crawl.state == CrawlState::Running;
        let pace = if running {
            LINKS_PACE
        } else if !self.opened.settled {
            LINKS_PACE * f64::from(1u32 << self.opened.failures.min(LINKS_BACKOFF_STEPS))
        } else if self.opened.patience.again() {
            FIDELITY_PACE
        } else {
            return None;
        };
        (!waiting).then_some(self.opened.asked_at + pace)
    }

    /// 開いているクロールの詳細と、ページの表を頭から、訊く。
    fn ask_opened(&mut self) {
        let Some(crawl) = self.opening() else {
            return;
        };
        let (key, running) = (crawl.key.clone(), crawl.state == CrawlState::Running);
        if self.opened.crawl != key {
            self.opened = Opened {
                crawl: key.clone(),
                ..Opened::default()
            };
            self.troubles.opened = None;
        }
        self.turns += 1;
        let opened = &mut self.opened;
        opened.turn = self.turns;
        opened.asked_at = self.now;
        opened.running = running;
        // 走っている間の失敗は、持ち越さない（終わってからの失敗だけを数える）。
        opened.failed = false;
        if running {
            opened.failures = 0;
            opened.patience = Patience::default();
        }
        // 終わってから訊いた答えを、みな読めたら、終わった後の形が取れた（読めなければ、答えの所で倒す）。
        opened.settled = !running;
        opened.waiting_detail = true;
        opened.waiting_rows = true;
        opened.want = opened.rows.len().max(ROWS_PAGE);
        opened.filling = Some(Vec::new());
        let turn = opened.turn;
        self.effects.push(Effect::Ask(Ask::Crawl {
            crawl: key.clone(),
            turn,
        }));
        self.effects.push(Effect::Ask(Ask::Rows {
            crawl: key,
            after: None,
            turn,
        }));
    }

    /// 鍵の種を渡す（外の層が、起きた時に 1 度）。推し当てられない字（乱数の UUID など）を渡す。
    pub fn set_key_seed(&mut self, seed: String) {
        self.key_seed = Some(seed);
    }

    /// コマンドの行に `line` を打って、Enter を押したのと同じ事をする。
    pub fn run(&mut self, line: &str) {
        self.prompt.line = line.to_owned();
        self.submit();
    }

    /// 「新しいクロール」の欄に `form` を書いたのと同じ事をする（確かめを頼む時も決める）。
    pub fn fill(&mut self, form: Form) {
        self.form = form;
        self.sync_check();
    }

    /// 「新しいクロール」の欄の、今の中身。
    pub fn form(&self) -> &Form {
        &self.form
    }

    /// アーカイブの一覧の絞りの欄に `draft` を書いて、「絞る」を押したのと同じ事をする。
    pub fn filter(&mut self, draft: Conditions) {
        self.shelf.draft = draft;
        self.apply_filter();
    }

    /// 「新しいクロール」の「クロールを始める」を押したのと同じ事をする。
    pub fn press_start(&mut self) {
        self.submit_form();
    }

    /// コマンドの行を読んで、行う。
    ///
    /// クロールを始める要求は、**答えを待つ間は、送らない**（行も打てない）。鍵は、同じ本文を送り直す時だけ、前の
    /// 控えの鍵を使う（[`command::key_for`]）。
    fn submit(&mut self) {
        if self.prompt.busy {
            return;
        }
        let lang = self.lang;
        match command::parse(&self.prompt.line) {
            Err(Mistake::Empty) => {}
            Err(mistake) => self.say(Tone::Bad, text::mistake(lang, &mistake)),
            Ok(Command::Help) => {
                self.prompt.line.clear();
                self.say(Tone::Plain, text::usage(lang).to_owned());
            }
            Ok(Command::Crawl(start)) => self.send(&start),
        }
    }

    /// 表の「新しいクロール」の「クロールを始める」を押した: 欄を読んで、要求を送る。
    fn submit_form(&mut self) {
        if self.prompt.busy {
            return;
        }
        // 一覧を読めていないのに、このクロール専用の script を書いている時は、始めない（既定の capture scripts が、
        // 黙って外れる）。サインインしていない時の訳は、送る所が言う。
        if matches!(self.session, Session::In(_)) && self.run_unread() {
            self.say(Tone::Bad, text::run_unread(self.lang).to_owned());
            return;
        }
        match self.start_of_form() {
            Ok(start) => self.send(&start),
            Err(mistake) => self.say(Tone::Bad, text::form_mistake(self.lang, &mistake)),
        }
    }

    /// クロールを始める要求を送る（コマンドの行と、「新しいクロール」の欄が、同じ道を通る）。
    ///
    /// 鍵は、本文が前に送った物（届いたか分からないまま残した控え）と同じなら、同じ鍵を使う（2 本目を始めない）。
    fn send(&mut self, start: &Start) {
        let lang = self.lang;
        if !matches!(self.session, Session::In(_)) {
            let sample = self.session == Session::Off;
            self.say(Tone::Warn, text::start_signed_out(lang, sample).to_owned());
            return;
        }
        if self.can_submit == Some(false) {
            self.say(Tone::Bad, text::start_not_allowed(lang).to_owned());
            return;
        }
        let Some(seed) = &self.key_seed else {
            self.say(Tone::Bad, text::start_no_key(lang).to_owned());
            return;
        };
        let body = start.body();
        // 上限を越えた本文は、送らない（server の門が、413 で断る大きさ）。
        if let Some(limit) = self.write_limit.filter(|limit| body.len() > *limit) {
            self.say(Tone::Bad, text::start_too_large(lang, body.len(), limit));
            return;
        }
        let made = &mut self.keys_made;
        let held = command::key_for(self.held.take(), &body, || {
            *made += 1;
            format!("{seed}-{made}")
        });
        self.effects.push(Effect::Start {
            body,
            key: held.key.clone(),
        });
        self.held = Some(held);
        self.prompt.busy = true;
        self.say(Tone::Plain, text::start_sending(lang).to_owned());
    }

    /// 「新しいクロール」の欄と、確かめの様子を合わせる（欄が替わったら、少し待ってから確かめ直す）。
    fn sync_check(&mut self) {
        // 確かめるのは、サインインしている時だけ（作り物のデータの時は、訊く先が無い）。
        let target = self
            .form
            .check_target()
            .filter(|_| matches!(self.session, Session::In(_)));
        if target == self.check_for {
            return;
        }
        (self.check, self.check_due) = match &target {
            None => (Check::None, None),
            Some(target) if target.len() > MAX_CHECK_TARGET => (Check::TooLong(target.len()), None),
            Some(_) => (Check::Asking, Some(self.now + CHECK_DELAY)),
        };
        self.check_for = target;
    }

    /// クロールを始める要求の答えを受ける。
    ///
    /// - 始めた（2xx）: 行を空にし、始めたクロールを、見るクロールにして、一覧をすぐ訊き直す。
    /// - 走っているクロールが在る（409）・断り（ほかの 4xx）: 訳を出す。確かな答えなので、控えを捨てる。
    /// - 届かない・5xx: 届いたか分からない。控えを残す（同じ行でもう 1 度 Enter を押せば、同じ鍵で送り直し、capture-ledger
    ///   は、2 本目を始めない）。
    fn started(&mut self, result: Result<String, Refusal>) {
        self.prompt.busy = false;
        // 行を、また打てるようにする。
        self.prompt.refocus = true;
        let lang = self.lang;
        let (status, body) = match result {
            Ok(body) => (Some(202), body),
            Err(Refusal::Status { status, body }) => (Some(status), body),
            Err(Refusal::Unreachable) => (None, String::new()),
        };
        if !command::keeps_key(status) {
            self.held = None;
        }
        let short = |id: &Option<String>| {
            id.as_deref()
                .map(|id| id.chars().take(8).collect::<String>())
        };
        // 始まった・断られた（届いたか分からない時も）を、音でも言う。始まった時は、始めたクロールの画面へ移る事が
        // 在る: その時の、場面の替えの音は、鳴らさない（出来事ごとに 1 度）。
        self.chime(match status {
            Some(200..=299) => Sound::Started,
            _ => Sound::Refused,
        });
        self.hush_switch = true;
        match status {
            Some(200..=299) => {
                let id = ledger::crawl_id(&body);
                self.say(Tone::Ok, text::start_done(lang, short(&id).as_deref()));
                self.prompt.line.clear();
                if let Some(id) = id {
                    // 始めたクロールを、見るクロールにする。URL にも書く（id が URL に書ける形の時。履歴は増やさない）。
                    self.data.follow(id.clone());
                    if is_id(&id) && self.screen == Some(Screen::Start) {
                        // 「新しいクロール」から始めた: 起点の欄を空にして、始めたクロールの画面へ移る（履歴を増やす）。
                        self.form.seeds.clear();
                        self.go(Screen::Crawl(id));
                    } else if is_id(&id)
                        && matches!(self.screen, Some(Screen::Crawls | Screen::Crawl(_)))
                    {
                        let screen = Screen::Crawl(id);
                        self.path = screen.path();
                        self.effects
                            .push(Effect::Url(format!("{}{}", self.path, self.query())));
                        self.screen = Some(screen);
                    }
                }
                // 一覧を、間を待たずに訊き直す。
                self.crawls_asked = None;
            }
            Some(409) => {
                let id = ledger::crawl_id(&body);
                self.say(Tone::Warn, text::start_busy(lang, short(&id).as_deref()));
            }
            Some(401) if ledger::asks_login(&body) => {
                // サインインへ移る（2 度目からは、移らない）。どちらでも、行の上の「送っている」を、訳に替える。
                self.say(Tone::Bad, text::trouble(lang, &Trouble::SignedOut));
                self.sign_in_again();
            }
            Some(status) if status >= 500 => {
                self.say(Tone::Bad, text::start_unsure(lang, Some(status)));
            }
            Some(status) => {
                let said = ledger::error_text(&body);
                self.say(
                    Tone::Bad,
                    text::start_refused(lang, status, said.as_deref()),
                );
            }
            None => self.say(Tone::Bad, text::start_unsure(lang, None)),
        }
    }

    /// コマンドの行の上に、知らせを出す。
    fn say(&mut self, tone: Tone, said: String) {
        self.prompt.said = Some((tone, said));
    }

    /// 時を進める。`now` は、起きてからの秒。訊き直す時が来ていれば、頼みを積む。
    ///
    /// 答えは、次に何かを訊く時までの秒（描き直しを、その時に頼むため）。待つ時が無い時（サインインしていない・
    /// サインインへ移る所・答えを待っているだけ）は、無い。答えが届けば、外の層が描き直しを頼み、また時が進む。
    pub fn tick(&mut self, now: f64) -> Option<f64> {
        self.now = now;
        if self.sent_to_sign_in {
            return None;
        }
        match self.session {
            Session::In(_) => {}
            // サインインの設定が無い: server には訊かない。後から足した画面だけが、作り物の答えを読む。
            Session::Off => {
                // 作り物の答えは、間を置いて読み直さない。検証は、頼まない（`ask_archives` が、画面で見分ける）。
                self.ask_archives();
                let _ = self.ask_screens();
                return None;
            }
            Session::Checking | Session::Unknown => return None,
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
        // アーカイブの一覧の頭は、クロールの一覧と同じ間で読み直す（答えを待つ間・読み直すと決まっている間は、数えない）。
        let shelf_due = (self.screen == Some(Screen::Archives)
            && self.shelf.waiting.is_none()
            && !self.shelf.stale)
            .then_some(self.shelf.asked_at + crawls_pace);
        if shelf_due.is_some_and(|due| due <= now) {
            self.shelf.stale = true;
        }
        self.ask_archives();
        let screens_due = self.ask_screens();
        let mut next: Option<f64> = None;
        let mut wait_until =
            |due: f64| next = Some(next.map_or(due - now, |next| next.min(due - now)));
        if let Some(due) = screens_due.filter(|due| *due > now) {
            wait_until(due);
        }
        if let Some(due) = shelf_due.filter(|due| *due > now) {
            wait_until(due);
        }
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
        match self.opened_due() {
            Some(due) if due > now => wait_until(due),
            Some(_) => self.ask_opened(),
            None => {}
        }
        match self.check_due {
            Some(due) if due > now => wait_until(due),
            Some(_) => {
                self.check_due = None;
                if let Some(target) = self.check_for.clone() {
                    self.effects.push(Effect::Ask(Ask::Check(target)));
                }
            }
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
        // リンクの構成を描くのは、卓と空間だけ（表を見ている間は、訊かない）。
        if self.shown_view() == View::Table {
            return None;
        }
        let crawl = self.data.watched().filter(|_| self.data.live)?;
        if !is_id(&crawl.key) {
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
        let here = format!("{}{}", self.path, self.query());
        // 戻り先は、決めた長さまで（server が、長い戻り先を捨てて、入口へ戻す）。越える時は、画面に固有の条件（検索の
        // 長い語など）を落として、同じ画面へ戻す（見せ方と、動きの設定は、残す）。
        let here = if here.len() > MAX_BACK {
            format!("{}{}", self.path, self.query_with(false))
        } else {
            here
        };
        // path そのものが長い画面（URL を path に持つ、URL の履歴）は、それでも越える。その時は、その画面を開いた元の
        // 画面（変化の一覧）へ戻す。
        let here = match &self.screen {
            Some(screen) if here.len() > MAX_BACK => {
                format!("{}{}", screen.shorter().path(), self.query_with(false))
            }
            _ => here,
        };
        self.effects
            .push(Effect::Go(format!("/login?back={}", percent(&here))));
    }

    /// 積んだ頼みを、取り出す。
    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    /// 今の画面の名（画面の様子の欄 `screen` の値）。
    fn screen_name(&self) -> &'static str {
        match &self.screen {
            Some(Screen::Crawls) => "crawls",
            Some(Screen::Crawl(_)) => "crawl",
            Some(Screen::Start) => "start",
            Some(Screen::Archives) => "archives",
            Some(Screen::Archive(_)) => "archive",
            Some(Screen::Check { .. }) => "check",
            Some(Screen::Search) => "search",
            Some(Screen::Exemptions(_)) => "exemptions",
            Some(Screen::Schedules) => "schedules",
            Some(Screen::Links { .. }) => "links",
            Some(Screen::Changes { crawl: None, .. }) => "changes",
            Some(Screen::Changes { .. }) => "change",
            Some(Screen::History { .. }) => "history",
            Some(Screen::Scripts(_)) => "scripts",
            Some(Screen::Wacz { .. }) => "wacz",
            Some(Screen::Trace { .. }) => "trace",
            None => "lost",
        }
    }

    /// 移りを見分ける、今の場面（見せ方と、画面の名。クロールの一覧と 1 つ・変化の一覧と 1 回は、同じ場面）。
    fn scene(&self) -> (View, &'static str) {
        let screen = match self.screen_name() {
            "crawl" => "crawls",
            "change" => "changes",
            name => name,
        };
        (self.shown_view(), screen)
    }

    /// 画面の様子（`<body>` の `data-` に書く。ブラウザの試験が読む）。
    pub fn status(&self) -> BTreeMap<&'static str, String> {
        let screen = self.screen_name();
        let session = match self.session {
            Session::Checking => "checking",
            Session::Off => "off",
            Session::In(_) => "in",
            Session::Unknown => "unknown",
        };
        BTreeMap::from([
            ("screen", screen.to_owned()),
            ("view", self.shown_view().name().to_owned()),
            ("session", session.to_owned()),
            (
                "data",
                if self.data.live { "live" } else { "sample" }.to_owned(),
            ),
            ("crawls", self.data.crawls.len().to_string()),
            ("pages", self.data.pages.len().to_string()),
            ("cross", self.data.cross.len().to_string()),
            (
                "watched",
                self.data
                    .watched()
                    .map(|crawl| crawl.id.clone())
                    .unwrap_or_default(),
            ),
            ("events", self.feed.len().to_string()),
            ("rows", self.opened.rows.len().to_string()),
            ("turn", self.opened.turn.to_string()),
            (
                "start",
                if self.prompt.busy { "sending" } else { "idle" }.to_owned(),
            ),
            ("archives", self.shelf.rows.len().to_string()),
            // アーカイブ 1 つの画面: 再生の確かめの印と、描けている絵の数・開けなかった絵の数。
            (
                "replay",
                self.screens
                    .compared
                    .shown()
                    .map_or("", |detail| detail.mark.name())
                    .to_owned(),
            ),
            ("pictures", self.screens.compared.counts().0.to_string()),
            ("picturesBad", self.screens.compared.counts().1.to_string()),
            (
                "motion",
                if self.motion() { "on" } else { "off" }.to_owned(),
            ),
            ("sound", if self.sound() { "on" } else { "off" }.to_owned()),
            // 上の帯: 並べたタブの数・「その他」に入れた数・最後のタブから右の端までの幅（重なると負）。
            ("tabs", self.bar.shown.to_string()),
            ("tabsMore", self.bar.more.to_string()),
            (
                "tabsMoreOn",
                if self.bar.more_on { "on" } else { "off" }.to_owned(),
            ),
            (
                "tabsGap",
                self.bar
                    .gap
                    .map(|gap| format!("{gap:.0}"))
                    .unwrap_or_default(),
            ),
            // 効果: 灯っている物の数（ページとクロール）と、脈を打つ物が在るか。
            (
                "lit",
                (self.lit_pages.count(self.now) + self.lit_crawls.count(self.now)).to_string(),
            ),
            (
                "pulse",
                if self.pulsing() { "on" } else { "off" }.to_owned(),
            ),
            // 効果: 移り（場面が替わった時の線）が走っているかと、選びの効果が出ている物（クロールか、ページ）。
            (
                "sweep",
                if self.swept.is_some() { "on" } else { "off" }.to_owned(),
            ),
            // 起動の演出の様子。
            (
                "boot",
                match self.boot {
                    Boot::Idle => "idle",
                    Boot::Pending => "pending",
                    Boot::Running(_) => "running",
                    Boot::Done => "done",
                }
                .to_owned(),
            ),
            (
                "chosen",
                match &self.chosen {
                    Some((Chosen::Crawl(_), _)) => "crawl",
                    Some((Chosen::Page(_), _)) => "page",
                    None => "",
                }
                .to_owned(),
            ),
            // 空間のカメラ: 縦の軸の回りの角・見下ろす角・寄り（枠に収まる離れに掛ける数）。
            (
                "camera",
                format!(
                    "{:.2} {:.2} {:.2}",
                    self.space.yaw, self.space.pitch, self.space.zoom
                ),
            ),
            ("picked", self.space.picked.clone().unwrap_or_default()),
            (
                "validation",
                match &self.checking {
                    checking if checking.waiting || checking.stale => "asking",
                    checking if checking.said.is_some() => "failed",
                    checking if checking.report.is_some() => "report",
                    _ => "none",
                }
                .to_owned(),
            ),
            (
                "search",
                match &self.screens.search.reading {
                    reading if reading.busy() => "asking".to_owned(),
                    reading if reading.said.is_some() => "failed".to_owned(),
                    reading => reading
                        .got
                        .as_ref()
                        .map_or_else(|| "none".to_owned(), |found| found.hits.len().to_string()),
                },
            ),
            (
                "exemptions",
                match &self.screens.exemptions.list {
                    reading if reading.busy() => "asking".to_owned(),
                    reading if reading.said.is_some() => "failed".to_owned(),
                    reading => reading
                        .got
                        .as_ref()
                        .map_or_else(|| "none".to_owned(), |rows| rows.len().to_string()),
                },
            ),
            (
                "schedules",
                match &self.screens.schedules.list {
                    reading if reading.got.is_none() && reading.busy() => "asking".to_owned(),
                    reading if reading.said.is_some() => "failed".to_owned(),
                    reading => reading
                        .got
                        .as_ref()
                        .map_or_else(|| "none".to_owned(), |rows| rows.len().to_string()),
                },
            ),
            (
                "changes",
                match &self.screens.changes.list {
                    reading if reading.got.is_none() && reading.busy() => "asking".to_owned(),
                    reading if reading.said.is_some() => "failed".to_owned(),
                    reading => reading
                        .got
                        .as_ref()
                        .map_or_else(|| "none".to_owned(), |runs| runs.len().to_string()),
                },
            ),
            (
                "change",
                match &self.screens.changes.detail {
                    reading if reading.busy() => "asking".to_owned(),
                    reading if reading.said.is_some() => "failed".to_owned(),
                    reading => reading.got.as_ref().map_or_else(
                        || "none".to_owned(),
                        |detail| detail.pages.len().to_string(),
                    ),
                },
            ),
            (
                "scripts",
                match &self.screens.scripts.latest {
                    reading if reading.got.is_none() && reading.busy() => "asking".to_owned(),
                    reading if reading.said.is_some() => "failed".to_owned(),
                    reading => reading
                        .got
                        .as_ref()
                        .map_or_else(|| "none".to_owned(), |list| list.len().to_string()),
                },
            ),
            (
                "script",
                match &self.screens.scripts.doc {
                    reading if reading.busy() => "asking".to_owned(),
                    reading if reading.said.is_some() => "failed".to_owned(),
                    reading => reading.got.as_ref().map_or_else(
                        || "none".to_owned(),
                        |doc| {
                            capture_deck_core::reading::lines(&doc.source)
                                .len()
                                .to_string()
                        },
                    ),
                },
            ),
            // クロールの詳細の「規則と robots.txt」: 読めた判断の、束の数。
            (
                "decided",
                match &self.screens.decided.decided {
                    reading if reading.got.is_none() && reading.busy() => "asking".to_owned(),
                    reading if reading.said.is_some() => "failed".to_owned(),
                    reading => reading.got.as_ref().map_or_else(
                        || "none".to_owned(),
                        |decided| decided.decisions.len().to_string(),
                    ),
                },
            ),
            // 新しいクロールの、走らせるものの欄: 読めた capture scripts の数と、書きかけの確かめの様子（`数/様子`）。
            ("run", {
                let pane = &self.screens.run;
                let list = match &pane.catalogue {
                    reading if reading.got.is_none() && reading.busy() => "asking".to_owned(),
                    reading if reading.said.is_some() => "failed".to_owned(),
                    reading => reading
                        .got
                        .as_ref()
                        .map_or_else(|| "none".to_owned(), |list| list.len().to_string()),
                };
                let check = if pane.checking() {
                    "checking"
                } else if pane.check_said.is_some() {
                    "failed"
                } else {
                    "idle"
                };
                format!("{list}/{check}")
            }),
            // 書きかけの確かめが答えた、宣言の名（`,` で並べる）。
            (
                "run-declared",
                self.screens
                    .run
                    .checked
                    .params
                    .iter()
                    .map(|param| param.name.as_str())
                    .collect::<Vec<_>>()
                    .join(","),
            ),
            // 経緯: 読めた答えの、ログの行の数と、要求の行の数（`ログ/要求`）。
            (
                "trace",
                match &self.screens.trace.answer {
                    reading if reading.got.is_none() && reading.busy() => "asking".to_owned(),
                    reading if reading.said.is_some() => "failed".to_owned(),
                    reading => reading.got.as_ref().map_or_else(
                        || "none".to_owned(),
                        |answer| {
                            format!(
                                "{}/{}",
                                answer.log.as_ref().map_or(0, Vec::len),
                                answer.trace.as_ref().map_or(0, |trace| trace.lines.len())
                            )
                        },
                    ),
                },
            ),
            // WACZ の中身: 報告（中のファイルの数）と、読めた中身（行か、レコードの数）。
            (
                "wacz",
                match &self.screens.wacz {
                    wacz if wacz.asking() => "asking".to_owned(),
                    wacz if wacz.report_said.is_some() => "failed".to_owned(),
                    wacz => wacz.report.as_ref().map_or_else(
                        || "none".to_owned(),
                        |report| report.entries.len().to_string(),
                    ),
                },
            ),
            (
                "wacz-rows",
                match &self.screens.wacz {
                    wacz if wacz.lines.busy() || wacz.records.busy() => "asking".to_owned(),
                    wacz if wacz.lines.said.is_some() || wacz.records.said.is_some() => {
                        "failed".to_owned()
                    }
                    wacz => match (&wacz.lines.got, &wacz.records.got) {
                        (Some(lines), _) => lines.lines.len().to_string(),
                        (_, Some(records)) => records.records.len().to_string(),
                        _ => "none".to_owned(),
                    },
                },
            ),
            (
                "history",
                match &self.screens.history {
                    screen if screen.list.busy() => "asking".to_owned(),
                    screen if screen.list.said.is_some() => "failed".to_owned(),
                    screen if screen.loaded => screen.rows.len().to_string(),
                    _ => "none".to_owned(),
                },
            ),
            (
                "compared",
                match &self.screens.history.compared {
                    reading if reading.busy() => "asking".to_owned(),
                    reading if reading.said.is_some() => "failed".to_owned(),
                    reading => reading
                        .got
                        .as_ref()
                        .map_or_else(|| "none".to_owned(), |compared| compared.page.state.clone()),
                },
            ),
            (
                "links",
                match &self.screens.links.list {
                    reading if reading.got.is_none() && reading.busy() => "asking".to_owned(),
                    reading if reading.said.is_some() => "failed".to_owned(),
                    reading => reading.got.as_ref().map_or_else(
                        || "none".to_owned(),
                        |structure| structure.pages.len().to_string(),
                    ),
                },
            ),
            (
                "check",
                match &self.check {
                    Check::None => "none",
                    Check::Asking => "asking",
                    Check::TooLong(_) => "too-long",
                    Check::Failed(_) => "failed",
                    Check::Read(read) if read.ok => "ok",
                    Check::Read(_) => "bad",
                }
                .to_owned(),
            ),
        ])
    }

    /// 描く。時も進める（訊き直す時が来たら、頼みを積み、次の時に描き直しを頼む）。
    pub fn ui(&mut self, ui: &mut Ui) {
        let now = ui.input(|input| input.time);
        let asks = self.tick(now);
        // 起動の演出: 押すか、キーを打ったら、すぐ終える。押しは、演出の層が受け止めて、下の画面へは渡さない
        // （[`views::boot`]。覆われて見えないボタンを、押させない）。キーは、下へも届く。
        if matches!(self.boot, Boot::Running(_))
            && ui.input(|input| {
                input.pointer.any_pressed()
                    || input
                        .events
                        .iter()
                        .any(|event| matches!(event, egui::Event::Key { pressed: true, .. }))
            })
        {
            self.boot = Boot::Done;
        }
        let booting = self.boot_through(now);
        // 見せ方か、画面が替わった: 移りを始める（初めの描きと、動きを切っている時は、始めない）。
        let scene = self.scene();
        // 答えが画面を移した回は、替えの音を鳴らさない（印は、この回だけ効く）。
        let hushed = std::mem::take(&mut self.hush_switch);
        if self.scene != Some(scene) {
            if self.scene.is_some() {
                if self.motion() {
                    self.swept = Some(now);
                }
                if !hushed {
                    self.chime(Sound::Switch);
                }
            }
            self.scene = Some(scene);
        }
        // 次に描く時: 訊き直す時と、効果が動く時の、早い方。
        let waits = [asks, self.effect_wait(now), booting.map(|_| 0.0)];
        if let Some(wait) = waits.into_iter().flatten().reduce(f64::min) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(wait));
        }
        let view = self.shown_view();
        if self.styled != Some(view) {
            theme::apply(ui.ctx(), view);
            self.styled = Some(view);
            // この回の `ui` は、替える前の見た目を持って作られている。今の回から新しい見た目で描き、
            // 次の回も描かせる（描き直しを頼まないと、入力が来るまで前の色の絵が残る）。
            ui.set_style(ui.ctx().global_style());
            ui.ctx().request_repaint();
        }
        let palette = theme::of(view);
        let mut chosen = view;
        let mut toggled = false;
        let mut sounded = false;
        let motion = self.motion();
        // 表のタブ（表の時だけ、上の帯に並べる）。
        let tabs = match (&self.screen, view) {
            (Some(screen), View::Table) => views::table::tabs(self.lang, screen, &self.screens),
            _ => Vec::new(),
        };
        let mut tab_go = None;
        Panel::top("bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                // 帯の右の端（描く前に控える。中身が溢れると、横並びの枠は中身に合わせて広がる）。
                let edge = ui.max_rect().max.x;
                ui.label(RichText::new(text::BRAND).color(palette.accent).strong());
                ui.separator();
                for each in View::ALL {
                    let name = text::view_name(self.lang, each);
                    let about = text::view_about(self.lang, each);
                    let button = ui.selectable_label(each == view, name);
                    if button.on_hover_text(about).clicked() {
                        chosen = each;
                    }
                }
                // タブ: 右の端の組に残す幅を引いた幅に、前から並べ、並べきれない物は「その他」に入れる。
                let (mut shown, mut more, mut more_on, mut last) = (0, 0, false, None);
                if !tabs.is_empty() {
                    ui.separator();
                    let spacing = ui.spacing().item_spacing.x;
                    let padding = ui.spacing().button_padding.x * 2.0;
                    let width = |ui: &Ui, label: &str| {
                        egui::WidgetText::from(label)
                            .into_galley(
                                ui,
                                Some(egui::TextWrapMode::Extend),
                                f32::INFINITY,
                                egui::TextStyle::Button,
                            )
                            .size()
                            .x
                            + padding
                    };
                    let measured: Vec<_> = tabs
                        .iter()
                        .map(|tab| core_tabs::Tab {
                            width: width(ui, &tab.name),
                            marked: tab.marked,
                            on: tab.on,
                        })
                        .collect();
                    let room = ui.available_width() - self.bar.right - spacing;
                    let more_width = core_tabs::More {
                        plain: width(ui, text::tab_more(self.lang, false)),
                        marked: width(ui, text::tab_more(self.lang, true)),
                    };
                    let fit = core_tabs::fit(&measured, room, spacing, more_width);
                    for tab in &tabs[..fit.shown] {
                        let response = ui.selectable_label(tab.on, tab.name.as_str());
                        if response.clicked() && self.screen.as_ref() != Some(&tab.target) {
                            tab_go = Some(tab.target.clone());
                        }
                        last = Some(response.rect.max.x);
                    }
                    if fit.more {
                        let button =
                            egui::Button::selectable(fit.on, text::tab_more(self.lang, fit.marked));
                        let (response, _) = egui::containers::menu::MenuButton::from_button(button)
                            .ui(ui, |ui| {
                                for tab in &tabs[fit.shown..] {
                                    if ui.selectable_label(tab.on, tab.name.as_str()).clicked() {
                                        if self.screen.as_ref() != Some(&tab.target) {
                                            tab_go = Some(tab.target.clone());
                                        }
                                        ui.close();
                                    }
                                }
                            });
                        last = Some(response.rect.max.x);
                    }
                    (shown, more, more_on) = (fit.shown, tabs.len() - fit.shown, fit.on);
                }
                // 右の端の組: 前の回に描いた幅だけを残して、右へ寄せる。
                let space = ui.available_width() - self.bar.right;
                if space > 0.0 {
                    ui.add_space(space);
                }
                let right = ui
                    .horizontal(|ui| {
                        // server に訊けなかった訳。
                        if let Some(trouble) = self.troubles.first() {
                            ui.label(
                                RichText::new(text::trouble(self.lang, trouble)).color(palette.bad),
                            );
                            ui.separator();
                        }
                        // 動きを出すかの切り替え（灯っていれば、出している）。
                        let switch = ui.selectable_label(motion, text::motion(self.lang));
                        if switch
                            .on_hover_text(text::motion_about(self.lang))
                            .clicked()
                        {
                            toggled = true;
                        }
                        // 音を鳴らすかの切り替え（灯っていれば、鳴らす）。
                        let switch = ui.selectable_label(self.sound(), text::sound(self.lang));
                        if switch.on_hover_text(text::sound_about(self.lang)).clicked() {
                            sounded = true;
                        }
                        ui.separator();
                        let licenses = RichText::new(text::licenses(self.lang))
                            .color(palette.mute)
                            .small();
                        if let Session::In(who) = &self.session {
                            // サインインしている人の名の選び: 組・画面に入っている第三者のソフトウェアの許しの文の
                            // 一覧への link・サインアウト。
                            let (mut open, mut leave) = (false, false);
                            let label = format!("{} ▾", who.user);
                            egui::containers::menu::MenuButton::new(label).ui(ui, |ui| {
                                if !who.groups.is_empty() {
                                    let groups = who.groups.join(", ");
                                    ui.label(RichText::new(groups).color(palette.mute).small());
                                }
                                if ui.link(licenses).clicked() {
                                    open = true;
                                    ui.close();
                                }
                                if ui.link(text::sign_out(self.lang)).clicked() {
                                    leave = true;
                                    ui.close();
                                }
                            });
                            if open {
                                self.effects.push(Effect::Open(LICENSES.to_owned()));
                            }
                            if leave {
                                self.effects.push(Effect::Go("/logout".to_owned()));
                            }
                        } else if ui.link(licenses).clicked() {
                            // 画面に入っている第三者のソフトウェアの許しの文の一覧への link。
                            self.effects.push(Effect::Open(LICENSES.to_owned()));
                        }
                    })
                    .response
                    .rect;
                if (right.width() - self.bar.right).abs() > 0.5 {
                    self.bar.right = right.width();
                    ui.ctx().request_discard("上の帯の右の端の幅が替わった");
                }
                self.bar.shown = shown;
                self.bar.more = more;
                self.bar.more_on = more_on;
                // 間は、右の端の組が帯の右の端に寄った時の左の端から測る（タブが溢れると、egui は組を右へ押し出して
                // 帯の外で切るので、描いた組の左の端からでは、負に成らない）。egui は、最後の物の後ろに間を足してから
                // 組を置くので、その間も引く（0 以上なら、組は帯に収まる）。
                let home = edge - right.width();
                let spacing = ui.spacing().item_spacing.x;
                self.bar.gap = last.map(|last| home - (last + spacing));
            });
        });
        if toggled {
            self.toggle_motion();
            ui.ctx().request_repaint();
        }
        if sounded {
            self.toggle_sound();
            ui.ctx().request_repaint();
        }
        let motion = self.motion();
        // 表の行・卓の列で押して選んだクロールの番号と、コマンドの行で Enter を押したか、表の中の link で選んだ画面
        // （上の帯のタブで選んだ画面は、`tab_go`）。
        let mut pressed = None;
        let mut entered = false;
        let mut wanted = None;
        let mut log_trouble = false;
        let mut more = false;
        let mut again = false;
        let mut start = false;
        // アーカイブの一覧で押した物（絞る・条件を消す・読み直す・続きを読む）と、絵を開くアーカイブ。
        let mut shelved = (false, false, false, false);
        let mut shot = None;
        let mut pack = None;
        let mut put_back = None;
        let mut put_back_answer = None;
        // 検証の画面で押した物（検証し直す・新しいタブで開く link）。
        let mut recheck = false;
        let mut link = None;
        // 灯っている物は、描く間だけ、殻から取り出して渡す（描く所は、殻の、ほかの欄を書き替える）。描いた後に、戻す。
        // **描く間は、灯さない**（灯すのは、答えを受ける [`App::tell`] だけで、答えは、描く回の外で届く）: 描く間に
        // 灯した物は、戻す時に、捨てられる。描く間に答えを受ける道を足す時は、ここを直す。
        let lit = (
            std::mem::take(&mut self.lit_pages),
            std::mem::take(&mut self.lit_crawls),
            self.chosen.take(),
        );
        let fx = Fx {
            now,
            motion,
            pages: &lit.0,
            crawls: &lit.1,
            chosen: lit.2.as_ref(),
        };
        // 空間で、人が、点を押して選んだページ（選びの効果）と、二度押しで、選びを戻したか。
        let (mut picked_page, mut restored) = (None, false);
        let central = CentralPanel::default().show(ui, |ui| match &self.screen {
            Some(screen) => match view {
                View::Table => {
                    // 開いているクロールが、見ているクロールの時だけ、読めた物を渡す。
                    let watched = self.data.watched().map(|crawl| crawl.key.as_str());
                    let opened = &self.opened;
                    let back_busy = self.screens.run.putting_back();
                    let pane = if watched == Some(opened.crawl.as_str()) {
                        CrawlPane {
                            detail: opened.detail.as_ref(),
                            rows: &opened.rows,
                            more: opened.next.is_some(),
                            loading: opened.waiting_rows,
                            gave_up: opened.patience.gave_up(),
                            now_ms: self.wall_ms,
                            back_busy,
                            back_said: self.back_said.as_deref(),
                            // 置き換えるかの問いは、訊いたクロールを開いている時だけ、出す。
                            back_ask: self
                                .back_ask
                                .as_ref()
                                .filter(|ask| ask.crawl == opened.crawl)
                                .map(|ask| (ask.name.as_str(), ask.lines)),
                        }
                    } else {
                        CrawlPane {
                            now_ms: self.wall_ms,
                            ..CrawlPane::default()
                        }
                    };
                    let unread = matches!(self.session, Session::In(_)) && self.run_unread();
                    // 欄の下の 1 行（送る本文の大きさ）は、「新しいクロール」を出す時だけ、数える。
                    let size = (self.screen == Some(Screen::Start)).then(|| self.start_size());
                    let starting = StartPane {
                        form: &mut self.form,
                        check: &self.check,
                        busy: self.prompt.busy,
                        allowed: self.can_submit,
                        said: self.prompt.said.as_ref(),
                        size,
                        limit: self.write_limit,
                        unread,
                    };
                    // 検証を頼むのは、サインインしている時だけ（作り物のデータに、検証の画面の報告は無い）。
                    let live = matches!(self.session, Session::In(_));
                    let sample = (!live).then(|| text::check_sample(self.lang));
                    let viewer = self.can_submit == Some(false);
                    let shelf = &mut self.shelf;
                    let asking = shelf.stale || shelf.waiting.is_some();
                    let listing = ArchivesPane {
                        // 始められない人には、条件を掛けていない（URL に在っても、送っていない）。
                        filtered: shelf.conds.any() && !viewer,
                        ignored: shelf.conds.any() && viewer,
                        draft: &mut shelf.draft,
                        rows: &shelf.rows,
                        more: shelf.next.is_some(),
                        // 「読んでいる」と出すのは、初めて読む時だけ（間を置いた読み直しのたびには、出さない）。
                        loading: live && asking && shelf.rows.is_empty(),
                        more_busy: shelf.want_more || matches!(shelf.waiting, Some((_, true))),
                        said: shelf.said.as_deref(),
                        fidelity: self.screens.fidelity.shown(),
                        viewer,
                        offset: self.calendar.offset,
                    };
                    let viewing = &self.viewing;
                    let one = ArchivePane {
                        archive: viewing.archive.as_ref(),
                        loading: live && (viewing.stale || viewing.waiting),
                        said: viewing.said.as_deref(),
                        offset: self.calendar.offset,
                    };
                    let checking = &self.checking;
                    let validation = CheckPane {
                        report: checking.report.as_ref(),
                        asking: live && (checking.stale || checking.waiting),
                        said: checking.said.as_deref().or(sample),
                    };
                    let panes = Panes {
                        crawl: pane,
                        start: starting,
                        archives: listing,
                        archive: one,
                        check: validation,
                        screens: &mut self.screens,
                        source: match self.session {
                            Session::In(_) => Source::Live,
                            Session::Off => Source::Sample,
                            Session::Checking | Session::Unknown => Source::Unknown,
                        },
                        offset: self.calendar.offset,
                        fx,
                    };
                    let acts =
                        views::table::show(ui, self.lang, palette, &self.data, screen, panes);
                    pressed = acts.chosen;
                    wanted = acts.go;
                    log_trouble = acts.log_trouble;
                    more = acts.more;
                    again = acts.again;
                    start = acts.start;
                    shelved = (acts.filter, acts.clear, acts.reload, acts.more_archives);
                    shot = acts.shot;
                    pack = acts.pack;
                    put_back = acts.put_back;
                    put_back_answer = acts.put_back_answer;
                    recheck = acts.recheck;
                    link = acts.open;
                }
                View::Deck => {
                    let acts = views::deck::show(
                        ui,
                        self.lang,
                        palette,
                        &self.data,
                        &self.feed,
                        &mut self.prompt,
                        &fx,
                    );
                    pressed = acts.chosen;
                    entered = acts.entered;
                }
                View::Space => {
                    let state = &mut self.space;
                    let acts = views::space::show(ui, self.lang, palette, &self.data, state, &fx);
                    pressed = acts.chosen;
                    (picked_page, restored) = (acts.picked, acts.restored);
                    // 「表で開く」: 同じクロールのまま、見せ方を表に替える（上の帯で、表を選んだのと同じ）。
                    if acts.table {
                        chosen = View::Table;
                    }
                    // 「リンクの構成で開く」: 選んだページを、リンクの構成の画面で開く。
                    if let Some(page) = acts.links
                        && let Some(crawl) = self.data.watched().filter(|crawl| is_id(&crawl.key))
                    {
                        wanted = Some(Screen::Links {
                            crawl: crawl.key.clone(),
                            page: Some(page),
                        });
                    }
                }
            },
            None => {
                ui.label(text::lost(self.lang));
            }
        });
        (self.lit_pages, self.lit_crawls, self.chosen) = lit;
        // 移り: 描いた物の上を、光の線が 1 度走る。
        if let Some(through) = self
            .swept
            .and_then(|since| effect::through(since, effect::SWEEP_SECONDS, now))
        {
            views::sweep(ui.ctx(), central.response.rect, palette, through);
        }
        // 起動の演出は、いちばん上に描く。
        if let Some(through) = booting {
            views::boot(ui.ctx(), self.lang, through);
        }
        // 二度押し（カメラを戻す）は、選びを替えない決め: 1 度目の押しで出した、選びの効果を、消す。
        if restored && matches!(self.chosen, Some((Chosen::Page(_), _))) {
            self.chosen = None;
        }
        if let Some(page) = picked_page {
            self.chime(Sound::Choose);
            if motion {
                self.chosen = Some((Chosen::Page(page), now));
                ui.ctx().request_repaint();
            }
        }
        if entered {
            self.submit();
            // 送らなかった時（読めない命令・使い方）は、続けて打てるように、行へ戻す。送った時は、答えを受けてから戻す
            // （待つ間に、行が字を受けない）。
            self.prompt.refocus = !self.prompt.busy;
            ui.ctx().request_repaint();
        }
        if let Some(index) = pressed {
            // 見るクロールを替える。本物なら、次の回の時計が、そのクロールのページを訊く。選んだクロールを、URL にも書く
            // （履歴は増やさない。id が URL に書ける形の時だけ）。
            self.data.choose(index);
            // 選びの効果（選んだクロールの枠が、広がりながら消える）。
            if let Some(crawl) = self.data.watched().filter(|_| motion) {
                self.chosen = Some((Chosen::Crawl(crawl.key.clone()), now));
            }
            self.chime(Sound::Choose);
            // id が URL に書ける形でない時は、クロールの一覧の URL に戻す（前に選んだクロールの URL を残さない）。
            let screen = match self.data.watched() {
                Some(crawl) if is_id(&crawl.key) => Screen::Crawl(crawl.key.clone()),
                _ => Screen::Crawls,
            };
            self.path = screen.path();
            self.effects
                .push(Effect::Url(format!("{}{}", self.path, self.query())));
            self.screen = Some(screen);
            ui.ctx().request_repaint();
        }
        if more {
            self.more_rows();
        }
        if again && !self.opened.waiting_rows {
            self.opened.patience = Patience::default();
            self.ask_opened();
        }
        if start {
            self.submit_form();
            ui.ctx().request_repaint();
        }
        let (filter, clear, reload, more_archives) = shelved;
        if clear {
            self.shelf.draft = Conditions::default();
        }
        if filter || clear {
            self.apply_filter();
        }
        if reload {
            self.shelf.stale = true;
        }
        if more_archives {
            self.shelf.want_more = true;
        }
        if filter || clear || reload || more_archives {
            ui.ctx().request_repaint();
        }
        // 包んだ WACZ は、新しいタブで開いて、落とす（行き先は、view が、id とバージョンの形を見て組んだ物）。
        if let Some(target) = pack {
            self.effects.push(Effect::Open(target));
        }
        // このクロール専用の script を、欄に戻す（TypeScript を読んでから、「新しいクロール」へ移る）。
        if let Some((crawl, name, hidden)) = put_back {
            self.put_back(&crawl, &name, hidden);
            ui.ctx().request_repaint();
        }
        if let Some(replace) = put_back_answer {
            self.answer_put_back(replace);
            ui.ctx().request_repaint();
        }
        if let Some(id) = shot {
            self.effects.push(Effect::Open(format!(
                "/api/archives/{id}/screenshots/after-load"
            )));
        }
        if recheck && !self.checking.waiting {
            self.checking.stale = true;
            ui.ctx().request_repaint();
        }
        // 報告の中の URL は、http・https の物だけを開く（読む所でも絞っている）。
        if let Some(url) = link.filter(|url| check::is_web(url)) {
            self.effects.push(Effect::Open(url));
        }
        if self.screen == Some(Screen::Start) {
            // 欄が替わっていたら、確かめを頼む時を決める（次の回の時計が、その時に訊く）。
            let before = self.check_due;
            self.sync_check();
            if self.check_due != before {
                ui.ctx().request_repaint();
            }
            // このクロール専用の script の欄も、同じ（書きかけの確かめを頼む時を決めて、次の回の時計に、待たせる）。
            if self.sync_run_check() {
                ui.ctx().request_repaint();
            }
        }
        // 後から足した画面で、人がした事（次の回の時計が、訊く）。
        if self.act_screens() {
            ui.ctx().request_repaint();
        }
        // 上の帯のタブで選んだ画面（表の中の link で選んだ物が在れば、そちら）。
        let wanted = wanted.or(tab_go);
        if let Some(screen) = wanted {
            self.go(screen);
            // ページの表の、ログの数から移った時は、経緯の画面のログを、気を付ける行と、誤りの行だけに絞る。
            if log_trouble && matches!(self.screen, Some(Screen::Trace { .. })) {
                self.screens.trace.log_trouble = true;
            }
            ui.ctx().request_repaint();
        }
        if chosen != view {
            self.view = chosen;
            // 表だけが持つ画面から、卓・空間を選んだら、クロールの一覧へ移る（その見せ方が持つ画面）。
            let leaves = self.screen.as_ref().is_some_and(Screen::table_only);
            if leaves {
                self.go(Screen::Crawls);
            } else {
                self.effects
                    .push(Effect::Url(format!("{}{}", self.path, self.query())));
            }
            // 色の組が替わるので、すぐ描き直す。
            ui.ctx().request_repaint();
        }
    }
}

/// URL の `?…` の `sample=<数>`（作り物のページの数）。無い・数でなければ `None`。
fn sample_size(search: &str) -> Option<usize> {
    number_in(search, "sample=")
}

/// URL の `?…` の、`name`（`sample=` など）で始まる初めの対の数。無い・数でなければ `None`。
fn number_in(search: &str, name: &str) -> Option<usize> {
    search
        .trim_start_matches('?')
        .split('&')
        .find_map(|pair| pair.strip_prefix(name))
        .and_then(|size| size.parse().ok())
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
