//! 見た目。見せ方ごとに、色の組を 1 つ持つ（表は紺と水色・卓は黒と橙・空間は紫と桃）。暗い画面だけ。
use capture_deck_core::view::View;
use egui::{Color32, Context, FontId, Stroke, Style, TextStyle, Theme, ThemePreference, vec2};

/// 色の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    /// いちばん奥の地。
    pub bg: Color32,
    /// 帯と枠の中の地。
    pub panel: Color32,
    /// 枠と区切りの線。
    pub line: Color32,
    /// 字。
    pub fg: Color32,
    /// 控えめな字。
    pub mute: Color32,
    /// 見せ方の色（選んだ物・強める物）。
    pub accent: Color32,
    /// 取れた・通った。
    pub ok: Color32,
    /// 走っている・気を付ける。
    pub warn: Color32,
    /// 取れなかった・落ちた。
    pub bad: Color32,
}

/// 表: 紺の地に水色。
pub const TABLE: Palette = Palette {
    bg: Color32::from_rgb(0x04, 0x09, 0x0f),
    panel: Color32::from_rgb(0x06, 0x10, 0x19),
    line: Color32::from_rgb(0x1d, 0x6f, 0x86),
    fg: Color32::from_rgb(0xe8, 0xfb, 0xff),
    mute: Color32::from_rgb(0x6f, 0xc2, 0xd8),
    accent: Color32::from_rgb(0x35, 0xe0, 0xff),
    ok: Color32::from_rgb(0x5d, 0xff, 0xb0),
    warn: Color32::from_rgb(0xff, 0xd1, 0x66),
    bad: Color32::from_rgb(0xff, 0x6b, 0x80),
};

/// 卓: 黒の地に橙。
pub const DECK: Palette = Palette {
    bg: Color32::from_rgb(0x07, 0x06, 0x05),
    panel: Color32::from_rgb(0x0d, 0x0a, 0x07),
    line: Color32::from_rgb(0x7a, 0x4a, 0x10),
    fg: Color32::from_rgb(0xff, 0xf1, 0xd6),
    mute: Color32::from_rgb(0xc9, 0x8e, 0x3d),
    accent: Color32::from_rgb(0xff, 0x9a, 0x1f),
    ok: Color32::from_rgb(0x58, 0xf5, 0xa0),
    warn: Color32::from_rgb(0xff, 0xd2, 0x3f),
    bad: Color32::from_rgb(0xff, 0x5c, 0x6c),
};

/// 空間: 紫の地に桃と水色。
pub const SPACE: Palette = Palette {
    bg: Color32::from_rgb(0x03, 0x02, 0x0a),
    panel: Color32::from_rgb(0x08, 0x0a, 0x24),
    line: Color32::from_rgb(0x3a, 0x4f, 0x9a),
    fg: Color32::from_rgb(0xea, 0xf6, 0xff),
    mute: Color32::from_rgb(0x8f, 0xa6, 0xd8),
    accent: Color32::from_rgb(0xff, 0x5c, 0xf0),
    ok: Color32::from_rgb(0x4a, 0xd8, 0xff),
    warn: Color32::from_rgb(0xff, 0xd1, 0x66),
    bad: Color32::from_rgb(0xff, 0x6b, 0x80),
};

/// 見せ方の色の組。
pub fn of(view: View) -> &'static Palette {
    match view {
        View::Table => &TABLE,
        View::Deck => &DECK,
        View::Space => &SPACE,
    }
}

/// 見せ方の色の組で、画面の見た目を決める（見せ方を替えるたびに呼ぶ）。
pub fn apply(ctx: &Context, view: View) {
    ctx.set_theme(ThemePreference::Dark);
    ctx.style_mut_of(Theme::Dark, |style| paint(style, of(view)));
}

fn paint(style: &mut Style, palette: &Palette) {
    let visuals = &mut style.visuals;
    visuals.panel_fill = palette.bg;
    visuals.window_fill = palette.panel;
    visuals.extreme_bg_color = palette.bg;
    visuals.faint_bg_color = palette.panel;
    visuals.override_text_color = Some(palette.fg);
    visuals.hyperlink_color = palette.accent;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.line);
    visuals.widgets.inactive.weak_bg_fill = palette.panel;
    visuals.widgets.inactive.bg_fill = palette.panel;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, palette.accent);
    visuals.selection.bg_fill = palette.accent.gamma_multiply(0.3);
    visuals.selection.stroke = Stroke::new(1.0, palette.accent);
    // どの字も等幅にする（計器の字。日本語の字は、ブラウザが補う）。
    for (text_style, size) in [
        (TextStyle::Small, 11.0),
        (TextStyle::Body, 13.0),
        (TextStyle::Button, 13.0),
        (TextStyle::Monospace, 13.0),
        (TextStyle::Heading, 20.0),
    ] {
        style
            .text_styles
            .insert(text_style, FontId::monospace(size));
    }
    style.spacing.item_spacing = vec2(8.0, 8.0);
    style.spacing.button_padding = vec2(10.0, 4.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 相対の輝度（WCAG）。
    fn luminance(color: Color32) -> f32 {
        let channel = |c: u8| {
            let c = f32::from(c) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn 字の色は_どの地の上でも読める() {
        // WCAG AA の、ふつうの大きさの字の線。
        for view in View::ALL {
            let palette = of(view);
            for ground in [palette.bg, palette.panel] {
                for (name, ink) in [
                    ("fg", palette.fg),
                    ("mute", palette.mute),
                    ("accent", palette.accent),
                    ("ok", palette.ok),
                    ("warn", palette.warn),
                    ("bad", palette.bad),
                ] {
                    let ratio = contrast(ink, ground);
                    assert!(ratio >= 4.5, "{view:?} {name}: {ratio}");
                }
            }
        }
    }

    #[test]
    fn 見せ方ごとに_色の組が違う() {
        assert_ne!(of(View::Table), of(View::Deck));
        assert_ne!(of(View::Deck), of(View::Space));
        assert_ne!(of(View::Table), of(View::Space));
    }
}
