---
kind: entry
status: done
title: 'Proposal: promotion pointers decay, and the convention mandates a pointer the template gives no field for'
closed: 2026-12-25
created: 2026-08-17
entry_kind: meta
log:
- '2026-12-25 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

## HY-11 — Proposal: promotion pointers decay, and the convention mandates a pointer the template gives no field for

**Kind:** proposal · **Sweep:** 2026-08-17 (out-of-cadence, user-raised) · **Status:**
**promoted 2026-08-20** — `claude-plugins:10dfe5d`, companion `1.16.13`, verified at the
served bytes in all three profile caches (22124 bytes, identical to source).

**Shipped, in the order this entry prescribed.** Step 1 first, because *"a detector cannot
check a pointer that was never written"*:

1. **`**Promoted-to:**` added to the wins block** of `docs/templates/session-log.md`,
   line-start and one surface per line, per this entry's machine-parseable requirement.
   The same edit added `promotion-due` to the W-N skeleton's `Status:` line — it had been
   defined in the vocabulary table since 2026-08-19 but **absent from the skeleton a copier
   actually reads**, which is the mechanical reason it stood at 0 uses across 149 entries.
   That is [[HY-10]]'s one-field-of-four root cause a third time.
2. **D11 shipped with this entry's name, its three verdicts** (repoint / absorbed / retire)
   **and its active-entries-only scope.** It runs every sweep, not inside D10 — D10 fires at
   ≥21 days idle, which is archive time.
3. Step 2 of this entry — back-filling the completed promotions — is **partially done**;
   see *Carried forward* below.

**Process deviation, recorded rather than hidden.** This SKILL.md's own rule is *"proposals
confirmed across 2+ sweeps → PR"*. [[codescout-hygiene:HY-11]] had one sweep. It shipped anyway because an
independent n=2 measurement corroborated it from outside the sweep process —
`docs/issues/archive/2026-08-19-no-check-detects-a-fired-unharvested-promote-when.md`, re-opened the
same day on its own pre-registered criterion. Corroboration from a second instrument is what
the 2-sweep rule is a proxy for; if that reasoning proves wrong, D11's trust row starts at
`individual` and will show it.

**Three rules added to D11 that this entry did not have**, each from a miss measured
2026-08-18/20 and none derivable from the pointer-decay framing:

- **Name every instance of the target, not its type.** An audit that wrote *"the user's
  global CLAUDE.md"* — singular — promoted into one file of three.
- **For an installed artifact the target is the SERVING copy.** Three rules promoted into a
  plugin skill were byte-identical across all three profile caches *and* stale against
  source. A divergence check across the copies reads **green** on that signature; only
  comparing each copy to the claim catches it.
- **Prefer a back-citation to a verbatim quote.** A quote goes red when the promoted rule is
  legitimately reworded — a false positive produced by the promotion working as intended.
  Observed the same day on [[R-89]]. `R-1` and `R-3` have used the durable form since May.

**Step 2 discharged 2026-08-20 — all three steps of this entry are now complete.** All **13**
live entries claiming a promoted status carry a line-start `**Promoted-to:**` field, and each
was verified *at* the target rather than transcribed from prose (13/13 field, 13/13
verification recorded). This entry's *"cheapest it will ever be"* held: every destination was
still recoverable.

**D11's first sweep, run as part of the back-fill — three findings, all `repoint`:**

| Entry | Declared | Observed |
|---|---|---|
| `bug-fix-session-log:F-17` | *"(open; 4-site swap + 3 per-tool regression tests planned)"* | destination `status: fixed`, archived — a stale plan reading as an open action |
| `bug-fix-session-log:F-44` | *"Both should be updated with these facets"* (future tense) | the update had landed; both destinations fixed + archived, and the disambiguator file carries both assigned facets |
| `release-promotion-session-log:F-1` | *"tracked in the bug ledger rather than here"* — no path | destination named only in the `Promote-when FIRED` paragraph, never in `Status:` |

Zero `absorbed`, zero `retire`. F-1 is the most instructive: **the pointer existed and was
simply not where a reader or a query looks**, which is this entry's thesis stated as a
measurement rather than an argument.

**Two non-greens recorded rather than smoothed:** `release-promotion-session-log:W-13`
promoted its second half into codescout memory `conventions`, which is not a file under a
tracked path and therefore has no anchor a sweep can read; and F-44's destinations do not
back-cite `F-44`, so its anchor is content rather than a citation — the weaker form, kept
because archived surfaces are left alone.

**Evidence for the back-citation rule, from this ledger's own data:** [[R-1]] and [[R-3]] are
the two oldest promotions and the only ones that anchored on a back-citation from the start.
Their bullets have been reworded repeatedly since 2026-05 and both anchors still resolve,
with no maintenance. Every quote-anchored claim needed re-syncing when its rule changed.

The decay/distill pattern has a direction no detector looks in. D1 checks index → file.
[[codescout-hygiene:HY-5]] §1 proposes basename → live surface after a move. `audit_doc_refs` checks doc → code.
All three run from the tracker outward to a *path*. Nothing checks **entry → the permanent
surface its lesson was promoted into**, and that is the pointer distillation invalidates —
in bulk, because distillation does not move rules one at a time, it merges many into one.

