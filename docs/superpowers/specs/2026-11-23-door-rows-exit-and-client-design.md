---
anchors:
- src/usage/door.rs#RunExit sha256:84f2060ac85152b9af93afe1e85285b7c499c6853788036ecfbaaf4f9f73e18b
- src/usage/door.rs#record_call sha256:3eba2e6f97b83c6e35882edf007a2826f24966103fcaea7af3af081e0ce382af
- src/usage/door.rs#run_result sha256:d9490e62f3399aed5f2323523503d38edb1775c034f3ff9f2411a9c227ad5fb7
- scripts/friction-probe.py#door_class sha256:a25cd194eece95c89d2e1b4e6fcba0578482aab02c6f392ea3aefa39c34d90d7
---

# Door rows carry the exit code and a client label — design

Status: approved by the operator on 2026-11-23 ("yes, go with A"). Size: a small change.

## Intent and why

The door view of `scripts/friction-probe.py` classes a `call:<tool>` row by parsing the text
`exit code N:` out of `error_msg`. The recorder knows the number and drops it. A bare `exit code 2`
was already misread once (3 of 164 real door errors). Door rows also have no client label, so no
query can say "this row is not an MCP call" without a `tool_name LIKE 'call:%'` pattern.
Two of the four `door-rows` ledger entries name these gaps:
`2026-11-23-door-rows-carry-no-exit-code-column-command-exit-is-empty-on` and
`2026-11-23-door-rows-have-no-client-label-and-the-session-key-of-a-door`.

## Goals

- A door row of `codescout box` or `codescout py` stores the process exit code in `command_exit`.
- A door row stores `client_name = 'door'`.
- The probe reads the class from `command_exit` when it is set, and from the text when it is not.
- No schema change and no migration.

## Non-goals

- A parent marker for a nested row (approach B, a named follow-up).
- A `err_family` for box and py errors.
- A change to the stored `error_msg` text.

## Anti-goals

- A reader of `command_exit` must not start to count door rows as `run_command` rows. The probe
  readers filter on `tool_name = 'run_command'` or on `MCP_ROWS`; a test pins this.
- The stored text must stay byte-identical, so rows before and after the change read the same.

## Constraints

- The lean INSERT of `record_call` names every column of the current schema; both columns exist.
- Rows written before the change have `command_exit` NULL. The probe keeps the text rule for them,
  for the 30-day retention window.
- A `codescout call doc` row stores NULL for a success and an error alike ("not recorded, never
  passed"): the recorder does not know the process exit, and a 0 for successes only would give a
  failed / recorded rate of 0%. (Changed after the review of 2026-11-23; the first design stored 0
  for a success.) A run's exit is stored for `codescout box` and `codescout py` only.

## Approaches

- **A (chosen):** reuse `command_exit` and `client_name`. No migration. The contract comment in
  `open_db` ("NULL for every other tool") changes to say a door row stores its process exit too.
- **B:** A plus a parent column and an environment variable that a verb passes to its helper calls.
  Exact nesting, but a migration and a second plan.
- **C:** no recorder change; a probe flag that leaves out hook and test rows. Keeps every guess in
  the probe.

## Design

1. `run_result` returns a typed error `RunExit { code, reason }` whose `Display` is the text it
   builds today (`exit code N: reason`, or `exit code N` for a blank reason). The text does not change.
2. `record_call` derives the exit for a run only (`box`, `py`): `Ok(_)` gives 0; an error that
   downcasts to `RunExit` gives its code; any other error gives NULL. Any other tool (`doc`) gives
   NULL. It passes the exit, and `client_name = Some("door")`, in
   `MeasurementLinkage`.
3. The probe's `_load_door_rows` reads `command_exit` when the column exists. `door_class` takes it
   as a third argument: 2 is a refusal, any other non-zero is a failure; NULL falls back to the text.
4. The `open_db` comments for both columns and the `PROBES.md` door row state the new contract.

## Left to the builder

Test names, the exact comment wording, and the order of the plan's steps.
