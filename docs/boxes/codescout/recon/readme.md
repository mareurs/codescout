---
kind: collection
title: Reconnaissance log
lifetime: stream
commit: new-entries
entry_kinds:
- friction
- win
- residual
- lesson
exit_when: the repository stops using reconnaissance
hot_cap: 12
initial_status: open
key_style: dated
stale_after: 30d
statuses:
  open: open
  done: terminal
  promoted: terminal
  dropped: terminal
---

# Reconnaissance log

The log of the reconnaissance of this repository. It ends when every entry is terminal.

## What goes here

- `friction`: plan drift. The plan, a doc or a memory said one thing and the code held another. Say what happened and what you did.
- `win`: a way of working that prevented a worse outcome. Say what would have happened without it.
- `residual`: work that this stream leaves undone.
- `lesson`: one rule that the next scout must follow, written after a friction or a win. The scout reads every open lesson before it scouts (`codescout box recon lessons`).

## Lessons

File a lesson when a friction or a win taught a rule that a scout can apply without reading that entry. One lesson holds one rule. Cite the entries that taught it.

`codescout box recon add --kind lesson --title "<topic>: <rule in one line>" --text body -`, with the body from the entry template below.

A lesson stays `open` while the scout must read it. It ends:

- `promoted`: the rule moved into the skill (`seam-classes.md` or `SKILL.md`). The entry names the file in a `**Promoted to:**` line.
- `dropped`: the rule was wrong, or the cause is gone. The entry says why in one line.

Keep lessons short. The scout reads all open lessons on every run, so a lesson that costs more tokens than it saves must be promoted or dropped.

## How an entry ends

- `done`: finished, and nothing is worth keeping.
- `promoted`: the content went to a box that lasts, or to a file. The entry names it in a `**Promoted to:**` line.
- `dropped`: nobody will act on it. The entry says why in one line.

A confirmed win stays `open` until it is promoted or dropped.

## Check

`codescout box recon check` reports a `lesson` that lacks a `**Rule:**` line, an `**Applies when:**` line, or a `[[key]]` in its `**Because:**` line.

## Entry template

Friction and win:

**What happened:** <one or two lines, with path:line>

**What I did:** <the recovery, or the way of working>

**Worth keeping:** <the lesson in one line, or "nothing">

Lesson:

**Rule:** <one imperative sentence: what the next scout does>

**Applies when:** <the seam or the trigger, in one line>

**Because:** <[[key]] of the friction or the win that taught it>
