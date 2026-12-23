//! Lyrics that move like Apple Music's: a line fills up as it is sung, then
//! rolls up to make room for the next one.

use gpui_kit::{
    App, Bounds, ContentMask, Hsla, IntoElement, Pixels, ShapedLine, SharedString, Styled as _,
    TextAlign, Window, canvas, point, px,
};

use crate::lyrics::{Fill, Lyrics};

/// Width of the soft edge between sung and unsung text.
const EDGE: f32 = 10.;
const EDGE_STEPS: u8 = 5;
/// Where the singer stays in a line too long to fit.
const FOCUS: f32 = 0.4;
const LINE_HEIGHT: f32 = 1.35;
/// How bright text is before it is sung.
const UNSUNG: f32 = 0.42;

/// Text sizes of the visible lines. The first is the one being sung.
#[derive(Clone, Debug)]
pub struct Rows(Vec<f32>);

impl Rows {
    /// Shrinks the text if the lines don't fit `height`.
    pub fn new(sizes: &[f32], height: f32) -> Self {
        let needed: f32 = sizes.iter().map(|size| size * LINE_HEIGHT).sum();
        let scale = (height / needed).min(1.);
        Self(sizes.iter().map(|size| size * scale).collect())
    }

    pub fn height(&self) -> Pixels {
        px(self.0.iter().map(|size| size * LINE_HEIGHT).sum())
    }

    /// Where a line is that sits `slot` rows below the first. Fractions are
    /// between two rows, and -1 is just out of sight at the top.
    fn place(&self, slot: f32) -> Place {
        let last = self.0.len() - 1;
        let size_of = |row: i32| self.0[usize::try_from(row).unwrap_or(0).min(last)];
        let top_of = |row: i32| -> f32 {
            if row < 0 {
                row as f32 * size_of(0) * LINE_HEIGHT
            } else {
                (0..row).map(|row| size_of(row) * LINE_HEIGHT).sum()
            }
        };
        let row = slot.floor() as i32;
        let between = slot - slot.floor();
        let mix = |from: f32, to: f32| from + (to - from) * between;
        // Lines fade in and out beyond the first and last row.
        let outside = (-slot).max(slot - last as f32).clamp(0., 1.);
        Place {
            top: mix(top_of(row), top_of(row + 1)),
            // Half pixels keep the number of glyph sizes small.
            size: (mix(size_of(row), size_of(row + 1)) * 2.).round() / 2.,
            opacity: 1. - outside,
            // Only the first row is lit.
            lit: 1. - slot.abs().min(1.),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    top: f32,
    size: f32,
    opacity: f32,
    lit: f32,
}

struct Line {
    text: SharedString,
    fill: Option<Fill>,
    place: Place,
}

/// The lyrics around `position`. Inherits the font from its parent.
pub fn block(
    lyrics: &Lyrics,
    index: usize,
    position: std::time::Duration,
    rows: &Rows,
    color: Hsla,
) -> impl IntoElement + use<> {
    let turn = ease(lyrics.turn(index, position));
    // The line that leaves, the visible ones, and the one that arrives.
    let lines: Vec<Line> = (0..=rows.0.len() + 1)
        .filter_map(|offset| {
            let slot = offset as f32 - turn;
            let line = (index + offset).checked_sub(1)?;
            let place = rows.place(slot);
            (place.opacity > 0.).then_some(())?;
            Some(Line {
                text: lyrics.text(line)?.to_owned().into(),
                fill: match offset {
                    0 => lyrics.fill(line, std::time::Duration::MAX),
                    1 => lyrics.fill(line, position),
                    _ => lyrics.fill(line, std::time::Duration::ZERO),
                },
                place,
            })
        })
        .collect();
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            for line in &lines {
                paint(line, color, bounds, window, cx);
            }
        },
    )
    .w_full()
    .h(rows.height())
}

