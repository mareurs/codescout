---
kind: entry
status: open
title: '`.buddy/` is read-exempt but not write-exempt, and the buddy summon flow tells you to use native tools'
created: 2026-08-06
entry_kind: friction
status_since: 2026-08-06
---

### U-32 — `.buddy/` is read-exempt but not write-exempt, and the buddy summon flow tells you to use native tools

**When:** 2026-08-06, updating a buddy project memory after `/buddy:summon`.

**Expected:** `.buddy/` is guard-exempt — the summon command says so explicitly:
*"Read that one file first with native `Read`… the `.buddy/` path is guard-exempt,
and `read_markdown` would fragment a persona-sized file into a heading map."*
Native `Read` on the spilled payload worked exactly as documented.

**Got:** native `Write` to `.buddy/memory/docs-lotus-frog/<slug>.md` was **denied** —
*"codescout's create_file is the tracked path for new source files… The native Write
tool bypasses codescout's safety gates and file tracking."* Succeeded via
`create_file(overwrite=true)`.

The exemption is read-only, which is defensible — writes should be tracked. But the
asymmetry is undocumented on both sides: the buddy summon flow advertises native-tool
access for `.buddy/` without qualifying it as reads-only, and the memory protocol's
write steps (`git add .buddy/memory/<rel-path>`) don't name the write tool at all.

**Cost:** one round-trip. Trivial in isolation; recorded because it is a
prompt-surface disagreement between two active plugins, which is the class that
quietly wastes calls in every session that touches memory.

**Fix idea:** one clause in the summon command — *"native `Read` for the payload;
writes to `.buddy/` still go through `create_file` / `edit_file`"* — and the same
note in `data/memory-protocol.md` § Staging.

**Status:** open.

---
