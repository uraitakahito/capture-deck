//! リンクの構成を、空間（3D）に置く。平らな輪（[`crate::ring`]）の角度を使い、深さごとの層に置く（[`tiers`]）。
//! カメラの計算（回す・寄る・みなの点が枠に収まる離れ）と、画面の場所から点を引く計算も、ここに置く。
//! 描きとは分けてある（ここは数だけを返す）。
use crate::ring::Spot;

/// 空間の中の場所（x は右、y は上、z は奥。輪 1 つぶんの幅が 1）。
pub type Point = [f32; 3];

/// 層の間（深さが 1 つ増えるごとに、下がる高さ）。
pub const TIER_GAP: f32 = 0.8;

/// 輪の上の点（`spots`）を、深さごとの層に置く。答えは同じ並び。
///
/// 起点がいちばん上の層で、深さが 1 つ増えるごとに、[`TIER_GAP`] だけ下の層へ置く（木の段が、見た目の段になる）。
/// 層の中の場所（x と z）は、輪の上の場所のまま: 深い層ほど、輪が広い。上下の真ん中が、原点の高さになる。
/// 同じ層の点が、横から見て 1 本の線に重ならないように、層の間の 1/4 までで、番号から決まる分だけ上下に散らす
/// （起点は、散らさない）。同じ並びには、いつも同じ答えを返す。
pub fn tiers(spots: &[Spot]) -> Vec<Point> {
    let deepest = spots.iter().map(|spot| spot.ring).max().unwrap_or(0);
    let top = f32::from(deepest) * TIER_GAP / 2.0;
    spots
        .iter()
        .enumerate()
        .map(|(index, spot)| {
            let [x, z] = spot.flat();
            let wobble = if spot.ring == 0 {
                0.0
            } else {
                scatter(index) * TIER_GAP * 0.5
            };
            [x, top - f32::from(spot.ring) * TIER_GAP + wobble, z]
        })
        .collect()
}

/// みなの点を包む球（中心は原点）の半径。点が無ければ 0。
pub fn reach(points: &[Point]) -> f32 {
    points
        .iter()
        .map(|[x, y, z]| (x * x + y * y + z * z).sqrt())
        .fold(0.0, f32::max)
}

/// 画面の場所 `at` から、`within` の内に写っている点のうち、いちばん近い点の番号。同じ近さなら、手前（遠さが小さい）の点。
/// `seen` は、点ごとの [`Camera::project`] の答え（写らない点は `None`）。`at`・`within` は、その答えと同じ物差し。
pub fn pick(seen: &[Option<([f32; 2], f32)>], at: [f32; 2], within: f32) -> Option<usize> {
    seen.iter()
        .enumerate()
        .filter_map(|(index, seen)| {
            let ([x, y], depth) = (*seen)?;
            let away = (x - at[0]).hypot(y - at[1]);
            (away <= within).then_some((index, away, depth))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1).then(a.2.total_cmp(&b.2)))
        .map(|(index, _, _)| index)
}

/// 木に無い辺（`cross`。ページの番号の対）のうち、描く物を選ぶ。答えは、辺と、その辺が `picked` のページに掛かるか。
///
/// 選んだページに掛かる辺は、みな描く（何本目に在っても。選んだのに、辺が無いように見せない）。ほかの辺は、頭から
/// `limit` 本まで（数が多い時に、絵が線で埋まらないように）。並びは、`cross` のまま。
pub fn drawn(
    cross: &[(usize, usize)],
    picked: Option<usize>,
    limit: usize,
) -> impl Iterator<Item = ((usize, usize), bool)> + '_ {
    let mut others = 0usize;
    cross.iter().filter_map(move |&(from, to)| {
        let touches = picked.is_some_and(|page| page == from || page == to);
        if !touches {
            others += 1;
        }
        (touches || others <= limit).then_some(((from, to), touches))
    })
}

/// キーで、選ぶ点を 1 つ進める: `at`（今、選んでいる番号。無ければ `None`）から、`forward` なら次、そうでなければ前の
/// 番号。端では、反対の端へ回る。選んでいなければ、進む時は頭、戻る時は終わり。点が無ければ `None`。
pub fn step(at: Option<usize>, count: usize, forward: bool) -> Option<usize> {
    if count == 0 {
        return None;
    }
    Some(match (at.filter(|at| *at < count), forward) {
        (Some(at), true) => (at + 1) % count,
        (Some(at), false) => (at + count - 1) % count,
        (None, true) => 0,
        (None, false) => count - 1,
    })
}

