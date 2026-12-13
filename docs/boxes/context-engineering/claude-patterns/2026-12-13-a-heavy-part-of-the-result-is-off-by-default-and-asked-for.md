---
kind: entry
status: open
title: A heavy part of the result is off by default and asked for by a flag
codescout: has
created: 2026-12-13
entry_kind: pattern
layer: disclosure
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
marked_by: none
retrieved: 2026-12-13
source: chrome-devtools/click, fill, take_snapshot, evaluate_script
status_since: 2026-12-13
surface: tool-schema
---

**Valid:** dated 2026-12-13

**Quote:** `includeSnapshot`: "Whether to include a snapshot in the response. Default is false." `take_snapshot`: "Prefer taking a snapshot over taking a screenshot." `waitForStableDom`: "Pass false if the script only reads data."

**Pattern:** opt-in payload, and text in place of pixels.

**codescout:** has. `symbols` has `include_body` (default false) and `detail_level`.
