---
kind: entry
status: landed
title: the memory type holds the status in-force but names its verb confirm, so a_type_that_holds_the_target_of_a_verb_has_that_verb fails
anchors:
- src/librarian/lifecycle/types/memory.md sha256:17f3e710cb15b3cd5c41eaf918f9eb23e6477a4301810317f69033587348c29d
created: 2026-12-21
entry_kind: bug
log:
- '2026-12-21 open created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-22 open -> landed codescout:53442150-b8fe-42da-8e11-5db8672645c2'
severity: med
status_since: 2026-12-22
---

**What happens:** `cargo test --lib cli::boxes` on `experiments` at `7d7e97dc3` fails one test: `cli::boxes::natural::tests::a_type_that_holds_the_target_of_a_verb_has_that_verb` (`natural.rs:272`): "memory holds `in-force`, the target of `enforce` of law; left: None, right: Some("in-force")".

**Cause:** the `law` type maps `enforce` to `in-force`. The `memory` type (added with the memories box, `1e236ff15`) also has the status `in-force`, but its verb for it is `confirm` (`types/memory.md`, `verbs:`), so it has no `enforce`. The test states the rule: a type that holds the target status of another type's verb must have that verb. A natural call `<box> enforce <key>` on a memory is therefore refused while `confirm` works.

**Not caused by:** the help-predicate refactor in worktree `help-one-rule`, which touches only `src/cli/boxes/{mod,changes,migrate,mv}.rs`. The failing test reads the core type files only.

**Fix choices (the author of the memory type decides):** add `enforce: in-force` next to `confirm` in `memory.md`, or rename the status of `memory` so that it is not the target of a verb of another type, or change the test's rule. A full gate stays red on this until one of them lands.

**Found by:** the targeted run of `cli::boxes` on 2026-12-21: 1599 passed, 1 failed.
