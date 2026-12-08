---
kind: entry
status: fixed
title: the usage row of the SessionStart hook's root view names no caller, so root-first counts the hook
anchors:
- src/cli/boxes/mod.rs sha256:a28ef92cde63d2623e276a60e3d25237a03d1f56348e9a0d6b2e76cb72eb5fb8
- docs/boxes/scripts/measure.py sha256:668853d70a75f60bd957a65f892be63b20af4e250fad3fbc1563d680ca2f05bd
closed: 2026-12-08
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:857b5cfe-dcdd-4a68-aa56-4f9d376b2e2b'
- '2026-12-01 open -> landed codescout:anonymous'
- '2026-12-08 landed -> fixed codescout:f1253ca4-b7e4-4b78-b7ce-04f6573549b6'
severity: med
status_since: 2026-12-08
---

**Summary:** the `usage.db` row that the SessionStart hook of codescout-companion writes when it opens the root view is the same as the row of an agent that types `codescout box`. So every measure of "did agents open the root view first" counts the hook. `codescout box runtime/runtime measure` reports "root-first sessions", and the planned review of the runtime box (`2026-11-22-review-of-the-runtime-box-on-2026-12-22-worked-failed-or`) reads that number.

**Symptom:** 471 `call:box` rows with `input_json` exactly `{"key":null,"verb":"open","args":[]}` (query below). The hook calls `codescout box --project <root> --json` (`../claude-plugins/codescout-companion/hooks/hot-view.mjs`, `findHotCollections`), and the row records neither `--json` nor a caller.

```
sqlite3 'file:.codescout/usage.db?mode=ro' "SELECT input_json, COUNT(*) FROM tool_calls WHERE tool_name='call:box' AND json_extract(input_json,'$.key') IS NULL AND json_extract(input_json,'$.verb')='open' GROUP BY input_json"
{"key":null,"verb":"open","args":[]}|471
```

**Reproduction:** on `a7a7041d4`, start a session in this checkout and read the newest `call:box` row: it is a root `open`, written before the agent's first call.

**Root cause:** `src/cli/boxes/mod.rs` builds the usage row (`usage_input`, near line 1135, as the usage survey cited it; not re-read). `agent_id` is never set, and `client_name` is `door` for the hook and for an agent alike.

**Evidence:** a read-only usage survey on 2026-11-28 found that in 49 of 65 root-first sessions the root `open` row is the first codescout row of the session, 58 of them within 5 s of it. In one session the root `open` row came 31 s before the agent's first call (`workspace activate`). The timing is an inference; no column proves it per row.

**Fix:** let the row name its caller. For example, the hook sets an environment variable (such as `CODESCOUT_CALLER=hook:hot-view`) and the door records it in a column or in `input_json`; `measure` then leaves those rows out. The hook lives in `claude-plugins`, so the fix needs a plugin release as well. Until then, `measure` states this blind spot (`e8f52f804`).

**Tests added:** none yet.

**Resume:** decide where the caller goes (a column or `input_json`), then change the door, the hook and `measure` together.

## Fix provenance

- **SHA:** `ca20cf79ddb4be687b65318e9105f4e9a4f1f1e7` (`experiments`)
- **patch-id:** `e187baeb33cd0a5cccf948db43090bc017ca70de`

## Closed

Verified 2026-12-08, in two repositories. Door: `ca20cf79d` makes `usage_input` read `CODESCOUT_CALLER` (`caller_of`, in `src/cli/boxes/mod.rs`) and puts `caller` in the row's `input_json`; `measure.py` leaves such rows out. Plugin: `claude-plugins:96e0a702` sets `CODESCOUT_CALLER: 'hook'` for the hooks' calls (`hooks/lib.mjs`). Live: usage.db row 563377, written by this session's SessionStart hook, reads `{"key":null,"verb":"open","args":[],"caller":"hook"}`, and the next row (563378, `scratch list`) carries the same caller. Tests: Rust `caller_tests::a_caller_is_a_short_plain_name_and_anything_else_is_none` passes; Python `test_a_row_that_names_a_caller_is_not_the_agents_first_call` is in `test_measure.py`, which passes 40 of 40. Not run: `measure` itself, because it files an entry and one of today's already exists. The 471 old rows keep no caller; only rows from `ca20cf79d` on are told apart. The entry's lines `Tests added: none yet` and `Resume` were stale.
