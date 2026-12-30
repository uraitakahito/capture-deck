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

/// コマンドの行の使い方。
pub fn usage(lang: Lang) -> &'static str {
    t(
        lang,
        "使い方: crawl <URL>… [--depth 0〜10] [--pages 1〜10000]（--depth 0 は、このページだけ。書かない数は、capture-ledger の既定）",
        "Usage: crawl <URL>… [--depth 0-10] [--pages 1-10000] (--depth 0 captures only that page; numbers you omit use capture-ledger's defaults)",
    )
}

/// コマンドの行を読めなかった訳。
pub fn mistake(lang: Lang, mistake: &capture_deck_core::command::Mistake) -> String {
    use capture_deck_core::command::Mistake;
    match (lang, mistake) {
        (_, Mistake::Empty) => String::new(),
        (Lang::Ja, Mistake::Unknown(word)) => format!("知らない命令: {word}（help で使い方）"),
        (Lang::En, Mistake::Unknown(word)) => format!("Unknown command: {word} (help for usage)"),
        (Lang::Ja, Mistake::NoUrl) => "起点の URL が無い: crawl <URL>".to_owned(),
        (Lang::En, Mistake::NoUrl) => "No seed URL: crawl <URL>".to_owned(),
        (Lang::Ja, Mistake::BadUrl(word)) => {
            format!("起点は http:// か https:// で始まる URL で書く: {word}")
        }
        (Lang::En, Mistake::BadUrl(word)) => {
            format!("A seed must be a URL starting with http:// or https://: {word}")
        }
        (Lang::Ja, Mistake::TooManySeeds) => "起点が多すぎる".to_owned(),
        (Lang::En, Mistake::TooManySeeds) => "Too many seeds".to_owned(),
        (Lang::Ja, Mistake::BadFlag(word)) => format!("知らない旗: {word}（--depth・--pages）"),
        (Lang::En, Mistake::BadFlag(word)) => format!("Unknown flag: {word} (--depth, --pages)"),
        (Lang::Ja, Mistake::BadNumber { flag, value }) => {
            format!(
                "{flag} の数が、範囲の外か、数でない: 「{value}」（--depth は 0〜10、--pages は 1〜10000）"
            )
        }
        (Lang::En, Mistake::BadNumber { flag, value }) => {
            format!(
                "{flag} needs a number in range, got \"{value}\" (--depth 0-10, --pages 1-10000)"
            )
        }
        (Lang::Ja, Mistake::Twice(flag)) => format!("{flag} を 2 度書いている"),
        (Lang::En, Mistake::Twice(flag)) => format!("{flag} is given twice"),
    }
}

/// 始められない: サインインしていない。`sample` は、server にサインインの設定が無い時（作り物のデータを見ている）。
/// 違えば、誰として見ているかを、まだ確かめている・確かめられなかった。
pub fn start_signed_out(lang: Lang, sample: bool) -> &'static str {
    if sample {
        t(
            lang,
            "サインインしていないので、始められない（見えているのは、作り物のデータ）",
            "Cannot start: not signed in (this is sample data)",
        )
    } else {
        t(
            lang,
            "サインインを確かめられていないので、始められない",
            "Cannot start: the sign-in is not confirmed",
        )
    }
}

/// 始められない: この人には、始める権限が無い。
pub fn start_not_allowed(lang: Lang) -> &'static str {
    t(
        lang,
        "このアカウントは、クロールを始められない（組織の権限が無い）",
        "This account cannot start crawls (no permission in the organization)",
    )
}

/// 始められない: 鍵を作れない（ブラウザが、乱数を出せなかった）。
pub fn start_no_key(lang: Lang) -> &'static str {
    t(
        lang,
        "鍵を作れないので、始められない（ブラウザが、乱数を出せない）",
        "Cannot start: no key (the browser could not produce random numbers)",
    )
}

/// 始める要求を、送っている。
pub fn start_sending(lang: Lang) -> &'static str {
    t(
        lang,
        "クロールを始める要求を、送っている…",
        "Sending the request to start a crawl…",
    )
}

