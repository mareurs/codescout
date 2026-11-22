---
kind: entry
status: done
title: 'The temp-write guard refuses a write rooted under the temp directory: check it against the scratch box before build step 3'
closed: 2026-11-22
created: 2026-11-21
direction: box
entry_kind: residual
log:
- '2026-11-21 open created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-11-22 open -> done codescout:150acfa9-7af0-461a-b307-7948c276939a'
source: docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md
status_since: 2026-11-22
---

**Result (2026-11-22, read from the code and the machine, no run of step 3 code because none exists).** The guard (`src/librarian/tools/temp_write_guard.rs`) refuses only when the root is under `std::env::temp_dir()` (compared as a path prefix, component by component), the catalog is a file outside temp, and `CODESCOUT_ALLOW_TEMP_WORKSPACE` is not `1` or `true`. Its only callers are the door paths `create.rs:590` and `reindex.rs:371`; the pure functions of `src/librarian/lifecycle/write.rs` never call it, so a scratch box written by the binary with them is not subject to it. On this machine `TMPDIR` is `/home/marius/.cache/cc-tmp` and the default resident root is `/home/marius/.cache/codescout-resident`: siblings, so even a door write there would pass. **Where it would fire:** `CODESCOUT_RESIDENT_ROOT` (or `XDG_CACHE_HOME`) set to a directory under `TMPDIR`, and only if the writer goes through the door with the real catalog. **Not verified:** the step 3 writer itself. Its plan must keep the writer off the door, or check that edge. Earlier text of this entry follows. The live write run of Task 5 was refused at first: "refusing to write an artifact rooted under the system temp dir" (exit 2), because the scratch repository sat under `TMPDIR` (`~/.cache/cc-tmp`). The rerun used an isolated `LIBRARIAN_DB` under the scratchpad. A future live run of a writing verb needs the same override.

**Why it matters.** The spec (build step 3) puts the scratch box outside git, at `<resident root>/<repo>/boxes/<session id>/` (convention `docs/conventions/resident-scratch-location.md`). The plan was to write it with the pure functions of `src/librarian/lifecycle/write.rs` and no catalog, so the guard may not apply. That is a plan, not a verified fact: nobody has run a write into a resident-root path yet.

**Related.** The frictions entry `2026-11-21-doc-create-in-a-temp-rooted-workspace`.

**What would close it.** Before step 3 starts, create a box file under the real resident root with the pure write functions and see whether any guard refuses it; record the result here.
