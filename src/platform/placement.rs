//! Picks the stretch of taskbar the widget occupies. Pure geometry along the
//! taskbar's long axis, in physical pixels.

use crate::settings::Side;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Span {
    pub start: i32,
    pub end: i32,
}

impl Span {
    pub fn new(start: i32, end: i32) -> Self {
        Self { start, end }
    }

    pub fn len(self) -> i32 {
        self.end - self.start
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Request {
    pub side: Side,
    pub width: i32,
    pub min_width: i32,
    /// Extra distance from the docked end.
    pub offset: i32,
    /// Clearance kept on both ends.
    pub margin: i32,
}

/// Docks to the free stretch nearest `side` that can hold `min_width`, and
/// shrinks the widget to fit it. `None` means the taskbar is full.
pub fn place(bar: Span, obstacles: &[Span], request: Request) -> Option<Span> {
    let mut gaps = free_spans(bar, obstacles)
        .into_iter()
        .map(|gap| Span::new(gap.start + request.margin, gap.end - request.margin))
        .filter(|gap| gap.len() >= request.min_width);
    let gap = match request.side {
        Side::Left => gaps.next(),
        Side::Right => gaps.next_back(),
    }?;
    let width = request.width.min(gap.len());
    let offset = request.offset.min(gap.len() - width);
    Some(match request.side {
        Side::Left => Span::new(gap.start + offset, gap.start + offset + width),
        Side::Right => Span::new(gap.end - offset - width, gap.end - offset),
    })
}

fn free_spans(bar: Span, obstacles: &[Span]) -> Vec<Span> {
    let mut obstacles = obstacles.to_vec();
    obstacles.sort_unstable();
    let mut free = Vec::with_capacity(obstacles.len() + 1);
    let mut cursor = bar.start;
    for obstacle in obstacles {
        if obstacle.start > cursor {
            free.push(Span::new(cursor, obstacle.start.min(bar.end)));
        }
        cursor = cursor.max(obstacle.end);
    }
    if cursor < bar.end {
        free.push(Span::new(cursor, bar.end));
    }
    free
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAR: Span = Span {
        start: 0,
        end: 2560,
    };
    const TRAY: Span = Span {
        start: 2234,
        end: 2560,
    };

    fn request(side: Side) -> Request {
        Request {
            side,
            width: 340,
            min_width: 140,
            offset: 0,
            margin: 4,
        }
    }

    #[test]
    fn docks_beside_the_tray_and_the_left_edge() {
        let buttons = Span::new(1000, 1500);
        assert_eq!(
            place(BAR, &[TRAY, buttons], request(Side::Right)),
            Some(Span::new(1890, 2230))
        );
        assert_eq!(
            place(BAR, &[TRAY, buttons], request(Side::Left)),
            Some(Span::new(4, 344))
        );
    }

    #[test]
    fn shrinks_when_buttons_come_close() {
        assert_eq!(
            place(BAR, &[TRAY, Span::new(100, 2000)], request(Side::Right)),
            Some(Span::new(2004, 2230))
        );
    }

    #[test]
    fn moves_past_another_widget_beside_the_tray() {
        let other = Span::new(2100, 2230);
        assert_eq!(
            place(BAR, &[TRAY, other], request(Side::Right)),
            Some(Span::new(1756, 2096))
        );
    }

    #[test]
    fn offset_never_pushes_the_widget_into_buttons() {
        let far = Request {
            offset: 5000,
            ..request(Side::Right)
        };
        assert_eq!(
            place(BAR, &[TRAY, Span::new(0, 1500)], far),
            Some(Span::new(1504, 1844))
        );
    }

    #[test]
    fn full_taskbar_has_no_place() {
        assert_eq!(
            place(BAR, &[TRAY, Span::new(50, 2200)], request(Side::Right)),
            None
        );
    }

    #[test]
    fn overlapping_and_outside_obstacles_are_tolerated() {
        let obstacles = [
            Span::new(-50, 100),
            Span::new(50, 80),
            Span::new(2000, 3000),
            Span::new(2100, 2200),
        ];
        assert_eq!(
            place(BAR, &obstacles, request(Side::Left)),
            Some(Span::new(104, 444))
        );
    }
}
