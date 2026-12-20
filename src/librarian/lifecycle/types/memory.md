---
name: memory
version: 1
verbs:
  confirm: in-force
  drop: dropped
entry_kinds:
- memory
statuses:
  new: open
  in-force: deferred
  superseded: terminal
  dropped: terminal
initial_status: new
entry_cap: 8192
anchored_kinds:
- memory
judged_kinds:
- memory
memory_kinds:
- memory
---
