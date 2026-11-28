---
kind: entry
status: done
title: 'BL-70: catalog-integrity sweep: the 3 in-repo doctor findings'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-70
**Next:** DONE 2026-09-01, and one of the three was a NO-ACTION by the finding's own instruction. (a) entry_without_definition on provenance-subsystem.md is the supported end state of the compaction ladder — the finding says outright "Do NOT add a heading here: a second definer makes the token ambiguous", so it stays reported and unfixed, correctly. (b) params_behind_body: [[test-escape-hardening:I-8]]'s row written by rewriting the whole `interventions` array (the only route — append_entry mints a NEW id, update_entry only patches existing); verified 8 of 8 rows survive. layer/home/mechanical/status were NOT recorded anywhere and had to be derived: `mutation-at-ship` + [[test-escape-hardening:I-3]]'s home because [[test-escape-hardening:I-8]]'s opening line amends [[test-escape-hardening:I-3]]'s --in-diff scoping, `mechanical: false` because identifying an assertion family is judgement, and `proposed` because nothing in body or History records it as acted on. (c) params_status_drift: claim-decay [[2026-11-25-dc-2-bug-file-citations-written-at-a-future-archive-path-the:DC-2]]'s body Status said `fixed-once` + "Nothing yet prevents recurrence" three paragraphs above its own Update recording the check shipping — params was right, body corrected. NOTE (b) is catalog-only and machine-local by design; it does not travel in git.
**Phase:** 1
**Status:** done
**Task:** Catalog-integrity sweep — the 3 in-repo doctor findings

### BL-70 — catalog-integrity sweep: the 3 in-repo doctor findings

**Three, not six** — half of what `doctor` reports under these checks is in *other* repos
and is not codescout's to fix: two `worktree_scoped_row` under
`/home/marius/work/claude/whatsapp`, one `params_status_drift` in `eduplanner-ui`. Counting
before partitioning is the whole point of this row.

- **`entry_without_definition`** — `docs/trackers/provenance-subsystem.md`, 38 of 68 `PV-N`
  rows lack a heading *in this file*. **Read before fixing:** the finding itself says all 31
  cited ones are defined in a sibling artifact, which may be the intended split.
- **`params_behind_body`** — `docs/trackers/archive/test-escape-hardening.md`, `I-8` is anchored in
  the body with no `params` row, so it is absent from every `entry_filter` query.
- **`params_status_drift`** — `docs/trackers/claim-decay.md`, `DC-2` params says
  `check-shipped` while its body `Status:` says `fixed-once`.


**done** 2026-09-01 — **three, not six**: the remaining findings are in the whatsapp / eduplanner-ui repos, not this one. One was a NO-ACTION by the finding's own instruction — `provenance-subsystem`'s missing headings are the compaction ladder's supported end state, and adding one would make the token ambiguous. `I-8`'s params row was written by whole-array rewrite (8/8 rows survive; catalog-only, so **it does not travel in git**). `claim-decay` `DC-2`'s body `Status:` corrected to `check-shipped`.

*(Moved out of the queue table 2026-09-13 when the Status column became a projection of `params`. The section above states the three findings; this is their disposition, which lived only in the table cell.)*
