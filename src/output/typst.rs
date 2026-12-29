//! Typst template compilation to PDF.

use anyhow::{Context, Result};
use std::fs;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use tracing::info;
use typst::layout::PageRanges;

use crate::models::BookConfig;

mod pdf_boxes;

use pdf_boxes::add_pdf_boxes;

pub use crate::output::render::{rasterize_page, render_pages_with_world};
pub use crate::output::typst_world::TypstWorld;

/// PDF points per millimetre (1 pt = 1/72 inch, 1 inch = 25.4 mm).
pub(crate) const PT_PER_MM: f32 = 72.0 / 25.4;

/// A rasterized page ready for display (e.g. in egui).
#[derive(Debug)]
pub struct RenderedPage {
    /// 0-based page index within the document.
    pub page: usize,
    pub width: u32,
    pub height: u32,
    /// RGBA pixels, straight (non-premultiplied) alpha.
    pub pixels: Vec<u8>,
}

/// Compiles a Typst template to a `typst_layout::PagedDocument`.
fn compile_to_intermediate_document(template_path: &Path) -> Result<typst_layout::PagedDocument> {
    let mut world = TypstWorld::from_template_path(template_path)?;
    world.reload()?;
    world.compile_document()
}

/// Compiles a Typst template and returns the raw PDF bytes.
fn compile_to_pdf_bytes(template_path: &Path) -> Result<Vec<u8>> {
    let document = compile_to_intermediate_document(template_path)?;
    export_pdf(&document, &typst_pdf::PdfOptions::default())
}

/// Exports a compiled document to raw PDF bytes.
fn export_pdf(
    document: &typst_layout::PagedDocument,
    options: &typst_pdf::PdfOptions,
) -> Result<Vec<u8>> {
    typst_pdf::pdf(document, options).map_err(|errors| {
        let error_msg = errors
            .iter()
            .map(|e| format!("{:?}", e))
            .collect::<Vec<_>>()
            .join("\n");
        anyhow::anyhow!("PDF export failed:\n{}", error_msg)
    })
}

/// Compiles a Typst template to PDF.
///
/// # Arguments
/// * `template_path` - Path to the `.typ` template file
/// * `output_path` - Path where the PDF should be saved
pub fn compile(template_path: &Path, output_path: &Path) -> Result<()> {
    write_pdf(output_path, &compile_to_pdf_bytes(template_path)?)
}

/// Compiles the preview PDF with bleed and sets TrimBox/BleedBox in the output PDF.
/// Template: `{project_root}/{name}.typ` → Output: `{project_root}/{name}.pdf`
pub fn compile_preview(
    project_root: &Path,
    project_name: &str,
    book: &BookConfig,
) -> Result<PathBuf> {
    let template = project_root.join(format!("{project_name}.typ"));
    let output = project_root.join(format!("{project_name}.pdf"));

    write_pdf(
        &output,
        &add_pdf_boxes(&compile_to_pdf_bytes(&template)?, book, 0)?,
    )?;
    Ok(output)
}

/// Written PDF files of a build.
#[derive(Debug)]
pub struct PdfOutput {
    /// The whole book, or only the inner pages when the cover is written
    /// separately.
    pub pdf_path: PathBuf,
    /// `{name}_final_cover.pdf` of a release build when `book.cover.separate_pdf`
    /// is set and the cover is active, otherwise `None`.
    pub cover_pdf_path: Option<PathBuf>,
}

