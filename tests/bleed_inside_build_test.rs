//! Integration tests: the bleed zoom of `fotobuch build` respects `bleed_inside_mm`.

mod common;

use anyhow::Result;
use fotobuch::commands::build::{BuildConfig, BuildPlan, build};
use fotobuch::commands::project::new::{NewConfig, new};
use fotobuch::commands::{AddConfig, add};
use fotobuch::models::{EdgeBleed, ProjectState, read_state_yaml};
use fotobuch::state_manager::StateManager;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const WIDTH: f64 = 200.0;
const BLEED: f64 = 3.0;
const EPS: f64 = 1e-6;

/// Project with 3 mm outside bleed, no bleed on the spine edge and no margin.
fn create_project(temp_dir: &TempDir) -> Result<PathBuf> {
    let config = NewConfig {
        name: "insidebleed".to_string(),
        width_mm: WIDTH,
        height_mm: 250.0,
        bleed_mm: BLEED,
        bleed_inside_mm: Some(0.0),
        page_arrangement: Default::default(),
        with_cover: false,
        cover_width_mm: None,
        cover_height_mm: None,
        spine_grow_per_10_pages_mm: None,
        spine_mm: None,
        margin_mm: 0.0,
        base_config: None,
    };
    let project_root = new(temp_dir.path(), &config)?.result.project_root;

    let mut mgr = StateManager::open(&project_root)?;
    mgr.state.config.book.bleed_threshold_mm = 10.0;
    mgr.state.config.book_layout_solver.page_max = 4;
    mgr.state.config.book_layout_solver.page_target = 3;
    mgr.state.config.book_layout_solver.group_min_photos = 1;
    mgr.state.config.book_layout_solver.photos_per_page_max = 4;
    mgr.state.config.book_layout_solver.enable_local_search = false;
    mgr.state.config.page_layout_solver.population_size = 20;
    mgr.state.config.page_layout_solver.max_generations = 10;
    mgr.state.config.page_layout_solver.islands_nr = 1;
    mgr.finish("test: configure for fast tests")?;

    let photos_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("test_artificial_photos_10");
    let add_config = AddConfig {
        paths: vec![photos_path],
        allow_duplicates: false,
        xmp_filters: vec![],
        source_filters: vec![],
        dry_run: false,
        update: false,
        recursive: true,
        weight: 1.0,
    };
    add(&project_root, &add_config)?;
    Ok(project_root)
}

fn run_build(project_root: &Path, plan: BuildPlan) -> Result<ProjectState> {
    let config = BuildConfig {
        plan,
        skip_pdf: true,
        skip_cache_update: true,
    };
    build(project_root, &config)?;
    read_state_yaml(&project_root.join("insidebleed.yaml"))
}

/// No photo crosses the spine edge; a page zoomed beyond the trim width ends
/// exactly at the spine and reaches into the outside bleed.
fn assert_spine_respected(state: &ProjectState) {
    for (idx, page) in state.layout.iter().enumerate() {
        let bleed = EdgeBleed::for_page(&state.config.book, idx);
        let left = page.slots.iter().map(|s| s.x_mm).fold(f64::MAX, f64::min);
        let right = page
            .slots
            .iter()
            .map(|s| s.x_mm + s.width_mm)
            .fold(f64::MIN, f64::max);
        let (spine, outside_excess) = if bleed.left == 0.0 {
            (left, right - WIDTH)
        } else {
            assert_eq!(bleed.right, 0.0, "page {idx} has no spine edge");
            (WIDTH - right, -left)
        };
        assert!(
            spine >= -EPS,
            "page {idx}: photo crosses the spine ({spine})"
        );
        if right - left > WIDTH + EPS {
            assert!(spine.abs() < EPS, "page {idx}: spine gap {spine}");
            assert!(
                outside_excess >= BLEED - 0.01,
                "page {idx}: outside bleed not reached ({outside_excess})"
            );
        }
    }
}

#[test]
fn test_build_respects_bleed_inside() -> Result<()> {
    let temp_dir = TempDir::new()?;
    let project_root = create_project(&temp_dir)?;

    let state = run_build(&project_root, BuildPlan::Auto { pages: None })?;
    assert!(
        state.layout.len() >= 2,
        "need a left- and a right-hand page: {} pages, {:?}",
        state.layout.len(),
        state
            .photos
            .iter()
            .map(|g| g.files.len())
            .collect::<Vec<_>>()
    );
    assert_spine_respected(&state);

    let state = run_build(&project_root, BuildPlan::Page(1))?;
    assert_spine_respected(&state);
    Ok(())
}
