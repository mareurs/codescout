---
kind: entry
status: inbox
title: a read of the root box view commits a closed session's private note into the boxes of a public repository
created: 2026-12-30
entry_kind: friction
friction_kind: other
log:
- '2026-12-30 inbox created codescout:cfebe4bd-4f2c-4e94-b0b9-7eb66970148f'
session: cfebe4bd-4f2c-4e94-b0b9-7eb66970148f
severity: low
status_since: 2026-12-30
tool: box
---

`codescout box` with no key is run to look at what is open. In the main checkout it also promotes the open friction, residual, question and ruling entries of closed sessions into the root ledger and commits them. In a repository whose remote is public, a note that a session kept outside git, because it was private, is then one push from being published.

**Seen 2026-12-30:** a subagent with a read-only brief ran `codescout box` and caused such a commit; the note described the login state of an account. It was found before any push.

**Suggested fix:** let the view only list what waits, and promote on an explicit verb; or never promote by itself in a repository with a public remote.
