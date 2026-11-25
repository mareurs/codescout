---
kind: entry
status: fixed
title: 'WIN-34: containing_root could never match a catalog path on Windows'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-34
**Area:** path-handling
**Since:** 2026-08-07
**Ref:** a8253b62 (experiments); docs/issues/archive/2026-08-07-artifact-move-cannot-resolve-source-in-subroot-workspace.md
**Old status:** fixed
**Summary:** librarian `containing_root` could never match a catalog path on Windows, so `artifact(move)` and `artifact(delete)` failed with `no managed root contains <path>` for rows `create`/`find` handled fine. The catalog stores `abs_path` forward-slash-normalized and verbatim-prefixed (`//?/C:/Users/...`) — doctor's `check_backslash` enforces the forward slashes — while `current_project` keeps the native canonicalized spelling (`\\?\C:\Users\...`). Rust's Windows prefix parser matches literal backslashes only, so the first has no prefix component and the second parses as `VerbatimDisk('C')`; `Path::starts_with` compares components and can never bridge them. Now compares via `comparable_path()` (separators unified, verbatim prefix stripped; Windows only, since `\` is a legal filename byte on Unix) plus an explicit separator check preserving the security-relevant component boundary. Found by reading `catalog.db` directly, which falsified a symptom-consistent hypothesis in the bug file. doctor stayed green throughout because it polices the very convention that broke the comparison — a WIN-13-class spelling collision, and another unfalsifiable check

`path-handling` · **fixed** · 2026-08-07 · `a8253b62` (experiments)
`artifact(move)`/`artifact(delete)` failed with `no managed root contains <path>` for rows `create`/`find` handled fine: the catalog stores forward-slash verbatim paths while `current_project` keeps native canonical ones, and Rust's prefix parser matches literal backslashes only. `doctor` stayed green because it polices the very convention that broke the comparison — another unfalsifiable check.
