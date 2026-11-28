---
kind: entry
status: done-archived
title: 'BL-60: the CLI''s `artifact create` / `artifact update` silently drop `time_scope` and `extra`'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-60
**Task:** the CLI's `artifact create` / `artifact update` silently drop `time_scope` and `extra`
**Status:** done-archived
**Status note:** **done-archived** — `0c4931ef`, patch-id `a0a4a3b4…`. Both flags on both subcommands, marshalled at the depth each tool expects; `build_create_tool_args` extracted so the create half is testable without a catalog, as `19289b1f` already did for update. 8 tests, 3 mutations spent — incl. a characterization guard proving the extraction was behaviour-preserving. The bug's "nothing to run" was itself worth running: `--force` present alongside both flags absent proved the gap was current, not a stale build
**Bug:** [[2026-08-30-cli-artifact-drops-time-scope-and-extra]]
**Phase:** 1

### BL-60 — the CLI's `artifact create` / `artifact update` silently drop `time_scope` and `extra`

**Status:** done-archived — shipped 2026-08-30 (`0c4931ef`, patch-id `a0a4a3b4d0ea3f1b1d52e9299b9809dad98fcf05`), tests added, bug file archived. **Valid:** dated 2026-08-31

`docs/issues/archive/2026-08-30-cli-artifact-drops-time-scope-and-extra.md`. A **silent** loss on
the write path: the call succeeds, the fields are gone, and nothing surfaces until someone
diffs intent against the stored row.

It sorts above the other open items because of *which* fields it drops. `extra` is where
`unverified:`, `opened:`, `closed:` and `entry_prefix` live — the fields
`get_guide("tracker-conventions")` builds its whole queryability argument on, and the ones
that make a caveat reachable by a triage query instead of buried in prose. A write path
that drops them defeats the convention at the point of writing.

Not yet scouted. **Run the reproduction before reading its fix plan** — a 2026-08-14 sweep
changed the fix three times that way, and one of those changes inverted the direction.

**Done 2026-08-30 — `0c4931ef`, patch-id `a0a4a3b4d0ea3f1b1d52e9299b9809dad98fcf05`.**

The record said *"Read the two struct pairs side by side; there is nothing to run."*
Running it anyway cost two commands and returned something struct-reading could not:
`--force` was present while both target flags were absent, which proves the gap is in
**the code that ships today** rather than an artefact of a stale build. That is a
different claim from "the flags are missing", and it is the one that licenses the fix.

Shipped both flags on both subcommands, marshalled at the depth each tool expects —
nested in `patch` for update, top level for create — with `--extra` parsed as JSON and
`null` preserved, since `null` is how `extra` deletes a key.

Extracted `build_create_tool_args` from `run_create`. `19289b1f` had already done this
for update, and its doc comment states **this bug's own mechanism**: *"a field can
exist on the struct and never reach the tool … only testable if the translation is
reachable without a catalog."* The create side never got the same treatment, which is
precisely why the identical defect could sit there unobserved. Both halves are now
testable without a catalog.

Eight tests, all of which went compile-error → green, so three deliberate breaks were
spent per `bug-fix-session-log:W-73`. The one worth keeping past this bug is the
characterization guard: dropping `augment.prompt` from the extracted builder fails
`create_still_marshals_every_pre_existing_field`. Nothing else in 4819 tests would
have caught a field silently lost in a 60-line move — the same class of loss as the
bug, arriving by refactor instead of by omission.
