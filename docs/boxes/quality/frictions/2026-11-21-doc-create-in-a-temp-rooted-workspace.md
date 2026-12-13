---
kind: entry
status: inbox
title: '`doc(create)` in a temp-rooted workspace'
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:764cde1f-06d2-45be-896e-ee2492e75b2e'
session: 764cde1f-06d2-45be-896e-ee2492e75b2e
severity: low
status_since: 2026-11-21
tool: doc
---

**Observed:** 18 rows, 6 sessions; 5 refusals in 3 s in one session (rows 226850 to 226856); the hint names `CODESCOUT_ALLOW_TEMP_WORKSPACE=1`, which an agent cannot set mid-session

**Why it waits:** Inputs are empty, so the intent is unknown. The gate protects the shared catalog.

Source: the Watchlist of the frictions ledger, moved on 2026-11-21.

## Now

2026-12-13, read on HEAD: `CODESCOUT_ALLOW_TEMP_WORKSPACE` appears nowhere in `src/`, `scripts/` or `bundled/`, and no code produces the refusal text "refusing to write an artifact rooted under the system temp dir ... shared persistent catalog": only the usage classifier (`src/usage/db.rs`, `artifact_rooted_in_temp`) and a test fixture still carry it. So the hint this entry complains about is gone. Not tested live (a temp-rooted `doc create` would write to the shared catalog). Next: run one `doc create` from a temp-rooted workspace against an isolated catalog; if it succeeds or refuses with a new text, close this entry fixed-verified and drop the dead classifier branch.
