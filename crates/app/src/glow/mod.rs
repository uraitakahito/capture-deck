//! にじむ光。点を「光の粒」として、GPU で足し重ねて描く。重ねる順は、呼ぶ所が決める: 卓と空間は、親子の線を描いた
//! 後・ページの点（丸）を描く前に呼ぶので、粒は線の上・丸の下に出る。
//!
//! 粒の並び（[`Spark`]）を作る所は、どの target でも動く。GPU に送って描く所（`paint`）は、ブラウザの時だけ:
//! 試験（native）では、粒は作るが描かない。
//!
//! 段 0 の試し: 粒を足し重ねるだけで、絵の全体をぼかす段（bloom）は持たない。
#[cfg(target_arch = "wasm32")]
pub mod paint;

use egui::{Color32, Painter, Pos2, Rect};

/// 粒を描く shader（描くのはブラウザの時だけ。試験は、読んで検査する）。
#[cfg(any(target_arch = "wasm32", test))]
pub const SHADER: &str = include_str!("glow.wgsl");

/// 光の粒 1 つ（GPU に送る並びの形）。場所と半径は、描く枠の左上を原点にした画面の点の数。
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Spark {
    /// 真ん中。
    pub center: [f32; 2],
    /// 光の届く半径。
    pub radius: f32,
    /// 強さ（1 で、真ん中が色そのままの明るさ）。
    pub strength: f32,
    /// 色（赤・緑・青・使わない 1 つ。0〜1）。
    pub color: [f32; 4],
}

/// 粒の並びを、枠（`rect`）の中の点から集める。
pub struct Sparks {
    rect: Rect,
    rows: Vec<Spark>,
}

impl Sparks {
    pub fn new(rect: Rect) -> Self {
        Self {
            rect,
            rows: Vec::new(),
        }
    }

    /// 画面の場所 `at` に、半径 `radius`・色 `color`・強さ `strength` の粒を足す。枠から光ごと外れる粒は足さない。
    pub fn add(&mut self, at: Pos2, radius: f32, color: Color32, strength: f32) {
        if radius <= 0.0 || strength <= 0.0 || !self.rect.expand(radius).contains(at) {
            return;
        }
        let [red, green, blue, _] = color.to_normalized_gamma_f32();
        self.rows.push(Spark {
            center: [at.x - self.rect.left(), at.y - self.rect.top()],
            radius,
            strength,
            color: [red, green, blue, 1.0],
        });
    }

    /// 集めた粒（試験が見る）。
    #[cfg(test)]
    pub fn rows(&self) -> &[Spark] {
        &self.rows
    }

    /// 集めた粒を、`painter` の今の重ね順に描く（ブラウザの時だけ。ほかでは何もしない）。
    pub fn paint(self, painter: &Painter) {
        #[cfg(target_arch = "wasm32")]
        if !self.rows.is_empty() {
            let frame = paint::Frame {
                size: [self.rect.width(), self.rect.height()],
                sparks: self.rows,
            };
            painter.add(eframe::egui_wgpu::Callback::new_paint_callback(
                self.rect, frame,
            ));
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = painter;
    }
}

#[cfg(test)]
mod tests {
    use egui::{pos2, vec2};

    use super::*;

    fn rect() -> Rect {
        Rect::from_min_size(pos2(100.0, 50.0), vec2(400.0, 300.0))
    }

    #[test]
    fn 粒の場所は_枠の左上からの離れ() {
        let mut sparks = Sparks::new(rect());
        sparks.add(pos2(150.0, 80.0), 12.0, Color32::from_rgb(255, 0, 0), 0.8);
        assert_eq!(
            sparks.rows(),
            [Spark {
                center: [50.0, 30.0],
                radius: 12.0,
                strength: 0.8,
                color: [1.0, 0.0, 0.0, 1.0],
            }]
        );
    }

    #[test]
    fn 光ごと枠から外れる粒と_光らない粒は_足さない() {
        let mut sparks = Sparks::new(rect());
        // 枠の外でも、光が枠に掛かる粒は足す。
        sparks.add(pos2(95.0, 60.0), 10.0, Color32::WHITE, 1.0);
        // 光ごと外れる。
        sparks.add(pos2(80.0, 60.0), 10.0, Color32::WHITE, 1.0);
        sparks.add(pos2(600.0, 600.0), 10.0, Color32::WHITE, 1.0);
        // 半径か強さが 0。
        sparks.add(pos2(150.0, 80.0), 0.0, Color32::WHITE, 1.0);
        sparks.add(pos2(150.0, 80.0), 10.0, Color32::WHITE, 0.0);
        assert_eq!(sparks.rows().len(), 1);
    }

    #[test]
    fn 粒の形は_shader_に渡す並びと同じ大きさ() {
        // shader の Spark は、vec4 が 2 つ（32 byte）。
        assert_eq!(size_of::<Spark>(), 32);
    }

    #[test]
    fn shader_は_読めて_検査に通る() {
        let module = naga::front::wgsl::parse_str(SHADER).expect("shader を読める");
        let flags = naga::valid::ValidationFlags::all();
        let capabilities = naga::valid::Capabilities::empty();
        naga::valid::Validator::new(flags, capabilities)
            .validate(&module)
            .expect("shader が検査に通る");
        let entries: Vec<_> = module
            .entry_points
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        assert_eq!(entries, ["spark_vs", "spark_fs"]);
    }
}