/// 始めた。`id` は、始めたクロールの短い id。
pub fn start_done(lang: Lang, id: Option<&str>) -> String {
    match (lang, id) {
        (Lang::Ja, Some(id)) => format!("クロール {id} を始めた"),
        (Lang::Ja, None) => "クロールを始めた".to_owned(),
        (Lang::En, Some(id)) => format!("Started crawl {id}"),
        (Lang::En, None) => "Started a crawl".to_owned(),
    }
}

/// 始めなかった: ほかのクロールが走っている（capture-ledger は、起点に依らず、1 度に 1 本だけ走らせる）。`id` は、
/// 走っているクロールの短い id。
pub fn start_busy(lang: Lang, id: Option<&str>) -> String {
    match (lang, id) {
        (Lang::Ja, Some(id)) => {
            format!("始めなかった: 別のクロール {id} が走っている（走るのは 1 本ずつ）")
        }
        (Lang::Ja, None) => {
            "始めなかった: 別のクロールが走っている（走るのは 1 本ずつ）".to_owned()
        }
        (Lang::En, Some(id)) => {
            format!("Not started: crawl {id} is running (one crawl runs at a time)")
        }
        (Lang::En, None) => {
            "Not started: another crawl is running (one crawl runs at a time)".to_owned()
        }
    }
}

/// 届いたか分からない（届かない・5xx）。同じ行で送り直せば、同じ鍵で送る。
pub fn start_unsure(lang: Lang, status: Option<u16>) -> String {
    let what = match (lang, status) {
        (Lang::Ja, Some(status)) => format!("server が {status} で答えた"),
        (Lang::Ja, None) => "server に届かない".to_owned(),
        (Lang::En, Some(status)) => format!("the server answered {status}"),
        (Lang::En, None) => "cannot reach the server".to_owned(),
    };
    match lang {
        Lang::Ja => format!(
            "始まったか分からない（{what}）。このまま Enter で送り直せる（同じ鍵で送るので、二重には始まらない）"
        ),
        Lang::En => format!(
            "Not sure it started ({what}). Press Enter to send again (same key, so it cannot start twice)"
        ),
    }
}

/// 断られた。`said` は、capture-ledger の言った訳。
pub fn start_refused(lang: Lang, status: u16, said: Option<&str>) -> String {
    match (lang, said) {
        (Lang::Ja, Some(said)) => format!("始めなかった（{status}）: {said}"),
        (Lang::Ja, None) => format!("始めなかった（{status}）"),
        (Lang::En, Some(said)) => format!("Not started ({status}): {said}"),
        (Lang::En, None) => format!("Not started ({status})"),
    }
}

/// 表のタブ: クロール。
pub fn tab_crawls(lang: Lang) -> &'static str {
    t(lang, "クロール", "Crawls")
}

/// 表のタブ: 新しいクロール。
pub fn tab_start(lang: Lang) -> &'static str {
    t(lang, "新しいクロール", "New crawl")
}

/// 表のタブ: アーカイブ。
pub fn tab_archives(lang: Lang) -> &'static str {
    t(lang, "アーカイブ", "Archives")
}

/// 表のタブ: 検索。
pub fn tab_search(lang: Lang) -> &'static str {
    t(lang, "検索", "Search")
}

/// 検索: 訊いている。
pub fn search_asking(lang: Lang, words: &str) -> String {
    let words: String = words.chars().take(80).collect();
    match lang {
        Lang::Ja => format!("「{words}」を探している…"),
        Lang::En => format!("Searching for \"{words}\"…"),
    }
}

/// 検索: 当たりが無い。
pub fn search_none(lang: Lang, words: &str) -> String {
    let words: String = words.chars().take(80).collect();
    match lang {
        Lang::Ja => format!("「{words}」に当たる物は無い"),
        Lang::En => format!("Nothing matches \"{words}\""),
    }
}

/// 検索: 当たりの数（見てよい当たりの数）。
pub fn search_found(lang: Lang, words: &str, total: usize) -> String {
    let words: String = words.chars().take(80).collect();
    match lang {
        Lang::Ja => format!("「{words}」の当たり: {total} 件"),
        Lang::En => format!("{total} hits for \"{words}\""),
    }
}

