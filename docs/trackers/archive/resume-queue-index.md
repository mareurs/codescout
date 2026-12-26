---
id: 8ec735bed5ac3fbc
kind: tracker
status: archived
title: Resume queue INDEX — every tracker holding remaining work (RQ-N)
owners:
- marius
tags:
- resume-queue
- index
- cross-machine-handoff
- vacation-stop-2026-09-04
topic: cross-machine handoff and session wrap-up
archived_on: 2026-11-24
entry_high_water_RQ: 4
entry_prefix: RQ
---

# Resume queue INDEX — every tracker holding remaining work (RQ-N)

**One page naming every artifact that holds unfinished work, across all repos on this
machine.** Built at the 2026-09-04 vacation stop so a laptop session can find the open work
without the catalog, which is machine-local and gitignored and therefore absent — silently — on
any other host.

**Read the roster first, then this.** They answer different questions and neither contains the
other:

| surface | axis | scope |
|---|---|---|
| `docs/trackers/resume-vacation-wrapup-2026-09-04.md` (VW-N) | **session → status** at the stop | all repos, point-in-time |
| `docs/TAXONOMY.md` § resume-queue table | **id prefix → file** | codescout only, permanent |
| **this file** (RQ-N) | **tracker → remaining work** | all repos, the resumption view |

## The index

`entries` is the **total** count of `## PREFIX-N` headings in the file, *not* the count of open
ones — no cheap query separates them, and a reader who takes it as a backlog size will
overstate every row. Treat it as "how much is in there", never "how much is left".

### codescout — `/home/marius/work/claude/codescout`

| tracker | prefix | entries | holds | verified |
|---|---|---|---|---|
| `docs/trackers/resume-artifact-chunk-grain-retrieval.md` | `AC` | 3 | (a)-vs-stale-vector decomposition; `c77fb370f61fc309` reconciliation; AE-11/AE-12 suite repair | ✅ authored here |
| `docs/trackers/resume-cross-machine-catalog-restore.md` | `CM` | 10 | what a cross-machine resume restores, decides against, permanently loses | ✅ read |
| `docs/trackers/resume-get-guide-section-grain-phases-2-3.md` | `GG` | 10 | `get_guide` section grain, phases 2 and 3 | ✅ read |
| `docs/trackers/resume-statement-validity-layers-3-5.md` | `SV` | 6 | statement validity, layers 3c/5b | ✅ read |
| `docs/trackers/resume-workspace-pinning-phase-4b-5.md` | `WP` | 5 | per-request workspace pinning, phase 4b + 5 | ✅ read |
| `docs/trackers/gate-contract-consolidation.md` | *(none)* | 0 | five transcriptions of one command list, and what replaces them | ✅ read — prose, declares no prefix, so nothing in it is citable by token |
| `docs/trackers/resume-vacation-wrapup-2026-09-04.md` | `VW` | — | the roster itself; `status: draft` while replies were still arriving | ✅ read |

**Excluded on purpose — three closed records.**
`docs/trackers/resume-tool-surface-budget.md` (`TB`) is `archived`: the stream shipped in full
2026-08-18 and the queue was opened on a false-negative grep.
`docs/trackers/archive/resume-tool-surface-structural-mechanisms.md` (`SM`) joined it **2026-09-06**,
archived after all four of its entries were verified terminal — [[resume-tool-surface-structural-mechanisms:SM-1]] `71c827f9`, [[resume-tool-surface-structural-mechanisms:SM-2]]
`19c0fc09`, [[resume-tool-surface-structural-mechanisms:SM-3]] refuted, [[resume-tool-surface-structural-mechanisms:SM-4]] probed to a fired power probe whose own follow-up is *"a new
pre-registration, not a re-run of this one"*.
`docs/trackers/archive/resume-embedding-transport-stages-1-3.md` (`ET`) joined them **2026-09-06**, when
[[resume-embedding-transport-stages-1-3:ET-3]]'s last residual — the empty `dense_model_name`, an operator decision rather than a code
task — was decided and shipped at `9c03b32f`. All ten ET entries are terminal, and `ET-9`
records T9/T16 as **declined** on its own measurement that they buy manifest honesty and zero
crates. All three are closed records, not remaining work, and listing any of them would inflate
this index.

**What that cost, and it is the reusable part:** `SM` sat here as a row holding remaining work
for three days while holding none, and nothing could detect it — this index verifies that a
tracker *exists and has entries* (§ RQ-2), never that its entries are live, and the tracker's
own `status: active` is set by hand. The two instruments that agree here share the blind spot.
The only thing that separated them was opening the file and reading four Status lines.

