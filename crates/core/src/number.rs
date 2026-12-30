//! 数を、字にする。capture-workbench の画面（JavaScript）と、同じ字になるように。

/// 数を、小数 `digits` 桁の字にする。JavaScript の `Number.prototype.toFixed` と同じ丸め方: 数の、
/// **ちょうどの値**（2 進の小数を、10 進に開いた値）を、四捨五入する（ちょうど半分の時は、0 から遠い方）。負の数は、
/// 頭に `-` を付けて、大きさを丸める（JavaScript と同じ。`-0.001` は `-0.00`）。
///
/// Rust の `format!("{:.1}")` は、ちょうど半分の時に、偶数の方へ丸める（`1.25` が `1.2` になる。JavaScript は
/// `1.3`）。ちょうど半分に当たるのは、2 進で書き切れる値（`0.125`・`1.25`・`0.375` など）だけで、`1.005` のような
/// 値は、どちらの言語でも、2 進にした値（`1.00499…`）で丸める。
///
/// 無限・数でない物は、`—` を返す。
pub fn to_fixed(value: f64, digits: usize) -> String {
    if !value.is_finite() {
        return "—".to_owned();
    }
    if value < 0.0 {
        return format!("-{}", to_fixed(-value, digits));
    }
    // ちょうどの値を、十分な桁まで開く（倍精度の、隣の数との間は、この桁より広い。大きすぎる数は、扱わない）。
    const EXACT: usize = 30;
    if value >= 1e15 || digits > 10 {
        return format!("{value:.digits$}");
    }
    let exact = format!("{value:.EXACT$}");
    let (whole, fraction) = exact.split_once('.').unwrap_or((&exact, ""));
    let (kept, rest) = fraction.split_at(digits);
    // 残りが、ちょうど半分か、それより大きければ、切り上げる。
    let up = rest.as_bytes().first().is_some_and(|digit| *digit >= b'5');
    let mut number: u128 = format!("{whole}{kept}").parse().unwrap_or(0);
    if up {
        number += 1;
    }
    let text = format!("{number:0width$}", width = digits + 1);
    if digits == 0 {
        return text;
    }
    let (whole, kept) = text.split_at(text.len() - digits);
    format!("{whole}.{kept}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ちょうど半分は_大きい方へ_ほかは_ちょうどの値で丸める() {
        // 2 進で書き切れる値は、ちょうど半分に当たる。JavaScript と同じく、大きい方へ。
        for (value, digits, want) in [
            (0.125, 2, "0.13"),
            (0.375, 2, "0.38"),
            (1.25, 1, "1.3"),
            (12.75, 1, "12.8"),
            (2.5, 0, "3"),
            (0.5, 0, "1"),
            (0.03125, 4, "0.0313"),
        ] {
            assert_eq!(to_fixed(value, digits), want, "{value}");
        }
        // 2 進で書き切れない値は、2 進にした値で丸める（`1.005` は `1.00499…`・`1.115` は `1.1149…`）。
        for (value, digits, want) in [
            (1.005, 2, "1.00"),
            (1.115, 2, "1.11"),
            (0.145, 2, "0.14"),
            (8.345, 2, "8.35"),
            (0.05, 1, "0.1"),
            (0.15, 1, "0.1"),
            (0.25, 1, "0.3"),
            (0.35, 1, "0.3"),
        ] {
            assert_eq!(to_fixed(value, digits), want, "{value}");
        }
        // ふつうの値。繰り上がりで、桁が増える。
        for (value, digits, want) in [
            (0.0, 2, "0.00"),
            (3.1, 2, "3.10"),
            (9.999, 2, "10.00"),
            (0.999, 0, "1"),
            (47.083, 1, "47.1"),
            (1234.5678, 1, "1234.6"),
            (0.004, 2, "0.00"),
            (0.006, 2, "0.01"),
        ] {
            assert_eq!(to_fixed(value, digits), want, "{value}");
        }
        // 負の数は、大きさを丸めて、頭に `-`。
        assert_eq!(to_fixed(-1.0, 1), "-1.0");
        assert_eq!(to_fixed(-0.125, 2), "-0.13");
        assert_eq!(to_fixed(-0.001, 2), "-0.00");
        assert_eq!(to_fixed(f64::NAN, 1), "—");
        assert_eq!(to_fixed(f64::INFINITY, 1), "—");
    }
}
