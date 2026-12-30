//! 空間: リンクの構成を、深さごとの層に置き（3D）、回して眺める。字は、四隅のカードだけ。
//!
//! カメラは、人が動かす: 引いて回す・輪（ホイール）で寄る・キー（矢印・`+` `-`・`0` で戻す）。触っていない間は、
//! ゆっくり回る（動きを切る設定の時は、回らない）。初めと「戻す」は、みなの点が枠に収まる離れ。
//!
//! egui の線と丸で描き、済んだページの点の下に、にじむ光の粒（[`crate::glow`]）を敷く。
use capture_deck_core::crawl::{Crawl, CrawlState, PageState};
use capture_deck_core::space::{self, Camera, LENS, drawn, pick, reach, tiers};
use egui::{Align2, Area, Frame, Id, Key, Pos2, Rect, RichText, Sense, Stroke, Ui, vec2};

use super::{Data, Fx, density, page_color, state_color, tag_state, tag_text};
use crate::glow::Sparks;
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 触っていない間に、1 周する秒。
const TURN_SECONDS: f32 = 90.0;
/// 触った後、また回り始めるまでの秒。
const IDLE_SECONDS: f64 = 4.0;
/// 枠のうち、点を置くのに使う割合（残りは、隅のカードと、余白）。
const MARGIN: f32 = 0.82;
/// 指から、点に届く半径（画面の点）。
const PICK_REACH: f32 = 14.0;
/// 木に無い辺を描く数の上限。
const CROSS_DRAWN: usize = 600;
/// いつもラベルを出す起点の数の上限（起点が多いクロールで、字で埋めない）。
const ROOT_TAGS: usize = 6;

/// 空間で、人がした事。
#[derive(Default)]
pub struct SpaceActs {
    /// 左上のカードで選んだクロールの番号（前・次）。
    pub chosen: Option<usize>,
    /// 「表で開く」を押した。
    pub table: bool,
    /// 選んだページの欄で、「リンクの構成で開く」を押した（ページの id）。
    pub links: Option<String>,
    /// 人が、点を押して、いま選んだページ（鍵）。選びを解いた時と、二度押しで戻した時は、無い。
    pub picked: Option<String>,
    /// 二度押しで、1 度目の押しで替えた選びを、押す前の物に戻した。
    pub restored: bool,
}

/// 空間の様子（人が動かしたカメラと、選んだページ）。
#[derive(Clone, Debug, PartialEq)]
pub struct SpaceState {
    /// 縦の軸の回りの角と、見下ろす角（ラジアン）。
    pub yaw: f32,
    pub pitch: f32,
    /// 寄り（枠に収まる離れに掛ける数。1 で、ちょうど収まる）。
    pub zoom: f32,
    /// 最後に触った時刻（画面が起きてからの秒）。
    pub touched: Option<f64>,
    /// 選んだページの鍵（[`capture_deck_core::crawl::Page::key`]）。
    pub picked: Option<String>,
    /// 最後の、1 度の押しの前の選びと、押した時刻（二度押しの 1 度目で替えた選びを、戻すため）。
    undo: Option<(Option<String>, f64)>,
}

