//! 上の帯に、表のタブを幾つ並べるか。並べきれないタブは、後ろから「その他」に入れる。
//!
//! 描きとは分けてある（ここは数だけを返す）。字の幅は、描く所が量って渡す: 画面の試験の font には日本語の字が無く、
//! 幅が本物と違うので、並べる数の決めは、ここで、幅の数だけで試す。

/// タブ 1 つ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tab {
    /// 描いた時の幅（ボタンの余白を含む。点）。
    pub width: f32,
    /// 数が付いている（困った予定が在る）。「その他」に入ったら、「その他」に印を付ける。
    pub marked: bool,
    /// 今の画面のタブ（灯っている）。「その他」に入ったら、「その他」を灯す。
    pub on: bool,
}

/// 「その他」の幅（ボタンの余白を含む。点）。印の無い形と、印の在る形で、字が違うので、幅も違う。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct More {
    pub plain: f32,
    pub marked: f32,
}

/// 並べ方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fit {
    /// 前から並べるタブの数。残りは「その他」に入れる。
    pub shown: usize,
    /// 「その他」を出すか（並べきれないタブが在る）。
    pub more: bool,
    /// 「その他」に、今の画面のタブが入った（「その他」を灯す）。
    pub on: bool,
    /// 「その他」に、数の付いたタブが入った（「その他」に印を付ける）。
    pub marked: bool,
}

/// `room` の幅に、タブを前から幾つ並べるか。`gap` は、並べた物の間の幅。
///
/// みな並べられれば、みな並べる。並べきれなければ、並べる数を 1 つずつ減らし、「その他」と合わせて収まる数を探す。
/// 「その他」の幅は、その時に入るタブに数の付いた物が在るかで決まるので、数ごとに決め直す（前もって 1 つの幅に
/// 決めると、数の付いたタブが溢れる側に回った時に、見込みより広く成る）。1 つも並べられなければ、「その他」だけ。
pub fn fit(tabs: &[Tab], room: f32, gap: f32, more: More) -> Fit {
    let widths: f32 = tabs.iter().map(|tab| tab.width).sum();
    let gaps = gap * tabs.len().saturating_sub(1) as f32;
    if widths + gaps <= room {
        return Fit {
            shown: tabs.len(),
            ..Fit::default()
        };
    }
    let shown = (0..tabs.len())
        .rev()
        .find(|&shown| {
            let (front, back) = tabs.split_at(shown);
            let more = if back.iter().any(|tab| tab.marked) {
                more.marked
            } else {
                more.plain
            };
            // 並べたタブ・その間・最後のタブと「その他」の間・「その他」。
            let used: f32 = front.iter().map(|tab| tab.width).sum::<f32>() + gap * shown as f32;
            used + more <= room
        })
        .unwrap_or(0);
    let back = &tabs[shown..];
    Fit {
        shown,
        more: true,
        on: back.iter().any(|tab| tab.on),
        marked: back.iter().any(|tab| tab.marked),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAP: f32 = 8.0;
    const MORE: More = More {
        plain: 60.0,
        marked: 80.0,
    };

    fn tab(width: f32) -> Tab {
        Tab {
            width,
            marked: false,
            on: false,
        }
    }

    #[test]
    fn タブが無ければ_何も並べず_その他も出さない() {
        assert_eq!(fit(&[], 100.0, GAP, MORE), Fit::default());
    }

    #[test]
    fn みな入れば_みな並べ_その他を出さない() {
        let tabs = [tab(50.0), tab(50.0), tab(50.0)];
        let fit = fit(&tabs, 1000.0, GAP, MORE);
        assert_eq!((fit.shown, fit.more), (3, false));
    }

    #[test]
    fn ちょうどの幅なら_みな並べる() {
        // 50 × 3 + 間 8 × 2 = 166。
        let tabs = [tab(50.0), tab(50.0), tab(50.0)];
        assert_eq!(fit(&tabs, 166.0, GAP, MORE).shown, 3);
        assert_eq!(fit(&tabs, 165.0, GAP, MORE).shown, 1);
    }

    #[test]
    fn 溢れる時は_その他の幅を引いて_前から並べる() {
        // 2 つ並べると 50 + 50 + 間 8 × 2 + その他 60 = 176。
        let tabs = [tab(50.0), tab(50.0), tab(50.0), tab(50.0)];
        let at = fit(&tabs, 176.0, GAP, MORE);
        assert_eq!((at.shown, at.more), (2, true));
        assert_eq!(fit(&tabs, 175.0, GAP, MORE).shown, 1);
    }

    #[test]
    fn 数の付いたタブが溢れる時は_印の在るその他の幅で決める() {
        let mut tabs = [tab(50.0), tab(50.0), tab(50.0), tab(50.0)];
        tabs[3].marked = true;
        // 印の無い幅（60）なら 2 つ並ぶ 176 でも、溢れる側に印の在るタブが在るので、印の在る幅（80）で 196 が要る。
        assert_eq!(fit(&tabs, 176.0, GAP, MORE).shown, 1);
        let at = fit(&tabs, 196.0, GAP, MORE);
        assert_eq!((at.shown, at.marked), (2, true));
    }

    #[test]
    fn 数の付いたタブが並ぶ側に残れば_その他に印を付けない() {
        let mut tabs = [tab(50.0), tab(50.0), tab(50.0), tab(50.0)];
        tabs[0].marked = true;
        let at = fit(&tabs, 176.0, GAP, MORE);
        assert_eq!((at.shown, at.marked), (2, false));
    }

    #[test]
    fn 今の画面のタブが溢れたら_その他を灯す() {
        let mut tabs = [tab(50.0), tab(50.0), tab(50.0), tab(50.0)];
        tabs[3].on = true;
        assert!(fit(&tabs, 176.0, GAP, MORE).on);
        tabs[3].on = false;
        tabs[0].on = true;
        assert!(!fit(&tabs, 176.0, GAP, MORE).on);
    }

    #[test]
    fn 一つも並べられなければ_その他だけ() {
        let tabs = [tab(50.0), tab(50.0)];
        let at = fit(&tabs, 10.0, GAP, MORE);
        assert_eq!((at.shown, at.more), (0, true));
    }
}
