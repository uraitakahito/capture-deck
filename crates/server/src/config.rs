//! 設定（環境変数）。起きる時に 1 度読み、形が違えば起きない。
//!
//! | 名 | 中身 | 既定 |
//! |---|---|---|
//! | `DECK_LISTEN` | 待ち受ける所（`127.0.0.1:<port>`） | `127.0.0.1:7090` |
//! | `DECK_OIDC_ISSUER` | サインインの IdP の発行元（`iss`）の URL | 無い（サインイン無しで動く） |
//! | `DECK_OIDC_CLIENT_ID` | IdP に登録した、この server の client の ID（public。secret は無い） | 無い |
//! | `DECK_LEDGER_URL` | 中継の先の capture-ledger の origin（この機械の中の http だけ） | `http://127.0.0.1:7070` |
//! | `DECK_VALIDATOR_URL` | WACZ を検証する daemon（wacz-validator）の origin（この機械の中の http だけ） | `http://127.0.0.1:7180` |
//! | `DECK_SESSION_FILE` | セッションを写す file の絶対の path（起こし直しても、サインインが切れないようにする。手元の開発の環境のための物） | 無い（セッションは、メモリだけ） |
//!
//! 待ち受けるのは、この機械の中（127.0.0.1）だけ。ほかの address は、起きる時に断る: capture-deck は手元で開く画面で、
//! 外から届く所で動かす備え（https・cookie の守り）を持たない。
//!
//! サインインの 2 つは、**両方書くか、両方書かないか**。片方だけなら、起きない（サインイン無しで動いている事に、気づかずに
//! 使わないように）。発行元も、この機械の中の http だけを受ける。IdP に登録する戻り先は、待ち受ける port から決まる
//! （`http://127.0.0.1:<port>/callback`。サインアウトの後は `http://127.0.0.1:<port>/login`）。
//!
//! `DECK_SESSION_FILE` の file には、cookie の値と token が載る（[`crate::auth::store`]）。**絶対の path だけ**を受ける
//! （相対の path は、起こした folder から解かれ、repo の中に token を書きうる）。サインインの設定が無いのに書いてあれば、
//! 起きない（書き損ねに、気づけるように）。
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;

use crate::outbound::loopback;

/// 環境変数の名（使い方に出す）。
pub const OPTIONAL: [&str; 6] = [
    "DECK_LISTEN",
    "DECK_OIDC_ISSUER",
    "DECK_OIDC_CLIENT_ID",
    "DECK_LEDGER_URL",
    "DECK_VALIDATOR_URL",
    "DECK_SESSION_FILE",
];

/// WACZ を検証する daemon の既定（capture-ledger の dev の一式の port）。
const DEFAULT_VALIDATOR: &str = "http://127.0.0.1:7180";

/// 中継の先の既定（capture-ledger の dev の一式の port）。
const DEFAULT_LEDGER: &str = "http://127.0.0.1:7070";

/// 待ち受ける所の既定。
const DEFAULT_LISTEN: &str = "127.0.0.1:7090";

/// 読んだ設定。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// 待ち受ける所（127.0.0.1 の port。0 なら、空いた port を取らせる）。
    pub listen: SocketAddr,
    /// サインインの IdP。無ければ、サインイン無しで動く。
    pub sign_in: Option<SignIn>,
    /// 中継の先の capture-ledger の origin（`http://127.0.0.1:<port>`。末尾の `/` は無い）。
    pub ledger: String,
    /// WACZ を検証する daemon の origin（同じ形）。
    pub validator: String,
    /// セッションを写す file（絶対の path）。無ければ、メモリだけ。在るのは、サインインの設定が在る時だけ。
    pub session_file: Option<PathBuf>,
}

/// サインインの IdP の設定。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignIn {
    /// 発行元の URL。
    pub issuer: String,
    /// この server の client の ID。
    pub client_id: String,
}

