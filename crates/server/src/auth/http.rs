//! サインインが HTTP に書く字: セッションの cookie・IdP へ回す URL・画面に出す名乗り。
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};

/// セッションの cookie の名前。capture-workbench の cookie（`workbench_session`）と分ける: 127.0.0.1 の cookie は
/// port をまたいで届くので、同じ名だと、2 つの画面が互いのセッションを消し合う。
pub const SESSION_COOKIE: &str = "deck_session";

/// query の値で、符号にしない字（英数字と `-._~`。RFC 3986 の unreserved）。
const QUERY_VALUE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

pub(crate) fn encode(value: &str) -> String {
    utf8_percent_encode(value, QUERY_VALUE).to_string()
}

/// `Cookie` の見出しから、`name` の値を読む。無ければ `None`。同じ名が 2 つ在れば、初めの物。
pub fn cookie_value<'a>(header: Option<&'a str>, name: &str) -> Option<&'a str> {
    header?.split(';').find_map(|part| {
        let (key, value) = part.split_once('=')?;
        (key.trim() == name).then_some(value.trim())
    })
}

/// セッションの cookie（`Set-Cookie` の値）。`HttpOnly`（画面の script から読めない）・`SameSite=Lax`（IdP から戻る
/// GET には付く）。消す時は `max_age` に 0 を渡す。
pub fn session_cookie(id: &str, max_age: Option<u32>) -> String {
    let base = format!("{SESSION_COOKIE}={id}; Path=/; HttpOnly; SameSite=Lax");
    match max_age {
        Some(seconds) => format!("{base}; Max-Age={seconds}"),
        None => base,
    }
}

/// 画面に出す名乗り。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Who {
    pub user: String,
    pub groups: Vec<String>,
}

