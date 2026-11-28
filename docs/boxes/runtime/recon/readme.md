---
kind: collection
title: Reconnaissance log
lifetime: stream
commit: new-entries
entry_kinds:
- friction
- win
- residual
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
template: worklog
---

# Reconnaissance log

The log of one work stream. It ends: when every entry is terminal, the stream is archived whole.

## Entry template

**What happened:** <one or two lines>

**What I did:** <the recovery, or the way of working>

**Worth keeping:** <the lesson in one line, or "nothing">
