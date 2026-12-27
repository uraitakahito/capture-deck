//! サインインの途中（[`Pending`]）と、セッション（[`Sessions`]）。どちらもメモリに持つ（セッションを file にも写す道は、
//! [`super::store`]）。
use std::collections::HashMap;
use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use capture_deck_core::screen::is_back_path;
use sha2::{Digest, Sha256};

use super::store::Row;

/// サインインの途中（authorize へ回してから callback に戻るまで）を覚えておく長さ（ミリ秒）。
pub const PENDING_MS: u64 = 10 * 60 * 1000;
/// 覚えておくサインインの途中の数。超えたら、古い物から捨てる。
pub const MAX_PENDING: usize = 256;
/// セッションの寿命（ミリ秒）。refresh token の寿命の既定（Floci・Cognito とも 30 日）で、起点はサインインの時刻。
pub const SESSION_MS: u64 = 30 * 24 * 60 * 60 * 1000;
/// 持つセッションの数。超えたら、サインインの古い物から捨てる。
pub const MAX_SESSIONS: usize = 64;

/// 乱数の byte を書く手（本物は OS の乱数。試験は決まった並び）。
pub type Random<'a> = &'a mut dyn FnMut(&mut [u8]);

/// OS の乱数で `bytes` を埋める。取れなければ panic する（弱い乱数で続けない）。
pub fn os_random(bytes: &mut [u8]) {
    getrandom::fill(bytes).expect("OS の乱数を取れない");
}

/// `count` byte の乱数を、base64url（詰め物なし）の字にする。
fn token(random: Random<'_>, count: usize) -> String {
    let mut bytes = vec![0u8; count];
    random(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// 人に見せない字（token・verifier）。`Debug` に中身を出さない（記録や誤りの文に、うっかり載らない）。
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// 中身。送る所（IdP・上流）でだけ使う。
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(…)")
    }
}

/// PKCE の verifier と、その S256 の challenge（RFC 7636）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pkce {
    pub verifier: Secret,
    pub challenge: String,
}

impl Pkce {
    /// 32 byte の乱数から作る（verifier は 43 字）。
    pub fn new(random: Random<'_>) -> Self {
        Self::from_verifier(token(random, 32))
    }

    /// 決まった verifier から作る。
    pub fn from_verifier(verifier: String) -> Self {
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        Self {
            verifier: Secret::new(verifier),
            challenge,
        }
    }
}

/// サインインの途中 1 つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Started {
    /// IdP へ渡し、戻りで照らす字。
    pub state: String,
    /// IdP へ渡す challenge。
    pub challenge: String,
}

/// 戻ってきたサインインの途中から取り出した物。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resumed {
    /// code を token に替える時に、IdP へ渡す verifier。
    pub verifier: Secret,
    /// サインインの後に戻す先（画面の path。無ければ `/`）。
    pub back: String,
}

struct Waiting {
    verifier: Secret,
    at: u64,
    back: String,
}

/// サインインの途中の置き場（state → verifier と戻り先）。
#[derive(Default)]
pub struct Pending {
    waiting: HashMap<String, Waiting>,
}

impl Pending {
    /// サインインを始める。state と verifier を作って覚え、IdP へ渡す物を返す。
    ///
    /// `back` は、サインインの後に戻す先。**画面の path だけ**を覚え、ほかは捨てて `/` にする（よそへ回さない・
    /// `Location` に書けない字を持ち込まない）。`now` は今の時刻（UNIX のミリ秒）。
    pub fn begin(&mut self, back: Option<&str>, now: u64, random: Random<'_>) -> Started {
        self.sweep(now);
        if self.waiting.len() >= MAX_PENDING
            && let Some(oldest) = self
                .waiting
                .iter()
                .min_by_key(|(_, waiting)| waiting.at)
                .map(|(state, _)| state.clone())
        {
            self.waiting.remove(&oldest);
        }
        let state = token(random, 16);
        let pkce = Pkce::new(random);
        let back = back.filter(|back| is_back_path(back)).unwrap_or("/");
        self.waiting.insert(
            state.clone(),
            Waiting {
                verifier: pkce.verifier,
                at: now,
                back: back.to_owned(),
            },
        );
        Started {
            state,
            challenge: pkce.challenge,
        }
    }

    /// 戻ってきた state を照らす。知らない state（よそのページが作った戻り・期限切れ・2 度目）は `None`。
    /// 当たった state は、ここで消す（1 度だけ）。
    pub fn finish(&mut self, state: &str, now: u64) -> Option<Resumed> {
        let waiting = self.waiting.remove(state)?;
        (now.saturating_sub(waiting.at) <= PENDING_MS).then_some(Resumed {
            verifier: waiting.verifier,
            back: waiting.back,
        })
    }

