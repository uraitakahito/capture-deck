//! 画面の字（日本語と英語）。字が少ないので、表に直に持つ。
use capture_deck_core::fidelity::{self, Fidelity, Picture, Status};
use capture_deck_core::number::to_fixed;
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

/// 見せ方の名（切り替えに出す）。code の注と試験の名では、`Deck` を「卓」、`Space` を「空間」と呼ぶ。
pub fn view_name(lang: Lang, view: View) -> &'static str {
    match (lang, view) {
        (Lang::Ja, View::Table) => "表",
        (Lang::Ja, View::Deck) => "ダッシュボード",
        (Lang::Ja, View::Space) => "3D",
        (Lang::En, View::Table) => "Table",
        (Lang::En, View::Deck) => "Deck",
        (Lang::En, View::Space) => "Space",
    }
}

/// 見せ方の説明（切り替えの hover と、骨の画面の見出しに出す）。
pub fn view_about(lang: Lang, view: View) -> &'static str {
    match (lang, view) {
        (Lang::Ja, View::Table) => "タブと表で見る",
        (Lang::Ja, View::Deck) => "1 つのクロールを、計器で見守る",
        (Lang::Ja, View::Space) => "リンクの構成を、3D で眺める",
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
        "使い方: crawl <URL>… [--depth 0〜10] [--pages 1〜10000] [--follow|--capture|--skip <当てる物>]… [--user-agent \"<字>\"]（--depth 0 は、このページだけ。規則は、書いた順に当てる。書かない物は、capture-ledger の既定）",
        "Usage: crawl <URL>… [--depth 0-10] [--pages 1-10000] [--follow|--capture|--skip <pattern>]… [--user-agent \"<text>\"] (--depth 0 captures only that page; rules apply in the order written; what you omit uses capture-ledger's defaults)",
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
        (Lang::Ja, Mistake::BadFlag(word)) => format!(
            "知らないオプション: {word}（--depth・--pages・--follow・--capture・--skip・--user-agent）"
        ),
        (Lang::En, Mistake::BadFlag(word)) => format!(
            "Unknown flag: {word} (--depth, --pages, --follow, --capture, --skip, --user-agent)"
        ),
        (Lang::Ja, Mistake::NoValue(flag)) => format!("{flag} の後ろに、字が無い"),
        (Lang::En, Mistake::NoValue(flag)) => format!("{flag} needs a value"),
        (Lang::Ja, Mistake::OpenQuote) => "\" が、閉じていない".to_owned(),
        (Lang::En, Mistake::OpenQuote) => "A \" is not closed".to_owned(),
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
        (Lang::Ja, None) => "server に届かない（か、答えが来ない）".to_owned(),
        (Lang::En, Some(status)) => format!("the server answered {status}"),
        (Lang::En, None) => "cannot reach the server (or no answer came)".to_owned(),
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

/// 上の帯の「その他」（並べきれないタブを入れる選び）。`marked` なら、中に数の付いたタブが在る印（●）を付ける。
pub fn tab_more(lang: Lang, marked: bool) -> &'static str {
    match (lang, marked) {
        (Lang::Ja, false) => "その他 ▾",
        (Lang::Ja, true) => "その他 ● ▾",
        (Lang::En, false) => "More ▾",
        (Lang::En, true) => "More ● ▾",
    }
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

/// 表のタブ: 定期実行。`trouble` は、定期実行の帯に出ている予定の数（0 なら、数を付けない）。
pub fn tab_schedules(lang: Lang, trouble: usize) -> String {
    let name = t(lang, "定期実行", "Schedules");
    if trouble == 0 {
        name.to_owned()
    } else {
        format!("{name} ({trouble})")
    }
}

/// 長さの字（分・時間・日の、どれか 1 つ）。
pub fn span(lang: Lang, span: capture_deck_core::schedules::Span) -> String {
    use capture_deck_core::schedules::Span;
    match (lang, span) {
        (Lang::Ja, Span::Minutes(n)) => format!("{n} 分"),
        (Lang::Ja, Span::Hours(n)) => format!("{n} 時間"),
        (Lang::Ja, Span::Days(n)) => format!("{n} 日"),
        (Lang::En, Span::Minutes(n)) => format!("{n} min"),
        (Lang::En, Span::Hours(n)) => format!("{n} h"),
        (Lang::En, Span::Days(n)) => format!("{n} d"),
    }
}

/// cron の式の字。よく使う形は、言葉にする。ほかの形は、式のまま。
pub fn cron(lang: Lang, cron: &str) -> String {
    use capture_deck_core::schedules::Cron;
    const WEEKDAYS_JA: [&str; 7] = ["日曜", "月曜", "火曜", "水曜", "木曜", "金曜", "土曜"];
    const WEEKDAYS_EN: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    match (lang, Cron::read(cron)) {
        (Lang::Ja, Cron::Daily(hour, minute)) => format!("毎日 {hour:02}:{minute:02}"),
        (Lang::En, Cron::Daily(hour, minute)) => format!("Daily {hour:02}:{minute:02}"),
        (Lang::Ja, Cron::Weekly(day, hour, minute)) => {
            format!(
                "毎週{} {hour:02}:{minute:02}",
                WEEKDAYS_JA[usize::from(day)]
            )
        }
        (Lang::En, Cron::Weekly(day, hour, minute)) => {
            format!(
                "Weekly {} {hour:02}:{minute:02}",
                WEEKDAYS_EN[usize::from(day)]
            )
        }
        (_, Cron::Raw(raw)) => raw,
    }
}

/// 予定の状態の字。`now_ms` は、今の時刻（分かれば、走ったまま・遅れの長さを言う）。
pub fn schedule_health(
    lang: Lang,
    schedule: &capture_deck_core::schedules::Schedule,
    now_ms: Option<i64>,
) -> String {
    use capture_deck_core::schedules::Health;
    let ja = lang == Lang::Ja;
    match schedule.health {
        Health::Paused => t(lang, "止めている", "Paused").to_owned(),
        Health::Stuck => match now_ms.map(|now| span(lang, schedule.stuck_for(now))) {
            Some(span) if ja => format!("回が {span}、走ったまま"),
            Some(span) => format!("A run has been going for {span}"),
            None => t(lang, "回が、走ったまま", "A run is still going").to_owned(),
        },
        Health::Overdue => match now_ms.map(|now| span(lang, schedule.late_by(now))) {
            Some(span) if ja => format!("次の回が {span}、遅れている"),
            Some(span) => format!("The next run is {span} late"),
            None => t(lang, "次の回が、遅れている", "The next run is late").to_owned(),
        },
        Health::Failing => t(lang, "直近の回が、失敗した", "The latest run failed").to_owned(),
        Health::Blocked if schedule.blocked_by.is_some() => t(
            lang,
            "順番待ち（走っているクロールの後に始まる）",
            "Waiting (starts after the running crawl)",
        )
        .to_owned(),
        Health::Blocked => t(
            lang,
            "順番待ち（静かな時間の後に始まる）",
            "Waiting (starts after the quiet time)",
        )
        .to_owned(),
        Health::Ok => t(lang, "予定どおり", "On schedule").to_owned(),
    }
}

/// 定期実行の帯の文: 予定 1 つぶん（走ったまま・遅れている・直近の回が失敗）。失敗の理由は、capture-ledger の字のまま添える。
pub fn schedule_band(
    lang: Lang,
    schedule: &capture_deck_core::schedules::Schedule,
    now_ms: Option<i64>,
) -> String {
    use capture_deck_core::schedules::Health;
    let said = match (schedule.health, schedule.last_error()) {
        (Health::Failing, Some(error)) => {
            format!("{}（{error}）", schedule_health(lang, schedule, now_ms))
        }
        _ => schedule_health(lang, schedule, now_ms),
    };
    let name: String = schedule.name.chars().take(60).collect();
    match lang {
        Lang::Ja => format!("定期実行「{name}」: {said}"),
        Lang::En => format!("Schedule \"{name}\": {said}"),
    }
}

/// 定期実行の帯の文: 予定を読めなかった（読めない事を、「何も起きていない」と取り違えない）。
pub fn schedules_unreadable(lang: Lang, said: &str) -> String {
    match lang {
        Lang::Ja => format!("定期実行の状態を読めない（{said}）"),
        Lang::En => format!("Cannot read the schedules ({said})"),
    }
}

/// 予定の読みに、答えが来ない（待つ長さの上限を越えた）。
pub fn schedules_no_answer(lang: Lang) -> String {
    let seconds = capture_deck_core::schedules::PATIENCE;
    match lang {
        Lang::Ja => format!("{seconds} 秒待っても、答えが来ない"),
        Lang::En => format!("no answer after {seconds} seconds"),
    }
}

/// 予定への操作の名（ボタンの字）。`short` は、締める相手のクロールの、短い id。
pub fn schedule_action(
    lang: Lang,
    action: capture_deck_core::schedules::Action,
    short: Option<&str>,
) -> String {
    use capture_deck_core::schedules::Action;
    match (lang, action) {
        (_, Action::Run) => t(lang, "いま撮る", "Run now").to_owned(),
        (_, Action::Pause) => t(lang, "止める", "Pause").to_owned(),
        (_, Action::Resume) => t(lang, "再開", "Resume").to_owned(),
        (_, Action::Repin) => t(lang, "固定し直す", "Repin").to_owned(),
        (_, Action::Delete) => t(lang, "消す", "Delete").to_owned(),
        (Lang::Ja, Action::Close) => {
            format!("走ったままの行 {} を締める", short.unwrap_or_default())
        }
        (Lang::En, Action::Close) => format!("Close stuck crawl {}", short.unwrap_or_default()),
    }
}

/// 予定への操作が、済んだ。
pub fn schedule_done(
    lang: Lang,
    action: Option<capture_deck_core::schedules::Action>,
) -> &'static str {
    use capture_deck_core::schedules::Action;
    match action {
        Some(Action::Pause) => t(lang, "止めた", "Paused"),
        Some(Action::Resume) => t(lang, "再開した", "Resumed"),
        Some(Action::Run) => t(
            lang,
            "頼んだ。次の周回で始まる（走っているクロールが在れば、その後に）",
            "Requested. It starts on the next round (after the running crawl, if any)",
        ),
        Some(Action::Repin) => t(
            lang,
            "固定し直した。次の回から、今のバージョンで撮る",
            "Repinned. The next run uses the current versions",
        ),
        Some(Action::Delete) => t(lang, "消した", "Deleted"),
        Some(Action::Close) => t(lang, "締めた", "Closed"),
        None => t(lang, "済んだ", "Done"),
    }
}

/// 締める頼みは通ったが、締める物が無かった（もう終わっている・無いクロール）。
pub fn schedule_not_closed(lang: Lang) -> &'static str {
    t(
        lang,
        "締めなかった（そのクロールは、もう終わっている）",
        "Nothing was closed (that crawl has already ended)",
    )
}

/// 予定への操作の、確かめの文（消す・締める）。
pub fn schedule_confirm(
    lang: Lang,
    action: capture_deck_core::schedules::Action,
    name: &str,
    short: Option<&str>,
) -> String {
    use capture_deck_core::schedules::Action;
    let short = short.unwrap_or_default();
    match (lang, action) {
        (Lang::Ja, Action::Close) => format!(
            "クロール {short} を、失敗として締める（予定「{name}」）。本当に走っている時、Windmill の run は止まらず、その段は撮り終えるが、次の段は投げない（撮った分は、記録に残る）。止めるなら、先に Windmill で run を取り消す。"
        ),
        (Lang::En, Action::Close) => format!(
            "Close crawl {short} as failed (schedule \"{name}\"). If it is really running, the Windmill run is not stopped: the current level finishes, but the next one is not dispatched (what was captured stays). To stop it, cancel the run in Windmill first."
        ),
        (Lang::Ja, _) => format!("予定「{name}」を消す。撮った回の行は、残る。"),
        (Lang::En, _) => format!("Delete schedule \"{name}\". The runs already captured stay."),
    }
}

/// 予定を作れた。`next` は、次の回の時刻の字。
pub fn schedule_created(lang: Lang, next: Option<&str>) -> String {
    match (lang, next) {
        (Lang::Ja, Some(next)) => format!("予定を作った。次の回は {next}"),
        (Lang::En, Some(next)) => format!("Schedule created. The next run is at {next}"),
        (Lang::Ja, None) => "予定を作った".to_owned(),
        (Lang::En, None) => "Schedule created".to_owned(),
    }
}

/// 予定を作る頼みを、断られた訳。`said` は、状態の番号と、capture-ledger の言う文。
pub fn schedule_create_refused(
    lang: Lang,
    refusal: &capture_deck_core::schedules::CreateRefusal,
    said: &str,
) -> String {
    use capture_deck_core::schedules::CreateRefusal;
    let ja = lang == Lang::Ja;
    match refusal {
        CreateRefusal::SameName if ja => "同じ名前の予定が在る。別の名前にする".to_owned(),
        CreateRefusal::SameName => "A schedule with this name exists. Use another name".to_owned(),
        CreateRefusal::InvalidCron(Some(hint)) if ja => format!("cron の式を読めない（{hint}）"),
        CreateRefusal::InvalidCron(Some(hint)) => {
            format!("Cannot read the cron expression ({hint})")
        }
        CreateRefusal::InvalidCron(None) if ja => "cron の式を読めない".to_owned(),
        CreateRefusal::InvalidCron(None) => "Cannot read the cron expression".to_owned(),
        CreateRefusal::TooOften(gap, min) => {
            let number = |n: &Option<u64>| n.map_or_else(|| "?".to_owned(), |n| n.to_string());
            if ja {
                format!(
                    "間隔が短すぎる（{} 分。下限は {} 分）",
                    number(gap),
                    number(min)
                )
            } else {
                format!(
                    "Runs too often (every {} min; the minimum is {} min)",
                    number(gap),
                    number(min)
                )
            }
        }
        CreateRefusal::Other => said.to_owned(),
    }
}

