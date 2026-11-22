---
kind: entry
status: open
title: A run argument that holds a secret (a --token flag, a KEY=value argument) is stored as typed in the usage row of call:box and call:py, and a call:doc row holds its input as typed too
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: low
status_since: 2026-11-22
unverified: 'Not established: whether any verb of this repository takes a secret as an argument; whether usage.db leaves the machine; which names would count as a secret.'
---

**Summary:** `capped_args` (`src/usage/door.rs`) cuts the length and, since 1425a3702, the number of the arguments a `call:box` or `call:py` row keeps. It does not look at what an argument says. An argument that holds a secret, such as `--token abc` or `KEY=value`, is stored as typed in `usage.db`. A `call:doc` row holds its input as typed as well.

**Symptom:** The row of a run that passed a secret as an argument shows the secret in `input_json`.

**Reproduction:** Not run. Read at 1425a3702: `capped_args` maps each argument through the length cut and nothing else; `grep -rn -E 'redact' src/usage` finds nothing.

**Root cause:** The usage record was designed to bound size, not content. No rule names which flags or shapes are secrets. Read from `src/usage/door.rs`, not measured with a real secret.

**Evidence:** Split from the bug on `capped_args` and the count of arguments, whose entry named redaction as a separate decision.

**Fix:** None. Decide first whether a rule is wanted: a list of flag names (`--token`, `--password`), the shape `KEY=value` for keys that look secret, or none because no verb here takes a secret as an argument. The `call:doc` rows need the same decision.

**Tests added:** None.

**Resume:** Ask the operator whether any verb takes a secret as an argument. If none does, close this entry as `wontfix` with that answer.
