---
kind: entry
status: open
title: 'B1 as planned would stay red: a test of decisions.rs imports the CLI, four more callers move, and the test to move needs a CLI fixture'
created: 2026-11-23
entry_kind: friction
status_since: 2026-11-23
---

## F-7 — B1 as planned would stay red: a test of decisions.rs imports the CLI, four more callers move, and the test to move needs a CLI fixture

**Valid:** dated 2026-11-23

**Observed:** Scout of B1 on `experiments` at 30075a045, after E6a Task 5 (5c91e69a2) reached it. The three call sites in `src/memory/intent/boxes.rs` (482, 517, 1023) and the four items in `src/cli/boxes/read.rs` (`Row`, `rows`, `unparsed_only`, `unread_json`) are where the plan says. Three differences from the plan:

1. The guard test `memory_intent_imports_nothing_from_the_cli` bans `crate::cli::` in every file under `src/memory/`. `src/memory/intent/decisions.rs:762`, inside its `mod tests`, imports `crate::cli::boxes::door::LibrarianDoor`. The guard would stay red after the move.
2. The plan names `read.rs` and `boxes.rs` as the only files to repoint. `Row` and `rows` are also used in `src/cli/boxes/write/rewrite.rs:13`, `unparsed_only` in `src/cli/boxes/write.rs:1413` and `1439`, and `unread_json` in `src/cli/boxes/check.rs:27`.
3. The test `rows_run_newest_created_first_and_key_breaks_a_tie` uses `Repo` from `cli::boxes::tests`. A moved test would import the CLI again.

**Resolution:** The guard scans non-test code only: the text before `#[cfg(test)]` + `mod tests`, and no file named `*tests.rs`. `read.rs` re-exports the four items with `pub(crate) use`, so the other callers keep their paths and the plan stays one definition per item. The moved test is rebuilt on a tempdir, as `root.rs` `ledger` does.

**Index row:** | F-7 | 2026-11-23 | med | plan-drift | open | **B1 as planned would stay red: a test of decisions.rs imports the CLI, four more callers move, the test to move needs a CLI fixture** |