/// `index` の点から、親をたどった、起点までの番号（自分が頭、起点が終わり）。`parents` は、点ごとの親の番号
/// （[`crate::ring::parents`]）。番号が外れていれば、空。親の並びが輪になっていても、点の数で止まる。
pub fn trail(parents: &[Option<usize>], index: usize) -> Vec<usize> {
    let mut trail = Vec::new();
    let mut at = Some(index).filter(|index| *index < parents.len());
    while let Some(index) = at {
        if trail.len() >= parents.len() {
            break;
        }
        trail.push(index);
        at = parents[index].filter(|parent| *parent < parents.len());
    }
    trail
}

/// 番号から決まる散らし（-0.5 以上 0.5 未満）。
fn scatter(index: usize) -> f32 {
    // 黄金比の端数を掛けて、隣の番号を離す。
    let turn = (index as f32 * 0.618_034).fract();
    turn - 0.5
}

/// 見る所。原点を見ながら、縦の軸の回りを `yaw`（ラジアン）だけ回り、`pitch` だけ見下ろす。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub yaw: f32,
    pub pitch: f32,
    /// 原点からの離れ。
    pub distance: f32,
}

/// 写す時の倍率: 画面の短い辺を 1 とした時の、目の前の離れ 1 の所の幅 1 の写り（描く所は、[`Camera::project`] の
/// 答えに、短い辺 × この数を掛ける）。
pub const LENS: f32 = 1.6;

impl Camera {
    /// 見下ろす角の限り（ラジアン）。真横より少し下から、ほぼ真上まで。
    pub const PITCH: (f32, f32) = (-0.25, 1.35);
    /// 寄る・引く限り（枠に収まる離れ [`Camera::fitting`] に掛ける数）。
    ///
    /// 寄る限りは、目が、点を包む球の外に留まる数にする: 枠に収まる離れは、いちばん小さくても（`margin` が 1 の時）
    /// 半径の `sqrt(1 + (2 × LENS)²)` ≈ 3.35 倍なので、0.4 を掛けても、半径の 1.34 倍より近づかない。球の内まで
    /// 寄ると、手前の点が画面の外へ大きく飛び、目の後ろの点と、そこへの線が消えて、絵が崩れる。
    pub const ZOOM: (f32, f32) = (0.4, 2.5);

    /// 原点が中心・半径 `radius` の球が、どの向きから見ても、枠に収まる、いちばん近い離れ。`margin` は、短い辺の
    /// うち、使う割合（1 で、枠いっぱい）。
    ///
    /// 球の端は、目から見て、軸から `asin(半径 / 離れ)` の角に見える。写りは `tan`（× [`LENS`]）なので、
    /// `半径 / sqrt(離れ² - 半径²) × LENS ≤ margin / 2` を、離れについて解いた。小さすぎる球（点が 1 つなど）は、
    /// 半径 0.5 の球として扱う（寄りすぎない）。
    pub fn fitting(radius: f32, margin: f32) -> f32 {
        let radius = radius.max(0.5);
        let spread = 2.0 * LENS / margin.clamp(0.1, 1.0);
        radius * (1.0 + spread * spread).sqrt()
    }

    /// 回す: 縦の軸の回りに `yaw`、見下ろす角に `pitch` を足す。見下ろす角は、[`Camera::PITCH`] の内に収める。
    #[must_use]
    pub fn orbit(self, yaw: f32, pitch: f32) -> Self {
        Self {
            yaw: (self.yaw + yaw).rem_euclid(std::f32::consts::TAU),
            pitch: (self.pitch + pitch).clamp(Self::PITCH.0, Self::PITCH.1),
            ..self
        }
    }

    /// 寄る・引く: 離れに `factor` を掛ける。`home`（枠に収まる離れ）の [`Camera::ZOOM`] 倍の内に収める。
    #[must_use]
    pub fn zoom(self, factor: f32, home: f32) -> Self {
        Self {
            distance: (self.distance * factor).clamp(home * Self::ZOOM.0, home * Self::ZOOM.1),
            ..self
        }
    }

