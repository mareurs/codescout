---
kind: collection
title: Context composition
anchored_kinds:
- fragment
commit: new-entries
entry_kinds:
- fragment
- feature
hot_cap: 12
initial_status: current
judged_kinds:
- fragment
key_style: dated
lifetime: ledger
shared_anchor_kinds:
- fragment
statuses:
  current: open
  superseded: terminal
  dropped: terminal
relations:
  provides:
    to_types:
    - feature
    to_status:
    - current
  requires:
    to_types:
    - fragment
    to_status:
    - current
template: context-composition
template_version: 1
---

# Context composition

The graph of the prompts of this repository: which piece of which prompt does which job, and which pieces need or exclude each other. Read it to compose a new prompt from pieces that already work. The text of a piece stays at its anchor; an entry here describes it and links it.

A migrated fragment anchors its text file under `files/<entry-key>/`; edit that file to change the text.