    /// 覚えている数。
    pub fn len(&self) -> usize {
        self.waiting.len()
    }

    /// 1 つも覚えていないか。
    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// 期限の切れた物を捨てる。
    fn sweep(&mut self, now: u64) {
        self.waiting
            .retain(|_, waiting| now.saturating_sub(waiting.at) <= PENDING_MS);
    }
}

/// セッションが持つ token。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tokens {
    pub access: Secret,
    /// IdP が出さなければ無い（取り直せない）。
    pub refresh: Option<Secret>,
}

struct Held {
    tokens: Tokens,
    /// サインインした時刻（取り直しても替えない。寿命の起点）。
    at: u64,
}

/// セッションの置き場（id → token）。メモリに持つ。file に写すのは、まとめ役（[`super::service::Auth`]）の仕事
/// （[`Sessions::restore`]・[`Sessions::rows`]）。
#[derive(Default)]
pub struct Sessions {
    held: HashMap<String, Held>,
}

impl Sessions {
    /// サインインが済んだ。セッションを作って、id（cookie に書く字）を返す。
    pub fn create(&mut self, tokens: Tokens, now: u64, random: Random<'_>) -> String {
        self.sweep(now);
        if self.held.len() >= MAX_SESSIONS
            && let Some(oldest) = self
                .held
                .iter()
                .min_by_key(|(_, held)| held.at)
                .map(|(id, _)| id.clone())
        {
            self.held.remove(&oldest);
        }
        let id = token(random, 24);
        self.held.insert(id.clone(), Held { tokens, at: now });
        id
    }

    /// セッションの token。無い・寿命を過ぎた物は `None`。
    pub fn tokens(&self, id: &str, now: u64) -> Option<&Tokens> {
        self.held
            .get(id)
            .filter(|held| now.saturating_sub(held.at) <= SESSION_MS)
            .map(|held| &held.tokens)
    }

    /// 取り直した token を置く。**セッションがまだ在る時だけ**（取り直しを待つ間にサインアウトされていたら、
    /// 戻さない）。IdP が refresh token を出さなければ、前の物を使い続ける。置けたら `true`。
    pub fn renew(&mut self, id: &str, access: Secret, refresh: Option<Secret>) -> bool {
        let Some(held) = self.held.get_mut(id) else {
            return false;
        };
        held.tokens.access = access;
        if refresh.is_some() {
            held.tokens.refresh = refresh;
        }
        true
    }

    /// セッションを消す（サインアウト・取り直しの失敗）。在ったら `true`。
    pub fn remove(&mut self, id: &str) -> bool {
        self.held.remove(id).is_some()
    }

    /// 持っている数。
    pub fn len(&self) -> usize {
        self.held.len()
    }

    /// 1 つも持っていないか。
    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    /// file から読んだセッションを戻す（起きた時）。数の上限（[`MAX_SESSIONS`]）を越える分は、戻さない。
    pub fn restore(&mut self, rows: Vec<Row>) {
        for row in rows {
            if self.held.len() >= MAX_SESSIONS {
                break;
            }
            self.held.insert(
                row.id,
                Held {
                    tokens: row.tokens,
                    at: row.at,
                },
            );
        }
    }

    /// 持っているセッションの写し（file に書く）。寿命を過ぎた物は、入れない。
    pub fn rows(&self, now: u64) -> Vec<Row> {
        self.held
            .iter()
            .filter(|(_, held)| now.saturating_sub(held.at) <= SESSION_MS)
            .map(|(id, held)| Row {
                id: id.clone(),
                tokens: held.tokens.clone(),
                at: held.at,
            })
            .collect()
    }

