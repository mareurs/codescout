---
kind: entry
status: wontfix
title: Trackers apply cannot select an alternate old catalog root
anchors:
- src/cli/trackers.rs sha256:49c586045ccab0b059b41607e5510bc2b9fd50fbd4e219e7958dbf4231db0b6a
closed: 2026-12-06
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:anonymous'
- '2026-11-28 open -> landed codescout:anonymous'
- '2026-12-06 landed -> wontfix codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
severity: medium
status_since: 2026-12-06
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

## Fix
Pass repeatable `--old-root` values to the cutover precondition and name the option in the refusal.

## Tests added
`apply_accepts_multiple_old_catalog_roots` failed on the old CLI parser. `apply_checks_catalog_only_facts_under_an_old_root` verifies that the alternate-root catalog still prevents deleting a source with catalog-only facts.

## Resume
Verify the verbatim root spelling against the original Windows catalog when available.

## Fix provenance

- **SHA:** `1668e3b278cd17ef3191b0e676c012a2b5b305cb` (`bug/copilot-cli-handshake-and-migration-frictions`)
- **patch-id:** `6bbc666500f316d98ecb86aa482bb9df30d65434`

## Closed

The catalog-facts check is deleted in E8-6: `trackers apply` reads no old catalog, so there is no root to select. `--old-root` is a hidden flag that is accepted and ignored.
