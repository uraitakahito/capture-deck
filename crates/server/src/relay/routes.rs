//! 中継する道の形の見分け。入出力は無い。
//!
//! capture-ledger へ渡す要求は、ここで決めた形だけ。**判断は capture-ledger がする** —— ここは、中継する形を絞るだけ
//! （起点の URL も、権限も、中身も、見ない）。形は、capture-workbench の `src/lib.mjs`（`WRITE_ROUTES`・
//! `isScreenshotRoute`・`isPackRoute`・`isReadTarget`）と同じ。読む道の path の絞り（[`is_read_target`]）は、初めは、
//! ここで足した物で、capture-workbench も、v0.80.1 から同じ形で絞る。
//!
//! どの関数も、受けるのは **要求の行き先の字そのまま**（path と、付いていれば `?…`。符号は解かない）。

/// `/api/` より後ろを、`/` で分ける。query を持つ形・`/api/` で始まらない形は `None`。
fn segments(target: &str) -> Option<Vec<&str>> {
    let rest = target.strip_prefix("/api/")?;
    (!rest.contains('?')).then(|| rest.split('/').collect())
}

/// 16 進の小文字と `-` だけの、空でない字（クロール・予定の id）。
fn is_id(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b) || b == b'-')
}

/// UUID の形（8-4-4-4-12 の、16 進の小文字）。
pub(crate) fn is_uuid(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    let hex = |part: &str| {
        part.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    groups.len() == 5
        && groups
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(part, len)| part.len() == len && hex(part))
}

/// script の名（英小文字・数字・`-` だけの、空でない字）。
fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// 連番（頭が 0 でない、1〜18 桁の数字）。
fn is_serial(text: &str) -> bool {
    (1..=18).contains(&text.len())
        && !text.starts_with('0')
        && text.bytes().all(|b| b.is_ascii_digit())
}

/// 書く道か。**capture-ledger へそのまま渡す POST は、この形だけ**:
///
/// - `/api/crawls`: クロールを始める
/// - `/api/crawls/<id>/inline/<name>/fix`: そのクロール専用の script の直し方を訊く
/// - `/api/capture-scripts/check`: 書いている途中の script が宣言した変数を訊く（書かないが、source を本文で送る）
/// - `/api/schedules`: 定期実行の予定を作る
/// - `/api/schedules/<id>/<pause|resume|run|repin|delete>`: 予定を操作する
/// - `/api/crawls/<id>/failed`: 走ったままのクロールを締める
/// - `/api/archives/<uuid>/changes/summary`: 2 本の取り込みの差分を要約させる
/// - `/api/robots-exemptions`: robots.txt の例外を登録する
/// - `/api/robots-exemptions/<連番>/revoke`: 例外を取り消す
///
/// 端を固めて照らす: 末尾の足し・query・`%`・`.` を通さない（id と名前の字まで絞るので、`..` で capture-ledger の
/// ほかの道に届かせない）。
pub fn is_write_route(target: &str) -> bool {
    let Some(parts) = segments(target) else {
        return false;
    };
    match parts.as_slice() {
        ["crawls" | "schedules" | "robots-exemptions"] => true,
        ["capture-scripts", "check"] => true,
        ["crawls", id, "inline", name, "fix"] => is_id(id) && is_name(name),
        ["crawls", id, "failed"] => is_id(id),
        [
            "schedules",
            id,
            "pause" | "resume" | "run" | "repin" | "delete",
        ] => is_id(id),
        ["archives", id, "changes", "summary"] => is_uuid(id),
        ["robots-exemptions", id, "revoke"] => is_serial(id),
        _ => false,
    }
}

/// 36 字の、16 進の小文字と `-`（capture-ledger の UUID の長さ）。
fn is_id36(text: &str) -> bool {
    text.len() == 36 && is_id(text)
}

/// 節目のスクリーンショットの道か（`GET /api/archives/<id>/screenshots/<時点>`。絵の byte を返す）。
pub fn is_screenshot_route(target: &str) -> bool {
    let Some(parts) = segments(target) else {
        return false;
    };
    matches!(
        parts.as_slice(),
        ["archives", id, "screenshots", "after-load" | "after-capture-scripts"] if is_id36(id)
    )
}

