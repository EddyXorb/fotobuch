# Printing & Export

## General checklist

Before uploading your PDF, verify these things:

- Trigger a **release build** — only the release PDF has full 300 DPI.
  **Do NOT upload the preview PDF** to a print service; it will look blurry.
  - GUI: click **Release** in the toolbar (or press `Ctrl+Shift+B`)
  - CLI: `fotobuch build release`
- Check the output for **DPI warnings** (photos that are too small for their
  slot will be listed)
- Open the final PDF (`{name}_final.pdf`) and spot-check a few pages

## Bleed Settings

`bleed_mm` sets the bleed on all sides of every page. Some print services expect
a different bleed on the inside (spine) edge, which `bleed_inside_mm` sets (see
[Configuration](configuration.md)):

- It only applies to inner pages. The cover uses its own `cover.bleed_mm` on
  all sides.
- It is ignored in the `spread` [page arrangement](../glossary.md#page-arrangement),
  where every page is a full spread without a spine edge.
- With `single-first-right` and `single-first-left`, left-hand and right-hand
  pages alternate from the first inner page, and fotobuch puts the inside bleed
  on the spine side of each page.
- [Bleed scaling](../glossary.md#bleed-scaling) uses the larger of `bleed_mm`
  and `bleed_inside_mm` on every edge, whatever the side of the page. The part
  beyond a page's own bleed is cut off, so a page that moves to the other side
  keeps its layout.

## Print services

### Saal Digital

fotobuch generates PDFs that meet
[Saal Digital's](https://www.saal-digital.com/) technical requirements out of
the box:

- **Bleed:** 3 mm on all sides (configurable via `config.book.bleed_mm` in the
  YAML)
- **PDF boxes:** MediaBox, TrimBox, and BleedBox are set correctly — matching
  what InDesign would produce
- **Resolution:** 300 DPI for the release build (configurable via
  `config.book.dpi`)

I tested the output with Saal Digital's online preview tool and it passed without any issues. You can upload the PDF directly to their website for printing. The only issue I had sometimes was that I did not know their spine widths exactly so I had to tweak the `config.book.spine_mm` setting a few times to get the preview to look right. If you know your spine width in advance, set it in the config before building and the preview should be correct on the first try.
I printed 7 photo books using *fotobuch* and I am quite happy with the results.

### CEWE

CEWE prints inner pages as facing pages without bleed at the spine and expects
the cover and the inner pages as two separate PDFs.

1. Enable the cover (`cover.active: true`) and set
   `page_arrangement: single-first-right`, `bleed_mm: 3` and `bleed_inside_mm: 0`.
   The number of inner pages, appendix pages included, must be 26, 30, 34, …
   (steps of 4).
2. Run a release build.
3. fotobuch writes the cover (page 0) and the inner pages into one PDF. Split it
   after the cover, for example with [PdfCraft](https://github.com/storytold/pdfcraft)
   (app: *Split*, or CLI; PdfCraft counts PDF pages from 1, so the cover is page 1):

   ```sh
   pdfcraft-cli split {name}_final.pdf --before 2 --out-dir cewe/
   ```

4. Upload both files on
   [CEWE's PDF upload page](https://www.cewe.ch/de/fotobuch/cewe-fotobuch-von-pdf-konfigurator.html).

### Other print services

Most print-on-demand services accept standard PDF with bleed. Adjust
`config.book.bleed_mm` if your provider requires a different bleed size.
The default 3 mm works for the majority of European providers.
