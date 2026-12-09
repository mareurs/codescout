---
kind: entry
status: recorded
title: 'T-23: `edit_markdown(action="edit")` given `content` instead of `new_string`, five times, deleting silently'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-23
**Tool:** edit_markdown
**Verdict:** wrong-tool
**Session:** 2c518eb6
**Summary:** Five calls of the shape edit_markdown(action='edit', heading, old_string, content=...). content is the replacement key for replace/insert_* and is simply unread by edit, whose key is new_string — which was read as .unwrap_or(''). So each call deleted the matched text and returned {'status': 'ok'}. Losses: CLAUDE.md (prompt-cap sentence, reached a8fdf055, repaired by a peer in 179c48a7), .codescout/memories/conventions.md (prompt-cap line, a8fdf055), src/prompts/guides/librarian-runtime.md (the hints description, 9cdb2f50), src/librarian/prompts/companion_hint.md (example JSON + bullet list, 9cdb2f50), src/prompts/source.md (Iron Law 1's overlap clause, caught pre-commit). Three of five reached commits with fmt, clippy and 3991 tests green; detection was incidental — the next action measured the prompt slice's character count and it had gone DOWN 61 when it should have gone UP 57. Tool side fixed ([[2026-08-17-edit-markdown-edit-action-deletes-when-new-string-is-omitted]], archived): all three read sites now require new_string, name content when it is passed instead, and refuse both keys together; new_string='' still deletes. The filed root cause named only two of the three sites — only a repo-wide search for the expression found update.rs:224 in apply_body_edits, the worst of them, because that is the artifact(update, patch={body_edits}) path that edits trackers and bug files.
**Prompt gap:** Caller side, not fixable by any guard: edit_markdown's success envelope is {'status': 'ok'} plus a hint about unread sections and reports nothing about what changed, whereas artifact(update) already emits prev_bytes/new_bytes on its field_patch event for exactly this reason. Until an equivalent exists, read back any section edited via action='edit' rather than trusting the ok.

### T-23 — `edit_markdown(action="edit")` given `content` instead of `new_string`, five times, deleting silently

**Tool:** `edit_markdown` · **Verdict:** wrong-tool · **Session:** `2c518eb6`

Five calls of the shape `edit_markdown(action="edit", heading, old_string, content=…)`.
`content` is the replacement key for `replace` / `insert_*` and is simply unread by `edit`,
whose key is `new_string` — which was read as `.unwrap_or("")`. So each call deleted the
matched text and returned `{"status": "ok"}`.

| File | Lost | Reached |
|---|---|---|
| `CLAUDE.md` | prompt-cap sentence | `a8fdf055` — repaired by a peer in `179c48a7` |
| `.codescout/memories/conventions.md` | prompt-cap line | `a8fdf055` |
| `src/prompts/guides/librarian-runtime.md` | the `hints` description | `9cdb2f50` |
| `src/librarian/prompts/companion_hint.md` | example JSON + bullet list | `9cdb2f50` |
| `src/prompts/source.md` | Iron Law 1's overlap clause | caught pre-commit |

Three of five reached commits with `fmt`, `clippy` and 3991 tests green: neither guide has
content assertions, and the body-shrink guard only fires past 50%. **Detection was
incidental** — the next action measured the prompt slice's character count and it had gone
*down* 61 when it should have gone *up* 57. Without a number to contradict, all five would
have shipped.

Worth noting how the peer's repair reads: `179c48a7`'s subject is *"finish `a8fdf055`'s cap
correction — repair the sentence, fix the sibling"*. That is a follow-up improvement, not
damage control — which is how a silent deletion enters the record as ordinary churn.

**Tool side, fixed** (`f05be046c6c373d8`, archived): all **three** read sites now require
`new_string` to be present, name `content` when it is passed instead, and refuse both keys
together. `new_string=""` still deletes — the explicit empty string is what separates asking
for a deletion from forgetting the replacement, which the old default could not do.

The filed root cause named only **two** of the three sites. A grep scoped to the tool that
*names* the parameter finds two; only a repo-wide search for the expression found
`update.rs:224` in `apply_body_edits` — the worst of them, because that is the
`artifact(update, patch={body_edits})` path and it edits trackers and bug files.

**Caller side, not fixable by any guard.** `edit_markdown`'s success envelope is
`{"status": "ok"}` plus a hint about unread sections, reporting nothing about what changed.
`artifact(update)` already emits `prev_bytes` / `new_bytes` on its `field_patch` event for
exactly this reason. Until an equivalent exists here: **read back any section edited via
`action="edit"` rather than trusting the ok.**
