---
kind: entry
status: open
title: The commit guard calls a file created by box add unowned, and a pathspec-from-file stage does not claim it
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:166477e8-bb8f-48f9-9305-fb2060dc9977'
status_since: 2026-11-25
---

**What happened:** I filed 10 entries and 2 attachments with `codescout box ... add`, which prints "not committed: the box's readme does not say commit: new-entries". I staged them with `git add --pathspec-from-file=<names>` and committed with `git commit --pathspec-from-file`. The guard refused twice with "it captures content another session wrote" and listed all 12 paths as "theirs". Every entry carries `created codescout:<my session id>` in its own `log:`. An ack with `-` was refused: "`-` is not a session ... an ack has to name a real sid".

**Cause (from the refusal text):** the rows were owned by `-`, because the write that made them was "not a recognised staging command, or carried no session id". Staging again with a plain `git add -- <paths>` made them mine, and the third commit passed. The skill `migrating-trackers` (Step 8) prescribes `git add --pathspec-from-file`, the form that did not claim them.

**Cost:** 6 calls, one notice to every session of the repository, and an unneeded `git reset` of the shared index (it held only my 12 paths).

**Wanted:** the refusal should tell the agent the cheap fix first (stage the paths with `git add -- <paths>`). Better: `box add` should stage the file it creates, under the session id, or commit it when the box says so. The skill should use the form that the recorder recognises.
