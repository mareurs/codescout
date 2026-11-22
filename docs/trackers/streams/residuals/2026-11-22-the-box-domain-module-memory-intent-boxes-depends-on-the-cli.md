---
kind: entry
status: open
title: The box domain module memory::intent::boxes depends on the CLI module cli::boxes::read and back
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:913e8652-e7da-47b8-88c6-4136c700c948'
source: final review of box core part 2, integration of 2026-11-22
status_since: 2026-11-22
---

**Open.** Three layering defects left by box core part 2.

1. `src/memory/intent/boxes.rs` (the domain module of the MCP route) imports `crate::cli::boxes::read::{rows, unparsed_only, unread_json}` (calls at about lines 316, 348 and 727), and `src/cli/boxes/read.rs` imports back from it (`use crate::memory::intent::boxes::{box_query, entry_section_heading, linked_worktree, normalise, DocDoor}`, line 22). That is a call cycle between a domain module and a CLI module. What would close it: move `Row`, `rows` and the liveness rule (not archived, status class live) into `librarian::lifecycle`, beside `load_collection`; both routes then read the rule from there.
2. `linked_worktree` (`src/memory/intent/boxes.rs`, line 67) re-derives what `CurrentProject` already holds (`git_root`, `main_root`) from `lookup_git_root`, `is_linked_worktree` and `worktree_main_root`. It belongs with `current_project` or in `util::path_security`, so one place answers "is this root a linked worktree, and where is its main checkout".
3. The `DocDoor` trait doc says a door has one root, but `LibrarianDoor.root()` is the worktree the CLI resolved while `AdapterDoor.root()` is the main checkout. A caller that reads `root()` gets different directories from the two routes. What would close it: make the two agree, or give the trait two names (`project_root`, `box_root`).

**Came from.** The final review of box core part 2 (Opus), Task 10 of `docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`.
