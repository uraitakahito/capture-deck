//! 空間: リンクの構成を、深さごとの層に置き（3D）、回して眺める。字は、四隅のカードだけ。
//!
//! カメラは、人が動かす: 引いて回す・輪（ホイール）で寄る・キー（矢印・`+` `-`・`0` で戻す）。触っていない間は、
//! ゆっくり回る（動きを切る設定の時は、回らない）。初めと「戻す」は、みなの点が枠に収まる離れ。
//!
//! egui の線と丸で描き、済んだページの点の下に、にじむ光の粒（[`crate::glow`]）を敷く。
use capture_deck_core::crawl::{Crawl, PageState};
use capture_deck_core::space::{Camera, LENS, reach, tiers};
use egui::{Align2, Area, Frame, Id, Key, Pos2, Rect, RichText, Sense, Stroke, Ui, vec2};

use super::{Data, page_color, state_color};
use crate::glow::Sparks;
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 触っていない間に、1 周する秒。
const TURN_SECONDS: f32 = 90.0;
/// 触った後、また回り始めるまでの秒。
const IDLE_SECONDS: f64 = 4.0;
/// 枠のうち、点を置くのに使う割合（残りは、隅のカードと、余白）。
const MARGIN: f32 = 0.82;

/// 空間のカメラの様子（人が動かした分）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpaceState {
    /// 縦の軸の回りの角と、見下ろす角（ラジアン）。
    pub yaw: f32,
    pub pitch: f32,
    /// 寄り（枠に収まる離れに掛ける数。1 で、ちょうど収まる）。
    pub zoom: f32,
    /// 最後に触った時刻（画面が起きてからの秒）。
    pub touched: Option<f64>,
}

impl Default for SpaceState {
    fn default() -> Self {
        Self {
            yaw: 0.6,
            pitch: 0.42,
            zoom: 1.0,
            touched: None,
        }
    }
}

impl SpaceState {
    /// 今のカメラ。`home` は、みなの点が枠に収まる離れ。
    fn camera(&self, home: f32) -> Camera {
        Camera {
            yaw: self.yaw,
            pitch: self.pitch,
            distance: home * self.zoom,
        }
    }

    /// カメラを、動かした後の物に替える。
    fn set(&mut self, camera: Camera, home: f32) {
        self.yaw = camera.yaw;
        self.pitch = camera.pitch;
        self.zoom = camera.distance / home;
    }
}

