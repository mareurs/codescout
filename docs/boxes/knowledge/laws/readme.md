---
kind: collection
title: Laws
lifetime: ledger
anchored_kinds:
- law
- gotcha
commit: new-entries
entry_cap: 8192
entry_kinds:
- law
- gotcha
hot_cap: 12
initial_status: new
judged_kinds:
- law
- gotcha
key_style: name
memory_kinds:
- law
- gotcha
owner: every session
statuses:
  new: open
  in-force: deferred
  superseded: terminal
  dropped: terminal
---

# Laws

Repo-wide rules and traps that hold whatever the work stream. Each one cost a session real time, and the next session should know it before it edits the files it is about.

## What goes in

- A `law` is a rule that the repository keeps: do this, never that.
- A `gotcha` is a trap: a behaviour that looks wrong or surprises, with its cause and the way round it.
- One fact per entry. An entry that names no file, command or identifier is not yet a law: say what it is about, or leave it out.
- A topic that holds only one work stream belongs in that stream's box, not here.

## How an entry lives

- A new entry is `new`, and the hot view shows it until someone confirms it.
- Confirm it with `codescout box laws reaffirm <entry>` after you checked that it still holds. Set `in-force` with a `revisit_by` date about 90 days out.
- Anchor each entry at the files it is about (`--anchor <path>` or `--anchor <path>#<symbol>`). A call that names one of those files shows the entry's title once per agent. Name the file the rule is about, not a tool it ran through. A file that a live entry already holds as an anchor refuses a second entry, unless the JSON of the `add` names that entry in `"distinct_from": ["<key>"]`; with several laws on one file, file them one after the other and list the keys filed so far.
- A law that a newer one replaces is `superseded`. One that no longer applies is `dropped`, with the reason.

## Size

An entry is at most 8192 bytes. An add over that size is cut at its `## ` headings into an index entry and one child entry per section; a body with no `## ` headings is refused. An edit that grows an entry past the cap is refused: move a section to a new entry and link it.

## Worktrees

An entry written in a linked worktree is committed on that worktree's branch, and it is in force on other branches after the merge.
