---
kind: entry
status: open
title: 'tree schema defaults: a whole-repo symbol search came before the declaring file'
created: 2026-12-14
entry_kind: friction
log:
- '2026-12-14 open created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
status_since: 2026-12-14
---

**Searched:** symbols(name="tree") (noise: 102 matches, mostly probe variables), grep "tree" in src/**/*.rs (noise), read_file src/tools/tree.rs 1-120, grep "limit" in src/tools/tree.rs
**Found in:** src/tools/tree.rs:49 (limit description), src/tools/tree.rs:343 (glob default 100)
**Worth keeping:** For a tool's input schema, grep the tool's source file for the property name first; symbol search for a common word returns noise.
