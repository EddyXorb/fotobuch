//! Layout builders: translate a `BuildPlan` scope into solver-engine calls.
//!
//! This is the abstraction layer below `plan.rs`. The solver engines it drives
//! live in the child modules below and turn a set of photos into laid-out pages:
//! `single_page` and `multi_page` are the GA engines, `cover_page` the
//! deterministic cover engine. They are private to this layer.

mod cover_page;
mod multi_page;
mod single_page;

use self::multi_page::solve_multipage;
use self::single_page::solve_single_page;
use super::errors::BuildError;
use crate::models::{
    BookConfig, EdgeBleed, LayoutPage, PageMode, build_photo_index, collect_photos_as_groups,
};
use crate::solver::conversion::zoom_page_to_bleed;
use crate::state_manager::{ReadOnlyState, WriteLayoutState};
use anyhow::Result;
use tracing::warn;

pub(super) fn resolve_full_book_layout(wls: &mut WriteLayoutState<'_>) -> Result<Vec<usize>> {
    let layout_len = wls.layout().len();
    if layout_len > 0 && wls.config().book.cover.active {
        let effective_start = skip_cover_if_needed(true, 0, layout_len - 1)?;
        let groups = collect_photos_as_groups(wls.state(), effective_start, layout_len);
        return solve_multipage(wls, &groups, Some((effective_start, layout_len)), None);
    }
    let groups = wls.photos().to_vec();
    solve_multipage(wls, &groups, None, None)
}

pub(super) fn resolve_outdated_pages_layout(
    wls: &mut WriteLayoutState<'_>,
    pages: &[usize],
) -> Result<Vec<usize>> {
    let photo_index = build_photo_index(wls.photos());
    for &idx in pages {
        if wls.layout()[idx].mode != PageMode::Manual {
            solve_single_page(wls, idx, &photo_index)?;
        }
    }
    Ok(pages.to_vec())
}

pub(super) fn resolve_page_layout(
    wls: &mut WriteLayoutState<'_>,
    idx: usize,
) -> Result<Vec<usize>> {
    if wls.layout().is_empty() {
        return Err(BuildError::NoLayout.into());
    }
    if idx >= wls.layout().len() {
        anyhow::bail!(
            "Invalid page index {} (layout has {} pages, indices 0..{})",
            idx,
            wls.layout().len(),
            wls.layout().len().saturating_sub(1),
        );
    }
    if wls.layout()[idx].mode == PageMode::Manual {
        return Err(BuildError::PageIsManual { idx }.into());
    }
    let photo_index = build_photo_index(wls.photos());
    solve_single_page(wls, idx, &photo_index)?;
    Ok(vec![idx])
}

pub(super) fn resolve_page_range_layout(
    wls: &mut WriteLayoutState<'_>,
    start: usize,
    end: usize,
    flex: usize,
) -> Result<Vec<usize>> {
    if wls.layout().is_empty() {
        return Err(BuildError::NoLayout.into());
    }
    if start > end || end >= wls.layout().len() {
        anyhow::bail!(
            "Invalid page range {}-{} (layout has {} pages, indices 0..{})",
            start,
            end,
            wls.layout().len(),
            wls.layout().len().saturating_sub(1),
        );
    }
    let effective_start = skip_cover_if_needed(wls.config().book.cover.active, start, end)?;
    let solver_config = wls.config().book_layout_solver.clone();
    let groups = collect_photos_as_groups(wls.state(), effective_start, end + 1);
    let n = end - effective_start + 1;
    let custom_config = crate::models::BookLayoutSolverConfig {
        page_min: n.saturating_sub(flex).max(1),
        page_max: n + flex,
        page_target: n,
        ..solver_config
    };
    let old_len = wls.layout().len();
    let mut affected = solve_multipage(
        wls,
        &groups,
        Some((effective_start, end + 1)),
        Some(custom_config),
    )?;
    affected.extend(resolve_pages_moved_to_other_bleed(wls, end + 1, old_len)?);
    Ok(affected)
}

/// Re-solves the pages after a range rebuild that changed the page count and moved
/// them to a position with a different edge bleed: their slots are zoomed to the
/// bleed of the old position. `old_after` is the old index of the first page after
/// the range.
fn resolve_pages_moved_to_other_bleed(
    wls: &mut WriteLayoutState<'_>,
    old_after: usize,
    old_len: usize,
) -> Result<Vec<usize>> {
    let moved = pages_moved_to_other_bleed(&wls.config().book, wls.layout(), old_after, old_len);
    if moved.is_empty() {
        return Ok(moved);
    }
    let photo_index = build_photo_index(wls.photos());
    for &idx in &moved {
        solve_single_page(wls, idx, &photo_index)?;
    }
    Ok(moved)
}

