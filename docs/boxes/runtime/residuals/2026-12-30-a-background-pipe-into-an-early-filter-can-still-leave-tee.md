---
kind: entry
status: done
title: A background pipe into an early filter can still leave tee running when temp disk is completely full
closed: 2026-12-30
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-30
---

Identified during `bg-pipe-unreaped-tee-cut` (`e29bed22b`): when the temp filesystem is completely full, writing to the `StopTee` record file fails, so neither `$$` nor `stop` is recorded and `tee` cannot be stopped after an early-exit filter.

**Next step:** Have `side_file` (`src/tools/run_command/inner.rs`) write a header line when creating the record file and skip `StopTee` capture if that initial write fails.

## Closed

Fixed in 7e8c27489 and d5ad20970 (merged into experiments): the server writes TEE_RECORD_HEAD into tee's record so later lines fit inside the allocated block on a full tmpfs, and skips StopTee capture when that write fails (15/15 mutants killed, measured on a full 64k tmpfs in bash and dash).
