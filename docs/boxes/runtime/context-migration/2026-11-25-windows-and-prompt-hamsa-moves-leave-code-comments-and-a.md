---
kind: entry
status: blocked
title: windows and prompt-hamsa moves leave code comments and a memory anchor that cite the old ledger names
created: 2026-11-25
entry_kind: residual
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 open -> blocked codescout:post-release-d16'
- '2026-12-18 edited:revisit_by codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 edited:revisit_when codescout:53442150-b8fe-42da-8e11-5db8672645c2'
revisit_when: the next edit of each commented file, or the E8 sweep
status_since: 2026-12-17
---

**What is left (2026-11-25, after the moves of `windows-platform-support` and `prompt-hamsa-audit-log`):**
- About 20 code comments cite the old ledgers by name (`Ledger: prompt-hamsa-audit-log A-25` in `src/prompts/mod.rs`, `docs/trackers/prompt-hamsa-audit-log.md A-28` in `src/server.rs`, `src/librarian/catalog/augmentation.rs`, `src/librarian/tools/doctor.rs` and others). They are evidence trails, not paths a program reads. `src/operator_rules/rule.rs:366` holds the citation `prompt-hamsa-audit-log:A-21` in a test fixture and its assertion.
- `.codescout/memories/research/loadbearing-mcp-guidance.anchors.toml` anchors the path `docs/trackers/prompt-hamsa-audit-log.md`, which no longer exists. The anchor was already stale before the move.
- `docs/research/*` and `docs/issues/archive/*` that cite the old paths stay as written (history).

**Not done on purpose:** a blind repoint turns history into false statements (see the entry on `box repoint`). Each comment names an audit that is now an entry titled `A-N: …` of the box `prompt-hamsa`, so a grep for `A-25` still finds it.

**Done when:** the next edit of a commented file fixes its comment, or E8 sweeps the rest.

## Now

Narrowed 2026-12-17: the anchors file is gone (`39daa4a8c`) and `augmentation.rs` does not exist. 12 mentions of `prompt-hamsa-audit-log` remain in 9 files under `src/`, as evidence trails. Waits on the next edit of each commented file, or on the E8 sweep.
