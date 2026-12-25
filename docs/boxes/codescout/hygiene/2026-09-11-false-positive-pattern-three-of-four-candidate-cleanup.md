---
kind: entry
status: done
title: 'false-positive-pattern: three of four candidate cleanup populations were states the repo deliberately holds, each invisible from a different surface'
closed: 2026-12-25
created: 2026-09-11
entry_kind: meta
log:
- '2026-12-25 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

## HY-27 — false-positive-pattern: three of four candidate cleanup populations were states the repo deliberately holds, each invisible from a different surface

**Valid:** invariant

**Type:** false-positive-pattern

**Sweep:** 2026-09-11 (doctor-driven, not a D1–D11 run — see that sweep entry)

**The pattern.** A `doctor` violation is not a worklist item, and the report cannot tell you
which kind it is. Triaging four candidate "cleanup" populations from a 156-violation report,
**three were states the repo deliberately holds** — and the discriminating evidence was
outside the report in all three cases. Reject reasons, verbatim, as Phase 4 requires:

| finding | reject reason |
|---|---|
| `terminal_status_with_caveat` × 112 | Report-only by design. `scan_terminal_status_with_caveat`'s own header: *"Reports only; there is no `fix=`. Discharging a caveat means establishing the thing it says was never established, which is work, not repair."* Archived files are included deliberately. |
| zombie-at-archive (`13382b706c9c77b0`) | Not in the report at all — filtered on purpose by `an_open_status_bug_under_archive_is_silent` (`src/librarian/tools/doctor.rs:9846`), whose doc comment names that exact path as its motivating case. I proposed a `doc(action="move")` because the **absence** of a check read as a coverage gap. |
| `frontmatter_id_mismatch` × 1 | Detail asserts *"a move re-keys the row and this file kept the id it was moved away from"* — false here; the id was worktree-minted. `docs/issues/archive/2026-09-05-frontmatter-id-mismatch-asserts-a-move-for-worktree-minted-ids.md` (status `open`) already records this exact id pair as the known false positive. |

**Why "read the report more carefully" is the wrong instrument.** Each reject is invisible from
a different surface: a source-function header, a test's doc comment, and a filed bug. Only the
first finding's own `detail` string is self-describing (`entry_without_definition` on
`provenance-subsystem.md` says *"Do NOT add a heading here to close this"* — and it was
correctly rejected from the report alone, which is the proof the remedy is affordable). The
other two read as actionable and are consistent with acting wrongly.

**The cheap pre-triage step, which is already mandatory elsewhere.** `CLAUDE.md`
§ *Observer Blindness* position 3 requires, before any campaign over a population, grepping
`tests/`, `scripts/pre-commit-*` and hooks for **that population's name** — not only the docs.
Run per population it rejected all three, at a cost of three greps. **It is not currently in
this skill's Phase 3 or Phase 4**, which is the gap: a sweeping session reads the skill, not
CLAUDE.md's Observer Blindness section.

**Corollary — the ratio tell fired exactly as written.** 112 of ~350 archived bug files is
~32%: *"a coverage ratio that is neither ~0% nor ~100% is a boundary someone drew before it is
drift."* Treating that ratio as drift was one step from a 112-file campaign the check's own
header forbids in writing.

**Proposed skill change (n=1, not yet promotable).** Phase 3 gains a pre-triage line: *before
presenting findings from any population-scale detector, grep `tests/`, `scripts/` and hooks
for the detector's name; a hit means the population has a deliberate boundary and the findings
are observations, not a worklist.* Promote at n=2 — a second sweep reaching a reject on a
population the report presented as actionable.

**Rests on:** `src/librarian/tools/doctor.rs` (`scan_terminal_status_with_caveat`,
`an_open_status_bug_under_archive_is_silent`, `scan_params_behind_body`);
`bug-claim-liveness-session-log:W-1` and `:F-3`.

## Closed

still true; it lives on as the friction claude-plugins:2026-12-25-tracker-hygiene-a-sweep-proposes-to-repair-states-that-the