/// 検索: 語が長すぎて、訊けない。
pub fn search_too_long(lang: Lang) -> &'static str {
    t(
        lang,
        "語が長すぎて、訊けない",
        "The words are too long to send",
    )
}

/// 検索: 検索の索引が答えない（503）。`said` は、capture-ledger の言う文。
pub fn search_unavailable(lang: Lang, said: Option<&str>) -> String {
    let said = said.map(|said| format!(" — {said}")).unwrap_or_default();
    match lang {
        Lang::Ja => format!("検索の索引が、答えない{said}"),
        Lang::En => format!("The search index is not answering{said}"),
    }
}

/// 検索: capture-ledger に、検索の道が無い（404）。
pub fn search_no_route(lang: Lang, said: Option<&str>) -> String {
    let said = said.map(|said| format!(" — {said}")).unwrap_or_default();
    match lang {
        Lang::Ja => format!("この capture-ledger には、検索が無い{said}"),
        Lang::En => format!("This capture-ledger has no search{said}"),
    }
}

/// 検索: 本文を、索引に入れなかった訳。
pub fn search_withheld(lang: Lang, reason: &str) -> String {
    let reason: String = reason.chars().take(80).collect();
    match lang {
        Lang::Ja => format!("本文は、索引に入れていない（{reason}）"),
        Lang::En => format!("The text is not indexed ({reason})"),
    }
}

/// 検索: 取り込んだ URL（答えに在る時だけ）と、撮った時刻。
pub fn search_source(lang: Lang, source: Option<&str>, at: &str) -> String {
    match (lang, source) {
        (Lang::Ja, Some(source)) => format!("取り込んだ URL: {source} ・ 撮った時刻: {at}"),
        (Lang::En, Some(source)) => format!("Captured from {source} at {at}"),
        (Lang::Ja, None) => format!("撮った時刻: {at}"),
        (Lang::En, None) => format!("Captured at {at}"),
    }
}

/// 表のタブ: robots.txt の例外。
pub fn tab_exemptions(lang: Lang) -> &'static str {
    t(lang, "例外", "Exemptions")
}

/// 例外: 行の状態の字（字で言い分ける。色は、添えるだけ）。知らない状態は、届いた字のまま。
pub fn exemption_state(lang: Lang, state: &capture_deck_core::exemptions::State) -> String {
    use capture_deck_core::exemptions::State;
    match state {
        State::Active => t(lang, "効いている", "active").to_owned(),
        State::Expired => t(lang, "期限切れ", "expired").to_owned(),
        State::Revoked => t(lang, "取り消し済み", "revoked").to_owned(),
        State::Other(other) => other.chars().take(40).collect(),
    }
}

/// 例外: 範囲の字。知らない値は、届いた字のまま。
pub fn exemption_scope(lang: Lang, scope: &str) -> String {
    match scope {
        "seeds" => t(lang, "起点だけ", "seeds only").to_owned(),
        "links" => t(lang, "辿ったリンクも", "followed links too").to_owned(),
        other => other.chars().take(40).collect(),
    }
}

/// 例外: 当たるクロールの字。知らない値は、届いた字のまま。
pub fn exemption_applies(lang: Lang, applies_to: &str) -> String {
    match applies_to {
        "all" => t(lang, "すべて", "all").to_owned(),
        "human" => t(lang, "人が始めた物だけ", "started by a person only").to_owned(),
        other => other.chars().take(40).collect(),
    }
}

/// 例外: 取り消した時刻と人（状態の字に寄せた時に出す）。
pub fn exemption_revoked(lang: Lang, at: &str, by: &str) -> String {
    match lang {
        Lang::Ja => format!("取り消し済み（{at}・{by}）"),
        Lang::En => format!("Revoked ({at}, {by})"),
    }
}

