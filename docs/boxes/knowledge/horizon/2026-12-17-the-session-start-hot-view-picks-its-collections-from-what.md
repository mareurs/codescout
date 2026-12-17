---
kind: entry
status: open
title: The session-start hot view picks its collections from what the session does or how the boxes are used, with the oracle deciding
created: 2026-12-17
entry_kind: idea
log:
- '2026-12-17 open created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
source: operator, 2026-12-17
status_since: 2026-12-17
when: later
---

**What exists today:** the session-start block of `codescout-companion` asks `codescout hot-view` for up to 8 collections, ranked by box (`runtime`, then `quality`, then the rest) and by hot entries, and shows what fits in 3,000 bytes. It never asks for `codescout/*` (kept by skills and schedulers), `knowledge/horizon` (read on purpose) or `quality/bugs`. The pick is the same for every session of a repository. Baseline: [[2026-12-17-baseline-of-the-hot-view-pick-by-name-sessions-touched-0-to]].

**The idea:** pick the collections of the block from what the session does, or from how the boxes are used, and not from a fixed rule. The operator named three inputs:
- the work of the session: its first prompt or its task;
- the use of the boxes: which collections sessions touched lately;
- the oracle (`external consumer oracle`, a primed agent that answers what exists and was decided here) could decide the pick at the start of a session, or again in the middle of one.

**What is missing:**
- The hook runs once, at `SessionStart`, and not on `resume` or `compact`. A mid-session pick needs another trigger (a hook on the prompt or on a first box call). Not checked: which events a hook may use in each harness.
- The oracle costs money and time per question (about 0.2 USD at the time of writing, with a daily limit shared by the sessions). Not checked: the time budget of a `SessionStart` hook, and whether every session start may pay that cost.
- The first prompt is not known at `SessionStart`. A pick from the task needs a later event.
- A cheaper first step may be enough: rank by the collections that sessions touched in the last days. The data exists in the transcripts and in `usage.db`; no hook reads it today.

**What would show it wrong:** a rerun of the probe [[2026-12-17-what-do-sessions-do-with-the-entries-the-session-start-hot]] after the change, with a share of shown entries touched no higher than the rank pick's, or a session start slower or dearer than the value it adds.
