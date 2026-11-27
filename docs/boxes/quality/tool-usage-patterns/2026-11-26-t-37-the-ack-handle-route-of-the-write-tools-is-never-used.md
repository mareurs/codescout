---
kind: entry
status: open
title: 'T-37: the @ack handle route of the write tools: its use is not visible in the record'
created: 2026-11-26
entry_kind: observation
log:
- '2026-11-26 open created codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
- '2026-11-26 edited:title codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
status_since: 2026-11-26
---

**Tool:** `create_file`, `edit_file`, `edit_code` refusals that mint an `@ack_*` handle in the error text: `target_already_exists`, `write_blocked_read_only`, and the `shrink_guard_blocked` answer.

**Session:** 056cf764-1d6d-4f1f-96af-91404e71612b, 2026-11-26. Instrument: `docs/boxes/quality/probes/files/2026-11-26-which-guards-hold-refuse-or-redirect-a-call-and-in-which/probe_ack_gates.py --all`.

**Correction 2026-11-26 (verdict changed from `wrong-tool` to `debatable`).** The count of 0 redemptions is a blind spot of the probe, not a measurement of non-use. A write replayed by handle is recorded in `usage.db` as the ORIGINAL stored input plus the pinned `"workspace"`, never as an `ack` key: the replay of `create_file(ack="@ack_19a61227")` in this session is row 472989, 49 characters longer than the refused row 472988, and the extra text is `,"workspace":"/home/marius/work/claude/codescout"`. `redeemed_handle` in `docs/boxes/quality/probes/files/2026-11-26-which-guards-hold-refuse-or-redirect-a-call-and-in-which/probe_ack_gates.py` looks for `ack`, `command` or `path`, so it cannot see a write replay. A resend with `workspace=` has the same shape (rows 468656 and 470529/470530), so the two routes cannot be told apart from the record. What the data does show: 772 `create_file` calls sent `overwrite=true` up front, so for `overwrite` agents often skip the handle. For `read-only` and `worktree` the handle or `workspace=` carries the call after the refusal. Open question: how many replays use the handle. Measuring it needed a marker in the record (the replay row keeps the handle it redeemed), not a better query. **Marker added 2026-11-27** in commit 44b842393: a binary that has it keeps the `ack` in the replay row, so `redeemed_handle` counts real replays for those rows only. Re-run the probe split by `codescout_sha` (ancestor of 44b842393) once sessions have rebuilt; the first useful read is about 2 weeks after the rebuild.

**Verdict:** `debatable`. **Severity:** `low`.

**Observed.** Redemptions by handle: `overwrite` 0 of 67 handles, `read-only` 0 of 138, `shrink` 0 of 9. A query over `.codescout/usage.db` for any `ack` key in `input_json` returned no row. In that database, 19 calls within the next three calls of a `target_already_exists` refusal sent `overwrite=true`. 772 `create_file` calls sent `overwrite=true` up front. 103 gate rows have no `input_json`, so the counts are floors.

**Ideal.** One override for each guard, and it is the flag the agents already send. Remove the handle and its sentence from the hint, together with the store that holds the replay.

**Prompt gap.** The refusal text teaches a call that agents do not make: `call create_file(ack="@ack_…") and send nothing else`.
