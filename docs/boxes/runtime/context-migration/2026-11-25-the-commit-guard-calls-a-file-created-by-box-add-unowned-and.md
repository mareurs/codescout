---
kind: entry
status: done
title: The commit guard calls a file created by box add unowned, and a pathspec-from-file stage does not claim it
closed: 2026-12-17
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:166477e8-bb8f-48f9-9305-fb2060dc9977'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What happened:** I filed 10 entries and 2 attachments with `codescout box ... add`, which prints "not committed: the box's readme does not say commit: new-entries". I staged them with `git add --pathspec-from-file=<names>` and committed with `git commit --pathspec-from-file`. The guard refused twice with "it captures content another session wrote" and listed all 12 paths as "theirs". Every entry carries `created codescout:<my session id>` in its own `log:`. An ack with `-` was refused: "`-` is not a session ... an ack has to name a real sid".

**Cause (from the refusal text):** the rows were owned by `-`, because the write that made them was "not a recognised staging command, or carried no session id". Staging again with a plain `git add -- <paths>` made them mine, and the third commit passed. The skill `migrating-trackers` (Step 8) prescribes `git add --pathspec-from-file`, the form that did not claim them.

**Cost:** 6 calls, one notice to every session of the repository, and an unneeded `git reset` of the shared index (it held only my 12 paths).

**Wanted:** the refusal should tell the agent the cheap fix first (stage the paths with `git add -- <paths>`). Better: `box add` should stage the file it creates, under the session id, or commit it when the box says so. The skill should use the form that the recorder recognises.

## Closed

Swept 2026-12-17. The recorder reads --pathspec-from-file (c6acd5e52), and the refusal names git add -- <file> (pre-commit-foreign-index.sh:670-675). Verified by commit subject and refusal text, not by a staging run. box add still does not stage.