/// 回の結果の字。
pub fn run_result(lang: Lang, result: capture_deck_core::schedules::RunResult) -> String {
    use capture_deck_core::schedules::RunResult;
    match (lang, result) {
        (_, RunResult::Running) => t(lang, "走行中", "Running").to_owned(),
        (_, RunResult::Failed) => t(lang, "失敗", "Failed").to_owned(),
        (Lang::Ja, RunResult::Partly(captured, failed)) => {
            format!("一部失敗（撮れた {captured}・失敗 {failed}）")
        }
        (Lang::En, RunResult::Partly(captured, failed)) => {
            format!("Partly failed ({captured} captured, {failed} failed)")
        }
        (Lang::Ja, RunResult::Captured(n)) => format!("撮れた {n}"),
        (Lang::En, RunResult::Captured(n)) => format!("{n} captured"),
    }
}

/// 予定の撮り方の字（`autoscroll@2`。新しいバージョンが出ていれば、後ろに添える）。
pub fn schedule_scripts(lang: Lang, scripts: &[capture_deck_core::schedules::Script]) -> String {
    if scripts.is_empty() {
        return t(lang, "走らせない", "no scripts").to_owned();
    }
    let each: Vec<String> = scripts
        .iter()
        .map(|script| match (lang, script.newer()) {
            (Lang::Ja, Some(latest)) => {
                format!(
                    "{}@{}（新しいバージョン {latest}）",
                    script.id, script.version
                )
            }
            (Lang::En, Some(latest)) => {
                format!("{}@{} (newer: {latest})", script.id, script.version)
            }
            (_, None) => format!("{}@{}", script.id, script.version),
        })
        .collect();
    each.join("・")
}

/// 回の、前回からの変化の字。
pub fn change(lang: Lang, change: &capture_deck_core::changes::Change) -> String {
    use capture_deck_core::changes::Said;
    let (changed, compared) = (change.changed, change.compared);
    let ja = lang == Lang::Ja;
    let diffed = |ja_note: &str, en_note: &str| {
        if ja {
            format!("差分あり {changed} / {compared} ページ（{ja_note}）")
        } else {
            format!("{changed} of {compared} pages differ ({en_note})")
        }
    };
    match change.said() {
        Said::Comparing => t(lang, "比べている", "Comparing").to_owned(),
        Said::NoPrevious => t(lang, "初回（前の回が無い）", "First run (no previous)").to_owned(),
        Said::Unchanged if ja => format!("変化なし（{compared} ページ）"),
        Said::Unchanged => format!("No change ({compared} pages)"),
        Said::Diffed => diffed("要約なし", "no summary"),
        Said::Summarizing => diffed("要約している", "summarizing"),
        Said::BudgetWait => diffed(
            "要約が、月の上限で止まっている",
            "summary paused by the monthly budget",
        ),
        Said::Failed => diffed("要約に失敗した", "summary failed"),
        Said::Summarized(significance) => {
            let weight = significance_text(lang, significance);
            if ja {
                format!("{weight}（{changed} / {compared} ページ）")
            } else {
                format!("{weight} ({changed} of {compared} pages)")
            }
        }
        Said::Headline(headline) => headline.chars().take(120).collect(),
        Said::NoSummary => t(lang, "要約なし", "No summary").to_owned(),
        Said::Other(other) => other.chars().take(40).collect(),
    }
}

/// 変化の重さの字。知らない重さは、届いた字のまま。
pub fn significance_text(
    lang: Lang,
    significance: &capture_deck_core::changes::Significance,
) -> String {
    use capture_deck_core::changes::Significance;
    match significance {
        Significance::None => t(lang, "意味のある変化なし", "No meaningful change").to_owned(),
        Significance::Minor => t(lang, "小さい変化", "Minor change").to_owned(),
        Significance::Content => t(lang, "中身の変化", "Content change").to_owned(),
        Significance::Other(other) => other.chars().take(40).collect(),
    }
}

/// タブ: 変化。`stalled` は、直近の回の要約が止まった予定の数（0 なら、付けない）。
pub fn tab_changes(lang: Lang, stalled: usize) -> String {
    let name = t(lang, "変化", "Changes");
    if stalled == 0 {
        name.to_owned()
    } else {
        format!("{name} ({stalled})")
    }
}

/// 変化: capture-ledger に、変化の道が無い（古い capture-ledger）。
pub fn changes_no_route(lang: Lang) -> &'static str {
    t(
        lang,
        "この capture-ledger は前回からの変化を返しません（v0.93.0 より前）",
        "This capture-ledger does not return the changes since the previous run (before v0.93.0)",
    )
}

/// 変化: 読めなかった。
pub fn changes_unreadable(lang: Lang, said: &str) -> String {
    match lang {
        Lang::Ja => format!("変化を読めません: {said}"),
        Lang::En => format!("Cannot read the changes: {said}"),
    }
}

/// 変化: 回の時刻の字。始まった時刻で言い、本来の時刻から 1 分以上遅れた回にだけ、本来の時刻と遅れを添える。
pub fn change_run_time(lang: Lang, started: &str, late: Option<(&str, &str)>) -> String {
    match (lang, late) {
        (_, None) => started.to_owned(),
        (Lang::Ja, Some((due, delay))) => format!("{started}（本来 {due}・{delay}）"),
        (Lang::En, Some((due, delay))) => format!("{started} (due {due} · {delay})"),
    }
}

/// 変化: 目次の行の印の字。
pub fn change_mark(lang: Lang, mark: &capture_deck_core::changes::Mark) -> String {
    use capture_deck_core::changes::Mark;
    match mark {
        Mark::PrevMissing => t(lang, "差分を作れなかった", "Diff could not be built").to_owned(),
        Mark::DiffOnly => t(lang, "差分あり（要約なし）", "Diff, no summary").to_owned(),
        Mark::Significance(significance) => significance_text(lang, significance),
        Mark::Same => t(lang, "同じ", "The same").to_owned(),
    }
}

/// 変化: 要約の出どころの 1 行。**必ず**「証拠ではない」と言う。
pub fn change_summary(lang: Lang, summary: Option<&capture_deck_core::changes::Summary>) -> String {
    match (lang, summary) {
        (_, None) => t(
            lang,
            "要約はありません（差分だけ）",
            "No summary (diff only)",
        )
        .to_owned(),
        (Lang::Ja, Some(summary)) => format!(
            "Claude の要約（証拠ではない）・{}・{}・${}",
            summary.model,
            summary.prompt_version,
            to_fixed(summary.usd, 4)
        ),
        (Lang::En, Some(summary)) => format!(
            "Claude's summary (not evidence) · {} · {} · ${}",
            summary.model,
            summary.prompt_version,
            to_fixed(summary.usd, 4)
        ),
    }
}

/// 変化: ページの Claude の 1 行。**必ず**「証拠ではない」と言う。
pub fn change_claude_line(lang: Lang, headline: &str) -> String {
    match lang {
        Lang::Ja => format!("Claude の 1 行（証拠ではない）: {headline}"),
        Lang::En => format!("Claude's line (not evidence): {headline}"),
    }
}

/// 変化: 足した行と、消した行の数。`note` は、BrowserHive のバージョンの違い（在れば）。
pub fn change_lines(lang: Lang, added: u64, removed: u64, note: Option<(&str, &str)>) -> String {
    let lines = match lang {
        Lang::Ja => format!("足した行 {added} ・ 消した行 {removed}"),
        Lang::En => {
            let s = |n: u64| if n == 1 { "" } else { "s" };
            format!(
                "{added} line{} added · {removed} line{} removed",
                s(added),
                s(removed)
            )
        }
    };
    match note {
        Some((before, after)) => format!("{lines} ・ BrowserHive {before} → {after}"),
        None => lines,
    }
}

/// 変化: 回の頭の、今回と前の回の時刻。
pub fn change_runs(lang: Lang, now: &str, prev: Option<&str>) -> String {
    match (lang, prev) {
        (Lang::Ja, Some(prev)) => format!("今回 {now} ・ 前の回 {prev}"),
        (Lang::Ja, None) => format!("今回 {now}"),
        (Lang::En, Some(prev)) => format!("This run {now} · Previous run {prev}"),
        (Lang::En, None) => format!("This run {now}"),
    }
}

/// 変化: 引用のボタンの字。`found` は、差分の行に、その字が在るか。
pub fn change_quote(lang: Lang, text: &str, found: bool) -> String {
    match (lang, found) {
        (Lang::Ja, true) => format!("「{text}」"),
        (Lang::Ja, false) => format!("「{text}」（差分に無い）"),
        (Lang::En, true) => format!("\"{text}\""),
        (Lang::En, false) => format!("\"{text}\" (not in the diff)"),
    }
}

/// 変化: 目次の題。`compared` は、比べたページの数。
pub fn change_toc(lang: Lang, compared: u64) -> String {
    match lang {
        Lang::Ja => format!("目次（比べた {compared} ページ）"),
        Lang::En => format!("Pages ({compared} compared)"),
    }
}

/// 履歴: capture-ledger に、履歴の道が無い（古い capture-ledger）。
pub fn history_no_route(lang: Lang) -> &'static str {
    t(
        lang,
        "この capture-ledger は URL の履歴を返しません（履歴のエンドポイントが無い古い capture-ledger）",
        "This capture-ledger does not return the history of a URL (an older capture-ledger without the history endpoint)",
    )
}

/// 履歴: URL が長すぎて、訊けない（符号にした行き先が、server の受ける長さを越える）。
pub fn history_too_long(lang: Lang) -> &'static str {
    t(
        lang,
        "URL が長すぎて、訊けない",
        "The URL is too long to send",
    )
}

/// 履歴: 読めなかった。
pub fn history_unreadable(lang: Lang, said: &str) -> String {
    match lang {
        Lang::Ja => format!("履歴を読めません: {said}"),
        Lang::En => format!("Cannot read the history: {said}"),
    }
}

/// 履歴: 読めた取り込みの数。`more` は、続きが在るか。
pub fn history_loaded(lang: Lang, n: usize, more: bool) -> String {
    match (lang, more) {
        (Lang::Ja, false) => format!("取り込み {n} 本"),
        (Lang::Ja, true) => format!("取り込み {n} 本を読みました（続きがあります）"),
        (Lang::En, false) if n == 1 => "1 capture".to_owned(),
        (Lang::En, false) => format!("{n} captures"),
        (Lang::En, true) if n == 1 => "1 capture read (there are more)".to_owned(),
        (Lang::En, true) => format!("{n} captures read (there are more)"),
    }
}

/// 履歴: どこで撮ったか。
pub fn history_origin(lang: Lang, origin: &capture_deck_core::history::Origin) -> String {
    use capture_deck_core::history::Origin;
    match (lang, origin) {
        (Lang::Ja, Origin::Schedule(Some(name))) => format!("予定「{name}」"),
        (Lang::En, Origin::Schedule(Some(name))) => format!("Schedule \"{name}\""),
        (_, Origin::Schedule(None)) => t(lang, "予定（消された）", "Schedule (deleted)").to_owned(),
        (_, Origin::Manual) => t(lang, "手で始めたクロール", "Crawl started by hand").to_owned(),
        (_, Origin::Unknown) => t(
            lang,
            "分からない（クロールの記録なし）",
            "Unknown (no crawl on record)",
        )
        .to_owned(),
    }
}

/// 履歴: 比べられない訳の字。知らない訳は、届いた字のまま。
pub fn history_reason(lang: Lang, reason: &str) -> String {
    match reason {
        "not_inspected" => t(lang, "まだ検めていない", "not inspected yet").to_owned(),
        "no_text" => t(lang, "文字の記録が無い", "no text was recorded").to_owned(),
        "withheld" => t(
            lang,
            "方針で文字を伏せた",
            "the text was withheld by policy",
        )
        .to_owned(),
        "wacz_missing" => t(lang, "WACZ が保管庫に無い", "the WACZ is not in the store").to_owned(),
        "too_large" => t(lang, "大きすぎる", "too large").to_owned(),
        other => other.to_owned(),
    }
}

/// 履歴: 行の「1 つ前から」の字。
pub fn history_since(lang: Lang, since: &capture_deck_core::history::Since) -> String {
    use capture_deck_core::history::Since;
    match since {
        Since::Same => t(lang, "同じ", "The same").to_owned(),
        Since::Changed => t(lang, "変わった", "Changed").to_owned(),
        Since::First => t(lang, "最初", "First").to_owned(),
        Since::Unknown => t(lang, "続きを読むと分かる", "Read on to find out").to_owned(),
        Since::NotComparable(reason) => {
            let reason = history_reason(lang, reason);
            match lang {
                Lang::Ja => format!("比べられない（{reason}）"),
                Lang::En => format!("Cannot be compared ({reason})"),
            }
        }
    }
}