/// 再生の確かめで比べた絵の道か（`GET /api/archives/<uuid>/fidelity/<試行の uuid>/images/<種類>`。絵の byte を返す）。
/// capture-workbench には無い道。
pub fn is_fidelity_picture_route(target: &str) -> bool {
    let Some(parts) = segments(target) else {
        return false;
    };
    matches!(
        parts.as_slice(),
        ["archives", id, "fidelity", attempt, "images", "capture" | "replay" | "diff"]
            if is_uuid(id) && is_uuid(attempt)
    )
}

/// クロールを 1 つの WACZ に包んで落とす道か（`GET`・`HEAD /api/crawls/<id>/replay-bundle/wacz`。無圧縮の zip で、
/// 数 GB になりうる）。query は、版（`?rev=<1〜10 桁の数字。頭は 0 でない>`）だけ。
pub fn is_pack_route(target: &str) -> bool {
    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (target, None),
    };
    let rev = query.is_none_or(|query| {
        query
            .strip_prefix("rev=")
            .is_some_and(|rev| rev.len() <= 10 && is_serial(rev))
    });
    let Some(parts) = segments(path) else {
        return false;
    };
    rev && matches!(parts.as_slice(), ["crawls", id, "replay-bundle", "wacz"] if is_id36(id))
}

/// byte の答えを返す道か（絵と、包んだ WACZ）。この道の答えは、上流の見出しを多めに通す（[`super::PASS_BYTES`]）。
///
/// capture-ledger の読む道で、byte を返すのは、節目の絵・再生の確かめの絵・包んだ WACZ だけ。取れなかった時の絵（`…/trace/failure-screenshot`）は、
/// JSON の中に入って返るので、字の道。
pub fn is_bytes_route(target: &str) -> bool {
    is_screenshot_route(target) || is_fidelity_picture_route(target) || is_pack_route(target)
}

/// byte を返す道を指すのに、その道の決めた形でない行き先か:
///
/// - 絵の道に query・包んだ WACZ の道に `rev` のほかの query
/// - 再生の確かめで比べた絵の道の形なのに、id が UUID の小文字でない・知らない種類（capture-ledger は、大文字の id でも
///   絵を返す）
///
/// 字の道として流すと、上流が付けた守りの印（`sandbox`）と、落とす file の名・長さが落ちるので、中継は、この形を断る。
pub fn is_misshapen_bytes_target(target: &str) -> bool {
    let path = target.split_once('?').map_or(target, |(path, _)| path);
    let picture = segments(path).is_some_and(|parts| {
        matches!(
            parts.as_slice(),
            ["archives", _, "fidelity", _, "images", ..]
        )
    });
    (picture || is_bytes_route(path)) && !is_bytes_route(target)
}

/// 読む道として、capture-ledger へ渡してよい行き先か。
///
/// capture-ledger の読む道の path は、英数字と `-`・`_`・`.` の区切りだけでできている。それに合わせて、path
/// （`?` より前）を絞る:
/// - `/api/` で始まる
/// - 区切りは、空でなく（`//` を持たない）、`.`・`..` でもない
/// - 字は、英数字と `-`・`_`・`.`・`~` だけ（`%` を通さないので、`%2e`・`%2f`・`%5c` の形で `..` や区切りを運べない）
///
/// query は、印字できる ASCII だけ（`#` と `\\` は通さない）。全体で [`MAX_TARGET`] 字まで。
pub fn is_read_target(target: &str) -> bool {
    if target.len() > MAX_TARGET {
        return false;
    }
    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path, query),
        None => (target, ""),
    };
    let Some(rest) = path.strip_prefix("/api/") else {
        return false;
    };
    let plain = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~'))
    };
    let query_ok = query
        .bytes()
        .all(|b| (0x21..=0x7e).contains(&b) && b != b'#' && b != b'\\');
    rest.split('/').all(plain) && query_ok
}

/// 中継する行き先の長さの上限（path と query）。
pub const MAX_TARGET: usize = 8 * 1024;

#[cfg(test)]
mod tests {
    use super::*;

    const UUID: &str = "5b0c0003-6a1e-4000-8000-000000000003";
    const ATTEMPT: &str = "5b0c0003-6a1e-4000-8000-0000000000a1";

