---
kind: entry
status: landed
title: the usage row of the SessionStart hook's root view names no caller, so root-first counts the hook
anchors:
- src/cli/boxes/mod.rs sha256:a28ef92cde63d2623e276a60e3d25237a03d1f56348e9a0d6b2e76cb72eb5fb8
- docs/boxes/scripts/measure.py sha256:668853d70a75f60bd957a65f892be63b20af4e250fad3fbc1563d680ca2f05bd
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:857b5cfe-dcdd-4a68-aa56-4f9d376b2e2b'
- '2026-12-01 open -> landed codescout:anonymous'
severity: medium
status_since: 2026-12-01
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