/// 履歴: 行を、「今」（`after` が真）か「前」に選ぶ丸の説明。`at` は、その行の撮った時刻。
pub fn history_pick(lang: Lang, after: bool, at: &str) -> String {
    match (lang, after) {
        (Lang::Ja, true) => format!("「今」に選ぶ: {at}"),
        (Lang::Ja, false) => format!("「前」に選ぶ: {at}"),
        (Lang::En, true) => format!("Pick as After: {at}"),
        (Lang::En, false) => format!("Pick as Before: {at}"),
    }
}

/// 履歴: 差分の見出しの印の字。
pub fn history_diff_mark(lang: Lang, mark: &capture_deck_core::history::DiffMark) -> String {
    use capture_deck_core::history::DiffMark;
    match mark {
        DiffMark::Same => t(lang, "同じ", "The same").to_owned(),
        DiffMark::Changed => t(lang, "変わった", "Changed").to_owned(),
        DiffMark::Significance(significance) => significance_text(lang, significance),
    }
}

/// 履歴: 差分の題（前と今の、撮った時刻）。
pub fn history_diff_title(lang: Lang, before: &str, after: &str) -> String {
    match lang {
        Lang::Ja => format!("前 {before} → 今 {after}"),
        Lang::En => format!("Before {before} → After {after}"),
    }
}

/// 履歴: 2 本が比べられない。
pub fn history_not_comparable(lang: Lang, reason: &str) -> String {
    let reason = history_reason(lang, reason);
    match lang {
        Lang::Ja => format!("この 2 本は比べられません（{reason}）。"),
        Lang::En => format!("These two captures cannot be compared ({reason})."),
    }
}

/// 履歴: 要約を頼めない（Claude の鍵の無い配備には、道ごと無い）。
pub fn history_summary_no_route(lang: Lang) -> &'static str {
    t(
        lang,
        "404 — この capture-ledger では要約を使えません（Claude の鍵の無い配備）。Claude は呼んでいません",
        "404 — this capture-ledger cannot summarize (a deployment without a Claude key). Claude was not called",
    )
}

/// 履歴: 要約の頼みを断られた。`budget` は、この月に使った額と、上限（月の上限で断られた時）。
pub fn history_summary_refused(
    lang: Lang,
    status: u16,
    said: Option<&str>,
    budget: Option<(f64, f64)>,
) -> String {
    let said = said.unwrap_or(t(lang, "訳の文なし", "no reason given"));
    let budget = budget.map(|(spent, limit)| (to_fixed(spent, 4), limit));
    match (lang, budget) {
        (Lang::Ja, Some((spent, limit))) => {
            format!("{status} — {said}（この月 ${spent}・上限 ${limit}。Claude は呼んでいません）")
        }
        (Lang::En, Some((spent, limit))) => format!(
            "{status} — {said} (this month ${spent}, limit ${limit}; Claude was not called)"
        ),
        (_, None) => format!("{status} — {said}"),
    }
}

/// 数を、3 桁ずつ区切る（`2,695`）。
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Capture scripts: 見出しの下の、事実の 1 行（`behavior · 55 行 · 2,695 バイト · sha256 c9956819ffea… · 2026-10-14 取り込み`）。
/// `date` は、取り込んだ日（端末の暦）。
pub fn script_meta(
    lang: Lang,
    doc: &capture_deck_core::reading::Doc,
    date: Option<&str>,
) -> String {
    let lines = grouped(capture_deck_core::reading::lines(&doc.source).len() as u64);
    let bytes = grouped(doc.bytes);
    let sha: String = doc.sha256.chars().take(12).collect();
    let mut facts: Vec<String> = Vec::new();
    facts.extend(doc.phase.clone());
    match lang {
        Lang::Ja => {
            facts.push(format!("{lines} 行"));
            facts.push(format!("{bytes} バイト"));
        }
        Lang::En => {
            facts.push(format!("{lines} lines"));
            facts.push(format!("{bytes} bytes"));
        }
    }
    facts.push(format!("sha256 {sha}…"));
    if let Some(date) = date {
        facts.push(match lang {
            Lang::Ja => format!("{date} 取り込み"),
            Lang::En => format!("imported {date}"),
        });
    }
    if doc.hidden {
        facts.push(
            t(
                lang,
                "中身はアーカイブに残さない",
                "source is not kept in the archive",
            )
            .to_owned(),
        );
    }
    facts.join(" · ")
}

/// Capture scripts: 渡す値。空は、「既定のまま」と言う（既定の値は、コードの中にしか無い）。
pub fn script_options(lang: Lang, options: Option<&str>) -> String {
    match (lang, options) {
        (Lang::Ja, None) => "設定 {}（既定のまま。値はコードの中）".to_owned(),
        (Lang::En, None) => "options {} (defaults; the values are in the code)".to_owned(),
        (Lang::Ja, Some(json)) => format!("設定 {json}"),
        (Lang::En, Some(json)) => format!("options {json}"),
    }
}

/// Capture scripts: このバージョンと、既定の顔ぶれの関係。
pub fn script_standing(lang: Lang, standing: &capture_deck_core::reading::Standing) -> String {
    use capture_deck_core::reading::Standing;
    match (lang, standing) {
        (_, Standing::Disabled) => t(
            lang,
            "無効（既定では走らない）",
            "disabled (does not run by default)",
        )
        .to_owned(),
        (_, Standing::Default) => t(lang, "既定で走るバージョン", "runs by default").to_owned(),
        (Lang::Ja, Standing::DefaultOnSites(sites)) => {
            format!("起点に {} があれば既定で走るバージョン", sites.join("・"))
        }
        (Lang::En, Standing::DefaultOnSites(sites)) => {
            format!("runs by default when a seed is on {}", sites.join(", "))
        }
        (_, Standing::NotDefault) => {
            t(lang, "既定には入っていない", "not in the defaults").to_owned()
        }
        (Lang::Ja, Standing::Other(version)) => format!("既定で走るのは v{version}"),
        (Lang::En, Standing::Other(version)) => format!("v{version} is the default"),
    }
}

/// Capture scripts: バージョンの link の字（既定・無効を添える）。
pub fn script_chip(lang: Lang, version: u32, default: bool, enabled: bool) -> String {
    match (lang, default, enabled) {
        (Lang::Ja, true, _) => format!("v{version}（既定）"),
        (Lang::En, true, _) => format!("v{version} (default)"),
        (_, false, true) => format!("v{version}"),
        (Lang::Ja, false, false) => format!("v{version}（無効）"),
        (Lang::En, false, false) => format!("v{version} (disabled)"),
    }
}

/// Capture scripts: その id は、登録されていない。
pub fn script_not_registered(lang: Lang, id: &str) -> String {
    match lang {
        Lang::Ja => format!("{id} は登録されていません。"),
        Lang::En => format!("{id} is not registered."),
    }
}

/// Capture scripts: そのバージョンは、登録されていない（消されている）。
pub fn script_version_gone(lang: Lang, version: u32) -> String {
    match lang {
        Lang::Ja => format!(
            "v{version} は登録されていません（消されています）。走った物はアーカイブの behaviors/custom.jsonl（遷移の前に走る物は preload/scripts.jsonl）に在ります（変換後の JS。中身をアーカイブに残さないと頼んだ物は、指紋だけ）。"
        ),
        Lang::En => format!(
            "v{version} is not registered (it was removed). What ran is in the archive's behaviors/custom.jsonl (preload/scripts.jsonl for scripts that run before navigation): the transpiled JS, or only a digest when the source was not to be kept."
        ),
    }
}

/// Capture scripts: URL の sha256 の頭（このクロールが走らせた物）が、登録済みのバージョンと食い違う。
pub fn script_sha_mismatch(lang: Lang, version: u32, ran: &str, registered: &str) -> String {
    match lang {
        Lang::Ja => format!(
            "このクロールが走らせた v{version} とは中身が違います。クロールの記録は sha256 {ran}…、登録済みの v{version} は {registered}… です。v{version} は一度消され、別の中身で登録し直されています。走った物はアーカイブの behaviors/custom.jsonl（遷移の前に走る物は preload/scripts.jsonl）に在ります。"
        ),
        Lang::En => format!(
            "This is not what the crawl ran as v{version}. The crawl recorded sha256 {ran}…; the registered v{version} is {registered}…. v{version} was removed and registered again with different contents. What ran is in the archive's behaviors/custom.jsonl (preload/scripts.jsonl for scripts that run before navigation)."
        ),
    }
}

/// Capture scripts: 読めなかった。
pub fn script_unreadable(lang: Lang, said: &str) -> String {
    match lang {
        Lang::Ja => format!("読めません: {said}"),
        Lang::En => format!("Cannot read: {said}"),
    }
}

/// 新しいクロール: 規則の行の、欄とボタンの説明（「2 行目を上へ移す」）。
pub fn rule_row(lang: Lang, n: usize, what: &str) -> String {
    match lang {
        Lang::Ja => format!("{n} 行目: {what}"),
        Lang::En => format!("Row {n}: {what}"),
    }
}

/// 新しいクロール: 規則の動きの字。知らない動きは、字のまま。
pub fn rule_action(lang: Lang, action: &str) -> String {
    match action {
        "follow" => t(lang, "撮って辿る", "Capture and follow").to_owned(),
        "capture" => t(lang, "撮るだけ", "Capture only").to_owned(),
        "skip" => t(lang, "落とす", "Drop").to_owned(),
        other => other.to_owned(),
    }
}

/// 新しいクロール: 規則の行の印（確かめの答え）。
pub fn rule_mark(lang: Lang, mark: &capture_deck_core::ledger::Mark) -> String {
    use capture_deck_core::ledger::Mark;
    match (lang, mark) {
        (_, Mark::None) => String::new(),
        (Lang::Ja, Mark::Invalid) => {
            "読めません（小文字のホスト名・http(s) の URL・範囲の名前のどれか）".to_owned()
        }
        (Lang::En, Mark::Invalid) => {
            "Cannot be read (write a lowercase host name, an http(s) URL or the name of a scope)"
                .to_owned()
        }
        (Lang::Ja, Mark::Covered(by)) => {
            format!("{by} 行目に覆われて当たりません。上へ移してください")
        }
        (Lang::En, Mark::Covered(by)) => format!("Covered by row {by}; never matches. Move it up"),
        (_, Mark::Kind(kind)) => match kind.as_str() {
            "scope" => t(lang, "範囲", "scope").to_owned(),
            "domain" => t(lang, "ドメイン（その下も）", "domain (and its subdomains)").to_owned(),
            "prefix" => t(lang, "前方一致", "prefix").to_owned(),
            other => other.to_owned(),
        },
    }
}

/// 新しいクロール: 辿り方の型（規則の表を、その型の行で埋めるボタンの字）。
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

