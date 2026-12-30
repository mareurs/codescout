---
kind: entry
status: fixed-verified
title: read_file on an image file answers 'non-UTF-8 data' and hints tree; it does not say that the harness's own reader shows images
closed: 2026-12-30
created: 2026-12-29
entry_kind: friction
friction_kind: other
log:
- '2026-12-29 inbox created codescout:badd7ed3-be0e-4e55-964c-b3a6262988bd'
- '2026-12-30 inbox -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
session: badd7ed3-be0e-4e55-964c-b3a6262988bd
severity: low
status_since: 2026-12-30
tool: read_file
---

A session asked read_file for a PNG screenshot (2026-12-29). The answer: "file contains non-UTF-8 data (binary file?)", hint "read_file only works with text files. Use tree to check file types." Neither names a way to view the image, so the call cost one turn before the session used the harness's native Read.

## Now

**Fixed on `experiments` (`d6c87375f`, branch `tool-hints-image-and-timeout`, commits `a77d588bc`, `9a12f7fbb`, `ea39232bd`), awaiting live install verification:** `read_file` now reports `"image file: codescout's read_file reads text only"`; `.png`, `.jpg`, `.jpeg`, `.gif`, and `.webp` point to the harness's native reader (e.g. `Read`), while formats `Read` refuses (`.bmp`, `.ico`, `.tiff`, `.tif`, `.heic`, `.heif`, `.avif`) and extensionless magic-byte images advise creating a `.png` copy first so the companion guard does not loop. UTF-8 `.svg` still reads as text.

## Closed

Live-verified on installed build fc5a08301 (2026-12-30): calling read_file on a PNG returned `error: "image file: codescout's read_file reads text only"` and `hint: "View it with your harness's native file reader (e.g. Read)."`
