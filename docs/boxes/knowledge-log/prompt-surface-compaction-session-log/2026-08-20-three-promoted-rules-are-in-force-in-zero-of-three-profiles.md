---
kind: entry
status: done
title: Three promoted rules are in force in zero of three profiles, and the session that promoted them is the one observer that cannot see it
closed: 2026-08-20
created: 2026-08-20
entry_kind: friction
status_since: 2026-08-20
archived: 2026-12-01
---

## F-9 — Three promoted rules are in force in zero of three profiles, and the session that promoted them is the one observer that cannot see it

**Valid:** dated 2026-10-01

*Re-probed 2026-10-01 at the served bytes, the probe this entry prescribes. The caches have moved on from `1.16.12` to `1.20.15` in all three profiles, so the tables below are the 2026-08-20 measurement and are not restated. At `1.20.15` the reconnaissance skill is 14036 bytes and `references/seam-classes.md` is 22525 bytes in each of the three profile caches and in the repo source — byte-identical in all four. The promoted three-axis rule (`build, process, and distribution` / `three independent axes`) is no longer in `SKILL.md`, which now delegates its case law to `references/seam-classes.md`; it matches once there, in all four copies. All four `claude-plugins` commits named here (`23a11c3`, `23ca288`, `dbc8982`, `a5df5bd`) resolve with matching subjects. Not re-checked: the install records' `installPath` values.*

A count of a live state — three promoted rules in force in zero of three profiles — taken
the day the entry was observed. Both halves decay: a version bump or a cache refresh moves
the zero, and the profile count is per-machine. The *lesson* (the promoting session is the
one observer that structurally cannot see the gap) is durable and is why the entry is
cited, but the entry's headline is the measurement, and the class follows the headline.
Declared 2026-09-01.

**Observed:** 2026-08-20, `/codescout-companion:reconnaissance` invoked during compaction
prep. Reading the loaded skill surfaced its own § *Every promotion audits the promoted set*,
which governs edits to that file — a section I had not read before editing it an hour earlier.

**When:** After `claude-plugins:23a11c3` added three Phase 1 bullets promoted from codescout
ledgers (`R-89` build-vs-process freshness, `R-49` re-scout your own bug file, `W-36`
no-default-trait-impl).

**Expected:** the promoted rules are live — the skill body loaded in this very turn contains
all three.

**Got — measured across all three profile caches:**

| copy | Phase 1 bullets | contains the new rule | bytes |
|---|---:|---:|---:|
| `.claude` cache 1.16.10 | 31 | **0** | 31568 |
| `.claude-sdd` cache 1.16.10 | 31 | **0** | 31568 |
| `.claude-kat` cache 1.16.10 | 31 | **0** | 31568 |
| repo source | **34** | **1** | 33823 |

All three profiles are cache-installed at `1.16.10` (each correctly under its own profile
root — the 2026-05-16 cross-profile drift is not present). The commit did not bump
`plugin.json`, so the cache key never changed and nothing re-synced.

**Probable cause:** exactly the mechanism already filed in
`docs/issues/archive/2026-08-17-plugin-content-edit-without-a-version-bump-never-reaches-any-profile.md`:
*"the plugin cache is keyed by the version in `plugin.json` … the change is committed,
reviewed, and in force nowhere — with no error, no warning, and nothing in `git status` to
suggest it."* A second open bug describing the fix, unread at the moment it applied.

**Why the available evidence pointed the wrong way — the part worth keeping.** The skill body
loaded this turn *does* contain the three bullets, because `/reload-plugins` resolved the
skill from the **repo source** (`Base directory: /home/marius/work/claude/claude-plugins/…`)
rather than from a cache. So the session that shipped the change is the **least
representative possible observer** of whether it shipped: it is the only one reading the
write-side copy. Confirming evidence was directly in view and was evidence about the wrong
artifact.

**Severity:** high — silent, and it defeats the promotion entirely. Three lessons with 2–4
datapoints each reach nobody, while every surface says they were promoted.