impl Settings {
    /// 環境変数から読む。
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// 名から値を引く手（`get`）で読む。空の値は、無いのと同じ。
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let get = |name: &str| get(name).filter(|value| !value.is_empty());
        let sign_in = match (get("DECK_OIDC_ISSUER"), get("DECK_OIDC_CLIENT_ID")) {
            (None, None) => None,
            (Some(issuer), Some(client_id)) => {
                if loopback(&issuer).is_none() {
                    return Err(format!(
                        "DECK_OIDC_ISSUER（{issuer}）は、この機械の中の http ではない。capture-deck は、手元の IdP（http://127.0.0.1:<port>/…）とだけ話す"
                    ));
                }
                Some(SignIn { issuer, client_id })
            }
            _ => {
                return Err(
                    "DECK_OIDC_ISSUER と DECK_OIDC_CLIENT_ID は、両方書くか、両方書かない（片方だけでは起きない）"
                        .to_owned(),
                );
            }
        };
        // token や、署名付きの URL を送る先。origin だけを受ける（path や query を持つ形は、行き先とつなげた時に、別の道になる）。
        let origin = |name: &str, default: &str| {
            let value = get(name).unwrap_or_else(|| default.to_owned());
            let fits = loopback(&value).is_some_and(|uri| {
                matches!(uri.path(), "" | "/") && uri.query().is_none() && !value.contains('#')
            });
            if fits {
                Ok(value.trim_end_matches('/').to_owned())
            } else {
                Err(format!(
                    "{name}（{value}）は、この機械の中の http の origin ではない。http://127.0.0.1:<port> の形で書く"
                ))
            }
        };
        let session_file = match get("DECK_SESSION_FILE").map(PathBuf::from) {
            None => None,
            Some(_) if sign_in.is_none() => {
                return Err(
                    "DECK_SESSION_FILE は、サインインの設定（DECK_OIDC_ISSUER と DECK_OIDC_CLIENT_ID）と一緒に書く"
                        .to_owned(),
                );
            }
            Some(file) if !file.is_absolute() => {
                return Err(format!(
                    "DECK_SESSION_FILE（{}）は、絶対の path で書く（token を書く file なので、起こした folder から解かない）",
                    file.display()
                ));
            }
            Some(file) => Some(file),
        };
        let ledger = origin("DECK_LEDGER_URL", DEFAULT_LEDGER)?;
        let validator = origin("DECK_VALIDATOR_URL", DEFAULT_VALIDATOR)?;
        let listen = get("DECK_LISTEN");
        let listen = listen.as_deref().unwrap_or(DEFAULT_LISTEN);
        let listen: SocketAddr = listen.parse().map_err(|_| {
            format!("DECK_LISTEN（{listen}）を読めない。127.0.0.1:<port> の形で書く")
        })?;
        if listen.ip() != Ipv4Addr::LOCALHOST {
            return Err(format!(
                "DECK_LISTEN（{listen}）は、この機械の中（127.0.0.1）ではない。capture-deck は 127.0.0.1 だけで待ち受ける"
            ));
        }
        Ok(Self {
            listen,
            sign_in,
            ledger,
            validator,
            session_file,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(value: Option<&str>) -> Result<Settings, String> {
        Settings::from_lookup(|name| {
            if name == "DECK_LISTEN" {
                value.map(str::to_owned)
            } else {
                None
            }
        })
    }

    fn read_sign_in(issuer: Option<&str>, client_id: Option<&str>) -> Result<Settings, String> {
        Settings::from_lookup(|name| match name {
            "DECK_OIDC_ISSUER" => issuer.map(str::to_owned),
            "DECK_OIDC_CLIENT_ID" => client_id.map(str::to_owned),
            _ => None,
        })
    }

    fn read_ledger(value: Option<&str>) -> Result<Settings, String> {
        Settings::from_lookup(|name| {
            if name == "DECK_LEDGER_URL" {
                value.map(str::to_owned)
            } else {
                None
            }
        })
    }

    #[test]
    fn 中継の先は_無ければ既定_在れば_この機械の中の_origin_だけ() {
        assert_eq!(read_ledger(None).unwrap().ledger, "http://127.0.0.1:7070");
        assert_eq!(
            read_ledger(Some("")).unwrap().ledger,
            "http://127.0.0.1:7070"
        );
        assert_eq!(
            read_ledger(Some("http://127.0.0.1:17070/")).unwrap().ledger,
            "http://127.0.0.1:17070"
        );
        assert_eq!(
            read_ledger(Some("http://[::1]:7070")).unwrap().ledger,
            "http://[::1]:7070"
        );
        for ledger in [
            "https://ledger.example",
            "http://192.168.1.10:7070",
            "https://127.0.0.1:7070",
            "http://localhost:7070",
            "http://127.0.0.1:7070/api",
            "http://127.0.0.1:7070/?x=1",
            "http://127.0.0.1:7070/#x",
            "http://user@127.0.0.1:7070",
            "127.0.0.1:7070",
        ] {
            let error = read_ledger(Some(ledger)).unwrap_err();
            assert!(error.contains("origin ではない"), "{ledger}: {error}");
        }
    }

    #[test]
    fn 検証の_daemon_の先も_この機械の中の_origin_だけ() {
        let read = |value: Option<&str>| {
            Settings::from_lookup(|name| {
                if name == "DECK_VALIDATOR_URL" {
                    value.map(str::to_owned)
                } else {
                    None
                }
            })
        };
        assert_eq!(read(None).unwrap().validator, "http://127.0.0.1:7180");
        assert_eq!(
            read(Some("http://127.0.0.1:17180/")).unwrap().validator,
            "http://127.0.0.1:17180"
        );
        for value in [
            "https://validator.example",
            "http://localhost:7180",
            "http://127.0.0.1:7180/validate",
        ] {
            let error = read(Some(value)).unwrap_err();
            assert!(
                error.contains("DECK_VALIDATOR_URL") && error.contains("origin ではない"),
                "{error}"
            );
        }
    }

    #[test]
    fn サインインの設定が無ければ_サインイン無しで動く() {
        assert_eq!(read_sign_in(None, None).unwrap().sign_in, None);
        assert_eq!(read_sign_in(Some(""), Some("")).unwrap().sign_in, None);
    }

    #[test]
    fn サインインの設定は_両方そろえば読む() {
        let issuer = "http://127.0.0.1:4566/pool";
        let settings = read_sign_in(Some(issuer), Some("deck-client")).unwrap();
        let want = SignIn {
            issuer: issuer.to_owned(),
            client_id: "deck-client".to_owned(),
        };
        assert_eq!(settings.sign_in, Some(want));
    }

    #[test]
    fn サインインの設定が片方だけなら_起きない() {
        for (issuer, client_id) in [
            (Some("http://127.0.0.1:4566/pool"), None),
            (Some("http://127.0.0.1:4566/pool"), Some("")),
            (None, Some("deck-client")),
        ] {
            let error = read_sign_in(issuer, client_id).unwrap_err();
            assert!(error.contains("両方"), "{error}");
        }
    }

    #[test]
    fn 発行元が_この機械の中の_http_でなければ_起きない() {
        for issuer in [
            "https://cognito-idp.ap-northeast-1.amazonaws.com/ap-northeast-1_example",
            "http://192.168.1.10:4566/pool",
            "https://127.0.0.1:4566/pool",
            "pool",
        ] {
            let error = read_sign_in(Some(issuer), Some("deck-client")).unwrap_err();
            assert!(
                error.contains("この機械の中の http ではない"),
                "{issuer}: {error}"
            );
        }
    }

    #[test]
    fn 無ければ_既定の所で待ち受ける() {
        let want: SocketAddr = "127.0.0.1:7090".parse().unwrap();
        assert_eq!(read(None).unwrap().listen, want);
        assert_eq!(read(Some("")).unwrap().listen, want);
    }

    #[test]
    fn 機械の中の_port_は_受ける() {
        assert_eq!(read(Some("127.0.0.1:0")).unwrap().listen.port(), 0);
        assert_eq!(read(Some("127.0.0.1:17090")).unwrap().listen.port(), 17090);
    }

    #[test]
    fn 機械の外に開く_address_は_断る() {
        for listen in [
            "0.0.0.0:7090",
            "192.0.2.1:7090",
            "[::]:7090",
            "[::1]:7090",
            "127.0.0.2:7090",
        ] {
            let error = read(Some(listen)).unwrap_err();
            assert!(error.contains("127.0.0.1 だけ"), "{listen}: {error}");
        }
    }

    #[test]
    fn 読めない形は_断る() {
        for listen in [
            "7090",
            "localhost:7090",
            "127.0.0.1",
            "127.0.0.1:port",
            "http://127.0.0.1:7090",
        ] {
            let error = read(Some(listen)).unwrap_err();
            assert!(error.contains("読めない"), "{listen}: {error}");
        }
    }

    fn read_session_file(file: Option<&str>, sign_in: bool) -> Result<Settings, String> {
        Settings::from_lookup(|name| match name {
            "DECK_SESSION_FILE" => file.map(str::to_owned),
            "DECK_OIDC_ISSUER" if sign_in => Some("http://127.0.0.1:4566/pool".to_owned()),
            "DECK_OIDC_CLIENT_ID" if sign_in => Some("deck".to_owned()),
            _ => None,
        })
    }

    #[test]
    fn セッションの_file_は_絶対の_path_で_サインインの設定と一緒に書く() {
        // 書かなければ、メモリだけ（空の値も、無いのと同じ）。
        for file in [None, Some("")] {
            assert_eq!(read_session_file(file, true).unwrap().session_file, None);
            assert_eq!(read_session_file(file, false).unwrap().session_file, None);
        }
        assert_eq!(
            read_session_file(Some("/var/tmp/deck/sessions.env"), true)
                .unwrap()
                .session_file,
            Some(PathBuf::from("/var/tmp/deck/sessions.env"))
        );
        // 相対の path は、起きる時に断る（起こした folder から解かない）。
        for file in [
            "sessions.env",
            ".dev/deck-sessions.env",
            "./sessions.env",
            "~/sessions.env",
        ] {
            let error = read_session_file(Some(file), true).unwrap_err();
            assert!(error.contains("絶対の path"), "{file}: {error}");
        }
        // サインインの設定が無いのに書いてあれば、断る。
        let error = read_session_file(Some("/var/tmp/deck/sessions.env"), false).unwrap_err();
        assert!(error.contains("サインインの設定"), "{error}");
    }
}
