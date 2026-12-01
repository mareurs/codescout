# A-101 — `workspace(activate)` reports the index as "indexed" while `workspace(status)` says it is behind

- **Kind:** friction
- **Severity:** low
- **Surface:** `workspace(action="activate")` vs `workspace(action="status")`
- **Date:** 2026-11-16
- **Build:** afac1bb72

**Did:** In a private project, called `workspace(action="status")`, then (same session, minutes later,
no index build in between) `workspace(action="activate", path="<project>")` on the same project.

**Expected:** Both responses describe the index the same way, or activate at least carries the
"behind HEAD" state that status reports.

**Got:** status returned `index.status: "behind"`, `behind_commits: 6`, `last_indexed_commit` vs
`head_commit`, and the hint "Index is behind HEAD; run index(action='build') to catch up." The
activate response returned only `"index": {"status": "indexed"}`, and its Project Status block
said "Semantic index: Built". An agent that only reads the activate response believes the index
is current.

**Repro:** 1/1. Any project whose index is a few commits behind HEAD: run status, then activate,
compare the `index` fields.

**Evidence:** none saved in raw/ (both responses seen in session; fields quoted above).

**Cost:** none here (status had been read first). Risk: a stale index is trusted after activation.

**Known?** Related but not the same: codescout docs/issues/archive/2026-11-04-semantic-bootstrap-disagrees-with-queryable-index.md
(status fixed; that one is a bootstrap saying "not built" while the index is queryable). No open
issue found for activate hiding "behind".

**Idea:** Reuse the status payload's index fields (`status`, `behind_commits`) in the activate
response, or say "indexed (6 commits behind HEAD)".