/// Compiles the final PDF with bleed and sets TrimBox/BleedBox in the output PDF.
///
/// Generates `final.typ` from `{name}.typ` with `is_final = true`.
/// Template: `{project_root}/final.typ` → Output: `{project_root}/{name}_final.pdf`.
/// With an active cover and `book.cover.separate_pdf`, the cover (page 0) goes
/// to `{name}_final_cover.pdf` and `{name}_final.pdf` holds only the inner pages.
pub fn compile_final(
    project_root: &Path,
    project_name: &str,
    book: &BookConfig,
) -> Result<PdfOutput> {
    let source_template = project_root.join(format!("{project_name}.typ"));
    let final_template = project_root.join("final.typ");
    let output = project_root.join(format!("{}_final.pdf", project_name));
    let cover_output = project_root.join(format!("{}_final_cover.pdf", project_name));

    generate_final_template(&source_template, &final_template)?;
    let document = compile_to_intermediate_document(&final_template)?;

    if !(book.cover.active && book.cover.separate_pdf) {
        let pdf_bytes = export_pdf(&document, &typst_pdf::PdfOptions::default())?;
        write_pdf(&output, &add_pdf_boxes(&pdf_bytes, book, 0)?)?;
        remove_stale_pdf(&cover_output)?;
        return Ok(PdfOutput {
            pdf_path: output,
            cover_pdf_path: None,
        });
    }

    anyhow::ensure!(
        document.pages().len() > 1,
        "Cannot write a separate cover PDF: the book has no inner pages"
    );
    write_pdf_pages(&document, book, 0, Some(0), &cover_output)?;
    write_pdf_pages(&document, book, 1, None, &output)?;
    Ok(PdfOutput {
        pdf_path: output,
        cover_pdf_path: Some(cover_output),
    })
}

/// Exports the document pages `first..=last` (0-based, `last = None`: to the
/// end), adds the PDF boxes and writes them to `output`.
fn write_pdf_pages(
    document: &typst_layout::PagedDocument,
    book: &BookConfig,
    first: usize,
    last: Option<usize>,
    output: &Path,
) -> Result<()> {
    // `PageRanges` are 1-based.
    let range = NonZeroUsize::new(first + 1)..=last.and_then(|p| NonZeroUsize::new(p + 1));
    let options = typst_pdf::PdfOptions {
        page_ranges: Some(PageRanges::new(vec![range])),
        // typst cannot export a page range as tagged PDF.
        tagged: false,
        ..Default::default()
    };
    write_pdf(
        output,
        &add_pdf_boxes(&export_pdf(document, &options)?, book, first)?,
    )
}

fn write_pdf(output: &Path, pdf_bytes: &[u8]) -> Result<()> {
    fs::write(output, pdf_bytes)
        .with_context(|| format!("Failed to write PDF: {}", output.display()))?;
    info!("PDF written: {}", output.display());
    Ok(())
}

/// Removes a PDF left over from an earlier build, e.g. the cover PDF after
/// `separate_pdf` was turned off.
fn remove_stale_pdf(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("Failed to remove stale PDF: {}", path.display()))
        }
        _ => Ok(()),
    }
}

/// Generates `final.typ` from the preview template with `is_final = true`.
fn generate_final_template(source: &Path, target: &Path) -> Result<()> {
    let content = fs::read_to_string(source)
        .with_context(|| format!("Failed to read template: {}", source.display()))?;

    let final_content = content.replacen("#let is_final = false", "#let is_final = true", 1);

    fs::write(target, final_content)
        .with_context(|| format!("Failed to write final template: {}", target.display()))?;

    Ok(())
}

/// PDF box helpers shared by tests that inspect the generated PDF.
#[cfg(test)]
pub(crate) mod test_support {
    use super::PT_PER_MM;
    use lopdf::{Document, ObjectId};

    /// A PDF page box (`MediaBox`, `TrimBox`, `BleedBox`) in mm.
    ///
    /// PDF stores a box as `[x0, y0, x1, y1]`: `(x0, y0)` is the lower-left
    /// and `(x1, y1)` the upper-right corner. The PDF y axis points up, so
    /// `y0` is the bottom and `y1` the top edge.
    #[derive(Debug, Clone, Copy)]
    pub(crate) struct PdfBoxMm {
        pub left: f32,
        pub bottom: f32,
        pub right: f32,
        pub top: f32,
    }

    impl PdfBoxMm {
        pub(crate) fn width(&self) -> f32 {
            self.right - self.left
        }

