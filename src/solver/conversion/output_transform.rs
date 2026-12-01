//! Output transform: zooms a solved, centered layout into the bleed.
//!
//! Photo edges closer to the trim edge than `bleed_threshold_mm` are extended to
//! the bleed line of that edge, so no thin white strip remains after trimming.

use crate::models::{CanvasConfig, EdgeBleed};
use crate::solver::data_models::layout::{PhotoPlacement, SolverPageLayout};

fn scale_around_fixpoint(
    layout: &SolverPageLayout,
    factor: f64,
    fixpoint_x: f64,
    fixpoint_y: f64,
) -> SolverPageLayout {
    let scaled_placements: Vec<PhotoPlacement> = layout
        .placements
        .iter()
        .map(|p| {
            let new_x = fixpoint_x + (p.x - fixpoint_x) * factor;
            let new_y = fixpoint_y + (p.y - fixpoint_y) * factor;
            PhotoPlacement::new(p.photo_idx, new_x, new_y, p.w * factor, p.h * factor)
        })
        .collect();

    SolverPageLayout::new(scaled_placements, layout.canvas)
}

/// Uniform scale factor around the canvas center that brings every photo edge
/// inside the bleed corridor out to the bleed line.
///
/// Both edges of an axis use the mean bleed of that axis, so an axis whose
/// edges are snapped spans exactly the trim size plus both bleeds; the shift in
/// [`shift_into_bleed`] then moves it onto the real, possibly asymmetric bleed.
fn calc_needed_scaling_around_center_for_bleed(
    layout: &SolverPageLayout,
    book_config: &impl CanvasConfig,
    bleed: &EdgeBleed,
) -> f64 {
    let no_bleed = [bleed.left, bleed.right, bleed.top, bleed.bottom]
        .iter()
        .all(|&b| b == 0.0);
    if book_config.margin_mm() > 0.0 || no_bleed {
        return 1.0;
    }
    let horizontal = (bleed.left + bleed.right) / 2.0;
    let vertical = (bleed.top + bleed.bottom) / 2.0;
    let edge_bleed = [horizontal, vertical, horizontal, vertical];
    let threshold = book_config.bleed_threshold_mm();
    let mut bleed_scale_factor = 1.0;
    let mut scale_factor_increase_last_iteration = 1.0;
    let mut bb = layout.bounding_box();
    let (center_width, center_height) = layout.canvas.center();

    loop {
        bb[0] = center_width + (bb[0] - center_width) * scale_factor_increase_last_iteration;
        bb[1] = center_height + (bb[1] - center_height) * scale_factor_increase_last_iteration;
        bb[2] = center_width + (bb[2] - center_width) * scale_factor_increase_last_iteration;
        bb[3] = center_height + (bb[3] - center_height) * scale_factor_increase_last_iteration;

        let border_distances = [
            bb[0],                        // left
            bb[1],                        // top
            layout.canvas.width - bb[2],  // right
            layout.canvas.height - bb[3], // bottom
        ];

        let needed_increase = border_distances
            .iter()
            .zip(edge_bleed)
            .enumerate()
            .filter(|&(_, (d, b))| d <= &threshold && d >= &-b)
            .map(|(i, (d, b))| (i, f64::abs(-b - d)))
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap());

        if needed_increase.is_none() || needed_increase.unwrap().1 <= 0.001 {
            break;
        }
        let idx_with_max = needed_increase.unwrap().0;

        if idx_with_max % 2 == 0 {
            let distance_to_center = f64::abs(center_width - bb[idx_with_max]);
            scale_factor_increase_last_iteration =
                (distance_to_center + needed_increase.unwrap().1) / distance_to_center;
            bleed_scale_factor *= scale_factor_increase_last_iteration;
        } else {
            let distance_to_center = f64::abs(center_height - bb[idx_with_max]);
            scale_factor_increase_last_iteration =
                (distance_to_center + needed_increase.unwrap().1) / distance_to_center;
            bleed_scale_factor *= scale_factor_increase_last_iteration;
        }
    }

    bleed_scale_factor
}

