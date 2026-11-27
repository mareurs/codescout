---
kind: entry
status: fixed-verified
title: 'box migrate: the line numbers of a by-hand fix are off by one'
closed: 2026-11-27
created: 2026-11-25
entry_kind: friction
friction_kind: other
log:
- '2026-11-25 inbox created codescout:e92f6828-30de-424b-8042-683a37e13e68'
- '2026-11-27 inbox -> fixed-verified codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
session: e92f6828-30de-424b-8042-683a37e13e68
severity: low
status_since: 2026-11-27
tool: codescout box migrate
---

The by-hand list names a line for each fix. The line was one off in the runs of 2026-11-25, so the operator read the neighbouring line first.

## Closed

Fixed by 73ac446c8. Cause, reproduced: the lifetime: line of a readme and the archived: line of an archived entry were inserted after rewrite_text had counted the by-hand lines, so each by-hand line named a line of the text before the run, one above the line in the moved file (:6 for :7, :5 for :6). The line is now inserted first; the rewriter does not touch frontmatter, so the written text is the same. Tests: a_by_hand_line_is_a_line_of_the_file_the_run_leaves and a_by_hand_line_of_a_readme_is_a_line_of_the_readme_the_run_leaves, both red on the old order, green now; lifecycle::relayout and cli::boxes::migrate 41 passed. Not checked: the files of 2026-11-25 itself, which I did not have; the cause fits the one-off they report but I did not see their output.