**Evidence pair — declared vs. observed.** `docs/templates/session-log.md` states the
convention twice, and both times as a requirement:

> `promoted-to-permanent-docs` | Moved into CLAUDE.md, an ADR, a skill, or another
> permanent surface. **Session log keeps the pointer.** *(line 136)*

> `promoted-to-bug-tracker` | … **The session log keeps the pointer**; the formal tracker
> owns the lifecycle. *(line 128)*

Observed, *measured 2026-08-17 over `docs/trackers/*.md` (live only, `archive/` excluded)*:

| Probe | Count |
|---|---|
| entries marked `promoted-to-permanent-docs` | **14** across 6 files |
| line-start `**Promote-when:**` fields | **137** across 11 files |
| line-start `**Promoted-to:**` fields | **0** |

The wins block of the template (lines 105–109) is `Impact` / `Promote-when` / `Status` —
**there is no destination field.** The frictions block has one (`**Fix idea / Pointer:**`,
line 83); the wins block, which is the side that promotes into permanent docs, does not. So
the convention requires a pointer, the template omits the field, and 0 of 14 completed
promotions record where they went. This is the same defect shape as [[codescout-hygiene:HY-10]]'s root cause —
the entry template naming one field of four — one level up.

**The prerequisite is a field, not a detector.** A detector cannot check a pointer that was
never written. Order of work:

1. Add `**Promoted-to:** <surface + section>` to the wins block of
   `docs/templates/session-log.md`, beside `Promote-when`.
2. Backfill the 14. Their destinations are recoverable from prose today and will not be in
   six months — this is the cheapest it will ever be.
3. Then D11 below becomes a mechanical check.

### D11 promotion-pointer drift (proposed)

| Field | Value |
|---|---|
| **Fires when** | An **active** entry with `Status: promoted-to-permanent-docs` names a destination whose heading is absent, or whose current text no longer carries the promoted claim |
| **Evidence pair** | *declared* `Promoted-to: CLAUDE.md § Iron Rules / Conclude Last`; *observed* heading absent, or heading present with the claim gone |
| **Proposed fix** | One of three verdicts, never a blanket relink — see below |
| **Confidence** | high for "heading absent" (syntactic); **low by design** for the other two — they compare meaning |
| **Cost** | one read per distinct destination, memoized; destinations cluster hard (CLAUDE.md, `src/prompts/source.md`, a handful of guides) |

**Three verdicts, because "fix the link" gets two of them wrong.**

- **repoint** — the rule survived the refactor at a new location. Rewrite the pointer.
- **absorbed** — the rule was generalized into a broader one. The pointer becomes a pointer
  to the general rule *plus* a note that this entry was one of its inputs. This is the
  verdict distillation actually produces, and the one a naive link-fixer silently converts
  into `repoint`, losing the fact that a specific lesson became a general rule.
- **retire** — the rule was dropped because it no longer applies. The entry's promotion is
  void, and recording *that* is the fix: it is a fact about the lesson's lifetime, not an
  error to erase.

**Two conditions this ledger requires of every proposal.**

- **Scope the population to ACTIVE entries.** A stale promotion pointer inside
  `docs/trackers/archive/**` is not drift, it is the historical record — exactly parallel to
  `audit_doc_refs`' `archive_drop` and to `get_guide("tracker-conventions")`' rule to leave
  archived surfaces alone. Rewriting one would falsify the record to satisfy a linter that is
  already meant to ignore it. Note the counts above deliberately exclude `archive/`.
- **A finding is not a fix.** `retire` and `absorbed` are judgment calls on meaning; only
  "heading absent" is mechanical. D11 should ship at `individual` gating and stay there until
  the verdict split stops surprising the operator.

### Why the graph route is not available yet (checked, not assumed)

`promoted-to` already exists as a manual rel (`get_guide("tracker-conventions")` §
Cross-linking), and *measured 2026-08-17*, every promotion destination is a catalogued
artifact — `CLAUDE.md` is `0b9c1365555fc686` (`kind: memory`), `src/prompts/source.md` is
`6ab331f88a62057c`, `src/prompts/guides/tracker-conventions.md` is `e0802ffca04e9bf7`. So a
graph query looks available.

It is not, for one reason: **edges are artifact-grain and promotions are entry-grain.** An
edge from the ledger to CLAUDE.md cannot say *which* W-N was promoted, and a ledger with
fourteen promotions needs fourteen distinguishable ones. `entry_cite` is entry-grain but is
minted only by `append_entry(cites=…)` at write time, for citations. An entry-grain
`promoted-to` does not exist. Until it does, D11 reads the `**Promoted-to:**` prose field —
which is a reason to add the field now and keep it machine-parseable (line-start, one
surface per line), not a reason to wait for substrate.

**Related:** [[codescout-hygiene:HY-5]] §1 (path drift after archive moves — the sibling direction, still open),
[[codescout-hygiene:HY-10]] (ledger vs. tracker; same one-field-of-four root cause), `archive-cadence-policy-2026-11-24` §3
(where archived entries land, which decides what "active" scopes to).

## Closed

shipped as D11

Evidence: ../claude-plugins/codescout-companion/skills/tracker-hygiene/SKILL.md:92
