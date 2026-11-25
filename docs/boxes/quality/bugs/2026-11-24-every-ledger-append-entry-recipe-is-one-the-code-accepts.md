---
kind: entry
status: fixed
title: 'every_ledger_append_entry_recipe_is_one_the_code_accepts fails on experiments in the lean and default lanes: the scanner finds 0 mentions of one call form'
closed: 2026-11-24
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:ff325b62-5287-4318-9995-60cd55853f6a'
- '2026-11-24 open -> fixed codescout:ff325b62-5287-4318-9995-60cd55853f6a'
severity: medium
status_since: 2026-11-24
---

**Summary:** `librarian::tools::append_entry::taxonomy_recipes::every_ledger_append_entry_recipe_is_one_the_code_accepts` is red in the lean and the default lane of `./scripts/gate.sh`, so the gate is red for every session that runs it.

**Symptom:** `append_entry.rs:5204`: "the scanner found no ledger, or lost a whole call shape — this is not a clean corpus. examined 49 ledger(s) under `docs/trackers`: 26 prose call(s), 5 params call(s), 0 mention(s) of the form". The same message in both lanes, and in a targeted run (`cargo test --lib every_ledger_append_entry_recipe`).

**Reproduction:** Run the targeted test in a detached worktree at 23791b509 (`experiments` before the sprint-box commits, which touch no file under `docs/trackers`). It fails with the message above. So the failure is on the base, not from the sprint-box work.

**Root cause:** not found. The message says the scanner counted 0 mentions of one form, and the test wants at least one. Which form, and which document held the last mention, was not read.

**Fix:** not done. Start at `append_entry.rs:5204` and the scan above it, then `git log -S` on the last document that held the form.

**Found by:** the gate run of the sprint-box branch, 2026-11-24.

## Closed

Fixed in 1c154ef35 (patch-id d312918a0a14). Root cause: 8511ad207 archived bug-fix-session-log.md, the only live ledger holding a bare `doc(action="append_entry", …)` mention. The scanner reads only docs/trackers/*.md, so mentions fell to 0 and the corpus canary `mentions > 0` failed. The real-corpus assertion no longer requires a mention; the synthetic scans in the same module still pin that a mention is counted. Gate green on all lanes at 670b4b23d.