    /// 寿命を過ぎた物を捨てる。
    fn sweep(&mut self, now: u64) {
        self.held
            .retain(|_, held| now.saturating_sub(held.at) <= SESSION_MS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 呼ぶたびに違う、決まった並びの「乱数」。呼んだ回の番号（64 bit）を頭の 8 byte に書くので、何度呼んでも重ならない。
    fn counting() -> impl FnMut(&mut [u8]) {
        let mut calls = 0u64;
        move |bytes: &mut [u8]| {
            calls += 1;
            assert!(
                bytes.len() >= 8,
                "試験の乱数は、8 byte より短い頼みを区別できない"
            );
            bytes.fill(0xa5);
            bytes[..8].copy_from_slice(&calls.to_be_bytes());
        }
    }

    #[test]
    fn 試験の乱数は_上限の数より多く呼んでも重ならない() {
        let mut random = counting();
        let mut seen = std::collections::HashSet::new();
        for _ in 0..(MAX_PENDING * 2 + MAX_SESSIONS) * 2 {
            assert!(seen.insert(token(&mut random, 16)));
        }
    }

    fn tokens(access: &str, refresh: Option<&str>) -> Tokens {
        Tokens {
            access: Secret::new(access),
            refresh: refresh.map(Secret::new),
        }
    }

    #[test]
    fn pkce_の_challenge_は_verifier_の_sha_256() {
        // RFC 7636 の付録 B の見本。
        let pkce = Pkce::from_verifier("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk".to_owned());
        assert_eq!(
            pkce.challenge,
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        let mut random = counting();
        let made = Pkce::new(&mut random);
        // 32 byte の乱数は、43 字（RFC 7636 の最短）。
        assert_eq!(made.verifier.expose().len(), 43);
        assert_eq!(
            made.challenge,
            URL_SAFE_NO_PAD.encode(Sha256::digest(made.verifier.expose().as_bytes()))
        );
    }

    #[test]
    fn os_の乱数は_呼ぶたびに違う() {
        let (mut a, mut b) = ([0u8; 32], [0u8; 32]);
        os_random(&mut a);
        os_random(&mut b);
        assert_ne!(a, b);
        assert_ne!(a, [0u8; 32]);
    }

    #[test]
    fn 秘密の字は_debug_に出ない() {
        let shown = format!("{:?}", tokens("access-1", Some("refresh-1")));
        assert!(
            !shown.contains("access-1") && !shown.contains("refresh-1"),
            "{shown}"
        );
        let shown = format!("{:?}", Pkce::from_verifier("the-verifier".to_owned()));
        assert!(!shown.contains("the-verifier"), "{shown}");
    }

    #[test]
    fn 戻ってきた_state_から_覚えた_verifier_を取り出す() {
        let mut random = counting();
        let mut pending = Pending::default();
        let started = pending.begin(None, 1_000, &mut random);
        assert!(!started.state.is_empty());
        let resumed = pending.finish(&started.state, 2_000).expect("覚えた state");
        // verifier は、IdP へ渡した challenge の元でなければならない。
        assert_eq!(
            URL_SAFE_NO_PAD.encode(Sha256::digest(resumed.verifier.expose().as_bytes())),
            started.challenge
        );
        assert_eq!(resumed.back, "/");
    }

    #[test]
    fn 知らない_state_の戻りは断る() {
        let mut random = counting();
        let mut pending = Pending::default();
        pending.begin(None, 0, &mut random);
        assert_eq!(pending.finish("made-up-state", 0), None);
        assert_eq!(pending.finish("", 0), None);
        // 断っても、覚えた物は残る。
        assert_eq!(pending.len(), 1);
    }

    #[test]
    fn 同じ_state_の_2_度目の戻りは断る() {
        let mut random = counting();
        let mut pending = Pending::default();
        let started = pending.begin(None, 0, &mut random);
        assert!(pending.finish(&started.state, 1).is_some());
        assert_eq!(pending.finish(&started.state, 2), None);
        assert!(pending.is_empty());
    }

    #[test]
    fn 期限を過ぎた_state_は断り_次の始まりで掃く() {
        let mut random = counting();
        let mut pending = Pending::default();
        let old = pending.begin(None, 0, &mut random);
        let kept = pending.begin(None, 5_000, &mut random);
        // ちょうど 10 分は通り、1 ミリ秒過ぎると断る。
        assert_eq!(pending.finish(&old.state, PENDING_MS + 1), None);
        assert!(pending.finish(&kept.state, 5_000 + PENDING_MS).is_some());

        let stale = pending.begin(None, 0, &mut random);
        pending.begin(None, PENDING_MS + 1, &mut random);
        assert_eq!(pending.len(), 1);
        assert_eq!(pending.finish(&stale.state, PENDING_MS + 1), None);
    }

    #[test]
    fn state_は_始めるたびに違う() {
        let mut random = counting();
        let mut pending = Pending::default();
        let a = pending.begin(None, 0, &mut random);
        let b = pending.begin(None, 0, &mut random);
        assert_ne!(a.state, b.state);
        assert_ne!(a.challenge, b.challenge);
    }

    #[test]
    fn 戻り先が画面の_path_なら_そのまま覚える_符号は解かない() {
        for back in [
            "/crawls",
            "/crawls?view=table",
            "/crawls?q=%E6%97%A5%E6%9C%AC",
        ] {
            let mut random = counting();
            let mut pending = Pending::default();
            let started = pending.begin(Some(back), 0, &mut random);
            assert_eq!(
                pending.finish(&started.state, 0).expect("覚えた").back,
                back
            );
        }
    }

    #[test]
    fn 戻り先が画面の_path_でなければ_捨てて_根に戻す() {
        for back in [
            None,
            Some(""),
            Some("//evil.example/"),
            Some("https://evil.example/"),
            Some("/logout"),
            Some("/crawls\r\nx"),
            Some("/crawls?q=日本"),
        ] {
            let mut random = counting();
            let mut pending = Pending::default();
            let started = pending.begin(back, 0, &mut random);
            assert_eq!(
                pending.finish(&started.state, 0).expect("覚えた").back,
                "/",
                "{back:?}"
            );
        }
    }

    #[test]
    fn サインインの途中は_決めた数まで_古い物から捨てる() {
        let mut random = counting();
        let mut pending = Pending::default();
        let first = pending.begin(None, 0, &mut random);
        for at in 1..=MAX_PENDING as u64 {
            pending.begin(None, at, &mut random);
        }
        assert_eq!(pending.len(), MAX_PENDING);
        assert_eq!(pending.finish(&first.state, MAX_PENDING as u64), None);
    }

    #[test]
    fn セッションを作り_token_を引く() {
        let mut random = counting();
        let mut sessions = Sessions::default();
        let id = sessions.create(tokens("access-1", Some("refresh-1")), 0, &mut random);
        // 24 byte の乱数は、32 字。
        assert_eq!(id.len(), 32);
        assert_eq!(
            sessions.tokens(&id, 1),
            Some(&tokens("access-1", Some("refresh-1")))
        );
        assert_eq!(sessions.tokens("nobody", 1), None);
        let other = sessions.create(tokens("access-2", None), 0, &mut random);
        assert_ne!(id, other);
    }

    #[test]
    fn 取り直した_token_を置く_refresh_が来なければ前の物を使い続ける() {
        let mut random = counting();
        let mut sessions = Sessions::default();
        let id = sessions.create(tokens("access-1", Some("refresh-1")), 0, &mut random);
        assert!(sessions.renew(&id, Secret::new("access-2"), None));
        assert_eq!(
            sessions.tokens(&id, 1),
            Some(&tokens("access-2", Some("refresh-1")))
        );
        assert!(sessions.renew(&id, Secret::new("access-3"), Some(Secret::new("refresh-3"))));
        assert_eq!(
            sessions.tokens(&id, 1),
            Some(&tokens("access-3", Some("refresh-3")))
        );
    }

    #[test]
    fn サインアウトでセッションが消え_取り直しを待つ間に消えた物は戻さない() {
        let mut random = counting();
        let mut sessions = Sessions::default();
        let id = sessions.create(tokens("access-1", Some("refresh-1")), 0, &mut random);
        assert!(sessions.remove(&id));
        assert_eq!(sessions.tokens(&id, 1), None);
        // 取り直しの答えが、サインアウトの後に届いた。
        assert!(!sessions.renew(&id, Secret::new("access-2"), None));
        assert_eq!(sessions.tokens(&id, 1), None);
        assert!(!sessions.remove(&id));
        assert!(sessions.is_empty());
    }

    #[test]
    fn セッションは_サインインから_30_日まで_取り直しても延びない() {
        let mut random = counting();
        let mut sessions = Sessions::default();
        let id = sessions.create(tokens("access-1", Some("refresh-1")), 1_000, &mut random);
        assert!(sessions.renew(&id, Secret::new("access-2"), None));
        assert!(sessions.tokens(&id, 1_000 + SESSION_MS).is_some());
        assert_eq!(sessions.tokens(&id, 1_000 + SESSION_MS + 1), None);
        // 次のサインインの時に、掃く。
        sessions.create(
            tokens("access-3", None),
            1_000 + SESSION_MS + 1,
            &mut random,
        );
        assert_eq!(sessions.len(), 1);
    }

    #[test]
    fn セッションは_決めた数まで_古い物から捨てる() {
        let mut random = counting();
        let mut sessions = Sessions::default();
        let first = sessions.create(tokens("access-0", None), 0, &mut random);
        for at in 1..=MAX_SESSIONS as u64 {
            sessions.create(tokens("access", None), at, &mut random);
        }
        assert_eq!(sessions.len(), MAX_SESSIONS);
        assert_eq!(sessions.tokens(&first, MAX_SESSIONS as u64), None);
    }
}
