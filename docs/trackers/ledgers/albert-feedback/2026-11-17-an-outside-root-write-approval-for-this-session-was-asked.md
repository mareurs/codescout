---
kind: entry
status: open
title: An outside-root write approval "for this session" was asked for again after re-activating the same project
build: afac1bb72
created: 2026-11-17
entry_kind: friction
log:
- '2026-11-17 open created codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
severity: low
status_since: 2026-11-17
surface: create_file and edit_file outside-root gate (pending_ack)
---

Source: Albert's batch `albert-feedback-2026-11-part2`, finding A-104, reported 2026-11-16.

**Did:** Wrote a new file and edited another in a folder outside the project root. Each call returned `pending_ack` with the hint "... to write it and approve <folder> for this session"; the agent replayed each `@ack_*`. Later in the same session (after re-activating the same project twice) it wrote two more files and edited the same file in the same folder.

**Expected:** No new prompt for that folder, as the hint promised session-wide approval.

**Got:** Every later call returned a new `pending_ack` with the same "approve ... for this session" wording and needed its own replay (4 more acks).

**Repro:** 1/1 seen. The very next write in that folder, with no activation in between, went through without a prompt. So the approval holds within an activation. The likely trigger is that re-activating the same home project clears the approved set. Albert did not confirm this with a controlled test.

**Evidence:** None kept.

**Cost:** One extra round-trip per write; no wrong result.

**Known?** No open issue found in a quick search. Related: `docs/issues/archive/2026-10-17-a-write-directly-in-home-has-no-working-approve-write-remedy.md`.

**Idea:** Keep the folder approved across a same-project re-activation, or change the hint to say how long the approval lasts (for example "until the next activation").
