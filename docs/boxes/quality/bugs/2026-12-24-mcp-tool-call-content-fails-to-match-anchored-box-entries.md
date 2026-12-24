---
kind: entry
status: fixed
title: MCP Tool::call_content fails to match anchored box entries for .worktrees/<wt>/<path> paths (0/328 deliveries vs working codescout box at)
anchors:
- src/tools/core/types.rs sha256:d1c1dc1c6e60747c66db1b80071d23d7fce2ba734e1e28b27f88f9512ea92f76
- src/cli/boxes/at.rs sha256:95f01b8239c351bf5996c932f8be031d855d99171f25ea7497606deba52be13f
closed: 2026-12-24
created: 2026-12-24
entry_kind: bug
log:
- '2026-12-24 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-24 open -> landed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-24 landed -> fixed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: med
status_since: 2026-12-24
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
Added `resolve_anchored_path` (`src/tools/core/types.rs:630`) mirroring `codescout box at`'s linked-worktree resolution (`lookup_git_root` + `is_linked_worktree` + `worktree_main_root`), and updated `Tool::call_content` (`src/tools/core/types.rs:1940`) to resolve each named file into `(own_root, rel)` and dispatch linked-worktree targets through `engines::path_delivery::path_facts_in(&root, own_root, rel, is_write_call, held_write)`.

- Relative `.worktrees/<wt>/<rel>`, absolute worktree, and sibling linked-worktree paths now map to `<rel>` and deliver main's anchored box entries once per shared principal ledger.
- Worktree-only newly created files and worktree-only drifted specs inspect `own_root` (the worktree copy the call touched).
- Workspace members, monorepo subproject boxes, pinned worktrees, relative `gitdir:` pointers, dot segments, repeated separators, and symlinked roots are handled; foreign worktrees, submodules, submodule worktrees, nested repos, `..` segments, directories, and missing files do not falsely match.
- Verified with `193/193` `tools::core::tests`, `cargo clippy -p codescout --lib --tests --features local-embed -- -D warnings`, `cargo clippy -p codescout --lib --tests --no-default-features -- -D warnings`, and `rustfmt --check` on `3661a76ef` (merged cleanly with `feat/knowledge-graph` at `1a9bbd303`).

## Tests added
- `src/tools/core/tests.rs:4939` (`a_call_on_a_real_linked_worktree_path_delivers_anchored_entries`)
- `src/tools/core/tests.rs:5042` (`a_worktree_only_created_file_and_worktree_drifted_spec_deliver_from_main_checkout`)
- `src/tools/core/tests.rs:5127` (`a_linked_worktree_with_relative_gitdir_pointer_delivers_anchored_entries`)
- `src/tools/core/tests.rs:5148` (`foreign_worktrees_submodules_nested_repos_and_dotdot_paths_do_not_falsely_match`)
- `src/tools/core/tests.rs:5243` (`monorepo_member_and_subproject_boxes_resolve_linked_worktrees`)
- `src/tools/core/tests.rs:5320` (`a_call_pinned_to_a_linked_worktree_reads_its_own_boxes_and_isolates_sibling_worktrees`)
- `src/tools/core/tests.rs:5375` (`resolve_anchored_path_handles_dot_segments_double_slashes_and_symlinks`)

## Resume
Closed `fixed` on `experiments` (binary install via `./scripts/rb.sh` deferred until the operator approves installing post-`1a9bbd303` `experiments`).

Follow-up note (not altered here to respect the pre-registered S2 ADR `2026-12-21-s2-experiment-anchored-box-entries-arrive-at-the-edit`): `docs/research/data/2026-11-24-s2-delivery-replay/s2_live_measure.py:159-172` (`rel_path`) still strips only `project_root` and `str(root)` without stripping a linked worktree prefix (`.worktrees/<wt>/`), so post-fix S2 deliveries on main-rooted calls targeting `.worktrees/<wt>/<rel>` will not be matched by `rel_path` in the `(a')` edit denominator unless an explicit ADR ruling updates the measurement script.

## Fix provenance

- **SHA:** `3661a76efd38d07ff858cc33a26a288b758f4eab` (`experiments`)
- **patch-id:** `f6490cb6fe845a481147200bdae430c562f876b2`

## Closed

Fixed in 3661a76ef via resolve_anchored_path and path_facts_in with 7 linked-worktree regression tests
