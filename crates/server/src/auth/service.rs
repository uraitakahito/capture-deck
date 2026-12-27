//! サインインのまとめ役: サインインの途中とセッション（[`super::flow`]）を持ち、IdP（[`super::idp`]）と話す。
//!
//! 道（`/login`・`/callback`・`/logout`・中継）は、これを呼ぶだけにする。乱数は、いつも OS の物を使う。
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use super::flow::{Pending, Secret, Sessions, Tokens, os_random};
use super::http::{authorize_url, logout_url};
use super::idp::{Idp, IdpError};
use super::store::Store;

/// サインインできなかった訳。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignInError {
    /// 知らない state（よそのページが作った戻り・期限切れ・2 度目）。IdP には、何も送っていない。
    UnknownState,
    /// 戻りに code が無い（IdP が断って戻した時など）。
    NoCode,
    /// code を token に替えられなかった。
    Idp(IdpError),
}

impl std::fmt::Display for SignInError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownState => f.write_str("unknown state: sign in again"),
            Self::NoCode => f.write_str("the IdP returned no code"),
            Self::Idp(error) => write!(f, "could not exchange the code for a token: {error}"),
        }
    }
}

impl std::error::Error for SignInError {}

/// サインインが済んだ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignedIn {
    /// セッションの id（cookie に書く字）。持つ者が、その人として通るので、字にして出す道を持たせない。
    pub session: Secret,
    /// 戻す先（画面の path）。
    pub back: String,
}

/// 取り直しの結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Renewal {
    /// 新しい access token を置いた。
    Renewed,
    /// 使えるセッションが無い（無い・寿命を過ぎた・refresh token を持たない・IdP が断った・待つ間にサインアウトした）。
    /// refresh token を持たない物と、IdP が断った物は、ここで消した。次は、サインインへ回す。
    SignedOut,
    /// IdP に届かない・IdP の側の誤り。セッションは残した（IdP が戻れば、また取り直せる）。
    Unavailable,
}

/// サインインのまとめ役。`Debug` は持たない（置き場の中身を、字にして出す道を作らない）。
pub struct Auth {
    idp: Idp,
    pending: Mutex<Pending>,
    /// file に写す仕事（[`Auth::changed`]）が、要求の外で読むので、分け合える形で持つ。
    sessions: Arc<Mutex<Sessions>>,
    /// 取り直しを 1 つずつにする錠（[`Auth::refresh`]）。IdP の答えを待つ間も持つので、tokio の錠。
    refreshing: tokio::sync::Mutex<()>,
    /// セッションの file（手元の開発の環境で、起こし直してもサインインが切れないようにする物）。無ければ、メモリだけ。
    /// 錠は、file に書く順を 1 つずつにする（後から変わった置き場の写しを、先の写しが上書きしない）。
    store: Option<Arc<tokio::sync::Mutex<Store>>>,
}

/// file から読んだ数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Restored {
    /// 戻したセッションの数。
    pub read: usize,
    /// 捨てた行の数（発行元か client が違う・寿命を過ぎた・読めない）。
    pub dropped: usize,
}

impl Auth {
    /// セッションを、メモリだけに持つ。
    pub fn new(idp: Idp) -> Self {
        Self {
            idp,
            pending: Mutex::default(),
            sessions: Arc::default(),
            refreshing: tokio::sync::Mutex::default(),
            store: None,
        }
    }

    /// セッションを、`store` の file にも置く。今 file に在るセッションを戻してから始め、セッションが変わるたび
    /// （サインインした・取り直した・消した）に、file を書き直す。
    pub async fn with_store(idp: Idp, store: Store) -> (Self, Restored) {
        let loaded = store.read(now()).await;
        let restored = Restored {
            read: loaded.rows.len(),
            dropped: loaded.dropped,
        };
        let mut sessions = Sessions::default();
        sessions.restore(loaded.rows);
        let auth = Self {
            sessions: Arc::new(Mutex::new(sessions)),
            store: Some(Arc::new(tokio::sync::Mutex::new(store))),
            ..Self::new(idp)
        };
        // 捨てた行（前の client の物・寿命を過ぎた物・読めない物）を、file に残さない。
        if restored.dropped > 0 {
            auth.changed().await;
        }
        (auth, restored)
    }

    /// セッションが変わった。file が在れば、今の置き場を写す。写し終わるまで待つ。
    ///
    /// **写す仕事は、要求から切り離して走らせる。** 要求の中でそのまま書くと、書いている途中でブラウザが要求を取り消した
    /// 時（押し直し・すぐ別の所へ移る）に、書き込みごと捨てられ、file が古いまま残る: サインアウトで消したセッションが
    /// file に残り、起こし直しで戻る。切り離しておけば、要求が捨てられても、書き込みは終わりまで走る。
    async fn changed(&self) {
        let Some(store) = &self.store else {
            return;
        };
        let (store, sessions) = (Arc::clone(store), Arc::clone(&self.sessions));
        let written = tokio::spawn(async move {
            // file の錠を持ってから、置き場を読む（書く順と、読んだ順が、同じになる）。file に書く間も持つので、tokio の錠。
            let store = store.lock().await;
            let rows = lock(&sessions).rows(now());
            store.save(rows).await;
        });
        if written.await.is_err() {
            tracing::warn!("session file: the writer stopped before finishing");
        }
    }

