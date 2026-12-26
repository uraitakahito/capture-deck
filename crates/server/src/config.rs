//! 設定（環境変数）。起きる時に 1 度読み、形が違えば起きない。
//!
//! | 名 | 中身 | 既定 |
//! |---|---|---|
//! | `DECK_LISTEN` | 待ち受ける所（`127.0.0.1:<port>`） | `127.0.0.1:7090` |
//!
//! 待ち受けるのは、この機械の中（127.0.0.1）だけ。ほかの address は、起きる時に断る: capture-deck は手元で開く画面で、
//! 外から届く所で動かす備え（https・cookie の守り）を持たない。
use std::net::{Ipv4Addr, SocketAddr};

/// 環境変数の名（使い方に出す）。
pub const OPTIONAL: [&str; 1] = ["DECK_LISTEN"];

/// 待ち受ける所の既定。
const DEFAULT_LISTEN: &str = "127.0.0.1:7090";

/// 読んだ設定。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// 待ち受ける所（127.0.0.1 の port。0 なら、空いた port を取らせる）。
    pub listen: SocketAddr,
}

impl Settings {
    /// 環境変数から読む。
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// 名から値を引く手（`get`）で読む。空の値は、無いのと同じ。
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let listen = get("DECK_LISTEN").filter(|value| !value.is_empty());
        let listen = listen.as_deref().unwrap_or(DEFAULT_LISTEN);
        let listen: SocketAddr = listen.parse().map_err(|_| {
            format!("DECK_LISTEN（{listen}）を読めない。127.0.0.1:<port> の形で書く")
        })?;
        if listen.ip() != Ipv4Addr::LOCALHOST {
            return Err(format!(
                "DECK_LISTEN（{listen}）は、この機械の中（127.0.0.1）ではない。capture-deck は 127.0.0.1 だけで待ち受ける"
            ));
        }
        Ok(Self { listen })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(value: Option<&str>) -> Result<Settings, String> {
        Settings::from_lookup(|name| {
            assert_eq!(name, "DECK_LISTEN");
            value.map(str::to_owned)
        })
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
}
