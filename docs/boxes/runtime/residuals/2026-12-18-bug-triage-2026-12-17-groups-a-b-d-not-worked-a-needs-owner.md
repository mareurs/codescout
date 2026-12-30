---
kind: entry
status: done
title: 'Bug triage 2026-12-17: groups A, B, D not worked; A needs owner decisions'
closed: 2026-12-30
created: 2026-12-18
entry_kind: residual
log:
- '2026-12-18 open created codescout:83373140-65e2-44d4-93d2-a4118af51a70'
- '2026-12-30 open -> done codescout:cb639ab8-c5d6-4286-b936-ff79c6861737'
status_since: 2026-12-30
---

Done: group C (landed bugs) verified on HEAD 0fb7ddf6d with a full `cargo nextest run --lib --no-default-features` (13210 passed); 8 entries closed fixed in e742e401c.
Left landed on purpose: codescout-embed (waits for release publish), codex-threads (activate half unverified), doctor-scope-repo (only planning half fixed, Tests added N/A), box-add-windows-verbatim (test runs only under Wine).
Group A has no TDD-ready bug without an owner decision: usage.db concurrent rows (lock holder unidentified), box-verb state_dir (choose a or b; the guard test passes on HEAD now), door/py member rows (direction undecided, not reproduced), edit_stale_match (open question: apply a unique near-miss >= 0.95?), four response-shape (relevance floor deferred by the maintainer), shared-tracker commit (advisory in scripts/pre-commit-run.sh not built).
Group B (flaky tests) all passed in one full lib run: not reproduced. Group D (8 zombies) not tried.
Next: ask the operator for the decisions above, or try to reproduce group D.

**Promoted from:** scratch box of session 966ccd7c-c443-48a4-8f56-f284200a07d6, entry 2026-12-17-bug-triage-2026-12-17-groups-a-b-d-not-worked-a-needs-owner (moved by the root view of session 7a05134e-577a-4158-9663-f8a22cba03d2)

## Closed

Superseded as a list: codescout-embed, codex-threads and the state-folder bug are fixed; the other bugs it names have their own entries in quality/bugs, and the owner decisions are in [[2026-12-28-state-dir-bug-fixed-by-box-save-state-e8510bd26-merged]].