    /// サインインを始める。ブラウザを回す、IdP のサインインの画面の URL を返す。`back` は、サインインの後に戻す先
    /// （画面の path だけを覚える。IdP へは送らない）。
    pub async fn begin_login(&self, back: Option<&str>) -> Result<String, IdpError> {
        // 先に discovery を読む（読めなければ、サインインの途中を残さない）。
        let authorize = &self.idp.endpoints().await?.authorize;
        let started = lock(&self.pending).begin(back, now(), &mut os_random);
        Ok(authorize_url(
            authorize,
            self.idp.client_id(),
            self.idp.redirect_uri(),
            &started.state,
            &started.challenge,
        ))
    }

    /// IdP から戻ってきた。**state を照らしてから**、code を token に替え、セッションを作る。
    pub async fn finish_login(
        &self,
        code: Option<&str>,
        state: Option<&str>,
    ) -> Result<SignedIn, SignInError> {
        let resumed = state
            .and_then(|state| lock(&self.pending).finish(state, now()))
            .ok_or(SignInError::UnknownState)?;
        let code = code
            .filter(|code| !code.is_empty())
            .ok_or(SignInError::NoCode)?;
        let granted = self
            .idp
            .exchange(code, &resumed.verifier)
            .await
            .map_err(SignInError::Idp)?;
        let tokens = Tokens {
            access: granted.access,
            refresh: granted.refresh,
        };
        let session = lock(&self.sessions).create(tokens, now(), &mut os_random);
        self.changed().await;
        Ok(SignedIn {
            session: Secret::new(session),
            back: resumed.back,
        })
    }

    /// セッションの token。無い・寿命を過ぎた物は `None`。
    pub fn tokens(&self, session: &str) -> Option<Tokens> {
        lock(&self.sessions).tokens(session, now()).cloned()
    }

    /// refresh token で取り直す。`stale` は、通らなかった（上流が 401 で断った）access token。
    ///
    /// **取り直しは、1 つずつ走らせる。** 並んだ要求がそろって 401 を受けると、取り直しも並ぶ。IdP が refresh token を
    /// 入れ替える時、同じ古い refresh token の 2 つ目は断られるので、並べたままだと、通った方が置いたセッションを、
    /// 断られた方が消しうる。順に走らせ、前の取り直しが置いた token が `stale` と違えば、IdP に訊かずに済ませる。
    pub async fn refresh(&self, session: &str, stale: &Secret) -> Renewal {
        let _one_at_a_time = self.refreshing.lock().await;
        let Some(tokens) = self.tokens(session) else {
            return Renewal::SignedOut;
        };
        if tokens.access != *stale {
            // 待つ間に、前の取り直しが新しい token を置いた。
            return Renewal::Renewed;
        }
        let Some(refresh) = tokens.refresh else {
            self.logout(session).await;
            return Renewal::SignedOut;
        };
        match self.idp.renew(&refresh).await {
            // 待つ間にサインアウトされていたら、置かない（`renew` が、在る時だけ置く）。
            Ok(granted) => {
                let renewed = lock(&self.sessions).renew(session, granted.access, granted.refresh);
                if renewed {
                    self.changed().await;
                    Renewal::Renewed
                } else {
                    Renewal::SignedOut
                }
            }
            Err(error) if error.is_refusal() => {
                self.logout(session).await;
                Renewal::SignedOut
            }
            Err(_) => Renewal::Unavailable,
        }
    }

    /// サインアウト: セッションを消す。
    pub async fn logout(&self, session: &str) {
        let removed = lock(&self.sessions).remove(session);
        if removed {
            self.changed().await;
        }
    }

    /// IdP からも出るための URL。IdP の logout の行き先を作れなければ `None`。discovery をまだ読んでいなければ、
    /// 読みに行く（起こし直した直後のサインアウトも、IdP へ回す）。
    pub async fn logout_url(&self) -> Result<Option<String>, IdpError> {
        let endpoints = self.idp.endpoints().await?;
        Ok(endpoints.logout.as_deref().and_then(|endpoint| {
            logout_url(endpoint, self.idp.client_id(), self.idp.redirect_uri())
        }))
    }
}

/// 今の時刻（UNIX のミリ秒）。
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

/// 錠を取る。錠を持ったまま panic した糸が在っても、中身（置き場）は使い続ける。
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
