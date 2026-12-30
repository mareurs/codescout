---
kind: entry
status: done
title: tests/result_caps.rs pins the line of a call in symbols.rs, so an unrelated edit of that file turns experiments red
closed: 2026-12-30
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9d32b747-bd08-499d-bcae-e26b0c74690c'
- '2026-12-30 open -> done codescout:9d32b747-bd08-499d-bcae-e26b0c74690c'
status_since: 2026-12-30
---

**Seen 2026-12-30:** `truncation_sites_reach_the_real_corpus` looks for `.truncate(` at a literal line of `src/tools/symbol/symbols.rs`. d7e3c0f64 moved the call from line 83 to 85, its targeted checks did not run this suite, and `experiments` was red until 3335acbfd. The pin was moved three times this month: 571a17ce9, 0ca3524d7, 3335acbfd.

**Fix shape:** the test reads the file, finds the line that holds `sorted.truncate(BY_FILE_CAP)`, and asks that the scan reports that line. It then still proves that the scan reaches production code, and a moved line does not matter. The drain pin on `reindex_derived.rs` in the same test has the same weakness.

**What stops it:** nothing; it is outside the search work that found it.

## Closed

Fixed in 9e8ea065f: both pins of `truncation_sites_reach_the_real_corpus` (symbols.rs and embedding.rs) find their line by the text of the call, through `only_line_holding`. Seven mutations checked: moved lines stay green, a stale pin and a broken scan fail with different messages.
