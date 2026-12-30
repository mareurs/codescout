---
kind: entry
status: open
title: Decide whether read_file on a PDF should also point to the harness's native reader
created: 2026-12-30
direction: code-mode
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: tool-hints-image-and-timeout
status_since: 2026-12-30
---

After `tool-hints-image-and-timeout` (`d6c87375f`), `read_file` on a `.pdf` still returns the generic `"file contains non-UTF-8 data (binary file?)"` + `tree` hint rather than pointing to the harness's native reader (which in Claude Code / Antigravity can read PDFs).

**Next step:** Verify which supported harnesses read `.pdf` natively (and whether any companion PreToolUse hook redirects `.pdf` back to `codescout`), then decide whether `.pdf` should get a native-reader hint in `src/tools/read_file.rs`.
