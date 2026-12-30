---
kind: entry
status: open
title: Exact search_by_description is not measured on a hybrid stack (dense and sparse)
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9d32b747-bd08-499d-bcae-e26b0c74690c'
status_since: 2026-12-30
---

**Left:** 4f0e06f5d made the dense leg of `search_by_description` exact and added a payload index on `language`. All figures come from a dense-only laptop. On a hybrid stack the dense leg only feeds the fusion, so the order and the time can differ.

**To do on a machine with the hybrid stack, after the update:**
1. Run `codescout index` once. It adds the index to the existing collection. Before that, a call in a project of 153k chunks took 167 ms against 70 on the laptop.
2. Compare the build before 4f0e06f5d with the one after it on the same questions: expected files seen, and p50 and p95 of a call.

**What stops it:** the session ran on the laptop, which has no sparse vectors.

**Done when:** the two figures are in `measures/semantic-search`, or the exact dense leg is limited to dense-only stacks because it costs too much.

## Relations

**Relates to:** [[2026-12-30-search-by-description-shows-no-document-of-one-project-the]]
