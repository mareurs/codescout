---
kind: entry
status: fixed
title: A refused add --kind memory on a hand-written readme restores the content but not the bytes
anchors:
- src/cli/boxes/write.rs sha256:214bf0e54aa42975ed49797ac1ce71cd8b5023287f7b7faa482015ccf6cd67a0
closed: 2026-12-04
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-12-04 open -> fixed codescout:af8b5f36-00af-4fbe-a91b-9d57902ffc79'
status_since: 2026-12-04
---

**Summary:** The door re-serializes the whole readme frontmatter on any update (flow lists become block lists, keys move). The put-back of a refused `add --kind memory` therefore restores the content of a hand-written readme but not its bytes, so `git status` shows the readme modified after an exit 2 that says nothing was written. A successful set-up reflows such a readme the same way.

**Seen by:** the Task 3 re-review (real binary, scratch repo). The FakeDoor byte-equality test cannot show it.

**Reproduced 2026-11-25 on HEAD (real binary, hand-written flow-style readme: `entry_kinds: [bug]` came back as a block list and `stale_after` moved). Left open: the only writer of a readme is the door (`doc(update)`), which takes the checkout write lock and keeps the derived index; writing the saved bytes back from `add` would bypass both, and a successful set-up reflows the readme as well. The change belongs in the door (a minimal-diff frontmatter update), a design choice for the owner.**\n\n**Fix:** a real-door test on a flow-style readme; consider a minimal-diff frontmatter update in the door.

## Closed

Fixed in the door, not in `add`: 8d6c7241d (an `extra` patch of a list or a map writes only that key's block, through splice_value_key, new in 1ea33c7d1 on the core extracted in 0db2e8079) and c73c0d875 (a one-line flow list stays a flow list). Decision of 2026-12-04: a block splice in the door (option A); a dry-run (B) was refused because doc has none by design, and wontfix (C) left 8 of 39 box readmes reflowed.

Measured. Identity rewrite by the normalizing writer: 8 of 1605 box files change (18 lines), all readmes. A set-up of `memory` on the 39 readmes: 93 changed lines through the normalizer, 75 (the requested change) through the block splice; after an undo 18 lines remain through the normalizer, 0 through the splice (prototype, line-set diff). Real binary, hand-written readme (flow `entry_kinds`, a comment inside `statuses`): a successful add changes only entry_kinds, anchored_kinds and statuses; a refused add (`--status bogus`) leaves 1 changed line. Gate green (FMT, clippy, lean, default). Test patching_extra_with_a_map_and_a_list_leaves_every_other_frontmatter_byte_alone was red before the wiring (the block reflowed) and the decline test of splice_value_key goes red when its read-back check accepts anything.

Limits, not fixed. A comment inside a replaced MAP block (statuses) is dropped, on the set-up and on the undo: the one line left after a refused add. An item a flow list cannot carry bare (comma, colon, number-like word) turns the list into block style. A multi-line flow collection, a scalar old value, a number or a boolean under an `extra` key, `owners` and `tags` still go through the normalizing writer. The undo restores by value through the door, not by bytes: a byte-exact restore would need a `restore` action in the door (revisit when someone asks). A line-set diff does not see order or duplicates. Not measured: CRLF readmes through the real binary (unit-tested only).
