---
kind: entry
status: open
title: 'nested collections: plugin change and deferred minors after feat/nested-collections'
created: 2026-12-16
entry_kind: residual
log:
- '2026-12-16 open created codescout:anonymous'
status_since: 2026-12-16
---

Branch feat/nested-collections (worktree .worktrees/nested-collections, head ffb838011, gate green) is not merged. Waiting on the operator:
1. claude-plugins/codescout-companion/skills/box-layout/layout_changes.py:37 COLLECTION_README reads only docs/boxes/<box>/<collection>/readme.md; it needs the nested form and its test (layout-changes.test.sh). Another repository: needs the operator's go-ahead.
2. Merge of feat/nested-collections into experiments.
Deferred minors (worth a bug if any): scripts/box_scripts_folders.py:15 skips a folder named `tests` at any depth (a collection q/tests has verbs that escape the three guards; drop the skip); `_target(collection="cm")` in codescout.py builds harness/cm for nested harness/evals/cm; open.rs:851-876 missing_boxes compares segments()[0] only and empty state/<box>/<group> folders print `box missing:` noise; box mv stub removal runs even when a group remove_dir failed (mv.rs apply) and the module doc overclaims resumability; hint_target call sites lack nested tests; collection_targets/hint_target print a bare leaf that may equal a box key; src/map/gather.rs:91 BoxRow.key is the full path so well-known keys (bugs, adr) match only by template for nested collections; MCP doc create collection="harness/evals" (a group) is NotFound; the repo-wide check (root.rs:482) runs layout findings for the root ledger only; stale comments roles.rs:15, names.rs:120, timeline.rs:947, collection/tests.rs:673, READMES_AT; one condition has two remedy texts ("use another name" vs "move it by hand").

**Promoted from:** scratch box of session d1d6f030-29df-4658-823a-f71cf4cd57ee, entry 2026-12-15-nested-collections-plugin-change-and-deferred-minors-after (moved by the root view of a call with no session)
