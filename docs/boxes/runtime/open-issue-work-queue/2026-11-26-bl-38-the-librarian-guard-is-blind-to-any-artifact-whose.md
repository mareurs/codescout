---
kind: entry
status: done
title: 'BL-38: the librarian guard is blind to any artifact whose frontmatter omits `id:`'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-38
**Task:** the librarian guard is blind to any artifact whose frontmatter omits `id:` — 26 of 66 tracker/bug files unprotected, including the most-damaged ledger; fixed by teaching it the `entry_prefix` ledger declaration, and the plan's heading-scoped half was cut as unnecessary
**Status:** done
**Phase:** 1
**Bug:** [[2026-08-17-librarian-guard-blind-to-artifacts-with-no-frontmatter-id]]
**Next:** DONE 2026-08-18 — `f4db4e9c` (guard arm + routing hint) and `9ac00440` (parity test), both **experiments**. Bug archived, [[2026-08-17-librarian-guard-blind-to-artifacts-with-no-frontmatter-id]] (old id in the fenced block below) → `388290ad0f86fe03`. The plan's three-piece design turned out to stand in three states: pieces 1 and 2 were ALREADY shipped (`allocate_entry_id` is wired at `src/librarian/tools/append_entry.rs:91`; the spec's "NOT yet wired" was stale), and piece 3's goal shipped while its proposed mechanism — a heading-scoped guard — was CUT after measuring its premise false: `body_edits` already performs a section-scoped swap on any catalog row, verified on `skill-frictions.md` which has neither `id:` nor augmentation. Follow-up filed separately: `docs/issues/2026-08-18-tracker-conventions-guide-recommends-reverted-id-stamping.md`, because `get_guide("tracker-conventions")` still prescribes the id-stamping that `bb9a94d7` reverted.

### BL-38 — the librarian guard is blind to any artifact whose frontmatter omits `id:`
**done** — fixed by teaching it the `entry_prefix` ledger declaration. Its "26 of 66 unprotected" framing was later retracted, and the `id:`-stamping remedy it suggested was reverted in `bb9a94d7`.

**Id that the text above mentions as dead:**

```
88129ecc9c4c87a2
```
