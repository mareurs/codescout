---
kind: entry
status: done
title: '`box add` in a batched box prints the key and then a pending line, and `box list` cuts a long title with an ellipsis, so a script cannot find its entry by title'
closed: 2026-12-17
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:49e636cc-40a1-4734-b0a8-38417b41be6c'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What happened (measured 2026-11-25, moving 24 audits into the box `prompt-hamsa` of claude-plugins):** the box readme said `commit: batched`, to avoid 24 commits. `codescout box prompt-hamsa add ... --text body -` then printed two lines on stdout: the entry key, and `pending: committed at the end of the turn (codescout box flush)`. My script took the last line as the key, so the next `close` failed with `no entry matches "pending: committed at the end of the turn…"`.

**A second surprise in the same run:** `codescout box prompt-hamsa list --all` cuts a title of about 100 characters or more and ends it with `…`. A script that matched the title it had passed to `add` found no entry for the one long title (an entry whose title was 104 characters).

**What I did:** the script takes the first stdout line of `add` as the key, and compares a listed title that ends in `…` as a prefix of the full title. In a non-batched box the same line holds only the key, so a script that reads the first line works in both modes.

**Expected:** `add --json` prints one object with the key whatever the commit mode, or the key is the last line and the pending notice goes to stderr.

**Cost of the workaround:** I set `commit: batched` in the readme before the 24 adds and set `commit: new-entries` back before the one commit. `codescout box flush` afterwards dropped 24 records ("the working tree already matches"), because I had committed the files myself by exact names.

## Closed

Swept 2026-12-17. box add --json prints one object with key and pending (src/cli/boxes write.rs:844-851). Read from code, not run. Plain text still prints two lines and list clips long titles.