fn paint(line: &Line, color: Hsla, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let Place {
        top,
        size,
        opacity,
        lit,
    } = line.place;
    let style = window.text_style();
    let shape = |strength: f32, window: &Window| -> ShapedLine {
        let mut run = style.to_run(line.text.len());
        run.color = color.opacity(strength * opacity);
        window
            .text_system()
            .shape_line(line.text.clone(), px(size), &[run], None)
    };
    let view = bounds.size.width;
    let origin = |scrolled: Pixels| point(bounds.left() - scrolled, bounds.top() + px(top));

    // Each layer is a line and the strip of it that shows.
    let mut layers = Vec::new();
    let origin = if let Some(fill) = line.fill {
        let base = shape(UNSUNG, window);
        let from = base.x_for_index(fill.from);
        let reached = from + (base.x_for_index(fill.to) - from) * fill.fraction;
        let origin = origin(scroll(reached, base.width(), view));
        layers.push((base, bounds.left(), bounds.right()));
        if reached > px(0.) {
            let is_full = fill.fraction >= 1. && fill.to == line.text.len();
            let edge = if is_full { px(0.) } else { px(EDGE) };
            // Half of the edge lies ahead of the singer.
            let solid = origin.x + reached - edge / 2.;
            let step = edge / f32::from(EDGE_STEPS);
            layers.push((shape(1., window), bounds.left(), solid));
            if !is_full {
                layers.extend((0..EDGE_STEPS).map(|index| {
                    let strength = 1. - (f32::from(index) + 0.5) / f32::from(EDGE_STEPS);
                    let left = solid + step * f32::from(index);
                    (shape(strength, window), left, left + step)
                }));
            }
        }
        origin
    } else {
        let strength = UNSUNG + (1. - UNSUNG) * lit;
        layers.push((shape(strength, window), bounds.left(), bounds.right()));
        origin(px(0.))
    };
    let height = px(size * LINE_HEIGHT);
    for (shaped, left, right) in layers {
        let strip = Bounds::from_corners(
            point(left.max(bounds.left()), bounds.top()),
            point(right.min(bounds.right()), bounds.bottom()),
        );
        if strip.size.width <= px(0.) {
            continue;
        }
        window.with_content_mask(Some(ContentMask { bounds: strip }), |window| {
            // Fails when a glyph can't be drawn, which leaves a gap at worst.
            let _ = shaped.paint(origin, height, TextAlign::Left, None, window, cx);
        });
    }
}

/// How far a line moves left to keep the singer in view.
fn scroll(reached: Pixels, line: Pixels, view: Pixels) -> Pixels {
    (reached - view * FOCUS).min(line - view).max(px(0.))
}

/// Starts fast and settles gently.
fn ease(progress: f32) -> f32 {
    1. - (1. - progress).powi(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_lines_that_overflow_scroll() {
        let scroll = |reached, line| scroll(px(reached), px(line), px(100.));
        assert_eq!(scroll(80., 90.), px(0.));
        assert_eq!(scroll(20., 300.), px(0.));
        assert_eq!(scroll(140., 300.), px(100.));
        assert_eq!(scroll(300., 300.), px(200.));
    }

    #[test]
    fn lines_roll_from_row_to_row() {
        let rows = Rows::new(&[14., 10.], 100.);
        let first = rows.place(0.);
        assert_eq!(
            (first.top, first.size, first.opacity, first.lit),
            (0., 14., 1., 1.)
        );
        let second = rows.place(1.);
        assert_eq!((second.size, second.opacity, second.lit), (10., 1., 0.));
        assert!((second.top - 14. * LINE_HEIGHT).abs() < 0.01);
        let between = rows.place(0.5);
        assert!(between.top > first.top && between.top < second.top);
        assert!((rows.place(-1.).opacity).abs() < f32::EPSILON);
        assert!((rows.place(2.).opacity).abs() < f32::EPSILON);
    }

    #[test]
    fn text_shrinks_to_fit_a_thin_taskbar() {
        let rows = Rows::new(&[18., 15.], 30.);
        assert!(rows.height() <= px(30.01));
    }
}