/// 空間を描く。`state` は、カメラの様子（人が動かすと、ここで書き替える）。`motion` は、動きを出すか。
pub fn show(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    data: &Data,
    state: &mut SpaceState,
    motion: bool,
) {
    let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let rect = response.rect;
    let time = ui.input(|input| input.time);
    let points = tiers(&data.spots);
    // みなの点が、どの向きから見ても、枠に収まる離れ。
    let home = Camera::fitting(reach(&points), MARGIN);
    let mut camera = state.camera(home);

    // 人の操作。引いて回す・輪で寄る・キー。二度押しと `0` で、戻す。
    let mut touched = false;
    if response.dragged() {
        let moved = response.drag_delta();
        camera = camera.orbit(-moved.x * 0.008, moved.y * 0.006);
        touched = true;
    }
    // 輪とつまむ操作は、指が空間の上に在る時だけ読む。キーは、どの欄にも focus が無い時も読む（空間には、字を打つ
    // 欄が無い。キーだけで使う人が、指を置かずに動かせる）。
    let hovered = response.hovered();
    if hovered || ui.memory(|memory| memory.focused().is_none()) {
        let (scroll, pinch, keys) = ui.input(|input| {
            let pressed = |key| input.key_pressed(key);
            (
                if hovered {
                    input.smooth_scroll_delta.y
                } else {
                    0.0
                },
                if hovered { input.zoom_delta() } else { 1.0 },
                [
                    pressed(Key::ArrowLeft),
                    pressed(Key::ArrowRight),
                    pressed(Key::ArrowUp),
                    pressed(Key::ArrowDown),
                    pressed(Key::Plus) || pressed(Key::Equals),
                    pressed(Key::Minus),
                    pressed(Key::Num0),
                ],
            )
        });
        if scroll != 0.0 || pinch != 1.0 {
            camera = camera.zoom((-scroll * 0.0015).exp() / pinch, home);
            touched = true;
        }
        let [left, right, up, down, closer, farther, reset] = keys;
        let turn = f32::from(u8::from(right)) - f32::from(u8::from(left));
        let tilt = f32::from(u8::from(up)) - f32::from(u8::from(down));
        if turn != 0.0 || tilt != 0.0 {
            camera = camera.orbit(turn * 0.12, tilt * 0.08);
            touched = true;
        }
        if closer || farther {
            camera = camera.zoom(if closer { 0.85 } else { 1.0 / 0.85 }, home);
            touched = true;
        }
        if reset {
            camera = SpaceState::default().camera(home);
            touched = true;
        }
    }
    if response.double_clicked() {
        camera = SpaceState::default().camera(home);
        touched = true;
    }
    if touched {
        state.touched = Some(time);
    }
    // 触っていない間は、ゆっくり回る（動きを切る設定の時は、回らない）。
    let idle = state.touched.is_none_or(|at| time - at > IDLE_SECONDS);
    if motion && idle && !touched {
        let step = ui.input(|input| input.stable_dt).min(0.1);
        camera = camera.orbit(step * std::f32::consts::TAU / TURN_SECONDS, 0.0);
    }
    state.set(camera, home);

    // 画面の短い辺に、写す時の倍率を掛ける。
    let scale = rect.width().min(rect.height()) * LENS;
    let to_screen = |point: [f32; 3]| -> Option<(Pos2, f32)> {
        let (at, depth) = camera.project(point)?;
        Some((rect.center() + vec2(at[0], at[1]) * scale, depth))
    };

    // 床の格子（いちばん下の層の、少し下。広さは、点の広がりに合わせる）。
    let floor = points.iter().map(|point| point[1]).fold(0.0, f32::min) - 0.4;
    let half = reach(&points).ceil().clamp(2.0, 12.0);
    let faint = Stroke::new(1.0, palette.line.gamma_multiply(0.45));
    let mut offset = -half;
    while offset <= half {
        for (from, to) in [
            ([offset, floor, -half], [offset, floor, half]),
            ([-half, floor, offset], [half, floor, offset]),
        ] {
            if let (Some((a, _)), Some((b, _))) = (to_screen(from), to_screen(to)) {
                painter.line_segment([a, b], faint);
            }
        }
        offset += 1.0;
    }

    // 点を写し、奥から順に描く。
    let seen: Vec<Option<(Pos2, f32)>> = points.iter().map(|point| to_screen(*point)).collect();
    for (index, page) in data.pages.iter().enumerate() {
        // 親は、正した番号で引く。
        let (Some(parent), Some((at, depth))) = (data.parents[index], seen[index]) else {
            continue;
        };
        if let Some((from, _)) = seen[parent] {
            let near = (camera.distance / depth).clamp(0.4, 1.6);
            let dim = match page.state {
                PageState::Pending | PageState::Skipped => 0.25,
                PageState::Captured | PageState::Failed => 0.55,
            };
            painter.line_segment(
                [from, at],
                Stroke::new(near, palette.ok.gamma_multiply(dim * near.min(1.0))),
            );
        }
    }
    let mut order: Vec<usize> = (0..points.len())
        .filter(|index| seen[*index].is_some())
        .collect();
    order.sort_by(|a, b| {
        let depth = |index: &usize| seen[*index].map_or(0.0, |(_, depth)| depth);
        depth(b).total_cmp(&depth(a))
    });
    // にじむ光（済んだページの点の下に敷く。近い点ほど大きく強い）。
    let mut sparks = Sparks::new(rect);
    for index in &order {
        let Some((at, depth)) = seen[*index] else {
            continue;
        };
        let page = &data.pages[*index];
        let near = (camera.distance / depth).clamp(0.4, 1.8);
        // 起点か（起点が 2 つ以上のクロールでは、いくつも在る）。
        let (reach, color, strength) = match (data.parents[*index].is_none(), page.state) {
            (true, _) => (52.0, palette.fg, 0.7),
            (_, PageState::Failed) => (34.0, palette.accent, 0.8),
            (_, PageState::Captured) => (24.0, palette.ok, 0.5),
            (_, PageState::Pending | PageState::Skipped) => continue,
        };
        sparks.add(at, reach * near, color, strength * near.min(1.0));
    }
    sparks.paint(&painter);
    for index in order {
        let Some((at, depth)) = seen[index] else {
            continue;
        };
        let page = &data.pages[index];
        let near = (camera.distance / depth).clamp(0.4, 1.8);
        let root = data.parents[index].is_none();
        let radius = match (root, page.state) {
            (true, _) => 8.0,
            (_, PageState::Failed) => 5.0,
            (_, PageState::Captured) => 4.0,
            (_, PageState::Pending | PageState::Skipped) => 2.6,
        } * near;
        let color = match (root, page.state) {
            (true, _) => palette.fg,
            (_, PageState::Failed) => palette.accent,
            (_, state) => page_color(palette, state),
        };
        painter.circle_filled(at, radius, color.gamma_multiply(near.min(1.0)));
    }
    // 動きを出す間は、描き直しを頼み続ける（回る）。切っている間は、人が触った時だけ描き直す（egui が、入力で起こす）。
    if motion {
        ui.ctx().request_repaint();
    }

    // 四隅のカード。
    if let Some(crawl) = data.watched() {
        card(ui, "space-crawl", Align2::LEFT_TOP, rect, palette, |ui| {
            crawl_card(ui, lang, palette, crawl);
        });
    }
    card(
        ui,
        "space-note",
        Align2::RIGHT_BOTTOM,
        rect,
        palette,
        |ui| {
            ui.label(RichText::new(data.note(lang)).color(palette.mute).small());
        },
    );
    // カメラの動かし方と、「戻す」。
    let mut reset = false;
    card(
        ui,
        "space-camera",
        Align2::LEFT_BOTTOM,
        rect,
        palette,
        |ui| {
            ui.label(
                RichText::new(t(
                    lang,
                    "引いて回す・輪で寄る・矢印と + − でも",
                    "Drag to turn, scroll to zoom, or use arrows and + −",
                ))
                .color(palette.mute)
                .small(),
            );
            reset = ui
                .small_button(t(lang, "カメラを戻す", "Reset the camera"))
                .clicked();
        },
    );
    if reset {
        *state = SpaceState {
            touched: Some(time),
            ..SpaceState::default()
        };
        ui.ctx().request_repaint();
    }
}