/// Offset along one axis that moves a layout spanning `[lo, hi]` onto an
/// asymmetric bleed: the part sticking out of the trim size `extent` is split
/// between both sides in proportion to their bleed. An edge without bleed thus
/// ends exactly at the trim line. Symmetric bleed and layouts within the trim
/// size are left untouched.
fn shift_into_bleed(lo: f64, hi: f64, extent: f64, bleed_lo: f64, bleed_hi: f64) -> f64 {
    let excess = hi - lo - extent;
    if bleed_lo == bleed_hi || excess <= 0.0 {
        return 0.0;
    }
    let target_lo = -excess * bleed_lo / (bleed_lo + bleed_hi);
    target_lo - lo
}

/// Zooms the layout in to respect the print bleed of each page edge.
///
/// The layout is scaled uniformly (photo aspect ratios stay intact) around the
/// canvas center, then shifted per axis onto asymmetric bleed (e.g. no bleed on
/// the spine edge). Expects a centered layout when the bleed is asymmetric.
pub(crate) fn zoom_to_respect_bleed(
    layout: &SolverPageLayout,
    book_config: &impl CanvasConfig,
    bleed: &EdgeBleed,
) -> SolverPageLayout {
    let scale_factor = calc_needed_scaling_around_center_for_bleed(layout, book_config, bleed);
    let (center_x, center_y) = layout.canvas.center();
    let zoomed = scale_around_fixpoint(layout, scale_factor, center_x, center_y);
    if zoomed.placements.is_empty() {
        return zoomed;
    }

    let [left, top, right, bottom] = zoomed.bounding_box();
    let canvas = zoomed.canvas;
    let dx = shift_into_bleed(left, right, canvas.width, bleed.left, bleed.right);
    let dy = shift_into_bleed(top, bottom, canvas.height, bleed.top, bleed.bottom);
    if dx == 0.0 && dy == 0.0 {
        return zoomed;
    }
    let shifted = zoomed.placements.iter().map(|p| p.shift(dx, dy)).collect();
    SolverPageLayout::new(shifted, canvas)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::BookConfig;
    use crate::solver::data_models::canvas::Canvas;
    use approx::assert_relative_eq;

    fn uniform(book_config: &BookConfig) -> EdgeBleed {
        EdgeBleed::uniform(book_config.bleed_mm)
    }

    #[test]
    fn test_calc_scaling_for_bleed_no_bleed_due_to_margin() {
        let canvas = Canvas::new(200.0, 200.0, 0.0);
        let placements = vec![PhotoPlacement::new(0, 50.0, 50.0, 100.0, 100.0)];
        let layout = SolverPageLayout::new(placements, canvas);

        let book_config = BookConfig {
            margin_mm: 10.0,
            bleed_mm: 5.0,
            bleed_threshold_mm: 5.0,
            ..Default::default()
        };

        let scale_factor = calc_needed_scaling_around_center_for_bleed(
            &layout,
            &book_config,
            &uniform(&book_config),
        );
        assert_relative_eq!(scale_factor, 1.0, epsilon = 1e-6);
    }

    #[test]
    fn test_calc_scaling_for_bleed_no_bleed_due_distance_to_print_border() {
        let canvas = Canvas::new(200.0, 200.0, 0.0);
        let placements = vec![PhotoPlacement::new(0, 5.0, 5.0, 100.0, 100.0)];
        let layout = SolverPageLayout::new(placements, canvas);

        let book_config = BookConfig {
            margin_mm: 0.0,
            bleed_mm: 5.0,
            bleed_threshold_mm: 4.99999,
            ..Default::default()
        };

        let scale_factor = calc_needed_scaling_around_center_for_bleed(
            &layout,
            &book_config,
            &uniform(&book_config),
        );
        assert_relative_eq!(scale_factor, 1.0, epsilon = 1e-6);
    }

    #[test]
    fn test_calc_scaling_for_bleed_bleed_due_distance_to_print_border() {
        let canvas = Canvas::new(200.0, 200.0, 0.0);
        let placements = vec![PhotoPlacement::new(0, 5.0, 5.0, 100.0, 100.0)];
        let layout = SolverPageLayout::new(placements, canvas);

        let book_config = BookConfig {
            margin_mm: 0.0,
            bleed_mm: 5.0,
            bleed_threshold_mm: 5.0,
            ..Default::default()
        };

        let scale_factor = calc_needed_scaling_around_center_for_bleed(
            &layout,
            &book_config,
            &uniform(&book_config),
        );
        assert_relative_eq!(scale_factor, 105.0 / 95.0, epsilon = 1e-6);
    }

    #[test]
    fn test_calc_scaling_for_bleed_scales_correctly_height() {
        let canvas = Canvas::new(200.0, 200.0, 0.0);
        let placements = vec![PhotoPlacement::new(0, 100.0, 100.0, 10.0, 95.0)];
        let layout = SolverPageLayout::new(placements, canvas);

        let book_config = BookConfig {
            margin_mm: 0.0,
            bleed_mm: 5.0,
            bleed_threshold_mm: 5.0,
            ..Default::default()
        };

        let scale_factor = calc_needed_scaling_around_center_for_bleed(
            &layout,
            &book_config,
            &uniform(&book_config),
        );
        assert_relative_eq!(scale_factor, 105.0 / 95.0, epsilon = 1e-6);
    }

    #[test]
    fn test_calc_scaling_for_bleed_scales_correctly_width() {
        let canvas = Canvas::new(200.0, 200.0, 0.0);
        let placements = vec![PhotoPlacement::new(0, 100.0, 100.0, 10.0, 95.0)];
        let layout = SolverPageLayout::new(placements.clone(), canvas);

        let book_config = BookConfig {
            margin_mm: 0.0,
            bleed_mm: 5.0,
            bleed_threshold_mm: 5.0,
            ..Default::default()
        };

        let scale_factor = calc_needed_scaling_around_center_for_bleed(
            &layout,
            &book_config,
            &uniform(&book_config),
        );
        assert_relative_eq!(
            canvas.center().1
                + (canvas.center().1 - placements[0].y) * scale_factor
                + placements[0].h * scale_factor,
            205.0,
            epsilon = 1e-6
        );
    }

    #[test]
    fn test_calc_needed_cascading_scaling_around_center_for_bleed() {
        let canvas = Canvas::new(100.0, 100.0, 0.0);
        let placements = vec![PhotoPlacement::new(0, 5.0, 4.0, 92.0, 94.0)];
        let layout = SolverPageLayout::new(placements.clone(), canvas);

        let book_config = BookConfig {
            margin_mm: 0.0,
            bleed_mm: 2.0,
            bleed_threshold_mm: 2.0,
            ..Default::default()
        };

        let scale_factor = calc_needed_scaling_around_center_for_bleed(
            &layout,
            &book_config,
            &uniform(&book_config),
        );
        let expected_scale_factor = 52.0 / 45.0;
        assert_relative_eq!(scale_factor, expected_scale_factor, epsilon = 1e-6);
    }

    #[test]
    fn test_zoom_to_respect_bleed_cascading_scaling() {
        let canvas = Canvas::new(100.0, 100.0, 0.0);
        let placements = vec![PhotoPlacement::new(0, 5.0, 4.0, 92.0, 94.0)];
        let layout = SolverPageLayout::new(placements.clone(), canvas);

        let book_config = BookConfig {
            margin_mm: 0.0,
            bleed_mm: 2.0,
            bleed_threshold_mm: 2.0,
            ..Default::default()
        };

        let zoomed_layout = zoom_to_respect_bleed(&layout, &book_config, &uniform(&book_config));
        let exp_scale_factor = 52.0 / 45.0;
        let (center_x, center_y) = canvas.center();

        let p = &zoomed_layout.placements[0];

        let expected_x = center_x + (placements[0].x - center_x) * exp_scale_factor;
        let expected_y = center_y + (placements[0].y - center_y) * exp_scale_factor;
        let expected_w = placements[0].w * exp_scale_factor;
        let expected_h = placements[0].h * exp_scale_factor;

        assert_relative_eq!(p.x, expected_x, epsilon = 1e-6);
        assert_relative_eq!(p.y, expected_y, epsilon = 1e-6);
        assert_relative_eq!(p.w, expected_w, epsilon = 1e-6);
        assert_relative_eq!(p.h, expected_h, epsilon = 1e-6);
    }

    // ── asymmetric bleed (bleed_inside_mm) ──────────────────────────────────

    fn inside_bleed_config() -> BookConfig {
        BookConfig {
            margin_mm: 0.0,
            bleed_mm: 3.0,
            bleed_threshold_mm: 3.0,
            ..Default::default()
        }
    }

    /// Right-hand page: spine on the left (no bleed), outside on the right.
    const RIGHT_PAGE: EdgeBleed = EdgeBleed {
        left: 0.0,
        right: 3.0,
        top: 3.0,
        bottom: 3.0,
    };

    /// Left-hand page: outside on the left, spine on the right (no bleed).
    const LEFT_PAGE: EdgeBleed = EdgeBleed {
        left: 3.0,
        right: 0.0,
        top: 3.0,
        bottom: 3.0,
    };

    /// Centered photo, 2 mm from the left/right trim edge, far from top/bottom.
    fn near_left_right_layout() -> SolverPageLayout {
        let canvas = Canvas::new(200.0, 100.0, 0.0);
        SolverPageLayout::new(vec![PhotoPlacement::new(0, 2.0, 20.0, 196.0, 60.0)], canvas)
    }

    #[test]
    fn test_zoom_right_page_ends_at_spine_and_reaches_outside_bleed() {
        let layout = near_left_right_layout();
        let zoomed = zoom_to_respect_bleed(&layout, &inside_bleed_config(), &RIGHT_PAGE);
        let [left, _, right, _] = zoomed.bounding_box();
        assert_relative_eq!(left, 0.0, epsilon = 1e-9);
        assert_relative_eq!(right, 203.0, epsilon = 1e-9);
    }

    #[test]
    fn test_zoom_left_page_ends_at_spine_and_reaches_outside_bleed() {
        let layout = near_left_right_layout();
        let zoomed = zoom_to_respect_bleed(&layout, &inside_bleed_config(), &LEFT_PAGE);
        let [left, _, right, _] = zoomed.bounding_box();
        assert_relative_eq!(left, -3.0, epsilon = 1e-9);
        assert_relative_eq!(right, 200.0, epsilon = 1e-9);
    }

    #[test]
    fn test_zoom_inside_bleed_keeps_aspect_ratio_and_vertical_centering() {
        let layout = near_left_right_layout();
        let zoomed = zoom_to_respect_bleed(&layout, &inside_bleed_config(), &RIGHT_PAGE);
        let p = &zoomed.placements[0];
        assert_relative_eq!(p.w / p.h, 196.0 / 60.0, epsilon = 1e-9);
        assert_relative_eq!(p.w, 203.0, epsilon = 1e-9);
        assert_relative_eq!(p.y + p.h / 2.0, 50.0, epsilon = 1e-9);
    }

    #[test]
    fn test_zoom_inside_bleed_overshoot_stays_on_outside_edge() {
        // Top/bottom need a stronger zoom than left/right: the spine edge must still
        // end exactly at the trim line, the whole overshoot goes to the outside.
        let canvas = Canvas::new(200.0, 100.0, 0.0);
        let layout =
            SolverPageLayout::new(vec![PhotoPlacement::new(0, 2.0, 1.0, 196.0, 98.0)], canvas);
        let zoomed = zoom_to_respect_bleed(&layout, &inside_bleed_config(), &RIGHT_PAGE);
        let [left, top, right, bottom] = zoomed.bounding_box();
        let factor = 106.0 / 98.0;
        assert_relative_eq!(top, -3.0, epsilon = 1e-9);
        assert_relative_eq!(bottom, 103.0, epsilon = 1e-9);
        assert_relative_eq!(left, 0.0, epsilon = 1e-9);
        assert_relative_eq!(right, 196.0 * factor, epsilon = 1e-9);
        assert!(right > 203.0);
    }

    #[test]
    fn test_zoom_inside_bleed_far_from_edges_is_unchanged() {
        let canvas = Canvas::new(200.0, 100.0, 0.0);
        let layout = SolverPageLayout::new(
            vec![PhotoPlacement::new(0, 20.0, 20.0, 160.0, 60.0)],
            canvas,
        );
        let zoomed = zoom_to_respect_bleed(&layout, &inside_bleed_config(), &RIGHT_PAGE);
        assert_eq!(zoomed.bounding_box(), layout.bounding_box());
    }

    #[test]
    fn test_zoom_symmetric_bleed_is_centered() {
        let layout = near_left_right_layout();
        let zoomed =
            zoom_to_respect_bleed(&layout, &inside_bleed_config(), &EdgeBleed::uniform(3.0));
        let [left, _, right, _] = zoomed.bounding_box();
        assert_relative_eq!(left, -3.0, epsilon = 1e-9);
        assert_relative_eq!(right, 203.0, epsilon = 1e-9);
    }
}
