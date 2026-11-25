---
kind: entry
status: open
title: A recovery hint of promote or edit is a dead end when one linking line occurs twice in an entry
anchors:
- src/cli/boxes/promote.rs sha256:fa9ce8b0ddaa6623eb7dac1e42d719b3f9c4e6628dcb52bea46d281fd76af8a6
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

## Summary
After a failed file move, the hint prints one `edit --old/--new` per linking line. `edit` has no replace-all, so a line that occurs twice in one entry cannot be fixed with that call. The hint `mv A/ B/` also nests A inside an existing empty destination folder. Found by the Task 9 review.

## Fix
Print the longer context of the line, or deduplicate. Print `mv A/. B/` or remove the empty destination first.

## Resume
Test both with a duplicated line and an existing empty destination.
