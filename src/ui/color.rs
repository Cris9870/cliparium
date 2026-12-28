//! Reads the CSS colours that `classify::is_color` accepts, for the swatches.

/// Red, green, blue and alpha, 0 to 1. `None` if it is not a colour we can show.
pub fn parse(text: &str) -> Option<[f32; 4]> {
    let text = text.trim().to_ascii_lowercase();
    if let Some(hex) = text.strip_prefix('#') {
        return parse_hex(hex);
    }
    let (name, rest) = text.split_once('(')?;
    let args: Vec<&str> =
        rest.strip_suffix(')')?.split([',', '/', ' ', '\t', '\n', '\r']).filter(|s| !s.is_empty()).collect();
    if !(3..=4).contains(&args.len()) {
        return None;
    }
    let alpha = args.get(3).map_or(Some(1.0), |a| scaled(a, 1.0, 1.0))?;
    let [r, g, b] = match name.trim() {
        "rgb" | "rgba" => {
            [scaled(args[0], 1.0, 255.0)?, scaled(args[1], 1.0, 255.0)?, scaled(args[2], 1.0, 255.0)?]
        }
        "hsl" | "hsla" => hsl(degrees(args[0])?, scaled(args[1], 1.0, 100.0)?, scaled(args[2], 1.0, 100.0)?),
        "oklch" => oklch(scaled(args[0], 1.0, 1.0)?, scaled(args[1], 0.4, 1.0)?, degrees(args[2])?),
        _ => return None,
    };
    Some([r, g, b, alpha].map(|v| v.clamp(0.0, 1.0)))
}

fn parse_hex(hex: &str) -> Option<[f32; 4]> {
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let wide = match hex.len() {
        3 | 4 => hex.chars().flat_map(|c| [c, c]).collect(),
        6 | 8 => hex.to_string(),
        _ => return None,
    };
    let mut out = [1.0; 4];
    for (i, value) in out.iter_mut().enumerate().take(wide.len() / 2) {
        *value = u8::from_str_radix(&wide[i * 2..i * 2 + 2], 16).ok()? as f32 / 255.0;
    }
    Some(out)
}

/// A percentage of `full`, or a plain number divided by `unit`.
fn scaled(text: &str, full: f32, unit: f32) -> Option<f32> {
    match text.strip_suffix('%') {
        Some(percent) => Some(percent.parse::<f32>().ok()? / 100.0 * full),
        None => Some(text.parse::<f32>().ok()? / unit),
    }
}

fn degrees(text: &str) -> Option<f32> {
    for (suffix, factor) in [("deg", 1.0), ("grad", 0.9), ("rad", 180.0 / std::f32::consts::PI), ("turn", 360.0)] {
        if let Some(n) = text.strip_suffix(suffix) {
            return n.parse::<f32>().ok().map(|n| n * factor);
        }
    }
    text.parse().ok()
}

fn hsl(h: f32, s: f32, l: f32) -> [f32; 3] {
    [0.0, 8.0, 4.0].map(|n| {
        let k = (n + h / 30.0).rem_euclid(12.0);
        l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    })
}

/// Published OKLab matrices, then the sRGB curve.
fn oklch(l: f32, c: f32, h: f32) -> [f32; 3] {
    let (sin, cos) = h.to_radians().sin_cos();
    let (a, b) = (c * cos, c * sin);
    let l_ = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m_ = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s_ = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_,
        -1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_38 * s_,
        -0.004_196_086 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_,
    ]
    .map(|v| if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(text: &str) -> [u8; 4] {
        parse(text).unwrap_or_else(|| panic!("{text}")).map(|v| (v * 255.0).round() as u8)
    }

    #[test]
    fn css_colours() {
        assert_eq!(rgb("#0b6e4f"), [11, 110, 79, 255]);
        assert_eq!(rgb("#FA0"), [255, 170, 0, 255]);
        assert_eq!(rgb("#11223380"), [17, 34, 51, 128]);
        assert_eq!(rgb("rgb(217, 113, 60)"), [217, 113, 60, 255]);
        assert_eq!(rgb("rgba(35 34 43 / 50%)"), [35, 34, 43, 128]);
        assert_eq!(rgb("hsl(120, 100%, 25%)"), [0, 128, 0, 255]);
        assert_eq!(rgb("hsl(0.5turn 100% 50%)"), [0, 255, 255, 255]);
        assert_eq!(rgb("oklch(100% 0 0)"), [255, 255, 255, 255]);
        // Pure red, from the CSS Color 4 specification.
        assert_eq!(rgb("oklch(62.796% 0.25768 29.234)"), [255, 0, 0, 255]);
    }

    #[test]
    fn anything_else_is_none() {
        for text in ["", "#", "#12", "#ñññ", "rgb()", "rgb(1,2)", "url(a b c)", "rgb(a, b, c)", "rgb(1,2,3"] {
            assert_eq!(parse(text), None, "{text}");
        }
    }
}
