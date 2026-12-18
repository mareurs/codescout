---
kind: entry
status: fixed-verified
title: 'hot-view hook: ''over the 6000-byte limit'' names boxes that fit, because earlier views used the shared budget'
tags:
- hooks
closed: 2026-12-18
created: 2026-11-28
entry_kind: friction
friction_kind: other
log:
- '2026-11-28 inbox created codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
- '2026-12-18 inbox -> fixed-verified codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: 8be1f019-5144-4ade-800f-60c84abd9d46
severity: low
status_since: 2026-12-18
tool: hook:hot-view
---

The SessionStart hot-view block says: over the 6000-byte limit (read one with codescout box <name>): knowledge/horizon, knowledge/laws, knowledge/provenance-subsystem. The 6000 is the budget of the whole block (MAX_BYTES, claude-plugins/codescout-companion/hooks/hot-view.mjs:15), spent in alphabetical order. Measured with codescout hot-view <key> | wc -c: adr 2611, debug 2390, horizon 2596, laws 2974, probes 393, provenance-subsystem 2322. adr+debug+horizon is 7597, so horizon and the later views that do not fit are left out. No box is over 6000 on its own. Cost: the agent reads the line as 'these boxes are too big' and may cut them; the cause is the order of the budget. Fix idea: word the line as 'left out, the 6000-byte budget of this block is used (read one with ...)'. The test is hooks/hot-view.test.mjs:193. The cap of 8 collections (MAX_COLLECTIONS) hides 18 more boxes; its line is already clear.

**Fix:** `claude-plugins:2274d3d` words the line as `left out of this block, which holds N bytes`. The node tests and the hot-view test of `session-start.test.sh` pass. It is not checked in a live SessionStart: the plugin cache needs a reload first. The entry stays `inbox`, because `fixed-verified` needs a re-measurement by `scripts/friction-probe.py`.

## Closed

Re-measured 2026-12-18: fix claude-plugins 2274d3d1 is in main and in release 1.27.7, installed in all six profiles; the installed hooks/hot-view.mjs is byte-identical to main. Read-only replay through codescout hot-view shows the fixed label.
