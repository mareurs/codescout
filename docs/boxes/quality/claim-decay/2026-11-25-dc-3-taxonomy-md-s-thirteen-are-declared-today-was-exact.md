---
kind: entry
status: fixed-once
title: 'DC-3: TAXONOMY.md''s "Thirteen are declared today" was exact when measured and became wrong two days later'
created: 2026-11-25
entry_kind: claim
log:
- '2026-11-25 fixed-once created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** DC-3
**Date:** 2026-08-26
**Title:** TAXONOMY.md's "Thirteen are declared today" was exact when measured and became wrong two days later
**Site:** docs/TAXONOMY.md:21
**Decay kind:** measured-value-drift
**Surface:** doc
**Repair trigger:** none
**Automatable:** yes
**Found by:** incidental
**Cost:** low
**Status:** fixed-once
**Asserted:** Thirteen declared prefixes (measured 2026-08-19)
**Actual:** Fourteen from 2026-08-21; fifteen once DC was added
**Magnitude:** wrong for 5 days before anyone noticed; off by one at discovery
**Detectable by:** a doctor check counting entry_prefix: declarations across frontmatter and comparing against the figure TAXONOMY.md states. Same check SHAPE as [[2026-11-25-dc-1-server-rs-calls-tracker-conventions-10-4-kb-it-is-33-4:DC-1]]: a number written in prose about a corpus that grows, with no consumer that would fail
**First written:** measured 2026-08-19; invalidated 2026-08-21 by 711a25cf declaring entry_prefix: CTX

## DC-3 — TAXONOMY.md's "Thirteen are declared today" was exact when measured and became wrong two days later

**Site:** `docs/TAXONOMY.md:21`.

**Asserted:** *"**Thirteen are declared today** (measured 2026-08-19 …): AA, CAP, F, FND,
FT, GF, H, HY, R, S, SD, U, W."*

**Actual:** fourteen from 2026-08-21 — `711a25cf` declared `entry_prefix: CTX` on
`docs/trackers/archive/context-performance.md` two days after the measurement. Fifteen once `DC`
was added by this session. **Wrong for five days.**

**Repair trigger:** `none`. Declaring a new prefix is a routine, encouraged act; nothing
about it re-counts the prose that states the total. The measurement even names its own
method (*"by reading `entry_prefix:` out of every frontmatter block"*) — which is to say
it is trivially re-runnable, and was never re-run.

**Detectable by:** a `doctor` check counting `entry_prefix:` declarations and comparing
against the figure `TAXONOMY.md` states.

**Why this one matters most.** It is the second instance of a single shape, and the shape
is narrow enough to automate: **a number written in prose about a corpus that grows, with
no consumer that would ever fail.** [[2026-11-25-dc-1-server-rs-calls-tracker-conventions-10-4-kb-it-is-33-4:DC-1]] is a byte count beside an `include_str!` target;
DC-3 is a cardinality beside a set of frontmatter declarations. Both were *exact when
written* — neither is an authoring error — and both were found by a human reading nearby
text for an unrelated reason. Two instances is the threshold at which this stops being
anecdote: **a written count is a claim with a measurable referent and no repair trigger**,
and that is a checkable class, not a discipline problem.

**Found by:** incidental — noticed while adding the `DC-N` row to the same table.

**Valid:** dated 2026-08-26

**Rests on:** `711a25cf` (2026-08-21) being the commit that declared `CTX`, measured with
`git log --diff-filter=A` and `git log -S` this session.
