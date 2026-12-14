---
kind: entry
status: open
title: 'Box core: four functions classify one call, and four prerequisites of part 2 were not all done'
created: 2026-12-14
direction: box
entry_kind: residual
log:
- '2026-12-14 open created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
source: knowledge/reference box-core-part-1-part-2-prerequisites-do-these-before-add-now
status_since: 2026-12-14
---

`asks_for_help`, `wants_json`, `answer_of` and `usage_input` are still four separate functions in `src/cli/boxes/mod.rs` (lines 672, 682, 740 and 1216, checked 2026-12-14). The note of 2026-11-21 says every fix round of Tasks 4 to 6 of box core part 1 was drift between them (a trailing `--json`, help spellings), and that one `Call` value should be parsed once in `evaluate_run` (about 150 lines).

Also from that note and not checked on 2026-12-14: for script verbs and `check`, the card is written to process stdout inside `evaluate_run` as a side effect, and the text-mode `check` first-call path has no test.

Done since: part 2 is shipped, and `open.rs` prints `hot_cap`, `stale_after` and `exit_when`.

**Done when:** one function parses a call once, or the operator decides to keep the four.
