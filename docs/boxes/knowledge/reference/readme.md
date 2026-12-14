---
kind: collection
title: Reference
lifetime: ledger
anchored_kinds:
- reference
commit: new-entries
entry_cap: 8192
entry_kinds:
- reference
hot_cap: 12
initial_status: new
judged_kinds:
- reference
key_style: name
memory_kinds:
- reference
owner: every session
statuses:
  new: open
  in-force: deferred
  superseded: terminal
  dropped: terminal
---

# Reference

Knowledge about this repository that a session reads on demand: how a part works, what was measured, why a choice was made. It is not a rule (those are in `knowledge/laws`) and not a work stream (those are in `knowledge-log`).

## What goes in

- One entry holds one subject. The title says the subject; the first lines say what the reader gets.
- A topic of `.codescout/memories/` that moves here keeps its H1 as the title and its body whole, cut only at `## ` headings when it is over the cap.
- Anchor an entry at the files it describes (`--anchor <path>` or `--anchor <path>#<symbol>`). Name the file the text is about.

## How an entry lives

- A new entry is `new`, and the hot view shows it until someone confirms it. A topic that moves here is filed `in-force` at once (`add --status in-force`), with a `revisit_by` date about 90 days out. A date that passes puts the entry back in the hot view until a person checks it with `reaffirm`.
- An entry that a newer one replaces is `superseded`. One that no longer applies is `dropped`, with the reason.

## Size

An entry is at most 8192 bytes. An add over that size is cut at its `## ` headings into an index entry and one child entry per section; a body with no `## ` headings is refused.