**Status:** fixed-verified 2026-08-20. The `1.16.11` bump landed from a *concurrent* session
while this one was compacting (`claude-plugins:23ca288`, checklist refresh `dbc8982`); the
re-promotion below then shipped in `1.16.12` (`claude-plugins:a5df5bd` + its release commit,
`NO_PUSH=1`, local only, via `scripts/release.sh`).

**Measured at the served bytes** — the probe [[reconnaissance-patterns:R-89]]'s rewritten wording now demands:

| copy | three-axis text | stale text | bytes | install record |
|---|---:|---:|---:|---|
| `.claude` cache 1.16.12 | 1 | 0 | 34497 | `1.16.12`, own profile ✅ |
| `.claude-sdd` cache 1.16.12 | 1 | 0 | 34497 | `1.16.12`, own profile ✅ |
| `.claude-kat` cache 1.16.12 | 1 | 0 | 34497 | `1.16.12`, own profile ✅ |
| repo source | 1 | 0 | 34497 | — |

**Four plausible greens sit above the one measurement that counts**, and that is the
transferable part of this entry. The *commit* says the version bumped — silent about caches.
The *install record* says `1.16.12` — and `bump-cache.sh`'s own header warns that record can
name a directory nobody created. The *directory listing* says `1.16.12/` exists — silent
about contents. `release.sh` prints `✓ … 1.16.12` — its own claim about its own work. Only
the served file's byte count plus phrase match is evidence about the artifact CC will load.
Each of the four reads green in the broken world; three of them read green in the world this
entry was filed about.

**Two smaller gaps found in the same pass**, both conventions the ledger already follows:

1. **No SHA pinned.** Prior promotions record `promoted to SKILL.md (claude-plugins:f842848,
   2026-05-28)`; mine name the file and the verbatim text but not `claude-plugins:23a11c3`
   (`grep -c` → 0). **Closed 2026-08-20** — [[R-89]], [[R-49]] and `bug-fix-session-log:W-36`
   now each carry the commit *and* the version that shipped it, which is the pair that
   actually answers "is it live?"; the SHA alone would not have.
2. **The promoted-set audit was not run or recorded.** The skill requires it *before* adding,
   and `R-93` is the precedent that did it properly, pinning `claude-plugins:c889e83`
   (1.16.4 → 1.16.5).

**And the audit, now run, has a verdict on [[R-89]] itself — rubric row 2, *Outgrown*.**
[[reconnaissance-patterns:R-89]]'s promoted wording is *"build freshness and process freshness are two separate facts."*
This incident is a **third** axis — **cache freshness** — on the same law: the artifact was
committed (repo fresh), and no process or build was involved at all. Per the skill's own
rule, *"a recurrence of an already-promoted law is a defect in the promoted text, not a new
entry"*, so the remedy is to re-promote [[reconnaissance-patterns:R-89]]'s evolved form covering all three axes rather
than to file this as an unrelated lesson. That re-promotion was itself blocked on the version
bump above — which is the same defect, one turn later.

**Re-promotion shipped** 2026-08-20 in `claude-plugins:a5df5bd` (`1.16.12`). [[reconnaissance-patterns:R-89]]'s bullet
now opens: *"Freshness is a property of the copy that SERVES you, and it breaks on three
independent axes — build, process, and distribution. `mtime` answers none of them."* Both
measured datapoints are carried in it (the 88-minute stale process, and this incident), and
it closes on the generalisation the audit produced: **probe the copy the consumer actually
loads; every upstream proxy for it reads green in the broken world.** No fourth bullet was
added — per the skill's own rule, the recurrence was a defect in the promoted text.

**Index row:** | F-9 | 2026-08-20 | high | substrate-drift | fixed-verified | Three rules promoted into the recon SKILL.md were in force in **zero of three** profiles — no version bump, so every cache served the pre-edit copy; and this session was the one observer that could not see it. Closed at the served bytes in `1.16.12` |
