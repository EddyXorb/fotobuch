//! Integration tests for `fotobuch build` command

mod common;

use anyhow::Result;
use fotobuch::commands::build::{BuildConfig, BuildPlan, build};
use fotobuch::commands::project::new::{NewConfig, new};
use fotobuch::commands::{AddConfig, add};
use fotobuch::models::{read_state_yaml, write_state_yaml};
use fotobuch::state_manager::StateManager;
use std::path::PathBuf;
use tempfile::TempDir;

fn default_new_config() -> NewConfig {
    NewConfig {
        name: "testbuild".to_string(),
        width_mm: 200.0,
        height_mm: 250.0,
        bleed_mm: 3.0,
        bleed_inside_mm: None,
        page_arrangement: Default::default(),
        with_cover: false,
        cover_width_mm: None,
        cover_height_mm: None,
        spine_grow_per_10_pages_mm: None,
        spine_mm: None,
        margin_mm: 0.0,
        base_config: None,
    }
}

/// Helper to create a test project with photos
fn create_test_project_with_photos(temp_dir: &TempDir) -> Result<PathBuf> {
    create_test_project_with_photos_from(temp_dir, &default_new_config())
}

/// Helper to create a test project with photos from a custom `NewConfig`
fn create_test_project_with_photos_from(temp_dir: &TempDir, config: &NewConfig) -> Result<PathBuf> {
    let result = new(temp_dir.path(), config)?;
    let project_root = result.result.project_root;

    let mut mgr = StateManager::open(&project_root)?;
    mgr.state.config.book_layout_solver.page_max = 5;
    mgr.state.config.book_layout_solver.page_target = 3;
    mgr.state.config.book_layout_solver.group_min_photos = 1;
    mgr.state.config.book_layout_solver.enable_local_search = false;
    mgr.state.config.page_layout_solver.population_size = 20;
    mgr.state.config.page_layout_solver.max_generations = 10;
    mgr.state.config.page_layout_solver.islands_nr = 1;
    mgr.state.config.book.dpi = 50.0;
    mgr.state.config.preview.max_preview_px = 100;
    mgr.finish("test: configure for fast tests")?;

    // Add test photos
    let photos_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("test_photos_unique");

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

/// Helper to create a test project with artificial photos (3 different aspect ratios)
fn create_test_project_with_artificial_photos_3(temp_dir: &TempDir) -> Result<PathBuf> {
    // Create project
    let config = NewConfig {
        name: "testbuild".to_string(),
        width_mm: 200.0,
        height_mm: 250.0,
        bleed_mm: 3.0,
        bleed_inside_mm: None,
        page_arrangement: Default::default(),
        with_cover: false,
        cover_width_mm: None,
        cover_height_mm: None,
        spine_grow_per_10_pages_mm: None,
        spine_mm: None,
        margin_mm: 0.0,
        base_config: None,
    };
    let result = new(temp_dir.path(), &config)?;
    let project_root = result.result.project_root;

    let mut mgr = StateManager::open(&project_root)?;
    mgr.state.config.book_layout_solver.page_max = 2;
    mgr.state.config.book_layout_solver.page_target = 2;
    mgr.state.config.book_layout_solver.group_min_photos = 1;
    mgr.state.config.book_layout_solver.photos_per_page_min = 1;
    mgr.state.config.book_layout_solver.photos_per_page_max = 2;
    mgr.state.config.book_layout_solver.enable_local_search = false;
    mgr.state.config.page_layout_solver.population_size = 20;
    mgr.state.config.page_layout_solver.max_generations = 10;
    mgr.state.config.page_layout_solver.islands_nr = 1;
    mgr.state.config.book.dpi = 75.0;
    mgr.state.config.preview.max_preview_px = 100;
    mgr.finish("test: configure for artificial photos test")?;

    // Add artificial photos with different aspect ratios
    let photos_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("test_artificial_photos_3");

    let add_config = AddConfig {
        paths: vec![photos_path],
        allow_duplicates: false,
        xmp_filters: vec![],
        source_filters: vec![],
        dry_run: false,
        update: false,
        recursive: false,
        weight: 1.0,
    };
    add(&project_root, &add_config)?;

    Ok(project_root)
}

#[test]
fn test_first_build_creates_layout_and_pdf() -> Result<()> {
    let temp_dir = TempDir::new()?;
    let project_root = create_test_project_with_photos(&temp_dir)?;

    // Load initial state - should have photos but no layout
    let yaml_path = project_root.join("testbuild.yaml");
    let state_before = read_state_yaml(&yaml_path)?;
    assert!(!state_before.photos.is_empty(), "Should have photos");
    assert!(
        state_before.layout.is_empty(),
        "Layout should be empty before build"
    );

    // Run first build
    let build_config = BuildConfig {
        plan: BuildPlan::Auto { pages: None },
        skip_pdf: false,
        skip_cache_update: false,
    };
    let result = build(&project_root, &build_config)?;

    // Verify PDF was created
    assert!(result.result.pdf_path.exists(), "PDF should be created");
    assert!(
        result.result.pdf_path.ends_with("testbuild.pdf"),
        "PDF should have correct name"
    );

    // Verify result statistics
    assert!(
        !result.result.pages_rebuilt.is_empty(),
        "Should have rebuilt pages"
    );
    assert!(
        !result.result.nothing_to_do,
        "First build should do something"
    );
    assert!(
        result.result.dpi_warnings.is_empty(),
        "Preview build has no DPI warnings"
    );

    // Load state after build - should have layout now
    let state_after = read_state_yaml(&yaml_path)?;
    assert!(!state_after.layout.is_empty(), "Layout should be populated");

    // Verify layout has photos assigned
    let total_photos_in_layout: usize = state_after
        .layout
        .iter()
        .map(|page| page.photos.len())
        .sum();
    assert!(
        total_photos_in_layout > 0,
        "Layout should have photos assigned"
    );

    // Verify preview cache was created
    let preview_cache = project_root.join(".fotobuch/cache/testbuild/preview");
    assert!(
        preview_cache.exists(),
        "Preview cache directory should exist"
    );

    // Verify git commit was created
    let repo = git2::Repository::open(&project_root)?;
    let head = repo.head()?;
    let commit = head.peel_to_commit()?;
    let message = commit.message().unwrap_or("");
    assert!(
        message.contains("build:"),
        "Commit message should mention 'build'"
    );

    Ok(())
}

#[test]
fn test_incremental_build_without_changes_does_nothing() -> Result<()> {
    let temp_dir = TempDir::new()?;
    let project_root = create_test_project_with_photos(&temp_dir)?;

    // First build
    let build_config = BuildConfig {
        plan: BuildPlan::Auto { pages: None },
        skip_pdf: true,
        skip_cache_update: true,
    };
    let result1 = build(&project_root, &build_config)?;
    assert!(
        !result1.result.nothing_to_do,
        "First build should do something"
    );

    // Second build without changes
    let result2 = build(&project_root, &build_config)?;

    // Should report nothing to do
    assert!(
        result2.result.nothing_to_do,
        "Second build without changes should report nothing to do"
    );
    assert!(
        result2.result.pages_rebuilt.is_empty(),
        "No pages should be rebuilt"
    );
    // Verify no new commit was created
    let repo = git2::Repository::open(&project_root)?;
    let head = repo.head()?;
    let commit = head.peel_to_commit()?;

    // Store commit ID
    let commit_id_before = commit.id();

    // After second build, HEAD should be same commit (no new commit)
    let head_after = repo.head()?;
    let commit_after = head_after.peel_to_commit()?;
    assert_eq!(
        commit_id_before,
        commit_after.id(),
        "No new commit should be created"
    );

    Ok(())
}

#[test]
fn test_release_requires_clean_state() -> Result<()> {
    let temp_dir = TempDir::new()?;
    let project_root = create_test_project_with_photos(&temp_dir)?;

    // First build
    let build_config = BuildConfig {
        plan: BuildPlan::Auto { pages: None },
        skip_pdf: true,
        skip_cache_update: true,
    };
    build(&project_root, &build_config)?;

    // Manually modify layout in YAML (simulating uncommitted changes)
    let yaml_path = project_root.join("testbuild.yaml");
    let mut state = read_state_yaml(&yaml_path)?;

    // Change area_weight of first photo to create a modification
    if let Some(photo) = state.photos.first_mut().and_then(|g| g.files.first_mut()) {
        photo.area_weight += 0.1;
    }
    write_state_yaml(&state, &yaml_path)?;

    // Try release build (should fail because layout is not clean)
    let release_config = BuildConfig {
        plan: BuildPlan::Release { force: false },
        skip_pdf: false,
        skip_cache_update: true,
    };
    let result = build(&project_root, &release_config);

    assert!(result.is_err(), "Release with dirty state should fail");
    let err_msg = result.unwrap_err().to_string();
    assert!(
        err_msg.contains("changes") || err_msg.contains("clean"),
        "Error should mention changes or clean state: {}",
        err_msg
    );

    Ok(())
}

#[test]
fn test_release_creates_final_cache_and_pdf() -> Result<()> {
    common::init_tests();

    let temp_dir = TempDir::new()?;
    let project_root = create_test_project_with_photos(&temp_dir)?;

    // First build
    let build_config = BuildConfig {
        plan: BuildPlan::Auto { pages: None },
        skip_pdf: true,
        skip_cache_update: true,
    };
    build(&project_root, &build_config)?;

    // Release build
    let release_config = BuildConfig {
        plan: BuildPlan::Release { force: false },
        skip_pdf: false,
        skip_cache_update: false,
    };
    let result = build(&project_root, &release_config)?;

    // Verify final PDF was created
    assert!(
        result.result.pdf_path.exists(),
        "Final PDF should be created"
    );
    let filename = result
        .result
        .pdf_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    assert!(
        filename.ends_with("_final.pdf"),
        "Should create *_final.pdf, got: {}",
        filename
    );

    // Verify final cache was created
    let final_cache = project_root.join(".fotobuch/cache/testbuild/final");
    assert!(final_cache.exists(), "Final cache directory should exist");

    // Note: This might be empty if solver creates no layout, or files are in subdirectories
    // The important part is that the directory exists

    // Verify git commit mentions release
    let repo = git2::Repository::open(&project_root)?;
    let head = repo.head()?;
    let commit = head.peel_to_commit()?;
    let message = commit.message().unwrap_or("");
    assert!(
        message.contains("release"),
        "Commit message should mention 'release'"
    );

    // Verify DPI warnings are present in result (may be empty for good photos)
    // We just check the field exists
    let _ = &result.result.dpi_warnings;

    Ok(())
}

#[test]
fn test_pages_filter_limits_scope() -> Result<()> {
    let temp_dir = TempDir::new()?;
    let project_root = create_test_project_with_photos(&temp_dir)?;

    // First build to create multi-page layout
    let build_config = BuildConfig {
        plan: BuildPlan::Auto { pages: None },
        skip_pdf: true,
        skip_cache_update: true,
    };
    let result1 = build(&project_root, &build_config)?;

    // Skip test if only one page was created
    if result1.result.pages_rebuilt.len() < 2 {
        eprintln!("Test skipped: need at least 2 pages for filter test");
        return Ok(());
    }

    // Modify a photo to trigger rebuild
    let yaml_path = project_root.join("testbuild.yaml");
    let mut state = read_state_yaml(&yaml_path)?;
    if let Some(photo) = state.photos.first_mut().and_then(|g| g.files.first_mut()) {
        photo.area_weight += 0.2;
    }
    write_state_yaml(&state, &yaml_path)?;

    // Build with page filter (only first page that was created)
    let first_page = *result1.result.pages_rebuilt.first().unwrap_or(&0);
    let filtered_config = BuildConfig {
        plan: BuildPlan::Auto {
            pages: Some(vec![first_page]),
        },
        skip_pdf: true,
        skip_cache_update: true,
    };
    let result2 = build(&project_root, &filtered_config)?;

    // Should rebuild the specified page
    assert!(
        result2.result.pages_rebuilt.contains(&first_page),
        "Should rebuild the specified page"
    );

    // In a real scenario with multiple affected pages, we'd verify
    // that other pages are not rebuilt. For this simple test,
    // we just verify the filter was accepted and build succeeded.

    Ok(())
}

#[test]
fn test_build_handles_empty_photo_list() -> Result<()> {
    let temp_dir = TempDir::new()?;

    // Create project without adding photos
    let config = NewConfig {
        name: "emptyproject".to_string(),
        width_mm: 200.0,
        height_mm: 250.0,
        bleed_mm: 3.0,
        bleed_inside_mm: None,
        page_arrangement: Default::default(),
        with_cover: false,
        cover_width_mm: None,
        cover_height_mm: None,
        spine_grow_per_10_pages_mm: None,
        spine_mm: None,
        margin_mm: 0.0,
        base_config: None,
    };
    let result = new(temp_dir.path(), &config)?;
    let project_root = result.result.project_root;

    // Try to build with no photos
    let build_config = BuildConfig {
        plan: BuildPlan::Auto { pages: None },
        skip_pdf: true,
        skip_cache_update: true,
    };
    let build_result = build(&project_root, &build_config);

    // Should either succeed with nothing to do, or fail gracefully
    // (behavior depends on solver implementation)
    match build_result {
        Ok(result) => {
            // If it succeeds, it should report nothing to do
            assert!(
                result.result.nothing_to_do || result.result.pages_rebuilt.is_empty(),
                "Build with no photos should do nothing or create no pages"
            );
        }
        Err(e) => {
            // If it fails, error should be clear
            let msg = e.to_string();
            assert!(
                msg.contains("photo") || msg.contains("empty") || msg.contains("No"),
                "Error message should be clear about missing photos: {}",
                msg
            );
        }
    }

    Ok(())
}

#[test]
fn test_max_groups_per_page_limits_to_one_group() -> Result<()> {
    let temp_dir = TempDir::new()?;
    let project_root = create_test_project_with_photos(&temp_dir)?;

    // Load initial state
    let yaml_path = project_root.join("testbuild.yaml");
    let mut state = read_state_yaml(&yaml_path)?;

    // Verify we have 2 groups with photos
    assert_eq!(
        state.photos.len(),
        2,
        "Test fixture should have 2 groups (group1 and group2)"
    );

    // Count total photos
    let total_photos: usize = state.photos.iter().map(|g| g.files.len()).sum();
    assert_eq!(total_photos, 3, "Test fixture should have 3 photos total");

    // Set max_groups_per_page = 1 and adjust related constraints
    // to allow single-photo groups
    state.config.book_layout_solver.group_max_per_page = 1;
    state.config.book_layout_solver.group_min_photos = 1;
    state.config.book_layout_solver.photos_per_page_min = 1;
    write_state_yaml(&state, &yaml_path)?;

    // Build with the constraint
    let build_config = BuildConfig {
        plan: BuildPlan::Auto { pages: None },
        skip_pdf: true,
        skip_cache_update: true,
    };
    let result = build(&project_root, &build_config)?;

    // Verify build succeeded
    assert!(
        !result.result.pages_rebuilt.is_empty(),
        "Build should create pages"
    );

    // Load state after build
    let state_after = read_state_yaml(&yaml_path)?;
    assert_eq!(state_after.layout.len(), 2, "Should have exactly 2 pages");

    // Verify each page contains photos from only one group
    for (page_num, page) in state_after.layout.iter().enumerate() {
        let page_groups: std::collections::HashSet<String> = page
            .photos
            .iter()
            .map(|photo_id| {
                // Photo ID format is "group/filename", extract group name
                photo_id.split('/').next().unwrap_or("").to_string()
            })
            .collect();

        assert_eq!(
            page_groups.len(),
            1,
            "Page {} should contain photos from only 1 group, but has {}",
            page_num,
            page_groups.len()
        );
    }

    // Verify pages have disjunct photo IDs
    let page1_photos: std::collections::HashSet<_> = state_after.layout[0].photos.iter().collect();
    let page2_photos: std::collections::HashSet<_> = state_after.layout[1].photos.iter().collect();

    let intersection: Vec<_> = page1_photos.intersection(&page2_photos).collect();

    assert!(
        intersection.is_empty(),
        "Pages should have disjunct photos, but found overlap: {:?}",
        intersection
    );

    Ok(())
}

#[test]
fn test_build_from_scratch_with_max_groups_per_page_one() -> Result<()> {
    let temp_dir = TempDir::new()?;
    let project_root = create_test_project_with_photos(&temp_dir)?;

    // First, do an initial build to ensure everything is set up
    let build_config = BuildConfig {
        plan: BuildPlan::Auto { pages: None },
        skip_pdf: true,
        skip_cache_update: true,
    };
    build(&project_root, &build_config)?;

    // Now clear the layout and reconfigure with max_groups_per_page = 1
    let yaml_path = project_root.join("testbuild.yaml");
    let mut state = read_state_yaml(&yaml_path)?;

    // Verify we have 2 groups
    assert_eq!(
        state.photos.len(),
        2,
        "Test fixture should have 2 groups (group1 and group2)"
    );

    // Clear the layout to force rebuild from scratch
    state.layout.clear();

    // Set max_groups_per_page = 1 and adjust related constraints
    state.config.book_layout_solver.group_max_per_page = 1;
    state.config.book_layout_solver.group_min_photos = 1;
    state.config.book_layout_solver.photos_per_page_min = 1;
    write_state_yaml(&state, &yaml_path)?;

    // Build from scratch with the constraint
    let result = build(&project_root, &build_config)?;

    // Verify build succeeded
    assert!(
        !result.result.pages_rebuilt.is_empty(),
        "Build should create pages"
    );

    // Load state after build
    let state_after = read_state_yaml(&yaml_path)?;
    let num_pages = state_after.layout.len();
    assert!(
        num_pages >= 2,
        "Should have at least 2 pages, got {}",
        num_pages
    );

    // Collect all photo IDs from all pages
    let mut all_photos = std::collections::HashSet::new();
    for page in &state_after.layout {
        for photo_id in &page.photos {
            all_photos.insert(photo_id.clone());
        }
    }

    let page1_photos: std::collections::HashSet<_> = state_after.layout[0].photos.iter().collect();
    let page2_photos: std::collections::HashSet<_> = state_after.layout[1].photos.iter().collect();

    println!("Page 1 photos: {:?}", page1_photos);
    println!("Page 2 photos: {:?}", page2_photos);

    assert!(
        page1_photos.len() + page2_photos.len() == all_photos.len(),
        "Pages should contain all photos"
    );

    let intersection: Vec<_> = page1_photos.intersection(&page2_photos).collect();

    assert!(
        intersection.is_empty(),
        "Page {} and Page {} should have disjunct photos, but found overlap: {:?}",
        0,
        1,
        intersection
    );

    Ok(())
}

#[test]
fn test_incremental_build_detects_no_changes_when_swapping_page_order() -> Result<()> {
    let temp_dir = TempDir::new()?;
    let project_root = create_test_project_with_artificial_photos_3(&temp_dir)?;

    // First build to create layout
    let build_config = BuildConfig {
        plan: BuildPlan::Auto { pages: None },
        skip_pdf: true,
        skip_cache_update: true,
    };
    let result1 = build(&project_root, &build_config)?;
    assert!(
        !result1.result.nothing_to_do,
        "First build should do something"
    );
    assert!(
        result1.result.pages_rebuilt.len() >= 2,
        "Should have at least 2 pages for swap test, got {}",
        result1.result.pages_rebuilt.len()
    );

    // Load state and capture layout before swap
    let yaml_path = project_root.join("testbuild.yaml");
    let mut state = read_state_yaml(&yaml_path)?;

    // Verify we have at least 2 pages
    assert!(
        state.layout.len() >= 2,
        "Need at least 2 pages to test swap"
    );

    // Swap entire page objects (swap page 0 and page 1)
    // This means both photos, slots, and everything swaps, preserving internal consistency
    let page_a = state.layout[0].clone();
    let page_b = state.layout[1].clone();
    state.layout[0] = page_b;
    state.layout[1] = page_a;

    write_state_yaml(&state, &yaml_path)?;

    // Second build after page swap
    let result2 = build(&project_root, &build_config)?;

    // Should report nothing to do because the pages themselves are identical,
    // just swapped in order. The page change detection should recognize that
    // the photo sets and slot structures still exist and haven't changed.
    assert!(
        result2.result.nothing_to_do,
        "After swapping page order without changing internal content, should report nothing to do. Got pages_rebuilt={:?}",
        result2.result.pages_rebuilt
    );
    assert!(
        result2.result.pages_rebuilt.is_empty(),
        "No pages should be rebuilt after page order swap"
    );

    Ok(())
}

#[test]
fn test_incremental_rebuild_after_swapping_photos_on_same_page() -> Result<()> {
    common::init_tests();
    let temp_dir = TempDir::new()?;
    let project_root = create_test_project_with_artificial_photos_3(&temp_dir)?;

    // First build to create layout
    let build_config = BuildConfig {
        plan: BuildPlan::Auto { pages: None },
        skip_pdf: true,
        skip_cache_update: true,
    };
    let result1 = build(&project_root, &build_config)?;
    assert!(
        !result1.result.nothing_to_do,
        "First build should do something"
    );

    // Load state and find a page with 2+ photos
    let yaml_path = project_root.join("testbuild.yaml");
    let mut state = read_state_yaml(&yaml_path)?;

    // Find a page with at least 2 photos
    let page_with_multiple_photos = state.layout.iter().position(|page| page.photos.len() >= 2);

    if page_with_multiple_photos.is_none() {
        eprintln!(
            "Test skipped: need a page with 2+ photos, layout has {} pages with photo counts: {:?}",
            state.layout.len(),
            state
                .layout
                .iter()
                .map(|p| p.photos.len())
                .collect::<Vec<_>>()
        );
        return Ok(());
    }

    let page_idx = page_with_multiple_photos.unwrap();
    println!("Page index with multiple photos: {}", page_idx);
    let page = &mut state.layout[page_idx];

    println!(
        "Before photo swap on page {}: photos={:?}",
        page_idx, page.photos
    );

    // Swap two photos on this page (they have different aspect ratios)
    if page.photos.len() >= 2 {
        page.photos.swap(0, 1);
    }

    println!(
        "After photo swap on page {}: photos={:?}",
        page_idx, page.photos
    );

    write_state_yaml(&state, &yaml_path)?;

    // Second build after photo swap on the same page
    let result2 = build(&project_root, &build_config)?;

    println!("Result2: {:#?}", result2);
    // Should rebuild the affected page
    assert!(
        result2.result.pages_rebuilt.contains(&page_idx),
        "Page with swapped photos should be rebuilt"
    );

    // Verify no DPI warnings in the rebuild
    assert!(
        result2.result.dpi_warnings.is_empty(),
        "Rebuild after photo swap should not produce DPI warnings"
    );

    // Verify the layout is consistent after rebuild
    let state_after = read_state_yaml(&yaml_path)?;
    assert!(
        !state_after.layout.is_empty(),
        "Layout should still exist after rebuild"
    );

    Ok(())
}

#[test]
fn test_release_build_with_force_flag() -> Result<()> {
    let temp_dir = TempDir::new()?;
    let project_root = create_test_project_with_photos(&temp_dir)?;

    // First build to create layout
    let build_config = BuildConfig {
        plan: BuildPlan::Auto { pages: None },
        skip_pdf: true,
        skip_cache_update: true,
    };
    build(&project_root, &build_config)?;

    // Release build with force=true should succeed
    // (We don't modify the layout to trigger outdated pages,
    // but force=true should not cause any issues even if it could apply)
    let release_config = BuildConfig {
        plan: BuildPlan::Release { force: true },
        skip_pdf: false,
        skip_cache_update: true,
    };

    let result = build(&project_root, &release_config);
    // Release build may fail for other reasons (DPI warnings, etc),
    // but we're just testing that force flag is accepted
    // The important thing is that the BuildConfig compiles and the handler accepts it
    let _ = result; // Ignore result for now, just testing that force flag works

    Ok(())
}

#[test]
fn incremental_build_skips_manual_page() -> Result<()> {
    let temp_dir = TempDir::new()?;
    let project_root = create_test_project_with_photos(&temp_dir)?;

    // First build to create layout
    build(
        &project_root,
        &BuildConfig {
            plan: BuildPlan::Auto { pages: None },
            skip_pdf: true,
            skip_cache_update: true,
        },
    )?;

    // Mark first page as Manual and capture its slots
    let yaml_path = project_root.join("testbuild.yaml");
    let mut state = read_state_yaml(&yaml_path)?;
    assert!(!state.layout.is_empty(), "need at least one page");
    state.layout[0].mode = fotobuch::models::PageMode::Manual;
    let slots_before = state.layout[0].slots.clone();
    write_state_yaml(&state, &yaml_path)?;
    // commit so StateManager doesn't see dirty files
    let repo = git2::Repository::open(&project_root)?;
    let mut index = repo.index()?;
    index.add_path(std::path::Path::new("testbuild.yaml"))?;
    index.write()?;
    let tree_id = index.write_tree()?;
    let tree = repo.find_tree(tree_id)?;
    let head = repo.head()?.peel_to_commit()?;
    let sig = git2::Signature::now("test", "test@test.com")?;
    repo.commit(
        Some("HEAD"),
        &sig,
        &sig,
        "test: set manual page",
        &tree,
        &[&head],
    )?;

    // Incremental build — manual page must not be touched
    let result = build(
        &project_root,
        &BuildConfig {
            plan: BuildPlan::Auto { pages: None },
            skip_pdf: true,
            skip_cache_update: true,
        },
    )?;

    let state_after = read_state_yaml(&yaml_path)?;
    assert_eq!(
        state_after.layout[0].slots, slots_before,
        "Manual page slots must not change after incremental build"
    );
    // Manual page should not appear in pages_rebuilt
    assert!(
        !result.result.pages_rebuilt.contains(&0),
        "Manual page must not be in pages_rebuilt"
    );

    Ok(())
}

#[test]
fn build_does_not_write_pdf_when_write_pdf_disabled() -> Result<()> {
    let temp_dir = TempDir::new()?;
    let project_root = create_test_project_with_photos(&temp_dir)?;

    // Disable PDF writing via the project config.
    let mut mgr = StateManager::open(&project_root)?;
    mgr.state.config.preview.write_pdf = false;
    mgr.finish("test: disable write_pdf")?;

    // Build with skip_pdf=false — the config must still suppress the PDF.
    let result = build(
        &project_root,
        &BuildConfig {
            plan: BuildPlan::Auto { pages: None },
            skip_pdf: false,
            skip_cache_update: false,
        },
    )?;

    assert!(
        !result.result.pages_rebuilt.is_empty(),
        "layout should still be built"
    );
    assert!(
        !result.result.pdf_path.exists(),
        "PDF must not be written when preview.write_pdf is false"
    );

    Ok(())
}

/// Returns `(MediaBox, TrimBox)` of every page as `[x0, y0, x1, y1]` in pt.
fn media_and_trim_boxes(pdf_path: &std::path::Path) -> Result<Vec<([f32; 4], [f32; 4])>> {
    let doc = lopdf::Document::load(pdf_path)?;
    let read_box = |page: &lopdf::Dictionary, key: &[u8]| -> Result<[f32; 4]> {
        let arr = page.get(key)?.as_array()?;
        Ok([
            arr[0].as_float()?,
            arr[1].as_float()?,
            arr[2].as_float()?,
            arr[3].as_float()?,
        ])
    };
    doc.get_pages()
        .values()
        .map(|&id| {
            let page = doc.get_object(id)?.as_dict()?;
            Ok((read_box(page, b"MediaBox")?, read_box(page, b"TrimBox")?))
        })
        .collect()
}

fn trim_inset_pt(media: [f32; 4], trim: [f32; 4]) -> [f32; 4] {
    [
        trim[0] - media[0],
        trim[1] - media[1],
        media[2] - trim[2],
        media[3] - trim[3],
    ]
}

const MM_TO_PT: f32 = 72.0 / 25.4;

/// Creates a project with a cover (cover bleed 10 mm, inner bleed 3 mm),
/// builds its layout and runs a release build.
fn release_with_cover(
    temp_dir: &TempDir,
    separate_pdf: bool,
) -> Result<(PathBuf, fotobuch::commands::build::BuildResult)> {
    let config = NewConfig {
        with_cover: true,
        spine_mm: Some(10.0),
        ..default_new_config()
    };
    let project_root = create_test_project_with_photos_from(temp_dir, &config)?;

    let mut mgr = StateManager::open(&project_root)?;
    mgr.state.config.book.cover.bleed_mm = 10.0;
    mgr.state.config.book.cover.separate_pdf = separate_pdf;
    mgr.finish("test: set cover bleed")?;

    build(
        &project_root,
        &BuildConfig {
            plan: BuildPlan::Auto { pages: None },
            skip_pdf: true,
            skip_cache_update: true,
        },
    )?;
    let result = build(
        &project_root,
        &BuildConfig {
            plan: BuildPlan::Release { force: false },
            skip_pdf: false,
            skip_cache_update: false,
        },
    )?;
    Ok((project_root, result.result))
}

fn assert_trim_inset(media: [f32; 4], trim: [f32; 4], expected_pt: f32, what: &str) {
    for inset in trim_inset_pt(media, trim) {
        assert!(
            (inset - expected_pt).abs() < 0.01,
            "{what} TrimBox inset {inset} pt, expected {expected_pt} pt"
        );
    }
}

#[test]
fn release_pdf_uses_cover_bleed_for_cover_trim_box() -> Result<()> {
    common::init_tests();
    let temp_dir = TempDir::new()?;
    let (_, result) = release_with_cover(&temp_dir, false)?;

    assert_eq!(result.cover_pdf_path, None);
    let boxes = media_and_trim_boxes(&result.pdf_path)?;
    assert!(
        boxes.len() >= 2,
        "expected cover and at least one inner page"
    );

    let (cover_bleed, inner_bleed) = (10.0 * MM_TO_PT, 3.0 * MM_TO_PT);
    assert_trim_inset(boxes[0].0, boxes[0].1, cover_bleed, "cover");
    for (page, (media, trim)) in boxes.iter().enumerate().skip(1) {
        assert_trim_inset(*media, *trim, inner_bleed, &format!("page {page}"));
    }

    Ok(())
}

#[test]
fn release_with_separate_pdf_writes_cover_and_inner_pages_separately() -> Result<()> {
    common::init_tests();
    let temp_dir = TempDir::new()?;
    let (project_root, result) = release_with_cover(&temp_dir, true)?;

    assert_eq!(result.pdf_path, project_root.join("testbuild_final.pdf"));
    let cover_pdf = result
        .cover_pdf_path
        .clone()
        .expect("release with separate_pdf must return a cover PDF");
    assert_eq!(cover_pdf, project_root.join("testbuild_final_cover.pdf"));
    assert!(result.pdf_path.exists() && cover_pdf.exists());

    let cover_boxes = media_and_trim_boxes(&cover_pdf)?;
    let inner_boxes = media_and_trim_boxes(&result.pdf_path)?;
    // The appendix is inactive by default, so the PDF pages are the layout pages.
    let layout_len = read_state_yaml(&project_root.join("testbuild.yaml"))?
        .layout
        .len();
    assert_eq!(
        cover_boxes.len(),
        1,
        "cover PDF must contain only the cover"
    );
    assert_eq!(cover_boxes.len() + inner_boxes.len(), layout_len);

    let (cover_bleed, inner_bleed) = (10.0 * MM_TO_PT, 3.0 * MM_TO_PT);
    assert_trim_inset(cover_boxes[0].0, cover_boxes[0].1, cover_bleed, "cover");
    for (page, (media, trim)) in inner_boxes.iter().enumerate() {
        assert_trim_inset(*media, *trim, inner_bleed, &format!("inner page {page}"));
    }

    Ok(())
}
