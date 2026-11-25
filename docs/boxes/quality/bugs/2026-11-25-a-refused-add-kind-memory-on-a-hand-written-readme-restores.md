---
kind: entry
status: open
title: A refused add --kind memory on a hand-written readme restores the content but not the bytes
anchors:
- src/cli/boxes/write.rs sha256:214bf0e54aa42975ed49797ac1ce71cd8b5023287f7b7faa482015ccf6cd67a0
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

**Summary:** The door re-serializes the whole readme frontmatter on any update (flow lists become block lists, keys move). The put-back of a refused `add --kind memory` therefore restores the content of a hand-written readme but not its bytes, so `git status` shows the readme modified after an exit 2 that says nothing was written. A successful set-up reflows such a readme the same way.

**Seen by:** the Task 3 re-review (real binary, scratch repo). The FakeDoor byte-equality test cannot show it.

**Reproduced 2026-11-25 on HEAD (real binary, hand-written flow-style readme: `entry_kinds: [bug]` came back as a block list and `stale_after` moved). Left open: the only writer of a readme is the door (`doc(update)`), which takes the checkout write lock and keeps the derived index; writing the saved bytes back from `add` would bypass both, and a successful set-up reflows the readme as well. The change belongs in the door (a minimal-diff frontmatter update), a design choice for the owner.**\n\n**Fix:** a real-door test on a flow-style readme; consider a minimal-diff frontmatter update in the door.
