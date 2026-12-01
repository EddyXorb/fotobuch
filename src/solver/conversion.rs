//! Conversion boundary between DTO types and solver data models.
//!
//! This module is the single place where domain-ordering logic (sort by timestamp)
//! and DTO ↔ solver-model bridges live. Data models themselves stay logic-free.
mod output_transform;

use crate::models::{CanvasConfig, EdgeBleed, LayoutPage, PageMode, PhotoGroup, Slot};
use crate::solver::data_models::{Canvas, Photo, PhotoPlacement, SolverPageLayout};

/// Converts photo groups to a flat, timestamp-sorted list of Photos.
///
/// Sorts each group's files by timestamp before flattening, so the solver
/// always receives photos in chronological order within each group.
pub(crate) fn photos_from_groups(groups: &[PhotoGroup]) -> Vec<Photo> {
    let mut groups_copy = groups.to_vec();
    for group in &mut groups_copy {
        group.files.sort_by_key(|a| a.timestamp);
    }
    groups_copy
        .iter()
        .flat_map(|group| {
            group
                .files
                .iter()
                .map(|file| Photo::from_photo_file(file, &group.group))
        })
        .collect()
}

/// Converts a solver page layout to a DTO [`LayoutPage`].
///
/// Centers the layout on the canvas before mapping photo indices to IDs and
/// positions to [`Slot`]s. The bleed zoom is not applied here: it depends on the
/// page's position in the book, see [`zoom_page_to_bleed`].
pub(crate) fn to_layout_page(layout: &SolverPageLayout, photos: &[Photo]) -> LayoutPage {
    let centered = layout.centered();

    let photo_ids: Vec<String> = centered
        .placements
        .iter()
        .map(|p| photos[p.photo_idx as usize].id.clone())
        .collect();

    let slots: Vec<Slot> = centered
        .placements
        .iter()
        .map(slot_from_placement)
        .collect();

    LayoutPage {
        photos: photo_ids,
        slots,
        mode: PageMode::Auto,
    }
}

/// Zooms the slots of a solved page (as returned by [`crate::run_solver`]) into
/// the bleed of its edges; `bleed` comes from [`EdgeBleed::for_page`].
pub(crate) fn zoom_page_to_bleed(
    page: &mut LayoutPage,
    canvas_config: &impl CanvasConfig,
    bleed: &EdgeBleed,
) {
    let placements = page
        .slots
        .iter()
        .map(|s| PhotoPlacement::new(0, s.x_mm, s.y_mm, s.width_mm, s.height_mm))
        .collect();
    let layout = SolverPageLayout::new(placements, Canvas::from_canvas_config(canvas_config));
    let zoomed = output_transform::zoom_to_respect_bleed(&layout, canvas_config, bleed);
    page.slots = zoomed.placements.iter().map(slot_from_placement).collect();
}

fn slot_from_placement(p: &PhotoPlacement) -> Slot {
    Slot {
        x_mm: p.x,
        y_mm: p.y,
        width_mm: p.w,
        height_mm: p.h,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::BookConfig;
    use crate::solver::data_models::{Canvas, PhotoPlacement, SolverPageLayout};
    use approx::assert_relative_eq;

    fn make_photo(id: &str) -> Photo {
        Photo::new(id.to_string(), 1.5, 1.0, "g".to_string())
    }

    #[test]
    fn to_layout_page_empty() {
        let canvas = Canvas::new(200.0, 200.0, 2.0);
        let layout = SolverPageLayout::new(vec![], canvas);
        let dto = to_layout_page(&layout, &[]);
        assert!(dto.photos.is_empty());
        assert!(dto.slots.is_empty());
    }

    #[test]
    fn to_layout_page_single_photo() {
        let canvas = Canvas::new(200.0, 200.0, 0.0);
        let placements = vec![PhotoPlacement::new(0, 10.0, 20.0, 100.0, 80.0)];
        let layout = SolverPageLayout::new(placements, canvas);
        let photos = vec![make_photo("photo_abc")];

        let dto = to_layout_page(&layout, &photos);

        assert_eq!(dto.photos, vec!["photo_abc"]);
        // After centering: offset_x = (200-100)/2 - 10 = 40 → x=50; offset_y = (200-80)/2 - 20 = 40 → y=60
        assert_relative_eq!(dto.slots[0].x_mm, 50.0, epsilon = 1e-6);
        assert_relative_eq!(dto.slots[0].y_mm, 60.0, epsilon = 1e-6);
        assert_relative_eq!(dto.slots[0].width_mm, 100.0, epsilon = 1e-6);
        assert_relative_eq!(dto.slots[0].height_mm, 80.0, epsilon = 1e-6);
    }

    #[test]
    fn to_layout_page_no_bleed_with_margin() {
        let canvas = Canvas::new(200.0, 200.0, 0.0);
        let placements = vec![PhotoPlacement::new(0, 50.0, 50.0, 100.0, 100.0)];
        let layout = SolverPageLayout::new(placements, canvas);
        let photos = vec![make_photo("photo_abc")];

        let book_config = BookConfig {
            bleed_mm: 5.0,
            margin_mm: 10.0,
            bleed_threshold_mm: 5.0,
            ..BookConfig::default()
        };
        let mut dto = to_layout_page(&layout, &photos);
        zoom_page_to_bleed(&mut dto, &book_config, &EdgeBleed::uniform(5.0));

        assert_relative_eq!(dto.slots[0].x_mm, 50.0, epsilon = 1e-6);
        assert_relative_eq!(dto.slots[0].y_mm, 50.0, epsilon = 1e-6);
    }

    #[test]
    fn to_layout_page_does_not_zoom_into_bleed() {
        let canvas = Canvas::new(200.0, 100.0, 0.0);
        let placements = vec![PhotoPlacement::new(0, 2.0, 20.0, 196.0, 60.0)];
        let layout = SolverPageLayout::new(placements, canvas);
        let dto = to_layout_page(&layout, &[make_photo("p")]);
        assert_relative_eq!(dto.slots[0].x_mm, 2.0, epsilon = 1e-9);
        assert_relative_eq!(dto.slots[0].width_mm, 196.0, epsilon = 1e-9);
    }

    #[test]
    fn zoom_page_to_bleed_respects_inside_bleed() {
        let book_config = BookConfig {
            page_width_mm: 200.0,
            page_height_mm: 100.0,
            bleed_mm: 3.0,
            bleed_inside_mm: Some(0.0),
            margin_mm: 0.0,
            bleed_threshold_mm: 3.0,
            ..BookConfig::default()
        };
        let mut page = LayoutPage {
            photos: vec!["p".to_string()],
            slots: vec![Slot {
                x_mm: 2.0,
                y_mm: 20.0,
                width_mm: 196.0,
                height_mm: 60.0,
            }],
            mode: PageMode::Auto,
        };
        // Page 0 without cover is a right-hand page: spine on the left.
        zoom_page_to_bleed(
            &mut page,
            &book_config,
            &EdgeBleed::for_page(&book_config, 0),
        );
        let slot = &page.slots[0];
        assert_relative_eq!(slot.x_mm, 0.0, epsilon = 1e-9);
        assert_relative_eq!(slot.x_mm + slot.width_mm, 203.0, epsilon = 1e-9);
    }
}
