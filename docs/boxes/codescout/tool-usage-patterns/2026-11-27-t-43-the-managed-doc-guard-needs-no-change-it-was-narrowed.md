---
kind: entry
status: open
title: 'T-43: the managed-doc guard needs no change: it was narrowed to ledgers on 2026-11-25'
created: 2026-11-27
entry_kind: observation
log:
- '2026-11-27 open created codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
status_since: 2026-11-27
---

**Verdict:** no change. The refusal `librarian_managed_artifact` (`src/util/librarian_guard.rs`, `guard_not_librarian_managed`) fires only for a file whose frontmatter declares an `entry_prefix` (a ledger) since `c864fb5d8` (2026-11-25, E7b-2). Before it, any stamped `id:` or catalog row refused a direct edit.

**Measured** (all `usage.db` under `~/work`, `md_sha.py` splits the rows by whether the binary has `c864fb5d8`; `md_next.py` reads the next call):
- Calls from 2026-11-25: 16,170 on binaries with the narrowing, 17,203 on binaries without it.
- Refusals in that window: 1 on the narrowed binaries (a `read_file` of a ledger), 22 on the old ones (20 `edit_file`, 2 `read_file`).
- The 112 refusals since 2026-11-21 (12.1 per 10k calls, which `probe_ack_gates.py --split-at 2026-11-21` showed as not falling) are almost all binaries without the narrowing. After a refusal the agent read something (38), called `doc` (26), wrote through the shell (24) or repeated `edit_file` (22).

**Not measured:** whether reading a ledger directly should still be refused (1 row); the ledger edits that now pass the guard and the id counter.

Session: 056cf764-1d6d-4f1f-96af-91404e71612b, 2026-11-27. Relates to [[T-38]].
