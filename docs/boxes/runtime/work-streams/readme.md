---
kind: collection
title: Work streams
lifetime: stream
commit: new-entries
entry_kinds:
- stream
exit_when: no memory topic named `*-state` is left, and every work stream of this repository that has a state has an entry here
hot_cap: 12
initial_status: open
stale_after: 14d
statuses:
  open: open
  blocked: blocked
  done: terminal
  dropped: terminal
  promoted: terminal
---

# Work streams

The state of the long work streams of this repository: what is built, what is open and in which order, the decisions the operator gave, and the lessons. A stream keeps its state in its entry here, not in a memory topic named `<name>-state`. A reader who comes back after a compaction reads the entry of the stream first.

## What goes in an entry

One entry per work stream, of kind `stream`; the title names the stream. The body is free prose in sections. Keep these when the stream has them:

- `## Now`: what is true at this moment and what comes next. `now` replaces it whole; do not append to it.
- `## Decisions`: the calls the operator or a peer gave, each with its date.
- `## Where it is`: the branch, the worktree and the commit, read from git on the date you give.

Other sections are free. Change one with `edit`; do not send the whole entry again.

## Statuses

`blocked` waits on something the entry names: `revisit_when` names the event, or `revisit_by` gives a date. `done`: the stream reached its end. `dropped`: it was stopped without reaching its end.

## Rules

- Write in English. A new stream gets a new entry; a new phase of a stream stays in its entry.
- State a fact with its date and its source. An old paragraph that is no longer true is replaced, not corrected by a later paragraph.
- A bug found on the way gets its own file in `docs/issues/`; link it from the entry.
- This collection ends when its `exit_when` holds.
