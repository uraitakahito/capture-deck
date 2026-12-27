//! セッションの file（手元の開発の環境のための物）。server を起こし直しても、サインインが切れないようにする。
//!
//! 手本は capture-workbench の `sessionFile`（`src/auth.mjs`）。同じ決まりを写した。形は `KEY=値` の行（最初の `=` で切る）:
//!
//! ```text
//! DECK_SESSIONS_ISSUER=<発行元>
//! DECK_SESSIONS_CLIENT_ID=<client の ID>
//! S_<セッションの id>=<base64url の JSON { accessToken, refreshToken, at }>
//! ```
//!
//! **この file には、cookie の値（セッションの id）と token が載る。** だから:
//!
//! - 書くのは、設定（`DECK_SESSION_FILE`）で場所を渡された時だけ。場所は、絶対の path だけを受ける（[`crate::config`]）。
//!   発行元は、この server では、いつも、この機械の中の IdP（設定が、ほかを受けない）。
//! - 権限は、いつも 0600（持ち主だけ）。隣の一時の file（`<file>.tmp.env`）に 0600 で書いてから、名を替える（書きかけを
//!   残さない。在る file の権限に頼らない）。親の folder を作る時は、0700 で作る。
//! - 載せるのは、新しい方から [`FILED_KEEP`] 個まで。
//! - 読む時、発行元か client が今の設定と違えば、行を 1 つも読まない（IdP を作り直した後の物で、取り直せない）。サインイン
//!   から 30 日（[`super::flow::SESSION_MS`]）を過ぎた行・サインインの時刻が先の行・読めない行も捨てる。
//! - 読む前に、ふつうの file（symlink でない）で、持ち主のほかに権限が無い事を見る。合わなければ、読まない（ほかの
//!   利用者が置いた・書き替えられる file から、セッションを戻さない。持ち主が別人で、ほかに権限の無い file は、
//!   そもそも開けない）。
//! - **中身は、どこにも出さない**（記録に出すのは、読んだ数・捨てた数・誤りの種類だけ）。
//!
//! 読めない・書けない時は、止まらずに、メモリだけで続ける（訳を 1 行出す）。書けなかった時は、古い file も消す
//! （消したはずのセッションを、起こし直しで戻さない）。
//!
//! 1 つの file は、1 つの server だけが使う（2 つの server に同じ場所を渡すと、片方が消したセッションを、もう片方が
//! 書き戻す）。
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::Value;
use tokio::fs;
use tokio::io::AsyncWriteExt as _;

use super::flow::{MAX_SESSIONS, SESSION_MS, Secret, Tokens};

/// file に載せるセッションの数の上限（新しい方から）。
pub const FILED_KEEP: usize = 10;

const ISSUER_KEY: &str = "DECK_SESSIONS_ISSUER";
const CLIENT_KEY: &str = "DECK_SESSIONS_CLIENT_ID";
/// セッションの行の頭。続く字が、セッションの id。
const ROW: &str = "S_";
/// 読む file の大きさの上限（10 個の行は、数十 KiB に収まる。際限なく読まない）。
const MAX_FILE: u64 = 1024 * 1024;

/// セッション 1 つ（file に載せる・file から戻す形）。`Debug` は持たない（id も token も、字にして出す道を作らない）。
#[derive(Clone, PartialEq, Eq)]
pub struct Row {
    /// セッションの id（cookie に書く字）。
    pub id: String,
    pub tokens: Tokens,
    /// サインインした時刻（UNIX のミリ秒）。
    pub at: u64,
}

/// file から読んだ結果。
#[derive(Default)]
pub struct Loaded {
    /// 使えるセッション。
    pub rows: Vec<Row>,
    /// 捨てた行の数（発行元か client が違う・寿命を過ぎた・読めない）。
    pub dropped: usize,
}

/// セッションの file。
pub struct Store {
    path: PathBuf,
    issuer: String,
    client_id: String,
}

impl Store {
    /// `path`（絶対の path）の file を、発行元 `issuer` と client `client_id` のセッションの置き場にする。
    pub fn new(path: PathBuf, issuer: &str, client_id: &str) -> Self {
        Self {
            path,
            issuer: issuer.to_owned(),
            client_id: client_id.to_owned(),
        }
    }

    /// file の場所。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 一時の file の場所（file の隣。名も `.env` で終えるので、在る間も、「開かない」決まりが当たる）。名は、いつも同じ:
    /// 書くのは 1 つずつ（まとめ役の錠）なので、ぶつからない。前の起動が、書いている途中で止まって残した物も、次に書く
    /// 時に消える。
    fn temporary(&self) -> PathBuf {
        let mut temporary = self.path.clone().into_os_string();
        temporary.push(".tmp.env");
        PathBuf::from(temporary)
    }

