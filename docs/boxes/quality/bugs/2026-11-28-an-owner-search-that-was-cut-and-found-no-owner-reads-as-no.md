---
kind: entry
status: fixed
title: An owner search that was cut and found no owner reads as no lock owner in a provenance fence refusal
anchors:
- src/tools/native_provenance_fence/holders.rs#render sha256:83b5d5ef9387331324e3c7d51763d7ee359c666691494ce7c475d910147dce08
closed: 2026-11-28
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:40319392-8617-4398-a098-928546ea9349'
- '2026-11-28 open -> landed codescout:40319392-8617-4398-a098-928546ea9349'
- '2026-11-28 landed -> fixed codescout:40319392-8617-4398-a098-928546ea9349'
status_since: 2026-11-28
---

**Summary.** `render` in `holders.rs` ignored `owners_cut` when the owner list was empty. A `/proc/<pid>/fd` scan that hit its bound before the first owner then produced a refusal with no owner line, which reads as "no process holds the lock". The open-process half already said "stopped early and found none".

**Symptom.** `render(&[(42, Some("sleep"))], false, &[], true)` returned `(open in pid 42 (sleep); a process started inside a fenced call keeps the lock after the call ends)` with no sign that the owner search was cut.

**Reproduction.** On `experiments` f2c3d78c1, in worktree `.worktrees/provenance-owner-cutoff-20261126` (same `holders.rs` as `experiments`): `scripts/with-slot.sh cargo test --lib -- native_provenance_fence::holders::tests::render_reports_an_owner_scan_cutoff_with_no_owner_records` fails at `holders.rs:384`. The real path is `render_observation`: `owners_from_open_descriptors` returns `(found, cut)` with `found` empty and `cut` true.

**Root cause.** `holders.rs` `render`: `owners_cut` was read only inside `if !owners.is_empty()`.

**Evidence.** The test failed before the fix (4 other `render_*` tests passed) and the 20 `native_provenance_fence` tests pass after it.

**Fix.** Commit 3a924aba6 (patch-id c7739fa61cc131488e68119559c0aedb8f6419fe) on branch `fix/provenance-owner-cutoff-20261126`, not in `experiments` yet. It adds an `else if owners_cut` branch that says "the search for lock owners stopped early and found none".

**Tests added.** `holders.rs` `render_reports_an_owner_scan_cutoff_with_no_owner_records`. Codex thread 01a21546-0d62-74f3-8aec-7b6d78ba5f21 wrote it at 2026-11-26 19:32Z; its turn then stalled and the test stayed uncommitted in the worktree.

**Resume.** Integrate 3a924aba6 into `experiments` (cherry-pick), then run `codescout box bugs provenance <entry> <sha>` and close the entry.

## Fix provenance

- **SHA:** `79139ff23dbfd31182b81e46ed95fd7f9f8fb465` (`experiments`)
- **patch-id:** `c7739fa61cc131488e68119559c0aedb8f6419fe`

## Closed

Fixed by 79139ff23 on experiments (patch-id c7739fa61cc131488e68119559c0aedb8f6419fe). The test failed before the change and passes after it. The full gate passed on the rebased branch (FMT, CLIPPY, LEAN, DEFAULT all exit 0; 14830 nextest tests, 2854 Python tests).
