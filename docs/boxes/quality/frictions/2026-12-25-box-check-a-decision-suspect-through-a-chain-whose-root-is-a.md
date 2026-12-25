---
kind: entry
status: fixed-verified
title: 'box check: a decision suspect through a chain whose root is a design entry cannot be cleared by reaffirm'
closed: 2026-12-25
created: 2026-12-25
entry_kind: friction
friction_kind: other
log:
- '2026-12-25 inbox created codescout:e02159a1-b687-4bb0-9246-557402b06a93'
- '2026-12-25 inbox -> fixed-verified codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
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

## Now

Fixed in the code by 9677cd456, not in an installed build yet: an upstream ending counts only when it is later than the last `reaffirm` of every entry on the chain, so `reaffirm D` clears the line and P needs no verb. A creation or a status change is not a confirmation.

Compared with the installed build on clones of two repositories: 14 suspects fell to 11 in one (exactly the three reaffirmed decisions, nothing new), 2 stayed 2 in the other. Three of the four new tests fail on the old code.

Not done: `reaffirm` does not print the reasons that remain (a changed anchor or an unresolved citation upstream). Close after the replay on the installed build.

## Closed

Replayed on the installed build of d1ecb398c (2026-12-25 12:16), which holds the fix 9677cd456: the three reaffirmed decisions that were blocked no longer stand in `box check`, and no other line there names a chain. `reaffirm` still does not print the reasons that remain; file that again if it costs a turn.
