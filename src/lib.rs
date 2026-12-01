//! Photobook Layout Solver
//!
//! Optimizes photo layouts for photobooks using genetic algorithms and mixed integer programming.
//!
//! ## Overview
//!
//! This library provides two optimization modes:
//!
//! * **Single-Page Optimization**: Uses a genetic algorithm with slicing trees to find optimal
//!   photo arrangements on a single page. Optimizes for size distribution, coverage, balance,
//!   and reading order.
//!
//! * **Multi-Page Optimization**: Uses an exact dynamic program (DP) to assign photos to pages
//!   while respecting grouping constraints, followed by local search refinement. Each page is then
//!   individually optimized using the genetic algorithm approach.
//!
//! ## Example
//!
//! ```rust,no_run
//! use fotobuch::solver::{run_solver, Request, RequestType};
//! use fotobuch::models::*;
//!
//! // Define book configuration
//! let book_config = BookConfig {
//!     title: "My Photobook".to_string(),
//!     page_width_mm: 297.0,
//!     page_height_mm: 210.0,
//!     bleed_mm: 3.0,
//!     bleed_inside_mm: None,
//!     page_arrangement: PageArrangement::SingleFirstRight,
//!     margin_mm: 10.0,
//!     gap_mm: 5.0,
//!     bleed_threshold_mm: 3.0,
//!     dpi: 300.0,
//!     cover: CoverConfig::default(),
//!     appendix: AppendixConfig::default(),
//! };
//!
//! // Define solver parameters (use defaults for simplicity)
//! let solver_config = BookLayoutSolverConfig::default();
//!
//! // Define page layout configuration
//! let page_layout_config = PageLayoutSolverConfig::default();
//!
//! // Load photo groups (from directory or other source)
//! let photo_groups: Vec<PhotoGroup> = vec![/* ... */];
//!
//! // Create request
//! let request = Request {
//!     request_type: RequestType::MultiPage { config: &solver_config },
//!     groups: &photo_groups,
//!     page_layout_config: &page_layout_config,
//!     canvas_config: &book_config,
//! };
//!
//! // Run solver
//! let layout_pages = run_solver(&request)
//!     .expect("Solver failed");
//!
//! // Process results
//! for (i, page) in layout_pages.iter().enumerate() {
//!     println!("Page {}: {} photos", i, page.photos.len());
//! }
//! ```
//!
//! ## Algorithms
//!
//! ### Genetic Algorithm (Page Layout)
//!
//! The single-page layout uses a slicing tree representation evolved through genetic operators:
//! * **Crossover**: Exchanges subtrees between parent layouts
//! * **Mutation**: Randomly modifies tree structure (swap, rotate, change cut type)
//! * **Affine Solver**: Computes exact photo dimensions using O(N) dynamic programming
//!
//! Fitness combines multiple objectives: size distribution quality, page coverage,
//! barycenter position, and reading order coherence.
//!
//! ### Dynamic Programming (Page Assignment)
//!
//! The multi-page optimization first uses an exact DP to assign photos to pages:
//! * Respects photo group constraints (photos in same group stay together)
//! * Ensures page capacity constraints (min/max photos per page)
//! * Minimizes coverage deviation across pages
//! * Balances total aspect ratios per page
//!
//! The DP solution is then refined using local search with moves like page swaps
//! and photo transfers, with each candidate evaluated using the GA-based page solver.
//!

pub mod app_settings;
pub mod cache;
pub mod commands;
pub mod git;
pub mod input;
pub mod models;
pub mod output;
pub mod solver;
pub mod state_manager;
pub mod undo_stack;
pub mod vault;

// Re-export core API types for convenience
pub use models::{FitnessWeights, PageLayoutSolverConfig};
pub use solver::run_solver;
