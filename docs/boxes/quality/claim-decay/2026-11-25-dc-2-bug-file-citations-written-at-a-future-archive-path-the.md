---
kind: entry
status: check-shipped
title: 'DC-2: Bug-file citations written at a future `archive/` path: the sweep that repairs them is triggered by an event'
closed: 2026-11-25
created: 2026-11-25
entry_kind: claim
log:
- '2026-11-25 check-shipped created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** DC-2
**Date:** 2026-08-26
**Title:** Bug-file citations written at a future archive/ path: the sweep that would repair them is triggered by an event that never fired
**Site:** src/librarian/tools/doctor.rs:2790, :5766; src/prompts/guides/tracker-conventions.md:384; docs/trackers/bug-fix-session-log.md:5647
**Decay kind:** premature-assertion
**Surface:** code-comment
**Repair trigger:** gate-exists-but-capped
**Automatable:** yes
**Found by:** recon-scout
**Cost:** med
**Status:** check-shipped
**Asserted:** docs/issues/archive/<slug>.md
**Actual:** docs/issues/<slug>.md, both bugs still status: open
**Magnitude:** 4 citations across 3 files
**Detectable by:** SHIPPED as `premature_archive_citation` in librarian(action="doctor") — this field's own proposal, built verbatim: flag any citation to docs/issues/archive/<slug> where docs/issues/<slug> holds an artifact and the archive path does not. Needs no threshold, unlike its neighbour cited_prefix_with_no_definer: the state is wrong in every world, so there is no tuning constant to get wrong later. Scope is catalogued artifacts only, so it reaches markdown and not .rs doc comments — those stay audit_doc_refs' Med-capped territory, which is the half of DC-2 still uncovered.
**First written:** c0ec5ace, at fix-authoring time; 9bd9632e then recorded the fix as partial so the archive move never happened
**Narrated in:** [[bug-fix-session-log:F-69]]
**Fixed by:** sites repaired in fcb86c16 (patch-id 51a4af509be224cc87839ebbada5d35f68ee3b4a); detector shipped in 564505d7 (patch-id fa537bd2ae3c9dc7c55c06fe8d3d6688c6b461bf); both on experiments; the check reads 0 on the binary rebuilt 2026-08-27

## DC-2 — Bug-file citations written at a future `archive/` path: the sweep that repairs them is triggered by an event that never fired

**Site:** `src/librarian/tools/doctor.rs:2790` and `:5766`;
`src/prompts/guides/tracker-conventions.md:384`;
`docs/trackers/archive/bug-fix-session-log.md:5647`.

**Asserted:** `docs/issues/archive/<slug>.md` for two bugs.
**Actual:** both sat at `docs/issues/<slug>.md` with `status: open`.

**Repair trigger:** `event-never-fires`. The guide's archive sweep is triggered *by the
archive move*. `c0ec5ace` wrote the citations at fix-authoring time, naming the path the
files *would* occupy; `9bd9632e` then recorded that fix as **partial**, so the move never
happened. No event, no sweep, no owner.

**Detectable by:** `audit_doc_refs` already reports all four as missing paths — but
`cap_code_comment` (`src/librarian/tools/audit_doc_refs/severity.rs:199-205`) forces
High→Med on the two `.rs` sites, by design, so `--fail-on high` cannot gate them. Note
`ArchiveDrop` does **not** apply: it keys on whether the *citing* document is archived
(`severity.rs:251`), not the target. A cheaper targeted check: flag any citation to
`docs/issues/archive/<slug>` where `docs/issues/<slug>` exists on disk — a state that is
always wrong and needs no severity judgement.

**Status:** `check-shipped` — the instance was repaired in `fcb86c16` (patch-id
`51a4af509be224cc87839ebbada5d35f68ee3b4a`), and the guide now carries the rule
(*"cite where the file IS"*). Recurrence **is** now prevented: the proposed check was
built verbatim and ships — see § *Update 2026-08-27* below.

*(Status corrected 2026-09-01. It read `fixed-once`, with a trailing "Nothing yet
prevents recurrence", after the Update immediately below had already recorded the check
shipping — so this line contradicted its own section three paragraphs later. `params`
had been advanced to `check-shipped` and the body had not, which is the disagreement
`doctor`'s `params_status_drift` reported. The params side was right.)*

**Narrated in:** `bug-fix-session-log:F-69`.

**Valid:** dated 2026-08-26

**Rests on:** `cap_code_comment`'s High→Med forcing and `matches_archive`'s citer-side
keying, both read in `severity.rs` on 2026-08-26.


### Update 2026-08-27 — the proposed check was built verbatim and now ships

**Status is now `check-shipped`, and this is the ledger's first closed class** — not just
a repaired instance.

The `Detectable by` paragraph above ends with a proposal: *"flag any citation to
`docs/issues/archive/<slug>` where `docs/issues/<slug>` exists on disk — a state that is
always wrong and needs no severity judgement."* That is now
`librarian(action="doctor")`'s **`premature_archive_citation`** check, built to that
description.

- Detector: `564505d7` (patch-id `fa537bd2ae3c9dc7c55c06fe8d3d6688c6b461bf`), on
  `experiments`.
- Sites: `fcb86c16` (patch-id `51a4af509be224cc87839ebbada5d35f68ee3b4a`).
- Reads **0** on the binary rebuilt 2026-08-27 — a *true* zero, since `fcb86c16` had
  already repaired the four motivating sites. The positive control is at unit level and
  does fire.

**Why it needed no threshold**, unlike its neighbour `cited_prefix_with_no_definer`
(which needs `MIN_CITATIONS`/`MIN_FILES` to stay quiet on `UTF-8`): this state is wrong in
every world, so there is no tuning constant to get wrong later. Both remedies are
legitimate — repoint the citation, or complete the archive — and the check prefers
neither.

**What it does not cover, stated rather than left to be discovered.** Scope is catalogued
artifacts only, so it reaches markdown and **not** `.rs` doc comments. Of DC-2's four
original citations it would reach the two in markdown — exactly the two that carried full
severity anyway. The two `.rs` sites remain `audit_doc_refs`' territory, `Med`-capped by
design, which is why `repair_trigger` is `gate-exists-but-capped` and not simply
`gate-exists`.

One design note recorded at build time: `link_scan::extract` was **not** used, because it
emits `RelPathLink` only for `Event::Start(Tag::Link)` — markdown links — while inline
code routes to `scan_tokens`. The backticked-path form that actually occurs in this repo
would have been invisible to it, and the check would have read green forever.

**Valid:** conditional — until `cap_code_comment`'s High→Med forcing changes, at which
point the `.rs` half becomes gateable and this entry can close outright.
