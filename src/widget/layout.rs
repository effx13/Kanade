//! Decides which items fit into the space the taskbar leaves.

use crate::settings::Item;

pub const GAP: f32 = 4.;
pub const PADDING: f32 = 6.;
pub const BUTTON: f32 = 28.;
pub const TIME: f32 = 76.;
/// Below this a title is only an ellipsis.
const MIN_TEXT: f32 = 64.;

/// What goes first when space runs out.
const DROP_ORDER: [Item; 6] = [
    Item::Time,
    Item::Repeat,
    Item::Shuffle,
    Item::Text,
    Item::Previous,
    Item::Next,
];

/// Drops the least important items until the rest fits `width`.
pub fn fit(items: impl Iterator<Item = Item>, width: f32, artwork: f32) -> Vec<Item> {
    let mut items: Vec<Item> = items.collect();
    for candidate in DROP_ORDER {
        if needed_width(&items, artwork) <= width {
            break;
        }
        items.retain(|item| *item != candidate);
    }
    items
}

fn needed_width(items: &[Item], artwork: f32) -> f32 {
    let content: f32 = items
        .iter()
        .map(|item| match item {
            Item::Artwork => artwork,
            Item::Text => MIN_TEXT,
            Item::Time => TIME,
            _ => BUTTON,
        })
        .sum();
    content + GAP * items.len().saturating_sub(1) as f32 + PADDING * 2.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_fits_a_wide_widget() {
        assert_eq!(fit(Item::ALL.into_iter(), 400., 34.), Item::ALL);
    }

    #[test]
    fn narrow_widgets_keep_the_essentials() {
        let items = fit(Item::ALL.into_iter(), 240., 34.);
        assert!(!items.contains(&Item::Time));
        assert!(items.contains(&Item::Text));
        assert_eq!(
            fit(Item::ALL.into_iter(), 90., 34.),
            [Item::Artwork, Item::PlayPause]
        );
    }

    #[test]
    fn the_chosen_order_is_kept() {
        let chosen = [Item::Next, Item::PlayPause, Item::Artwork];
        assert_eq!(fit(chosen.into_iter(), 300., 34.), chosen);
    }
}