**Not enumerated here, by design:** codescout bug files carrying open `## Resume` sections. Two
sessions reported theirs at the stop (`d2bc134a…` across three committed bug files, `08a2785b…`
at `d73ee203`). They are reachable by query and restating them would make this a second roster:

```
doc(action="find", kind="bug",
    filter={"status": {"in": ["open", "taken", "investigating", "zombie"]}})
```
### edproj/edproj-backend — `/home/marius/work/edproj/edproj-backend`

| tracker | prefix | entries | holds | verified |
|---|---|---|---|---|
| `docs/trackers/innovaplan-live-contract.md` | `IPC` | 14 | **the authority for ITS/Innovaplan** per its session's own hand-off | ✅ file + count read |
| `docs/trackers/its-integration-index.md` | *(none)* | 0 | the first file a laptop session opens for ITS; corrected at the stop after leading with pre-27-August prose | ✅ file read |

### report-poc — `/home/marius/work/acme/client/report-poc`

| tracker | holds | verified |
|---|---|---|
| `docs/trackers/ingest-roadmap.md` § *Resume — Phase 3 gold re-authoring* | session `3d806b09…` reported **resume-tracker** | ✅ file and the named section both exist |
| `docs/handoffs/2026-09-04-readiness-erasure-merged-not-deployed.md` | session `8f9907a3…` reported **finalize** | ✅ file exists |
| — | **four sessions whose state was never collected** | ❌ see RQ-3 |

## RQ-1 — This index points; it does not restate, and that is the design

**Valid:** invariant

**Status:** active

Every row names a file and one line of what it holds. None summarises its contents. A summary
here would be a second copy of a live document, and the copy decays while reading identical to
the original — the failure this repo has already paid for at
`docs/trackers/issue-clusters.md` (the one-line `**Members:**` rule, recorded three times in
three places, none of them where an author was standing).

So: **fix drift by re-pointing a row, never by updating a description.** If a row's one-line
summary is wrong, delete the summary rather than correct it.

## RQ-2 — What is verified here, and what is a self-report

**Valid:** dated 2026-09-04

**Status:** active

✅ means **I opened the file on disk from this machine** and, where a count is given, ran it.
Every codescout, edproj and report-poc path above carries ✅ — including the two report-poc files,
whose existence and (for `ingest-roadmap.md`) named `## Resume` heading were both checked.

**What is NOT verified, in any row: that the work described is still outstanding.** File
existence and entry counts are cheap and mechanical; "is this still open" is a judgement inside
each document. A row here proves a tracker exists and holds entries, never that its contents are
live. **Two sessions at this same stop reported that their real debt was prose already in git
that had stopped being true** — a state no `git status`, no enumeration and no index can detect.
Open the file.

The per-session status column of the roster is a **self-report** by each session about itself
and is not re-derived here. Where this index and the roster disagree, the roster is the record
of what was *said* and this index is the record of what is *on disk*.

## RQ-3 — Four report-poc sessions were never collected, and that is this index's known hole

**Valid:** conditional — those four sessions' state is gathered

**Status:** open

The roster's own final row reads `report-poc × 4 — *awaiting*`, with two of them started
2026-08-31 and idle four days at the stop. `*awaiting*` means **the reply had not arrived**, not
that the session was clean.

So the report-poc section above is a floor, not a total. Any conclusion of the form "report-poc has two
open items" is wrong at the unit: it has two *collected* items and four *unknown* ones. On the
laptop, start there — `git status` in that repo plus a read of its own `docs/trackers/`, rather
than trusting either this index or the roster to have spanned it.

**This is the one row where absence of evidence is being reported as absence of evidence.**
Every other row asserts something checked.


**Update, same day, verified rather than relayed — THREE of the four are permanent, not one.** I first recorded "at least one" on the single PID `codescout-69` reported. They then checked all four; I re-checked every PID myself at **06:29:56Z**:

```
4020515  GONE      1888063  GONE      1998425  GONE      3939042  LIVE (state S)
```

Independent cross-check — three sessions are live in report-poc (`1689215`, `3737053`, `3939042`), and only `3939042` is one of the four the roster was waiting on; the other two are the sessions that *did* reply.

So: **3 holes permanent, 1 still closable.** My earlier "at least one" was true and understated by 3×, and understated in the direction that costs — a laptop reader would have chased three sessions that can never answer.

