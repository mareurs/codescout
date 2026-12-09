---
kind: entry
status: done
title: 'bug-fix: the door''s frontmatter write is partly byte-preserving already, the bug says it never is'
closed: 2026-12-04
created: 2026-12-04
entry_kind: friction
log:
- '2026-12-04 open created codescout:af8b5f36-00af-4fbe-a91b-9d57902ffc79'
- '2026-12-04 open -> done codescout:af8b5f36-00af-4fbe-a91b-9d57902ffc79'
status_since: 2026-12-04
---

**What happened:** the bug 2026-11-25-a-refused-add-kind-memory-on-a-hand-written-readme-restores says the door re-serializes the whole frontmatter on any update. The code holds a preserving path: `try_preserving_frontmatter_patch` (src/librarian/tools/update.rs:204) splices one line for status/title/topic/time_scope through `replace_scalar_line` (src/librarian/frontmatter.rs:311) and leaves every other byte. It returns None, so `rewrite_frontmatter_normalizing` runs, only when the patch has owners/tags/extra or the key has no line. `add --kind memory` patches `extra` (entry_kinds, anchored_kinds, statuses, memory_kinds: lists and a map), so it always takes the normalizing path (src/cli/boxes/write.rs:908-925, undo at 1192).

**What I did:** measured the reflow of an identity rewrite on all 39 box readmes of this repository: 8 change, 2-4 lines each, 18 lines in total (temporary test, removed). Only quality/bugs uses a flow list; the other seven change by quoting or key form. Not measured: what an undo through the door leaves, since the original flow style is not known to it.

**Worth keeping:** a bug that says "the door always X" needs the door's branches read before the fix is chosen: the boundary of the preserving path is lists, maps and absent keys, and that is exactly where `extra` patches land.

## Closed

Acted on: the fix extends the door's preserving path to `extra` lists and maps (8d6c7241d, c73c0d875); the bug 2026-11-25-a-refused-add-kind-memory-on-a-hand-written-readme-restores is closed with the measurements.
