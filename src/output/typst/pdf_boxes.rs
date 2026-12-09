//! TrimBox/BleedBox annotation of the exported PDF pages.

use anyhow::Result;
use lopdf::{Document, Object};
use tracing::debug;

use super::PT_PER_MM;
use crate::models::{BookConfig, EdgeBleed};

/// Sets TrimBox and BleedBox on every page of a PDF to mark the printable area vs. bleed zone.
///
/// The PDF page (MediaBox) must already be sized as `TrimSize + bleed` per edge (see [`EdgeBleed::for_page`]).
/// After this call:
/// - `BleedBox` = full page (identical to MediaBox)
/// - `TrimBox`  = page inset by the bleed of each edge
///
/// `first_page` is the index of the first PDF page in the full document
/// (cover = 0), so a PDF with only the inner pages passes 1.
// PDF box hierarchy:
//
//  ╔════════════════════════════════════╗← MediaBox (full page, includes bleed, most times same as BleedBox)
//  ║                                    ║
//  ║  ╔══════════════════════════════╗  ║
//  ║  ║                              ║  ║
//  ║  ║  ╔────────────────────────╗  ║← ║  BleedBox (= MediaBox in our case)
//  ║  ║  │                        │  ║  ║
//  ║  ║  │  (Content Area)        │  ║  ║
//  ║  ║  │                        │  ║  ║
//  ║  ║  │     Trimbox            │← ║  ║  TrimBox (actual page size to cut)
//  ║  ║  └────────────────────────┘  ║  ║  Inset from MediaBox by the bleed of each edge
//  ║  ║     BleedBox                 ║  ║  (inner pages: bleed_inside_mm on the spine edge)
//  ║  └──────────────────────────────┘  ║
//  ║       MediaBox                     ║
//  └────────────────────────────────────┘
//
pub(super) fn add_pdf_boxes(
    pdf_bytes: &[u8],
    book: &BookConfig,
    first_page: usize,
) -> Result<Vec<u8>> {
    let pt = |mm: f64| mm as f32 * PT_PER_MM;

    let mut doc = Document::load_mem(pdf_bytes)
        .map_err(|e| anyhow::anyhow!("Failed to parse PDF for box annotations: {e}"))?;

    // `get_pages` is keyed by 1-based page number, so values are in document order.
    let page_ids: Vec<_> = doc.get_pages().values().copied().collect();
    for (pdf_page, page_id) in page_ids.into_iter().enumerate() {
        let media_box: Vec<Object> = {
            let page = doc
                .get_object(page_id)
                .map_err(|e| anyhow::anyhow!("Page object not found: {e}"))?
                .as_dict()
                .map_err(|e| anyhow::anyhow!("Page is not a dict: {e}"))?;
            page.get(b"MediaBox")
                .map_err(|e| anyhow::anyhow!("MediaBox missing: {e}"))?
                .as_array()
                .map_err(|e| anyhow::anyhow!("MediaBox is not an array: {e}"))?
                .clone()
        };

        let x0 = media_box[0].as_float().unwrap_or(0.0);
        let y0 = media_box[1].as_float().unwrap_or(0.0);
        let x1 = media_box[2]
            .as_float()
            .map_err(|e| anyhow::anyhow!("MediaBox x1 invalid: {e}"))?;
        let y1 = media_box[3]
            .as_float()
            .map_err(|e| anyhow::anyhow!("MediaBox y1 invalid: {e}"))?;

        // Pages after the layout (e.g. the appendix) continue the left/right alternation.
        let doc_page = first_page + pdf_page;
        let edges = EdgeBleed::for_page(book, doc_page);
        let media_width_mm = f64::from(x1 - x0) / f64::from(PT_PER_MM);
        ensure_template_renders_inside_bleed(book, doc_page, &edges, media_width_mm)?;

        // PDF y axis points up: bottom edge is y0, top edge is y1.
        let trim_box = vec![
            Object::Real(x0 + pt(edges.left)),
            Object::Real(y0 + pt(edges.bottom)),
            Object::Real(x1 - pt(edges.right)),
            Object::Real(y1 - pt(edges.top)),
        ];
        let bleed_box = vec![
            Object::Real(x0),
            Object::Real(y0),
            Object::Real(x1),
            Object::Real(y1),
        ];

        let page = doc
            .get_object_mut(page_id)
            .map_err(|e| anyhow::anyhow!("Page object not found: {e}"))?
            .as_dict_mut()
            .map_err(|e| anyhow::anyhow!("Page is not a dict: {e}"))?;
        page.set(b"TrimBox", Object::Array(trim_box));
        page.set(b"BleedBox", Object::Array(bleed_box));

        debug!("Page {doc_page}: TrimBox inset by {edges:?} mm");
    }

    let mut output = Vec::new();
    doc.save_to(&mut output)
        .map_err(|e| anyhow::anyhow!("Failed to write PDF with boxes: {e}"))?;

    Ok(output)
}

/// Fails when a page with an asymmetric bleed is not as wide as its edges
/// require: the project template predates `bleed_inside_mm` and still renders
/// the outside bleed on the spine edge, so the TrimBox would be misplaced.
pub(super) fn ensure_template_renders_inside_bleed(
    book: &BookConfig,
    page_idx: usize,
    edges: &EdgeBleed,
    media_width_mm: f64,
) -> Result<()> {
    const WIDTH_TOLERANCE_MM: f64 = 0.5;
    if edges.is_symmetric() {
        return Ok(());
    }
    let expected_mm = book.page_width_mm + edges.left + edges.right;
    anyhow::ensure!(
        (media_width_mm - expected_mm).abs() < WIDTH_TOLERANCE_MM,
        "Page {page_idx} is {media_width_mm:.1} mm wide, expected {expected_mm:.1} mm \
         for bleed_inside_mm = {:?}. The project template does not render \
         bleed_inside_mm; update the .typ template from the current fotobuch version.",
        book.bleed_inside_mm
    );
    Ok(())
}