/// access token（JWT）の中身から、画面に出す名乗りを読む: Cognito の `username`（無ければ `sub`、それも無ければ `?`）と
/// `cognito:groups`。**署名は確かめない** —— 画面に「誰としてサインインしているか」を出すためだけに使う。確かめるのは、
/// token を受ける capture-ledger。読めない token は、`?` と空の組織。
pub fn who_of(access_token: &str) -> Who {
    let claims = access_token
        .split('.')
        .nth(1)
        .and_then(|payload| URL_SAFE_NO_PAD.decode(payload).ok())
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .unwrap_or(serde_json::Value::Null);
    let text = |name: &str| claims.get(name).and_then(|value| value.as_str());
    let groups = claims
        .get("cognito:groups")
        .and_then(|value| value.as_array())
        .map(|groups| {
            groups
                .iter()
                .filter_map(|group| group.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    Who {
        user: text("username")
            .or_else(|| text("sub"))
            .unwrap_or("?")
            .to_owned(),
        groups,
    }
}

/// IdP のサインインの画面へ回す URL。`authorize` は discovery の `authorization_endpoint`。
pub fn authorize_url(
    authorize: &str,
    client_id: &str,
    redirect_uri: &str,
    state: &str,
    challenge: &str,
) -> String {
    format!(
        "{authorize}?response_type=code&client_id={}&redirect_uri={}&scope=openid&state={}&code_challenge={}&code_challenge_method=S256",
        encode(client_id),
        encode(redirect_uri),
        encode(state),
        encode(challenge),
    )
}

/// IdP の logout のエンドポイント。**discovery には載っていない**（Cognito も Floci も出さない）ので、authorize の
/// エンドポイントから作る —— Cognito の形は `…/oauth2/authorize` と `…/logout`。その形でなければ `None`（よその IdP の
/// エンドポイントを、当て推量で叩かない）。
pub fn logout_endpoint(authorize: &str) -> Option<String> {
    let http = authorize.starts_with("http://") || authorize.starts_with("https://");
    let plain = !authorize.contains(['?', '#']) && !authorize.contains(char::is_whitespace);
    let head = authorize.strip_suffix("/oauth2/authorize")?;
    (http && plain).then(|| format!("{head}/logout"))
}

/// IdP からも出るための URL: logout のエンドポイント（`endpoint`）に、client と、出た後の戻り先だけを付ける。
/// 戻り先は、`redirect_uri`（`…/callback`）と同じ origin の `/login`。**query を足さない** —— IdP は、登録した物と
/// 1 字でも違う戻り先を断る。`redirect_uri` が `…/callback` の形でなければ `None`。
pub fn logout_url(endpoint: &str, client_id: &str, redirect_uri: &str) -> Option<String> {
    let origin = redirect_uri.strip_suffix("/callback")?;
    Some(format!(
        "{endpoint}?client_id={}&logout_uri={}",
        encode(client_id),
        encode(&format!("{origin}/login")),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jwt(claims: &serde_json::Value) -> String {
        format!("h.{}.s", URL_SAFE_NO_PAD.encode(claims.to_string()))
    }

    #[test]
    fn cookie_を読む() {
        let header = Some("a=1; deck_session=abc; b=2");
        assert_eq!(cookie_value(header, SESSION_COOKIE), Some("abc"));
        assert_eq!(cookie_value(header, "b"), Some("2"));
        assert_eq!(cookie_value(None, SESSION_COOKIE), None);
        assert_eq!(cookie_value(Some(""), SESSION_COOKIE), None);
        assert_eq!(cookie_value(Some("deck_session"), SESSION_COOKIE), None);
        // 名の一部が合うだけの cookie と、capture-workbench の cookie は読まない。
        assert_eq!(
            cookie_value(Some("xdeck_session=1; workbench_session=2"), SESSION_COOKIE),
            None
        );
        // 値の中の `=` は、値の一部。同じ名が 2 つ在れば、初めの物。
        assert_eq!(
            cookie_value(Some("deck_session=a=b; deck_session=c"), SESSION_COOKIE),
            Some("a=b")
        );
    }

    #[test]
    fn cookie_を書く() {
        assert_eq!(
            session_cookie("abc", None),
            "deck_session=abc; Path=/; HttpOnly; SameSite=Lax"
        );
        assert_eq!(
            session_cookie("", Some(0)),
            "deck_session=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0"
        );
    }

    #[test]
    fn 画面に出す名乗りは_username_と_cognito_groups() {
        let token = jwt(&serde_json::json!({ "username": "alice", "cognito:groups": ["acme"] }));
        assert_eq!(
            who_of(&token),
            Who {
                user: "alice".to_owned(),
                groups: vec!["acme".to_owned()],
            }
        );
        let token = jwt(&serde_json::json!({ "sub": "s-1" }));
        assert_eq!(
            who_of(&token),
            Who {
                user: "s-1".to_owned(),
                groups: Vec::new(),
            }
        );
    }

    #[test]
    fn 読めない_token_の名乗りは_分からないと出す() {
        let unknown = Who {
            user: "?".to_owned(),
            groups: Vec::new(),
        };
        for token in [
            "",
            "not-a-jwt",
            "a.b.c",
            "h.!!!.s",
            &jwt(&serde_json::json!([1, 2])),
        ] {
            assert_eq!(who_of(token), unknown, "{token}");
        }
        // 文字でない組織は、飛ばす。
        let token = jwt(&serde_json::json!({ "username": "bob", "cognito:groups": ["acme", 7] }));
        assert_eq!(who_of(&token).groups, ["acme"]);
    }

    #[test]
    fn サインインの画面の_url_に_client_戻り先_state_s256_の_challenge_を載せる() {
        let url = authorize_url(
            "http://idp.test:4566/cognito-idp/oauth2/authorize",
            "web-client",
            "http://127.0.0.1:7090/callback",
            "the-state_1",
            "the-challenge-2",
        );
        assert_eq!(
            url,
            "http://idp.test:4566/cognito-idp/oauth2/authorize?response_type=code&client_id=web-client\
             &redirect_uri=http%3A%2F%2F127.0.0.1%3A7090%2Fcallback&scope=openid&state=the-state_1\
             &code_challenge=the-challenge-2&code_challenge_method=S256"
        );
    }

    #[test]
    fn idp_の_logout_のエンドポイントは_authorize_のエンドポイントから作る() {
        // 手元の Floci と、本物の Cognito（ドメインの直下）。
        assert_eq!(
            logout_endpoint("http://idp.test:4566/cognito-idp/oauth2/authorize").as_deref(),
            Some("http://idp.test:4566/cognito-idp/logout")
        );
        assert_eq!(
            logout_endpoint("https://example.auth.us-east-1.amazoncognito.com/oauth2/authorize")
                .as_deref(),
            Some("https://example.auth.us-east-1.amazoncognito.com/logout")
        );
        // その形でなければ作らない。
        for other in [
            "http://idp.test/authorize",
            "http://idp.test/oauth2/authorize/",
            "http://idp.test/oauth2/authorize?x=1",
            "http://idp.test/?x=/oauth2/authorize",
            "http://idp.test/#/oauth2/authorize",
            "ftp://idp.test/oauth2/authorize",
            "/oauth2/authorize",
            "nope",
            "",
        ] {
            assert_eq!(logout_endpoint(other), None, "{other}");
        }
    }

    #[test]
    fn idp_からも出る_url_は_client_と_登録した戻り先だけを載せる() {
        let url = logout_url(
            "http://idp.test:4566/cognito-idp/logout",
            "web-client",
            "http://127.0.0.1:7090/callback",
        );
        // 並びも数も決める: 戻り先に足した query は、IdP が断る。
        assert_eq!(
            url.as_deref(),
            Some(
                "http://idp.test:4566/cognito-idp/logout?client_id=web-client\
                 &logout_uri=http%3A%2F%2F127.0.0.1%3A7090%2Flogin"
            )
        );
        // 戻り先の port は、サインインの戻り先（/callback）に合わせる。
        let url = logout_url(
            "http://idp.test/logout",
            "c",
            "http://127.0.0.1:7999/callback",
        );
        assert!(
            url.expect("作れる")
                .ends_with("logout_uri=http%3A%2F%2F127.0.0.1%3A7999%2Flogin")
        );
        assert_eq!(
            logout_url("http://idp.test/logout", "c", "http://127.0.0.1:7999/back"),
            None
        );
    }
}
