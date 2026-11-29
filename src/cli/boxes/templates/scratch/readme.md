---
lifetime: scratch
singleton: true
summary: notes of one agent session, outside git; removed 14 days after the session ends
version: 1
entry_kinds:
- note
- todo
- question
- ruling
statuses:
  open: open
  done: terminal
  dropped: terminal
  promoted: terminal
initial_status: open
key_style: dated
---

# Scratch: session {title}

Notes of one agent session, outside git. Nothing here is committed. When the session is gone and nothing has changed here for 14 days, the box is removed, and each open entry is named in `expired.log`.

- `note`: a fact or a measurement you need later in this session.
- `todo`: work you will do or hand over.
- `question`: something to settle; close it with the answer.
- `ruling`: a decision. Promote it before the session ends, or it is lost: `codescout box scratch promote <entry> --to <box>/<collection>`.
