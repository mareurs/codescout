# A-008 — `edit_code(action="rename")` reports `textual_match_count: 0` while an old-name mention remains in a file it edited

- **Kind:** bug
- **Severity:** med
- **Surface:** `edit_code` (action `rename`), textual sweep
- **Date:** 2026-11-17
- **Build:** afac1bb72

**Did:** Python fixture `tests/fixtures/python-library`. Added a comment inside the function with `edit_file`:

```
    # duty_multiplier returns the flat rate
    return 1.15
```

Then `edit_code(action="rename", symbol="duty_multiplier", path="library/pricing/duties.py", new_name="duty_factor", workspace=<fixture root>)`, then `grep "duty_multiplier|duty_factor"` over the fixture. Reverted afterwards.

**Expected:** the reply's sweep section lists the comment (a textual mention of the old name), or states that it does not scan files the rename already edited.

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

**Repro:** 1/1, measured 2026-11-17 (a subagent saw the same with a docstring, a comment and a string).

**Measured:** 2026-11-17: the three calls above, output read.

**Root cause:** not read. Hypothesis: the sweep excludes files already edited by the rename.

**Evidence:** quoted above.

**Cost:** an agent that trusts `0` skips its own `grep` and leaves stale names in comments and docstrings.

**Known?** Related, not the same: `docs/issues/archive/2026-08-08-edit-code-rename-under-reaches-and-reports-ok.md` (fixed, introduced the sweep) and open `docs/issues/archive/2026-11-07-references-and-rename-textual-matches-rewrite-a-backslash-in-a-file-name.md` (same sweep, a path bug).

**Idea:** include edited files in the sweep and list remaining mentions with line numbers; if some files are excluded, say which and why (a zero must name its scope).
