---
kind: entry
status: fixed-verified
title: Keyless box show directs callers to the root ledger for an entry found in another collection
closed: 2026-11-28
created: 2026-11-26
entry_kind: friction
fr: FR-17
friction_kind: discoverability
log:
- '2026-11-26 inbox created codescout:anonymous'
- '2026-11-26 inbox -> open codescout:anonymous'
- '2026-11-26 edited:fr codescout:anonymous'
- '2026-11-28 open -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
severity: low
status_since: 2026-11-28
tool: codescout box show
---

## FR-17 — Keyless box show directs callers to the root ledger for an entry found in another collection

**Observed:** Global `codescout box find` can return an entry from any live collection. Passing that entry's key to `codescout box show` searches `runtime/runtime` and a miss instructs the caller to list that ledger. The caller needs the collection shown on the find row. The suggestion adds a recovery step and points away from the successful scoped call.

Reproduced during inspection of `8835b631c`. Run `codescout box find 'A notification at a set time: an entry says when to tell us'`. It returns the `horizon` row and the entry key `2026-11-25-a-notification-at-a-set-time-an-entry-says-when-to-tell-us`. `codescout box show <key>` exits 2 and suggests `codescout box runtime/runtime list --all`; `codescout box knowledge/horizon show <key>` exits 0 and names the entry file. Scoped `show` intentionally loads one collection (`src/cli/boxes/read.rs`, `show`). The friction is the handoff between the two commands. A root-ledger miss could name that scope and point to scoped `show`; global find could print the scoped command.

**Re-checked 2026-11-26 on HEAD 8a3dc8fb5:** commit `16704e431` ("Resolve FR-17 and [[2026-11-26-box-commit-refusal-records-can-lose-the-failing-hook-and:FR-18]]") changed the root-ledger miss of `box show`. It now names the scope and the next step: `no entry matches <key> in runtime/runtime (…); use `codescout box find "<title or body fragment>"`, then `codescout box <box>/<collection> show <entry>``. A run of the reproduction above gives that text. The short collection name of the `find` row works: `codescout box horizon show <key>` opened the entry. Test `regression_box_show_root_miss_teaches_the_scoped_read_after_find` (`tests/cli_box.rs`) passes (1 passed, 0 failed). Not done: a keyless `show` still does not open an entry that one other collection holds, so the handoff stays two calls. Status stays `open` until `scripts/friction-probe.py` re-measures.

**Query:** Run against `.codescout/usage.db`, then inspect the named recovery rows with the same `cc_session_id` and the requested entry key in `$.args[0]`.

```sql
SELECT id, called_at, cc_session_id, command_exit, error_msg
FROM tool_calls
WHERE called_at >= '2026-11-18 10:11:56'
  AND called_at <  '2026-11-26 00:39:00'
  AND tool_name = 'call:box'
  AND json_valid(input_json)
  AND json_extract(input_json, '$.verb') = 'show'
  AND json_extract(input_json, '$.key') IS NULL
ORDER BY id;
```

**Window:** 2026-11-18 10:11:56 inclusive through 2026-11-26 00:39:00 exclusive, UTC. Direct box telemetry in this snapshot starts on Nov 21.

**Corpus:** 101,313 recorded tool-call rows including 3,808 raw `call:box` rows. The query returned eight keyless `show` rows, five with exit 2. Four of the five named a key that the recorded scoped `show` subsequently opened. Three misses were in the same conversation.

**Recovery sample:**

- Row 429677, `show bugs`: exit 2. Row 429678 ran `help show`; no scoped recovery for that request appears in the sample.
- Row 429680, keyless `show` by key fragment: exit 2. Row 429681 used `bugs show` with the same fragment and succeeded.
- Row 462958, keyless `show`: exit 2. Row 462963 used `knowledge/debug show` with the same key and succeeded.
- Row 462959, keyless `show`: exit 2. Row 462964 used `knowledge/horizon show` with the same key and succeeded.
- Row 462960, keyless `show`: exit 2. Row 462965 used `runtime/residuals show` with the same key and succeeded.

## Closed

Fixed in c66a162b5 (patch-id 88bd0f9ac3af), c355a8bb0 (patch-id 4b4700af3522), 50b390845 (patch-id 5805c19bc7e3) on experiments: fix(box): pin the rule-first ranking of a keyless show and drop the unused colle. Reviewed by an Opus reviewer by reading, and the commits passed the lean and default gate lanes and clippy.
