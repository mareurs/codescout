---
kind: entry
status: inbox
title: call:box usage rows store no output, so a box fix whose fixed behavior is a success answer cannot be verified from usage.db, and the fixed-verified rule names only friction-probe.py
created: 2026-12-18
entry_kind: friction
friction_kind: missing-capability
log:
- '2026-12-18 inbox created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: ed4fc7b4-ee55-4681-b51b-c8fc01684e32
severity: med
status_since: 2026-12-18
tool: box
---

Observed 2026-12-18 while remeasuring 20 frictions in status `fixing`: `output_json` is empty on every `call:box` row of `.codescout/usage.db` (0 of 15,570 over the builds since 2026-12-17). A box fix whose fixed behavior is a success answer (a printed path, a listing, a "read it as" line) leaves no trace in the data, so it can be verified only by replaying the call. The readme rule (`fixed-verified` needs a re-measurement by `scripts/friction-probe.py`) names a tool that counts error families and repeats; it cannot show a correct success answer either.

Effect: of 20 `fixing` frictions, 13 had no exposure over about 18,000 rows; 2 box fixes were verified only by a replay, 1 box fix by its refusal text in `error_msg`.

Possible fixes: store a bounded `output_json` (or a hash and the first lines) for `call:box` rows, as other tools do; and let the readme accept a logged row or a recorded replay of the trigger on a build that holds the fix as the re-measurement.
