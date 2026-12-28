---
kind: entry
status: inbox
title: index --verify reports every memory as present when the stored text is older than the file; migrate-memories --in-place keeps the old text
created: 2026-12-28
entry_kind: friction
friction_kind: other
log:
- '2026-12-28 inbox created codescout:11524cc6-514a-433f-9da3-1e332885a596'
session: 11524cc6-514a-433f-9da3-1e332885a596
severity: low
status_since: 2026-12-28
tool: memory
---

**Seen 2026-12-29.** Memory files that change through git (a merge, a pull, a checkout) and not through `memory(action="write")` keep their old text in the semantic store. A read-only compare of the stored `content` with the file, for the shared topics of ten repositories on one machine: 62 stored texts differ from their file, and in one repository all 7 of 7 do.

**Why it is not visible:** `codescout index --verify` compares topic names only, so it answers "Every memory on disk has a point, and every point has a file." `memory(action="read", query=...)` then returns snippets of the old text with no sign that the file is newer.

**Why the repair command does not help:** `migrate-memories --in-place` re-embeds the text that the store already holds (`reembed_memories_in_place` enumerates `store.list()`), and `embed_missing_memories` takes only topics with no point. No command refreshes a topic whose file changed.

**A fix would be:** compare the text (or a hash) of file and point; `--verify` reports a `stale_count`, and the in-place mode re-embeds those topics from disk and keeps their anchors.
