//! Per-page bleed of the output PDF.

use crate::models::{BookConfig, EdgeBleed};

/// Bleed of every PDF page, used to place the TrimBox inside the MediaBox.
/// Per-page values come from [`EdgeBleed::for_page`]; pages after the layout
/// (e.g. the appendix) continue the left/right alternation.
#[derive(Debug, Clone)]
pub struct BleedSpec {
    book: BookConfig,
}

impl BleedSpec {
    /// Builds the spec from the book configuration.
    pub fn from_book(book: &BookConfig) -> Self {
        Self { book: book.clone() }
    }

    /// The book configuration the spec was built from.
    pub(super) fn book(&self) -> &BookConfig {
        &self.book
    }

    /// Bleed per edge of the PDF page with 0-based index `pdf_page`.
    pub(super) fn edges(&self, pdf_page: usize) -> EdgeBleed {
        EdgeBleed::for_page(&self.book, pdf_page)
    }

    /// Spec with the same bleed on every edge of every page.
    #[cfg(test)]
    pub(super) fn uniform_for_test(bleed_mm: f64) -> Self {
        Self::from_book(&BookConfig {
            bleed_mm,
            ..BookConfig::default()
        })
    }
}
