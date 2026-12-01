//! Core solver for the photobook layout problem using slicing trees and genetic algorithms.
//!
//! This module contains:
//! - `ga_solver`: Generic genetic algorithm implementation
//! - `page_layout_solver`: Single-page layout optimization (tree, fitness)
//! - `book_layout_solver`: Multi-page book layout optimization

pub(crate) mod algorithms;
pub(crate) mod book_layout_solver;
pub(crate) mod conversion;
pub mod cover_solver;
pub(crate) mod data_models;
pub(crate) mod page_layout_solver;
pub(crate) mod prelude;

use crate::models::{BookLayoutSolverConfig, CanvasConfig, LayoutPage, PhotoGroup};
pub use book_layout_solver::SolverError;
pub use cover_solver::CoverSolverError;
use prelude::*;

/// Solver mode, carrying any variant-specific configuration.
#[derive(Debug, Clone, Copy)]
pub enum RequestType<'a> {
    /// Single-page layout optimization; no grouping or multi-page logic applied.
    SinglePage,
    /// Multi-page book layout optimization with grouping and page assignment.
    MultiPage { config: &'a BookLayoutSolverConfig },
}

/// Request containing all data for running the solver.
#[derive(Debug)]
pub struct Request<'a, C: CanvasConfig> {
    /// Type of optimization to perform.
    pub request_type: RequestType<'a>,
    /// Photo groups (for both single and multi-page requests).
    pub groups: &'a [PhotoGroup],
    /// Page layout solver configuration.
    pub page_layout_config: &'a PageLayoutSolverConfig,
    /// Canvas configuration (page size, margins, bleed, gap).
    pub canvas_config: &'a C,
}

/// The main entry point for running the photobook layout solver.
///
/// The returned slots are centered on the canvas but not zoomed into the bleed:
/// the bleed of a page edge depends on the page's final position in the book
/// (spine edge, see `EdgeBleed::for_page`), which the solver does not know.
pub fn run_solver<C: CanvasConfig>(request: &Request<C>) -> Result<Vec<LayoutPage>, SolverError> {
    if request.groups.is_empty() {
        return Ok(vec![]);
    }

    let photos = conversion::photos_from_groups(request.groups);
    let canvas = Canvas::from_canvas_config(request.canvas_config);

    match request.request_type {
        RequestType::SinglePage => run_single_page(&photos, &canvas, request),
        RequestType::MultiPage { config } => run_multi_page(&photos, &canvas, request, config),
    }
}

fn run_single_page<C: CanvasConfig>(
    photos: &[Photo],
    canvas: &Canvas,
    request: &Request<C>,
) -> Result<Vec<LayoutPage>, SolverError> {
    let result = page_layout_solver::solve_page_layout(photos, canvas, request.page_layout_config);
    let layout_page = conversion::to_layout_page(&result.layout, photos);
    Ok(vec![layout_page])
}

fn run_multi_page<C: CanvasConfig>(
    photos: &[Photo],
    canvas: &Canvas,
    request: &Request<C>,
    config: &BookLayoutSolverConfig,
) -> Result<Vec<LayoutPage>, SolverError> {
    let book_layout =
        book_layout_solver::solve_book_layout(photos, config, canvas, request.page_layout_config)?;

    let mut curr_idx = 0;
    let layout_pages: Vec<LayoutPage> = book_layout
        .pages
        .iter()
        .map(|page| {
            let layout_page = conversion::to_layout_page(
                page,
                &photos[curr_idx..curr_idx + page.placements.len()],
            );
            curr_idx += page.placements.len();
            layout_page
        })
        .collect();

    check_validity(photos, request, curr_idx, &layout_pages);

    Ok(layout_pages)
}

fn check_validity<C: CanvasConfig>(
    photos: &[Photo],
    request: &Request<'_, C>,
    curr_idx: usize,
    layout_pages: &[LayoutPage],
) {
    assert!(
        curr_idx == photos.len(),
        "All photos should be assigned to pages. RequestType: {:?}\nPhotos:\n{}\nPages:\n{}",
        request.request_type,
        photos
            .iter()
            .map(|p| format!("{:?}", p))
            .collect::<Vec<_>>()
            .join("\n"),
        layout_pages
            .iter()
            .map(|p| format!("{:?}", p))
            .collect::<Vec<_>>()
            .join("\n")
    );
}
