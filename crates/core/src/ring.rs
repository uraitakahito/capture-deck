//! リンクの構成の置き方。起点を真ん中に、深さごとの輪にページの点を置く（卓の中央の図と、空間の元になる）。
//!
//! 起点が 2 つ以上のクロールでは、起点どうしが重ならないように、真ん中の小さな輪（[`ROOTS_RADIUS`]）の上に、起点ごとの
//! 持ち場の向きで並べる。
//!
//! 描きとは分けてある（ここは数だけを返す）。
use std::f32::consts::TAU;

use crate::crawl::Page;

/// 点の場所 1 つ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// 輪の上の角度（ラジアン。0 が右、増えると時計回り＝画面の下へ）。
    pub angle: f32,
    /// 輪の番号（起点からの深さ。起点は 0）。
    pub ring: u8,
    /// 真ん中からの離れ（輪 1 つぶんの幅が 1）。輪の番号と同じ。起点だけは、1 つなら 0（真ん中）、2 つ以上なら
    /// [`ROOTS_RADIUS`]。深さ 0 なのに親を言うページは、[`STRAYS_RADIUS`]。
    pub radius: f32,
}

impl Spot {
    /// 平らな場所（真ん中が原点。輪 1 つぶんの幅が 1）。
    pub fn flat(self) -> [f32; 2] {
        [
            self.radius * self.angle.cos(),
            self.radius * self.angle.sin(),
        ]
    }
}

/// 起点が 2 つ以上の時に、起点を並べる輪の、真ん中からの離れ（輪 1 つぶんの幅が 1）。
pub const ROOTS_RADIUS: f32 = 0.4;

/// 深さ 0 なのに、親を言うページを置く、真ん中からの離れ（輪 1 つぶんの幅が 1）。
///
/// capture-ledger の深さは、起点から数えるので、ふつうは無い。在っても、起点（真ん中か、[`ROOTS_RADIUS`] の輪）に
/// 重ねない（重なると、見分けられず、選べない）。起点の輪と、深さ 1 の輪の間に置く。
pub const STRAYS_RADIUS: f32 = 0.7;

/// `pages` の親の番号を、決まりどおりに正す。答えは `pages` と同じ並び。
///
/// 起点には親が無い。起点は、頭のページと、深さ 0 で親を言わないページ（起点が 2 つ以上のクロール）。ほかは、自分より
/// 前の番号だけを親と認め、親の番号が自分以後を指す・無い物は、頭の起点の子にする。
/// 置き方（[`layout`]）と、親子の線を描く所が、同じこの答えを使う（壊れたデータでも、範囲の外を引かない）。
pub fn parents(pages: &[Page]) -> Vec<Option<usize>> {
    pages
        .iter()
        .enumerate()
        .map(|(index, page)| {
            if index == 0 || (page.depth == 0 && page.parent.is_none()) {
                None
            } else {
                Some(page.parent.filter(|parent| *parent < index).unwrap_or(0))
            }
        })
        .collect()
}