/// 例外: capture-ledger が、権限を決められなかった訳。
pub fn exemptions_undecided(
    lang: Lang,
    undecided: capture_deck_core::exemptions::Undecided,
) -> &'static str {
    use capture_deck_core::exemptions::Undecided;
    match undecided {
        Undecided::Unavailable => t(
            lang,
            "権限のサービスに届かない（権限を確かめられない）",
            "Cannot reach the authorization service (permissions unknown)",
        ),
        Undecided::Overloaded => t(
            lang,
            "権限のサービスが混んでいる（権限を確かめられない。少し待って、開き直す）",
            "The authorization service is overloaded (permissions unknown; reopen in a moment)",
        ),
        Undecided::Unconfigured => t(
            lang,
            "権限のサービスが設定されていない（権限を確かめられない）",
            "The authorization service is not configured (permissions unknown)",
        ),
    }
}

/// 例外: 画面の上の 1 行（見られない・決められない・読めない）。`said` は、名乗りの答えを読めなかった訳。
pub fn exemptions_note(
    lang: Lang,
    note: capture_deck_core::exemptions::Note,
    said: Option<&str>,
) -> String {
    use capture_deck_core::exemptions::Note;
    match (lang, note) {
        (_, Note::Undecided(undecided)) => exemptions_undecided(lang, undecided).to_owned(),
        (Lang::Ja, Note::Denied) => "この画面を見る権限が無い（組織の管理者に頼む）".to_owned(),
        (Lang::En, Note::Denied) => {
            "You may not view this screen (ask an organization admin)".to_owned()
        }
        (Lang::Ja, Note::MeFailed) => {
            format!(
                "権限を確かめられない（{}）",
                said.unwrap_or("訳は、分からない")
            )
        }
        (Lang::En, Note::MeFailed) => {
            format!(
                "Cannot check permissions ({})",
                said.unwrap_or("no reason given")
            )
        }
    }
}

/// 例外: capture-ledger が断った訳。道の無い capture-ledger・権限を決められなかった時は、そう言う。ほかは、状態の番号と、
/// capture-ledger の言う文。
pub fn exemptions_refused(lang: Lang, status: u16, body: &str) -> String {
    use capture_deck_core::exemptions::no_route;
    if no_route(status, body) {
        return t(
            lang,
            "この capture-ledger は、robots.txt の例外を返さない",
            "This capture-ledger does not serve robots.txt exemptions",
        )
        .to_owned();
    }
    refused_plain(lang, status, body)
}

/// 断りの訳: 権限を決められなかった時は、そう言う。ほかは、状態の番号と、capture-ledger の言う文（道の無い 404 かは、
/// 見ない。名乗りの答えの断りに使う）。
pub fn refused_plain(lang: Lang, status: u16, body: &str) -> String {
    use capture_deck_core::exemptions::Undecided;
    if let Some(undecided) = Undecided::of_refusal(body) {
        return exemptions_undecided(lang, undecided).to_owned();
    }
    match capture_deck_core::ledger::error_text(body) {
        Some(said) => format!("{status} — {said}"),
        None => trouble(lang, &Trouble::Status(status)),
    }
}

/// 書く頼み: 作り物のデータでは、送らない。
pub fn write_sample(lang: Lang) -> &'static str {
    t(
        lang,
        "作り物のデータでは、送らない（サインインの設定が無い）",
        "Not sent: this is sample data (sign-in is not configured)",
    )
}

/// 書く頼み: server の様子（サインインしているか）が、まだ分からない・訊けなかったので、送らない。
pub fn write_unknown(lang: Lang) -> &'static str {
    t(
        lang,
        "server の様子が分からないので、送らない",
        "Not sent: the server's state is not known yet",
    )
}

/// 例外 `number` の取り消しを、送らなかった: 確かめの窓を開いた後に、権限か、行の様子が変わった。
pub fn revoke_no_longer(lang: Lang, number: &str) -> String {
    match lang {
        Lang::Ja => format!(
            "例外 #{number} は、もう取り消せない（権限か、行の様子が変わった）ので、送らない"
        ),
        Lang::En => format!(
            "Not sent: exemption #{number} can no longer be revoked (your access or its state changed)"
        ),
    }
}