    /// `point` を画面に写す。答えは、画面の真ん中を原点にした場所（右と下が正。目の前の離れ 1 の所の幅が 1）と、
    /// 遠さ（大きいほど奥）。目の後ろの点は `None`。
    pub fn project(self, point: Point) -> Option<([f32; 2], f32)> {
        let [x, y, z] = point;
        // 縦の軸の回りに回す。
        let (sin, cos) = self.yaw.sin_cos();
        let (x, z) = (x * cos - z * sin, x * sin + z * cos);
        // 見下ろす（横の軸の回りに回す）: 奥の点ほど、画面の上へ寄る。
        let (sin, cos) = self.pitch.sin_cos();
        let (y, z) = (y * cos + z * sin, -y * sin + z * cos);
        let depth = z + self.distance;
        (depth > 0.05).then(|| ([x / depth, -y / depth], depth))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn キーで_選ぶ点を進め_端で回る() {
        assert_eq!(step(None, 0, true), None);
        assert_eq!(step(None, 3, true), Some(0));
        assert_eq!(step(None, 3, false), Some(2));
        assert_eq!(step(Some(0), 3, true), Some(1));
        assert_eq!(step(Some(2), 3, true), Some(0));
        assert_eq!(step(Some(0), 3, false), Some(2));
        assert_eq!(step(Some(1), 3, false), Some(0));
        // 外れた番号は、選んでいない物として扱う。
        assert_eq!(step(Some(9), 3, true), Some(0));
    }

    #[test]
    fn 真ん中の点は_画面の真ん中に写る() {
        let camera = Camera {
            yaw: 0.7,
            pitch: 0.4,
            distance: 5.0,
        };
        let (at, depth) = camera.project([0.0, 0.0, 0.0]).expect("目の前");
        assert_eq!(at, [0.0, 0.0]);
        assert_eq!(depth, 5.0);
    }

    #[test]
    fn 遠い点ほど_小さく写る() {
        let camera = Camera {
            yaw: 0.0,
            pitch: 0.0,
            distance: 5.0,
        };
        let (near, _) = camera.project([1.0, 0.0, -2.0]).expect("目の前");
        let (far, _) = camera.project([1.0, 0.0, 2.0]).expect("目の前");
        assert!(near[0] > far[0] && far[0] > 0.0);
        // 上の点は、画面の上（負）に写る。
        let (up, _) = camera.project([0.0, 1.0, 0.0]).expect("目の前");
        assert!(up[1] < 0.0);
    }

    #[test]
    fn 見下ろすと_床の奥の点は_手前の点より上に写る() {
        let camera = Camera {
            yaw: 0.0,
            pitch: 0.42,
            distance: 7.5,
        };
        let floor = -1.4;
        let (near, near_depth) = camera.project([0.0, floor, -3.0]).expect("目の前");
        let (far, far_depth) = camera.project([0.0, floor, 3.0]).expect("目の前");
        // 画面の下が正。奥の点の方が、小さい（上に在る）。
        assert!(far[1] < near[1], "{far:?} {near:?}");
        assert!(far_depth > near_depth);
        // 床は、目の高さより下（画面の下の半分）に写る。
        assert!(near[1] > 0.0);
        // 見下ろしているので、真上の点は、目に近づく（原点より近い）。
        let (_, up_depth) = camera.project([0.0, 1.0, 0.0]).expect("目の前");
        assert!(up_depth < camera.distance);
    }

    #[test]
    fn 目の後ろの点は_写さない() {
        let camera = Camera {
            yaw: 0.0,
            pitch: 0.0,
            distance: 2.0,
        };
        assert_eq!(camera.project([0.0, 0.0, -2.0]), None);
        assert_eq!(camera.project([0.0, 0.0, -3.0]), None);
    }

    /// 決まった順の、作り物の点の並び（深さ 0〜`deepest` の輪）。
    fn spots(count: usize, deepest: u8) -> Vec<Spot> {
        (0..count)
            .map(|index| {
                let ring = if index == 0 {
                    0
                } else {
                    1 + (index % usize::from(deepest.max(1))) as u8
                };
                Spot {
                    angle: index as f32 * 2.399_963,
                    ring,
                    radius: f32::from(ring),
                }
            })
            .collect()
    }

    #[test]
    fn 深さごとの層に置く() {
        let spots = spots(200, 5);
        let points = tiers(&spots);
        for (spot, point) in spots.iter().zip(&points) {
            // 層の中の場所は、輪の上の場所のまま。
            let [x, z] = spot.flat();
            assert_eq!([point[0], point[2]], [x, z]);
            // 高さは、深さで決まる層から、層の間の 1/4 の内。
            let tier = (5.0 / 2.0 - f32::from(spot.ring)) * TIER_GAP;
            assert!(
                (point[1] - tier).abs() <= TIER_GAP / 4.0 + 1e-6,
                "{spot:?} {point:?}"
            );
        }
        // 起点は、いちばん上の層（散らさない）。深い層の点は、浅い層の点より、下。
        assert_eq!(points[0][1], 2.5 * TIER_GAP);
        let lowest = |ring: u8| {
            spots
                .iter()
                .zip(&points)
                .filter(|(spot, _)| spot.ring == ring)
                .map(|(_, point)| point[1])
                .fold(f32::MAX, f32::min)
        };
        let highest = |ring: u8| {
            spots
                .iter()
                .zip(&points)
                .filter(|(spot, _)| spot.ring == ring)
                .map(|(_, point)| point[1])
                .fold(f32::MIN, f32::max)
        };
        for ring in 1..5 {
            assert!(highest(ring + 1) < lowest(ring), "{ring}");
        }
        // 同じ並びには、同じ答え。点が無ければ、空。
        assert_eq!(tiers(&spots), points);
        assert_eq!(tiers(&[]), Vec::<Point>::new());
    }

    #[test]
    fn 枠に収まる離れなら_どの向きから見ても_みなの点が枠の内に写る() {
        for (count, deepest) in [(1, 0), (2, 1), (7, 2), (121, 3), (1500, 6), (5000, 10)] {
            let points = tiers(&spots(count, deepest));
            let margin = 0.9;
            let home = Camera::fitting(reach(&points), margin);
            for step in 0..24 {
                let camera = Camera {
                    yaw: step as f32 * 0.37,
                    pitch: Camera::PITCH.0 + (step % 6) as f32 * 0.32,
                    distance: home,
                };
                for point in &points {
                    let ([x, y], depth) = camera.project(*point).expect("目の前");
                    assert!(depth > 0.0);
                    // 写りは、短い辺 × LENS を掛ける。短い辺の半分 × margin の内に収まる。
                    assert!(
                        x.hypot(y) * LENS <= margin / 2.0 + 1e-4,
                        "{count} 枚 {camera:?} {point:?}"
                    );
                }
            }
        }
        // 点が 1 つ・無い時も、寄りすぎない。
        assert_eq!(reach(&[]), 0.0);
        assert!(Camera::fitting(0.0, 0.9) > 1.0);
        // 余白を多く取るほど、遠くから見る。
        assert!(Camera::fitting(3.0, 0.5) > Camera::fitting(3.0, 0.9));
    }

    #[test]
    fn 回す時は_見下ろす角を限りの内に収め_寄る時は_離れを限りの内に収める() {
        let camera = Camera {
            yaw: 6.0,
            pitch: 0.4,
            distance: 10.0,
        };
        // 縦の軸の回りは、1 周で戻る。
        let turned = camera.orbit(1.0, 0.0);
        assert!((turned.yaw - (7.0 - std::f32::consts::TAU)).abs() < 1e-5);
        assert_eq!(
            camera.orbit(-7.0, 0.0).yaw,
            (-1.0f32).rem_euclid(std::f32::consts::TAU)
        );
        // 見下ろす角は、限りで止まる。
        assert_eq!(camera.orbit(0.0, 9.0).pitch, Camera::PITCH.1);
        assert_eq!(camera.orbit(0.0, -9.0).pitch, Camera::PITCH.0);
        assert_eq!(camera.orbit(0.0, 0.2).distance, 10.0);
        // 寄る・引くは、枠に収まる離れの、決まった倍の内。
        assert_eq!(camera.zoom(0.5, 10.0).distance, 5.0);
        assert_eq!(camera.zoom(0.01, 10.0).distance, 10.0 * Camera::ZOOM.0);
        assert_eq!(camera.zoom(100.0, 10.0).distance, 10.0 * Camera::ZOOM.1);
        assert_eq!(camera.zoom(0.5, 10.0).yaw, 6.0);
    }

    #[test]
    fn いちばん寄っても_みなの点が目の前に在る() {
        // 半径 `radius` の球の上の点を、いろいろな向きに置く（上下の極も）。
        let on_sphere = |radius: f32| -> Vec<Point> {
            let mut points = vec![[0.0, radius, 0.0], [0.0, -radius, 0.0]];
            for ring in 1..6u8 {
                let tilt = f32::from(ring) / 6.0 * std::f32::consts::PI;
                for step in 0..12u8 {
                    let turn = f32::from(step) / 12.0 * std::f32::consts::TAU;
                    points.push([
                        radius * tilt.sin() * turn.cos(),
                        radius * tilt.cos(),
                        radius * tilt.sin() * turn.sin(),
                    ]);
                }
            }
            points
        };
        for radius in [0.5f32, 3.0, 40.0] {
            for margin in [0.5f32, 0.82, 1.0] {
                let home = Camera::fitting(radius, margin);
                for pitch in [Camera::PITCH.0, 0.42, Camera::PITCH.1] {
                    for step in 0..8u8 {
                        let camera = Camera {
                            yaw: f32::from(step) / 8.0 * std::f32::consts::TAU,
                            pitch,
                            distance: home,
                        }
                        // 限りまで寄る。
                        .zoom(0.0, home);
                        assert!((camera.distance - home * Camera::ZOOM.0).abs() < 1e-4);
                        for point in on_sphere(radius) {
                            let (_, depth) = camera.project(point).expect("目の前に在る");
                            // 目は、球の外（いちばん手前の点でも、半径の 3 割より奥）。
                            assert!(depth > radius * 0.3, "{radius} {margin} {depth}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn 描く辺は_上限までと_選んだページの物のみな() {
        let cross = [(1, 2), (3, 4), (5, 6), (7, 1), (2, 7), (8, 9)];
        // 選んでいない時は、頭から上限まで。
        assert_eq!(
            drawn(&cross, None, 2).collect::<Vec<_>>(),
            [((1, 2), false), ((3, 4), false)]
        );
        // 上限より後ろの辺も、選んだページの物は描く（向きは、どちらでも）。上限は、ほかの辺だけに掛ける。
        assert_eq!(
            drawn(&cross, Some(7), 2).collect::<Vec<_>>(),
            [
                ((1, 2), false),
                ((3, 4), false),
                ((7, 1), true),
                ((2, 7), true)
            ]
        );
        assert_eq!(
            drawn(&cross, Some(1), 1).collect::<Vec<_>>(),
            [((1, 2), true), ((3, 4), false), ((7, 1), true)]
        );
        assert_eq!(drawn(&cross, Some(7), 0).count(), 2);
        assert_eq!(drawn(&[], Some(7), 2).count(), 0);
    }

    #[test]
    fn 画面の場所から_いちばん近い点を引く() {
        let seen = [
            Some(([0.0, 0.0], 5.0)),
            Some(([0.10, 0.0], 4.0)),
            None,
            Some(([0.10, 0.0], 3.0)),
            Some(([0.5, 0.5], 1.0)),
        ];
        // いちばん近い点。
        assert_eq!(pick(&seen, [0.02, 0.0], 0.05), Some(0));
        // 同じ近さなら、手前の点。
        assert_eq!(pick(&seen, [0.11, 0.0], 0.05), Some(3));
        // 届く内に、点が無い。写らない点は、引かない。
        assert_eq!(pick(&seen, [0.3, 0.0], 0.05), None);
        assert_eq!(pick(&[None, None], [0.0, 0.0], 1.0), None);
        assert_eq!(pick(&[], [0.0, 0.0], 1.0), None);
    }

    #[test]
    fn 起点までの道をたどる() {
        // 0 が起点。1・2 は 0 の子、3 は 1 の子、4 は 3 の子。5 は、別の起点。
        let parents = [None, Some(0), Some(0), Some(1), Some(3), None];
        assert_eq!(trail(&parents, 4), [4, 3, 1, 0]);
        assert_eq!(trail(&parents, 0), [0]);
        assert_eq!(trail(&parents, 5), [5]);
        // 番号が外れていれば、空。親の番号が外れていれば、そこで止まる。
        assert_eq!(trail(&parents, 9), Vec::<usize>::new());
        assert_eq!(trail(&[Some(7)], 0), [0]);
        // 親の並びが輪になっていても、止まる。
        let looped = [Some(1), Some(0)];
        assert!(trail(&looped, 0).len() <= looped.len());
    }
}
