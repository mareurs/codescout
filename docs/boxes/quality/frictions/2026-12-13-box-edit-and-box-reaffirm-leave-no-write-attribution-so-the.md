---
kind: entry
status: fixing
title: box edit and box reaffirm leave no write attribution, so the commit guard refuses their files as another session's
created: 2026-12-13
entry_kind: friction
friction_kind: other
log:
- '2026-12-13 inbox created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-23 inbox -> fixing codescout:e5956d9d-04cb-4468-ab12-6c7c5ea3b5a2'
session: 7b72cbf1-39c2-4d0c-844c-d4d81f0705a3
severity: low
status_since: 2026-12-23
tool: box edit
---

## Evidence (auto)

- row 576699 · edit_file · edit_stale_match · 2026-12-13 06:48:50.952 · edit[1]: old_string not found in docs/boxes/context-engineering/context-map/readme.md — hint: Batch aborted — no changes written. Copy the actual bytes shown (or from read_file) and retry. Line numbers count th

## Now

Fixed in commit `ddf54e928` (`patch-id` `152c4cf68e0c4774dad2d7facbc0cb3766fc0623`, landed locally on `experiments`, not pushed). `codescout box` write verbs now record normalized, deduplicated repo-relative `written_paths` on `call:box` rows in `usage.db` (including exit-1 partial writes; omitted when empty and never emitted for `scratch`), and `scripts/post-index-change-stage-log.sh::fw_prefetch()` matches `call:box` rows with a valid `written_paths` JSON array guarded by `project_root`. Verified: `366/366` targeted Rust unit tests (`usage`, `record`, `write`, `promote`, `end`), `cargo clippy -j 1 --lib --bins --tests -- -D warnings` (0 warnings), and `tests/hooks-discrimination.sh` (`15/15` new `call:box written_paths` assertions; `505/507` total, the 2 failures being env-only live-owner checks against stale inherited `CLAUDE_CODE_SESSION_ID`). Awaits `./scripts/rb.sh` rebuild and live replay on the rebuilt binary before closing as `fixed-verified`.
