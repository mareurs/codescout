---
kind: entry
status: inbox
title: box new in a fresh repository is refused until the derived-index line is committed by hand, then leaves the lock files untracked
created: 2026-11-29
entry_kind: friction
friction_kind: other
log:
- '2026-11-29 inbox created codescout:d81e4594-6bf9-4133-a41a-9db16f08af9f'
session: d81e4594-6bf9-4133-a41a-9db16f08af9f
severity: low
status_since: 2026-11-29
tool: box
---

2026-11-29, a fresh `git init` repository (`../overseer`), `codescout box new --project ../overseer <template> overseer/design`:

1. First call: `NOT DONE — this checkout has not opted in to the derived index … commit the line /.codescout/derived.db* in its root .gitignore, then repeat the call`. One refused call and a manual `.gitignore` commit.
2. The second call succeeded and added `.hidden/` to `.gitignore` by itself, so the verb can edit `.gitignore`; it did not add the derived-index line it had just required.
3. After the first entries, `git status` showed `.codescout/` untracked: `checkout.lock`, `checkout.lock.holder`, `write.lock`, `write.lock.holder`. codescout keeps them out of its own repository by hand (`.gitignore` lines 139-148).

Expected (Iron Law 6, lenient): the first box write in a fresh checkout adds the derived-index line and the lock-file lines to `.gitignore`, as it already does for `.hidden/`, and says so in one line.

Also: `codescout box frictions note` refuses `--text body -`, which every other box verb takes; the help card shows `--body` or JSON on stdin.
