//! 画面が、server に出す頼みに、待つ長さの上限（秒）。
//!
//! server の中継は、capture-ledger の答えを 300 秒・検証の daemon の答えを 600 秒まで待って、断りを返す。画面の側にも
//! 上限を置く: server そのものが答えない時に、「読んでいる…」「送っている…」のまま、いつまでも待たないため。上限を
//! 越えたら、頼みを切り、**届かなかった時と同じ扱い**にする（書く頼みは、届いたか分からないので、二重に送らない決めの
//! まま: クロールを始める頼みは、同じ鍵で送り直せる。予定は、送り直す前に、一覧を読み直す）。
//!
//! - 読み（`GET`）は、やり直せるので、短く切る。
//! - 書く頼み（`POST`）のうち、Claude を呼ぶ 2 つ（要約・直し方）と、検証は、答えに分の単位でかかる事が在るので、
//!   server の中継が待つ長さより、少しだけ長く待つ（先に、server の断りを受け取る）。

/// 読み（capture-ledger の API・server 自身の道）。
pub const READ: f64 = 60.0;
/// WACZ の中身の読み（検証の daemon が、WACZ を取って開く）。
pub const WACZ_READ: f64 = 130.0;
/// 書く頼み（クロールを始める・予定・例外・書きかけの確かめ）。
pub const WRITE: f64 = 60.0;
/// Claude を呼ぶ頼み（差分の要約・直し方）。server の中継が待つ 300 秒より、少し長い。
pub const CLAUDE: f64 = 310.0;
/// 検証（検証の daemon が待つ 600 秒より、少し長い）。
pub const VALIDATE: f64 = 610.0;

/// 行き先 `target`（path と `?…`）への頼みに、待つ長さの上限。`post` は、書く頼み（`POST`）か。
pub fn of(post: bool, target: &str) -> f64 {
    let path = target.split('?').next().unwrap_or(target);
    let wacz = path.starts_with("/wacz/");
    match (post, wacz) {
        (false, true) => WACZ_READ,
        (false, false) => READ,
        (true, true) => VALIDATE,
        (true, false) if path.ends_with("/fix") || path.ends_with("/changes/summary") => CLAUDE,
        (true, false) => WRITE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 頼みごとの_待つ長さの上限() {
        let id = "00000000-0000-4000-8000-000000000001";
        for (post, target, limit) in [
            (false, "/api/crawls".to_owned(), READ),
            (false, "/healthz".to_owned(), READ),
            (false, format!("/api/crawls/{id}/links?x=/wacz/"), READ),
            (
                false,
                format!("/wacz/{id}/lines?path=a&from=0&count=200"),
                WACZ_READ,
            ),
            (true, "/api/crawls".to_owned(), WRITE),
            (true, "/api/capture-scripts/check".to_owned(), WRITE),
            (true, format!("/api/schedules/{id}/run"), WRITE),
            (true, format!("/api/crawls/{id}/inline/probe/fix"), CLAUDE),
            (true, format!("/api/archives/{id}/changes/summary"), CLAUDE),
            (
                true,
                format!("/wacz/{id}/validate?locale=ja&profile=spec"),
                VALIDATE,
            ),
            // 名前が `fix` の、このクロール専用の script を読む道は、読み。
            (false, format!("/api/crawls/{id}/inline/fix"), READ),
        ] {
            assert_eq!(of(post, &target), limit, "{target}");
        }
        // server の中継が待つ長さ（capture-ledger 300 秒・検証 600 秒）より、長く待つ物と、短く切る物。
        assert!(CLAUDE > 300.0 && VALIDATE > 600.0 && READ < 300.0 && WRITE < 300.0);
    }
}
