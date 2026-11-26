---
kind: entry
status: done
title: 'BL-69: repair the 3 files with an unterminated fence'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-69
**Next:** DONE 2026-09-01. All three were the SAME defect, not three: a nested fence inside a ```markdown example closed the outer block early, so the intended closer opened a new one. Files 1 and 2 fixed by widening the outer fence to ```` (the standard remedy, and the shape structured_fix_pointers' own test now pins); file 3's was a stray trailing ``` on the last line after a bullet list, deleted. doctor unterminated_fence 3 -> 0, verified with the built binary.
**Phase:** 1
**Status:** done
**Task:** Repair the 3 files with an unterminated fence

### BL-69 — repair the 3 files with an unterminated fence

Found by the `unterminated_fence` check shipped at `800f1dec`. Three catalogued plans reach
EOF with a fence open, so every line below the opener is read as code by line-anchored
scans:

| file | opener |
|---|---|
| `docs/superpowers/plans/2026-02-28-prompt-injection-design.md` | L180 |
| `docs/superpowers/plans/2026-05-01-call-graph.md` | L1326 |
| `docs/superpowers/plans/2026-06-19-codescout-pi-integration.md` | L466 |

Each needs a **close-vs-delete judgement read from the surrounding prose** — which is why
the check ships with no `fix=` mode and why the repair was deliberately not folded into the
commit that found them.


**done** 2026-09-01 — all three were one defect: a nested triple-backtick fence closing its enclosing markdown block early. Two were widened to quadruple, one stray trailing delimiter deleted. `unterminated_fence` 3 → 0.

*(Moved out of the queue table 2026-09-13 when the Status column became a projection of `params`. The fence delimiters are described rather than quoted: this text is ABOUT a nested fence closing its enclosing one, so pasting the literal runs into body prose would reproduce the defect the entry records — the hazard `CLAUDE.md` § Parsers Over a Namespace names.)*