    /// file を読む。`now` は、今の時刻（UNIX のミリ秒）。無い file は、空。読めない file も、空（訳を 1 行出す）。
    pub async fn read(&self, now: u64) -> Loaded {
        let text = match read_capped(&self.path).await {
            Ok(Some(text)) => text,
            Ok(None) => return Loaded::default(),
            Err(kind) => {
                tracing::warn!(
                    "session file: cannot read ({kind}); starting empty: {}",
                    self.path.display()
                );
                return Loaded::default();
            }
        };
        let (mut issuer, mut client_id) = (None, None);
        let mut rows = Vec::new();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            if line.starts_with('#') || key.is_empty() {
                continue;
            }
            match key.strip_prefix(ROW) {
                Some(id) => rows.push((id, value)),
                None if key == ISSUER_KEY => issuer = Some(value),
                None if key == CLIENT_KEY => client_id = Some(value),
                None => {}
            }
        }
        if issuer != Some(self.issuer.as_str()) || client_id != Some(self.client_id.as_str()) {
            return Loaded {
                rows: Vec::new(),
                dropped: rows.len(),
            };
        }
        let mut loaded = Loaded::default();
        for (id, encoded) in rows {
            match row(id, encoded, now) {
                Some(row) if loaded.rows.len() < MAX_SESSIONS => loaded.rows.push(row),
                _ => loaded.dropped += 1,
            }
        }
        loaded
    }

    /// `rows` のうち、新しい方から [`FILED_KEEP`] 個を、file に書く。書けなければ、訳を 1 行出して、戻る（セッションは、
    /// メモリで続く）。
    pub async fn save(&self, mut rows: Vec<Row>) {
        rows.sort_by_key(|row| std::cmp::Reverse(row.at));
        rows.truncate(FILED_KEEP);
        let mut text = format!(
            "# capture-deck のセッション（手元の開発の環境だけ）。cookie の値と token が載る —— 開かない・写さない\n{ISSUER_KEY}={}\n{CLIENT_KEY}={}\n",
            self.issuer, self.client_id
        );
        for row in &rows {
            let entry = serde_json::json!({
                "accessToken": row.tokens.access.expose(),
                "refreshToken": row.tokens.refresh.as_ref().map(Secret::expose),
                "at": row.at,
            });
            text.push_str(&format!(
                "{ROW}{}={}\n",
                row.id,
                URL_SAFE_NO_PAD.encode(entry.to_string())
            ));
        }
        let temporary = self.temporary();
        if let Err(error) = write_private(&temporary, &self.path, text.as_bytes()).await {
            // 書きかけと、古い file を消す（古い file には、もう消したセッションが載っているかもしれない）。
            let _ = fs::remove_file(&temporary).await;
            let stale = match fs::remove_file(&self.path).await {
                Ok(()) => "removed",
                Err(gone) if gone.kind() == std::io::ErrorKind::NotFound => "absent",
                Err(_) => "LEFT IN PLACE",
            };
            tracing::warn!(
                "session file: cannot write ({}); sessions stay in memory only; the old file: {stale}: {}",
                error.kind(),
                self.path.display()
            );
        }
    }
}

/// file を、字として読む。無ければ `Ok(None)`。ふつうの file でない・持ち主のほかに権限が在る・大きすぎる・字でない・
/// 読めない時は、誤りの種類。
async fn read_capped(path: &Path) -> Result<Option<String>, String> {
    // symlink は、たどらずに見る。
    let metadata = match fs::symlink_metadata(path).await {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.kind().to_string()),
    };
    if !metadata.file_type().is_file() {
        return Err("not a regular file".to_owned());
    }
    if metadata.permissions().mode() & 0o077 != 0 {
        return Err("accessible by group or others".to_owned());
    }
    if metadata.len() > MAX_FILE {
        return Err("too large".to_owned());
    }
    match fs::read_to_string(path).await {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.kind().to_string()),
    }
}

/// サインインの時刻が、今より先でも受ける幅（ミリ秒。時計の小さなずれ）。これより先の行は、捨てる（寿命が、切れなくなる）。
const CLOCK_SKEW_MS: u64 = 5 * 60 * 1000;