/// 検証: バージョンの条件の外なので見なかった rule。
pub fn not_run_version(lang: Lang, range: &str) -> String {
    match lang {
        Lang::Ja => format!("バージョンの条件 {range} の外なので、見なかった"),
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

/// 再生の確かめの、値の字。
pub fn fidelity_value(lang: Lang, mark: Fidelity) -> &'static str {
    match mark {
        Fidelity::Same => t(lang, "同じ", "Same"),
        Fidelity::Differs => t(lang, "違いあり", "Differs"),
        Fidelity::Undetermined => t(lang, "判じられない", "Undetermined"),
        Fidelity::Pending => t(lang, "まだ", "Pending"),
        Fidelity::Failed => t(lang, "失敗", "Failed"),
    }
}

/// 再生の確かめの、行の印（欄の名と、値）。
pub fn fidelity_mark(lang: Lang, mark: Fidelity) -> String {
    let value = fidelity_value(lang, mark);
    match lang {
        Lang::Ja => format!("再生: {value}"),
        Lang::En => format!("Replay: {value}"),
    }
}

/// 再生の確かめの数が、クロールの全部でない時の添え。
pub fn fidelity_part(lang: Lang, rows: usize) -> String {
    match lang {
        Lang::Ja => format!("（読めている {rows} 行の内）"),
        Lang::En => format!("(of the {rows} rows loaded)"),
    }
}

/// 再生の確かめの、待ちの様子。
pub fn fidelity_status(lang: Lang, status: &Status) -> String {
    let Status {
        waiting, failed, ..
    } = status;
    match lang {
        Lang::Ja => format!("再生の確かめ: まだ {waiting}・失敗 {failed}"),
        Lang::En => format!("Replay checks: {waiting} pending, {failed} failed"),
    }
}

/// 再生の確かめの、判定の訳。知らない語は、そのまま出す（確かめる側が、語を足す事が在る）。
pub fn fidelity_reason(lang: Lang, reason: &str) -> String {
    let said = match reason {
        "pixels" => t(lang, "絵が違う", "The pictures differ"),
        "not-found" => t(
            lang,
            "再生したら、「記録に無い」と出た",
            "The replay said the page is not in the archive",
        ),
        "no-picture" => t(
            lang,
            "撮った時の絵が無い",
            "There is no picture from capture time",
        ),
        "picture-unreadable" => t(
            lang,
            "撮った時の絵を取り出せない",
            "The picture from capture time cannot be read",
        ),
        "browser-mismatch" => t(
            lang,
            "撮った時と、確かめるブラウザのバージョンが違う",
            "The checking browser is not the version used for the capture",
        ),
        "settle-unknown" => t(
            lang,
            "撮った時の待ち方の記録が無い",
            "The archive does not record how the capture waited",
        ),
        "page-date-unreadable" => t(
            lang,
            "撮った時刻を読めない",
            "The capture time cannot be read",
        ),
        "replay-failed" => t(lang, "再生できなかった", "The page could not be replayed"),
        "replay-late" => t(
            lang,
            "再生の待ちが何度も延びて、比べられる絵が足りない",
            "The replay kept running late, so there were too few pictures to compare",
        ),
        "size-mismatch" => t(
            lang,
            "2 枚の絵の大きさが違う",
            "The two pictures differ in size",
        ),
        "too-little-compared" => t(
            lang,
            "動く所が広く、比べられた所が狭すぎる",
            "Too much of the page moves, so too little could be compared",
        ),
        other => other,
    };
    said.to_owned()
}

/// 割合（0〜1）を % で。0 でないのに 0.00% になる小ささは、「0.01% 未満」と言う。
pub fn percent(lang: Lang, ratio: f64) -> String {
    let said = to_fixed(ratio * 100.0, 2);
    if ratio > 0.0 && said == "0.00" {
        return t(lang, "0.01% 未満", "less than 0.01%").to_owned();
    }
    format!("{said}%")
}

/// 確かめのバージョン（ビューアの tag と、判定の決まりのバージョン）。
pub fn fidelity_version(lang: Lang, viewer: &str, judge: u64) -> String {
    match lang {
        Lang::Ja => format!("ビューア {viewer}・判定 {judge}"),
        Lang::En => format!("viewer {viewer}, rules {judge}"),
    }
}

/// 再生で誤りになった要求 1 つ。
pub fn fidelity_request(lang: Lang, request: &fidelity::Request) -> String {
    let fidelity::Request {
        status,
        url,
        recorded,
    } = request;
    match (lang, recorded) {
        (_, None) => format!("{status} {url}"),
        (Lang::Ja, Some(recorded)) => format!("{status}（撮った時は {recorded}） {url}"),
        (Lang::En, Some(recorded)) => format!("{status} (was {recorded} when captured) {url}"),
    }
}

/// 比べた絵の名。
pub fn picture_name(lang: Lang, picture: Picture) -> &'static str {
    match picture {
        Picture::Capture => t(lang, "撮った時", "At capture time"),
        Picture::Replay => t(lang, "再生", "Replayed"),
        Picture::Diff => t(lang, "違い", "Difference"),
    }
}

/// 比べた絵を押す所の名（読み上げの字）。
pub fn picture_open(lang: Lang, picture: Picture) -> String {
    let name = picture_name(lang, picture);
    match lang {
        Lang::Ja => format!("絵「{name}」を新しいタブで開く"),
        Lang::En => format!("Open the picture \"{name}\" in a new tab"),
    }
}

/// 比べた絵が無い訳。
pub fn picture_missing(lang: Lang, mark: Fidelity, picture: Picture) -> &'static str {
    if mark == Fidelity::Same && picture == Picture::Diff {
        return t(
            lang,
            "無い（同じなので、作らない）",
            "None (nothing differs)",
        );
    }
    t(lang, "この絵は無い", "Not available")
}

/// 絵を開けない: このブラウザが、開けなかった。
pub fn picture_broken(lang: Lang) -> &'static str {
    t(lang, "この絵を開けない", "This picture cannot be opened")
}

/// 絵を開けない: WebP でない。
pub fn picture_foreign(lang: Lang) -> &'static str {
    t(
        lang,
        "届いた物が WebP でないので、開かない",
        "Not opened: the data is not WebP",
    )
}

/// 絵を開けない: 大きすぎる。
pub fn picture_too_large(lang: Lang) -> &'static str {
    t(
        lang,
        "絵が 16 MiB を越えるので、開かない",
        "Not opened: the picture is over 16 MiB",
    )
}

/// 検証の画面: サインインしていない（作り物のデータ）。
pub fn check_sample(lang: Lang) -> &'static str {
    t(
        lang,
        "検証は、サインインすると頼める（作り物のデータには、報告が無い）",
        "Validation needs signing in (the sample data has no reports)",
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

/// 上の帯の、音を鳴らすかの切り替えの名。
pub fn sound(lang: Lang) -> &'static str {
    t(lang, "音", "Sound")
}

/// 音の切り替えの説明。
pub fn sound_about(lang: Lang) -> &'static str {
    t(
        lang,
        "出来事を、短い音でも知らせる: 見せ方や画面を替えた・選んだ・クロールが始まった・終わった・断られた（初めは、鳴らさない）",
        "Also tell events with short sounds: switching views or screens, choosing, a crawl starting or ending, a refusal (off at first)",
    )
}

/// 動きの切り替えの説明。
pub fn motion_about(lang: Lang) -> &'static str {
    t(
        lang,
        "動く絵を出す: 3D の自動回転・ダッシュボードの掃く線・灯る効果・脈・移り・選びの効果（切ると、変わった時だけ描き直す）",
        "Show moving pictures: the auto-rotation, the sweep line, flashes, pulses and transitions (when off, redraw only on changes)",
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
        (Lang::Ja, Trouble::Unreachable) => "server に届かない（か、答えが来ない）".to_owned(),
        (Lang::En, Trouble::Unreachable) => {
            "Cannot reach the server (or no answer came)".to_owned()
        }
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

/// リンクの構成: リンク 1 本がどうなったかの字（capture-workbench と同じ字）。
pub fn link_outcome(lang: Lang, outcome: capture_deck_core::links::Outcome) -> &'static str {
    use capture_deck_core::links::Outcome;
    match outcome {
        Outcome::Followed => t(lang, "次の段に入れた", "Entered the next level"),
        Outcome::Known => t(lang, "もう行がある", "Already had a row"),
        Outcome::MaxPages => t(lang, "枚数で切った", "Cut by the page limit"),
        Outcome::MaxDepth => t(lang, "深さで切った", "Cut by the depth limit"),
        Outcome::Closed => t(lang, "締まっていた", "Crawl already closed"),
        Outcome::Skip => t(lang, "規則で落とした", "Dropped by a rule"),
        Outcome::Nofollow => t(lang, "nofollow で外した", "Left out by nofollow"),
    }
}

/// リンクの構成: どうなったかの語（capture-ledger の語）の字。知らない語は、そのまま。
pub fn link_outcome_word(lang: Lang, word: &str) -> String {
    capture_deck_core::links::Outcome::parse(word).map_or_else(
        || word.to_owned(),
        |outcome| link_outcome(lang, outcome).to_owned(),
    )
}

/// リンクの構成: 内訳の帯の、区切りの字。`hosts` は、規則で落とした URL の、ホスト名の数。
pub fn link_part(lang: Lang, key: capture_deck_core::links::PartKey, hosts: u64) -> String {
    use capture_deck_core::links::{Outcome, PartKey};
    match key {
        PartKey::Captured => t(lang, "撮った", "Captured").to_owned(),
        PartKey::Unfinished => {
            t(lang, "取れず・見送り", "Not captured (failed or skipped)").to_owned()
        }
        PartKey::Pending => t(lang, "これから", "Pending").to_owned(),
        PartKey::MaxPages => link_outcome(lang, Outcome::MaxPages).to_owned(),
        PartKey::MaxDepth => link_outcome(lang, Outcome::MaxDepth).to_owned(),
        PartKey::Closed => link_outcome(lang, Outcome::Closed).to_owned(),
        PartKey::Skip => match lang {
            Lang::Ja => format!("規則で落とした（{hosts} 個のホスト）"),
            Lang::En if hosts == 1 => "Dropped by a rule (1 host)".to_owned(),
            Lang::En => format!("Dropped by a rule ({hosts} hosts)"),
        },
    }
}

/// リンクの構成: 内訳の帯の題。`total` は、見つけた別々の URL の数。
pub fn link_split_title(lang: Lang, total: u64) -> String {
    match lang {
        Lang::Ja => format!("見つけた別々の URL {total} 本（起点を除く）は、どうなったか"),
        Lang::En if total == 1 => {
            "What became of the 1 distinct URL found (seeds not counted)".to_owned()
        }
        Lang::En => {
            format!("What became of the {total} distinct URLs found (seeds not counted)")
        }
    }
}

/// リンクの構成: nofollow で外した数（帯に入れない）。
pub fn link_nofollow(lang: Lang, n: u64) -> String {
    match lang {
        Lang::Ja => format!("ほかに nofollow で外した {n} 本"),
        Lang::En if n == 1 => "plus 1 URL left out by nofollow".to_owned(),
        Lang::En => format!("plus {n} URLs left out by nofollow"),
    }
}

/// リンクの構成: リンクの記録が無いクロール。
pub fn links_not_recorded(lang: Lang) -> &'static str {
    t(
        lang,
        "このクロールにはリンクの記録がありません（記録を残す前のクロール）。出すのは、見つけた道（木）だけです。",
        "This crawl has no link records (it ran before links were recorded). Only the paths found (the tree) are shown.",
    )
}

/// リンクの構成: そのクロール・ページが、capture-ledger に無い。
pub fn links_not_found(lang: Lang) -> &'static str {
    t(lang, "見つからない（404）", "Not found (404)")
}

/// リンクの構成を読めない。
pub fn links_unreadable(lang: Lang, said: &str) -> String {
    match lang {
        Lang::Ja => format!("リンクの構成を読めません: {said}"),
        Lang::En => format!("Cannot read the link structure: {said}"),
    }
}

/// リンクの構成: 選んだページのリンクを読めない。
pub fn link_page_unreadable(lang: Lang, said: &str) -> String {
    match lang {
        Lang::Ja => format!("リンクを読めません: {said}"),
        Lang::En => format!("Cannot read the links: {said}"),
    }
}

/// リンクの構成: 束の行（撮らなかった URL を、最初に見つけたページと理由でまとめた物）。
pub fn link_bundle(lang: Lang, urls: u64, outcome: &str) -> String {
    let said = link_outcome_word(lang, outcome);
    match lang {
        Lang::Ja => format!("＋{urls} 本 {said}"),
        Lang::En => format!("+{urls} {said}"),
    }
}

/// リンクの構成: 畳んだ行の、隠れているページの数。
pub fn link_hidden(lang: Lang, hidden: usize) -> String {
    match lang {
        Lang::Ja => format!("＋{hidden} 枚"),
        Lang::En => format!("+{hidden} pg"),
    }
}

/// リンクの構成: 規則で落とした URL の、ホストの一覧の題。
pub fn link_hosts_title(lang: Lang, hosts: usize) -> String {
    match lang {
        Lang::Ja => format!("規則で落とした URL のホスト {hosts} 個"),
        Lang::En if hosts == 1 => "The 1 host of the URLs dropped by a rule".to_owned(),
        Lang::En => format!("The {hosts} hosts of the URLs dropped by a rule"),
    }
}

/// リンクの構成: 入ってくるリンクの題。`n` は本数、`more` は、出していないページの数。`seed` は、起点か。
pub fn link_ins(lang: Lang, n: usize, more: usize, seed: bool) -> String {
    match (lang, n, more) {
        (_, 0, _) if seed => t(
            lang,
            "入ってくるリンク: なし（起点）",
            "Incoming links: none (seed)",
        )
        .to_owned(),
        (_, 0, _) => t(lang, "入ってくるリンク: なし", "Incoming links: none").to_owned(),
        (Lang::Ja, _, 0) => format!("入ってくるリンク {n} 本"),
        (Lang::Ja, _, _) => format!("入ってくるリンク {n} 本（ほか {more} ページ）"),
        (Lang::En, 1, _) => "1 incoming link".to_owned(),
        (Lang::En, _, 0) => format!("{n} incoming links"),
        (Lang::En, _, _) => format!("{n} incoming links ({more} more not listed)"),
    }
}

/// リンクの構成: 選んだページが、読めた構成に無い。
pub fn link_page_missing(lang: Lang, page: &str) -> String {
    match lang {
        Lang::Ja => format!("ページ {page} は、このクロールの構成に無い"),
        Lang::En => format!("Page {page} is not in this crawl's structure"),
    }
}

/// リンクの構成: どの組にも入らないリンク（知らない結末の語）の数。
pub fn link_unknown(lang: Lang, n: usize) -> String {
    match lang {
        Lang::Ja => format!("ほかに、知らない結末のリンク {n} 本"),
        Lang::En => format!("plus {n} links with an unknown outcome"),
    }
}

