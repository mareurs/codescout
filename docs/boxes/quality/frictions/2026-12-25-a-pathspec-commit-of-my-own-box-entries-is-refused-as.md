---
kind: entry
status: inbox
title: a pathspec commit of my own box entries is refused as another session's content (owner '-') after git add of their directory; git add by file name fixes it
created: 2026-12-25
entry_kind: friction
friction_kind: other
log:
- '2026-12-25 inbox created codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
session: f42df70a-0593-4712-9136-c96c5b3e4928
severity: low
status_since: 2026-12-25
tool: pre-commit-foreign-index
---

**What happened:** four entries written by `codescout box ... now` and `edit` in one session, then `git add -- docs/boxes/quality` in the same command. The commit of the four paths was refused twice: "it captures content another session wrote", with all four under "theirs" and the session id `-`. No other session had touched them.

**What fixed it:** `git restore --staged` of the four, `git add --` with each file name, and the same commit passed.

**Cost:** three calls. The refusal offers only `CODESCOUT_INDEX_ACK="-"`, which records a co-author that does not exist.

**Not verified:** why the owner was unknown; the directory in `git add` is the one difference seen.

**Fix wanted:** when the owner is `-`, say "no session is recorded for this content" and advise `git add -- <file>` by name first.
