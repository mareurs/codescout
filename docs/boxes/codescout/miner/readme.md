---
kind: collection
title: Context miner log
commit: new-entries
entry_kinds:
- friction
- win
- lesson
exit_when: the repository stops using the context miner
hot_cap: 12
initial_status: open
key_style: dated
lifetime: stream
stale_after: 30d
statuses:
  open: open
  done: terminal
  promoted: terminal
  dropped: terminal
template: miner-box
template_version: 1
---

# Context miner log

The log of the context miner of this repository. It ends when every entry is terminal.

## What goes here

- `friction`: a search that cost calls. The answer was in one place and the miner looked in another first, a memory was stale, or `box find` missed what `search_by_description` found. Say what the miner searched and where the answer was.
- `win`: a search route that found the answer fast. Say which route and what it saved.
- `lesson`: one rule that the next miner run must follow, written after a friction or a win. The miner reads every open lesson before it searches (`codescout box miner lessons`). In a linked worktree every `codescout box miner ...` command takes `--project <main>` after `box`; the hook prints the right command.

File at most one friction or win and one lesson per run, and only when the search cost at least 3 calls more than the shortest route, or two sources disagreed.

## Lessons

File a lesson when a friction or a win taught a rule that the next run can apply without reading that entry. One lesson holds one rule. Cite the entry that taught it.

`codescout box miner add --kind lesson --title "<topic>: <rule in one line>" --text body -`, with the body from the entry template below. In a linked worktree add `--project <main>` after `box`.

A lesson stays `open` while the miner must read it. The operator or a main agent ends it, not the miner:

- `promoted`: the rule moved into the miner's guide or into a rule. The entry names where in a `**Promoted to:**` line.
- `dropped`: the rule was wrong, or the cause is gone. The entry says why in one line.

Keep lessons short. The miner reads all open lessons on every run, so a lesson that costs more tokens than it saves must be promoted or dropped.

## How an entry ends

The operator or a main agent ends an entry when it reviews the box. The miner leaves its entries `open`.

- `done`: finished, and nothing is worth keeping.
- `promoted`: the content went to a box that lasts, or to a file. The entry names it in a `**Promoted to:**` line.
- `dropped`: nobody will act on it. The entry says why in one line.

A confirmed win stays `open` until it is promoted or dropped.

## Check

`codescout box miner check` (in a linked worktree `codescout box --project <main> miner check`) reports a `lesson` that lacks a `**Rule:**` line, an `**Applies when:**` line, or a `[[key]]` in its `**Because:**` line.

## Entry template

Friction and win:

**Searched:** <what the miner looked for and the route it took, with the calls it cost>

**Found in:** <where the answer was, with path:line or a box key, or "nowhere">

**Worth keeping:** <the lesson in one line, or the route that worked, or "nothing">

Lesson:

**Rule:** <one imperative sentence: what the next miner run does>

**Applies when:** <the question shape or the trigger, in one line>

**Because:** <[[key]] of the friction or the win that taught it>
