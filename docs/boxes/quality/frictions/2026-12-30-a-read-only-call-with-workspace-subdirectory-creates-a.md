---
kind: entry
status: inbox
title: A read-only call with workspace=<subdirectory> creates a .codescout folder inside that subdirectory
created: 2026-12-30
entry_kind: friction
friction_kind: other
log:
- '2026-12-30 inbox created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-30
tool: symbols
---

Running a read-only call such as `symbols(path="**/*", workspace="<repo>/scripts")` where `workspace` points to a plain subdirectory rather than a project root creates `scripts/.codescout/` (`memories/`, `private-memories/`, `write.lock`, `usage.db`). In addition, the refusal hint for an absolute glob tells the caller to use `workspace=`, so an agent that passes the subdirectory path instead of the repository root leaves `.codescout/` files behind on a read.

**Next step:** Decide whether a pinned read-only call should avoid creating `.codescout/` when the target directory is not an initialized project root.