/// WACZ の中身: 木の印の字。在るはずなのに無いファイルには、なぜ在るはずかを添える。
pub fn wacz_marker(lang: Lang, marker: capture_deck_core::wacz::Marker) -> &'static str {
    use capture_deck_core::wacz::Marker;
    match marker {
        Marker::None => "",
        Marker::Error => "✗",
        Marker::Warning => "⚠",
        Marker::MissingSpec => t(
            lang,
            "(無い — WACZ 1.1.1 §5.2 が要求)",
            "(missing — required by WACZ 1.1.1 §5.2)",
        ),
        Marker::MissingDatapackage => t(
            lang,
            "(無い — datapackage が宣言)",
            "(missing — declared in datapackage)",
        ),
        Marker::Missing => t(lang, "(無い)", "(missing)"),
    }
}

/// WACZ の中身: なぜ、そのファイルが要るか（両方に当たれば、両方）。ZIP に在るだけの物は `—`。
pub fn wacz_expected(lang: Lang, by: &[String], section: Option<&str>) -> String {
    let has = |name: &str| by.iter().any(|each| each == name);
    let mut parts = Vec::new();
    if has("datapackage") {
        parts.push(t(lang, "datapackage が宣言", "declared in datapackage").to_owned());
    }
    if has("wacz-spec") {
        let section = section.unwrap_or("5.2");
        parts.push(match lang {
            Lang::Ja => format!("WACZ 1.1.1 §{section} が要求"),
            Lang::En => format!("required by WACZ 1.1.1 §{section}"),
        });
    }
    if parts.is_empty() {
        "—".to_owned()
    } else {
        parts.join(t(lang, "、", ", "))
    }
}

/// WACZ の中身: そのファイルの指摘の数。
pub fn wacz_findings(lang: Lang, n: usize) -> String {
    match (lang, n) {
        (Lang::Ja, 0) => "指摘なし".to_owned(),
        (Lang::Ja, n) => format!("指摘 {n}"),
        (Lang::En, 0) => "no findings".to_owned(),
        (Lang::En, 1) => "1 finding".to_owned(),
        (Lang::En, n) => format!("{n} findings"),
    }
}

/// WACZ の中身: 一覧の 1 行の字。字でない行は、大きさだけ。長くて切った行は、終わりに印。
pub fn wacz_line(lang: Lang, line: &capture_deck_core::wacz::Line) -> String {
    let size = capture_deck_core::wacz::format_bytes(line.bytes);
    if line.binary {
        return format!("(binary · {size})");
    }
    match (line.cut, lang) {
        (false, _) => line.text.clone(),
        (true, Lang::Ja) => format!("{} …（{size}。一覧は 2 KiB まで）", line.text),
        (true, Lang::En) => format!("{} … ({size}; the list shows up to 2 KiB)", line.text),
    }
}

/// WACZ の中身: 行の「続きを読む」（`from` は、0 からの行の番号）。
pub fn wacz_more_lines(lang: Lang, from: u64) -> String {
    let (from, count) = (from + 1, capture_deck_core::wacz::WINDOW);
    match lang {
        Lang::Ja => format!("続きを読む（{from} 行目から {count} 行）"),
        Lang::En => format!("Read on (from line {from}, {count} lines)"),
    }
}

/// WACZ の中身: レコードの「続きを読む」（`from` は、0 からの番号。`total` は、本のレコードの数）。
pub fn wacz_more_records(lang: Lang, from: u64, total: Option<u64>) -> String {
    let (from, count) = (from + 1, capture_deck_core::wacz::WINDOW);
    let total = total.map_or_else(|| "?".to_owned(), |total| total.to_string());
    match lang {
        Lang::Ja => format!("続きを読む（{from} 件目から {count} 件・全 {total} 件）"),
        Lang::En => format!("Read on (from record {from}, {count} records, {total} in all)"),
    }
}

/// WACZ の中身: 1 行の枠の見出し（`n` は、0 からの行の番号）。
pub fn wacz_line_tag(lang: Lang, n: u64, line: &capture_deck_core::wacz::LineDetail) -> String {
    let (n, size) = (n + 1, capture_deck_core::wacz::format_bytes(line.bytes));
    let tail = match (line.cut, line.binary, lang) {
        (true, _, Lang::Ja) => " · 4 MiB で切った",
        (true, _, Lang::En) => " · cut at 4 MiB",
        (false, true, _) => " · binary",
        (false, false, _) => "",
    };
    match lang {
        Lang::Ja => format!("{n} 行目 · {size}{tail}"),
        Lang::En => format!("line {n} · {size}{tail}"),
    }
}

/// WACZ の中身: 索引の行から、レコードを開くボタン。
pub fn wacz_open_record(lang: Lang, path: &str, offset: u64, length: u64) -> String {
    let size = capture_deck_core::wacz::format_bytes(length);
    match lang {
        Lang::Ja => format!("このレコードを開く（{path} の {offset} から {size}）"),
        Lang::En => format!("Open this record ({path}, {size} from offset {offset})"),
    }
}

/// WACZ の中身: レコード 1 本の枠の見出し。
pub fn wacz_record_tag(lang: Lang, path: &str, offset: u64, length: u64) -> String {
    let size = capture_deck_core::wacz::format_bytes(length);
    match lang {
        Lang::Ja => format!("レコード · {path} の {offset} から {size}"),
        Lang::En => format!("record · {path}, {size} from offset {offset}"),
    }
}

/// WACZ の中身: レコードの種別（[`capture_deck_core::wacz::Record::class`] の値）の言い方。知らない種別・warcinfo・
/// 頭で分けられない resource は、そのまま。
pub fn wacz_type(lang: Lang, class: &str) -> String {
    match class {
        "response" => t(lang, "応答", "response"),
        "request" => t(lang, "要求", "request"),
        "metadata" => t(lang, "記録", "metadata"),
        "resource:snapshot" => t(lang, "写し", "snapshot"),
        "resource:frame-snapshot" => t(lang, "枠の写し", "frame snapshot"),
        "resource:screenshot" => t(lang, "節目の絵", "screenshot"),
        other => other,
    }
    .to_owned()
}

/// WACZ の中身: 種別の絞りの「すべて」（読んだ数と、本の全部の数。続きが在れば `+`）。
pub fn wacz_all(lang: Lang, shown: usize, total: Option<u64>, more: bool) -> String {
    let total = total.map_or_else(|| "?".to_owned(), |total| total.to_string());
    let plus = if more { "+" } else { "" };
    match lang {
        Lang::Ja => format!("すべて {shown}{plus} / {total}"),
        Lang::En => format!("All {shown}{plus} / {total}"),
    }
}

/// WACZ の中身: warcinfo の枠の見出し（本の何件目のレコードで、いつ書かれたか）。
pub fn wacz_warcinfo_tag(lang: Lang, record: &capture_deck_core::check::Warcinfo) -> String {
    let mut tag = match lang {
        Lang::Ja => format!("warcinfo · {} 件目のレコード", record.index),
        Lang::En => format!("warcinfo · record {}", record.index),
    };
    if let Some(date) = &record.date {
        tag.push_str(&format!(" · {date}"));
    }
    tag
}

/// WACZ の中身: 本文を欄に分けなかった warcinfo の言い方。
pub fn wacz_warcinfo_note(lang: Lang, content_type: Option<&str>) -> String {
    let kind = content_type.unwrap_or(t(lang, "無し", "none"));
    match lang {
        Lang::Ja => format!(
            "本文は欄に分けていません（Content-Type: {kind}）。分けるのは application/warc-fields の、大きすぎない本文だけです"
        ),
        Lang::En => format!(
            "The body is not split into fields (Content-Type: {kind}). Only an application/warc-fields body that is not too large is split"
        ),
    }
}

/// WACZ の中身: 選んだ名のファイルが、この WACZ に無い。
pub fn wacz_entry_gone(lang: Lang, path: &str) -> String {
    match lang {
        Lang::Ja => format!("この WACZ に、{path} は在りません"),
        Lang::En => format!("This WACZ has no {path}"),
    }
}

/// WACZ の中身: レコードの本文の言い方（字の本文は、本文そのものを出すので、ここでは、切った時の印だけ）。
pub fn wacz_body(lang: Lang, body: &capture_deck_core::wacz::Body) -> String {
    use capture_deck_core::wacz::{Body, format_bytes};
    match body {
        Body::Image { mime, bytes } => format!("{mime} · {}", format_bytes(*bytes)),
        Body::Binary { mime, bytes } => match mime {
            Some(mime) => format!("(binary · {mime} · {})", format_bytes(*bytes)),
            None => format!("(binary · {})", format_bytes(*bytes)),
        },
        Body::Text {
            truncated: true, ..
        } => t(lang, "…（64 KiB で切った）", "… (cut at 64 KiB)").to_owned(),
        Body::Text { .. } => String::new(),
        Body::Other(kind) => format!("({kind})"),
    }
}

/// 経緯: 秒の字（`3.10 秒`）。
pub fn trace_seconds(lang: Lang, ms: f64) -> String {
    let s = capture_deck_core::trace::seconds(ms);
    match lang {
        Lang::Ja => format!("{s} 秒"),
        Lang::En => format!("{s} s"),
    }
}

/// 経緯: 長さの字（1 秒未満は `23 ms`、それより上は、秒）。
pub fn trace_length(lang: Lang, ms: f64) -> String {
    use capture_deck_core::trace::Length;
    match capture_deck_core::trace::length(ms) {
        Length::Ms(n) => format!("{n} ms"),
        Length::Seconds(_) => trace_seconds(lang, ms),
        Length::None => "—".to_owned(),
    }
}

/// 経緯: 取り込みの結末の字。知らない結末は、そのまま。
pub fn trace_status(lang: Lang, status: &str) -> String {
    match status {
        "success" => t(lang, "撮れた", "Captured"),
        "timeout" => t(lang, "時間切れ", "Timed out"),
        "failed" => t(lang, "失敗", "Failed"),
        "http_error" => t(lang, "HTTP の誤り", "HTTP error"),
        other => other,
    }
    .to_owned()
}

/// 経緯: 読めない理由の字（capture-ledger の `reason`）。
pub fn trace_reason(lang: Lang, reason: &str) -> &'static str {
    match reason {
        "not-captured" => t(
            lang,
            "このページには取り込みの答えがありません（まだ撮っていない・見送った・断られた）",
            "This page has no answer from a capture (not captured yet, skipped, or refused)",
        ),
        "no-manifest" => t(
            lang,
            "取り込みの答えは在りますが、.result.json の場所が記録されていません",
            "There is an answer from a capture, but the location of its .result.json is not recorded",
        ),
        "manifest-missing" => t(
            lang,
            "記録した場所に .result.json がありません",
            "There is no .result.json at the recorded location",
        ),
        "manifest-invalid" => t(
            lang,
            ".result.json を読めません（JSON でない、または契約に合わない）",
            "Cannot read the .result.json (it is not JSON, or it does not match the contract)",
        ),
        _ => t(lang, "経緯を読めません", "Cannot read the trace"),
    }
}

/// 経緯: 読めなかった。
pub fn trace_unreadable(lang: Lang, said: &str) -> String {
    match lang {
        Lang::Ja => format!("経緯を読めません: {said}"),
        Lang::En => format!("Cannot read the trace: {said}"),
    }
}

/// 経緯: 取り込みの全体の長さ。
pub fn trace_total(lang: Lang, ms: f64) -> String {
    let took = trace_seconds(lang, ms);
    match lang {
        Lang::Ja => format!("全体 {took}"),
        Lang::En => format!("Total {took}"),
    }
}

/// 経緯: 取り込みが止まった段（と、その訳）。
pub fn trace_stopped(lang: Lang, step: &str, why: Option<&str>) -> String {
    match (lang, why) {
        (Lang::Ja, Some(why)) => format!("止まった段 {step}（{why}）"),
        (Lang::Ja, None) => format!("止まった段 {step}"),
        (Lang::En, Some(why)) => format!("stopped in step {step} ({why})"),
        (Lang::En, None) => format!("stopped in step {step}"),
    }
}

/// 経緯: 図の行の名。
pub fn trace_row(lang: Lang, row: &str) -> &'static str {
    match row {
        "seconds" => t(lang, "秒", "Seconds"),
        "steps" => t(lang, "取り込みの段", "Steps"),
        "details" => t(lang, "細部", "Details"),
        "wait" => t(lang, "待ち", "Wait"),
        "scripts" => "Capture scripts",
        "console" => "console",
        "requests" => t(lang, "要求", "Requests"),
        "snapshots" => t(lang, "写し", "Snapshots"),
        _ => t(lang, "節目の絵", "Screenshots"),
    }
}

/// 経緯: 帯の説明（`open` は、終えた行の無いスクリプト）。
pub fn trace_bar(lang: Lang, name: &str, from_ms: f64, to_ms: f64, open: bool) -> String {
    let from = trace_seconds(lang, from_ms);
    let length = trace_length(lang, to_ms - from_ms);
    match (lang, open) {
        (Lang::Ja, false) => format!("{name}（{from} から {length}）"),
        (Lang::Ja, true) => format!("{name}（{from} から 終わりの行なし）"),
        (Lang::En, false) => format!("{name} (from {from}, for {length})"),
        (Lang::En, true) => format!("{name} (from {from}, no end line)"),
    }
}

