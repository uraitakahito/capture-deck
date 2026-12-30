//! 画面が、server に出す頼みに、待つ長さの上限（秒）。
//!
//! server の中継は、capture-ledger の答えを 300 秒・検証の daemon の答えを 600 秒まで待って、断りを返す（token が
//! 切れていれば、取り直して、もう 1 度送る）。画面の側にも
//! 上限を置く: server そのものが答えない時に、「読んでいる…」「送っている…」のまま、いつまでも待たないため。上限を
//! 越えたら、頼みを切り、**届かなかった時と同じ扱い**にする（書く頼みは、届いたか分からないので、二重に送らない決めの
//! まま: クロールを始める頼みは、同じ鍵で送り直せる。予定は、送り直す前に、一覧を読み直す）。
//!
//! - 読み（`GET`）は、やり直しても害が無いので、短く切る。
//! - 書く頼み（`POST`）は、**server の中継が諦めた後に、諦める**（中継が 1 つの頼みに掛けうる、いちばん長い時間より、
//!   長く待つ）。画面が先に諦めると、「届いたか分からない」と言った後に、server の側で書けてしまう事が在り、鍵の無い
//!   頼み（予定への操作・予定を作る・例外）を送り直すと、二重になる。ふつうは、中継の断り（502・504）が先に届き、
//!   画面の上限は、server そのものが答えない時にだけ効く。中継の、いちばん長い時間は: capture-ledger へ 1 度（300 秒）
//!   ＋ 401 の後の token の取り直し（IdP へ 2 度。10 秒ずつ）＋ 送り直し（300 秒）＝ 620 秒。検証は、その後に、daemon を
//!   待つ（600 秒）ので、1,220 秒。**この比べは、server の crate が、compile の時に確かめる**（`relay` の module。中継の
//!   待つ長さを変えたら、そこで止まる）。
//!
//! 上限は、答えの本文を読み終えるまでに掛かる（中継の待ちは、答えの頭が届くまで）。相手は、同じ機械の server で、
//! 本文は小さいので、分けて量らない。

/// 読み（capture-ledger の API・server 自身の道）。
pub const READ: f64 = 60.0;
/// WACZ の中身の読み（検証の daemon が、WACZ を取って開くので、ふつうの読みの倍。量って決めた数ではない）。
pub const WACZ_READ: f64 = 120.0;
/// 書く頼み（クロールを始める・予定・例外・書きかけの確かめ・Claude を呼ぶ 2 つ）。server の中継が、1 つの頼みに
/// 掛けうる、いちばん長い時間（620 秒）より、長い。
pub const WRITE: f64 = 660.0;
/// 検証（server の中継が掛けうる、いちばん長い時間（1,220 秒）より、長い）。
pub const VALIDATE: f64 = 1260.0;

/// 行き先 `target`（path と `?…`）への頼みに、待つ長さの上限。`post` は、書く頼み（`POST`）か。
pub fn of(post: bool, target: &str) -> f64 {
    let path = target.split('?').next().unwrap_or(target);
    let wacz = path.starts_with("/wacz/");
    match (post, wacz) {
        (false, true) => WACZ_READ,
        (false, false) => READ,
        (true, true) => VALIDATE,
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
            (true, format!("/api/crawls/{id}/inline/probe/fix"), WRITE),
            (true, format!("/api/archives/{id}/changes/summary"), WRITE),
            (
                true,
                format!("/wacz/{id}/validate?locale=ja&profile=spec"),
                VALIDATE,
            ),
        ] {
            assert_eq!(of(post, &target), limit, "{target}");
        }
    }
}
