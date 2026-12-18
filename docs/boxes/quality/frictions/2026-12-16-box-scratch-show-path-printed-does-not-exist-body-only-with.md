---
kind: entry
status: fixed-verified
title: 'box scratch show: path printed does not exist, body only with --full'
closed: 2026-12-18
created: 2026-12-16
entry_kind: friction
friction_kind: other
log:
- '2026-12-16 inbox created codescout:a1f7dd5b-60d4-43b5-8425-f35dd902929e'
- '2026-12-17 inbox -> fixing codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-18 fixing -> fixed-verified codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: a1f7dd5b-60d4-43b5-8425-f35dd902929e
severity: low
status_since: 2026-12-18
tool: box
---

Fixed 2026-12-17 (the path half): same fix as the entry 2026-12-16-box-scratch-show-prints-path-docs-boxes-scratch-scratch-key, commit 8545cee79, merged at 4cd1127ea. The body only with `--full` is progressive disclosure: the hint of `show` names it, so no change. Not yet re-measured with scripts/friction-probe.py.

## Closed

Remeasured 2026-12-18 with its twin entry (same fix 8545cee79): the printed path is absolute and the file exists (replay; box rows store no output). The body-only-without---full half is by design.
