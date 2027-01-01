//! 見た目。見せ方ごとに、色の組を 1 つ持つ（表は紺と水色・卓は黒と橙・空間は紫と桃）。暗い画面だけ。
//!
//! 長く見ても目が疲れにくいように、字と地の比は 15 以下に抑え（WCAG の AA の 4.5 以上は保つ）、状態と見せ方の色の
//! 鮮やかさも抑える。状態の色（取れた・気を付ける・落ちた）は、3 つの組で同じ値にし、色覚の型の違いでも分かれやすい
//! 色相（青みの緑・黄・朱）を選ぶ。
use capture_deck_core::view::View;
use egui::{Color32, Context, FontId, Stroke, Style, TextStyle, Theme, ThemePreference, vec2};

/// 色の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    /// いちばん奥の地。
    pub bg: Color32,
    /// 帯と枠の中の地。
    pub panel: Color32,
    /// 枠と区切りの線（待ちのページの点の色でもあるので、地と panel の上で 3:1 以上）。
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

/// 取れた・通った（3 つの組で同じ。青みの緑）。
const OK: Color32 = Color32::from_rgb(0x5c, 0xd6, 0xad);
/// 走っている・気を付ける（3 つの組で同じ。黄）。
const WARN: Color32 = Color32::from_rgb(0xe0, 0xbf, 0x52);
/// 取れなかった・落ちた（3 つの組で同じ。朱）。
const BAD: Color32 = Color32::from_rgb(0xe4, 0x7c, 0x67);

/// 表: 紺の地に水色。
pub const TABLE: Palette = Palette {
    bg: Color32::from_rgb(0x0c, 0x13, 0x1a),
    panel: Color32::from_rgb(0x11, 0x1b, 0x24),
    line: Color32::from_rgb(0x40, 0x72, 0x85),
    fg: Color32::from_rgb(0xd3, 0xdf, 0xe5),
    mute: Color32::from_rgb(0x8a, 0xa5, 0xb1),
    accent: Color32::from_rgb(0x63, 0xc4, 0xd9),
    ok: OK,
    warn: WARN,
    bad: BAD,
};

/// 卓: 黒の地に橙。
pub const DECK: Palette = Palette {
    bg: Color32::from_rgb(0x11, 0x0e, 0x0b),
    panel: Color32::from_rgb(0x18, 0x13, 0x0e),
    line: Color32::from_rgb(0x86, 0x60, 0x2f),
    fg: Color32::from_rgb(0xea, 0xdf, 0xcb),
    mute: Color32::from_rgb(0xa9, 0x99, 0x8a),
    accent: Color32::from_rgb(0xe6, 0x9a, 0x4a),
    ok: OK,
    warn: WARN,
    bad: BAD,
};

/// 空間: 紫の地に桃。
pub const SPACE: Palette = Palette {
    bg: Color32::from_rgb(0x0b, 0x0a, 0x16),
    panel: Color32::from_rgb(0x11, 0x13, 0x2b),
    line: Color32::from_rgb(0x52, 0x65, 0xa3),
    // 字と地の比は、ダッシュボードと同じ 14.6 ほど（上限の 15 に、余裕を残す）。
    fg: Color32::from_rgb(0xd5, 0xdf, 0xeb),
    mute: Color32::from_rgb(0x9a, 0x9f, 0xbd),
    accent: Color32::from_rgb(0xe5, 0x8a, 0xd8),
    ok: OK,
    warn: WARN,
    bad: BAD,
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
    // 見出しは、本文との差を 1.3 倍ほどに抑える（大きく明るい字を減らす）。
    for (text_style, size) in [
        (TextStyle::Small, 12.0),
        (TextStyle::Body, 14.0),
        (TextStyle::Button, 14.0),
        (TextStyle::Monospace, 14.0),
        (TextStyle::Heading, 18.0),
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
    fn 字の色は_地に対して明るすぎない() {
        // 字と地の比が高すぎると、暗い地の上で字の縁がにじんで見える（WCAG に上の線は無い。この画面の決め）。
        for view in View::ALL {
            let palette = of(view);
            let ratio = contrast(palette.fg, palette.bg);
            assert!(ratio <= 15.0, "{view:?} fg: {ratio}");
        }
    }

    #[test]
    fn 線の色は_どの地の上でも見分けられる() {
        // 線の色は、待ちのページの点の色でもある（WCAG の、字でない印の 3:1）。
        for view in View::ALL {
            let palette = of(view);
            for ground in [palette.bg, palette.panel] {
                let ratio = contrast(palette.line, ground);
                assert!(ratio >= 3.0, "{view:?} line: {ratio}");
            }
        }
    }

    #[test]
    fn ファビコンと画面の地の色は_ダッシュボードの色の組と同じ() {
        // server が出す物のうち、色の組を写した所: ブラウザのタブの印（web-src/icon.svg）の色は、ダッシュボードの地・
        // 見せ方の色・字の 3 つだけ。canvas の外の地と字（web-src/app.css）は、ダッシュボードの地と字。色の組を替えた
        // 時に、写しだけが前の色に残らないようにする（役の入れ替えまでは見ない）。
        let hex = |color: Color32| format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b());
        let colors = |text: &str, cut: &[char]| {
            let mut used: Vec<_> = text
                .split(cut)
                .filter(|word| word.len() == 7 && word.starts_with('#'))
                .map(str::to_ascii_lowercase)
                .collect();
            used.sort();
            used.dedup();
            used
        };
        let sorted = |mut colors: Vec<String>| {
            colors.sort();
            colors
        };
        let icon = include_str!("../../server/web-src/icon.svg");
        assert_eq!(
            colors(icon, &['"']),
            sorted(vec![hex(DECK.bg), hex(DECK.accent), hex(DECK.fg)]),
            "icon.svg"
        );
        let css = include_str!("../../server/web-src/app.css");
        assert_eq!(
            colors(css, &[' ', ';', '\n']),
            sorted(vec![hex(DECK.bg), hex(DECK.fg)]),
            "app.css"
        );
    }

    #[test]
    fn 見せ方ごとに_色の組が違う() {
        assert_ne!(of(View::Table), of(View::Deck));
        assert_ne!(of(View::Deck), of(View::Space));
        assert_ne!(of(View::Table), of(View::Space));
    }
}
