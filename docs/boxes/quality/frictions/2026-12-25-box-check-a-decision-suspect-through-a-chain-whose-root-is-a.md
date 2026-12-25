---
kind: entry
status: inbox
title: 'box check: a decision suspect through a chain whose root is a design entry cannot be cleared by reaffirm'
created: 2026-12-25
entry_kind: friction
friction_kind: other
log:
- '2026-12-25 inbox created codescout:e02159a1-b687-4bb0-9246-557402b06a93'
session: e02159a1-b687-4bb0-9246-557402b06a93
severity: low
status_since: 2026-12-25
tool: box
---

Seen 2026-12-25 on the installed build of bf4a102c7.

**Shape:** decision D rests on design P (`adopted`), and P rests on design F, which was closed as `superseded` after P's `status_since`. `box check` prints D as suspect: `rests on [[P]]: rests on [[F]], which was superseded`.

**What fails:** `box <key> reaffirm D --text reason -` is accepted, writes the confirmation and moves `status_since`, and D stays suspect, because the direct reason is on P. `box <key> reaffirm P` is refused: "is an entry of kind `design`, and box ... reaffirms only entries of kind `decision`". So no reaffirm clears the line; what is left is to edit the relation of P only to silence the check.

**Cost:** three decisions reread and reaffirmed, all three still listed; the reader of `box check` cannot tell them from unread ones, and reaffirm gives no hint that the reason will stay.

**Possible repairs:** let reaffirm take any entry kind that can carry a suspect on; or let a reaffirm of D that is later than the end of F stop the chain for D; at the least, print in the answer of reaffirm which reasons remain.
