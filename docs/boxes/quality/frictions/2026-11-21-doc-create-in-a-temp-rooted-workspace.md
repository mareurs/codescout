---
kind: entry
status: fixed-verified
title: '`doc(create)` in a temp-rooted workspace'
closed: 2026-12-13
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:764cde1f-06d2-45be-896e-ee2492e75b2e'
- '2026-12-13 inbox -> fixed-verified codescout:e9c710d3-2133-418f-9ac9-90446b88c0c1'
session: 764cde1f-06d2-45be-896e-ee2492e75b2e
severity: low
status_since: 2026-12-13
tool: doc
---

**Observed:** 18 rows, 6 sessions; 5 refusals in 3 s in one session (rows 226850 to 226856); the hint names `CODESCOUT_ALLOW_TEMP_WORKSPACE=1`, which an agent cannot set mid-session

**Why it waits:** Inputs are empty, so the intent is unknown. The gate protects the shared catalog.

Source: the Watchlist of the frictions ledger, moved on 2026-11-21.

## Now

2026-12-13, read on HEAD: `CODESCOUT_ALLOW_TEMP_WORKSPACE` appears nowhere in `src/`, `scripts/` or `bundled/`, and no code produces the refusal text "refusing to write an artifact rooted under the system temp dir ... shared persistent catalog": only the usage classifier (`src/usage/db.rs`, `artifact_rooted_in_temp`) and a test fixture still carry it. So the hint this entry complains about is gone. Not tested live (a temp-rooted `doc create` would write to the shared catalog). Next: run one `doc create` from a temp-rooted workspace against an isolated catalog; if it succeeds or refuses with a new text, close this entry fixed-verified and drop the dead classifier branch.

## Closed

Verified on 2026-12-13 at HEAD 8b63932b0. In a scratch git repository under a temp dir (TMPDIR set to a scratchpad folder, the repository inside it), `codescout call doc '{"action":"create",...}'` returned `{"key":"b","rel_path":"docs/b.md"}` and wrote the file. No refusal and no `CODESCOUT_ALLOW_TEMP_WORKSPACE` hint appeared. The shared catalog `~/.local/share/librarian/catalog.db` held no row for the probe path afterwards (read-only query), so the write went to the checkout's own derived index. `CODESCOUT_ALLOW_TEMP_WORKSPACE` appears nowhere in `src/`, `scripts/` or `bundled/`. The classifier branch `artifact_rooted_in_temp` in `src/usage/db.rs` stays: a family list and a test pin it, and this checkout's usage database holds no row with the old text, so removing it gains nothing.