That changes what this row means, and the distinction is the durable part. **"Uncollected" implies a pending action — ask them. "Exited unasked" has none:** the only remaining evidence is whatever that session committed, plus report-poc's own `git status`. A hole that can still be closed and a hole that cannot are different facts, and **nothing in a roster distinguishes them**, because a roster row records the reply that did not arrive and never the process that stopped being able to send one. The row stays accurate while the action it implies silently evaporates — no value changes, only what the value *means*, so re-deriving the field cannot detect it.

**And note how the number was found, because it is the second instance in one hour.** Reasoning from the report gave one; enumerating the population gave three. `RQ-4` has the identical shape — reasoning from `TAXONOMY.md`'s table gave one missing row, counting `resume-*.md` on disk gave three. **Both times the reported figure was a floor presented in a sentence that read like a total.** When a count is about to become an instruction, enumerate the population rather than trusting the report, including your own.
## RQ-4 — `TAXONOMY.md`'s resume-queue table is missing `SM-N`

**Valid:** conditional — the paragraph and table are reconciled

**Status:** open — **two defects, not one**, and a third layer neither author caused.

`docs/TAXONOMY.md:90-92` contradicts itself **inside one paragraph**, before its table is reached:

> **Resume queues (opened 2026-08-28).** **Six** declared ledgers, one per partially-implemented
> work stream… Filename class marker is `docs/trackers/resume-*.md`; **all five** are prose ledgers

Six, then five, in consecutive clauses. The table below carries **six** rows (`SV GG WP ET CM TB`),
so *five* was already wrong on the day it was written — this is not decay, it is an error that
shipped. Found by `codescout-69` (sessionId `f2ab55f8-e3ac-4e0a-9eef-3b92d77bac20`) after I filed
the narrower version below; I verified both clauses at the bytes.

**The second defect is the one I filed:** `SM-N`
(`docs/trackers/resume-tool-surface-structural-mechanisms.md`, 4 entries, `status: active`) is in
neither the prose count nor the table.

**The third layer is decay proper, and nobody caused it.** Counted on disk 2026-09-04 09:2x —
**9** files matching `docs/trackers/resume-*.md` declare an `entry_prefix`, **8** of them
non-archived. Three are absent from the table: `SM` (pre-existing), plus `AC` and `RQ`, both
created within the hour by this same wrap-up. So the table was one short before today and is three
short now.

**Still not fixed here, and the reason is stronger than before.** Neither `codescout-69` nor I
knows whether *six* or *five* was the intended figure, so any repair picks a side by guessing —
and a guess written into a canonical index is worse than a contradiction, because a contradiction
announces itself to the next reader while a confident wrong number does not. Recorded, not
actioned. Detector class: `D1` index-drift in `/codescout-companion:tracker-hygiene` terms, though
the self-contradicting clause is not drift at all — it never matched its own table.

**Note for whoever does reconcile it:** the roster `docs/trackers/resume-vacation-wrapup-2026-09-04.md`
titles itself `VW-N` but declares **no** `entry_prefix` in frontmatter, so its entries are not
citable by token and it is not a declared ledger. Whether it belongs in that table is part of the
same decision.

**Correction 2026-09-06 — the `SM` half closes, and not by anyone fixing the table.** `SM` was
archived that day (all four entries verified terminal), so a queue of *live* resume ledgers is
now correct to omit it, and the `status: active` above is stale from this date. `AC` and `RQ`
are still genuinely absent from `TAXONOMY.md`'s table, and the six-then-five self-contradiction
is untouched — **so RQ-4 stays open on two of its three layers.**

Worth naming because the shape recurs: a row can leave a "missing from the index" list by being
added to the index *or* by ceasing to qualify, and only the first is a repair. Nothing in the
entry's own text distinguishes them, so an entry closed on the second route reads exactly like
one closed on the first.
## Template for new entries

```
## RQ-N — <claim-shaped title>

**Valid:** dated YYYY-MM-DD | invariant | conditional — <event>

**Status:** open | active | done

<the claim, and what would falsify it>
```

## History

### 2026-09-04 — opened at the vacation stop

Created because neither existing surface answers *"which trackers hold remaining work?"*: the
roster is per-session and point-in-time, `TAXONOMY.md` is per-prefix and codescout-only. Rows
derived by reading each file from this machine at 09:1x; the four uncollected report-poc sessions
(RQ-3) were the hole at creation and are recorded as such rather than omitted.
