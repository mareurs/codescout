---
kind: tracker
status: archived
title: Archive cadence policy for usage / friction trackers
owners: []
tags:
  - archive
  - lifecycle
  - dx
  - convention
---

# Tracker — Archive cadence policy

## Ratified — 2026-08-16

**The leans below are now decisions.** This document sat three months past its
own `wontfix` deadline (§ Decision criteria) while the cost it predicted
compounded. Settling it rather than re-deriving it.

| Surface | Ratified | vs. draft |
|---|---|---|
| 1. Status vocabulary | **A** — cite the master-side SHA; lifecycle stays informal | unchanged |
| 2. Archive trigger | **ii + iv** — quarterly manual pass, accelerated by release cuts, **plus promote-or-die** | **overturned** |
| 3. Archive destination | **a**, **narrowed 2026-08-17** — `docs/trackers/archive/`, one file per source tracker, for ENTRY-level archival; whole-file archival takes a `-YYYY-MM-DD` suffix | **amended** (see §3) |
| 4. Recovery | the librarian's archived-but-indexed model; no new infra | unchanged |

**Why surface 2 was overturned.** The draft rejected (iv) promote-or-die as *"too
aggressive — promote-when criteria are often legitimately deferred for good
reasons."* That judgement was made when `reconnaissance-patterns.md` held **5**
R-N entries; it now holds **90** (2,221 lines, 242 KB), and the deferral turns
out not to be deliberate. On 2026-08-16, [[reconnaissance-patterns:R-89]]'s promote-when criterion — *"one
more instance where a stale-build assumption reaches a committed claim"* — had
already **fired**, and nothing had noticed; it was found by a session reading the
entry for an unrelated reason, which then supplied the fourth instance itself.

A criterion nobody harvests is not a deferred decision, it is an unread one. The
quarterly pass alone gave it three months of silence. Promote-or-die gives it a
deadline, and the draft's stated objection does not survive the evidence that
accumulated after it was written.

**Operative form.** An entry is archive-eligible when any holds:

- its declared `promote-when` criterion has fired — promote it to its permanent
  surface (CLAUDE.md, an ADR, a skill), or flip it `wontfix`;
- it is 90 days past its date with the criterion unmet and no action taken;
- it carries no `promote-when` at all and is older than 90 days — an entry with
  no exit condition cannot be triaged, and writing one retroactively is the
  triage.

Archiving is not deletion: entries move to `docs/trackers/archive/`, stay indexed
by the librarian, and remain citable by artifact id (surface 4).

**Scope note.** The draft's § Pointers lists the trackers this covers, with
line counts from 2026-05-24. Those counts are the argument now, not the
inventory: `reconnaissance-patterns.md` went 5 → 90 entries under a policy that
named it and was never applied.

## Why

Trackers (U-N, F-N, H-N, R-N, T-N) accumulate without a rhythm. `codescout-usage-frictions.md` reached **18 entries / 528 lines** by 2026-05-23; **13 of 18 are closed** but none have been archived. The pattern is the same across the other trackers. Two problems compound:

1. **Bloat without triage** — every reader (human or agent) loads the full 528 lines of history every time they look at the file. Closed-and-cited entries earn their place historically, but their cost lives in present-tense context budgets.
2. **"Shipped" is ambiguous** — T7 (2026-05-24) discovered that `Status: fixed-shipped` in U-N has been used to mean "shipped to experiments" silently, never "shipped to master." Four entries ([[codescout-usage-frictions-2026-q2:U-7]], [[codescout-usage-frictions-2026-q2:U-8]], [[codescout-usage-frictions-2026-q2:U-15]], [[codescout-usage-frictions-2026-q2:U-17]]) had citations to orphaned experiments-side SHAs for fixes that never reached master users. T11 reconciled the citations; the semantic ambiguity remains.
3. **Citation drift on long-lived branches** — T11's reconciliation itself demonstrated the deeper problem: every rebase of `experiments` reassigns SHAs, so any non-master citation is a moving target. Within the same session, my own 8 commits were re-SHA'd by a concurrent agent's rebase. The U-N tracker's "fixed-shipped" claim is honest only at the instant it's written.