impl Default for SpaceState {
    fn default() -> Self {
        Self {
            yaw: 0.6,
            pitch: 0.42,
            zoom: 1.0,
            touched: None,
            picked: None,
            undo: None,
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

/// 空間を描く。`state` は、カメラの様子（人が動かすと、ここで書き替える）。`fx` は、動きを出すかと、効果（灯る・脈）。
pub fn show(
    ui: &mut Ui,
    lang: Lang,
    palette: &Palette,
    data: &Data,
    state: &mut SpaceState,
    fx: &Fx,
) -> SpaceActs {
    let motion = fx.motion;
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

    // ページが多い時は、点・線・光を、数に合わせて細く薄くする（卓の輪と、同じ決め）。
    let dense = density(data.pages.len());
    // 点を写す。
    let seen: Vec<Option<(Pos2, f32)>> = points.iter().map(|point| to_screen(*point)).collect();

    // 寄せた点（指から届く内で、いちばん近い。同じ近さなら、手前）。
    let hovered = response.hover_pos().and_then(|pointer| {
        let flat: Vec<_> = seen
            .iter()
            .map(|seen| seen.map(|(at, depth)| ([at.x, at.y], depth)))
            .collect();
        pick(&flat, [pointer.x, pointer.y], PICK_REACH)
    });
    // 押して選ぶ（点の無い所を押すと、選びを解く）。Esc でも、解く。引いて回した時は、選びを替えない。
    // 二度押し（カメラを戻す）は、選びを替えない: 1 度目の押しで替えた選びを、押す前の物に戻す（2 度の押しが、同じ
    // 描きに届いた時は、何も替えていない）。
    let (mut picked_now, mut restored) = (None, false);
    if response.double_clicked() {
        let within = ui
            .ctx()
            .options(|options| options.input_options.max_double_click_delay);
        if let Some((before, at)) = state.undo.take()
            && time - at <= within
        {
            state.picked = before;
            restored = true;
        }
    } else if response.clicked() {
        state.undo = Some((state.picked.clone(), time));
        state.picked = hovered.map(|index| data.pages[index].key.clone());
        picked_now.clone_from(&state.picked);
    }
    if state.picked.is_some() && ui.input(|input| input.key_pressed(Key::Escape)) {
        state.picked = None;
    }
    // キーだけでも、ページを選べる: `N` で次のページ、`P` で前のページ（ページの並びの順。端で、反対の端へ回る）。
    // カメラのキーと同じく、字を打つ欄に居る時は、動かさない。修飾キー（Ctrl・⌘ など）を押している時も、動かさない
    // （ブラウザの短縮の操作 —— 印刷・新しい窓 —— を打った時に、選びを替えない）。
    if response.hovered() || ui.memory(|memory| memory.focused().is_none()) {
        let (next, back) = ui.input(|input| {
            let plain = input.modifiers.is_none();
            (
                plain && input.key_pressed(Key::N),
                plain && input.key_pressed(Key::P),
            )
        });
        if next != back {
            let at = state
                .picked
                .as_ref()
                .and_then(|key| data.pages.iter().position(|page| page.key == *key));
            if let Some(to) = space::step(at, data.pages.len(), next) {
                state.picked = Some(data.pages[to].key.clone());
                // キーで選ぶのも、人の選び: 押して選んだ時と同じく、選びの効果（と、音）を出す。
                picked_now.clone_from(&state.picked);
            }
        }
    }
    // 選んだページの番号（読み直しで、ページの並びが替わっても、鍵で引く。無くなっていたら、選びを解く）。
    let picked = state
        .picked
        .as_ref()
        .and_then(|key| data.pages.iter().position(|page| page.key == *key));
    if picked.is_none() {
        state.picked = None;
    }
    // 選んだページから、起点までの道（道の上の点の番号）。
    let trail = picked.map_or_else(Vec::new, |index| space::trail(&data.parents, index));
    let on_trail = |index: usize| trail.contains(&index);

    // 親子の線（親は、正した番号で引く）。選んだページが在れば、起点までの道と、子への線を明るく、ほかを暗く。
    for (index, page) in data.pages.iter().enumerate() {
        let (Some(parent), Some((at, depth))) = (data.parents[index], seen[index]) else {
            continue;
        };
        let Some((from, _)) = seen[parent] else {
            continue;
        };
        let near = (camera.distance / depth).clamp(0.4, 1.6);
        let dim = match page.state {
            PageState::Pending | PageState::Skipped => 0.25,
            PageState::Captured | PageState::Failed => 0.55,
        };
        let stroke = match picked {
            // 道の上の線。
            Some(_) if on_trail(index) && on_trail(parent) => Stroke::new(near + 1.2, palette.fg),
            // 選んだページから、子への線。
            Some(chosen) if parent == chosen => {
                Stroke::new(near + 0.4, palette.accent.gamma_multiply(0.9))
            }
            Some(_) => Stroke::new(
                near * dense.max(0.6),
                palette
                    .ok
                    .gamma_multiply(dim * near.min(1.0) * 0.45 * dense),
            ),
            None => Stroke::new(
                near * dense.max(0.6),
                palette.ok.gamma_multiply(dim * near.min(1.0) * dense),
            ),
        };
        painter.line_segment([from, at], stroke);
    }
    // 木に無い辺（もう在るページへのリンク）: 薄い破線。選んだページに掛かる辺は、明るく、ほかは、もっと薄く。
    // 数が多い時は、頭から、決めた数まで（選んだページに掛かる辺は、その数に入れず、みな描く）。
    for ((from, to), touches) in drawn(&data.cross, picked, CROSS_DRAWN) {
        let (Some((a, _)), Some((b, _))) = (seen[from], seen[to]) else {
            continue;
        };
        let stroke = match picked {
            Some(_) if touches => Stroke::new(1.4, palette.warn),
            Some(_) => Stroke::new(1.0, palette.warn.gamma_multiply(0.10 * dense)),
            None => Stroke::new(1.0, palette.warn.gamma_multiply(0.28 * dense)),
        };
        painter.extend(egui::Shape::dashed_line(&[a, b], stroke, 5.0, 4.0));
    }
    // 奥から順に描く。
    let mut order: Vec<usize> = (0..points.len())
        .filter(|index| seen[*index].is_some())
        .collect();
    order.sort_by(|a, b| {
        let depth = |index: &usize| seen[*index].map_or(0.0, |(_, depth)| depth);
        depth(b).total_cmp(&depth(a))
    });
    // にじむ光（済んだページの点の下に敷く。近い点ほど大きく強い）。
    let root_pulse = fx.pulse(
        data.watched()
            .is_some_and(|crawl| crawl.state == CrawlState::Running),
    );
    let mut sparks = Sparks::new(rect);
    for index in &order {
        let Some((at, depth)) = seen[*index] else {
            continue;
        };
        let page = &data.pages[*index];
        let near = (camera.distance / depth).clamp(0.4, 1.8);
        // 起点か（起点が 2 つ以上のクロールでは、いくつも在る）。
        let (reach, color, strength) = match (data.parents[*index].is_none(), page.state) {
            // 走っているクロールの起点は、脈を打つ。
            (true, _) => match root_pulse {
                Some(pulse) => (52.0 * (1.0 + 0.2 * pulse), palette.fg, 0.55 + 0.35 * pulse),
                None => (52.0, palette.fg, 0.7),
            },
            // 取れなかったページは、数が多くても、目立つままにする。
            (_, PageState::Failed) => (34.0 * dense.max(0.7), palette.accent, 0.8),
            (_, PageState::Captured) => (24.0 * dense, palette.ok, 0.5 * dense),
            (_, PageState::Pending | PageState::Skipped) => continue,
        };
        // 結末が決まったばかりのページは、光を、広く強くする。
        let lit = fx.page(&page.key);
        sparks.add(
            at,
            reach * near * (1.0 + lit),
            color,
            ((strength + 0.6 * lit) * near.min(1.0)).min(1.0),
        );
    }
    sparks.paint(&painter);
    let radius_of = |index: usize, depth: f32| -> f32 {
        let near = (camera.distance / depth).clamp(0.4, 1.8);
        let root = data.parents[index].is_none();
        let size = match (root, data.pages[index].state) {
            (true, _) => 8.0,
            (_, PageState::Failed) => 5.0 * dense.max(0.7),
            (_, PageState::Captured) => 4.0 * dense.max(0.5),
            (_, PageState::Pending | PageState::Skipped) => 2.6 * dense.max(0.5),
        };
        size * near
    };
    let color_of = |index: usize| {
        let page = &data.pages[index];
        match (data.parents[index].is_none(), page.state) {
            (true, _) => palette.fg,
            (_, PageState::Failed) => palette.accent,
            (_, state) => page_color(palette, state),
        }
    };
    for index in order {
        let Some((at, depth)) = seen[index] else {
            continue;
        };
        let near = (camera.distance / depth).clamp(0.4, 1.8);
        // 選んだページが在る時は、道の上でない点を、少し暗くする。
        let fade = if picked.is_some() && !on_trail(index) {
            0.55
        } else {
            1.0
        };
        painter.circle_filled(
            at,
            radius_of(index, depth),
            color_of(index).gamma_multiply(near.min(1.0) * fade),
        );
    }
    // 輪と、ラベル: 選んだページ（太い輪）・寄せた点（細い輪）・起点（いつも）。字は、起点 → 選んだ → 寄せた、の順に
    // 描く（後の物が、上に出る）。
    let mut tags: Vec<usize> = (0..data.pages.len())
        .filter(|index| data.parents[*index].is_none())
        .take(ROOT_TAGS)
        .collect();
    tags.extend(picked);
    tags.extend(hovered.filter(|index| Some(*index) != picked));
    for index in tags {
        let Some((at, depth)) = seen[index] else {
            continue;
        };
        let color = match data.pages[index].state {
            // 待ちの色（枠の線の色）は、字には暗い。
            PageState::Pending if data.parents[index].is_some() => palette.mute,
            _ => color_of(index),
        };
        let radius = radius_of(index, depth);
        if Some(index) == picked {
            painter.circle_stroke(at, radius + 5.0, Stroke::new(2.0, palette.fg));
            // 選んだ時は、輪が、外へ広がりながら消える。
            let glint = fx.chose_page(&data.pages[index].key);
            if glint > 0.0 {
                painter.circle_stroke(
                    at,
                    radius + 5.0 + 24.0 * (1.0 - glint),
                    Stroke::new(1.5, palette.fg.gamma_multiply(glint)),
                );
            }
        } else if Some(index) == hovered {
            painter.circle_stroke(at, radius + 3.0, Stroke::new(1.0, color));
        }
        tag(
            &painter,
            rect,
            at,
            palette,
            color,
            tag_text(lang, &data.pages[index]),
        );
    }

    // 動きを出す間は、描き直しを頼み続ける（回る）。切っている間は、人が触った時だけ描き直す（egui が、入力で起こす）。
    if motion {
        ui.ctx().request_repaint();
    }

    // 四隅のカード。左上: 見ているクロール（前・次へ替えられる）。
    let mut acts = SpaceActs {
        picked: picked_now,
        restored,
        ..SpaceActs::default()
    };
    if let (Some(crawl), Some(index)) = (data.watched(), data.watched_index()) {
        card(ui, "space-crawl", Align2::LEFT_TOP, rect, palette, |ui| {
            crawl_card(ui, lang, palette, crawl);
            if !data.cross.is_empty() {
                ui.label(
                    RichText::new(text::cross_count(
                        lang,
                        data.cross.len(),
                        data.cross_truncated,
                    ))
                    .color(palette.mute)
                    .small(),
                );
            }
            ui.horizontal(|ui| {
                // 一覧は、新しい順。前（新しい方）と、次（古い方）。
                let newer = ui.add_enabled(
                    index > 0,
                    egui::Button::new(t(lang, "◀ 新しい方", "◀ Newer")).small(),
                );
                if newer.clicked() {
                    acts.chosen = Some(index - 1);
                }
                let older = ui.add_enabled(
                    index + 1 < data.crawls.len(),
                    egui::Button::new(t(lang, "古い方 ▶", "Older ▶")).small(),
                );
                if older.clicked() {
                    acts.chosen = Some(index + 1);
                }
                if ui
                    .small_button(t(lang, "表で開く", "Open in the table"))
                    .clicked()
                {
                    acts.table = true;
                }
            });
        });
    }
    // 右上: 選んだページ。
    if let Some(index) = picked {
        let page = &data.pages[index];
        let children = data
            .parents
            .iter()
            .filter(|parent| **parent == Some(index))
            .count();
        let mut unpick = false;
        card(ui, "space-page", Align2::RIGHT_TOP, rect, palette, |ui| {
            ui.label(RichText::new("PAGE").color(palette.accent).small());
            ui.label(RichText::new(page.path.as_str()).monospace());
            ui.label(RichText::new(tag_state(lang, page)).color(color_of(index)));
            ui.label(
                RichText::new(text::page_place(
                    lang,
                    page.depth,
                    trail.len().saturating_sub(1),
                    children,
                ))
                .color(palette.mute)
                .small(),
            );
            unpick = ui
                .small_button(t(lang, "選びを解く", "Clear the selection"))
                .clicked();
            // 本物のクロールのページは、リンクの構成の画面で開ける（鍵が、capture-ledger のページの id）。
            if data.live
                && capture_deck_core::links::is_page(&page.key)
                && ui
                    .small_button(t(lang, "リンクの構成で開く", "Open in the link structure"))
                    .clicked()
            {
                acts.links = Some(page.key.clone());
            }
        });
        if unpick {
            state.picked = None;
            ui.ctx().request_repaint();
        }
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
                    "引いて回す・輪で寄る・点を押して選ぶ・矢印と + − でも。N と P で、次・前のページを選ぶ",
                    "Drag to turn, scroll to zoom, click a dot to select, or use arrows and + −. N and P select the next and previous page",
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
            picked: state.picked.take(),
            ..SpaceState::default()
        };
        ui.ctx().request_repaint();
    }
    acts
}

/// 点の右上に、枠付きのラベルを描く（枠からはみ出す時は、内へ寄せる）。
fn tag(
    painter: &egui::Painter,
    rect: Rect,
    at: Pos2,
    palette: &Palette,
    color: egui::Color32,
    label: String,
) {
    let galley = painter.layout_no_wrap(label, egui::FontId::monospace(11.0), color);
    let mut anchor = at + vec2(12.0, -12.0 - galley.size().y);
    anchor.x = anchor
        .x
        .min(rect.right() - galley.size().x - 6.0)
        .max(rect.left() + 6.0);
    anchor.y = anchor.y.max(rect.top() + 6.0);
    let frame = Rect::from_min_size(anchor, galley.size()).expand(4.0);
    painter.line_segment(
        [at, egui::pos2(frame.left(), frame.bottom())],
        Stroke::new(1.0, color),
    );
    painter.rect_filled(frame, 0.0, palette.bg.gamma_multiply(0.9));
    painter.rect_stroke(
        frame,
        0.0,
        Stroke::new(1.0, color),
        egui::StrokeKind::Inside,
    );
    painter.galley(anchor, galley, color);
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
    // 初めから、濃く出す（現れる時に、ゆっくり濃くする効果は、使わない。カードの字が、読めない間を作らない）。
    Area::new(Id::unique(id))
        .fixed_pos(anchor)
        .pivot(corner)
        .fade_in(false)
        .show(ui.ctx(), |ui| {
            Frame::new()
                .fill(palette.panel.gamma_multiply(0.85))
                .stroke(Stroke::new(1.0, palette.line))
                .inner_margin(10.0)
                .show(ui, content);
        });
}