/// 経緯: 待ちの帯の説明。
pub fn trace_wait(lang: Lang, length_ms: f64, ended_by: Option<&str>) -> String {
    let length = trace_seconds(lang, length_ms);
    let ended_by = ended_by.unwrap_or("?");
    match lang {
        Lang::Ja => format!("読み込みの後の待ち（{length}・{ended_by} で終わった）"),
        Lang::En => format!("Wait after loading ({length}, ended by {ended_by})"),
    }
}

/// 経緯: 待ちの中の印の名（`load`・通信が静まった・DOM が静まった・CPU が静まった）。
pub fn trace_wait_point(lang: Lang, point: &str) -> &'static str {
    match point {
        "network" => t(lang, "通信が静まった", "Network went quiet"),
        "dom" => t(lang, "DOM が静まった", "DOM went quiet"),
        "cpu" => t(lang, "CPU が静まった", "CPU went quiet"),
        _ => "load",
    }
}

/// 経緯: 印の説明（`名（時刻）`）。
pub fn trace_point(lang: Lang, name: &str, at_ms: f64) -> String {
    let at = trace_seconds(lang, at_ms);
    match lang {
        Lang::Ja => format!("{name}（{at}）"),
        Lang::En => format!("{name} ({at})"),
    }
}

/// 経緯: 行の種類の字。知らない種類は、届いた字のまま。
pub fn trace_outcome(lang: Lang, kind: &str) -> String {
    match kind {
        "finished" => t(lang, "読み終えた", "Finished"),
        "redirected" => t(lang, "リダイレクト", "Redirected"),
        "failed" => t(lang, "失敗した", "Failed"),
        "pending" => t(lang, "終わらなかった", "Did not finish"),
        "unobservable" => t(lang, "終わりを観測できない", "End not observable"),
        "not-archived" => t(lang, "残さなかった", "Not archived"),
        "denied" => t(lang, "止めた", "Denied"),
        "evicted" => t(lang, "追うのをやめた", "Stopped tracking"),
        other => other,
    }
    .to_owned()
}

/// 経緯: 要求の説明（棒・終わらなかった・始まりの印だけ）。
pub fn trace_request(lang: Lang, url: &str, one: &capture_deck_core::trace::Request) -> String {
    use capture_deck_core::trace::Shape;
    let kind = trace_outcome(lang, &one.kind);
    let from = trace_seconds(lang, one.from_ms);
    let length = trace_length(lang, one.to_ms - one.from_ms);
    match (lang, one.shape) {
        (Lang::Ja, Shape::Bar) => format!("{kind} {url}（{from} から {length}）"),
        (Lang::Ja, Shape::Open) => format!("{kind} {url}（{from} から。終わりはありません）"),
        (Lang::Ja, Shape::Mark) => format!("{kind} {url}（始まり {from}）"),
        (Lang::En, Shape::Bar) => format!("{kind} {url} (from {from}, for {length})"),
        (Lang::En, Shape::Open) => format!("{kind} {url} (from {from}; no end)"),
        (Lang::En, Shape::Mark) => format!("{kind} {url} (started at {from})"),
    }
}

/// 経緯: 長さの無い要求の、無い訳。
pub fn trace_no_length(lang: Lang, kind: &str) -> String {
    let why = match kind {
        "pending" => t(
            lang,
            "取り込みを止めた時点で、終わっていなかった",
            "it had not finished when the capture was stopped",
        ),
        "unobservable" => t(
            lang,
            "終わりの出来事が、取り込みのページの側に届かない",
            "its end event does not reach the captured page's side",
        ),
        "not-archived" | "denied" => t(
            lang,
            "残さないと決めた交信の応答の事実は、行に書かない",
            "what the response said in an exchange we decided not to keep is not written to the line",
        ),
        "evicted" => t(
            lang,
            "進行中の要求が上限を超えたので、追うのをやめた",
            "too many requests were in flight, so it was no longer tracked",
        ),
        _ => t(
            lang,
            "失敗した時刻が届かなかった",
            "the time of the failure did not arrive",
        ),
    };
    match lang {
        Lang::Ja => format!("ありません（{why}）"),
        Lang::En => format!("None ({why})"),
    }
}

/// 経緯: 長さの内訳の欄の名（[`capture_deck_core::trace::TIMING_PARTS`] の順。7 つ目は、残り）。
pub fn trace_timing(lang: Lang, at: usize) -> &'static str {
    match at {
        0 => t(lang, "名前を引く", "DNS lookup"),
        1 => t(lang, "繋ぐ", "Connect"),
        2 => "TLS",
        3 => t(lang, "送る", "Send"),
        4 => t(lang, "応答を待つ", "Wait for the response"),
        5 => t(lang, "受け取る", "Receive"),
        _ => t(
            lang,
            "ほか（送り出す前の待ち・BrowserHive が止めていた時間）",
            "Other (queued before sending; held by BrowserHive)",
        ),
    }
}

/// 経緯: 要求の、呼び出し元の字。
pub fn trace_initiator(lang: Lang, initiator: &capture_deck_core::trace::Initiator) -> String {
    let kind = &initiator.kind;
    match (lang, &initiator.url, initiator.line) {
        (Lang::Ja, Some(url), Some(line)) => format!("{kind}（{url} の {line} 行目）"),
        (Lang::En, Some(url), Some(line)) => format!("{kind} ({url}, line {line})"),
        (Lang::Ja, Some(url), None) => format!("{kind}（{url}）"),
        (Lang::En, Some(url), None) => format!("{kind} ({url})"),
        (_, None, _) => kind.clone(),
    }
}

/// 経緯: 絵を残さなかった理由の字。知らない理由は、届いた字のまま。理由の無い項目は、「書かれていない」。
pub fn trace_shot_skip(lang: Lang, skipped: &str) -> String {
    match skipped {
        "disabled" => t(
            lang,
            "BrowserHive が絵を撮る設定になっていない（--stage-screenshots が切）",
            "BrowserHive is not set to take screenshots (--stage-screenshots is off)",
        ),
        "secret" => t(
            lang,
            "取り込みにシークレットを渡した（値が写りうるので、絵を残さない）",
            "the capture was given a secret (its value could show, so no screenshot is kept)",
        ),
        "withheld" => t(
            lang,
            "方針が文書・画像・メディアを伏せた（伏せた物が写りうるので、絵を残さない）",
            "a policy withheld a document, an image or media (what was withheld could show, so no screenshot is kept)",
        ),
        "task-budget" => t(
            lang,
            "絵を足すと、取り込みが残すバイトの上限（maxTaskBytes）を超える",
            "keeping the screenshot would put the capture over its byte limit (maxTaskBytes)",
        ),
        "failed" => t(
            lang,
            "撮れなかった（1 枚 2 秒の内に撮れなかったか、先の 1 枚を諦めた後で試さなかった）",
            "it could not be taken (not within 2 seconds, or not tried after an earlier screenshot was given up)",
        ),
        "" => t(lang, "理由は書かれていない", "no reason is given"),
        other => other,
    }
    .to_owned()
}

/// 経緯: 絵の無い時点の 1 行（時点が無ければ、どの時点にも無い）。
pub fn trace_no_shot(lang: Lang, stage: Option<&str>, skipped: &str) -> String {
    let why = trace_shot_skip(lang, skipped);
    match (lang, stage) {
        (Lang::Ja, None) => format!("絵はありません —— {why}"),
        (Lang::Ja, Some(stage)) => format!("{stage} の絵はありません —— {why}"),
        (Lang::En, None) => format!("No screenshots: {why}"),
        (Lang::En, Some(stage)) => format!("No screenshot at {stage}: {why}"),
    }
}

/// 経緯: 乱数の記録の 1 項目。頼まなかった取り込み（`not-requested`）は、何も足さない。
pub fn trace_random(lang: Lang, random: &capture_deck_core::trace::Random) -> Option<String> {
    use capture_deck_core::trace::Random;
    Some(match (random, lang) {
        (Random::Recorded { draws, truncated }, Lang::Ja) => format!(
            "乱数を {} 回記録した{}",
            grouped(*draws as u64),
            if *truncated {
                "（欠けがありうる）"
            } else {
                ""
            }
        ),
        (Random::Recorded { draws, truncated }, Lang::En) => format!(
            "{} random values recorded{}",
            grouped(*draws as u64),
            if *truncated {
                " (may be incomplete)"
            } else {
                ""
            }
        ),
        (Random::NotRecorded { skipped }, _) => match skipped.as_str() {
            "not-requested" => return None,
            "withheld" => t(
                lang,
                "乱数は記録していない（文書を伏せたので残さない）",
                "random values not kept (the document was withheld)",
            )
            .to_owned(),
            "failed" => t(
                lang,
                "乱数を記録できなかった",
                "random values could not be recorded",
            )
            .to_owned(),
            other => {
                let why = if other.is_empty() {
                    t(lang, "理由は書かれていない", "no reason is given")
                } else {
                    other
                };
                match lang {
                    Lang::Ja => format!("乱数は記録していない（{why}）"),
                    Lang::En => format!("random values not recorded ({why})"),
                }
            }
        },
    })
}

/// 経緯: WACZ の索引が長すぎて、絵の位置を、引ききれなかった。
pub fn trace_index_too_long(lang: Lang, lines: u64) -> String {
    let lines = grouped(lines);
    match lang {
        Lang::Ja => format!("WACZ の索引が {lines} 行を超えたので、残りは読んでいません"),
        Lang::En => format!("The WACZ index is longer than {lines} lines; the rest was not read"),
    }
}

/// 経緯: WACZ の索引を、読めなかった。
pub fn trace_index_unreadable(lang: Lang, said: &str) -> String {
    match lang {
        Lang::Ja => format!("WACZ の索引を読めません: {said}"),
        Lang::En => format!("Could not read the WACZ index: {said}"),
    }
}

/// 経緯: 失敗の時点の絵を、出さない訳。
pub fn trace_failure_shot(lang: Lang, shot: &capture_deck_core::trace::FailureShot) -> String {
    use capture_deck_core::trace::FailureShot;
    match (shot, lang) {
        (FailureShot::Image(bytes), Lang::Ja) => {
            format!("image/webp · {} バイト", grouped(bytes.len() as u64))
        }
        (FailureShot::Image(bytes), Lang::En) => {
            format!("image/webp · {} bytes", grouped(bytes.len() as u64))
        }
        (FailureShot::NotWebp(kind), Lang::Ja) => {
            format!("失敗の時点の絵を出しません（形式が image/webp ではありません: {kind}）")
        }
        (FailureShot::NotWebp(kind), Lang::En) => format!(
            "The screenshot at the failure is not shown (its type is not image/webp: {kind})"
        ),
        (FailureShot::Invalid, _) => t(
            lang,
            "失敗の時点の絵を出しません（中身が、WebP の絵ではありません）",
            "The screenshot at the failure is not shown (its content is not a WebP image)",
        )
        .to_owned(),
    }
}

/// 経緯: 画面の下の注（どの時計で置いたか・終わりを観測できない要求・署名の下に無い事）。
pub fn trace_notes(lang: Lang) -> [&'static str; 3] {
    [
        t(
            lang,
            "要求の棒は、BrowserHive が答えに載せた行（trace）から描いています。始まりは取り込みの段の帯と同じ軸に置いてあり、長さには BrowserHive が要求と応答を止めていた時間を含みます。",
            "The request bars are drawn from the lines BrowserHive put in its answer (the trace). A start is placed on the same axis as the step bars, and a length includes the time BrowserHive held the request and the response.",
        ),
        t(
            lang,
            "「終わりを観測できない」は、終わらなかったのではなく、終わりの出来事が取り込みのページの側に届かない要求です（別サイトのフレームの文書・dedicated worker の script）。長さを持たず、「終わらなかった」には数えません。",
            "\"End not observable\" is not a request that failed to finish: its end event does not reach the captured page's side (the document of a cross-site frame, the script of a dedicated worker). It has no length and is not counted as \"Did not finish\".",
        ),
        t(
            lang,
            "この画面は、保管庫の .result.json を読んで並べた物で、署名の下にありません。同じ行は、BrowserHive WACZ の中の trace/events.jsonl にも在ります（BrowserHive v30.1.0 から）。示すための正は、WACZ の中の記録です。",
            "This view lays out what it read from the .result.json in the store, and it is not under the signature. The same lines are also inside the BrowserHive WACZ, in trace/events.jsonl (from BrowserHive v30.1.0). What stands as the record is what is inside the WACZ.",
        ),
    ]
}

/// クロールの詳細: リンクの数（`12 本`）。
pub fn decided_urls(lang: Lang, n: f64) -> String {
    let n = grouped(n as u64);
    match lang {
        Lang::Ja => format!("{n} 本"),
        Lang::En => format!("{n} links"),
    }
}

/// クロールの詳細: 落とした訳（規則の番号・どれにも当たらない・robots.txt）。
pub fn decided_why(lang: Lang, why: capture_deck_core::decisions::Why) -> String {
    use capture_deck_core::decisions::Why;
    match (why, lang) {
        (Why::Robots, _) => "robots.txt".to_owned(),
        (Why::Rule(0.0), _) => t(lang, "どれにも当たらない", "Matched no rule").to_owned(),
        (Why::Rule(rule), Lang::Ja) => format!("規則 {rule}"),
        (Why::Rule(rule), Lang::En) => format!("Rule {rule}"),
    }
}

