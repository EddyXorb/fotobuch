//! Domain models for the photobook layout solver.
//!
//! This module contains all data structures used throughout the application:
//! - **Configuration**: Canvas, FitnessWeights, PageArrangement, PageLayoutSolverConfig, IslandConfig
//! - **Photos**: Photo, PhotoInfo, ScannedPhoto, PhotoGroup
//! - **Layout**: PhotoPlacement, SolverPageLayout, BookLayout
//! - **Request**: SolverRequest
mod config;
mod cover;
mod edge_bleed;
mod layout;
mod page_position;
mod photos;
mod state;
mod state_io;

/// Returns `width / height`. Single source of truth for all aspect-ratio calculations.
pub fn aspect_ratio(width: f64, height: f64) -> f64 {
    width / height
}

pub use config::{
    AppendixConfig, BookConfig, BookLayoutSolverConfig, CanvasConfig, CoverConfig, CoverMode,
    FitnessWeights, PageArrangement, PageLayoutSolverConfig, PreviewConfig, ProjectConfig,
    SpineConfig, ValidationError, validate_book_layout_solver_config,
};
pub use cover::CoverGeometry;
pub use edge_bleed::EdgeBleed;
pub use layout::{LayoutPage, PageMode, Slot};
pub use page_position::PagePosition;
pub use photos::{PhotoFile, PhotoGroup, build_photo_index, collect_photos_as_groups};
pub use state::ProjectState;
pub use state_io::{read_state_yaml, write_state_yaml};
