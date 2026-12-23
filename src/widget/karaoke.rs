//! A line of lyrics that fills up as it is sung.

use gpui_kit::{
    App, Bounds, ContentMask, Hsla, IntoElement, Pixels, ShapedLine, SharedString, Styled as _,
    TextAlign, Window, canvas, point, px,
};

use crate::lyrics::Fill;

/// Width of the soft edge between sung and unsung text.
const EDGE: f32 = 10.;
const EDGE_STEPS: u8 = 5;
/// Where the singer stays in a line too long to fit.
const FOCUS: f32 = 0.4;

/// Inherits the font from its parent. `sung` is painted over `unsung`.
pub fn line(text: SharedString, fill: Fill, sung: Hsla, unsung: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| paint(&text, fill, sung, unsung, bounds, window, cx),
    )
    .size_full()
}

fn paint(
    text: &SharedString,
    fill: Fill,
    sung: Hsla,
    unsung: Hsla,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let style = window.text_style();
    let font_size = style.font_size.to_pixels(window.rem_size());
    let shape = |color: Hsla, window: &Window| -> ShapedLine {
        let mut run = style.to_run(text.len());
        run.color = color;
        window
            .text_system()
            .shape_line(text.clone(), font_size, &[run], None)
    };
    let base = shape(unsung, window);
    let from = base.x_for_index(fill.from);
    let reached = from + (base.x_for_index(fill.to) - from) * fill.fraction;
    let scrolled = scroll(reached, base.width(), bounds.size.width);
    let origin = point(bounds.left() - scrolled, bounds.top());
    let is_full = fill.fraction >= 1. && fill.to == text.len();
    let edge = if is_full { px(0.) } else { px(EDGE) };
    // Half of the edge lies ahead of the singer.
    let solid = origin.x + reached - edge / 2.;
    let step = edge / f32::from(EDGE_STEPS);

    // Each layer is a line and the strip of it that shows.
    let mut layers = vec![(base, bounds.left(), bounds.right())];
    if reached > px(0.) {
        layers.push((shape(sung, window), bounds.left(), solid));
        if !is_full {
            layers.extend((0..EDGE_STEPS).map(|index| {
                let strength = 1. - (f32::from(index) + 0.5) / f32::from(EDGE_STEPS);
                let left = solid + step * f32::from(index);
                (shape(sung.opacity(strength), window), left, left + step)
            }));
        }
    }
    for (line, left, right) in layers {
        let strip = Bounds::from_corners(
            point(left.max(bounds.left()), bounds.top()),
            point(right.min(bounds.right()), bounds.bottom()),
        );
        if strip.size.width <= px(0.) {
            continue;
        }
        window.with_content_mask(Some(ContentMask { bounds: strip }), |window| {
            // Fails when a glyph can't be drawn, which leaves a gap at worst.
            let _ = line.paint(
                origin,
                bounds.size.height,
                TextAlign::Left,
                None,
                window,
                cx,
            );
        });
    }
}

/// How far a line moves left to keep the singer in view.
fn scroll(reached: Pixels, line: Pixels, view: Pixels) -> Pixels {
    (reached - view * FOCUS).min(line - view).max(px(0.))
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
}