The proposal — define a policy that addresses **all three** dimensions:
1. When does an entry move from active to archived?
2. What does "shipped" actually mean — and how do we cite SHAs that survive rebases?
3. Where do archived entries live, and how are they recovered for forensic queries?



## Decision (2026-05-24)

Promoted from draft to active. Lean chosen for each design surface:

**1. Status vocabulary — chosen: A (SHA-citation qualifier).**
The T11 convention is the canonical format. New U-N / H-N / R-N closures cite as one of:
- `(master:<sha>)` — fix has shipped to master and is reachable by `git branch --contains <sha>` from master.
- `(experiments:<sha>, not-yet-on-master)` — fix exists on experiments only; awaiting cherry-pick or release cut. The qualifier is mandatory — bare `<sha>` without branch scope is ambiguous and not allowed.
- `(claude-plugins:<sha>)` / `<repo>:<sha>` — for cross-repo fixes. The repo prefix carries branch context (master assumed unless qualified).
- `(in-place)` — for files outside git (e.g. `~/.claude-kat/CLAUDE.md`). No SHA citation needed.

No new status enum values. `fixed-shipped` is retained as the closure label; precision lives in the citation.

**2. Archive trigger — chosen: ii + iii hybrid.**
- Eligibility: status is closed AND (a) SHA is on master, OR (b) closure is `wontfix` / `by-design` / `substrate-caught` (no SHA dependency), OR (c) cross-repo closure with verified target-branch coverage.
- Cadence: manual quarterly pass + accelerated by release cuts. Each archive pass moves eligible entries; ineligible entries (e.g. `experiments-only`) stay in the active file until promoted.
- First pass: today (2026-05-24) — pilot on the unambiguous category (b) cases to validate the flow.

**3. Archive destination — chosen: time-partitioned per-tracker archive files at `docs/trackers/archive/`.**
- Naming: `docs/trackers/archive/<tracker-basename>-<YYYY>-q<n>.md`. E.g. `docs/trackers/archive/codescout-usage-frictions-2026-q2.md`.
- Frontmatter on the archive file: `kind: tracker`, `status: archived`, `title: <original title> — archive 2026 Q2`, `tags: [..., archived]`.
- The active tracker stays at `status: active` and retains the entries that weren't yet eligible.

**4. Recovery — chosen: rely on the librarian's archived-but-indexed model.**
- `doc(action="find", kind="tracker", include_archived=true)` returns archived trackers alongside active ones.
- Cross-references in active entries cite the archive artifact id, not the file path. The librarian's `id` field is durable across renames.
- No new infra.

### What this changes going forward

- Every new U-N / H-N / R-N closure must use one of the citation shapes above. The T11 convention is now mandatory, not optional.
- Quarterly archive pass: scheduled for end of Q2 2026 (June 30) and Q3 2026 (September 30). Execute via a focused session.
- Release-cut acceleration: when a release ships, run an archive pass against the shipped SHA range as part of the release checklist.

### Status of this proposal

Active. Implementation begins with the pilot pass today. Promote-when criterion (one option per surface + a first pass executed) is satisfied on commit.

## Design surfaces (open)

### 1. Status vocabulary — qualifying "shipped"

The current `fixed-shipped` / `partially-shipped` / `wontfix` / `open` / `closed via H-X` is informal. Two paths to make branch-scope explicit:

- **A. Add the qualifier to the SHA citation, keep the status field unchanged.**
  T11 introduced this convention organically: `(experiments:<sha>, not-yet-on-master — awaiting cherry-pick)` and `(master:<sha>)`. Read-friendly; no schema change; relies on the *author* to use the qualifier consistently.
- **B. Add new status enum values.**
  `fixed-on-experiments` / `fixed-on-master` / `wontfix` / `open`. Schema-enforceable (a status field validator could reject `fixed-shipped` going forward). Stricter; requires migration of existing entries.
- **C. Both.**
  Status enum captures the *coarse* state (one of three values); SHA citation captures the *precise* commit. Most rigorous; highest taxonomy load.
