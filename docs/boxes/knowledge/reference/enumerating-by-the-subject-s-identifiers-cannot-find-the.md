---
kind: entry
status: in-force
title: enumerating by the subject's identifiers cannot find the surfaces that omit them
created: 2026-12-17
entry_kind: reference
log:
- '2026-12-17 new created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-17 new -> in-force codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
revisit_by: 2027-03-17
status_since: 2026-12-17
---

## F-2 — enumerating by the subject's identifiers cannot find the surfaces that omit them

**Valid:** dated 2026-09-02

**Observed.** To enumerate every surface that describes `doctor`, I grepped for **check
names** — `entry_dated_stale`, then `non_terminal_status_with_fix_anchor` — and reported
**three** surfaces in `F-1` and in the bug file it produced. Re-running the sweep hours
later against the **phrase** instead returned **five**:

```
grep(pattern="entry_dated_stale", mode="files")            → 15 files   (name-based)
grep(pattern="catalog drift|Catalog drift", ...)           → 6 matches in 5 files
```

The two missed were `src/librarian/tools/librarian.rs:30` — the `Librarian/description`
string, i.e. **the tool description an agent reads to choose an instrument**, the most
load-bearing of the five — and the module rustdoc on the two `doctor.rs` files.

**Root cause, and it is worse than an ordinary undercount.** The selector was *"a file that
names a check"*; the population was *"a file that describes `doctor`"*. Those differ, but
the damaging part is that they are **anti-correlated**: a surface that mischaracterises
`doctor` does so precisely *by not enumerating its checks* — it says "catalog drift
scanner" and stops. So the name-based selector's blind spot **is** the target population.
The more wrong a surface is, the less likely the sweep finds it, and a sweep that returns
only the accurate surfaces reports a reassuring number.

Nothing errored. Both sweeps returned a plausible integer, and the smaller one was
consistent with everything else I believed.

**Impact.** `F-1` and
`docs/issues/archive/2026-09-02-doctor-doc-surfaces-describe-six-of-its-twenty-three-checks.md`
both shipped claiming three, and the design's § *Wiring* row #10 read "the `librarian` MCP
tool description" with **no path**, because the sweep never located it — an implementer
would have had to re-find it. All three are now corrected to five with `path:line` per
site.

**How it was caught, which is the uncomfortable part.** Not by review and not by process —
by an unrelated rebuild that forced a re-verification of the served text. Had the binary
not been rebuilt, the three-surface claim would have stood in two artifacts, with its
derivation published beside it, looking fully checked. `CLAUDE.md` § *Testing Discipline*
already names this shape: **a test cannot detect what its recording filters out**, and
widening the sample does not help, because the refuting instance leaves no artifact in the
first sweep at any corpus size.

**The rule worth carrying.** When enumerating *"every place that makes claim X"*, grep the
**vocabulary of the claim**, not the **identifiers of its subject**. Identifiers appear in
the accurate descriptions; the inaccurate ones are exactly those that omit them. Corollary
for a negative or small result: state the selector next to the count, so a reader can see
what it was structurally unable to match.

**Class.** `issue-clusters:IC-18` (`cluster/selector-narrower-than-its-population`) — and
note it was committed *while filing a bug about documentation drift*, by the party who had
just written that the doc surfaces were not independent of each other. Knowing the class
prevented nothing, which is `CLAUDE.md` § *Observer Blindness*'s standing claim about this
family.

**Severity:** med — no wrong edit and no failed call, but two artifacts shipped a wrong
count with a published derivation, and one plan cited a surface it could not address.

**Category:** measurement-method drift (selector vs. population).

**Status:** open — the rule above is not mechanised anywhere; it is currently only this
entry. A candidate mechanism is a `doctor` check asserting that every registered `scan_*`
is named in `docs/PROBES.md`, which would make the count machine-derived and retire the
sweep entirely.

**Rests on:** `CLAUDE.md` § *Testing Discipline* (recording-filter law) and
`docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`.

**Index row:** | F-2 | 2026-09-02 | med | measurement-method drift | open | enumerating by the subject's identifiers cannot find the surfaces that omit them |

**Promoted from:** [[2026-09-02-enumerating-by-the-subject-s-identifiers-cannot-find-the]]
