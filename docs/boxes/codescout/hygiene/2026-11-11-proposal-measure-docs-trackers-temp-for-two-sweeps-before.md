---
kind: entry
status: dropped
title: 'Proposal: measure docs/trackers/temp/ for two sweeps before choosing its cleanup policy'
closed: 2026-12-25
created: 2026-11-11
entry_kind: meta
log:
- '2026-12-25 open -> dropped codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

## HY-34 — Proposal: measure docs/trackers/temp/ for two sweeps before choosing its cleanup policy

**Valid:** dated 2026-11-11

**Verdict:** proposal — parked decision, measure first.
**Status:** open — collecting data; first sweep due 2026-11-29.

**Context.** On 2026-11-11 the tracker-organization brainstorm created `docs/trackers/temp/`
for temporary trackers. Its first file is `docs/trackers/temp/artifact-identity-refactor.md`.
The owner decided **not** to design the cleanup policy yet ("we can park this decision until
we measure it"). The sweep measures `temp/` instead, and the policy is decided from that
data.

**What each sweep records for every file under `docs/trackers/temp/`** (add a dated row to
the sweep entry; no cleanup action yet):

| Field | How to read it |
|---|---|
| created | first commit date of the file (`git log --diff-filter=A --format=%cs -- <path>`), or the `### <date> — created` log line if uncommitted |
| last touched | last commit date (`git log -1 --format=%cs -- <path>`) |
| exit stated | does the file name its own exit condition (an `## Exit` section)? yes / no |
| exit fired | has that condition happened? yes / no / unclear — ask the owner if unclear |
| outcome | still in `temp/`, moved to a permanent place, archived, or deleted since the last sweep |

**Proposed detector, not yet active:**

| Fires when | Evidence pair | Proposed fix | Confidence | Cost |
|---|---|---|---|---|
| a file in `temp/` has an exit that fired, or no commit for N days (N unknown — the measurement sets it) | "declared temporary, exit X; observed X happened / no touch since D" | a question to the owner: move, archive or keep | low, by design, until two sweeps of data exist | one `git log` per file; `temp/` is small |

**Conditions every detector proposal carries:** scope the findings to this repo's
`docs/trackers/temp/` only, and a finding is not automatically a fix — a temporary tracker
may stay longer on purpose.

**Decide the policy when:** two sweeps have recorded `temp/` data. The open questions are
what must be left after cleanup (archive, digest, nothing) and who ends a temporary tracker's
life (its own exit condition, an age limit, or the owner).

## Closed

the folder holds two files; the sweep of 2026-11-30 measured nothing there
