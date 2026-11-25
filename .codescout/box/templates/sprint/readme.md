---
lifetime: stream
singleton: false
summary: the log of one plan's implementation; ends when every entry is terminal
version: 1
entry_kinds:
- note
- decision
- invariant
- lesson
- residual
- bug
statuses:
  open: open
  done: terminal
  promoted: terminal
  dropped: terminal
initial_status: open
key_style: dated
exit_when: every entry is terminal
commit: new-entries
hot_cap: 12
stale_after: 30d
---

# {title}

The log of one plan's implementation. It holds what is true while the plan runs: a choice, a deviation, a rule the change must keep, something the code or a tool taught. It ends when every entry is terminal, and `codescout box <box>/<collection> end` ends the collection.

## What goes here

File one entry per fact with `codescout box <box>/<collection> add`. Write more than you think you need; the sweep at the end decides what lasts.

- `note`: a detail true only while the plan runs, or a deviation from the plan. It ends `done`.
- `decision`: a choice between ways, with the reason. Its body also holds a `**Scope:**` line (what it covers and what it does not) and an `**Unanchored:** <why>` line, because `adr` flags a decision without them. It ends `promoted` to `adr`.
- `invariant`: a rule the change must keep. It ends `promoted` to `laws`.
- `lesson`: something the code or a tool taught. It ends `promoted` to `laws`, as a `gotcha`.
- `residual`: work this plan leaves undone. It ends `promoted` to `residuals`.
- `bug`: a defect found on the way. It ends `promoted` to `bugs`.

## How an entry ends

- `done`: finished, and nothing is worth keeping.
- `promoted`: the content went to a box that lasts, or to a file. The entry names it in a `**Promoted to:**` line.
- `dropped`: nobody will act on it. The entry says why in one line.

## The last task of the plan

Run `codescout box <box>/<collection> sweep`. It prints, for every open entry, the command that places it. Run those commands, then run `codescout box <box>/<collection> end` and the git line it prints. `end` also removes the copy of the verb in `.codescout/box/scripts/<box>/<collection>` and the state folder `.codescout/box/state/<box>/<collection>`, and its git line stages that removal.

## Entry template

**What happened or what I chose:** <one or two lines>

**Why it matters later:** <the reason to keep it, or "only while the plan runs">
