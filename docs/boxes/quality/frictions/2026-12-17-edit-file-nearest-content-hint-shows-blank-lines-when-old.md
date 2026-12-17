---
kind: entry
status: fixing
title: 'edit_file Nearest content hint shows blank lines when old_string holds a blank line: a tie goes to the first window'
created: 2026-12-17
entry_kind: friction
friction_kind: other
log:
- '2026-12-17 inbox created codescout:45436b46-5cf4-42a6-a1e6-8f339fab7786'
- '2026-12-17 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
session: 45436b46-5cf4-42a6-a1e6-8f339fab7786
severity: low
status_since: 2026-12-17
tool: edit_file
---

Probe 2026-12-17 on the live server: old_string `    a();\n\n    b();` against a file with `    a();` and `    b();` on adjacent lines (no blank line between). The refusal said `Nearest content at lines 6-8:` and printed `}` and two blank lines. The real near miss sat at lines 13-14.

Cause (read in `src/tools/edit_file/mod.rs`, `nearest_window_hint`, line 235): a window scores one point per line equal after trim, and `score > b` is strict, so on a tie the first window wins. A blank line of `old_string` equals every blank line of the file, so a window of blank lines ties with the real match at score 1.

Effect: the agent gets a hint that names the wrong place. The same call with 3 blank lines against 4 (`}\n\n\n\n/// Whether ...`) printed lines 6-10 and cut the `///` line off.

**Fixed 2026-12-17:** branch `fix/friction-wave-5`, commit 01b037032, merged into experiments at 378b707c8. A blank line of old_string scores nothing and a window that shares only blank lines gives no hint. Tests: `the_nearest_window_is_the_one_with_text_in_common_not_a_run_of_blank_lines`, `a_window_that_shares_only_blank_lines_is_no_hint`. Not yet re-measured with scripts/friction-probe.py.

Idea, not tested: do not count blank lines in the score, or count them with less weight than a non-blank line. This is the cheap first step of the near-miss design in `2026-12-17-a-near-miss-old-string-is-applied-as-a-merge-of-the-agent-s`.


## Evidence (auto)

- row 623533 · edit_file · edit_stale_match · 2026-12-17 06:09:01.118 · edit[0]: old_string not found in <path> Nearest content at lines 6-8: } — hint: Batch aborted — no changes written. Copy the ac
- row 623532 · edit_file · edit_stale_match · 2026-12-17 06:09:00.555 · edit[0]: old_string not found in <path> Nearest content at lines 6-10: } — hint: Batch aborted — no changes written. Copy the a
