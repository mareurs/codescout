---
kind: entry
status: dropped
title: I claimed frictions/ is one file per entry; its 16 FR-N are defined in index.md
closed: 2026-12-17
created: 2026-11-11
entry_kind: friction
log:
- '2026-12-17 open -> dropped codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-1 — I claimed frictions/ is one file per entry; its 16 FR-N are defined in index.md

**Valid:** dated 2026-11-11

**Severity:** med · **Category:** stale-claim · **Status:** open

**Observed:** During the brainstorm I told the operator, and the parallel identity session
(message 2026-11-11), that `docs/trackers/frictions/` and `docs/trackers/issue-clusters/`
"already have one file per entry". The scout shows that only `issue-clusters/` has that shape:
each `IC-N-<slug>.md` defines its own `## IC-N — <title>` heading (for example
`IC-3-declared-not-wired.md` line 14). `frictions/index.md` defines all 16 `FR-N` entries as
headings inside the index (`grep -cE '^#{2,3} FR-[0-9]+ [—–-] '` → 16), and the files beside it
are evidence files ("Ledger entry: [[2026-11-10-symbols-answers-0-matches-as-success-when-the-language:FR-5]] in index.md"). Their names carry no `FR-N`, although
the index says they live at `FR-N-<slug>.md`.

**Cost:** The identity spec (280e77b90, § Key rule) uses `frictions/FR-3-<slug>.md` as its
example of a per-entry ledger folder. The rule it derives (a folder key owns the tokens of every
file inside the folder) is still right for the planned layout, but the example describes a
shape that does not exist yet. If a builder used `frictions/` as a fixture, the test would not
match reality.

**Fix:** Tell the identity session that `frictions/` is index-defined today, and that
`issue-clusters/` is the real per-entry example. In the migration, `frictions/` must move its
16 definitions out of `index.md` into the entry files.

**Index row:** | F-1 | 2026-11-11 | med | stale-claim | open | **frictions/ is not one-file-per-entry** — FR-N are defined in index.md; only issue-clusters/ has the shape |

## Closed

Swept 2026-12-17 (D16). docs/trackers/frictions/index.md is gone; quality/frictions has one file per entry.
