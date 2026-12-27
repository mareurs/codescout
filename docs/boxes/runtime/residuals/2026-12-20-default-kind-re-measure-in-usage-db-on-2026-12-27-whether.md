---
kind: entry
status: done
title: 'default_kind: re-measure in usage.db on 2026-12-27 whether box adds without --kind still get refused or filed under the default'
closed: 2026-12-27
created: 2026-12-20
entry_kind: residual
log:
- '2026-12-20 open created codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-27 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-27
---

**What is left:** `default_kind` (b5a33f775) is merged and released by rb.sh on 2026-12-20 22:26. Seven days of use are not yet recorded.

**Done-condition:** on or after 2026-12-27, count in `.codescout/usage.db` the `box ... add` calls without `--kind` since 2026-12-20: how many were filed under a box's `default_kind` (note "no kind was given; filed as ...") and how many were still refused. Close this entry with the counts.

## Now

Prepared on 2026-12-24 (`6d6b06ddd98735c7c5f485cc70f1ad7e8eb6ceb6`, patch-id `28e2b41beefff82d9cb9f67de70aace3f02725e4`): run `python3 scripts/measure_box_refusals.py --mode default-kind --since '2026-12-20 20:26:00' --redact-private` on or after 2026-12-27 (`called_at` is UTC, matching `2026-12-20 22:26 +0200`; `2026-12-20 17:23:21` UTC was the first `rb.sh` build `80c3f003d` carrying `b5a33f775`). The script filters interactive agent sessions via the explicit `AGENT_DOOR_CLIENTS` allowlist (`cc_session_id` non-empty, no `input_json.caller`, `client_name` in `{NULL, 'door', 'door:claude-code', 'door:codex', 'door:agy'}`), excludes `scratch add` from collection `default_kind` totals, detects `"kind"` in `>1,000`-char truncated inline JSON `add` payloads, and counts collection `add` calls filed via `default_kind` (`note: no kind was given; filed as ...` in plain-text or `--json` `output_json.notes`), refused with `no entry kind was given`, and pre-`2026-12-22` (`b8a00cb65`) successes without `output_json`.

## Measured (2026-12-27)

Ran `python3 scripts/measure_box_refusals.py --mode default-kind --since '2026-12-20 20:26:00' --redact-private` (window `2026-12-20 20:26:00 .. 2026-12-27 08:33 UTC`, 3 projects scanned, 1 with counted interactive agent `call:box` rows):

- Collection `add` calls: **105** (`scratch add` excluded: 129); explicit kind in args: **65**; no kind in args: **40**.
- Filed via `default_kind` (`note: no kind was given; filed as ...`): **5** (3 root sessions; all 5 in `runtime/residuals`).
- Refused (`no entry kind was given`): **0** (0 root sessions).
- Other kindless-args successes: **15** single-kind/stdin-JSON with `output_json`, **14** without `output_json` (pre-2026-12-22 builds).

Conclusion: `default_kind` eliminated kindless `box ... add` refusals (0 refusals across the 7-day window; 5 adds filed via `default_kind`). Closing as done.
