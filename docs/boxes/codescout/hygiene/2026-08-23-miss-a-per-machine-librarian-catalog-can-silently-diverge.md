---
kind: entry
status: done
title: 'Miss: a per-machine librarian catalog can silently diverge from `HEAD`, and a sweep run against it undercounts by exactly the amount that''s hidden'
closed: 2026-12-25
created: 2026-08-23
entry_kind: meta
log:
- '2026-12-25 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

## HY-17 — Miss: a per-machine librarian catalog can silently diverge from `HEAD`, and a sweep run against it undercounts by exactly the amount that's hidden

**Valid:** dated 2026-08-23

**Type:** miss · **Observed:** 2026-08-23, session start (a new machine, first full session on
this repo's codescout install).

**The gap.** The librarian catalog is machine-local and git-ignored by design (`get_guide`
librarian-runtime), which is correct for cross-project scope but has a failure mode none of
D1–D12 (proposed or shipped) checks for: a catalog can simply never have walked a batch of
files that git already has. `librarian(action="doctor")` at session start reported
`missing_file: 37` (all `docs/issues/**` / `docs/trackers/**`) and `hints.unindexed_files: 221`
on a plain `artifact(find)` — every one of the 37 had a live, correctly-archived counterpart at
its `archive/` path, confirmed by filesystem cross-check and one git-log trace
(`docs/issues/2026-07-27-researcher-rerank-score-scale-mismatch.md`'s own commit message
states it was removed via `artifact(action="delete")`, precisely so the catalog row would go
with it — on the machine that ran that delete; this machine's independent catalog never saw
it).

**Measured effect on sweep completeness.** Running `librarian(action="reindex")` before
today's doctor scan changed the *shape* of the sweep, not just its size:
`terminal_status_with_caveat` went from 1 finding to 12 (1 → 12×), and
`terminal_status_without_fix_anchor` went from a check that couldn't fire on any of the 221
uncatalogued files to 8 findings. The 2026-08-16 sweep ([[codescout-hygiene:HY-3]] through [[codescout-hygiene:HY-13]]) necessarily ran
against whatever catalog state existed then — if it was similarly behind, its D4/D9 findings
undercounted by an unknown amount that no entry in this ledger flags, because the ledger has
no way to record "the catalog I searched was incomplete."

**Proposed D15 — catalog-vs-git staleness gate (before Phase 2).** Before Phase 2 inventory,
compare `librarian(reindex)`'s `added` count (or `hints.unindexed_files` from any `find`) against
some threshold (e.g. >5% of tracked `docs/**/*.md`), and if exceeded, run the reindex and note
in the sweep entry that pre-repair detector counts from the *previous* sweep are suspect. This
is a **process** gate, not a doctor check — cheap (a `reindex` call the sweep should run anyway
for D4) and it converts a silent blind spot into a logged one.

**Kin:** [[codescout-hygiene:HY-8]], [[codescout-hygiene:HY-9]] (the same shape — a detector class the file-level sweep cannot see because
the state it's missing leaves no trace in any file); this session's tracker-hygiene sweep,
which ran the reindex first specifically because of this.

## Closed

the gate before Phase 1 stops on a catalog that this host did not build

Evidence: ../claude-plugins/codescout-companion/skills/tracker-hygiene/SKILL.md:26
