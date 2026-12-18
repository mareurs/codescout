---
kind: entry
status: fixed-verified
title: 'box <address> list --json: the per-entry sessions field is empty even when the entry''s log line names the creating session'
closed: 2026-12-18
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:ea917d3d-8f7c-4625-b8b4-cc837616ca48'
- '2026-12-18 inbox -> fixed-verified codescout:ea917d3d-8f7c-4625-b8b4-cc837616ca48'
session: ea917d3d-8f7c-4625-b8b4-cc837616ca48
severity: low
status_since: 2026-12-18
tool: codescout box
---

**Repro (generalized):** in a repository whose box entries were made with `codescout box <address> add` from an agent session, `codescout box <address> list --json` returns `"sessions": []` for every entry, while each entry's front-matter `log:` line holds `created codescout:<session uuid>`. Checked on 58 open entries of one collection: all empty.

**Cost:** a consumer that needs "which session made this entry" (for example, to tell whether a live session still owns an open residual) must read the entry files directly, which bypasses the box CLI contract.

**Ask:** fill `sessions` (or a `created_by` field) from the log lines, or document what `sessions` is meant to hold.

## Closed

Fixed by d0d08facc: list and show --json carry created_by, the session id of the entry's first created log item (codescout:<id>, null for anonymous or another actor); sessions keeps its meaning (front-matter-declared sessions). Gate green on the branch before the merge into experiments.