    #[test]
    fn 書く道の形を受ける() {
        for target in [
            "/api/crawls".to_owned(),
            format!("/api/crawls/{UUID}/inline/my-script-2/fix"),
            "/api/capture-scripts/check".to_owned(),
            "/api/schedules".to_owned(),
            format!("/api/schedules/{UUID}/pause"),
            format!("/api/schedules/{UUID}/resume"),
            format!("/api/schedules/{UUID}/run"),
            format!("/api/schedules/{UUID}/repin"),
            format!("/api/schedules/{UUID}/delete"),
            format!("/api/crawls/{UUID}/failed"),
            format!("/api/archives/{UUID}/changes/summary"),
            "/api/robots-exemptions".to_owned(),
            "/api/robots-exemptions/1/revoke".to_owned(),
            "/api/robots-exemptions/123456789012345678/revoke".to_owned(),
        ] {
            assert!(is_write_route(&target), "{target}");
        }
    }

    #[test]
    fn 書く道でない形は受けない() {
        for target in [
            "/api/crawls/".to_owned(),
            "/api/crawls?x=1".to_owned(),
            "/api/crawls/x".to_owned(),
            "/api/Crawls".to_owned(),
            "/crawls".to_owned(),
            "/api//crawls".to_owned(),
            "/api/capture-scripts".to_owned(),
            "/api/capture-scripts/check/".to_owned(),
            format!("/api/crawls/{UUID}"),
            format!("/api/crawls/{UUID}/pages"),
            format!("/api/crawls/{UUID}/replay-bundle"),
            format!("/api/crawls/{UUID}/hidden-scripts"),
            format!("/api/crawls/{UUID}/index"),
            format!("/api/archives/{UUID}/url"),
            format!("/api/crawls/{UUID}/inline/My_Script/fix"),
            format!("/api/crawls/{UUID}/inline/a%2Fb/fix"),
            format!("/api/crawls/{UUID}/inline/../fix"),
            format!("/api/crawls/{UUID}/inline//fix"),
            "/api/crawls/../schedules".to_owned(),
            "/api/crawls/%2e%2e/failed".to_owned(),
            "/api/crawls/ABCDEF/failed".to_owned(),
            format!("/api/schedules/{UUID}/destroy"),
            format!("/api/schedules/{UUID}/pause/"),
            format!("/api/schedules/{UUID}/pause?x=1"),
            "/api/archives/5b0c0003/changes/summary".to_owned(),
            format!("/api/archives/{}/changes/summary", UUID.to_uppercase()),
            "/api/robots-exemptions/0/revoke".to_owned(),
            "/api/robots-exemptions/01/revoke".to_owned(),
            "/api/robots-exemptions/1234567890123456789/revoke".to_owned(),
            "/api/robots-exemptions/1a/revoke".to_owned(),
            "/api/sink/x/y".to_owned(),
            String::new(),
        ] {
            assert!(!is_write_route(&target), "{target}");
        }
    }

    #[test]
    fn 絵と_包んだ_wacz_の道を見分ける() {
        assert!(is_screenshot_route(&format!(
            "/api/archives/{UUID}/screenshots/after-load"
        )));
        assert!(is_screenshot_route(&format!(
            "/api/archives/{UUID}/screenshots/after-capture-scripts"
        )));
        for kind in ["capture", "replay", "diff"] {
            let target = format!("/api/archives/{UUID}/fidelity/{ATTEMPT}/images/{kind}");
            assert!(is_fidelity_picture_route(&target), "{target}");
            assert!(is_bytes_route(&target), "{target}");
        }
        assert!(is_pack_route(&format!(
            "/api/crawls/{UUID}/replay-bundle/wacz"
        )));
        assert!(is_pack_route(&format!(
            "/api/crawls/{UUID}/replay-bundle/wacz?rev=12"
        )));
        assert!(is_pack_route(&format!(
            "/api/crawls/{UUID}/replay-bundle/wacz?rev=1234567890"
        )));
        for target in [
            format!("/api/archives/{UUID}/screenshots/after-behaviors"),
            format!("/api/archives/{UUID}/screenshots/after-load?x=1"),
            format!("/api/archives/{UUID}/screenshots/after-load/"),
            "/api/archives/short/screenshots/after-load".to_owned(),
            format!("/api/archives/{UUID}/fidelity"),
            format!("/api/archives/{UUID}/fidelity/{ATTEMPT}/images/heatmap"),
            format!("/api/archives/{UUID}/fidelity/{ATTEMPT}/images/capture/"),
            format!("/api/archives/{UUID}/fidelity/{ATTEMPT}/images/capture?v=1"),
            format!("/api/archives/{UUID}/fidelity/{ATTEMPT}/images/../capture"),
            format!("/api/archives/{UUID}/fidelity/x/images/capture"),
            format!("/api/archives/{UUID}/fidelity/%2e%2e/images/capture"),
            format!("/api/archives/x/fidelity/{ATTEMPT}/images/capture"),
            format!(
                "/api/archives/{}/fidelity/{ATTEMPT}/images/capture",
                UUID.to_uppercase()
            ),
            format!("/api/crawls/{UUID}/replay-bundle/wacz?rev=0"),
            format!("/api/crawls/{UUID}/replay-bundle/wacz?rev=12345678901"),
            format!("/api/crawls/{UUID}/replay-bundle/wacz?rev=1&x=2"),
            format!("/api/crawls/{UUID}/replay-bundle/wacz?"),
            format!("/api/crawls/{UUID}/replay-bundle/wacz/"),
            format!("/api/crawls/{UUID}/replay-bundle"),
        ] {
            assert!(!is_bytes_route(&target), "{target}");
        }
    }

