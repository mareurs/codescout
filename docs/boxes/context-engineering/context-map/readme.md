---
kind: collection
title: Context map
anchored_kinds:
- surface
commit: new-entries
entry_kinds:
- surface
fields:
  reader:
    type: scalar
    required: true
  ships:
    type: enum
    values:
    - all
    - this-repo
    required: true
hot_cap: 40
initial_status: current
judged_kinds:
- surface
key_style: dated
lifetime: ledger
shared_anchor_kinds:
- surface
statuses:
  current: open
  superseded: terminal
  dropped: terminal
template: context-map
template_version: 1
---

# Context map

The map of the texts an agent reads: who reads each one, when it arrives, what feeds it and what it must not hold. Read it to learn how a text reaches an agent and where to attach a new one.

`ships`: `all` when codescout code or a guide in the binary makes the text, so every project reads it; `this-repo` when the text is a file committed here only. A rule or a measurement for other projects counts the `all` surfaces only. A surface with a slot the project fills (the custom instructions in the status block) is `all`, and its entry names the slot.
