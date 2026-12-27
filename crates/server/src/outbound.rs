//! この server から外へ送る HTTP（IdP と、上流の capture-ledger へ）。
//!
//! 送る先は、**この機械の中（loopback）の http だけ**。capture-deck は、手元の開発の一式とだけ話す: 外の host へ送る
//! 備え（TLS）を持たないので、token を付けた要求が、平文で機械の外へ出る道を作らない。[`Http::send`] と [`Http::open`] が、
//! 送る前に毎回見る（設定の検査を通らない道が後でできても、ここで止まる）。
use std::error::Error;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, Request, StatusCode, Uri};
use http_body_util::{BodyExt, Full, LengthLimitError, Limited};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;

/// loopback の host の書き方。**address の字だけ**を受ける: `localhost` は、OS の名前引きを通るので、hosts や resolver の
/// 設定次第で、機械の外へつながりうる。
const LOOPBACK_HOSTS: [&str; 2] = ["127.0.0.1", "[::1]"];

/// `url` が、この機械の中の http の URL なら、読んだ形を返す。
///
/// 通すのは、scheme が `http`、host が `127.0.0.1`・`[::1]` の物だけ（名前は受けない。`localhost` も）。host の後ろは、無いか、`:` と数字の
/// port だけ（`user@host`・`[::1]x`・`:abc` の形は断る。読み手ごとに host の見え方が違う形を、初めから受けない）。
pub fn loopback(url: &str) -> Option<Uri> {
    let uri: Uri = url.parse().ok()?;
    is_loopback(&uri).then_some(uri)
}

fn is_loopback(uri: &Uri) -> bool {
    let Some(authority) = uri.authority() else {
        return false;
    };
    let host = authority.host();
    let known = LOOPBACK_HOSTS.contains(&host);
    // host の後ろに残る字（`@` が在れば、host は頭に無いので、ここで外れる）。
    let Some(tail) = authority.as_str().strip_prefix(host) else {
        return false;
    };
    let port = tail.is_empty()
        || tail.strip_prefix(':').is_some_and(|port| {
            port.parse::<u16>().is_ok() && port.bytes().all(|b| b.is_ascii_digit())
        });
    uri.scheme_str() == Some("http") && known && port
}

/// 送れなかった訳。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// 送る先が、この機械の中の http でない（送っていない）。
    NotLoopback,
    /// 届かない・途中で切れた。中身は、つなぎの誤りの文（要求の見出しと本文は入らない）。
    Unreachable(String),
    /// 決めた時間の内に、答えが終わらなかった。
    TooSlow,
    /// 答えの本文が、決めた大きさを越えた。
    TooLarge,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotLoopback => f.write_str("the destination is not http on this machine"),
            Self::Unreachable(cause) => write!(f, "unreachable ({cause})"),
            Self::TooSlow => f.write_str("no answer in time"),
            Self::TooLarge => f.write_str("the answer is too large"),
        }
    }
}

/// 受けた答え（本文は、みな読んだ後）。`Debug` は持たない（本文に token が入る答えを、字にして出す道を作らない）。
pub struct Answer {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Bytes,
}

/// 外へ送る手（HTTP の client）。
#[derive(Clone, Debug)]
pub struct Http {
    client: Client<HttpConnector, Full<Bytes>>,
    patience: Duration,
}

impl Http {
    /// `patience` は、要求 1 つに待つ長さ。[`Http::send`] では、つなぐ所から、本文を読み終えるまで。[`Http::open`] では、
    /// 答えの頭が届くまで（本文は、受け手が流して読むので、ここでは待たない）。
    pub fn new(patience: Duration) -> Self {
        Self {
            client: Client::builder(TokioExecutor::new()).build(HttpConnector::new()),
            patience,
        }
    }

    /// `request` を送り、答えの頭（状態と見出し）まで受ける。本文は、受け手が流して読む（大きさの上限は掛けない）。
    /// `patience` は、頭が届くまでに待つ長さ。行き先を移す答え（3xx）は、追わずにそのまま返す。
    pub async fn open(
        &self,
        request: Request<Full<Bytes>>,
    ) -> Result<axum::http::Response<Body>, Failure> {
        if !is_loopback(request.uri()) {
            return Err(Failure::NotLoopback);
        }
        let exchange = self.client.request(request);
        match tokio::time::timeout(self.patience, exchange).await {
            Ok(Ok(response)) => Ok(response.map(Body::new)),
            Ok(Err(error)) => Err(Failure::Unreachable(chain(&error))),
            Err(_) => Err(Failure::TooSlow),
        }
    }

    /// `request` を送り、答えを本文ごと受ける。本文は `limit` byte まで。行き先を移す答え（3xx）は、追わずにそのまま返す。
    pub async fn send(
        &self,
        request: Request<Full<Bytes>>,
        limit: usize,
    ) -> Result<Answer, Failure> {
        if !is_loopback(request.uri()) {
            return Err(Failure::NotLoopback);
        }
        let exchange = async {
            let response = self
                .client
                .request(request)
                .await
                .map_err(|error| Failure::Unreachable(chain(&error)))?;
            let (parts, body) = response.into_parts();
            let body = Limited::new(body, limit)
                .collect()
                .await
                .map_err(|error| {
                    if error.downcast_ref::<LengthLimitError>().is_some() {
                        Failure::TooLarge
                    } else {
                        Failure::Unreachable(chain(error.as_ref()))
                    }
                })?
                .to_bytes();
            Ok(Answer {
                status: parts.status,
                headers: parts.headers,
                body,
            })
        };
        tokio::time::timeout(self.patience, exchange)
            .await
            .unwrap_or(Err(Failure::TooSlow))
    }
}

/// 誤りと、その元をたどった文（`a: b: c`）。
fn chain(error: &(dyn Error + 'static)) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(inner) = source {
        text.push_str(": ");
        text.push_str(&inner.to_string());
        source = inner.source();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn この機械の中の_http_を見分ける() {
        for url in [
            "http://127.0.0.1:4566/pool",
            "HTTP://127.0.0.1:4566/pool",
            "http://[::1]:4566/p",
            "http://127.0.0.1/",
        ] {
            assert!(loopback(url).is_some(), "{url}");
        }
        for url in [
            "https://cognito-idp.ap-northeast-1.amazonaws.com/ap-northeast-1_example",
            "https://127.0.0.1:4566/p",
            "http://127.0.0.1.idp.example/p",
            "http://192.168.1.10:4566/p",
            "http://127.0.0.2:4566/p",
            "http://user@127.0.0.1:4566/p",
            "http://127.0.0.1@example.com/p",
            "http://localhost:4566/p",
            "http://LOCALHOST:4566/p",
            "http://localhost.:4566/p",
            "http://[::1]x/p",
            "http://[::1]x:4566/p",
            "http://127.0.0.1:abc/p",
            "http://127.0.0.1:/p",
            "http://127.0.0.1:+80/p",
            "http://127.0.0.1:99999/p",
            "//127.0.0.1:4566/p",
            "/p",
            "",
            "not a url",
        ] {
            assert!(loopback(url).is_none(), "{url}");
        }
    }
}
