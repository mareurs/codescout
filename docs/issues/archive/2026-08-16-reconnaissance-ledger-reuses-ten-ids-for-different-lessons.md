---
kind: bug
status: fixed
tags:
- trackers
- data-integrity
- id-allocation
- reconnaissance
- citations
closed: 2026-08-21
opened: 2026-08-16
owner: marius
related: []
severity: high
---

# BUG: `reconnaissance-patterns.md` reuses 10 of its 91 ids for unrelated lessons, so 57 kin-citations are ambiguous

## Summary

The R-N ledger contains **153 entry instances under 91 distinct ids**. Nine ids
carry more than one *different* lesson — not a summary and its body, but two
unrelated laws recorded on different dates under the same number. The ledger's
entries cite each other 57 times, and a citation like "kin [[reconnaissance-patterns-archived-entries:R-57]]" now resolves to
two different rules depending on which instance the reader lands on.

This is the collision predicted in
`docs/issues/archive/2026-08-16-adding-one-tracker-entry-makes-the-agent-resolve-identity-and-rendering-by-hand.md`
([[2026-11-26-bl-30-friction-adding-one-tracker-entry-costs-four:BL-30]], mitigated and archived 2026-08-21), which argued that hand-allocated ids race when
two sessions grep for the next free number. It is no longer a prediction.

## Symptom (Effect)

Measured 2026-08-16 at `3b6b303f`:

```
heading entries : 63  (63 distinct ids — no duplicate headings)
index-table rows: 90  (86 distinct ids)
union distinct  : 91        total entry instances: 153

ids with TWO index rows:            R-72, R-73, R-74, R-76
ids where the index row and the body section carry DIFFERENT dates:
   id     row-date     body-date    row-line  body-line
   R-35   2026-06-16   2026-05-29        61        873
   R-55   2026-08-06   2026-08-08        69       1698
   R-56   2026-08-06   2026-08-08        70       1714
   R-57   2026-08-06   2026-08-08        71       1726
   R-58   2026-08-06   2026-08-08        72       1763
   R-59   2026-08-06   2026-08-08       104       1802
   R-76   2026-08-14   2026-08-15        91       1997
```

**Corrected 2026-08-16, before any fix was applied.** The date test above is a
*screen*, not a verdict: two of its ten hits are false positives, found by reading
each pair rather than trusting the comparison.

