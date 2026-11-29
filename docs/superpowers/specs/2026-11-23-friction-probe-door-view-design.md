---
id: '88d6e03230f9e76f'
kind: spec
status: draft
title: 'Friction probe, door view: rates, recovery and adoption for box verbs and scripts: design'
anchors:
- scripts/friction-probe.py#door_unit sha256:c5b9f6c233f3606d6f789cfc2feb32f48af3867a7980a12edd7ec70faeecb291
- scripts/friction-probe.py#door_class sha256:a25cd194eece95c89d2e1b4e6fcba0578482aab02c6f392ea3aefa39c34d90d7
- scripts/friction-probe.py#mark_nested sha256:8fa76232c726cc8cd4bad919055e659d2c6b9e357e88be250d6f25fa9f93c206
- scripts/friction-probe.py#load_rows sha256:b07ec4706e046756d0c789592ee224ce446f4b56f3d1cc337dc4f21339e9f085
- scripts/friction-probe.py#adoption sha256:c3d8fff1759871e64031c29b88567fc6241a57647203fd0ca88e5a564606373a
---

# Friction probe, door view: design

## Intent

On 2026-11-23 a fix (`codescout box bugs provenance`) had to be shown to work, and no instrument could.
`scripts/friction-probe.py` leaves out every `call:<tool>` row (`MCP_ROWS`, `tool_name NOT LIKE 'call:%'`),
and those rows are where box verbs, `codescout py` scripts and `codescout call doc` live. The operator
wants three questions answered from `usage.db`:

1. Did a friction recur after a fix? Before and after rates for one verb or tool.
2. Do other sessions use a new verb, and does it fail?
3. Where do agents repeat or give up on a box verb after a refusal?

## What the rows carry (each read or run on 2026-11-23, `.codescout/usage.db`, rows since 2026-11-21)

- `call:box` 1,307 rows, `call:py` 46, `call:doc` 5,146. `session_id` is `door-<pid>`, one per process.
  `cc_session_id` is filled on 99% of `call:box` rows, `started_at` on 100%.
- The box key and verb are only in `input_json` (`{"key":"bugs","verb":"edit","args":[…]}`); a `call:py`
  row has `{"script":…,"args":[…]}`. One `call:doc` row was read; it has no `action` key.
- `err_family` is empty on 100% of `call:box` and `call:py` errors; `command_exit` is empty on all door rows.
  The exit code is text: `error_msg` starts with `exit code N: `.
- Of 85 `call:box` errors, 82 are `exit code 2`, which the box contract defines as "refused, nothing written".
  Only 13 contain `NOT DONE`: the text is not a marker, the exit code is.
- **A verb that calls the core through the helper writes its own row for each call.** Row 424439 (`edit`,
  08:51:46.518 to .647, args end in `--encoded`) lies inside row 424440 (`provenance`, 08:51:44.052 to
  .671). Counted naively, one verb run is two rows, and a failure of the nested call is two failures.

## Goals

- `friction-probe.py --rows door` runs the existing analyses (coverage, immediate repeat, calls to recovery,
  error runs, `--split-at`) on door rows, with the unit `call:box/<key>/<verb>`, `call:py/<script>` or
  `call:doc`.
- Every error row has a class from the exit code: `refusal` (exit 2) or `failure` (any other, or none).
  A table gives each unit its ok, refusal and failure counts.
- A nested row is marked and left out by default (`--include-nested` keeps it); the report says how many.
- `--adoption` lists each unit with its calls, distinct conversations, class counts and first and last use;
  `--exclude-session <cc id>` (repeatable) and `--since` answer question 2.
- The default mode (`--rows mcp`) prints what it prints today, so the [[2026-08-15-tool-usage-investigation:TU-7]] calibration still holds.
- `docs/PROBES.md` names the door view and its blind spots.

## Non-goals

- No change to the recorder or to `usage.db` in this work. A recorder change helps only rows written
  afterwards, and the "before" arm is old rows. What the door view cannot derive is listed for the operator
  as separate decisions (see Phase 2).
- The outdated `analyze-usage` skill and the pika readers stay as they are.
- No new claim about whether a refusal is healthy: the probe counts, the reader judges.

## Approaches

1. **A door view inside `friction-probe.py`** (chosen, approved 2026-11-23). One instrument; old rows count.
2. A separate `door-probe.py`: rejected, it duplicates the loader and analyses.
3. Fix the recorder first: rejected as the first step, it needs Rust, a migration and the gate, and gives
   no "before" arm.

## The design

- **Loader.** `load_rows(db, days, session_key, rows="mcp")` keeps its result shape. For `door` it reads
  `tool_name LIKE 'call:%'` and returns the same keys (`id, tool_name, called_at, outcome, err_family,
  error_msg, skey`) plus `cls`, `nested` and `unit`. `tool_name` becomes the unit, so the existing analyses
  run unchanged.
- **Unit.** `call:box` with a key and a verb gives `call:box/<key>/<verb>`; a root verb (null key) gives
  `call:box/-/<verb>`. `call:py` gives `call:py/<script>`. `call:doc` gives `call:doc/<action>` when
  `input_json` has an action and `call:doc` when not.
- **Class.** Read the `exit code N:` prefix of `error_msg`. Exit 2 is `refusal`; any other exit, or an error
  with no prefix, is `failure`. A success row is `ok`.
- **Message.** The stored text loses its `exit code N: ` prefix and the absolute project path (replaced by
  `<project>`) so that two refusals of one cause have one signature. Rows that use this message fallback are
  reported apart, as the probe does today.
- **Session.** The key is `cc_session_id`, else `session_id`. The probe already warns that `cc_session_id`
  is wrong on about 31% of MCP rows; its accuracy on door rows is **not measured**, and the door report says so.
- **Nested.** A row is nested when its `[started_at, called_at]` interval lies inside the interval of another
  door row of the same `cc_session_id`. The `--encoded` argument is not used as a marker: it is a helper
  habit, not a contract.
- **Reports.** A class table per unit; the immediate-repeat, recovery and run analyses over the error rows;
  `--unit PREFIX` limits every table.
- **`--split-at`.** `compare_split` takes the row filter and the unit expression as parameters, so the door
  view gets the same effect, noise and power lines.
- **`--adoption`.** One table; a unit's "other sessions" are its distinct `cc_session_id` after
  `--exclude-session`.
- **Reconciliation.** The probe is calibrated against a known value before it is trusted
  (`docs/PROBES.md` rule 1). No door figures were published, so the check is equality with hand SQL: on a
  fixture database, and on the real corpus for 2026-11-21 onward (85 errors of 1,307 `call:box` rows, 82 of
  them exit 2, before nested rows are removed).

## Testing

- Fixture databases in `tests/test_friction_probe.py`: unit and class derivation; the nested rule (inside,
  overlapping, different session, same timestamp); the message normaliser; `--rows mcp` output unchanged;
  `--split-at` in door mode; the adoption table with and without `--exclude-session`; reconciliation with a
  hand-written SQL count.
- A row with no `started_at` is not nested (the interval is unknown) and is counted.

## Phase 2 (a list, no code)

What only the recorder can give, each filed as its own entry for the operator to decide: the exit code in
`command_exit` for door rows; an `err_family` for door errors; a parent marker on a nested row; a client label
on door rows.

## Left to the builder

- The SQL form of the unit expression in `compare_split`.
- Whether the nested test is a sweep over sorted intervals or an indexed lookup; the corpus is a few thousand
  door rows, so the simple form is enough if it is correct.
