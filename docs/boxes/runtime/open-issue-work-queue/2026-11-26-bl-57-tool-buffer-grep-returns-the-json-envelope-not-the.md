---
kind: entry
status: done-archived
title: 'BL-57: `@tool_*` buffer grep returns the JSON envelope, not the stdout'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-57
**Task:** `@tool_*` buffer grep returns the JSON envelope, not the stdout
**Status:** done-archived
**Status note:** **done-archived — fixed (`61476cb5`) and archived 2026-08-30**
**Bug:** [[2026-08-28-tool-buffer-grep-returns-envelope-not-stdout]]
**Phase:** 1

### BL-57 — `@tool_*` buffer grep returns the JSON envelope, not the stdout

**Status:** done-archived — fixed and archived by the owning session 2026-08-30.

**Valid:** dated 2026-08-30

`docs/issues/archive/2026-08-28-tool-buffer-grep-returns-envelope-not-stdout.md`, tracked there as
`resume-cross-machine-catalog-restore:CM-7`. Reproduced and fixed by a peer
(`61476cb5`, patch-id `f459ee93c80aba7eab5c3f922d1a6982b0b02f24`): the buffer holds the whole
envelope on one line, `read_file` addresses by line, and that line exceeds
`INLINE_BYTE_BUDGET`, so every read overflows into a new buffer of the same shape — the
smallest addressable unit is larger than the largest returnable one, so it cannot converge.

**Correction 2026-08-30, by the owning session.** This entry previously said the bug row read
`investigating` "because the status was set through `edit_markdown` frontmatter, which is
**[[2026-11-26-bl-48-edit-markdown-s-frontmatter-write-never-touches-the:BL-48]]**". That was not true of this bug: its status was set through
`artifact(action="update", patch={status})`, which does write the catalog, and the row read
`fixed` from that point. **[[2026-11-26-bl-48-edit-markdown-s-frontmatter-write-never-touches-the:BL-48]] is real and was hit — on a different artifact**, the
capped-get round-trip bug, where the frontmatter genuinely was set via `edit_markdown` and the
catalog row kept its old value until an `artifact(update)` repaired it. The two bugs were
adjacent in one session and got conflated; [[2026-11-26-bl-48-edit-markdown-s-frontmatter-write-never-touches-the:BL-48]]'s evidence should point at that one.
