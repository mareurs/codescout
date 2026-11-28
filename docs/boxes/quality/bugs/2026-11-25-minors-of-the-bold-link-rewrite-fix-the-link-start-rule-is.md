---
kind: entry
status: fixed
title: 'minors of the bold-link rewrite fix: the link-start rule is shared only in a comment'
closed: 2026-11-28
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
status_since: 2026-11-28
---

Found by the scoped re-review of 2dbc20a11 (no Critical or Important finding).

- `link_begins_after` (files.rs:868) is used by `rewrite_file_links`, but `unresolved_links` (files.rs:~1224) still does its own `trim_start_matches('*')`. The two agree today (2,000,000 fuzz strings, 0 mismatches), but nothing makes them change together. Guard: a test that feeds `rewrite_file_links` output back through `unresolved_links` (old key resolves to nothing, new key resolves).
- The new test (files.rs:2091-2103) does not cover the box-dir form in bold (`**docs/boxes/a/a/files/k/x**`) or bold after a delimiter (`(**files/k/a**)`). Both behave correctly; this is a coverage gap.
- The edited doc-comment line at files.rs:1214 runs past 100 columns; rustfmt does not wrap comments.

## Closed

Fixed in 4b9e942e9 (patch-id 621ce2fbdf72), 95a806200 (patch-id 5087a515506c) on experiments, reviewed by an Opus reviewer and green in the gate: Fixed finding 1 and finding 2 in src/cli/boxes/files.rs. The git_in closure in the_note_of_the_append_judges_an_untracked_or_deleted_gitignore_against_head now passes `-c commit.gpgsign=false -c core.hooksPath=/dev/null`. The unresolved_links doc comment is reflowed to 100 columns. Findings 3 and 4 