- **[[reconnaissance-patterns:R-35]] is NOT a collision.** Row and body state the same law ("a tool's own
  error diagnostic is a hypothesis, not ground truth"). The body's prose cites an
  archived `2026-05-29` Kotlin-backtick bug as a dead lead, and the regex read
  that citation as the entry's date.
- **[[reconnaissance-patterns-archived-entries:R-76]] has two distinct lessons, not three.** Its row at L88 and its body at
  L1997 are the same entry ("aggregate behaviour data is a screen, not a
  verdict"); only the row at L91 ("extracting a decision creates a new seam") is
  separate.

Union of genuinely affected ids: **[[reconnaissance-patterns-archived-entries:R-55]], [[reconnaissance-patterns-archived-entries:R-56]], [[reconnaissance-patterns-archived-entries:R-57]], [[reconnaissance-patterns-archived-entries:R-58]], [[reconnaissance-patterns-archived-entries:R-59]], [[reconnaissance-patterns-archived-entries:R-72]], [[reconnaissance-patterns-archived-entries:R-73]],
[[reconnaissance-patterns-archived-entries:R-74]], [[reconnaissance-patterns-archived-entries:R-76]]** — **nine**, about 10% of the ledger.

The method error is worth keeping next to the finding, because it is [[reconnaissance-patterns-archived-entries:R-76]]'s own
law applied to this bug file: a date mismatch ranks *where to look*; reading the
two texts decides *what is true*. Screening on a proxy and reporting the proxy's
count as the finding is exactly the failure [[reconnaissance-patterns-archived-entries:R-76]] records.

Worked example, [[reconnaissance-patterns-archived-entries:R-57]]:

- index row (2026-08-06): *"When the seam is a TOOL, the scout is one real
  invocation whose output you read — and first, a check that the artifact you
  invoked was built from current source."*
- body section, line 1726 (2026-08-08): *"Miss: an identifier's shape says
  nothing about whether the thing exists — check its declared root."*

Two unrelated laws. Nothing in either says the other exists.

## Reproduction

```
run_command("grep -c '^## R-' docs/trackers/reconnaissance-patterns.md")   # 63
run_command("grep -c '^| R-'  docs/trackers/reconnaissance-patterns.md")   # 90
```

Then compare any affected id's row date against its body's `**Observed:**` date.

## Environment

codescout `experiments` at `3b6b303f`. `docs/trackers/reconnaissance-patterns.md`
— 2,221 lines, 242 KB, entries dated 2026-05-19 to 2026-08-16.

## Root cause

Two mechanisms, both consequences of hand-allocated ids in a file that also
changed shape mid-life.

1. **No server-side allocation for prose trackers.** `append_entry(id_prefix=…)`
   allocates under a catalog transaction, but this tracker is prose: the next
   `R-N` is found by grepping headings and taking the maximum. That read is not
   atomic with the write, and it does not see the *other* format.
2. **The file carries two entry formats and the allocator only sees one.** Early
   entries are `## R-N` heading + body; roughly R-60..R-86 put the entire lesson
   inside an index-table row with no body at all. An author grepping `^## R-`
   for the maximum id misses every table-row entry — which is exactly how a
   number already used by a row gets assigned to a new body. That predicts the
   observed pattern precisely: the five-in-a-row R-55..R-59 collisions are rows
   dated 08-06 and bodies dated 08-08, i.e. one authoring session that grepped
   headings only.

measured 2026-08-16: the counts above, produced by parsing both formats
separately rather than by the heading grep that caused the defect.

## Evidence

### The index is not an index

For 58 ids the table row and the body coexist legitimately (row summarises body).
For 7 of them the row is a *separate entry*. A reader cannot tell which case they
are in without comparing dates, so the table cannot be trusted as a map of the
file — which also means every consumer that reads only the table (the cheap way
to survey 242 KB) silently gets a different corpus than one reading the bodies.

### The citation graph rests on these ids

57 entries carry `kin R-N` / `recurrence of R-N` references. Where the target id
is one of the ten, the reference is ambiguous. Two of the largest self-declared
recurrence chains pass through affected ids: the search-scope chain
([[reconnaissance-patterns:R-3]] → [[reconnaissance-patterns-archived-entries:R-73]] → [[reconnaissance-patterns-archived-entries:R-77]] → [[reconnaissance-patterns-archived-entries:R-79]] → [[reconnaissance-patterns-archived-entries:R-81]] → [[reconnaissance-patterns:R-87]]) and the instrument chain
([[reconnaissance-patterns-archived-entries:R-81]] → [[reconnaissance-patterns-archived-entries:R-86]] → [[reconnaissance-patterns:R-89]] → [[reconnaissance-patterns:R-91]]).

## Hypotheses tried

1. **Hypothesis** — the duplicates are deliberate: an entry revised in place with
   a new date. **Test** — read both instances of [[reconnaissance-patterns-archived-entries:R-57]]. **Verdict** — rejected;
   the two state unrelated laws with no cross-reference, which is authorship of a
   new entry rather than revision of an old one.

## Fix

The decision this needs is whether ids are stable identifiers or ordinals, and
that is a call for the maintainer, not an implementation detail:

1. **Disambiguate without renumbering.** For each colliding id, the EARLIER
   instance keeps the bare number so existing citations continue to resolve to
   what they most likely meant, and the later instance takes a `b` suffix
   (`R-57` / `R-57b`), with a note on both naming the sibling and its line. This
   is the option being applied: it preserves all 57 citations, loses nothing, and
   makes the ambiguity visible to anyone following a reference. Cost is a
   permanently irregular numbering.
2. **Renumber the later instance** of each collision to the next free id
   (R-92+). Clean sequence afterwards; breaks any citation that meant the moved
   instance, and there is no record of which meant which.
3. **Retrofit the tracker to an augmented artifact** with an `entry_collection`,
   making `append_entry(id_prefix="R")` the only way to add one. Removes the
   cause rather than the symptom, and is [[2026-11-26-bl-30-friction-adding-one-tracker-entry-costs-four:BL-30]]'s fix; the entries' long prose is
   the obstacle, since the augmented shape wants fixed fields.

(1) then (3) is the sequence that loses nothing.

## Tests added

None yet. The invariant worth gating once a shape is chosen: no id appears twice
across headings and index rows in any tracker. That check is cheap and belongs
next to `librarian(action="doctor")`, which already scans for catalog drift.

## Workarounds

When citing an R-N in the affected set, cite the line number or quote the law's
first clause alongside the id. When allocating a new id, count **both** formats:

```
grep -o '^## R-[0-9]*' <file>; grep -o '^| R-[0-9]*' <file>
```

The heading-only grep is what produced this defect.

## Resume

Decide between fixes 1-3 with the user before editing — every option touches
citations, and option 2 destroys information that no longer exists anywhere else.
Until then, do not add new R-N entries by the heading-grep method; [[2026-11-26-bl-30-friction-adding-one-tracker-entry-costs-four:BL-30]]'s
workaround section carries the two-format command. The classification pass that
found this (three subagents over R-1..R-91, 2026-08-16) produced a per-entry
theme + canonical-law + supersession table that should be attached to whichever
option is chosen, since it is the input to the archive pass the ratified
`archive-cadence-policy-2026-11-24.md` now authorises.

---

## Status 2026-08-17 — one half fixed, the other half not fixable by renaming

**The dangling half is fixed.** The 48 entries that existed only as `| R-N |`
index rows had no defining heading anywhere, so every citation of them resolved
to nothing. Migrating them into headed sections in the existing archive
(`bc1221cd`) took project-wide dangling citations from **720 to 615**, and R-N
tokens in the dangling sample from **30 of 39 to zero**. The live ledger now
holds 58 index rows against 58 body sections — no orphans.

**The suffix half is worse than "ambiguous".** `link_scan`'s entry-token grammar
is `\b[A-Z]{1,3}-\d+\b`, and `extract.rs`'s own comment states that suffixed
sub-entries **deliberately do not match**, because digit→letter is not a word
boundary. So `R-72b`, `R-73b`, `R-74b`, `R-76b` are not merely ambiguous — they
are **not valid entry tokens at all**. They can never be defined, never be
cited, and never appear in the link graph. The repair chose a form the resolver
cannot represent.

**And the rationale that chose it is falsified.** The id-suffix note kept the
bare number for the EARLIER instance so that *"the 57 existing kin-citations
still resolve to what they most likely meant"*. At the resolver the earlier
instance was usually the row-only one, so bare `R-55` / `R-56` / `R-57` / `R-58`
resolved to **nothing** rather than to the older lesson — all four sat in the
dangling sample until the migration. The note also lists nine suffixed ids where
only seven exist in-file: `R-56b` and `R-59b` were minted by `52fca682` and
archived by `b6bb6377` in the very next pass. Both corrected in `a1ac0317`.

**What is still open, and the decision has changed shape.** Renaming cannot fix
the suffixed ids, because *any* suffix is unrepresentable; they need fresh
numeric ids. That is exactly what the note rejected, in order to preserve which
instance a citation meant — but that benefit is now known to be **false at the
resolver**, since the bare tokens resolve to nothing. The tradeoff should be
re-decided on that basis rather than re-inherited.

Prevention is tracked separately: **[[capability-proposals:CAP-5]]** (server-assigned ids, so collisions
stop being possible) and **[[tracker-hygiene-log:HY-9]]** / proposed detector D12 (a sweep that sees
unresolvable citations at all). The entry-level rules are now in
`get_guide("tracker-conventions")` § *Entry-level standard*, which states the id
grammar and forbids suffixes.

---

## Status 2026-08-21 — fixed: renumbered instead of renamed

**Re-measured before touching anything**, per this file's own Resume note and
CLAUDE.md's "run the reproduction before reading the fix plan" rule — the file had
grown substantially since the 2026-08-17 status (2,221 → 3,584 lines, [[reconnaissance-patterns:R-91]] → [[reconnaissance-patterns:R-108]]),
so the plan needed re-verifying against current state, not just re-reading. Current
state confirmed: 4 suffixed ids still live in the main file (R-55b, R-57b, R-58b,
R-76b) and 3 already relocated to the archive companion by the 2026-08-17 migration
without being fixed (R-72b, R-73b, R-74b) — seven total, matching "seven of nine
survive in-file."

**Applied a fourth option this file didn't originally list: renumber to FRESH ids
([[reconnaissance-patterns:R-109]]–[[reconnaissance-patterns:R-115]]), not the earlier-instance-keeps-the-bare-number suffix scheme.**
The 2026-08-17 status update had already falsified that scheme's own rationale —
the bare-number instance usually resolved to nothing at the resolver, not to "what
the citation most likely meant" — so preserving it further would have kept
minting unrepresentable ids. Renamed 4 headings + 4 index rows in the live file, 3
headings in the archive companion, and every real citation of the C-chain
(`R-3 → R-73b → R-77 → R-79`) across `bug-fix-session-log.md`,
`context-performance.md`, `prompt-hamsa-audit-log.md`, and three files in the
`claude-plugins` companion repo. Left three pedagogical mentions of the literal
string `R-72b` unchanged (`capability-proposals.md`, `tracker-conventions.md`,
this file's own `## Template for new entries` section) — those illustrate the
general "suffixes are invalid" rule and renaming the example string would break
the point being made; they're also unextractable by construction, so they were
never a false-citation risk. Bumped `entry_high_water_R` 108→115. Verified via
`librarian(action="link_scan")`: none of the renamed tokens appear in `dangling`
or `ambiguous`.

codescout **experiments** commit: `94363d2f` (doc-only, no code changed — no SHA/patch-id
gate applicable beyond the standard commit).
claude-plugins **main** commit: `2d6cdbe`.

What remains open, tracked elsewhere: [[capability-proposals:CAP-5]] (server-assigned ids to make this class
of collision impossible) and HY-9/D12 (a sweep detecting unresolvable citations) —
neither attempted here.

## References

- `docs/trackers/reconnaissance-patterns.md`
- `docs/issues/archive/2026-08-16-adding-one-tracker-entry-makes-the-agent-resolve-identity-and-rendering-by-hand.md` — [[2026-11-26-bl-30-friction-adding-one-tracker-entry-costs-four:BL-30]], predicted this
- `docs/trackers/archive/archive-cadence-policy-2026-11-24.md` § Ratified — 2026-08-16
- `docs/TAXONOMY.md` — the seven hand-allocated id prefixes
