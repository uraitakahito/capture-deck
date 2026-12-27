//! server を起こす binary。
//! - 設定は環境変数（[`capture_deck::config`]）。形が違えば、訳を出して起きない。
//! - 記録は stdout だけ。file を持つのは、設定で場所を渡された時の、セッションの file だけ（[`capture_deck::auth::store`]）。
//! - 止める合図（SIGTERM・SIGINT）で新しい問い合わせを断り、走っている物を終えてから閉じる。
use std::process::ExitCode;
use std::sync::Arc;

use capture_deck::auth::Auth;
use capture_deck::auth::idp::{Idp, PATIENCE};
use capture_deck::auth::store::Store;
use capture_deck::config::{self, Settings};
use capture_deck::outbound::Http;
use capture_deck::relay::{LEDGER_PATIENCE, Ledger};
use capture_deck::wacz::{VALIDATOR_PATIENCE, Validator};
use tokio::signal::unix::{SignalKind, signal};

#[tokio::main]
async fn main() -> ExitCode {
    if std::env::args().len() > 1 {
        eprintln!(
            "使い方: capture-deck-server（引数は無い。設定は環境変数で渡す）\n任意: {}",
            config::OPTIONAL.join("・"),
        );
        return ExitCode::from(2);
    }
    tracing_subscriber::fmt().with_ansi(false).init();
    match serve().await {
        Ok(()) => {
            tracing::info!("capture-deck stopped");
            ExitCode::SUCCESS
        }
        Err(error) => {
            tracing::error!("capture-deck: {error}");
            ExitCode::FAILURE
        }
    }
}

/// 起きて、止める合図まで受け続ける。
async fn serve() -> Result<(), Box<dyn std::error::Error>> {
    let settings = Settings::from_env()?;
    // 止める合図の受け口は、待ち受ける前に作る（起きた行を見てすぐ送られた合図も、受けてから閉じる）。
    let mut term = signal(SignalKind::terminate())?;
    let mut int = signal(SignalKind::interrupt())?;
    let listener = tokio::net::TcpListener::bind(settings.listen).await?;
    // 待ち受けた所を出す（port を 0 にして空いた port を取らせた時も、取れた port が読める）。
    let listen = listener.local_addr()?;
    tracing::info!("capture-deck {} listen={listen}", capture_deck::VERSION);
    let auth = match &settings.sign_in {
        Some(sign_in) => {
            // IdP に登録した戻り先と、1 字も違わない形にする。
            let redirect_uri = format!("http://127.0.0.1:{}/callback", listen.port());
            let idp = Idp::new(
                &sign_in.issuer,
                &sign_in.client_id,
                &redirect_uri,
                Http::new(PATIENCE),
            )?;
            tracing::info!(
                "sign-in: issuer={} client={} redirect_uri={redirect_uri}",
                sign_in.issuer,
                sign_in.client_id
            );
            match &settings.session_file {
                Some(file) => {
                    let store = Store::new(file.clone(), &sign_in.issuer, &sign_in.client_id);
                    let (auth, restored) = Auth::with_store(idp, store).await;
                    // 出すのは、場所と数だけ（中身は出さない）。
                    tracing::info!(
                        "session: file {} (restored {}, dropped {})",
                        file.display(),
                        restored.read,
                        restored.dropped
                    );
                    Some(Arc::new(auth))
                }
                None => {
                    tracing::info!("session: memory only");
                    Some(Arc::new(Auth::new(idp)))
                }
            }
        }
        None => {
            tracing::warn!(
                "sign-in is off: DECK_OIDC_ISSUER and DECK_OIDC_CLIENT_ID are not set; the screen is served to anyone on this machine"
            );
            None
        }
    };
    // 中継は、サインインの設定が在る時だけ（token が無ければ、capture-ledger は何も返さない）。
    let ledger = auth.as_ref().map(|_| Ledger {
        origin: settings.ledger.clone(),
        http: Http::new(LEDGER_PATIENCE),
    });
    let validator = auth.as_ref().map(|_| Validator {
        origin: settings.validator.clone(),
        http: Http::new(VALIDATOR_PATIENCE),
    });
    if ledger.is_some() {
        tracing::info!(
            "relay: /api/* -> {}  /wacz/* -> {}",
            settings.ledger,
            settings.validator
        );
    }
    let config = capture_deck::Config {
        port: listen.port(),
        auth,
        ledger,
        validator,
    };
    axum::serve(listener, capture_deck::app(&config))
        .with_graceful_shutdown(async move {
            let name = tokio::select! {
                _ = term.recv() => "SIGTERM",
                _ = int.recv() => "SIGINT",
            };
            tracing::info!("signal {name}");
        })
        .await?;
    Ok(())
}
