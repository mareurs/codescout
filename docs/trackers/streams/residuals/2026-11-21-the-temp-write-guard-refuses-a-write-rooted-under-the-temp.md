---
kind: entry
status: open
title: 'The temp-write guard refuses a write rooted under the temp directory: check it against the scratch box before build step 3'
created: 2026-11-21
direction: box
entry_kind: residual
log:
- '2026-11-21 open created codescout:150acfa9-7af0-461a-b307-7948c276939a'
source: docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md
status_since: 2026-11-21
---

**Open.** The live write run of Task 5 was refused at first: "refusing to write an artifact rooted under the system temp dir" (exit 2), because the scratch repository sat under `TMPDIR` (`~/.cache/cc-tmp`). The rerun used an isolated `LIBRARIAN_DB` under the scratchpad. A future live run of a writing verb needs the same override.

**Why it matters.** The spec (build step 3) puts the scratch box outside git, at `<resident root>/<repo>/boxes/<session id>/` (convention `docs/conventions/resident-scratch-location.md`). The plan was to write it with the pure functions of `src/librarian/lifecycle/write.rs` and no catalog, so the guard may not apply. That is a plan, not a verified fact: nobody has run a write into a resident-root path yet.

**Related.** The frictions entry `2026-11-21-doc-create-in-a-temp-rooted-workspace`.

**What would close it.** Before step 3 starts, create a box file under the real resident root with the pure write functions and see whether any guard refuses it; record the result here.
