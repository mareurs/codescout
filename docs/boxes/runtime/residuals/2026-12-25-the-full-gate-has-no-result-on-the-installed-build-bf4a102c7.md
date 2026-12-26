---
kind: entry
status: done
title: The full gate has no result on the installed build bf4a102c7 (knowledge graph merge and read-speed fix)
closed: 2026-12-26
created: 2026-12-25
entry_kind: residual
log:
- '2026-12-25 open created codescout:e02159a1-b687-4bb0-9246-557402b06a93'
- '2026-12-26 open -> done codescout:d232d37f-fb13-4d7f-9929-f42d7324dd25'
status_since: 2026-12-26
---

**Why:** the release build of `bf4a102c7` was installed on 2026-12-25 at 08:26:54, before a gate result. Two gate runs on that commit were stopped: the first by a session restart at 14209 of 15180 Rust tests, the second on the operator's word at 8897. No test had failed in either. The other 971 Rust tests and the doctests did not run, and neither log shows a result of the Python lane.

**Do:** when the operator says so (they stopped the second run on a loaded machine), run `./scripts/gate.sh` once on `experiments`, detached from the session (`setsid`), before the next push.

**Done when:** one gate run ends with exit code 0 on a tree that contains `bf4a102c7`.

## Closed

`./scripts/gate.sh --check` on `experiments` at 24171c559, 2026-12-26 08:13 to 08:51: exit 0. Rust 15274 of 15274 passed (73 skipped), doctests passed, light Python lane 3461 passed, fmt and both clippy runs passed. The commit holds bf4a102c7, 1d89f205e and 09f7b5b26, and it is the Rust code of the binary installed at 08:13 by `./scripts/rb.sh`. The gate ran after that build, not before it. A merge of slot-pool scripts (28a19a782) landed on the checkout at 08:48, near the end of the run. Not covered: lean tests, the heavy Python suites, `server-stack`, the ONNX path.
