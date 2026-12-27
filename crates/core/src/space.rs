//! リンクの構成を、空間（3D）に置く。平らな輪（[`crate::ring`]）を床に寝かせ、点ごとに高さを付ける。
use crate::ring::Spot;

/// 空間の中の場所（x は右、y は上、z は奥。輪 1 つぶんの幅が 1）。
pub type Point = [f32; 3];

/// 輪の上の点（`spots`）を、空間に置く。答えは同じ並び。
///
/// 輪は床（x と z）に寝かせる。高さ（y）は、番号から決まる散らし（-0.5〜0.5）に、輪の番号を掛けた物: 起点は床の上で、
/// 外の輪ほど上下に散る。同じ並びには、いつも同じ答えを返す。
pub fn lift(spots: &[Spot]) -> Vec<Point> {
    spots
        .iter()
        .enumerate()
        .map(|(index, spot)| {
            let [x, z] = spot.flat();
            [x, scatter(index) * f32::from(spot.ring) * 0.6, z]
        })
        .collect()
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

impl Camera {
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
    fn 起点は床の上で_外の輪ほど散る() {
        let spots: Vec<_> = (0..40u8)
            .map(|i| Spot {
                angle: f32::from(i) * 0.3,
                ring: i % 4,
                radius: f32::from(i % 4),
            })
            .collect();
        let points = lift(&spots);
        for (spot, point) in spots.iter().zip(&points) {
            let [x, z] = spot.flat();
            assert_eq!([point[0], point[2]], [x, z]);
            assert!(point[1].abs() <= 0.3 * f32::from(spot.ring) + 1e-6);
            if spot.ring == 0 {
                assert_eq!(point[1], 0.0);
            }
        }
        assert_eq!(lift(&spots), points);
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
}