        pub(crate) fn height(&self) -> f32 {
            self.top - self.bottom
        }
    }

    /// Reads the box `key` (e.g. `b"TrimBox"`) of a page and converts it to mm.
    pub(crate) fn pdf_box_mm(doc: &Document, page_id: ObjectId, key: &[u8]) -> PdfBoxMm {
        let page = doc.get_object(page_id).unwrap().as_dict().unwrap();
        let arr = page.get(key).unwrap().as_array().unwrap();
        let mm = |i: usize| arr[i].as_float().unwrap() / PT_PER_MM;
        PdfBoxMm {
            left: mm(0),
            bottom: mm(1),
            right: mm(2),
            top: mm(3),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::pdf_boxes::ensure_template_renders_inside_bleed;
    use super::test_support::pdf_box_mm;
    use super::*;
    use crate::models::{BookConfig, EdgeBleed, PageArrangement};
    use lopdf::Document;
    use tempfile::TempDir;

    #[test]
    fn test_generate_final_template() {
        let temp = TempDir::new().unwrap();
        let source = temp.path().join("preview.typ");
        let target = temp.path().join("final.typ");

        fs::write(
            &source,
            "#let is_final = false\n// Preview template\n#text(\"Hello\")",
        )
        .unwrap();

        generate_final_template(&source, &target).unwrap();

        let content = fs::read_to_string(&target).unwrap();
        assert!(content.starts_with("#let is_final = true\n"));
        assert!(
            !content.contains("#let is_final = false"),
            "old declaration must be replaced"
        );
        assert!(content.contains("// Preview template"));
    }

    #[test]
    fn test_compile_simple_template() {
        let temp = TempDir::new().unwrap();
        let template = temp.path().join("test.typ");
        let output = temp.path().join("test.pdf");

        fs::write(&template, "= Hello World\n\nThis is a test.").unwrap();

        let result = compile(&template, &output);

        assert!(result.is_ok(), "Compilation failed: {:?}", result.err());
        assert!(output.exists());
        let metadata = fs::metadata(&output).unwrap();
        assert!(metadata.len() > 0);
    }

    #[test]
    fn test_compile_preview() {
        let temp = TempDir::new().unwrap();
        let template = temp.path().join("mybook.typ");

        fs::write(&template, "= My Book\n\nPreview content.").unwrap();

        let result = compile_preview(temp.path(), "mybook", &uniform_book(0.0));

        assert!(result.is_ok());
        let pdf_path = result.unwrap();
        assert_eq!(pdf_path, temp.path().join("mybook.pdf"));
        assert!(pdf_path.exists());
    }

    #[test]
    fn test_compile_final() {
        let temp = TempDir::new().unwrap();
        let template = temp.path().join("mybook.typ");

        fs::write(
            &template,
            "#let is_final = false\n\n= My Book\n\n#if is_final [Final] else [Preview]",
        )
        .unwrap();

        let result = compile_final(temp.path(), "mybook", &uniform_book(0.0));

        assert!(result.is_ok(), "compile_final failed: {:?}", result.err());
        let pdf_path = result.unwrap().pdf_path;
        assert_eq!(pdf_path, temp.path().join("mybook_final.pdf"));
        assert!(pdf_path.exists());

        let final_typ = temp.path().join("final.typ");
        assert!(final_typ.exists());
        let content = fs::read_to_string(&final_typ).unwrap();
        assert!(content.contains("#let is_final = true"));
        assert!(!content.contains("#let is_final = false"));
    }

    /// Box `key` of a page in mm as `[left, bottom, right, top]` (see [`test_support::PdfBoxMm`]).
    fn boxes_mm(doc: &Document, page_id: lopdf::ObjectId, key: &[u8]) -> [f32; 4] {
        let b = pdf_box_mm(doc, page_id, key);
        [b.left, b.bottom, b.right, b.top]
    }

    fn assert_box_mm(actual: [f32; 4], expected: [f32; 4]) {
        for (a, e) in actual.iter().zip(expected) {
            assert!((a - e).abs() < 0.01, "box {actual:?} != {expected:?}");
        }
    }

    /// Typst source with one page per entry of the given size (mm).
    fn pages_src(sizes_mm: &[(f64, f64)]) -> String {
        sizes_mm
            .iter()
            .map(|(w, h)| format!("#page(width: {w}mm, height: {h}mm)[x]\n"))
            .collect()
    }

    /// Compiles `pages` pages of the given size (mm) and adds boxes.
    fn facing_pdf(sizes_mm: &[(f64, f64)], book: &BookConfig) -> Document {
        let temp = TempDir::new().unwrap();
        let template = temp.path().join("facing.typ");
        fs::write(&template, pages_src(sizes_mm)).unwrap();
        let pdf_bytes = compile_to_pdf_bytes(&template).unwrap();
        Document::load_mem(&add_pdf_boxes(&pdf_bytes, book, 0).unwrap()).unwrap()
    }

    fn page_ids(doc: &Document) -> Vec<lopdf::ObjectId> {
        doc.get_pages().values().copied().collect()
    }

    fn uniform_book(bleed_mm: f64) -> BookConfig {
        BookConfig {
            bleed_mm,
            ..BookConfig::default()
        }
    }

    fn cewe_book(has_cover: bool) -> BookConfig {
        let mut book = BookConfig {
            page_width_mm: 290.0,
            page_height_mm: 290.0,
            bleed_mm: 3.0,
            bleed_inside_mm: Some(0.0),
            ..BookConfig::default()
        };
        book.cover.active = has_cover;
        book.cover.bleed_mm = 3.0;
        book
    }

    #[test]
    fn inside_bleed_boxes_pages_1_2_3_without_cover() {
        let doc = facing_pdf(&[(293.0, 296.0); 3], &cewe_book(false));
        let ids: Vec<_> = doc.get_pages().values().copied().collect();
        // Page 1 (right-hand): spine left → no bleed on the left.
        // Page 2 (left-hand): spine right → no bleed on the right.
        let expected_trim = [
            [0.0, 3.0, 290.0, 293.0],
            [3.0, 3.0, 293.0, 293.0],
            [0.0, 3.0, 290.0, 293.0],
        ];
        for (id, trim) in ids.iter().zip(expected_trim) {
            assert_box_mm(boxes_mm(&doc, *id, b"MediaBox"), [0.0, 0.0, 293.0, 296.0]);
            assert_box_mm(boxes_mm(&doc, *id, b"BleedBox"), [0.0, 0.0, 293.0, 296.0]);
            assert_box_mm(boxes_mm(&doc, *id, b"TrimBox"), trim);
        }
    }

    #[test]
    fn inside_bleed_boxes_first_page_left() {
        let book = BookConfig {
            page_arrangement: PageArrangement::SingleFirstLeft,
            ..cewe_book(false)
        };
        let doc = facing_pdf(&[(293.0, 296.0); 3], &book);
        let ids: Vec<_> = doc.get_pages().values().copied().collect();
        // Page 1 (left-hand): spine right. Page 2 (right-hand): spine left.
        let expected_trim = [
            [3.0, 3.0, 293.0, 293.0],
            [0.0, 3.0, 290.0, 293.0],
            [3.0, 3.0, 293.0, 293.0],
        ];
        for (id, trim) in ids.iter().zip(expected_trim) {
            assert_box_mm(boxes_mm(&doc, *id, b"TrimBox"), trim);
        }
    }

    #[test]
    fn inside_bleed_boxes_with_cover_keep_cover_uniform() {
        let doc = facing_pdf(
            &[
                (500.0, 306.0),
                (293.0, 296.0),
                (293.0, 296.0),
                (293.0, 296.0),
            ],
            &cewe_book(true),
        );
        let ids: Vec<_> = doc.get_pages().values().copied().collect();
        assert_box_mm(boxes_mm(&doc, ids[0], b"TrimBox"), [3.0, 3.0, 497.0, 303.0]);
        assert_box_mm(boxes_mm(&doc, ids[1], b"TrimBox"), [0.0, 3.0, 290.0, 293.0]);
        assert_box_mm(boxes_mm(&doc, ids[2], b"TrimBox"), [3.0, 3.0, 293.0, 293.0]);
        assert_box_mm(boxes_mm(&doc, ids[3], b"TrimBox"), [0.0, 3.0, 290.0, 293.0]);
    }

    #[test]
    fn add_pdf_boxes_uses_cover_bleed_for_first_page() {
        let mut book = BookConfig {
            page_width_mm: 200.0,
            page_height_mm: 250.0,
            bleed_mm: 3.0,
            ..BookConfig::default()
        };
        book.cover.active = true;
        book.cover.bleed_mm = 10.0;
        let doc = facing_pdf(&[(420.0, 270.0), (206.0, 256.0)], &book);
        let ids: Vec<_> = doc.get_pages().values().copied().collect();
        assert_box_mm(
            boxes_mm(&doc, ids[0], b"TrimBox"),
            [10.0, 10.0, 410.0, 260.0],
        );
        assert_box_mm(boxes_mm(&doc, ids[1], b"TrimBox"), [3.0, 3.0, 203.0, 253.0]);
    }

    const COVER_MM: (f64, f64) = (500.0, 306.0);
    const INNER_MM: (f64, f64) = (293.0, 296.0);

    /// Writes `mybook.typ` with the given page sizes and runs [`compile_final`].
    fn compile_final_pages(
        temp: &TempDir,
        sizes_mm: &[(f64, f64)],
        book: &BookConfig,
    ) -> PdfOutput {
        let src = format!("#let is_final = false\n{}", pages_src(sizes_mm));
        fs::write(temp.path().join("mybook.typ"), src).unwrap();
        compile_final(temp.path(), "mybook", book).unwrap()
    }

    #[test]
    fn compile_final_separate_pdf_writes_cover_and_inner_pages() {
        let temp = TempDir::new().unwrap();
        let mut book = cewe_book(true);
        book.cover.separate_pdf = true;
        let result = compile_final_pages(&temp, &[COVER_MM, INNER_MM, INNER_MM, INNER_MM], &book);

        let cover_path = temp.path().join("mybook_final_cover.pdf");
        assert_eq!(result.pdf_path, temp.path().join("mybook_final.pdf"));
        assert_eq!(result.cover_pdf_path.as_ref(), Some(&cover_path));
        assert!(cover_path.exists(), "cover PDF must be written");

        let cover = Document::load(&cover_path).unwrap();
        let cover_ids = page_ids(&cover);
        assert_eq!(cover_ids.len(), 1, "cover PDF must contain only the cover");
        assert_box_mm(
            boxes_mm(&cover, cover_ids[0], b"TrimBox"),
            [3.0, 3.0, 497.0, 303.0],
        );

        let inner = Document::load(&result.pdf_path).unwrap();
        let inner_ids = page_ids(&inner);
        assert_eq!(inner_ids.len(), 3, "inner PDF must not contain the cover");
        // Document pages 1, 2, 3: right-, left-, right-hand page.
        let expected_trim = [
            [0.0, 3.0, 290.0, 293.0],
            [3.0, 3.0, 293.0, 293.0],
            [0.0, 3.0, 290.0, 293.0],
        ];
        for (id, trim) in inner_ids.iter().zip(expected_trim) {
            assert_box_mm(boxes_mm(&inner, *id, b"TrimBox"), trim);
        }
    }

    #[test]
    fn compile_final_separate_pdf_without_active_cover_writes_one_pdf() {
        let temp = TempDir::new().unwrap();
        let mut book = cewe_book(false);
        book.cover.separate_pdf = true;
        let result = compile_final_pages(&temp, &[INNER_MM; 3], &book);

        assert_eq!(result.pdf_path, temp.path().join("mybook_final.pdf"));
        assert_eq!(result.cover_pdf_path, None);
        assert!(!temp.path().join("mybook_final_cover.pdf").exists());
        let doc = Document::load(&result.pdf_path).unwrap();
        assert_eq!(page_ids(&doc).len(), 3);
    }

    #[test]
    fn compile_final_single_pdf_removes_stale_cover_pdf() {
        let temp = TempDir::new().unwrap();
        let stale_cover = temp.path().join("mybook_final_cover.pdf");
        fs::write(&stale_cover, "stale").unwrap();

        let result = compile_final_pages(&temp, &[COVER_MM, INNER_MM], &cewe_book(true));

        assert_eq!(result.cover_pdf_path, None);
        assert!(!stale_cover.exists(), "stale cover PDF must be removed");
    }

    #[test]
    fn spread_keeps_boxes_symmetric_despite_bleed_inside() {
        let book = BookConfig {
            page_width_mm: 290.0,
            page_height_mm: 290.0,
            bleed_mm: 3.0,
            bleed_inside_mm: Some(0.0),
            page_arrangement: PageArrangement::Spread,
            ..BookConfig::default()
        };
        let doc = facing_pdf(&[(296.0, 296.0); 2], &book);
        for id in doc.get_pages().values() {
            assert_box_mm(boxes_mm(&doc, *id, b"TrimBox"), [3.0, 3.0, 293.0, 293.0]);
        }
    }

    #[test]
    fn inside_bleed_rejects_template_without_inside_bleed() {
        let temp = TempDir::new().unwrap();
        let template = temp.path().join("old.typ");
        fs::write(&template, "#set page(width: 296mm, height: 296mm)\nx").unwrap();
        let pdf_bytes = compile_to_pdf_bytes(&template).unwrap();
        let err = add_pdf_boxes(&pdf_bytes, &cewe_book(false), 0).unwrap_err();
        assert!(err.to_string().contains("bleed_inside_mm"));
    }

    #[test]
    fn inside_bleed_guard_checks_width_of_asymmetric_pages_only() {
        let book = cewe_book(false);
        let spine_left = EdgeBleed::for_page(&book, 0);
        assert!(ensure_template_renders_inside_bleed(&book, 0, &spine_left, 293.0).is_ok());
        let err = ensure_template_renders_inside_bleed(&book, 0, &spine_left, 296.0).unwrap_err();
        assert!(err.to_string().contains("bleed_inside_mm"));

        let symmetric = EdgeBleed::uniform(3.0);
        assert!(ensure_template_renders_inside_bleed(&book, 0, &symmetric, 296.0).is_ok());
    }

    #[test]
    fn test_add_pdf_boxes_sets_trim_and_bleed_box() {
        let temp = TempDir::new().unwrap();
        let template = temp.path().join("bleed_test.typ");
        fs::write(&template, "#set page(width: 210mm, height: 297mm)\nHello").unwrap();
        let pdf_bytes = compile_to_pdf_bytes(&template).unwrap();

        let bleed_mm = 3.0_f64;
        let result = add_pdf_boxes(&pdf_bytes, &uniform_book(bleed_mm), 0);
        assert!(result.is_ok(), "add_pdf_boxes failed: {:?}", result.err());
        let annotated = result.unwrap();

        let doc = Document::load_mem(&annotated).unwrap();
        let page_ids: Vec<_> = doc.get_pages().values().copied().collect();
        assert_eq!(page_ids.len(), 1, "expected exactly one page");

        let page = doc.get_object(page_ids[0]).unwrap().as_dict().unwrap();

        let media_box = page.get(b"MediaBox").unwrap().as_array().unwrap();
        let mx0 = media_box[0].as_float().unwrap();
        let my0 = media_box[1].as_float().unwrap();
        let mx1 = media_box[2].as_float().unwrap();
        let my1 = media_box[3].as_float().unwrap();

        let bleed_box = page.get(b"BleedBox").unwrap().as_array().unwrap();
        assert_eq!(bleed_box[0].as_float().unwrap(), mx0);
        assert_eq!(bleed_box[1].as_float().unwrap(), my0);
        assert_eq!(bleed_box[2].as_float().unwrap(), mx1);
        assert_eq!(bleed_box[3].as_float().unwrap(), my1);

        let bleed_pt = bleed_mm as f32 * PT_PER_MM;
        let trim_box = page.get(b"TrimBox").unwrap().as_array().unwrap();
        let tx0 = trim_box[0].as_float().unwrap();
        let ty0 = trim_box[1].as_float().unwrap();
        let tx1 = trim_box[2].as_float().unwrap();
        let ty1 = trim_box[3].as_float().unwrap();

        assert!((tx0 - (mx0 + bleed_pt)).abs() < 0.01);
        assert!((ty0 - (my0 + bleed_pt)).abs() < 0.01);
        assert!((tx1 - (mx1 - bleed_pt)).abs() < 0.01);
        assert!((ty1 - (my1 - bleed_pt)).abs() < 0.01);
    }

    #[test]
    fn test_render_pages_correct_dimensions() {
        let temp = TempDir::new().unwrap();
        let mut world = TypstWorld::new(temp.path(), "test").unwrap();
        fs::write(
            temp.path().join("test.typ"),
            "#set page(width: 210mm, height: 297mm)\nHello",
        )
        .unwrap();

        let result = render_pages_with_world(&mut world, &[0], 1.0);
        assert!(result.is_ok(), "render failed: {:?}", result.err());
        let pages = result.unwrap();
        assert_eq!(pages.len(), 1);
        let page = &pages[0];
        assert_eq!(page.page, 0);
        assert!((page.width as i32 - 595).abs() <= 2, "width {}", page.width);
        assert!(
            (page.height as i32 - 842).abs() <= 2,
            "height {}",
            page.height
        );
        assert_eq!(page.pixels.len() as u32, page.width * page.height * 4);
    }

    #[test]
    fn test_render_pages_page_selection() {
        let temp = TempDir::new().unwrap();
        fs::write(
            temp.path().join("multi.typ"),
            "#set page(width: 50mm, height: 50mm)\nPage 1\n#pagebreak()\nPage 2\n#pagebreak()\nPage 3",
        )
        .unwrap();
        let mut world = TypstWorld::new(temp.path(), "multi").unwrap();

        let result = render_pages_with_world(&mut world, &[1], 1.0);
        assert!(result.is_ok(), "{:?}", result.err());
        let pages = result.unwrap();
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].page, 1);
    }

    #[test]
    fn test_render_pages_out_of_range_returns_error() {
        let temp = TempDir::new().unwrap();
        fs::write(temp.path().join("single.typ"), "Only one page").unwrap();
        let mut world = TypstWorld::new(temp.path(), "single").unwrap();

        let result = render_pages_with_world(&mut world, &[5], 1.0);
        assert!(result.is_err());
        let msg = result.unwrap_err().to_string();
        assert!(msg.contains("out of range"), "unexpected error: {msg}");
    }

    #[test]
    fn test_render_pages_straight_alpha_conversion() {
        let temp = TempDir::new().unwrap();
        fs::write(
            temp.path().join("alpha.typ"),
            "#set page(width: 20mm, height: 20mm, fill: white)\n#text(fill: black)[X]",
        )
        .unwrap();
        let mut world = TypstWorld::new(temp.path(), "alpha").unwrap();

        let result = render_pages_with_world(&mut world, &[0], 2.0);
        assert!(result.is_ok(), "{:?}", result.err());
        let page = &result.unwrap()[0];

        let has_opaque = page
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[3] == 255 && p[0] == 255 && p[1] == 255 && p[2] == 255);
        assert!(has_opaque, "expected at least one white opaque pixel");
    }
}
