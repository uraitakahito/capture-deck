//! IdP と話す所: discovery を読む・code を token に替える・refresh token で取り直す。
//!
//! IdP は、Cognito の形（dev では Floci）。client は public で、secret を持たない（PKCE で守る）。
//! 発行元も、discovery が言う行き先も、**この機械の中の http だけ**を受ける（[`crate::outbound`]）。
use std::time::Duration;

use axum::body::Bytes;
use axum::http::{Method, Request, StatusCode, header};
use http_body_util::Full;
use tokio::sync::OnceCell;

use super::flow::Secret;
use super::http::{encode, logout_endpoint};
use crate::outbound::{Failure, Http, loopback};

/// IdP の答え 1 つに待つ長さ。
pub const PATIENCE: Duration = Duration::from_secs(10);
/// IdP の答えの本文の上限（discovery も token の答えも、数 KiB）。
const ANSWER_LIMIT: usize = 256 * 1024;

/// IdP と話せなかった訳。**IdP の答えの本文は、そのまま載せない**（載せるのは、状態の番号と、決まった形の誤りの名だけ）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IdpError {
    /// 発行元か、discovery の言う行き先が、この機械の中の http でない。中身は、どれか（`issuer` など）。
    NotLoopback(&'static str),
    /// 届かない・遅い・大きすぎる。
    Unavailable(Failure),
    /// discovery が、通った答えでない。
    Discovery(StatusCode),
    /// discovery か token の答えを読めない（JSON でない・要る欄が無い）・要求を組めない。中身は、どれか。
    Shape(&'static str),
    /// discovery の言う発行元が、設定の発行元と違う（IdP のプールを作り直した後に、設定が古いまま、など）。
    IssuerMismatch,
    /// token の行き先が断った。`code` は、答えの `error` の欄（OAuth の誤りの名の形の時だけ）。
    Refused {
        status: StatusCode,
        code: Option<String>,
    },
}

impl IdpError {
    /// IdP が、この頼みを断ったか: token の行き先が 400（`invalid_grant` など）・401（`invalid_client`）・403 で答えた。
    /// 届かない・IdP の側の誤り（5xx）・待たせる答え（408・429）は、断りではない。
    pub fn is_refusal(&self) -> bool {
        let refusing = [
            StatusCode::BAD_REQUEST,
            StatusCode::UNAUTHORIZED,
            StatusCode::FORBIDDEN,
        ];
        matches!(self, Self::Refused { status, .. } if refusing.contains(status))
    }
}

impl std::fmt::Display for IdpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotLoopback(what) => write!(f, "the IdP's {what} is not http on this machine"),
            Self::Unavailable(failure) => write!(f, "cannot talk to the IdP: {failure}"),
            Self::Discovery(status) => write!(f, "the IdP's discovery answered {status}"),
            Self::Shape(what) => write!(f, "cannot read the IdP's {what}"),
            Self::IssuerMismatch => f.write_str(
                "the IdP's discovery names another issuer than the configured one (was the pool recreated?)",
            ),
            Self::Refused { status, code } => {
                let code = code.as_deref().unwrap_or("no error name");
                write!(f, "the IdP's token endpoint answered {status} ({code})")
            }
        }
    }
}

impl std::error::Error for IdpError {}

/// discovery から読んだ行き先。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoints {
    /// ブラウザを回す、サインインの画面。
    pub authorize: String,
    /// code と refresh token を送る所。
    pub token: String,
    /// IdP からも出る所（authorize から作る。作れなければ無い）。
    pub logout: Option<String>,
}

/// token の行き先が出した物。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Granted {
    pub access: Secret,
    pub refresh: Option<Secret>,
}

/// IdP 1 つ（発行元と、この server の client）。
#[derive(Debug)]
pub struct Idp {
    issuer: String,
    client_id: String,
    redirect_uri: String,
    http: Http,
    endpoints: OnceCell<Endpoints>,
}

impl Idp {
    /// `issuer` は発行元の URL、`redirect_uri` は、IdP に登録した戻り先（`http://127.0.0.1:<port>/callback`）。
    /// 発行元が、この機械の中の http でなければ断る。
    pub fn new(
        issuer: &str,
        client_id: &str,
        redirect_uri: &str,
        http: Http,
    ) -> Result<Self, IdpError> {
        let issuer = issuer.trim_end_matches('/');
        if loopback(issuer).is_none() {
            return Err(IdpError::NotLoopback("issuer"));
        }
        Ok(Self {
            issuer: issuer.to_owned(),
            client_id: client_id.to_owned(),
            redirect_uri: redirect_uri.to_owned(),
            http,
            endpoints: OnceCell::new(),
        })
    }

    pub fn client_id(&self) -> &str {
        &self.client_id
    }

    pub fn redirect_uri(&self) -> &str {
        &self.redirect_uri
    }

    /// discovery の行き先。初めに要る時に 1 度だけ読み、読めたら覚える（読めなかった時は覚えず、次にまた読む）。
    pub async fn endpoints(&self) -> Result<&Endpoints, IdpError> {
        self.endpoints.get_or_try_init(|| self.discover()).await
    }

