//! Left/right position of book pages.

use crate::models::PageArrangement;

/// Whether a page lies on the left or on the right when the book is open.
/// The inside (spine) edge is left on right-hand pages and right on left-hand pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PagePosition {
    Left,
    Right,
}

impl PagePosition {
    /// Position of the page with 0-based layout index `page_idx`.
    ///
    /// `None` for the cover and for every page of a [`PageArrangement::Spread`].
    pub fn for_page(
        page_idx: usize,
        has_cover: bool,
        arrangement: PageArrangement,
    ) -> Option<Self> {
        let first = match arrangement {
            PageArrangement::SingleFirstLeft => Self::Left,
            PageArrangement::SingleFirstRight => Self::Right,
            PageArrangement::Spread => return None,
        };
        let inner_idx = match (has_cover, page_idx) {
            (true, 0) => return None,
            (true, i) => i - 1,
            (false, i) => i,
        };
        Some(if inner_idx.is_multiple_of(2) {
            first
        } else {
            first.opposite()
        })
    }

    /// The other position.
    pub fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PageArrangement::{SingleFirstLeft, SingleFirstRight, Spread};
    use PagePosition::{Left, Right};

    fn positions(
        n: usize,
        has_cover: bool,
        arrangement: PageArrangement,
    ) -> Vec<Option<PagePosition>> {
        (0..n)
            .map(|i| PagePosition::for_page(i, has_cover, arrangement))
            .collect()
    }

    #[test]
    fn single_first_right_alternates_from_right() {
        assert_eq!(
            positions(3, false, SingleFirstRight),
            [Some(Right), Some(Left), Some(Right)]
        );
        assert_eq!(
            positions(4, true, SingleFirstRight),
            [None, Some(Right), Some(Left), Some(Right)]
        );
    }

    #[test]
    fn single_first_left_alternates_from_left() {
        assert_eq!(
            positions(3, false, SingleFirstLeft),
            [Some(Left), Some(Right), Some(Left)]
        );
        assert_eq!(
            positions(3, true, SingleFirstLeft),
            [None, Some(Left), Some(Right)]
        );
    }

    #[test]
    fn spread_has_no_position() {
        assert_eq!(positions(3, false, Spread), [None, None, None]);
        assert_eq!(positions(3, true, Spread), [None, None, None]);
    }
}
