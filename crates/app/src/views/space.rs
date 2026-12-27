//! 空間: リンクの構成を 3D の空間に置き、ゆっくり回して眺める。字は、四隅のカードだけ。
//!
//! egui の線と丸で描き、済んだページの点の下に、にじむ光の粒（[`crate::glow`]）を敷く。
use capture_deck_core::crawl::{Crawl, PageState};
use capture_deck_core::space::{Camera, lift};
use egui::{Align2, Area, Frame, Id, Pos2, Rect, RichText, Sense, Stroke, Ui, vec2};

use super::{Data, page_color, state_color};
use crate::glow::Sparks;
use crate::text::{self, Lang, t};
use crate::theme::Palette;

/// 1 周する秒。
const TURN_SECONDS: f64 = 90.0;

/// 空間を描く。
pub fn show(ui: &mut Ui, lang: Lang, palette: &Palette, data: &Data) {
    let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::hover());
    let rect = response.rect;
    let time = ui.input(|input| input.time);
    let camera = Camera {
        yaw: ((time / TURN_SECONDS).fract() * std::f64::consts::TAU) as f32,
        pitch: 0.42,
        distance: 7.5,
    };
    // 画面の短い辺を、目の前の離れ 1 の所の幅 1.6 に合わせる。
    let scale = rect.width().min(rect.height()) * 1.6;
    let to_screen = |point: [f32; 3]| -> Option<(Pos2, f32)> {
        let (at, depth) = camera.project(point)?;
        Some((rect.center() + vec2(at[0], at[1]) * scale, depth))
    };

    // 床の格子（回る）。
    let floor = -1.4;
    let faint = Stroke::new(1.0, palette.line.gamma_multiply(0.45));
    for step in -6..=6 {
        let offset = step as f32;
        for (from, to) in [
            ([offset, floor, -6.0], [offset, floor, 6.0]),
            ([-6.0, floor, offset], [6.0, floor, offset]),
        ] {
            if let (Some((a, _)), Some((b, _))) = (to_screen(from), to_screen(to)) {
                painter.line_segment([a, b], faint);
            }
        }
    }

    // 点を写し、奥から順に描く。
    let points = lift(&data.spots);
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
    ui.ctx().request_repaint();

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
