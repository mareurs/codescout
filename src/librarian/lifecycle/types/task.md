---
name: task
version: 1
verbs:
  take: taken
  block: blocked
  done: done
  drop: dropped
entry_kinds:
- task
- residual
- todo
statuses:
  open: open
  taken: open
  blocked: blocked
  done: terminal
  dropped: terminal
  superseded: terminal
initial_status: open
---
