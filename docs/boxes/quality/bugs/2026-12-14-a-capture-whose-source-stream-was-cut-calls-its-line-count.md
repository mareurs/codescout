---
kind: entry
status: fixed
title: A capture whose source stream was cut calls its line count the total
closed: 2026-12-14
created: 2026-12-14
entry_kind: bug
log:
- '2026-12-14 open created codescout:83f69e80-d732-4bda-b086-0ade997e270e'
- '2026-12-14 open -> fixed codescout:83f69e80-d732-4bda-b086-0ade997e270e'
severity: low
status_since: 2026-12-14
---

**Symptom:** a background `seq 1 1000000 | head -1` (server built from `712dede8f`) stores a capture whose last line reads `--- codescout: BUFFER TRUNCATED: 14139 of 14139 lines kept, 0 omitted. ...`. The marker says the buffer is truncated and in the same line says nothing is missing.

**Cause:** `store_capture` (`src/tools/run_command/output.rs`) sets `Truncation.total_lines` to the lines it read. When the source was cut (`source_cut`: the tee file at its bound, or a producer stopped by the filter's early exit), that count is a lower bound, and `truncation_marker` (`src/tools/output_buffer.rs`) printed it as the total. Before `712dede8f` the foreground hit it only for an endless producer into `head`; the background stop-tee made it the common case (`grep -m1`, `head`).

**Fix:** `Truncation` records `source_cut`; the marker then says `N of at least M lines kept: the stream went on past what was read`. `fit_streams` and the store-without-text path in `admit_locked` keep the flag on a re-cut.

**Tests:** `a_background_capture_cut_by_an_early_filter_is_marked_cut` asserts the "of at least" wording and no "0 omitted" (RED on the old marker: `14139 of 14139 lines kept, 0 omitted`); `a_source_cut_capture_names_its_count_a_lower_bound_through_a_recut` covers the pool re-cut.

**Fix commit:** `9cc79c8b0` on `fix/cut-marker-lower-bound`.

## Closed

Fixed by 9cc79c8b0, merged into experiments as 17d9faca5. Gate green: FMT/CLIPPY/LEAN/DEFAULT=0, Python 3368 passed. Ships with the next ./scripts/rb.sh.
