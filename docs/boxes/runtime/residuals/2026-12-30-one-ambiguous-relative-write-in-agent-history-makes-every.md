---
kind: entry
status: open
title: One ambiguous relative write in agent history makes every dirty path of every checkout UNKNOWN
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: 8f230b9c4
status_since: 2026-12-30
---

In `scan_provenance` (`bundled/file-provenance.py`), an older history entry that carries a relative write without a resolved workspace marks a global gap across checkouts (related to pika U-60), so `fmt-mine.sh` classifies dirty paths as `UNKNOWN` for Claude, Codex, and Antigravity sessions alike on machines with historical workspace-less records.

**Measured (2026-12-30):** Antigravity history adds 100 such workspace-less gaps; across 7 repositories measured, each already had 365+ global gaps before Antigravity history was read, so no verdict changed.

**Why `paths=(raw,)` is unsafe:** A `run_command` with `cwd=` or an activated subdirectory writes at a repository-relative path different from `raw`; bounding the gap only to `(raw,)` misses that write and can yield a false `MINE`. Bounding the gap to the directory trees activated in that conversation's history avoids that false `MINE`.

**Next step:** Design a tree-bounded gap model in `scan_provenance` (`bundled/file-provenance.py`) using the conversation's activated trees.
