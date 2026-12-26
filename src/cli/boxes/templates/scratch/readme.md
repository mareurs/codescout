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

Notes of one agent session, outside git. Nothing here is committed. While the session runs, the box stays. Otherwise the `codescout box` of another session removes it 14 days after its newest file changed and names each open entry in `expired.log` (a box with only closed entries stays unlisted until then and is removed with nothing added to `expired.log`); a box with only open `plan` entries goes the same way, with no line; an empty box goes 1 hour after its newest change. A Codex session never counts as running, so its box expires this way while the thread runs too.

- `note`: a fact or a measurement you need later in this session.
- `todo`: work you will do or hand over.
- `question`: something to settle; close it with the answer, or `promote` files it in the root ledger `runtime/runtime` for whoever must answer.
- `ruling`: a decision; close it `done` if it ends with this session; otherwise `promote`, or the next root view after the session ends, files it in the root ledger `runtime/runtime` as an open decision.
- `plan`: the steps of this session; close `done` or `dropped`; a plan left open is not shown to later sessions.
- `friction`: a call cost you a turn or a codescout surface misled you; `promote` files it in `frictions`.
- `residual`: work you leave undone; `promote` files it in `residuals`.

A `friction`, `residual`, `question` or `ruling` open when the session is gone is promoted by the next `codescout box` in the main checkout, an hour after the last write, where the repository has its target (`frictions`, `residuals`, the root ledger). A target that commits its entries at once must be in git first: until then the entry stays open and that view prints the commit command.
