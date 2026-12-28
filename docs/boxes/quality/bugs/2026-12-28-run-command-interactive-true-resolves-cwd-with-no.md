---
kind: entry
status: open
title: run_command interactive=true resolves cwd with no containment check
created: 2026-12-28
entry_kind: bug
log:
- '2026-12-28 open created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
severity: low
status_since: 2026-12-28
---

**What happens:** the interactive path of `run_command` joins `cwd` to the project root and only canonicalizes it (`src/tools/run_command/interactive.rs`, "Resolve working directory"). An absolute path or `../other` runs outside the project. The normal path refuses the same `cwd` with "escapes project root" (`src/tools/run_command/inner.rs`).

**Seen:** by reading the code at `6625b17e2`. Not reproduced with a call.

**Impact:** low. The command text can `cd` anywhere on both paths, so this is an inconsistency of the two paths and not a new reach. A server started with `--locked-project` is the case to check first.

**Wanted:** both paths resolve `cwd` through one function.
