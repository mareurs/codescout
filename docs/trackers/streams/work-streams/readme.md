---
kind: collection
title: Work streams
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
---

# Work streams

The state of the long work streams of this repository: what is built, what is open and in which order, the decisions the operator gave, and the lessons. Before this box, each stream kept this in a memory topic named `<name>-state`. A reader who comes back after a compaction reads the entry of the stream first.

## What goes in an entry

One entry per work stream, of kind `stream`. The title names the stream. The body is free prose in sections. Keep these sections when the stream has them (`memory(action="now")` adds `## Now` at the end of the entry when it is missing):

- `## Now`: what is true at this moment and what comes next. Change it with `memory(action="now", box="work-streams", subject="<title>")`. Replace it whole; do not append to it.
- `## Decisions`: the calls the operator or a peer gave, each with its date.
- `## Where it is`: the branch, the worktree and the commit, read from git on the date you give.

Other sections are free. Change one section with `memory(action="edit", ...)` and add one with `memory(action="add", ...)`; do not send the whole entry again.

## Statuses

- `open`: the stream is running. Open entries show in the session-start hot view.
- `blocked`: the stream waits on something the entry names. Needs a `revisit_by` date.
- `done`: the stream reached its end. Terminal. Close it with `memory(action="close", ...)`.
- `dropped`: the stream was stopped without reaching its end. The entry says why. Terminal.

## Rules

- Write in English.
- One entry per stream. A new stream gets a new entry; a new phase of a stream stays in its entry.
- State a fact with its date and its source. An old paragraph that is no longer true is replaced, not corrected by a later paragraph.
- A bug found on the way gets its own file in `docs/issues/`; link it from the entry.
- This collection ends when its `exit_when` holds.