- **Lean: A.** Smallest disruption, captures the distinction where it matters (the citation), leaves the lifecycle informal. The T11 convention has already shipped on 4 entries; doubling down on it is cheaper than introducing a parallel enum.

### 2. Archive trigger — when does an entry move?

- **i. Status + time.** Entry is `fixed-on-master` (or whatever closed status) AND `last_verified_at > 30 days ago` → archive. Strict but predictable. Issue: requires a `last_verified_at` field on every entry (currently only present on some).
- **ii. Status alone, manual archive pass.** Entry is closed → eligible. Archive is a scheduled manual operation (quarterly, or after each release cut). Cheap; relies on human cadence.
- **iii. Release-tied.** Archive on each release cut: every entry whose fix is in the released SHA range moves to archive. Tightest coupling to ship cadence; needs a release-cut rhythm to exist first.
- **iv. Promote-or-die.** Entry past its declared `promote-when` criterion + N days without action → flips to `wontfix` and archives. Aggressive; treats promote-when as a real deadline.
- **Lean: ii + iii hybrid.** Manual pass at quarterly cadence (cheap default), accelerated by release cuts when they happen. Promote-or-die (iv) is too aggressive — promote-when criteria are often legitimately deferred for good reasons.

### 3. Archive destination — where do they go?

- **a. One archive file per tracker, time-partitioned.**
  `docs/trackers/archive/codescout-usage-frictions-2026-q2.md`, etc. Easy to grep across history; partition keys avoid one mega-file. Lean.
- **b. Per-entry archive files.**
  `docs/trackers/archive/U-7.md`, etc. One file per archived entry. Maximally surgical but high file count.
- **c. Move to repo-wide archive directory.**
  `docs/archive/trackers/codescout-usage-frictions-<timestamp>.md`. Consistent with existing `docs/issues/archive/` pattern. Lean.
- **Lean: a or c, picking one.** Both are reasonable; pick the one that matches the existing archive convention. Currently `docs/trackers/archive/` is the active convention.


#### Amendment — ratified 2026-08-17: surface 3 conflated two different operations

Ratified surface 3 is **(a)** — `docs/trackers/archive/`, one file per source tracker, no
timestamp. That is correct for the operation it was written about and wrong for a second
operation it does not distinguish. The two:

