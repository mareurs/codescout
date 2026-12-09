---
kind: entry
status: done
title: the mandatory pre-campaign grep turned a 119-finding "cleanup sweep" into 2 fixes and 3 rejects
closed: 2026-09-11
created: 2026-09-11
entry_kind: win
status_since: 2026-09-11
archived: 2026-11-30
---

## W-1 — the mandatory pre-campaign grep turned a 119-finding "cleanup sweep" into 2 fixes and 3 rejects

**Valid:** invariant

**Category:** process

**Status:** validated

**Observed.** Asked to "fix all the cleanup/maintenance issues" against a 156-violation
`librarian(action="doctor")` report. Four populations read as mechanical. CLAUDE.md
§ *Observer Blindness* position 3 requires, before any campaign over a population, grepping
`tests/`, `scripts/pre-commit-*` and hooks for **that population's name** — not only the docs.
Run per population, it rejected three of four:

- **`terminal_status_with_caveat` (112 findings, 72% of the report).**
  `scan_terminal_status_with_caveat`'s own header — `src/librarian/tools/doctor.rs`, at the
  function, not in any doc — reads *"Reports only; there is no `fix=`. Discharging a caveat
  means establishing the thing it says was never established, which is work, not repair."*
  `docs/conventions/cross-machine-catalog-resume.md` classes the same bucket "pre-existing
  content debt". The ~32% coverage ratio was the tell CLAUDE.md names: **neither ~0% nor
  ~100% is a boundary someone drew before it is drift.**
- **The zombie-at-archive bug `13382b706c9c77b0`.** `doctor.rs` holds
  `an_open_status_bug_under_archive_is_silent`, a test whose doc comment names *that exact
  path* as its motivating case and states the filter exists because *"a source comment citing
  an archived bug is the correct end state"* — so it "would fire on the repo's healthiest
  records". `docs/architecture/companion-plugin.md` separately documents the file as *"now
  marked `zombie` and carrying the full correction"*.
- **`frontmatter_id_mismatch` on `docs/issues/2026-09-09-build-check-renders-three-of-n-compile-errors-with-no-count.md`.**
  `docs/issues/archive/2026-09-05-frontmatter-id-mismatch-asserts-a-move-for-worktree-minted-ids.md`
  (status `open`) names that exact id pair as a known false positive: worktree-minted, not
  move-orphaned.

**Counterfactual — what shipped without it.** 115 of 119 candidate findings get "fixed":
112 caveats either deleted or backfilled with verification nobody performed; one
`doc(action="move")` re-keying `13382b706c9c77b0`, which is cited by id in 4 files and by path
in 6, one of the latter being a fixture comment inside the test that asserts the silence; and
one frontmatter rewrite that closes the standing evidence for an open bug. **Two of the three
were reachable only from `tests/` and a source-function header — surfaces the doctor report
names nowhere.** The third was reachable only by grepping the artifact's own id across
`docs/issues/`.

**Why it is a win rather than ordinary care.** The rejects were not caught by reading the
report more carefully; the report is consistent with acting wrongly on all three. The grep is
an unconditional policy tied to a trigger that happens anyway ("about to sweep a population"),
which is position 3's prescribed shape — *the check that runs when nobody is worried*.

**Promote-when:** a second sweep session runs the same pre-campaign grep and reaches a
reject on a population the report presented as actionable. At n=2 this earns a line in the
hygiene skill's Phase 3 as a standing pre-triage step, rather than living only in CLAUDE.md's
Observer Blindness section where a sweeping session may not look.

**Index row:** | W-1 | 2026-09-11 | high | pre-campaign grep of `tests/`/`scripts/`/hooks for the population's name, before sweeping it | 115 of 119 findings "fixed": 112 caveats deleted or backfilled with unperformed verification, a `doc(move)` re-keying an id cited in 10 places incl. a test fixture, a frontmatter rewrite closing an open bug's evidence | validated |
