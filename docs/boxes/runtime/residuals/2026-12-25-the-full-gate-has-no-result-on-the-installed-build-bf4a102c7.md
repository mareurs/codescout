---
kind: entry
status: open
title: The full gate has no result on the installed build bf4a102c7 (knowledge graph merge and read-speed fix)
created: 2026-12-25
entry_kind: residual
log:
- '2026-12-25 open created codescout:e02159a1-b687-4bb0-9246-557402b06a93'
status_since: 2026-12-25
---

**Why:** the release build of `bf4a102c7` was installed on 2026-12-25 at 08:26:54, before a gate result. Two gate runs on that commit were stopped: the first by a session restart at 14209 of 15180 Rust tests, the second on the operator's word at 8897. No test had failed in either. The other 971 Rust tests and the doctests did not run, and neither log shows a result of the Python lane.

**Do:** when the operator says so (they stopped the second run on a loaded machine), run `./scripts/gate.sh` once on `experiments`, detached from the session (`setsid`), before the next push.

**Done when:** one gate run ends with exit code 0 on a tree that contains `bf4a102c7`.