/// New indices of the auto pages after a replaced range whose edge bleed differs
/// from the one at their old index. Manual pages keep their slots, with a warning.
fn pages_moved_to_other_bleed(
    book: &BookConfig,
    layout: &[LayoutPage],
    old_after: usize,
    old_len: usize,
) -> Vec<usize> {
    let trailing = old_len - old_after;
    let new_after = layout.len() - trailing;
    (0..trailing)
        .map(|k| (old_after + k, new_after + k))
        .filter(|&(old_idx, new_idx)| {
            EdgeBleed::for_page(book, old_idx) != EdgeBleed::for_page(book, new_idx)
        })
        .filter_map(|(_, new_idx)| {
            if layout[new_idx].mode == PageMode::Manual {
                warn!("manual page {new_idx} keeps the bleed of its previous position");
                return None;
            }
            Some(new_idx)
        })
        .collect()
}

/// If cover is active and `start` is 0, skips the cover and returns effective start = 1.
/// Emits a warning. Returns `Err` if the resulting range would be empty.
pub(super) fn skip_cover_if_needed(has_cover: bool, start: usize, end: usize) -> Result<usize> {
    if !has_cover || start != 0 {
        return Ok(start);
    }
    warn!("cover page (index 0) is excluded from this rebuild");
    if end == 0 {
        return Err(BuildError::CoverExcluded.into());
    }
    Ok(1)
}

/// Zooms freshly solved pages into the bleed of their final layout position.
///
/// `first_idx` is the 0-based layout index of `pages[0]`. Manual pages keep their
/// slots; the cover is skipped because it is placed by the cover solver or
/// re-solved with the cover bleed in [`cover_page::update_cover_page`].
fn zoom_solved_pages_to_bleed(pages: &mut [LayoutPage], first_idx: usize, book: &BookConfig) {
    for (i, page) in pages.iter_mut().enumerate() {
        let idx = first_idx + i;
        if page.mode == PageMode::Manual || (book.cover.active && idx == 0) {
            continue;
        }
        zoom_page_to_bleed(page, book, &EdgeBleed::for_page(book, idx));
    }
}

// ── tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{PageArrangement, Slot};
    use approx::assert_relative_eq;

    /// Book with 200 × 100 mm pages, 3 mm bleed outside and none at the spine.
    fn inside_bleed_book(arrangement: PageArrangement) -> BookConfig {
        BookConfig {
            page_width_mm: 200.0,
            page_height_mm: 100.0,
            bleed_mm: 3.0,
            bleed_inside_mm: Some(0.0),
            page_arrangement: arrangement,
            margin_mm: 0.0,
            bleed_threshold_mm: 3.0,
            ..BookConfig::default()
        }
    }

    /// Solver output: one photo centered, 2 mm from the left and right trim edge.
    fn solved_page(mode: PageMode) -> LayoutPage {
        LayoutPage {
            photos: vec!["p".to_string()],
            slots: vec![Slot {
                x_mm: 2.0,
                y_mm: 20.0,
                width_mm: 196.0,
                height_mm: 60.0,
            }],
            mode,
        }
    }

    fn left_right(page: &LayoutPage) -> (f64, f64) {
        let s = &page.slots[0];
        (s.x_mm, s.x_mm + s.width_mm)
    }

    #[test]
    fn zoom_solved_pages_puts_spine_edge_on_trim_line() {
        let book = inside_bleed_book(PageArrangement::SingleFirstRight);
        let mut pages = vec![solved_page(PageMode::Auto), solved_page(PageMode::Auto)];
        zoom_solved_pages_to_bleed(&mut pages, 0, &book);

        // Page 0: right-hand, spine left. Page 1: left-hand, spine right.
        let (l0, r0) = left_right(&pages[0]);
        assert_relative_eq!(l0, 0.0, epsilon = 1e-9);
        assert_relative_eq!(r0, 203.0, epsilon = 1e-9);
        let (l1, r1) = left_right(&pages[1]);
        assert_relative_eq!(l1, -3.0, epsilon = 1e-9);
        assert_relative_eq!(r1, 200.0, epsilon = 1e-9);
    }

    #[test]
    fn zoom_solved_pages_uses_final_layout_index() {
        let book = inside_bleed_book(PageArrangement::SingleFirstRight);
        let mut pages = vec![solved_page(PageMode::Auto)];
        // Placed at layout index 3: a left-hand page.
        zoom_solved_pages_to_bleed(&mut pages, 3, &book);
        let (l, r) = left_right(&pages[0]);
        assert_relative_eq!(l, -3.0, epsilon = 1e-9);
        assert_relative_eq!(r, 200.0, epsilon = 1e-9);
    }

    #[test]
    fn zoom_solved_pages_spread_stays_symmetric() {
        let book = inside_bleed_book(PageArrangement::Spread);
        let mut pages = vec![solved_page(PageMode::Auto), solved_page(PageMode::Auto)];
        zoom_solved_pages_to_bleed(&mut pages, 0, &book);
        for page in &pages {
            let (l, r) = left_right(page);
            assert_relative_eq!(l, -3.0, epsilon = 1e-9);
            assert_relative_eq!(r, 203.0, epsilon = 1e-9);
        }
    }

    #[test]
    fn zoom_solved_pages_skips_manual_pages_and_cover() {
        let mut book = inside_bleed_book(PageArrangement::SingleFirstRight);
        book.cover.active = true;
        let mut pages = vec![solved_page(PageMode::Auto), solved_page(PageMode::Manual)];
        zoom_solved_pages_to_bleed(&mut pages, 0, &book);
        assert_eq!(pages[0].slots, solved_page(PageMode::Auto).slots);
        assert_eq!(pages[1].slots, solved_page(PageMode::Manual).slots);
    }

    #[test]
    fn moved_pages_with_other_bleed_are_resolved_after_count_change() {
        let book = inside_bleed_book(PageArrangement::SingleFirstRight);
        // Range 0..2 replaced by 3 pages: old pages 2, 3 are now at 3, 4.
        let layout = vec![solved_page(PageMode::Auto); 5];
        assert_eq!(pages_moved_to_other_bleed(&book, &layout, 2, 4), [3, 4]);
    }

    #[test]
    fn moved_pages_with_same_bleed_are_kept() {
        let book = inside_bleed_book(PageArrangement::SingleFirstRight);
        // Range 0..2 replaced by 4 pages: an even shift keeps every side.
        let layout = vec![solved_page(PageMode::Auto); 6];
        assert!(pages_moved_to_other_bleed(&book, &layout, 2, 4).is_empty());
        // Same page count: nothing moves.
        assert!(pages_moved_to_other_bleed(&book, &layout[..4], 2, 4).is_empty());
    }

    #[test]
    fn moved_pages_keep_manual_and_symmetric_pages() {
        let book = inside_bleed_book(PageArrangement::SingleFirstRight);
        let mut layout = vec![solved_page(PageMode::Auto); 4];
        layout[2].mode = PageMode::Manual;
        // Range 0..2 replaced by 1 page: old pages 2, 3 are now at 1, 2.
        assert_eq!(pages_moved_to_other_bleed(&book, &layout[..3], 2, 4), [1]);
        let spread = inside_bleed_book(PageArrangement::Spread);
        assert!(pages_moved_to_other_bleed(&spread, &layout[..3], 2, 4).is_empty());
    }

    #[test]
    fn skip_cover_no_cover_returns_start_unchanged() {
        assert_eq!(skip_cover_if_needed(false, 0, 3).unwrap(), 0);
        assert_eq!(skip_cover_if_needed(false, 2, 5).unwrap(), 2);
    }

    #[test]
    fn skip_cover_has_cover_nonzero_start_unchanged() {
        assert_eq!(skip_cover_if_needed(true, 2, 5).unwrap(), 2);
    }

    #[test]
    fn skip_cover_has_cover_start_zero_returns_one() {
        assert_eq!(skip_cover_if_needed(true, 0, 3).unwrap(), 1);
    }

    #[test]
    fn skip_cover_range_zero_zero_is_cover_excluded_error() {
        let err = skip_cover_if_needed(true, 0, 0).unwrap_err();
        assert!(err.downcast_ref::<BuildError>().is_some());
        assert!(!err.to_string().contains("fotobuch"));
    }

    #[test]
    fn build_error_messages_contain_no_cli_commands() {
        let cases: &[BuildError] = &[
            BuildError::NoLayout,
            BuildError::LayoutDirty { pages: vec![1, 2] },
            BuildError::PageIsManual { idx: 3 },
            BuildError::CoverExcluded,
        ];
        for err in cases {
            assert!(
                !err.to_string().contains("fotobuch"),
                "BuildError::{err:?} contains CLI command name"
            );
        }
    }
}