/// 走っているクロールのカード。
fn crawl_card(ui: &mut Ui, lang: Lang, palette: &Palette, crawl: &Crawl) {
    ui.label(
        RichText::new(format!("CRAWL {}", crawl.id))
            .color(palette.ok)
            .small(),
    );
    let host = crawl.origin.split('/').next().unwrap_or(&crawl.origin);
    ui.heading(host);
    ui.label(
        RichText::new(format!(
            "{}  DEPTH {} / {}",
            text::crawl_state(lang, crawl.state),
            crawl.depth,
            crawl.max_depth
        ))
        .color(state_color(palette, crawl.state)),
    );
    ui.label(format!(
        "{} {} · {} {} · {} {}",
        crawl.captured,
        t(lang, "取れた", "captured"),
        crawl.failed,
        t(lang, "取れず", "failed"),
        crawl.pending,
        t(lang, "待ち", "pending"),
    ));
}

/// 空間の隅（`corner`）に、枠付きのカードを置く。
fn card(
    ui: &Ui,
    id: &'static str,
    corner: Align2,
    rect: Rect,
    palette: &Palette,
    content: impl FnOnce(&mut Ui),
) {
    let margin = 16.0;
    let anchor = corner.pos_in_rect(&rect.shrink(margin));
    Area::new(Id::unique(id))
        .fixed_pos(anchor)
        .pivot(corner)
        .show(ui.ctx(), |ui| {
            Frame::new()
                .fill(palette.panel.gamma_multiply(0.85))
                .stroke(Stroke::new(1.0, palette.line))
                .inner_margin(10.0)
                .show(ui, content);
        });
}
