---
kind: entry
status: fixed
title: edit_code rename reports textual_match_count 0 while a mention of the old name remains
build: afac1bb72
closed: 2026-11-17
created: 2026-11-17
entry_kind: bug
log:
- '2026-11-17 open created codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-17 open -> known codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-17 known -> fixed codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
severity: med
status_since: 2026-11-17
surface: edit_code action rename, textual sweep
---

Source: Albert's batch `albert-feedback-2026-11-part2`, finding A-008, reported 2026-11-17.

**Did:** Python fixture `tests/fixtures/python-library`. Added a comment inside the function with `edit_file` (`# duty_multiplier returns the flat rate`). Then `edit_code(action="rename", symbol="duty_multiplier", path="library/pricing/duties.py", new_name="duty_factor", workspace=<fixture root>)`, then `grep "duty_multiplier|duty_factor"` over the fixture. Reverted afterwards.

**Expected:** The sweep section lists the comment as a textual mention of the old name. Or it states that it does not scan files the rename already edited.

**Got:**

```
{"status":"ok","old_name":"duty_multiplier","new_name":"duty_factor",
 "files_changed":2,"total_edits":2,
 "textual_matches":[],"textual_match_count":0,"textual_matches_shown":0,
 "textual_files_total":0,"textual_files_truncated":false,"sweep_skipped":false, …}
```

and the `grep` afterwards:

```
duties.py:4:  def duty_factor() -> float:
duties.py:6:  # duty_multiplier returns the flat rate
__init__.py:9: from library.pricing.duties import duty_factor as apply_duty
```

`sweep_skipped` is `false` and the match list is empty, so the reply reads as "nothing else mentions the old name". The mention is in a file the rename itself edited.

**Repro:** 1/1 (a subagent saw the same with a docstring, a comment and a string).

**Root cause:** Not read. Albert's hypothesis: the sweep excludes files the rename already edited.

**Re-check 2026-11-17 (server build `325a43f86`):** reproduces. The reply had `textual_match_count: 0` while `# duty_multiplier returns the flat rate` remained in the edited file. Filed as `docs/issues/archive/2026-11-17-edit-code-rename-reports-textual-match-count-0-while-a-mention-remains.md`.

**Fixed:** 2026-11-17 at `7eab3a15d` (patch-id `f9c0fb70b38f`). The sweep after a rename also scans the files the rename edited, so `textual_matches` and `textual_match_count` name a leftover mention there. Issue: `docs/issues/archive/2026-11-17-edit-code-rename-reports-textual-match-count-0-while-a-mention-remains.md`. The sweep function is unit-tested; its call in `do_rename` was read, not run.

**Verified live:** 2026-11-17 on server build `60382d8d6`, Python fixture: after the rename, `textual_match_count` is 1 and `textual_matches` names `library/pricing/duties.py` line 6 (the comment). This supersedes "read, not run" above.

**Cost:** An agent that trusts `0` skips its own `grep` and leaves stale names in comments and docstrings.

**Known?** Related, not the same: `docs/issues/archive/2026-08-08-edit-code-rename-under-reaches-and-reports-ok.md` (fixed; introduced the sweep) and `docs/issues/archive/2026-11-07-references-and-rename-textual-matches-rewrite-a-backslash-in-a-file-name.md` (open; same sweep, a path bug). The class is a zero that does not name its scope: `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`.

**Idea:** Include edited files in the sweep and list remaining mentions with line numbers. If some files are excluded, say which and why.
