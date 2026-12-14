---
kind: entry
status: in-force
title: 'Box core part 1: Part-2 prerequisites (do these before add/now/edit/close)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- **Open view omits four declarations.** `src/cli/boxes/open.rs` prints title, kinds, fields, statuses and initial status. `hot_cap`, `stale_after`, `commit` and `exit_when` (spec §7) are not printed, and the readme diet needs them.
- **Four functions re-classify one call:** `asks_for_help`, `wants_json`, `answer_of` and `usage_input` in `src/cli/boxes/mod.rs`. Every fix round of Tasks 4 to 6 was drift between them (trailing `--json`, help spellings). Parse one `Call` value once in `evaluate_run` (about 150 lines). Consider moving `usage_input` and `record_box_run` into `src/cli/boxes/usage.rs` before frictions plan B Task 3 edits them.
- **The card is written to process stdout inside `evaluate_run`** for script verbs and `check` (a side effect). Pass a `&mut dyn Write`, as `check_box` does. The text-mode `check` first-call path has no test.

**Checked 2026-12-14:** part 2 is shipped (add, now, close and the other verbs exist in `src/cli/boxes/`). Point 1 is done: `open.rs` now prints `hot_cap`, `stale_after` and `exit_when`. Point 2 is still open: `asks_for_help`, `wants_json`, `answer_of` and `usage_input` are still four functions in `src/cli/boxes/mod.rs`. Point 3 was not checked.

**Part of:** [[box-core-part-1-what-was-deferred-what-costs-what-2026-11-21]]
