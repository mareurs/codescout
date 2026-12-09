---
kind: entry
status: open
title: 'T-41: the two IL-3 guards need no change: both are already off by default (Strict only)'
created: 2026-11-26
entry_kind: observation
log:
- '2026-11-26 open created codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
status_since: 2026-11-26
---

**Verdict:** no change. `il3-pipe` (`pipe_refusal`, `src/tools/run_command/mod.rs`) and `il3-shell-source` (step 2.5, `src/tools/run_command/inner.rs`) both run only under `GuardMode::Strict`; `permissive` has been the default since `7ef24477e` (2026-11-21, operator ruling 2026-11-22).

**Measured** (`docs/boxes/quality/probes/files/2026-11-26-which-guards-hold-refuse-or-redirect-a-call-and-in-which/probe_ack_gates.py --all --since 2026-10-28 --split-at 2026-11-21`): il3-pipe 1886 rows before, 60 after (51.7 → 6.5 per 10k calls); il3-shell-source 1536 before, 21 after (42.1 → 2.3).

**Residual after the switch (this repo's usage.db):** rows with a binary older than `7ef24477e` (e.g. `5e29343fe`, `182021468`, `5115cf622`) and rows from binaries that have it. The second group means a session ran with `strict` set on purpose; the cause of each was not traced.

**Not measured:** which sessions chose `strict`, and whether the refusal text still sends them to a working route.

Session: 056cf764-1d6d-4f1f-96af-91404e71612b, 2026-11-27. Relates to [[T-38]].