/// 行 1 つを読む。使えなければ `None`（id が空・id の字が違う・JSON でない・欄の型が違う・寿命を過ぎた・時刻が先）。
fn row(id: &str, encoded: &str, now: u64) -> Option<Row> {
    // セッションの id は、base64url の字（この server が、乱数から作る）。
    let shaped = !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));
    if !shaped {
        return None;
    }
    let entry: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(encoded).ok()?).ok()?;
    let access = entry.get("accessToken")?.as_str()?;
    let refresh = match entry.get("refreshToken") {
        None | Some(Value::Null) => None,
        Some(refresh) => Some(Secret::new(refresh.as_str()?)),
    };
    let at = entry.get("at")?.as_u64()?;
    let alive = at <= now.saturating_add(CLOCK_SKEW_MS) && now.saturating_sub(at) <= SESSION_MS;
    alive.then(|| Row {
        id: id.to_owned(),
        tokens: Tokens {
            access: Secret::new(access),
            refresh,
        },
        at,
    })
}

/// `bytes` を、持ち主だけが読める file として `path` に置く: `temporary` に 0600 で新しく作って書き、`path` へ名を替える。
async fn write_private(temporary: &Path, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // 親の folder が無ければ、持ち主だけが入れる形で作る（在る folder の権限は、変えない）。
    if let Some(parent) = path.parent() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(parent)
            .await?;
    }
    // 残っている一時の file は、消してから作る（`create_new` は、在る file も symlink も開かない。権限は、作る時に決まる）。
    match fs::remove_file(temporary).await {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(temporary)
        .await?;
    file.write_all(bytes).await?;
    file.sync_all().await?;
    fs::rename(temporary, path).await
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    const ISSUER: &str = "http://127.0.0.1:4566/pool";
    const CLIENT: &str = "deck-client";
    const NOW: u64 = 1_800_000_000_000;

    /// 試験ごとの、空の folder（一時の置き場の下）。
    async fn folder() -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let folder = std::env::temp_dir().join(format!(
            "capture-deck-store-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&folder).await;
        fs::create_dir_all(&folder)
            .await
            .expect("試験の folder を作れる");
        folder
    }

    /// 試験の file を、持ち主だけが読める形で置く。
    async fn plant(path: &Path, bytes: impl AsRef<[u8]>) {
        fs::write(path, bytes).await.unwrap();
        fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .await
            .unwrap();
    }

    fn store(folder: &Path) -> Store {
        Store::new(folder.join("deck-sessions.env"), ISSUER, CLIENT)
    }

    fn session(id: &str, at: u64, refresh: Option<&str>) -> Row {
        Row {
            id: id.to_owned(),
            tokens: Tokens {
                access: Secret::new(format!("access-of-{id}")),
                refresh: refresh.map(Secret::new),
            },
            at,
        }
    }

    #[tokio::test]
    async fn 書いた物を_読み戻せる() {
        let folder = folder().await;
        let store = store(&folder);
        let rows = vec![
            session("newer_-AZaz09", NOW - 1000, Some("refresh-1")),
            session("older", NOW - 5000, None),
        ];
        store.save(rows.clone()).await;
        let loaded = store.read(NOW).await;
        assert!(loaded.rows == rows);
        assert_eq!(loaded.dropped, 0);
        // 無い file は、空。
        let nothing = Store::new(folder.join("nothing.env"), ISSUER, CLIENT)
            .read(NOW)
            .await;
        assert!(nothing.rows.is_empty());
        assert_eq!(nothing.dropped, 0);
        fs::remove_dir_all(folder).await.ok();
    }

    #[tokio::test]
    async fn 権限は_いつも_0600_で_一時の_file_を残さない() {
        let folder = folder().await;
        let store = store(&folder);
        // 先に、誰でも読める file が在っても、書いた後は 0600。
        fs::write(store.path(), "old").await.unwrap();
        fs::set_permissions(store.path(), std::fs::Permissions::from_mode(0o644))
            .await
            .unwrap();
        store.save(vec![session("a", NOW, None)]).await;
        let mode = fs::metadata(store.path())
            .await
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        // 前の起動が残した、誰でも読める一時の file が在っても、同じ。
        let stale = store.temporary();
        fs::write(&stale, "stale").await.unwrap();
        fs::set_permissions(&stale, std::fs::Permissions::from_mode(0o666))
            .await
            .unwrap();
        store.save(vec![session("b", NOW, None)]).await;
        let mode = fs::metadata(store.path())
            .await
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        let mut entries = fs::read_dir(&folder).await.unwrap();
        let mut left = Vec::new();
        while let Some(entry) = entries.next_entry().await.unwrap() {
            left.push(entry.file_name());
        }
        assert_eq!(left, ["deck-sessions.env"]);
        assert!(store.read(NOW).await.rows == [session("b", NOW, None)]);
        fs::remove_dir_all(folder).await.ok();
    }

    #[tokio::test]
    async fn 載せるのは_新しい方から_10_個まで() {
        let folder = folder().await;
        let store = store(&folder);
        let rows: Vec<Row> = (0..25u64)
            .map(|at| session(&format!("s{at}"), NOW - at * 1000, None))
            .collect();
        // 古い順に渡しても、新しい方が残る。
        store.save(rows.iter().rev().cloned().collect()).await;
        let loaded = store.read(NOW).await;
        assert!(loaded.rows == rows[..FILED_KEEP]);
        fs::remove_dir_all(folder).await.ok();
    }

    #[tokio::test]
    async fn 発行元か_client_が違えば_1_つも読まない() {
        let folder = folder().await;
        let store = store(&folder);
        store
            .save(vec![session("a", NOW, None), session("b", NOW, None)])
            .await;
        for (issuer, client_id) in [
            ("http://127.0.0.1:4566/other-pool", CLIENT),
            (ISSUER, "other-client"),
        ] {
            let loaded = Store::new(store.path().to_path_buf(), issuer, client_id)
                .read(NOW)
                .await;
            assert!(loaded.rows.is_empty(), "{issuer} {client_id}");
            assert_eq!(loaded.dropped, 2);
        }
        // 発行元と client の行が無い file も、読まない。
        fs::write(store.path(), "S_a=e30\n").await.unwrap();
        let loaded = store.read(NOW).await;
        assert!(loaded.rows.is_empty());
        assert_eq!(loaded.dropped, 1);
        fs::remove_dir_all(folder).await.ok();
    }

    #[tokio::test]
    async fn 寿命を過ぎた行と_読めない行は_捨てる() {
        let folder = folder().await;
        let store = store(&folder);
        let encode = |entry: Value| URL_SAFE_NO_PAD.encode(entry.to_string());
        let good = |at: u64| encode(serde_json::json!({ "accessToken": "a", "at": at }));
        let lines = [
            "# 注の行".to_owned(),
            String::new(),
            "no-equals".to_owned(),
            "=empty-key".to_owned(),
            "UNKNOWN=1".to_owned(),
            format!("{ISSUER_KEY}={ISSUER}"),
            format!("{CLIENT_KEY}={CLIENT}"),
            // 使える 2 つ（ちょうど 30 日・refreshToken が null）。
            format!("S_edge={}", good(NOW - SESSION_MS)),
            format!(
                "S_null={}",
                encode(serde_json::json!({ "accessToken": "a", "refreshToken": null, "at": NOW }))
            ),
            // 時計の小さなずれ（先の時刻）は、受ける。
            format!("S_skew={}", good(NOW + CLOCK_SKEW_MS)),
            // 捨てる物: 30 日を 1 ミリ秒過ぎた・時刻が先すぎる・id が空・id の字が違う・base64 でない・JSON でない・欄が無い・
            // 型が違う。
            format!("S_old={}", good(NOW - SESSION_MS - 1)),
            format!("S_future={}", good(NOW + CLOCK_SKEW_MS + 1)),
            format!("S_forever={}", good(u64::MAX)),
            format!("S_={}", good(NOW)),
            format!("S_a/b={}", good(NOW)),
            "S_b64=***".to_owned(),
            format!("S_json={}", URL_SAFE_NO_PAD.encode("not json")),
            format!("S_noaccess={}", encode(serde_json::json!({ "at": NOW }))),
            format!(
                "S_noat={}",
                encode(serde_json::json!({ "accessToken": "a" }))
            ),
            format!(
                "S_badat={}",
                encode(serde_json::json!({ "accessToken": "a", "at": "now" }))
            ),
            format!(
                "S_badrefresh={}",
                encode(serde_json::json!({ "accessToken": "a", "refreshToken": 7, "at": NOW }))
            ),
        ];
        plant(store.path(), lines.join("\n")).await;
        let loaded = store.read(NOW).await;
        let ids: Vec<&str> = loaded.rows.iter().map(|row| row.id.as_str()).collect();
        assert_eq!(ids, ["edge", "null", "skew"]);
        assert_eq!(loaded.dropped, 11);
        fs::remove_dir_all(folder).await.ok();
    }

    #[tokio::test]
    async fn 読めない_書けない時は_止まらずに_空で続ける() {
        let folder = folder().await;
        // file の所に、folder が在る（読めない・名を替えられない）。
        let store = Store::new(folder.clone(), ISSUER, CLIENT);
        assert!(store.read(NOW).await.rows.is_empty());
        store.save(vec![session("a", NOW, None)]).await;
        assert!(folder.is_dir());
        // 書きかけは、残さない。
        assert!(!store.temporary().exists());

        // 書けなかった時は、古い file も消す（消したはずのセッションを、起こし直しで戻さない）。
        let locked = folder.join("locked");
        fs::create_dir_all(&locked).await.unwrap();
        let kept = Store::new(locked.join("deck-sessions.env"), ISSUER, CLIENT);
        kept.save(vec![session("a", NOW, None)]).await;
        assert_eq!(kept.read(NOW).await.rows.len(), 1);
        // 一時の file の所に、空でない folder を置いて、書けなくする。
        fs::create_dir_all(kept.temporary().join("in-the-way"))
            .await
            .unwrap();
        kept.save(Vec::new()).await;
        assert!(!kept.path().exists());
        assert!(kept.read(NOW).await.rows.is_empty());
        // 字でない file。
        let binary = Store::new(folder.join("binary.env"), ISSUER, CLIENT);
        plant(binary.path(), [0xff, 0xfe, 0x00]).await;
        assert!(binary.read(NOW).await.rows.is_empty());
        // 大きすぎる file。
        let huge = Store::new(folder.join("huge.env"), ISSUER, CLIENT);
        plant(huge.path(), vec![b'#'; MAX_FILE as usize + 1]).await;
        assert!(huge.read(NOW).await.rows.is_empty());
        // 親の folder が無ければ、持ち主だけが入れる形で作る。
        let deep = Store::new(folder.join("a/b/deck-sessions.env"), ISSUER, CLIENT);
        deep.save(vec![session("a", NOW, None)]).await;
        assert_eq!(deep.read(NOW).await.rows.len(), 1);
        for made in ["a", "a/b"] {
            let mode = fs::metadata(folder.join(made))
                .await
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o700, "{made}");
        }
        fs::remove_dir_all(folder).await.ok();
    }

    #[tokio::test]
    async fn file_の形は_注と_発行元と_client_と_セッションの行() {
        let folder = folder().await;
        let store = store(&folder);
        store
            .save(vec![session("abc", NOW, Some("refresh-1"))])
            .await;
        let text = fs::read_to_string(store.path()).await.unwrap();
        let mut lines = text.lines();
        assert!(lines.next().unwrap().starts_with('#'));
        assert_eq!(
            lines.next(),
            Some(format!("{ISSUER_KEY}={ISSUER}").as_str())
        );
        assert_eq!(
            lines.next(),
            Some(format!("{CLIENT_KEY}={CLIENT}").as_str())
        );
        let row = lines.next().unwrap();
        assert!(row.starts_with("S_abc="));
        assert_eq!(lines.next(), None);
        fs::remove_dir_all(folder).await.ok();
    }

    #[tokio::test]
    async fn ほかの人が触れる_file_と_symlink_は_読まない() {
        let folder = folder().await;
        let store = store(&folder);
        store.save(vec![session("a", NOW, None)]).await;
        assert_eq!(store.read(NOW).await.rows.len(), 1);
        // group や other に、読む・書く権限が在る file は、読まない。
        for mode in [0o640, 0o604, 0o620, 0o602, 0o666] {
            fs::set_permissions(store.path(), std::fs::Permissions::from_mode(mode))
                .await
                .unwrap();
            assert!(store.read(NOW).await.rows.is_empty(), "{mode:o}");
        }
        // 次に書くと、持ち主だけの file に替わり、また読める。
        store.save(vec![session("b", NOW, None)]).await;
        assert!(store.read(NOW).await.rows == [session("b", NOW, None)]);

        // symlink は、指す先が良い file でも、読まない。書く時は、symlink を、ふつうの file で置き換える。
        let real = folder.join("real.env");
        fs::rename(store.path(), &real).await.unwrap();
        fs::symlink(&real, store.path()).await.unwrap();
        assert!(store.read(NOW).await.rows.is_empty());
        store.save(vec![session("c", NOW, None)]).await;
        assert!(
            fs::symlink_metadata(store.path())
                .await
                .unwrap()
                .file_type()
                .is_file()
        );
        assert!(store.read(NOW).await.rows == [session("c", NOW, None)]);
        // 指されていた file は、書き替えていない。
        let untouched = Store::new(real, ISSUER, CLIENT).read(NOW).await;
        assert!(untouched.rows == [session("b", NOW, None)]);
        fs::remove_dir_all(folder).await.ok();
    }
}
