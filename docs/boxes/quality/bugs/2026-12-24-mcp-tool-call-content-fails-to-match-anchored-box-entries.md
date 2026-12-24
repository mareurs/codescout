---
kind: entry
status: open
title: MCP Tool::call_content fails to match anchored box entries for .worktrees/<wt>/<path> paths (0/328 deliveries vs working codescout box at)
created: 2026-12-24
entry_kind: bug
log:
- '2026-12-24 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: med
status_since: 2026-12-24
anchors:
- src/tools/core/types.rs sha256:d1c1dc1c6e60747c66db1b80071d23d7fce2ba734e1e28b27f88f9512ea92f76
- src/cli/boxes/at.rs sha256:95f01b8239c351bf5996c932f8be031d855d99171f25ea7497606deba52be13f
---

## Summary
MCP tool calls that pass a linked-worktree-prefixed path such as `.worktrees/<wt>/<rel_path>` (or an absolute path inside a linked worktree while the MCP server is pinned to the main checkout) never match anchored box entries in `Tool::call_content`, silently dropping S2 path-based deliveries. Native hook calls routed through `codescout box at` resolve the same linked worktrees correctly.

## Symptom
In an external consumer repository's post-restore `usage.db` (2026-12-20..2026-12-24), **0 of 328** MCP calls whose `input_json.path` carried a `.worktrees/<wt>/...` prefix received an `anchored-entries` delivery, even when the target file under the worktree matched one of 53 live anchored box entries (96 anchored file paths). By contrast, all 5 `native:*` hook calls via `codescout box at` inside a linked worktree delivered anchored entries, and 2 MCP calls that pinned `workspace` to the worktree while passing a repo-relative `path` also delivered.

## Reproduction
1. Verified on `HEAD` (`0939b3602`, `experiments` branch).
2. Inspect `src/tools/core/types.rs:1847-1875` (`Tool::call_content`) and `anchored_rel_path` (`src/tools/core/types.rs:572-601`).
3. In a repository with an anchored box entry at `src/example.py` and a linked worktree at `.worktrees/feat/src/example.py`, invoke an MCP file tool (e.g., `read_file` or `edit_code`) against `path=".worktrees/feat/src/example.py"` without setting `workspace` to the worktree root.
4. `anchored_rel_path` strips only `boxes_root_of(project_root)`, producing `".worktrees/feat/src/example.py"` instead of `"src/example.py"`, so `engines::path_delivery` misses the anchor.

## Root cause
`Tool::call_content` (`src/tools/core/types.rs:1847-1875`) computes a single `anchor_root = project_root.map(boxes_root_of)` and calls `anchored_rel_path(&abs, anchor)` (`src/tools/core/types.rs:572-601`), which strips the main checkout root directly without resolving whether `abs` lies inside a linked git worktree. By contrast, `codescout box at` (`src/cli/boxes/at.rs:126-155`) calls `lookup_git_root(&abs)` and `worktree_main_root` per file, stripping the file's own worktree root so `.worktrees/<wt>/<rel>` normalizes to `<rel>`.

## Evidence
- `src/tools/core/types.rs:1847-1875`: `anchor_root` computed once from `project_root`; loop passes `&abs` straight to `anchored_rel_path(&abs, anchor)`.
- `src/cli/boxes/at.rs:126-155`: resolves each file's own git worktree root via `lookup_git_root(&abs)` + `worktree_main_root` and matches anchored entries inside linked worktrees.
- Measured on external consumer repository `usage.db` (2026-12-20..2026-12-24): 328 MCP calls with `.worktrees/<wt>/...` in `path` yielded 0 deliveries; 2 calls with `workspace` pinned to the worktree and repo-relative `path` yielded deliveries; 5 `native:*` calls via `codescout box at` inside a linked worktree yielded deliveries.

## Fix
Normalize each named file in `Tool::call_content` using the same per-file git-worktree root resolution as `codescout box at` (`lookup_git_root(&abs)` + `worktree_main_root`) when `abs` falls inside a linked worktree belonging to `anchor_root`, so `.worktrees/<wt>/<rel>` maps to `<rel>` for `engines::path_delivery`. Add a regression test covering MCP calls with `.worktrees/<wt>/<rel>` paths from the main checkout root.

## Tests added
None yet (filed during Track 5 Gate 2 investigation).

## Resume
Reproduce in a unit/integration test under `src/tools/core/` (or `tests/`), unify `Tool::call_content` worktree path normalization with `src/cli/boxes/at.rs:126-155`, and check whether `s2_live_measure.py` `rel_path` needs matching normalization for S2 `(e)` reads.
