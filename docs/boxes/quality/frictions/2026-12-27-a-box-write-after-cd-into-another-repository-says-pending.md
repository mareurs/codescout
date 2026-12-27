---
kind: entry
status: inbox
title: 'A box write after cd into another repository says ''pending: committed at the end of the turn'', but no Stop hook of the session flushes there'
created: 2026-12-27
entry_kind: friction
log:
- '2026-12-27 inbox created codescout:dccb64c1-06b5-49a7-8584-974c28ba712f'
severity: low
status_since: 2026-12-27
---

**What happened (2026-12-26 and 27):** a session whose home is claude-plugins ran `cd <codescout checkout> && codescout box quality/frictions add …` twice. Both answers said `pending: committed at the end of the turn (codescout box flush)`. More than ten turns ended and both files were still untracked; `codescout box flush --project <root> --session <id>` committed them (`f738fb70a`).

**Cause (read):** `codescout-companion/hooks/box-flush-stop.mjs` looks at the checkouts of the repository of its input's `cwd`, which is where the session started. The fix of [[2026-12-18-a-project-box-write-says-pending-committed-at-the-end-of-the]] covers a write whose `--project` root is not the repository of the cwd; after a `cd` the two are the same, so the answer keeps the promise.

**Wanted:** the same answer as for `--project` (name the flush command) when the writing root is not the session's own repository, or the Stop hook also flushes the roots this session wrote in.
