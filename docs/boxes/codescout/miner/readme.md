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
template_version: 2
---

# Context miner log

The log of the context miner of this repository. It ends when every entry is terminal.

## What goes here

Two authors file here: the miner (its search routes) and the main agent that gets the brief (what the brief cost it).

- `friction`: a cost. Miner: a search that cost calls, because the answer was elsewhere, a memory was stale, or `box find` missed what `search_by_description` found. Main agent: a brief that cost you a turn, because a claim was wrong, a quote is not in the file, `Known` was missing or wrong, the answer was for another question, or the brief ran over its size limit.
- `win`: a route or a brief that saved calls. Say which, and what it saved.
- `lesson`: one rule that the next miner run must follow, written after a friction or a win. The miner reads every open lesson before it searches (`codescout box miner lessons`). In a linked worktree every `codescout box miner ...` command takes `--project <main>` after `box`; the hook prints the right command.

The miner files at most one friction or win and one lesson per run, and only when the search cost at least 3 calls more than the shortest route, or two sources disagreed. The main agent files one friction per bad brief.

`codescout box miner add --kind friction|win|lesson --title "<topic>: <one line>" --text body -`, with the body from the template below.

## How an entry ends

The operator or a main agent ends an entry at review. The miner leaves its entries `open`. A lesson stays `open` while the miner must read it. Keep lessons short: the miner reads all of them on every run.

- `done`: finished, nothing worth keeping.
- `promoted`: the rule or content moved into the miner's guide, a box that lasts, or a file. A `**Promoted to:**` line names where.
- `dropped`: nobody will act on it, or the rule was wrong. One line says why.

A confirmed win stays `open` until it is promoted or dropped.

## Check

`codescout box miner check` (in a linked worktree `codescout box --project <main> miner check`) reports a `lesson` that lacks a `**Rule:**` line, an `**Applies when:**` line, or a `[[key]]` in its `**Because:**` line.

## Entry template

Miner friction and win:

**Searched:** <what the miner looked for and the route it took, with the calls it cost>

**Found in:** <where the answer was, with path:line or a box key, or "nowhere">

**Worth keeping:** <the lesson in one line, or the route that worked, or "nothing">

Main-agent friction:

**Asked:** <the question and depth you sent>

**Got:** <the claim or the gap that cost you, with the line of the brief>

**Truth:** <what the repository holds, with path:line or a box key>

**Worth keeping:** <the rule for the next brief, or "nothing">

Lesson:

**Rule:** <one imperative sentence: what the next miner run does>

**Applies when:** <the question shape or the trigger, in one line>

**Because:** <[[key]] of the friction or the win that taught it>
