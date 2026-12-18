---
kind: entry
status: fixed-verified
title: '`write_scope_denied` on `edit_code` while `edit_file` on the same path succeeded'
closed: 2026-12-18
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:764cde1f-06d2-45be-896e-ee2492e75b2e'
- '2026-12-18 inbox -> fixed-verified codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: 764cde1f-06d2-45be-896e-ee2492e75b2e
severity: low
status_since: 2026-12-18
tool: edit_code
---

**Observed:** 13 rows, 9 sessions; row 296252 against row 296251, 0.5 s apart

**Why it waits:** No scope-guard difference found in the call sites; whether row 296251 wrote the file is unverified (see [[quality-frictions:FR-6]]).

Source: the Watchlist of the frictions ledger, moved on 2026-11-21.

## Now

2026-12-08: the cause was real and a peer removed it today. Until then `edit_code` refused an out-of-root write with `write denied ... Call approve_write(...)`, while `edit_file` and `create_file` answered with an `@ack_*` handle through `resolve_write_or_capture`; the 12 `edit_code` rows of usage.db (2026-11-09 to 2026-11-26) all carry that refusal. Fix: `fae695bf0` (`feat(edit_code): an out-of-root write answers with an @ack_* handle, like edit_file and create_file`; `pending_out_of_root` in `src/tools/symbol/edit_code.rs`; `rename` still refuses, by design). Not verified live: this session's root was already approved, so a probe wrote instead of answering with a handle (reverted). Close as fixed-verified after `scripts/friction-probe.py` shows no `edit_code` refusal of this kind after the fix.

## Closed

Re-measured 2026-12-18: fix fae695bf0 is an ancestor of experiments and of the installed binary bb40a5ffc. usage.db holds an out-of-root edit_code answered with an ack handle on build a42b425bf (contains fae695bf0), where the old build refused with 'write denied ... approve_write'.
