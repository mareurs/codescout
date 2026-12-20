---
lifetime: scratch
singleton: true
summary: session notes, outside git; removed 14+ days after its last change, once the session stops
version: 1
entry_kinds:
- note
- todo
- question
- ruling
- plan
- friction
- residual
statuses:
  open: open
  done: terminal
  dropped: terminal
  promoted: terminal
initial_status: open
key_style: dated
---

# Scratch: session {title}

Notes of one agent session, outside git. Nothing here is committed. While the session runs, the box stays. Otherwise the `codescout box` of another session removes it 14 days after its newest file changed and names each open entry in `expired.log` (a box with only closed entries stays unlisted until then and is removed with nothing added to `expired.log`); an empty box, or a box with only open `plan` entries, goes 1 hour after its newest change, a plan-only box with no line. A Codex session never counts as running, so its box expires this way while the thread runs too, but its plan-only box goes 14 days after its newest change.

- `note`: a fact or a measurement you need later in this session.
- `todo`: work you will do or hand over.
- `question`: something to settle; close it with the answer, or `promote` files it in the root ledger `runtime/runtime` for whoever must answer.
- `ruling`: a decision. Promote it before the session ends, or it is lost: `codescout box scratch promote <entry> --to <box>/<collection>`.
- `plan`: the steps of this session; close `done` or `dropped`; a plan left open is not shown to later sessions.
- `friction`: a call cost you a turn or a codescout surface misled you; `promote` files it in `frictions`.
- `residual`: work you leave undone; `promote` files it in `residuals`.

A `friction`, `residual` or `question` open when the session is gone is promoted by the next `codescout box` in the main checkout, an hour after the last write, where the repository has its target (`frictions`, `residuals`, the root ledger).
