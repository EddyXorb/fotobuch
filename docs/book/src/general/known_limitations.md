# Known Limitations

- **photo weights are not respected cross-page-wise** — will maybe be addressed in a future version
- **text labels below photos/at the beginning of a new photo group are not supported** — will be added in a future version
- **moving pages with an inside bleed lays out later pages again** — when
  `bleed_inside_mm` differs from `bleed_mm`, splitting, combining, moving,
  inserting or deleting pages moves the following pages to the other side of the
  spine. Every auto page that changes side gets a new layout at the next build.
  Manual pages keep their slots, including the bleed of their old side.

## What fotobuch deliberately does not do

- **No mixed page sizes** within one project.
- **No image editing** (cropping, colour correction, rotation). Prepare your
  photos beforehand.