/// 書く頼み: 届いたか、分からない（届かない・server の側の誤り）。`said` は、断りの訳。
pub fn write_unsure(lang: Lang, said: &str) -> String {
    match lang {
        Lang::Ja => {
            format!("{said}。届いたか、分からない。一覧を読み直したので、確かめてから、送り直す")
        }
        Lang::En => format!(
            "{said}. It may or may not have arrived; the list was reloaded, so check it before sending again"
        ),
    }
}

/// 例外: 行を名指す字（`例外 #7`）。
pub fn exemption_ref(lang: Lang, number: &str) -> String {
    let number: String = number.chars().take(20).collect();
    match lang {
        Lang::Ja => format!("例外 #{number}"),
        Lang::En => format!("exemption #{number}"),
    }
}

/// 例外: 登録できた。
pub fn exemption_registered(lang: Lang, number: Option<&str>) -> String {
    match (lang, number) {
        (Lang::Ja, Some(number)) => format!("登録した（{}）", exemption_ref(lang, number)),
        (Lang::En, Some(number)) => format!("Registered ({})", exemption_ref(lang, number)),
        (Lang::Ja, None) => "登録した".to_owned(),
        (Lang::En, None) => "Registered".to_owned(),
    }
}

/// 例外: 取り消せた。
pub fn exemption_revoke_done(lang: Lang) -> &'static str {
    t(
        lang,
        "取り消した。次に送る段から効く",
        "Revoked. It takes effect from the next level sent",
    )
}

/// 例外: 取り消しの確かめの文。
pub fn exemption_revoke_ask(
    lang: Lang,
    number: &str,
    org: &str,
    host: &str,
    pattern: &str,
) -> String {
    match lang {
        Lang::Ja => format!(
            "例外 #{number}（組織 {org}・{host} {pattern}）を取り消す。取り消しは、次に送る段から効く（もう送った段には効かない）。取り消した行は、元に戻せない。"
        ),
        Lang::En => format!(
            "Revoke exemption #{number} (organization {org}, {host} {pattern}). It takes effect from the next level sent (not for levels already sent). A revoked row cannot be restored."
        ),
    }
}

/// 例外: URL が名指した番号が、一覧に無い。
pub fn exemption_missing(lang: Lang, number: &str) -> String {
    match lang {
        Lang::Ja => format!("例外 #{number} は、一覧に無い（無い番号か、見られない組織の行）"),
        Lang::En => format!(
            "Exemption #{number} is not listed (no such number, or a row of an organization you cannot view)"
        ),
    }
}

/// 辿り方の型の名。
pub fn preset(lang: Lang, preset: capture_deck_core::command::Preset) -> &'static str {
    use capture_deck_core::command::Preset;
    match preset {
        Preset::Host => t(lang, "同じホストを辿る", "Follow the same host"),
        Preset::Site => t(lang, "同じサイトを辿る", "Follow the same site"),
        Preset::SiteAndOneHop => t(
            lang,
            "同じサイトを辿り、外へは 1 歩だけ撮る",
            "Follow the same site, capture one hop outside",
        ),
        Preset::Any => t(lang, "すべて辿る", "Follow everything"),
    }
}

/// 欄を読めなかった訳。
pub fn form_mistake(lang: Lang, mistake: &capture_deck_core::command::FormMistake) -> String {
    use capture_deck_core::command::FormMistake;
    match (lang, mistake) {
        (Lang::Ja, FormMistake::NoSeeds) => "起点の URL を、1 つ以上書く".to_owned(),
        (Lang::En, FormMistake::NoSeeds) => "Write at least one seed URL".to_owned(),
        (Lang::Ja, FormMistake::BadDepth(value)) => {
            format!("最大の深さは、0〜10 の数で書く: 「{value}」")
        }
        (Lang::En, FormMistake::BadDepth(value)) => {
            format!("Max depth must be a number from 0 to 10: \"{value}\"")
        }
        (Lang::Ja, FormMistake::BadPages(value)) => {
            format!("最大のページ数は、1〜10000 の数で書く: 「{value}」")
        }
        (Lang::En, FormMistake::BadPages(value)) => {
            format!("Max pages must be a number from 1 to 10000: \"{value}\"")
        }
    }
}

