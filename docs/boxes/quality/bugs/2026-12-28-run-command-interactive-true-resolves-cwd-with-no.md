---
kind: entry
status: fixed
title: run_command interactive=true resolves cwd with no containment check
closed: 2026-12-28
created: 2026-12-28
entry_kind: bug
log:
- '2026-12-28 open created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
- '2026-12-28 open -> fixed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-28
---

**What happens:** the interactive path of `run_command` joins `cwd` to the project root and only canonicalizes it (`src/tools/run_command/interactive.rs`, "Resolve working directory"). An absolute path or `../other` runs outside the project. The normal path refuses the same `cwd` with "escapes project root" (`src/tools/run_command/inner.rs`).

**Seen:** by reading the code at `6625b17e2`. Not reproduced with a call.

**Impact:** low. The command text can `cd` anywhere on both paths, so this is an inconsistency of the two paths and not a new reach. A server started with `--locked-project` is the case to check first.

**Wanted:** both paths resolve `cwd` through one function.

## Closed

Fixed on fix/interactive-cwd-containment (97328e0e1, 41137eb0c; Opus r2 APPROVE; merged into experiments). Exposed inner::resolve_work_dir as pub(super) and replaced interactive.rs's inline canonicalization so both run_command paths share one cwd resolution + containment check (covering absolute outside paths, ../ traversal, symlink escapes, --locked-project, and workspace_override). Verified with 528 passing run_command:: tests and clean default + --no-default-features clippy.