/// クロールの詳細: robots.txt の、当たった行の字（頭と、組の注）。robots.txt の字は、相手の site の物なので、訳さない。
pub fn robots_line(lang: Lang, line: &capture_deck_core::decisions::RobotsLine) -> String {
    use capture_deck_core::decisions::LineHead;
    let (head, group) = capture_deck_core::decisions::line_text(line);
    let head = match (head, lang) {
        (LineHead::Unrecorded, _) => t(
            lang,
            "記録なし（このバージョンより前）",
            "not recorded (before this version)",
        )
        .to_owned(),
        (LineHead::None, _) => t(
            lang,
            "当たった行なし（robots.txt と scheme の違う URL）",
            "no matching line (a URL whose scheme differs from the robots.txt)",
        )
        .to_owned(),
        (LineHead::Hit { line, rule }, Lang::Ja) => format!("{line} 行目 {rule}"),
        (LineHead::Hit { line, rule }, Lang::En) => format!("line {line} {rule}"),
    };
    match (group, lang) {
        (None, _) => head,
        (Some((group, agents, token)), Lang::Ja) => {
            format!("{head}（組 {group} 行目 {agents}・照らした名 {token}）")
        }
        (Some((group, agents, token)), Lang::En) => {
            format!("{head} (group at line {group} {agents}; matched as {token})")
        }
    }
}

/// クロールの詳細: robots.txt を読んだ結果の字（何が起きたか・どう撮ったか）。知らない結果は、届いた字のまま。
pub fn robots_read(
    lang: Lang,
    read: &capture_deck_core::decisions::Fetch,
) -> (String, &'static str) {
    let status = read
        .http_status
        .map(|status| status.to_string())
        .unwrap_or_default();
    let anyway = t(lang, "制限なしとして撮った", "captured as if unrestricted");
    match (read.outcome.as_str(), lang) {
        ("fetched", Lang::Ja) => (format!("取れた（{status}）"), "規則のとおり"),
        ("fetched", Lang::En) => (format!("fetched ({status})"), "obeyed the rules"),
        ("missing", Lang::Ja) => (
            format!("無かった（HTTP {status}）"),
            "制限なし（RFC 9309 のとおり）",
        ),
        ("missing", Lang::En) => (
            format!("not there (HTTP {status})"),
            "unrestricted (as RFC 9309 says)",
        ),
        ("server-error", Lang::Ja) => (format!("読めなかった（HTTP {status}）"), anyway),
        ("server-error", Lang::En) => (format!("could not be read (HTTP {status})"), anyway),
        ("unreachable", _) => (
            t(
                lang,
                "届かなかった（時間切れ・接続の失敗）",
                "unreachable (timeout or connection failure)",
            )
            .to_owned(),
            anyway,
        ),
        ("not-read", _) => (
            t(lang, "読まなかった（設定）", "not read (by configuration)").to_owned(),
            t(
                lang,
                "robots.txt を見ずに撮った",
                "captured without looking at robots.txt",
            ),
        ),
        (other, _) => (other.to_owned(), ""),
    }
}

/// クロールの詳細: robots.txt を読んだ結果の行の、「全文」のボタンの名（どの段の・どのホストの読みか）。
pub fn robots_full(lang: Lang, read: &capture_deck_core::decisions::Fetch) -> String {
    let (depth, host) = (read.depth, &read.hostname);
    match lang {
        Lang::Ja => format!("段 {depth} {host} の全文"),
        Lang::En => format!("Full text for level {depth} {host}"),
    }
}

/// クロールの詳細: robots.txt の全文の、頭の 1 行（どの robots.txt を、いつ・何で照らしたか）。`depth` が偽なら、段を
/// 出さない（当たった行の束は、段を跨ぐ）。`at` は、取った時刻の字（端末の暦）。
pub fn robots_head(
    lang: Lang,
    read: &capture_deck_core::decisions::Fetch,
    depth: bool,
    at: &str,
) -> String {
    let url = format!("{}/robots.txt", read.origin);
    let status = read
        .http_status
        .map(|status| status.to_string())
        .unwrap_or_default();
    let token = read.token.as_deref().unwrap_or("");
    let level = match (depth, lang) {
        (true, Lang::Ja) => format!("段 {}・", read.depth),
        (true, Lang::En) => format!("level {}, ", read.depth),
        (false, _) => String::new(),
    };
    let mut head = match lang {
        Lang::Ja => format!("{url} — {level}{at} に取った・HTTP {status}・照らした名 {token}"),
        Lang::En => format!("{url} — {level}fetched {at}, HTTP {status}, matched as {token}"),
    };
    if read.truncated == Some(true) {
        let bytes = grouped(read.body_bytes.unwrap_or(0.0) as u64);
        head.push_str(&match lang {
            Lang::Ja => format!("・500 KiB で切った（元は {bytes} バイト）"),
            Lang::En => format!(", cut at 500 KiB ({bytes} bytes originally)"),
        });
    }
    head
}

/// クロールの詳細: いちばん新しい段を、Windmill に送り直した様子（諦めた段は、送った回数）。最後の誤りを添える。
pub fn resend(lang: Lang, resend: &capture_deck_core::ledger::Resend) -> String {
    let (depth, count) = (resend.depth, resend.count);
    let said = match (resend.abandoned, lang) {
        (true, Lang::Ja) => format!("段 {depth} を Windmill に渡せず諦めた（{count} 回送った）"),
        (true, Lang::En) => {
            format!("gave up handing level {depth} to Windmill (sent {count} times)")
        }
        (false, Lang::Ja) => format!("段 {depth} を Windmill に送り直し {count} 回"),
        (false, Lang::En) => format!("level {depth} re-sent to Windmill {count} times"),
    };
    match (&resend.error, lang) {
        (None, _) => said,
        (Some(error), Lang::Ja) => format!("{said}。最後の誤り: {error}"),
        (Some(error), Lang::En) => format!("{said}. Last error: {error}"),
    }
}

/// クロールの様子: 1 つの WACZ に包んで落とす link の説明。
pub fn pack_about(lang: Lang, count: u32) -> String {
    match lang {
        Lang::Ja => format!(
            "クロールの WACZ {count} 本を、バイトのまま包んだ 1 つの file（.multi.wacz）に落とします。開けるのは Web Capture（capture-player・Mac のアプリ）です。外は署名していません（中の WACZ の署名は、1 本ずつ確かめます）。"
        ),
        Lang::En => format!(
            "Downloads the crawl's {count} WACZ files, byte for byte, wrapped in one file (.multi.wacz). Web Capture (capture-player, the Mac app) opens it. The wrapper is not signed (the signature of each WACZ inside is checked one by one)."
        ),
    }
}

/// クロールの様子: 本数が多くて、1 つの WACZ に包めない。
pub fn pack_too_many(lang: Lang, count: u32, limit: u32) -> String {
    match lang {
        Lang::Ja => format!("1 つの WACZ: {count} 本で落とせない（上限 {limit} 本）"),
        Lang::En => format!("One WACZ: {count} files is too many to download (limit {limit})"),
    }
}

/// 「新しいクロール」: 走らせるものの欄の見出し。既定のままか・走る本数・このクロール専用の script を書いたか。
pub fn run_header(lang: Lang, default: bool, live: usize, inline: bool) -> String {
    let said = match (default, lang) {
        (true, Lang::Ja) => format!("既定のまま・{live} 本が走る"),
        (true, Lang::En) => format!("defaults, {live} will run"),
        (false, Lang::Ja) => format!("{live} 本が走る（既定から替えた）"),
        (false, Lang::En) => format!("{live} will run (changed from the defaults)"),
    };
    match (inline, lang) {
        (false, Lang::Ja) => format!("Capture scripts と TypeScript — {said}"),
        (false, Lang::En) => format!("Capture scripts and TypeScript — {said}"),
        (true, Lang::Ja) => {
            format!("Capture scripts と TypeScript — {said}・このクロール専用の script あり")
        }
        (true, Lang::En) => {
            format!("Capture scripts and TypeScript — {said}, with a one-off script")
        }
    }
}

/// 送る本文が、書く道の上限を越えた（送らない）。
pub fn start_too_large(lang: Lang, bytes: usize, limit: usize) -> String {
    let (over, limit) = (
        grouped(bytes.saturating_sub(limit) as u64),
        grouped(limit as u64),
    );
    match lang {
        Lang::Ja => {
            format!("本文が上限（{limit} バイト）を {over} バイト超えています。始められません")
        }
        Lang::En => format!(
            "The body is {over} bytes over the limit ({limit} bytes). The crawl cannot start"
        ),
    }
}

/// 登録済みの capture scripts の一覧を、読めていないので、このクロール専用の script を入れては、始められない。
pub fn run_unread(lang: Lang) -> &'static str {
    t(
        lang,
        "登録済みの capture scripts の一覧を読めていないので、このクロール専用の script を入れては始められません（一覧が無いまま送ると、既定の capture scripts が外れます）。一覧を読み直すか、TypeScript の欄を空にしてください",
        "The list of registered capture scripts has not been read, so a crawl with a one-off script cannot start (sending without the list would drop the default capture scripts). Reload the list or empty the TypeScript field",
    )
}

/// 走る順の中の、このクロール専用の script の行の名。
pub fn run_inline_row(lang: Lang) -> &'static str {
    t(lang, "このクロール専用の script", "The one-off script")
}

/// 走る列の、走る行（番号と名）。
pub fn run_row(n: usize, name: &str) -> String {
    format!("{n}. {name}")
}

/// 走る列の行を動かすボタンの説明。
pub fn run_move(lang: Lang, name: &str, up: bool) -> String {
    match (up, lang) {
        (true, Lang::Ja) => format!("{name} を上へ移す"),
        (true, Lang::En) => format!("Move {name} up"),
        (false, Lang::Ja) => format!("{name} を下へ移す"),
        (false, Lang::En) => format!("Move {name} down"),
    }
}

/// 走る列の、走らない行（人が付けたのに、起点に合わない、サイト用の capture script）。
pub fn run_stranded(lang: Lang, id: &str, sites: &[String]) -> String {
    let sites = sites.join("・");
    match lang {
        Lang::Ja => format!("— {id}　走らない: 起点に {sites} がありません"),
        Lang::En => format!("— {id}: will not run; no seed is on {sites}"),
    }
}

/// 選ぶ列の、capture script の名（id とバージョン）。
pub fn run_pick(id: &str, version: u32) -> String {
    format!("{id} v{version}")
}

/// 選ぶ列の、capture script を読む link。
pub fn run_read(lang: Lang, id: &str) -> String {
    match lang {
        Lang::Ja => format!("{id} を読む"),
        Lang::En => format!("Read {id}"),
    }
}

/// 対象サイトの印（サイト用の capture script）。
pub fn run_sites(lang: Lang, sites: &[String]) -> String {
    let sites = sites.join("・");
    match lang {
        Lang::Ja => format!("{sites} 用"),
        Lang::En => format!("for {sites}"),
    }
}

/// サイト用の capture script を、選べない訳。
pub fn run_off_seed(lang: Lang, no_seeds: bool, sites: &[String]) -> String {
    let sites = sites.join("・");
    match (no_seeds, lang) {
        (true, Lang::Ja) => "起点を書くと選べます".to_owned(),
        (true, Lang::En) => "Write a seed to choose this".to_owned(),
        (false, Lang::Ja) => format!("起点に {sites} がありません"),
        (false, Lang::En) => format!("No seed is on {sites}"),
    }
}

/// 登録済みの capture scripts の一覧を、読めなかった。
pub fn run_catalogue_unreadable(lang: Lang, said: &str) -> String {
    match lang {
        Lang::Ja => format!("登録済みの capture scripts を読めません: {said}"),
        Lang::En => format!("Could not read the registered capture scripts: {said}"),
    }
}

/// 欄の下の 1 行: TypeScript の行の数・送る本文の大きさ・上限に対する割合。上限を越えたら、始められない、と言う。
pub fn run_size(lang: Lang, size: &capture_deck_core::run::Size, limit: Option<usize>) -> String {
    let (lines, bytes) = (grouped(size.lines as u64), grouped(size.bytes as u64));
    match (limit, size.percent, lang) {
        (Some(limit), _, _) if size.over => start_too_large(lang, size.bytes, limit),
        (_, Some(percent), Lang::Ja) => {
            format!("{lines} 行 · 本文 {bytes} バイト · 上限の {percent}%")
        }
        (_, Some(percent), Lang::En) => {
            format!("{lines} lines · body {bytes} bytes · {percent}% of the limit")
        }
        (_, None, Lang::Ja) => format!("{lines} 行 · 本文 {bytes} バイト"),
        (_, None, Lang::En) => format!("{lines} lines · body {bytes} bytes"),
    }
}

/// 書きかけの TypeScript の宣言を、確かめられなかった。
pub fn run_check_failed(lang: Lang, said: &str) -> String {
    match lang {
        Lang::Ja => format!("宣言を確かめられません（{said}）"),
        Lang::En => format!("Could not check the declarations ({said})"),
    }
}

/// 書きかけの確かめが言った、欄が出ない訳（code と文）の並び。
pub fn run_blocking(lang: Lang, blocking: &[(String, String)]) -> String {
    blocking
        .iter()
        .map(|(code, message)| format!("{code}: {message}"))
        .collect::<Vec<_>>()
        .join(t(lang, " ／ ", " / "))
}

