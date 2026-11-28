---
kind: entry
status: open
title: Trackers apply cannot select an alternate old catalog root
anchors:
- src/cli/trackers.rs sha256:49c586045ccab0b059b41607e5510bc2b9fd50fbd4e219e7958dbf4231db0b6a
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:anonymous'
severity: medium
status_since: 2026-11-28
---

## Summary
`trackers apply` cannot map historical catalog paths under an alternate spelling of the checkout root.

## Symptom
`The old catalog on this machine has no rows for this repository`.

## Reproduction
At `75669938e`, invoke `trackers apply map.toml --old-root <absolute path>`. The CLI does not accept the option.

## Root cause
`catalog_facts` passes an empty `old_root` to `cutover::load_and_plan` even though the shared planner supports alternate roots.

## Evidence
Windows report `5eee095db`, section 2. The catalog used a verbatim Windows root; only the cutover commands let the operator supply that spelling.

## Resume
Pass repeatable `--old-root` values through to the same cutover precondition.