/// `pages` の点の場所を決める。答えは `pages` と同じ並び。
///
/// 起点は真ん中。子は、親の持ち場（角度の幅）を、自分の下の葉の数で分け合い、その真ん中に立つ。だから親子は近くに並び、
/// 枝の多い所ほど広い幅をもらう。同じ `pages` には、いつも同じ答えを返す。
///
/// 起点が 2 つ以上なら、全周を、起点どうしが、下の葉の数で分け合う。起点は、真ん中の小さな輪（[`ROOTS_RADIUS`]）の上の、
/// 自分の持ち場の真ん中に立つ。
///
/// `pages` は、親が子より前に並ぶ（[`Page`]）。親の番号が自分以後を指す・無い物は、頭の起点の子として置く（[`parents`]）。
pub fn layout(pages: &[Page]) -> Vec<Spot> {
    let count = pages.len();
    // 親の番号（決まりに合わない物は、頭の起点の子にする）。起点には無い。
    let parents = parents(pages);
    let parent_of = |index: usize| parents[index];
    // 下の葉の数（葉は 1）。子は親より後ろに並ぶので、後ろから足し上げる。
    let mut weight = vec![0u32; count];
    for index in (0..count).rev() {
        weight[index] = weight[index].max(1);
        if let Some(parent) = parent_of(index) {
            weight[parent] += weight[index];
        }
    }
    // 持ち場（角度の始まりと幅）。親の持ち場を、子が前から順に取る。
    let mut start = vec![0.0f32; count];
    let mut span = vec![0.0f32; count];
    let mut used = vec![0.0f32; count];
    // 起点どうしで、全周を分け合う。
    let roots: Vec<usize> = (0..count)
        .filter(|index| parents[*index].is_none())
        .collect();
    let whole: u32 = roots.iter().map(|root| weight[*root]).sum();
    let mut turned = 0.0f32;
    for root in &roots {
        span[*root] = TAU * weight[*root] as f32 / whole as f32;
        start[*root] = turned;
        turned += span[*root];
    }
    let hub = if roots.len() > 1 { ROOTS_RADIUS } else { 0.0 };
    let mut spots = Vec::with_capacity(count);
    for index in 0..count {
        if let Some(parent) = parent_of(index) {
            // 親の重さは、子の重さの和（子が在れば、自分の 1 は入っていない）。
            let share = weight[index] as f32 / weight[parent] as f32;
            span[index] = span[parent] * share;
            start[index] = start[parent] + used[parent];
            used[parent] += span[index];
        }
        spots.push(Spot {
            angle: start[index] + span[index] / 2.0,
            ring: pages[index].depth,
            radius: match parent_of(index) {
                None => hub,
                Some(_) => f32::from(pages[index].depth).max(STRAYS_RADIUS),
            },
        });
    }
    spots
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crawl::PageState;

    fn page(parent: Option<usize>, depth: u8) -> Page {
        Page {
            path: "/".to_owned(),
            key: "/".to_owned(),
            parent,
            depth,
            state: PageState::Captured,
            reason: None,
        }
    }

    /// 起点 → 子 2 つ（1・2）→ 1 の下に孫 3 つ（3・4・5）。
    fn tree() -> Vec<Page> {
        vec![
            page(None, 0),
            page(Some(0), 1),
            page(Some(0), 1),
            page(Some(1), 2),
            page(Some(1), 2),
            page(Some(1), 2),
        ]
    }

    #[test]
    fn 空なら_何も置かない() {
        assert_eq!(layout(&[]), []);
    }

    #[test]
    fn 起点は真ん中で_ほかは深さの輪に立つ() {
        let spots = layout(&tree());
        assert_eq!(spots[0].ring, 0);
        assert_eq!(spots[0].flat(), [0.0, 0.0]);
        for (spot, page) in spots.iter().zip(tree()) {
            assert_eq!(spot.ring, page.depth);
            let [x, y] = spot.flat();
            let radius = (x * x + y * y).sqrt();
            assert!((radius - f32::from(page.depth)).abs() < 1e-4);
        }
    }

    #[test]
    fn 枝の多い子ほど_広い幅をもらう() {
        let spots = layout(&tree());
        // 子 1（葉 3 つ）は全周の 3/4、子 2（葉 1 つ）は 1/4 をもらい、その真ん中に立つ。
        assert!((spots[1].angle - TAU * 0.375).abs() < 1e-4);
        assert!((spots[2].angle - TAU * 0.875).abs() < 1e-4);
    }

    #[test]
    fn 子は_親の持ち場の中に_順に並ぶ() {
        let spots = layout(&tree());
        // 孫 3 つは、子 1 の持ち場（0 〜 全周の 3/4）を 3 つに分ける。
        let third = TAU * 0.75 / 3.0;
        for (i, index) in [3, 4, 5].into_iter().enumerate() {
            let want = third * (i as f32 + 0.5);
            assert!((spots[index].angle - want).abs() < 1e-4, "{index}");
        }
        assert!(spots[3].angle < spots[4].angle && spots[4].angle < spots[5].angle);
    }

    #[test]
    fn 同じ並びには_同じ答えを返す() {
        assert_eq!(layout(&tree()), layout(&tree()));
    }

    #[test]
    fn 親の番号は_自分より前の物だけを認める() {
        let pages = vec![
            page(None, 0),
            page(Some(0), 1),
            page(Some(1), 2),
            // 範囲の外・自分自身・自分より後ろ・無い。
            page(Some(99), 1),
            page(Some(4), 1),
            page(Some(6), 1),
            page(None, 1),
        ];
        assert_eq!(
            parents(&pages),
            [None, Some(0), Some(1), Some(0), Some(0), Some(0), Some(0)]
        );
        // 起点が親を名指していても、起点には親が無い。
        assert_eq!(parents(&[page(Some(3), 0)]), [None]);
        assert_eq!(parents(&[]), []);
    }

    #[test]
    fn 親の番号が決まりに合わない物は_起点の子に置く() {
        // 親が自分より後ろ・自分自身・無い。
        let pages = vec![
            page(None, 0),
            page(Some(5), 1),
            page(Some(2), 1),
            page(None, 1),
        ];
        let spots = layout(&pages);
        assert_eq!(spots.len(), 4);
        for spot in &spots {
            assert!(spot.angle.is_finite());
        }
        // 3 つとも起点の子として、全周を 3 つに分ける。
        let third = TAU / 3.0;
        for (i, spot) in spots[1..].iter().enumerate() {
            assert!((spot.angle - third * (i as f32 + 0.5)).abs() < 1e-4);
        }
    }

    #[test]
    fn 深さ_0_で親を言うページは_起点に重ねない() {
        // 起点と、深さ 0 なのに起点の子だと言うページ 2 つと、ふつうの子。
        let pages = vec![
            page(None, 0),
            page(Some(0), 0),
            page(Some(0), 0),
            page(Some(0), 1),
        ];
        let spots = layout(&pages);
        assert_eq!(spots[0].flat(), [0.0, 0.0]);
        // 起点の輪と、深さ 1 の輪の間に置く。起点とも、互いとも、重ならない。
        for stray in [1, 2] {
            assert_eq!(spots[stray].ring, 0);
            assert_eq!(spots[stray].radius, STRAYS_RADIUS);
            assert_ne!(spots[stray].flat(), spots[0].flat());
        }
        assert_ne!(spots[1].flat(), spots[2].flat());
        assert_eq!(spots[3].radius, 1.0);
    }

    #[test]
    fn 起点が_2_つ以上なら_真ん中の小さな輪に並べ_全周を分け合う() {
        // 起点 a（子 3 つ）と、起点 b（子 1 つ）。並びは、浅い順（起点が頭に並ぶ）。
        let pages = vec![
            page(None, 0),
            page(None, 0),
            page(Some(0), 1),
            page(Some(0), 1),
            page(Some(0), 1),
            page(Some(1), 1),
        ];
        assert_eq!(
            parents(&pages),
            [None, None, Some(0), Some(0), Some(0), Some(1)]
        );
        let spots = layout(&pages);
        // 起点は、重ならない（真ん中の小さな輪の上の、持ち場の真ん中）。
        for root in [0, 1] {
            assert_eq!(spots[root].ring, 0);
            assert_eq!(spots[root].radius, ROOTS_RADIUS);
        }
        // a は全周の 3/4、b は 1/4 をもらう。
        assert!((spots[0].angle - TAU * 0.375).abs() < 1e-4);
        assert!((spots[1].angle - TAU * 0.875).abs() < 1e-4);
        assert_ne!(spots[0].flat(), spots[1].flat());
        // 子は、自分の起点の持ち場の中に立つ。
        for child in [2, 3, 4] {
            assert!(spots[child].angle < TAU * 0.75, "{child}");
            assert_eq!(spots[child].radius, 1.0);
        }
        assert!((spots[5].angle - TAU * 0.875).abs() < 1e-4);
        // 起点が 1 つなら、今までどおり真ん中。
        assert_eq!(layout(&pages[..1])[0].radius, 0.0);
        // 深さ 0 でも、親を言うページは、起点にしない。
        assert_eq!(parents(&[page(None, 0), page(Some(0), 0)]), [None, Some(0)]);
    }
}
