---
kind: entry
status: done-archived
title: 'BL-16: worktree activation diverges memory set and sub-project topology'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-16
**Task:** Worktree activation diverges memory set and sub-project topology (topology CLOSED `1869adcb`; memories = option 1, a semantic call)
**Status:** done-archived
**Phase:** 3
**Bug:** [[2026-08-15-worktree-memory-set-and-subproject-topology-diverge]]
**Next:** CLOSED + POINTER REPAIRED. The old id of [[2026-08-15-worktree-memory-set-and-subproject-topology-diverge]] (in the fenced block below) resolves to nothing (`unknown artifact id`) — orphaned when the bug was archived, since id = sha256(abs_path). Real bug is [[2026-08-15-worktree-memory-set-and-subproject-topology-diverge]], docs/issues/archive/2026-08-15-worktree-memory-set-and-subproject-topology-diverge.md, status `mitigated`. Row said `open` while its pointer was dead in both senses.
**Status note:** open → **done-archived** 2026-09-13 — bug is `mitigated` + archived. **Pointer repaired in the same pass:** the old id of [[2026-08-15-worktree-memory-set-and-subproject-topology-diverge]] (in the fenced block below) resolved to nothing (`unknown artifact id`), orphaned when the file was archived, since `id = sha256(abs_path)`

### BL-16 — worktree activation diverges memory set and sub-project topology

**open** — but for one half rather than two. The **topology** half is closed
(`1869adcb`): `load_discover_settings` reads through to the main checkout's
`workspace.toml` when the worktree has none, which is option 3's goal without its
file-sync cost, and the activation notice gained a third topology state
(`inherited`) so it stops claiming discovery "ran with defaults" about a walk that
inherited main's.

What remains is **option 1 only**, and it is a decision rather than an
implementation: should a worktree serve the MAIN checkout's memories (the
librarian-overlay precedent — overlay onto main, fork on first write) or its own
commit's? Option 3 is spent; do not re-raise it.

**Id that the text above mentions as dead:**

```
403e3fad0356f171
```
