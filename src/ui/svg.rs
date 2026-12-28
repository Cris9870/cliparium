//! The small part of SVG path data that the icons use, as absolute segments.

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Segment {
    Move(f32, f32),
    Line(f32, f32),
    /// Two control points and the end.
    Cubic([f32; 6]),
    Arc { radius: (f32, f32), large: bool, clockwise: bool, to: (f32, f32) },
    Close,
}

struct Numbers<'a> {
    rest: &'a str,
}

impl Numbers<'_> {
    /// Numbers may touch: `.5-4` is two of them.
    fn next(&mut self) -> Option<f32> {
        self.rest = self.rest.trim_start_matches([' ', ',']);
        let mut dot = false;
        let len = self
            .rest
            .char_indices()
            .find(|&(i, c)| match c {
                '-' => i > 0,
                '.' => std::mem::replace(&mut dot, true),
                c => !c.is_ascii_digit(),
            })
            .map_or(self.rest.len(), |(i, _)| i);
        let value = self.rest[..len].parse().ok()?;
        self.rest = &self.rest[len..];
        Some(value)
    }
}

/// Panics on commands the icons do not use; the test below parses all of them.
pub fn parse(path: &str) -> Vec<Segment> {
    let mut out = Vec::new();
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let mut start = (0.0, 0.0);
    // End control point of the previous curve, which `s` mirrors.
    let mut control = None;
    for (at, command) in path.char_indices().filter(|(_, c)| c.is_ascii_alphabetic()) {
        let rest = &path[at + 1..];
        let end = rest.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(rest.len());
        let mut n = Numbers { rest: &rest[..end] };
        let relative = command.is_ascii_lowercase();
        let mut first = true;
        loop {
            let (dx, dy) = if relative { (x, y) } else { (0.0, 0.0) };
            let mut previous_control = control.take();
            match command.to_ascii_lowercase() {
                'z' => {
                    out.push(Segment::Close);
                    (x, y) = start;
                    break;
                }
                'm' => {
                    let Some(a) = n.next() else { break };
                    (x, y) = (dx + a, dy + n.next().expect("y"));
                    if first {
                        start = (x, y);
                        out.push(Segment::Move(x, y));
                    } else {
                        out.push(Segment::Line(x, y));
                    }
                }
                'l' => {
                    let Some(a) = n.next() else { break };
                    (x, y) = (dx + a, dy + n.next().expect("y"));
                    out.push(Segment::Line(x, y));
                }
                'h' => {
                    let Some(a) = n.next() else { break };
                    x = dx + a;
                    out.push(Segment::Line(x, y));
                }
                'v' => {
                    let Some(a) = n.next() else { break };
                    y = dy + a;
                    out.push(Segment::Line(x, y));
                }
                c @ ('c' | 's') => {
                    let Some(a) = n.next() else {
                        control = previous_control;
                        break;
                    };
                    let mut c1 = (dx + a, dy + n.next().expect("y"));
                    let mut c2 = c1;
                    if c == 's' {
                        let (px, py) = previous_control.take().unwrap_or((x, y));
                        c1 = (2.0 * x - px, 2.0 * y - py);
                    } else {
                        c2 = (dx + n.next().expect("x"), dy + n.next().expect("y"));
                    }
                    (x, y) = (dx + n.next().expect("x"), dy + n.next().expect("y"));
                    out.push(Segment::Cubic([c1.0, c1.1, c2.0, c2.1, x, y]));
                    control = Some(c2);
                }
                'a' => {
                    let Some(rx) = n.next() else { break };
                    let ry = n.next().expect("ry");
                    let _rotation = n.next();
                    let large = n.next() == Some(1.0);
                    let clockwise = n.next() == Some(1.0);
                    (x, y) = (dx + n.next().expect("x"), dy + n.next().expect("y"));
                    out.push(Segment::Arc { radius: (rx, ry), large, clockwise, to: (x, y) });
                }
                c => panic!("unsupported path command {c}"),
            }
            first = false;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::drawers::{CHEVRON_ICON, CLOSE_ICON, DRAWERS, SEARCH_ICON};

    #[test]
    fn relative_lines_and_touching_numbers() {
        assert_eq!(
            parse("M8.5 11.5l3-3M7 9l-2.5 2.5"),
            [Segment::Move(8.5, 11.5), Segment::Line(11.5, 8.5), Segment::Move(7.0, 9.0), Segment::Line(4.5, 11.5)]
        );
        assert_eq!(parse("M3 4h14v12H3z")[4], Segment::Close);
    }

    #[test]
    fn smooth_curve_mirrors_the_control_point() {
        let s = parse("M4 17c.5-4 3-5.5 6-5.5s5.5 1.5 6 5.5");
        assert_eq!(s[1], Segment::Cubic([4.5, 13.0, 7.0, 11.5, 10.0, 11.5]));
        assert_eq!(s[2], Segment::Cubic([13.0, 11.5, 15.5, 13.0, 16.0, 17.0]));
    }

    #[test]
    fn every_icon_parses_and_stays_inside() {
        for icon in DRAWERS.iter().map(|d| d.icon).chain([SEARCH_ICON, CLOSE_ICON, CHEVRON_ICON]) {
            let segments = parse(icon);
            assert!(segments.len() >= 2);
            for s in segments {
                let (x, y) = match s {
                    Segment::Move(x, y) | Segment::Line(x, y) | Segment::Arc { to: (x, y), .. } => (x, y),
                    Segment::Cubic(c) => (c[4], c[5]),
                    Segment::Close => continue,
                };
                assert!((0.0..=20.0).contains(&x) && (0.0..=20.0).contains(&y), "{icon}");
            }
        }
    }
}
