---
kind: entry
status: inbox
title: 'tree does not take depth for max_depth: the call runs one level deep and says ''not applied'''
created: 2026-12-29
entry_kind: friction
friction_kind: param-confusion
log:
- '2026-12-29 inbox created codescout:e617abb0-2813-43ef-9fc7-99fef57f2ad2'
severity: low
status_since: 2026-12-29
tool: tree
---

**What happened:** agents guess `depth`. In a bench of 120 Code Mode runs (2026-12-01) `tree.depth` was 9 of the 19 sampled refusals of undeclared names. Of the others, `grep.max_results` and `read_file.file_path` are understood by the server now.

**Now (2026-12-29, installed 6bff2da3e):** `tree(path="docs/boxes", depth=2)` answers `'depth' is not a parameter of tree — not applied.` and lists one level, so it costs a second call. `symbols` calls the same thing `depth`.

**Fix:** `param_aliases` of `src/tools/tree.rs` maps `depth` to `max_depth`. A client that checks the schema before it sends (Code Mode) still refuses the name; declaring `depth` there instead would help it too.
