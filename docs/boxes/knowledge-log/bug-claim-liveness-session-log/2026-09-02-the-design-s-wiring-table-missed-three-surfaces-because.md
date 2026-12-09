---
kind: entry
status: done
title: the design's wiring table missed three surfaces because every doc describes `doctor` as a catalog-drift scanner
closed: 2026-09-08
created: 2026-09-02
entry_kind: friction
status_since: 2026-09-02
archived: 2026-11-30
---

## F-1 — the design's wiring table missed three surfaces because every doc describes `doctor` as a catalog-drift scanner

**Valid:** dated 2026-09-02

**Observed.** The `taken`-state design (`docs/superpowers/plans/2026-09-02-bug-claim-liveness-design.md`)
shipped a § *Wiring* table naming **8** surfaces a new bug status must reach, derived by
grepping for the triage query. Scouting before writing the implementation plan found the
table incomplete by **three**, and all three are on the `doctor` side:

1. `src/librarian/tools/doctor.rs:414` — the single registration line
   (`all_violations.extend(scan_…(ctx, &cat.conn)?)`). Without it the check compiles,
   tests pass in isolation, and `librarian(action="doctor")` never calls it.
2. The `librarian` MCP tool description, which enumerates `doctor`'s checks for agents.
3. [`docs/PROBES.md`](../PROBES.md):173, the page `CLAUDE.md` tells you to read *"before
   answering a question with a number"*.

**Root cause — the reason it was missable.** `doctor` has **23** `scan_*` functions
(`symbols(name="scan_", path="src/librarian/tools/doctor.rs", kind="function")`), but
every prose surface describes it as a *catalog-drift* scanner over roughly six checks.
**Five** surfaces read, all agreeing, all wrong in the same direction — **corrected from an
initial count of three later the same day**; see `F-2` for why the first sweep was short.
The three found first:

- `docs/PROBES.md:173` — "Catalog drift: `abs_path` form, ADS colons, `..` segments,
  missing-on-disk files, worktree-scoped rows, frontmatter-id vs catalog-id mismatch"
- the `librarian` tool description — the same six, phrased differently
- `get_guide("librarian")` § *librarian(action=…) — Reference* — "Read-only catalog drift
  scan (forward-slash form, NTFS ADS colons, `..` segments, missing-on-disk files,
  `abs_path_must_be_absolute`)"

The entire statement-validity half (`entry_dated_stale`, `entry_conditional_past_due`,
`validity_unparseable`, `cited_prefix_with_no_definer`, …) and the whole bug-record half
(`terminal_status_with_caveat`, `terminal_status_without_fix_anchor`,
`non_terminal_status_with_fix_anchor`) are undescribed on all five.

The two the first sweep missed, both found by grepping the phrase `catalog drift` instead
of a check name:

- `src/librarian/tools/librarian.rs:30` — the `Librarian/description` string, i.e. **the
  tool description an agent actually reads** to decide whether `doctor` fits its question.
  The most load-bearing of the five and the one absent from the original list.
- `src/librarian/tools/doctor.rs:1` and `src/cli/doctor.rs:1` — module rustdoc
  (`//! Doctor — catalog drift scanner.`), developer-facing. `codescout doctor --help`
  renders the second of these as a fourth phrasing naming only four checks, so it is one
  site with two renders rather than a separate surface.

**The tell that confirms it is systemic, not a one-off omission.** Grepping the *newest*
check's name, `non_terminal_status_with_fix_anchor`, returns **zero** hits in
`docs/PROBES.md`, the tool description, `CLAUDE.md` and `CHANGELOG.md` — it exists only in
`doctor.rs` plus bug/tracker prose. The older `entry_dated_stale` reaches CLAUDE.md,
`docs/TAXONOMY.md`, `CHANGELOG.md`, the manual and `tracker-conventions.md`. So the
describe-it-everywhere step happened once and then stopped, and nothing gates it.

**Impact.** Had the plan been written from the 8-surface table, the new
`scan_claim_liveness` would most likely have shipped **registered but undiscoverable** —
the check runs, and no agent reading `PROBES.md` or the tool description learns it exists.
That is the failure mode the design document's own § *Wiring* warns about, one layer
further out: not `declared-not-wired`, but *wired-and-undescribed*. Cost avoided: one
silent-capability defect. Cost incurred: ~6 tool calls of scouting.

**Class.** The doc/code gap is `issue-clusters:IC-11` (`cluster/doc-contradicted-by-code`)
— specifically its "a doc surface understates what the code does" sub-shape, where a
reader who trusts the doc forms a *smaller* and confidently wrong model. Worth noting the
observer structure: the author of a new `scan_*` is the party least able to notice, because
they know their check exists and `doctor` runs it — the missing description costs them
nothing and costs every later reader the capability.

**Severity:** med — no failed call and no wrong edit; it would have caused one incomplete
implementation plan and a shipped-but-invisible check.

**Category:** doc-vs-code drift (scouted pre-plan, not pre-dispatch).

**Status:** fixed-verified — the wiring landed on all 11 surfaces. `scan_claim_liveness` is
registered in `src/librarian/tools/doctor.rs` and its four checks report live
(`claim_held_by_dead_session`, `claim_held_by_live_session`, `claim_unresolvable_here`,
`claim_without_claimant`); the `taken` vocabulary reached `docs/issues/_TEMPLATE.md`; and
`src/librarian/session_registry.rs` exists. Shipped at `8f40eaad` (patch-id
`bf101e249a2a37bcf6ab3c4dbcff7cd851b914fe`), `e801f5e1`
(`8503f8d68cb97e6db3c6d0a1ce770c743f70b457`) and `a9e37db2`
(`4c33ec234b0f593489de0a79c61594443ba6aead`). **The underlying `doctor`-is-undescribed gap is
still NOT closed by this entry** — it stays filed separately, and `F-2` carries the
unmechanised half.

Flipped 2026-09-08 by a later session executing this stream's own § *Closing the loop*
checklist, which its author never reached. **That delay is the entry's second lesson and it
cost nothing to record:** the code shipped 2026-09-02 and this line read `open` for six days,
not because anyone disagreed but because the session holding the checklist exited and the
checklist lived only in an uncommitted file. A closing step that survives only in the worktree
of the session that wrote it is not a step.

**Rests on:** `CLAUDE.md` § *Observer Blindness* (name the party who structurally cannot
see it — here, the check's own author); `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`
for why an under-described instrument index is worse than none.

**Index row:** | F-1 | 2026-09-02 | med | doc-vs-code drift | open | the design's wiring table missed three surfaces because every doc describes `doctor` as a catalog-drift scanner |
