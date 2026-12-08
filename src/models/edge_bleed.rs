//! Bleed per edge of a page.

use crate::models::{BookConfig, PagePosition};

/// Bleed per edge of one page in mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeBleed {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

impl EdgeBleed {
    /// Same bleed on all four edges.
    pub fn uniform(mm: f64) -> Self {
        Self {
            left: mm,
            right: mm,
            top: mm,
            bottom: mm,
        }
    }

    /// Bleed of the page with layout index `page_idx`: the cover uses its own bleed,
    /// inner pages get `bleed_inside_mm` on the spine edge (see [`PagePosition`]).
    pub fn for_page(book: &BookConfig, page_idx: usize) -> Self {
        let has_cover = book.cover.active;
        if has_cover && page_idx == 0 {
            return Self::uniform(book.cover.bleed_mm);
        }
        let outside = book.bleed_mm;
        let inside = book.bleed_inside_mm.unwrap_or(outside);
        let (left, right) = match PagePosition::for_page(page_idx, has_cover, book.page_arrangement)
        {
            Some(PagePosition::Right) => (inside, outside),
            Some(PagePosition::Left) => (outside, inside),
            None => (outside, outside),
        };
        Self {
            left,
            right,
            top: outside,
            bottom: outside,
        }
    }

    /// Largest bleed of any inner page edge: the target of bleed scaling for
    /// every inner page, whatever its side, so moving a page keeps its layout.
    pub fn max_inner_mm(book: &BookConfig) -> f64 {
        let e = Self::for_page(book, usize::from(book.cover.active));
        e.left.max(e.right).max(e.top).max(e.bottom)
    }

    /// `true` if left and right bleed are equal.
    pub fn is_symmetric(&self) -> bool {
        self.left == self.right
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::PageArrangement::{self, SingleFirstLeft, SingleFirstRight, Spread};

    fn book(bleed_inside_mm: Option<f64>, arrangement: PageArrangement) -> BookConfig {
        BookConfig {
            bleed_mm: 3.0,
            bleed_inside_mm,
            page_arrangement: arrangement,
            ..BookConfig::default()
        }
    }

    #[test]
    fn edge_bleed_puts_inside_bleed_on_spine_edge() {
        let b = book(Some(0.0), SingleFirstRight);
        // Page 0 is right-hand (spine left), page 1 left-hand (spine right).
        assert_eq!(
            EdgeBleed::for_page(&b, 0),
            EdgeBleed {
                left: 0.0,
                right: 3.0,
                top: 3.0,
                bottom: 3.0
            }
        );
        assert_eq!(
            EdgeBleed::for_page(&b, 1),
            EdgeBleed {
                left: 3.0,
                right: 0.0,
                top: 3.0,
                bottom: 3.0
            }
        );
    }

    #[test]
    fn edge_bleed_without_bleed_inside_is_uniform() {
        let b = book(None, SingleFirstRight);
        assert_eq!(EdgeBleed::for_page(&b, 0), EdgeBleed::uniform(3.0));
        assert_eq!(EdgeBleed::for_page(&b, 1), EdgeBleed::uniform(3.0));
    }

    #[test]
    fn edge_bleed_ignores_bleed_inside_for_spread() {
        let b = book(Some(0.0), Spread);
        assert_eq!(EdgeBleed::for_page(&b, 0), EdgeBleed::uniform(3.0));
        assert_eq!(EdgeBleed::for_page(&b, 1), EdgeBleed::uniform(3.0));
    }

    #[test]
    fn edge_bleed_uses_cover_bleed_on_cover() {
        let mut b = book(Some(0.0), SingleFirstRight);
        b.cover.active = true;
        b.cover.bleed_mm = 5.0;
        assert_eq!(EdgeBleed::for_page(&b, 0), EdgeBleed::uniform(5.0));
        assert_eq!(EdgeBleed::for_page(&b, 1).left, 0.0);
    }

    #[test]
    fn max_inner_bleed_is_larger_of_outside_and_inside() {
        assert_eq!(EdgeBleed::max_inner_mm(&book(None, SingleFirstRight)), 3.0);
        assert_eq!(
            EdgeBleed::max_inner_mm(&book(Some(0.0), SingleFirstLeft)),
            3.0
        );
        assert_eq!(
            EdgeBleed::max_inner_mm(&book(Some(5.0), SingleFirstRight)),
            5.0
        );
        assert_eq!(EdgeBleed::max_inner_mm(&book(Some(5.0), Spread)), 3.0);
    }

    #[test]
    fn max_inner_bleed_ignores_cover_bleed() {
        let mut b = book(Some(5.0), SingleFirstRight);
        b.cover.active = true;
        b.cover.bleed_mm = 10.0;
        assert_eq!(EdgeBleed::max_inner_mm(&b), 5.0);
    }

    #[test]
    fn edge_bleed_symmetry() {
        assert!(EdgeBleed::uniform(3.0).is_symmetric());
        let b = book(Some(0.0), SingleFirstRight);
        assert!(!EdgeBleed::for_page(&b, 0).is_symmetric());
    }
}
