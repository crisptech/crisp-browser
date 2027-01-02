//! The words of a page and where they are, for selecting and searching. The viewer lays them over the
//! picture, invisible.

use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::{ClipPath, Device, DrawMode, DrawProps, Image, ImageDrawProps, Path, TransparencyGroup};
use hayro::kurbo::{Point, Vec2};

/// Letters that follow each other on one line.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub text: String,
    /// Where the baseline starts, in points from the top left of the page.
    pub x: f64,
    pub y: f64,
    /// Length along the baseline, and the size of the font.
    pub length: f64,
    pub size: f64,
    /// Direction of the baseline in radians, clockwise.
    pub angle: f64,
    /// A new line starts here.
    pub line: bool,
}

/// One letter, or several that share a shape.
struct Letter {
    text: String,
    start: Point,
    end: Point,
    size: f64,
}

#[derive(Default)]
pub struct Reader {
    pieces: Vec<Piece>,
    now: Option<Run>,
}

struct Run {
    text: String,
    start: Point,
    end: Point,
    size: f64,
    /// Along the baseline, length 1.
    along: Vec2,
    /// Letters were put from right to left.
    backwards: bool,
    line: bool,
}

/// More letters than this on one page are left out.
const MOST: usize = 2_000_000;

fn is_rtl(c: char) -> bool {
    matches!(c as u32, 0x590..=0x8FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF)
}

impl Reader {
    fn letter(&mut self, l: Letter) {
        if !(l.size > 0.0 && l.start.is_finite() && l.end.is_finite()) || self.pieces.len() > MOST {
            return;
        }
        let blank = l.text.chars().all(char::is_whitespace);
        if let Some(run) = &mut self.now {
            let (gap, off) = ((l.start - run.end).dot(run.along), (l.start - run.end).cross(run.along));
            let size = run.size.max(l.size);
            let same_line = off.abs() < size * 0.5 && (l.size / run.size).max(run.size / l.size) < 3.0;
            // Arabic and Hebrew are often put down from right to left, letter by letter.
            let back = (run.start - l.end).dot(run.along);
            if same_line && l.text.chars().any(is_rtl) && back.abs() < size && (run.backwards || run.text.chars().count() == 1) {
                if back > size * 0.2 && !run.text.ends_with(' ') {
                    run.text.push(' ');
                }
                run.text.push_str(&l.text);
                run.start = l.start;
                run.backwards = true;
                return;
            }
            if same_line && off.abs() < size * 0.35 && gap > -size * 0.5 && gap < size && !run.backwards && (l.size - run.size).abs() < size * 0.25 {
                if gap > size * 0.2 && !blank && !run.text.ends_with(' ') {
                    run.text.push(' ');
                }
                run.text.push_str(&l.text);
                run.end = l.end;
                return;
            }
            let line = !(same_line && gap > -size * 0.5);
            self.finish();
            if blank {
                return;
            }
            self.start(l, line);
        } else if !blank {
            self.start(l, true);
        }
    }

    fn start(&mut self, l: Letter, line: bool) {
        let way = l.end - l.start;
        let along = if way.hypot() > 1e-6 { way / way.hypot() } else { Vec2::new(1.0, 0.0) };
        self.now = Some(Run { text: l.text, start: l.start, end: l.end, size: l.size, along, backwards: false, line });
    }

    fn finish(&mut self) {
        let Some(mut run) = self.now.take() else { return };
        let (rtl, all) = (run.text.chars().filter(|c| is_rtl(*c)).count(), run.text.chars().filter(|c| c.is_alphabetic()).count());
        // Right-to-left text that was put down from left to right is stored the wrong way round.
        if !run.backwards && rtl * 2 > all && rtl > 1 {
            run.text = run.text.chars().rev().collect();
        }
        let text = run.text.trim_end().to_string();
        if !text.is_empty() {
            let angle = run.along.atan2();
            self.pieces.push(Piece { text, x: run.start.x, y: run.start.y, length: (run.end - run.start).dot(run.along).max(0.0), size: run.size, angle, line: run.line });
        }
    }

    pub fn pieces(mut self) -> Vec<Piece> {
        self.finish();
        self.pieces
    }
}

impl<'a> Device<'a> for Reader {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
            let mut text = match glyph.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(s)) => s,
                None => continue,
            };
            // Ligatures have characters of their own, which nobody types into a search box.
            for (one, parts) in [('\u{FB00}', "ff"), ('\u{FB01}', "fi"), ('\u{FB02}', "fl"), ('\u{FB03}', "ffi"), ('\u{FB04}', "ffl"), ('\u{FB05}', "st"), ('\u{FB06}', "st"), ('\u{AD}', "-"), ('\u{A0}', " ")] {
                if text.contains(one) {
                    text = text.replace(one, parts);
                }
            }
            text.retain(|c| !c.is_control() && c != '\u{FFFD}');
            if text.is_empty() {
                continue;
            }
            let place = props.transform * glyph.transform();
            let width = match &**glyph {
                Glyph::Outline(g) => g.advance_width(),
                Glyph::Type3(g) => Some(g.advance_width()),
            };
            let origin = place * Point::ZERO;
            let up = place * Point::new(0.0, 1000.0) - origin;
            self.letter(Letter { text, start: origin, end: place * Point::new(width.unwrap_or(500.0) as f64, 0.0), size: up.hypot() });
        }
    }

    fn draw_path(&mut self, _: &Path, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: TransparencyGroup<'a>) {}
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(letters: &[(&str, f64, f64, f64)]) -> Vec<Piece> {
        let mut r = Reader::default();
        for (t, x, y, w) in letters {
            r.letter(Letter { text: t.to_string(), start: Point::new(*x, *y), end: Point::new(x + w, *y), size: 10.0 });
        }
        r.pieces()
    }

    #[test]
    fn letters_become_words_and_lines() {
        let p = read(&[("H", 0.0, 10.0, 7.0), ("i", 7.0, 10.0, 2.0), ("y", 12.5, 10.0, 5.0), ("o", 17.5, 10.0, 5.0), ("N", 0.0, 22.0, 7.0)]);
        assert_eq!(p.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["Hi yo", "N"]);
        assert_eq!((p[0].x, p[0].length, p[0].line, p[1].line), (0.0, 22.5, true, true));
    }

    #[test]
    fn columns_stay_apart() {
        let p = read(&[("a", 0.0, 10.0, 5.0), ("b", 200.0, 10.0, 5.0)]);
        assert_eq!(p.len(), 2);
        assert!(!p[1].line, "the same line goes on");
    }

    #[test]
    fn arabic_reads_from_the_right() {
        let word = ["\u{627}", "\u{628}", "\u{62A}"];
        let from_right = read(&[(word[0], 20.0, 10.0, 5.0), (word[1], 15.0, 10.0, 5.0), (word[2], 10.0, 10.0, 5.0)]);
        let from_left = read(&[(word[2], 10.0, 10.0, 5.0), (word[1], 15.0, 10.0, 5.0), (word[0], 20.0, 10.0, 5.0)]);
        for p in [from_right, from_left] {
            assert_eq!(p.len(), 1);
            assert_eq!((p[0].text.as_str(), p[0].x, p[0].length), (&*word.concat(), 10.0, 15.0));
        }
    }

    #[test]
    fn nonsense_places_are_left_out() {
        assert!(read(&[("a", f64::NAN, 0.0, 5.0), ("b", 0.0, f64::INFINITY, 5.0), (" ", 0.0, 0.0, 3.0)]).is_empty());
    }
}