    async fn discover(&self) -> Result<Endpoints, IdpError> {
        let url = format!("{}/.well-known/openid-configuration", self.issuer);
        let request = Request::builder()
            .method(Method::GET)
            .uri(url)
            .header(header::ACCEPT, "application/json")
            .body(Full::new(Bytes::new()))
            .map_err(|_| IdpError::Shape("discovery request"))?;
        let answer = self
            .http
            .send(request, ANSWER_LIMIT)
            .await
            .map_err(IdpError::Unavailable)?;
        if !answer.status.is_success() {
            return Err(IdpError::Discovery(answer.status));
        }
        let body: serde_json::Value =
            serde_json::from_slice(&answer.body).map_err(|_| IdpError::Shape("discovery"))?;
        let text = |name: &str| body.get(name).and_then(|value| value.as_str());
        let (Some(authorize), Some(token)) =
            (text("authorization_endpoint"), text("token_endpoint"))
        else {
            return Err(IdpError::Shape("discovery"));
        };
        // discovery は、自分の発行元を名乗る（OpenID Connect Discovery の 4.3）。設定と違えば、別のプールの行き先を黙って
        // 使わずに、ここで断る。
        if text("issuer").is_some_and(|issuer| issuer.trim_end_matches('/') != self.issuer) {
            return Err(IdpError::IssuerMismatch);
        }
        // authorize の行き先には、この server が `?…` を付ける。query や fragment を持つ形は、付けた物が壊れるので受けない。
        if authorize.contains(['?', '#']) {
            return Err(IdpError::Shape("discovery"));
        }
        if loopback(authorize).is_none() {
            return Err(IdpError::NotLoopback("authorization_endpoint"));
        }
        if loopback(token).is_none() {
            return Err(IdpError::NotLoopback("token_endpoint"));
        }
        Ok(Endpoints {
            authorize: authorize.to_owned(),
            token: token.to_owned(),
            logout: logout_endpoint(authorize),
        })
    }

    /// 戻ってきた `code` を、覚えた `verifier` と一緒に送り、token に替える。
    pub async fn exchange(&self, code: &str, verifier: &Secret) -> Result<Granted, IdpError> {
        self.token_request(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", &self.redirect_uri),
            ("code_verifier", verifier.expose()),
        ])
        .await
    }

    /// refresh token で、access token を取り直す。
    pub async fn renew(&self, refresh: &Secret) -> Result<Granted, IdpError> {
        self.token_request(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh.expose()),
        ])
        .await
    }

    async fn token_request(&self, params: &[(&str, &str)]) -> Result<Granted, IdpError> {
        let token = &self.endpoints().await?.token;
        let mut form = format!("client_id={}", encode(&self.client_id));
        for (name, value) in params {
            form.push('&');
            form.push_str(name);
            form.push('=');
            form.push_str(&encode(value));
        }
        let request = Request::builder()
            .method(Method::POST)
            .uri(token)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(header::ACCEPT, "application/json")
            .body(Full::new(Bytes::from(form)))
            .map_err(|_| IdpError::Shape("token request"))?;
        let answer = self
            .http
            .send(request, ANSWER_LIMIT)
            .await
            .map_err(IdpError::Unavailable)?;
        let body = serde_json::from_slice::<serde_json::Value>(&answer.body).ok();
        let text = |name: &str| {
            body.as_ref()
                .and_then(|body| body.get(name))
                .and_then(|value| value.as_str())
        };
        if !answer.status.is_success() {
            return Err(IdpError::Refused {
                status: answer.status,
                code: text("error")
                    .filter(|code| is_error_name(code))
                    .map(str::to_owned),
            });
        }
        let access = text("access_token")
            .filter(|token| !token.is_empty())
            .ok_or(IdpError::Shape("token answer"))?;
        Ok(Granted {
            access: Secret::new(access),
            refresh: text("refresh_token")
                .filter(|token| !token.is_empty())
                .map(Secret::new),
        })
    }
}

/// OAuth の誤りの名の形か（`invalid_grant` など。英数字と `_`・`-`・`.` で、64 字まで）。IdP の答えの字を、この形の
/// 時だけ、誤りの文に載せる。
fn is_error_name(code: &str) -> bool {
    (1..=64).contains(&code.len())
        && code
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 誤りの名の形だけを_文に載せる() {
        for code in [
            "invalid_grant",
            "invalid_client",
            "unauthorized_client",
            "a.b-c_1",
        ] {
            assert!(is_error_name(code), "{code}");
        }
        let long = "a".repeat(65);
        for code in [
            "",
            "invalid grant",
            "<b>x</b>",
            "eyJhbGciOi.x/y",
            "誤り",
            long.as_str(),
        ] {
            assert!(!is_error_name(code), "{code}");
        }
    }

    #[tokio::test]
    async fn 発行元が_この機械の中の_http_でなければ_断る() {
        let http = || Http::new(PATIENCE);
        for issuer in [
            "https://cognito-idp.ap-northeast-1.amazonaws.com/ap-northeast-1_example",
            "http://192.168.1.10:4566/p",
            "http://localhost:4566/p",
            "",
        ] {
            let made = Idp::new(issuer, "c", "http://127.0.0.1:7090/callback", http());
            assert_eq!(
                made.err(),
                Some(IdpError::NotLoopback("issuer")),
                "{issuer}"
            );
        }
        assert!(
            Idp::new(
                "http://127.0.0.1:4566/p/",
                "c",
                "http://127.0.0.1:7090/callback",
                http()
            )
            .is_ok()
        );
    }

    #[test]
    fn 断りは_400_401_403_だけ() {
        let refused = |status| IdpError::Refused { status, code: None };
        assert!(refused(StatusCode::BAD_REQUEST).is_refusal());
        assert!(refused(StatusCode::UNAUTHORIZED).is_refusal());
        assert!(refused(StatusCode::FORBIDDEN).is_refusal());
        assert!(!refused(StatusCode::REQUEST_TIMEOUT).is_refusal());
        assert!(!refused(StatusCode::TOO_MANY_REQUESTS).is_refusal());
        assert!(!refused(StatusCode::FOUND).is_refusal());
        assert!(!refused(StatusCode::INTERNAL_SERVER_ERROR).is_refusal());
        assert!(!IdpError::Unavailable(Failure::TooSlow).is_refusal());
        assert!(!IdpError::Shape("token answer").is_refusal());
    }
}
