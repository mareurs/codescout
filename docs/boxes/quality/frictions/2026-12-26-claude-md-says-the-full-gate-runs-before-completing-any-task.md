---
kind: entry
status: fixed-verified
title: CLAUDE.md says the full gate runs before completing any task; the accepted ADR says once per release, and a Rust test pins the CLAUDE.md wording
closed: 2026-12-27
created: 2026-12-26
entry_kind: friction
friction_kind: other
log:
- '2026-12-26 inbox created codescout:a703132e-7c6c-4bb0-a792-a09ab1016d6e'
- '2026-12-27 inbox -> fixed-verified codescout:a703132e-7c6c-4bb0-a792-a09ab1016d6e'
session: a703132e-7c6c-4bb0-a792-a09ab1016d6e
severity: low
status_since: 2026-12-27
tool: gate.sh
---

No detail given.

## Closed

Fixed on experiments in d900a010d (CLAUDE.md, its pinned test, gate-ordering.md) and f3408ee46 (docs/RELEASE.md, Commit Discipline). CLAUDE.md now asks for the tests of the change before a task is complete, and for the full gate once per release, as the ADR says. The operator confirmed the rule on 2026-12-27. Verified: prompts:: 192 passed, doc_tool_refs 7, committed_paths 31.
