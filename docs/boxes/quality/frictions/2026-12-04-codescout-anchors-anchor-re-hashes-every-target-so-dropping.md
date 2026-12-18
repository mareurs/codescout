---
kind: entry
status: fixed-verified
title: codescout anchors --anchor re-hashes every target, so dropping one dead anchor silently reaffirms the changed ones
closed: 2026-12-18
created: 2026-12-04
entry_kind: friction
friction_kind: other
log:
- '2026-12-04 inbox created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-18 inbox -> fixed-verified codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: 71d13fb6-69a1-4c81-a031-75bc3b531573
severity: low
status_since: 2026-12-18
tool: codescout anchors
---

## Evidence (auto)

- row 548079 · edit_file · edit_stale_match · 2026-12-04 20:31:55.570 · old_string not found in .codescout/memories/catalog-sql-hazards.anchors.toml. Nearest content at lines 20-22: [[anchors]] path = "docs/trackers/archive/structural-debt-refactor.md" hash = "0779e54072c

## Now

Use `codescout anchors <doc> --drop <stored-target>` to remove a target, including one whose file or symbol is gone. Repeat the flag to remove more targets. The command preserves the remaining hashes. `--anchor` keeps its documented replace-and-rehash behavior.

The CLI regression in `tests/cli_anchors.rs` checks the stored hash and the retained target's `changed` status after a drop. It also checks that an unknown target or a conflicting flag leaves the document intact. Both Rust configurations in `scripts/gate.sh --check` passed. A separate CLI run removed a missing file and a missing heading together, then verified that an explicit `--reaffirm` made the retained anchor fresh.

Implemented in `b94ab061b` (patch-id `3d277ff7346d7cd329270446c2183603c88ac8f3`). The friction status awaits a re-measurement under the box rules.

## Closed

Re-measured 2026-12-18: fix b94ab061b is an ancestor of experiments and installed bb40a5ffc. Replay in a scratch repo with the installed binary: --drop removes a dead target and keeps the other hashes.
