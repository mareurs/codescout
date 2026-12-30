---
kind: entry
status: open
title: A background pipe into an early filter can still leave tee running when temp disk is completely full
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-30
---

Identified during `bg-pipe-unreaped-tee-cut` (`e29bed22b`): when the temp filesystem is completely full, writing to the `StopTee` record file fails, so neither `$$` nor `stop` is recorded and `tee` cannot be stopped after an early-exit filter.

**Next step:** Have `side_file` (`src/tools/run_command/inner.rs`) write a header line when creating the record file and skip `StopTee` capture if that initial write fails.
