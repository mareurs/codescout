---
kind: entry
status: open
title: 'T-37: the @ack handle route of the write tools is never used; agents send the flag'
created: 2026-11-26
entry_kind: observation
log:
- '2026-11-26 open created codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
status_since: 2026-11-26
---

**Tool:** `create_file`, `edit_file`, `edit_code` refusals that mint an `@ack_*` handle in the error text: `target_already_exists`, `write_blocked_read_only`, and the `shrink_guard_blocked` answer.

**Session:** 056cf764-1d6d-4f1f-96af-91404e71612b, 2026-11-26. Instrument: `scripts/probe_ack_gates.py --all`.

**Verdict:** `wrong-tool`. **Severity:** `low`.

**Observed.** Redemptions by handle: `overwrite` 0 of 67 handles, `read-only` 0 of 138, `shrink` 0 of 9. A query over `.codescout/usage.db` for any `ack` key in `input_json` returned no row. In that database, 19 calls within the next three calls of a `target_already_exists` refusal sent `overwrite=true`. 772 `create_file` calls sent `overwrite=true` up front. 103 gate rows have no `input_json`, so the counts are floors.

**Ideal.** One override for each guard, and it is the flag the agents already send. Remove the handle and its sentence from the hint, together with the store that holds the replay.

**Prompt gap.** The refusal text teaches a call that agents do not make: `call create_file(ack="@ack_…") and send nothing else`.