| Operation | What moves | Ratified (a) verdict |
|---|---|---|
| **Entry-level archival** | individual `U-7` / `R-91` entries move out of a live ledger into its archive **companion**, which is appended to again and again | **(a) is right — keep it, no timestamp** |
| **Whole-file archival** | the tracker itself wraps (the hygiene skill's D10 distill-then-archive) and the whole file leaves the live dir once | **(a) is wrong — a timestamp belongs here** |

**Why (a) must stay for entry-level archival.** The companion is a *destination*, not a
snapshot — `docs/trackers/archive/reconnaissance-patterns-archived-entries.md` is written to
repeatedly. Timestamping it would mint a new file per sweep, and forking a ledger's archive
splits one namespace across two files, so each shared token gains a second definer and
becomes ambiguous. That is not hypothetical: it happened on 2026-08-17, and
`get_guide("tracker-conventions")` § *Compaction and archival* now carries the rule — *check
for an existing archive artifact before creating one*. A timestamp convention here would
make that mistake the default.

**Why a timestamp belongs on whole-file archival.** Three reasons, in ascending order of
how hard they are to work around:

1. **The name is the only surviving record of when the stream wrapped.** Once the file is
   out of the live dir, nothing else on disk says it; frontmatter `status: archived` carries
   no date, and the catalog's `updated_at` is machine-local and gitignored.
2. **The corpus already disagrees with itself.** *Measured 2026-08-17* over the 48 files in
   `docs/trackers/archive/`: **11 carry a date token in three different shapes** — date-prefix
   (`2026-06-09-index-freshness-signal-for-consumers.md`), date-suffix
   (`lancedb-upgrade-2026-05.md`), quarter-suffix (`codescout-usage-frictions-2026-q2.md`) —
   and **37 carry none**. Surface 3(a) as ratified does not pick between those three shapes
   because it never contemplated them.
3. **Without a timestamp, the second archival of a name is impossible.**
   `doc(action="move")` *fails if the destination already exists*. A work stream that
   wraps, gets archived as `archive/foo-session-log.md`, and is later restarted at the live
   path `foo-session-log.md` cannot be archived again — the move errors, and the operator's
   only outs are a hand-invented name or a bare `git mv`, which orphans the catalog row. A
   timestamp makes the destination unique by construction.

**Proposed form.** `docs/trackers/archive/<name>-<YYYY-MM-DD>.md`, the date being the day the
stream was declared wrapped (D10 step 3's confirmation), suffix rather than prefix so the
family sorts together and the stem stays recognizable. Suffix also keeps the file **stem**
stable-ish, which now matters: the resolver's qualified-citation form is `<file-stem>:F-33`,
so a prefix would move the qualifier to a leading date and make every qualified citation
unreadable.

**And the rename is not the whole operation.** A whole-file archival changes the path, which
changes `id = sha256(abs_path)`, which breaks every prose citation of both. [[tracker-hygiene-log:HY-5]] §1 already
proposes the repair step and measured its cost — 24 moves broke 8 path references in 7 live
surfaces, none caught by `link_scan`. The hygiene skill's D10 step 5 is currently
`update(status)` + `move(…)` and **stops there**, omitting the repoint that
`get_guide("tracker-conventions")` mandates for the identical operation on bug files. If this
amendment is ratified, D10 step 5 becomes three sub-steps, not two: patch status, move to the
timestamped name, then repoint citations of the old path *and* the old 16-hex id in the same
commit, verified by a scoped `audit_doc_refs`.

**Ratified 2026-08-17.** (a) is not overturned — it is narrowed to entry-level archival, and
whole-file archival gets the timestamped rule above. Operative form:

| Operation | Destination |
|---|---|
| Entry-level (companion file, appended repeatedly) | `docs/trackers/archive/<ledger>-archived-entries.md` — stable, no timestamp, **check it exists before creating one** |
| Whole-file (the stream wrapped, happens once) | `docs/trackers/archive/<name>-<YYYY-MM-DD>.md`, the date being the day the stream was declared wrapped |

And the move is not the whole operation. Whole-file archival changes the path, which changes
`id = sha256(abs_path)`, so citations of both break. The procedure is three steps, not two:

1. `doc(action="update", patch={status: "archived"})` — or a `supersedes` edge instead,
   when a successor replaced it;
2. `doc(action="move", new_rel_path="docs/trackers/archive/<name>-<YYYY-MM-DD>.md")`,
   reading the new id out of the response (`id_changed: true`);
3. **repoint citations of the old path AND the old 16-hex id, in the same commit**, verified by
   a scoped `audit_doc_refs`. Leave `docs/trackers/archive/**` and superseded session-log
   rounds alone — those are historical snapshots, and `apply_drops`' `archive_drop` exists so
   a retired document citing a moved path does not gate.

Step 3 is the half that gets skipped: [[tracker-hygiene-log:HY-5]] §1 measured 24 moves breaking 8 path references
across 7 live surfaces, none caught by `link_scan`, one of them failing CI on a release tip.
The hygiene skill's D10 step 5 has been updated to carry all three.
### 4. Recovery — how do archived entries get found?

The librarian indexes archived trackers but hides them by default (`status: archived`). `doc(action="find", kind="tracker", include_archived=true)` should surface them. Cross-references in active entries that point at archived ones need to keep working — either via the artifact graph or by leaving forwarding stubs.

- **Lean: rely on the librarian's existing archived-but-indexed model.** No new infra. Active entries that reference archived ones use the librarian's link/find APIs, not file-relative paths.

## Counter-arguments

- **"Why archive at all? Trackers are append-only history; readers can scroll past closed entries."**
  Disagree. The 528-line load every read is a real cost when the median entry is `fixed-shipped` and only 4-5 are genuinely active. Archive is the standard fix for append-only history that grows monotonically.

- **"Status vocabulary changes will break grep-based queries against old entries."**
  Mitigation: keep `fixed-shipped` as a deprecated alias (or skip option B entirely in favor of A). Option A introduces NO new vocabulary — just refines the SHA-citation format.

- **"Citation drift is unfixable as long as `experiments` is long-lived."**
  True. The proposal does not try to fix the rebase-induced drift directly; it makes the drift VISIBLE via the `experiments:<sha>` qualifier so readers know to expect it. The structural fix is in ship cadence (which T8 doesn't own).

- **"Manual quarterly archive passes will be forgotten."**
  True risk. Mitigation: pair with a scheduled job (`/loop` or `mcp__codescout__librarian audit_tracker_freshness`) that surfaces archive candidates each quarter. Skill-driven, not automated.

## Migration cost (rough)

For the existing 18 U-N entries:
- 13 closed → eligible immediately under any policy. 8 of those have orphan SHA citations to clean up (already done in T11).
- 4 entries have already been moved into citing master-side SHAs via T11 convention; they'd pass any policy filter unchanged once a master ship lands.
- New entries written under the policy are zero-cost.

One-shot archive pass on existing trackers: estimate ~30-60 min once policy is decided.

## Decision criteria (draft → active or wontfix)

Promote to **active** (and start implementation) when:
- You pick one option each for surfaces 1, 2, 3 above (status vocabulary, archive trigger, archive destination).
- A first quarterly archive pass is scheduled or executed (proving the policy is operable, not just paper).

Mark **wontfix** if neither happens within a month. The trackers can keep growing in the meantime — the cost is real but not blocking — and the policy isn't worth designing in a vacuum.

---

**Gate outcome, recorded 2026-08-16.** Neither condition was met within the
month, so by the letter of this section the document should have flipped to
`wontfix` around 2026-06-24. It did not — it stayed `status: active`, which reads
as *"this policy is in force"* when it meant *"this design is unresolved."* That
mislabel is why three months passed without anyone re-opening it.

Resolved by ratifying rather than by expiring (see § Ratified — 2026-08-16): the
cost the draft called "real but not blocking" grew 18× on a single tracker while
the deadline sat unenforced, which is itself the argument the draft was waiting
for. Worth keeping as a pattern: **a self-expiring decision gate needs something
that actually reads the expiry.** This one had a deadline and no reader, which is
the same defect as a `promote-when` nobody harvests — the failure the ratified
trigger (iv) now exists to catch.

## Pointers

- **Origin:** 2026-05-24 task batch from the Yin/Yang critique of session intelligence trackers, surfaced after T7 (U-N triage) found 13/18 entries already closed and T11 (SHA reconciliation) demonstrated citation drift recursively.
- **Affected trackers:**
  - `docs/trackers/codescout-usage-frictions.md` (18 U-N entries, 528 lines)
  - `docs/trackers/codescout-usage-hookify.md` (6 H-N entries)
  - `docs/trackers/reconnaissance-patterns.md` (5 R-N entries)
  - `docs/trackers/tool-usage-patterns.md` (augmented artifact `f2ecdd76a6189efb`)
  - Per-work-stream `<topic>-session-log.md` files (F-N / W-N) — already archived when their work stream wraps; policy may not need to extend here.
- **Related conventions:**
  - `CLAUDE.md § Bug Tracking` — cite the SHA *and* its patch-id. (Was
    "After cherry-pick: cite the master SHA", extended in T10; that rule was
    retired 2026-08-19 and the section renamed.)
  - `docs/TAXONOMY.md` (T6 — taxonomy cheatsheet; would gain a "Status vocabulary" section once policy lands).
  - `docs/issues/_TEMPLATE.md` (bug-file archive flow at `docs/issues/archive/` — the existing precedent for archive-on-ship).
- **Cross-cutting:** the ship cadence question is out-of-scope here but obviously linked. Without a way to land experiments→master deliberately, the "shipped-to-master" state is rarely achievable, and the policy degenerates to "archive when shipped-to-experiments + old enough."
