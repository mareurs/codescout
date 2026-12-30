---
kind: entry
status: inbox
title: 'symbols: the 5 s limit of the pointer search after a zero under a path does not cut its synchronous parts'
created: 2026-12-30
entry_kind: friction
friction_kind: other
log:
- '2026-12-30 inbox created codescout:a5df1763-2b2a-4ecd-a477-eb4ca3bf4205'
session: a5df1763-2b2a-4ecd-a477-eb4ca3bf4205
severity: low
status_since: 2026-12-30
tool: symbols
---

Read in the code on 2026-12-30, latency not measured. `found_elsewhere` (src/tools/symbol/symbols.rs) wraps `search_project_symbols` in `tokio::time::timeout(FOUND_ELSEWHERE_TIMEOUT, ..)`. A timeout acts only where the future yields. Two parts of that search have no await: the `ignore::WalkBuilder` walk of the root, and the last tree-sitter loop, which reads every accepted file and parses those that hold the name. On a large tree a zero can therefore take longer than 5 s, and it holds a runtime worker for that time. Check first: time a zero under a path on the largest indexed repository. If it passes 5 s, test a deadline inside both loops, or run them with `spawn_blocking`.
