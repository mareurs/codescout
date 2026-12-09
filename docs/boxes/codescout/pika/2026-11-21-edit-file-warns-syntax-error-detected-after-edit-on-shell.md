---
kind: entry
status: landed
title: '`edit_file` warns `syntax error detected after edit` on shell edits that pass `bash -n`: 3 of 3 warnings were false'
closed: 2026-11-21
created: 2026-11-21
entry_kind: friction
status_since: 2026-11-21
archived: 2026-11-28
---

### U-59 — `edit_file` warns `syntax error detected after edit` on shell edits that pass `bash -n`: 3 of 3 warnings were false

**Valid:** dated 2026-11-21

**When:** 2026-11-21, session `22ef6ed8`, three edits to bash files.

**Pattern:** the result carries `warning: syntax error detected after edit — file may be malformed`. `bash -n` on the same file passed after each one (`SYNTAX-OK`). Larger batch edits to the same files gave no warning.

**The three edits:** (1) in `scripts/slot-pool.sh`, one line replaced by `[ -z "$RAM_SKIP" ] || { echo "$RAM_SKIP" >&2; gate_pool_event ...; }` followed by `;;`; (2) in `tests/gate-slot.sh`, a trailing expected value changed from `"0"` to `"1"` after `grep -c '...' )"`; (3) in `scripts/slot-pool.sh`, an `if` branch that adds the redirection `{SLOT_FD}>&- &`.

**Cost:** one extra `bash -n` call each. The larger risk: a warning that is wrong every time teaches the reader to skip it, and the day it is right it is skipped.

**Severity:** low.

**Status:** fixed in `466646394`.

**Root cause (verified):** the warning comes from `crate::ast::has_syntax_errors`, a tree-sitter parse of the whole file. tree-sitter-bash mis-parses valid constructs such as `$((10#$x))` and `${V:+$V;}`, so a file that holds one of them reports an error before and after every edit. `finalize_edit_content` already classified that case as `Clean`, but `perform_edit` ran its own check and ignored the classification.

**Fix:** `perform_edit` warns only when `finalize_edit_content` returns `Introduced`, or when the edit breaks indentation that was clean before it. Red test `edit_file_stays_silent_on_a_file_tree_sitter_already_cannot_parse` (fixture: the real `slot_stamp_older_than` block of `slot-pool.sh`), guard `edit_file_still_warns_when_an_edit_breaks_a_bash_file_that_parsed`. Gate: every lane exit 0.

**Batch half, verified 2026-11-21 by reading `EditFile::call`:** the `edits[]` branch applied every edit to an in-memory copy, wrote once and answered a bare `"ok"`. It never called `finalize_edit_content` or `has_syntax_errors`, so a batch that broke a file gave no warning at all. The "larger batch edits gave no warning" observation above was that, not the pre-existing-error rule.

**Batch fix in `4b27398d5`:** `edit_broke_syntax(path, before, after)` applies the same rule as the single edit (a parse error the file did not have, or newly broken Python indentation). The batch keeps a copy of the original, checks before the write, writes anyway, and adds `warning` to the answer next to the `replaced` counts when `replace_all` was used. One `SYNTAX_WARNING` text serves both paths. Tests, red before the change: `a_batch_that_breaks_a_bash_file_that_parsed_warns_and_still_writes` and `a_batch_warning_keeps_the_replaced_counts_of_its_replace_all_edits`; guard `a_batch_on_a_file_tree_sitter_already_cannot_parse_stays_silent`. Not done: the batch does not try the escape-decoding repair that the single edit tries (`finalize_edit_content`), so a batch whose `new_string` holds literal `\n` escapes is written as given.