/// シークレットの値を、WARC に残すかの印と、その説明。
pub fn run_keeping(
    lang: Lang,
    keeping: &capture_deck_core::run::Keeping,
) -> (String, &'static str) {
    use capture_deck_core::run::Keeping;
    match keeping {
        Keeping::Keep => (
            t(lang, "WARC に残す（keep）", "kept in the WARC (keep)").to_owned(),
            t(
                lang,
                "値は WARC の通信の記録（request・response・metadata と、その URL）に値のまま残る",
                "The value stays as is in the WARC's records of the exchange (request, response, metadata and their URLs)",
            ),
        ),
        Keeping::Hide => (
            t(lang, "WARC で隠す", "hidden in the WARC").to_owned(),
            t(
                lang,
                "値は BrowserHive の WARC で *** に置き換わる",
                "The value is replaced with *** in BrowserHive's WARC",
            ),
        ),
        Keeping::Other(other) => (other.clone(), ""),
    }
}

/// シークレットの列の後ろの注。
pub fn run_secrets_note(lang: Lang) -> &'static str {
    t(
        lang,
        "値はここには書きません。Windmill の変数 f/waggle_secrets/<名前> に人が置き、capture-ledger が在るかを確かめます",
        "Values are not written here. A person puts them in the Windmill variable f/waggle_secrets/<name>, and capture-ledger checks that they exist",
    )
}

/// クロールごとの値の欄の注。
pub fn run_values_note(lang: Lang) -> &'static str {
    t(
        lang,
        "選んだ capture scripts と、このクロール専用の script が宣言した変数が並びます。値は文字列です。任意の欄は、空なら送りません（capture script は undefined を読む）。必須の欄が空なら、capture-ledger が 400 で名指します。",
        "The variables declared by the chosen capture scripts and the one-off script. Values are strings. An empty optional field is not sent (the capture script reads undefined). If a required field is empty, capture-ledger names it with a 400.",
    )
}

/// このクロール専用の script の欄の注。
pub fn run_inline_note(lang: Lang) -> &'static str {
    t(
        lang,
        "strict の TypeScript として型を検査します（最初の段の compile）。束ねた JavaScript は「型を検査しない」で（1 行目に // @ts-nocheck が入る）。defineParams で宣言した変数は、「クロールごとの値」に欄が出ます。export は書けません。名前の綴りは、capture-ledger が確かめます。",
        "Checked as strict TypeScript (compiled at the first level). For bundled JavaScript, tick \"Skip type checking\" (puts // @ts-nocheck on line 1). Variables declared with defineParams get a field under \"Per-crawl values\". export is not allowed. capture-ledger checks the spelling of the name.",
    )
}

/// 「欄に戻す」の TypeScript を、読めなかった。
pub fn run_back_failed(lang: Lang, said: &str) -> String {
    match lang {
        Lang::Ja => format!("欄に戻せません: {said}"),
        Lang::En => format!("Could not put it back in the form: {said}"),
    }
}

/// Capture scripts の画面: 新しいクロールの欄に、書きかけが在る（置き換えるかを訊く）。
pub fn run_replace_ask(lang: Lang, lines: usize) -> String {
    let lines = grouped(lines as u64);
    match lang {
        Lang::Ja => {
            format!("新しいクロールの欄に、書きかけの TypeScript（{lines} 行）があります。")
        }
        Lang::En => {
            format!("The new-crawl form holds unfinished TypeScript ({lines} lines).")
        }
    }
}

/// 下敷きにした後の知らせ: 何を写したか・id を替えた行・元を外した事・隠す選び・対象サイトが付かない事。
pub fn run_template(
    lang: Lang,
    (id, version): (&str, u32),
    changed: &[usize],
    name: &str,
    doc: &capture_deck_core::reading::Doc,
) -> String {
    let lines = changed
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join("・");
    let sites = doc.sites.join("・");
    let mut said = Vec::new();
    match lang {
        Lang::Ja => {
            said.push(format!("下敷き: {id} v{version} を写しました。"));
            said.push(if changed.is_empty() {
                "id を替える所はありませんでした。".to_owned()
            } else {
                format!("{lines} 行目の id を inline-{name} に替えました。")
            });
            said.push(format!(
                "登録済みの {id} は外しました（両方走ると 2 回走ります）。"
            ));
            if doc.hidden {
                said.push("「中身をアーカイブに残さない」を入れました。".to_owned());
            }
            if !doc.sites.is_empty() {
                said.push(format!(
                    "対象サイト（{sites}）は写しに付きません。このクロール専用の script は、どの起点でも走ります。"
                ));
            }
            said.concat()
        }
        Lang::En => {
            said.push(format!("Template: copied {id} v{version}."));
            said.push(if changed.is_empty() {
                "There was no id to replace.".to_owned()
            } else {
                format!("Replaced the id on line {lines} with inline-{name}.")
            });
            said.push(format!(
                "Unticked the registered {id} (both would run it twice)."
            ));
            if doc.hidden {
                said.push("Ticked \"Keep the contents out of the archive\".".to_owned());
            }
            if !doc.sites.is_empty() {
                said.push(format!(
                    "The target sites ({sites}) do not carry over. A one-off script runs on any seed."
                ));
            }
            said.join(" ")
        }
    }
}

/// クロールの詳細: 走らせた capture script 1 本の説明（登録済みの物は、バージョンと走る時。このクロール専用の物は、走る時と
/// 大きさ）。
pub fn ran_about(lang: Lang, ran: &capture_deck_core::ledger::Ran) -> String {
    let phase = &ran.phase;
    match (&ran.inline, ran.version, lang) {
        (Some((_, bytes)), _, Lang::Ja) => {
            format!("このクロール専用・{phase}・{} バイト", grouped(*bytes))
        }
        (Some((_, bytes)), _, Lang::En) => {
            format!("one-off · {phase} · {} bytes", grouped(*bytes))
        }
        (None, Some(version), Lang::Ja) => format!("登録 v{version}・{phase}"),
        (None, Some(version), Lang::En) => format!("registered v{version} · {phase}"),
        (None, None, Lang::Ja) => format!("登録・{phase}"),
        (None, None, Lang::En) => format!("registered · {phase}"),
    }
}

/// クロールの詳細: 中身を、アーカイブに残さなかった capture script の、アーカイブでの名前。
pub fn ran_hidden(lang: Lang, alias: Option<&str>) -> String {
    let alias = alias.unwrap_or("—");
    match lang {
        Lang::Ja => {
            format!("中身はアーカイブに残していない（アーカイブでの名前は {alias}）")
        }
        Lang::En => {
            format!("contents kept out of the archive (its name in the archive is {alias})")
        }
    }
}

/// クロールの詳細: 型の誤りを、取り直せなかった。
pub fn diag_trouble(lang: Lang, said: &str) -> String {
    match lang {
        Lang::Ja => format!("型の誤りを取り直せません: {said}"),
        Lang::En => format!("Could not fetch the type errors again: {said}"),
    }
}

/// クロールの詳細: 型の誤りを取り直す道が、capture-ledger に無い（ts-compile の宛先の無い配備）。
pub fn diag_no_route(lang: Lang) -> &'static str {
    t(
        lang,
        "404 — この capture-ledger では、型の誤りを取り直せません（ts-compile の宛先の無い配備）",
        "404 — this capture-ledger cannot fetch the type errors again (a deployment without a ts-compile address)",
    )
}

/// クロールの詳細: 取り直すと、今の組み合わせは、型を通る。
pub fn diag_clean(lang: Lang, typescript: &str) -> String {
    match lang {
        Lang::Ja => {
            format!("取り直すと、いまの組み合わせは型を通ります（TypeScript {typescript}）")
        }
        Lang::En => format!(
            "Fetched again, the combination now passes the type check (TypeScript {typescript})"
        ),
    }
}

/// クロールの詳細: 取り直した、型の誤りの見出し。
pub fn diag_title(lang: Lang, typescript: &str, count: usize) -> String {
    match lang {
        Lang::Ja => format!(
            "型の誤り（組み合わせを ts-compile-service に送り直した。TypeScript {typescript}・{count} 件）"
        ),
        Lang::En => format!(
            "Type errors (the combination sent to ts-compile-service again; TypeScript {typescript}, {count})"
        ),
    }
}

/// クロールの詳細: 必須の変数が、渡されていない（TypeScript の誤りではない）。
pub fn diag_lacks(lang: Lang) -> &'static str {
    t(
        lang,
        "必須の変数が渡されていません。値を渡して始め直してください",
        "A required variable was not passed. Pass a value and start again",
    )
}

/// 「直し方を訊く」のボタンの字（訊いている間・もう訊いた後・初め）。
pub fn fix_ask(lang: Lang, name: &str, asking: bool, again: bool) -> String {
    match (asking, again, lang) {
        (true, _, Lang::Ja) => format!("{name} の直し方を訊いています…"),
        (true, _, Lang::En) => format!("Asking how to fix {name}…"),
        (false, true, Lang::Ja) => format!("{name} の直し方をもう 1 度訊く"),
        (false, true, Lang::En) => format!("Ask how to fix {name} again"),
        (false, false, Lang::Ja) => format!("{name} の直し方を訊く"),
        (false, false, Lang::En) => format!("Ask how to fix {name}"),
    }
}

/// 使った回数と費用（Claude を呼んだ答えにだけ、在る）。括弧まで含めた字（無ければ、空）。
pub fn fix_spent(lang: Lang, spent: &capture_deck_core::fix::Spent) -> String {
    let mut parts = Vec::new();
    if let Some(rounds) = spent.rounds {
        parts.push(match lang {
            Lang::Ja => format!("{rounds} 往復"),
            Lang::En => format!("{rounds} rounds"),
        });
    }
    if let Some(usd) = spent.usd {
        parts.push(format!("${}", to_fixed(usd, 4)));
    }
    match (parts.is_empty(), lang) {
        (true, _) => String::new(),
        (false, Lang::Ja) => format!("（{}）", parts.join("・")),
        (false, Lang::En) => format!(" ({})", parts.join(", ")),
    }
}

/// 直し方の答え（通った直し）の 1 行。
pub fn fix_passed(lang: Lang, fixed: &capture_deck_core::fix::Fixed) -> String {
    let spent = fix_spent(lang, &fixed.spent);
    match (&fixed.compiled, lang) {
        (None, Lang::Ja) => format!("型の検査に通った直し{spent}"),
        (None, Lang::En) => format!("A fix that passed the type check{spent}"),
        (Some((typescript, host)), Lang::Ja) => {
            format!("TypeScript {typescript}・受け皿の型 {host} の検査に通った直し{spent}")
        }
        (Some((typescript, host)), Lang::En) => format!(
            "A fix that passed the check with TypeScript {typescript} and host types {host}{spent}"
        ),
    }
}

/// 直し方を訊く道が、capture-ledger に無い（Claude の鍵の無い配備）。
pub fn fix_no_route(lang: Lang) -> &'static str {
    t(
        lang,
        "404 — この capture-ledger では直し方を訊けません（Claude の鍵の無い配備）。Claude は呼んでいません",
        "404 — this capture-ledger cannot be asked for a fix (a deployment without a Claude key). Claude was not called",
    )
}

/// 直し方の頼みを断られた。`budget` は、この月に使った額と、上限（月の上限で断られた時）。
pub fn fix_refused(
    lang: Lang,
    status: u16,
    said: Option<&str>,
    budget: Option<(f64, f64)>,
    spent: &capture_deck_core::fix::Spent,
) -> String {
    match budget {
        Some(_) => history_summary_refused(lang, status, said, budget),
        None => format!(
            "{}{}",
            history_summary_refused(lang, status, said, None),
            fix_spent(lang, spent)
        ),
    }
}

/// 直した誤り 1 件の訳。
pub fn fix_note(lang: Lang, note: &capture_deck_core::fix::Note) -> String {
    let (code, line, why) = (&note.code, &note.line, &note.why);
    match lang {
        Lang::Ja => format!("{code}（{line} 行目）: {why}"),
        Lang::En => format!("{code} (line {line}): {why}"),
    }
}

/// 差分の、置き換えた範囲の見出し（元の行の番号）。
pub fn fix_hunk(lang: Lang, from: u32, to: u32) -> String {
    match (from == to, lang) {
        (true, Lang::Ja) => format!("{from} 行目"),
        (true, Lang::En) => format!("Line {from}"),
        (false, Lang::Ja) => format!("{from}〜{to} 行目"),
        (false, Lang::En) => format!("Lines {from}–{to}"),
    }
}

/// 断った案の訳の並び。
pub fn fix_refusals(lang: Lang, refusals: &[String]) -> String {
    match lang {
        Lang::Ja => format!("断った案: {}", refusals.join(" ／ ")),
        Lang::En => format!("Rejected attempts: {}", refusals.join(" / ")),
    }
}

/// 直したバージョンの下の注。
pub fn fix_only_types(lang: Lang) -> &'static str {
    t(
        lang,
        "確かめたのは型だけです。動きは差分を読み、撮って確かめてください",
        "Only the types were checked. Read the diff and capture to confirm the behaviour",
    )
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
