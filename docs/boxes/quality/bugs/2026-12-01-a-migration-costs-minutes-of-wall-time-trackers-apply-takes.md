---
kind: entry
status: open
title: 'A migration costs minutes of wall time: trackers apply takes 39-52 s whatever its size, and each doc move after a write takes about 1 s'
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
severity: low
status_since: 2026-12-01
---

**Observed 2026-12-01** (codescout `experiments`, derived index 215 MB, 4450 markdown files under `docs/`), during the migration of 9 session logs and the archive of 230 bug files.

**Measured:**
- `codescout trackers apply`: 13 entries 40 s, 17 entries 42 s, 22 entries 39 s, 26 entries 51 s, 32 entries 46 s, 80 entries 52 s. The time is almost flat in the entry count: about 38 s of fixed cost.
- `git status --porcelain --untracked-files=all` 0.03 s and `codescout trackers inventory` 1.5 s, so neither explains the 38 s.
- `codescout call doc find` takes 2.49 s on the first call after a write and 0.26 s on the next. The cold call logs `derived index refreshed refresh_ms=353`.
- 227 `doc(move)` calls ran one process each in 4 min 18 s: about 1.1 s per move. Each move changes files, so the next call pays the refresh again.
- `scripts` side: `layout_inventory.py` over the repository took 67 s (it counts readers by scanning the tree and the installed skills).

**Not measured:** what the 38 s of `apply` is spent on (no timing breakdown in its output).

**Expected:** a command that writes a few dozen files should not spend half a minute on fixed work, and a loop of moves should not pay a full refresh per call.

**Where to look:** the refresh that follows a write (per-call process start plus derived-index refresh) and the phase of `apply` before it writes. A per-phase timing line in the `--json` output of `apply` would settle it.