/// 確かめ: 行き先が長すぎて、訊けない。
pub fn check_too_long(lang: Lang, length: usize) -> String {
    match lang {
        Lang::Ja => format!(
            "起点が多すぎて、確かめられない（{length} 字。上限は 8192 字）。始める事はできる"
        ),
        Lang::En => format!(
            "Too many seeds to check ({length} characters, the limit is 8192). You can still start"
        ),
    }
}

/// 確かめ: 訊けなかった。
pub fn check_failed(lang: Lang, said: &str) -> String {
    match lang {
        Lang::Ja => format!("起点と規則を、確かめられなかった（{said}）。始める事はできる"),
        Lang::En => format!("Could not check the seeds and rules ({said}). You can still start"),
    }
}

/// 確かめ: 読めない起点。
pub fn check_unreadable(lang: Lang, url: &str) -> String {
    match lang {
        Lang::Ja => format!("URL として読めない: {url}"),
        Lang::En => format!("Not a readable URL: {url}"),
    }
}

/// 確かめ: 辿る規則に当たらない起点。
pub fn check_unfollowed(lang: Lang, url: &str) -> String {
    match lang {
        Lang::Ja => format!("起点が、辿る規則に当たらない: {url}"),
        Lang::En => format!("The seed does not match a follow rule: {url}"),
    }
}

/// 確かめ: 通る。`sites` は、起点のサイト。
pub fn check_ok(lang: Lang, sites: &[String]) -> String {
    let sites = sites.join(", ");
    match (lang, sites.is_empty()) {
        (Lang::Ja, true) => "起点と規則は、通る".to_owned(),
        (Lang::Ja, false) => format!("起点と規則は、通る（サイト: {sites}）"),
        (Lang::En, true) => "The seeds and rules are fine".to_owned(),
        (Lang::En, false) => format!("The seeds and rules are fine (sites: {sites})"),
    }
}

/// 確かめ: このままでは、断られる。
pub fn check_bad(lang: Lang) -> &'static str {
    t(
        lang,
        "このままでは、capture-ledger が断る",
        "capture-ledger will refuse this as it is",
    )
}

/// 検証の結論: 検証器が古い。
pub fn verdict_stale(lang: Lang) -> &'static str {
    t(lang, "検証器が古い", "The validator is too old")
}

/// 検証器が古い時の、訳。
pub fn verdict_stale_how(lang: Lang, version: &str) -> String {
    match lang {
        Lang::Ja => format!(
            "この検証器（wacz-validator {version}）の報告には、rule ごとの結果が無い（v0.52.0 から載る）"
        ),
        Lang::En => format!(
            "This validator (wacz-validator {version}) reports no per-rule results (available from v0.52.0)"
        ),
    }
}

/// 検証の結論: 落ちた rule が在る。
pub fn verdict_failed(lang: Lang, count: usize) -> String {
    match lang {
        Lang::Ja => format!("落ちた rule {count}"),
        Lang::En => format!("{count} failed rules"),
    }
}

/// 検証の結論: 警告の rule が在る。
pub fn verdict_warned(lang: Lang, count: usize) -> String {
    match lang {
        Lang::Ja => format!("警告の rule {count}"),
        Lang::En => format!("{count} rules with warnings"),
    }
}

/// 検証の帯: rule の全部の数。
pub fn rules_total(lang: Lang, count: usize) -> String {
    match lang {
        Lang::Ja => format!("rule {count} 本"),
        Lang::En => format!("{count} rules"),
    }
}

/// 検証: 走らせなかった rule の束の題。
pub fn not_run_title(lang: Lang, count: usize, profile: &str) -> String {
    match lang {
        Lang::Ja => format!("見なかった rule（{count} 本・profile {profile}）"),
        Lang::En => format!("Rules not run ({count}, profile {profile})"),
    }
}

