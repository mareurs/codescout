---
kind: entry
status: open
title: Wire the map's project row (entry points and build command) or drop it from the design
created: 2026-12-01
entry_kind: idea
log:
- '2026-12-01 open created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
source: onboarding generated-map branch, task 6 review
status_since: 2026-12-01
when: later
---

**What exists today:** `MapSources.entry_points` and the `entry points: ...` row exist in `render` (`src/map/mod.rs`), and the design lists a project row (`docs/superpowers/specs/2026-12-01-onboarding-generated-map-design.md`, "The map"). `gather` (`src/map/gather.rs`) always passes `None`, so no map shows the row. The row is the first to drop when the map does not fit.

**What is missing:** a source for the row. The project files give `cargo test` where this repository's build command is `./scripts/gate.sh` (design, "Open questions"); the memory `development-commands` already carries the build command and the map already points at it.

**Decision to make:** wire the row from a source that is right, or delete `entry_points`, the row and its test and remove the row from the design. Until then the design names a row that no map has.

**Evidence needed:** the find test (`docs/evals/2026-12-01-onboarding-map-find-test-preregistration.md`) did not test a project row; any gain would need its own arm.