    #[test]
    fn byte_の道の_決めた形でない行き先を見分ける() {
        for target in [
            format!("/api/archives/{UUID}/screenshots/after-load?v=1"),
            format!("/api/archives/{UUID}/screenshots/after-capture-scripts?"),
            format!("/api/archives/{UUID}/fidelity/{ATTEMPT}/images/diff?v=1"),
            format!("/api/archives/{UUID}/fidelity/{ATTEMPT}/images/heatmap"),
            format!(
                "/api/archives/{}/fidelity/{ATTEMPT}/images/diff",
                UUID.to_uppercase()
            ),
            format!("/api/archives/{UUID}/fidelity/x/images/diff"),
            format!("/api/crawls/{UUID}/replay-bundle/wacz?rev=1&x=2"),
            format!("/api/crawls/{UUID}/replay-bundle/wacz?rev=0"),
            format!("/api/crawls/{UUID}/replay-bundle/wacz?x=1"),
        ] {
            assert!(is_misshapen_bytes_target(&target), "{target}");
            // 字の道としては、通る形（だから、中継が、先に断る）。
            assert!(is_read_target(&target) || target.ends_with('?'), "{target}");
        }
        for target in [
            format!("/api/archives/{UUID}/screenshots/after-load"),
            format!("/api/crawls/{UUID}/replay-bundle/wacz"),
            format!("/api/crawls/{UUID}/replay-bundle/wacz?rev=3"),
            format!("/api/crawls/{UUID}/pages/1/trace/failure-screenshot?x=1"),
            "/api/crawls?limit=1".to_owned(),
            format!("/api/archives/{UUID}/fidelity"),
            format!("/api/archives/{UUID}/fidelity/{ATTEMPT}/images/diff"),
        ] {
            assert!(!is_misshapen_bytes_target(&target), "{target}");
        }
    }

    #[test]
    fn 読む道の行き先を受ける() {
        for target in [
            "/api/crawls".to_owned(),
            "/api/crawls?limit=50&state=running".to_owned(),
            format!("/api/crawls/{UUID}/pages/12/log"),
            format!("/api/crawls/{UUID}/inline/my-script"),
            format!("/api/crawls/{UUID}/robots-txt/{}", "a".repeat(64)),
            "/api/history?url=https%3A%2F%2Fexample.com%2Fa%3Fb%3D1".to_owned(),
            "/api/search?q=%E6%97%A5%E6%9C%AC&lang=ja".to_owned(),
            "/api/me".to_owned(),
        ] {
            assert!(is_read_target(&target), "{target}");
        }
    }

    #[test]
    fn 読む道でも_別の道へ化ける形は受けない() {
        let long = format!("/api/search?q={}", "a".repeat(MAX_TARGET));
        for target in [
            "/api/",
            "/api",
            "/healthz",
            "/api/../healthz",
            "/api/crawls/..",
            "/api/crawls/./x",
            "/api/%2e%2e/healthz",
            "/api/crawls/%2E%2E/x",
            "/api/crawls%2f..%2fsink",
            "/api/crawls%5c..",
            "/api//crawls",
            "/api/crawls//pages",
            "/api/crawls/",
            "/api/crawls\\x",
            "/api/crawls;x=1",
            "/api/crawls x",
            "/api/crawls\r\nx",
            "/api/crawls/日本",
            "/api/crawls?q=日本",
            "/api/crawls?q=a b",
            "/api/crawls?q=a#b",
            "/api/crawls?q=a\\b",
            "//api/crawls",
            "http://evil.example/api/crawls",
            long.as_str(),
            "",
        ] {
            assert!(!is_read_target(target), "{target:?}");
        }
    }
}