/// 検証: この profile では見ない rule。
pub fn not_run_excluded(lang: Lang, profile: &str) -> String {
    match lang {
        Lang::Ja => format!("profile {profile} では見ない"),
        Lang::En => format!("Not part of profile {profile}"),
    }
}

/// 検証: 版の条件の外なので見なかった rule。
pub fn not_run_version(lang: Lang, range: &str) -> String {
    match lang {
        Lang::Ja => format!("版の条件 {range} の外なので、見なかった"),
        Lang::En => format!("Not run: outside the version range {range}"),
    }
}

/// 検証: 中のファイルの束の題。
pub fn entries_title(lang: Lang, count: usize, flagged: usize) -> String {
    match lang {
        Lang::Ja => format!("中のファイル（{count} 本・うち印 {flagged}）"),
        Lang::En => format!("Files inside ({count}, {flagged} flagged)"),
    }
}

/// 検証を頼めなかった訳（server の言った事を添える）。
pub fn check_refused(lang: Lang, status: u16, said: Option<&str>) -> String {
    match (lang, said) {
        (Lang::Ja, Some(said)) => format!("検証できなかった（{status}）: {said}"),
        (Lang::Ja, None) => format!("検証できなかった（server が {status} で答えた）"),
        (Lang::En, Some(said)) => format!("Could not validate ({status}): {said}"),
        (Lang::En, None) => format!("Could not validate (the server answered {status})"),
    }
}

/// アーカイブの画面: サインインしていない（作り物のデータ）。
pub fn archives_sample(lang: Lang) -> &'static str {
    t(
        lang,
        "アーカイブと検証は、サインインして、capture-ledger から読む（作り物のデータには無い）",
        "Archives and validation need signing in (the sample data has none)",
    )
}

/// アーカイブの絞り: 日の欄を読めない。
pub fn filter_bad_day(lang: Lang, day: &str) -> String {
    let day: String = day.chars().take(20).collect();
    match lang {
        Lang::Ja => format!("日は、YYYY-MM-DD の形で、暦に在る日を書く: 「{day}」"),
        Lang::En => format!("Write a real calendar day as YYYY-MM-DD: \"{day}\""),
    }
}

/// アーカイブの絞り: URL の字が長すぎる。
pub fn filter_long_url(lang: Lang) -> &'static str {
    t(
        lang,
        "URL に含む字は、2048 字まで",
        "The URL filter can be up to 2048 characters",
    )
}

/// 木に無い辺（もう在るページへのリンク）の数。破線で描く辺の数で、親子の間のリンク（子から親へ戻るリンクなど。
/// 木の線と重なる）は、入れていない。だから、capture-ledger の答えの数より、少ない事が在る。
pub fn cross_count(lang: Lang, count: usize, truncated: bool) -> String {
    match (lang, truncated) {
        (Lang::Ja, false) => format!("木に無い辺 {count}（破線。親子の間は除く）"),
        (Lang::Ja, true) => {
            format!("木に無い辺 {count} より多い（破線。親子の間は除く・上限で切れている）")
        }
        (Lang::En, false) => format!("{count} cross links (dashed; parent-child excluded)"),
        (Lang::En, true) => {
            format!("more than {count} cross links (dashed; parent-child excluded, truncated)")
        }
    }
}

/// 空間で選んだページの、置かれた所（深さ・起点からの歩数・子の数）。
pub fn page_place(lang: Lang, depth: u8, steps: usize, children: usize) -> String {
    match lang {
        Lang::Ja => format!("深さ {depth} · 起点から {steps} 歩 · 子 {children}"),
        Lang::En => format!("depth {depth} · {steps} steps from the seed · {children} children"),
    }
}

/// 上の帯の、動きを出すかの切り替えの名。
pub fn motion(lang: Lang) -> &'static str {
    t(lang, "動き", "Motion")
}

/// 動きの切り替えの説明。
pub fn motion_about(lang: Lang) -> &'static str {
    t(
        lang,
        "空間の自動の回りと、卓の掃く線を出す（切ると、変わった時だけ描き直す）",
        "Show the auto-rotation and the sweep line (when off, redraw only on changes)",
    )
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
