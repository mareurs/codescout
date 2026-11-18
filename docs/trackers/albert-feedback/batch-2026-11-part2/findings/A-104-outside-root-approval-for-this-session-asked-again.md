# A-104 — An outside-root write approval "for this session" was asked for again later in the session

- **Kind:** friction
- **Severity:** low
- **Surface:** `create_file` / `edit_file` outside-root gate (`pending_ack`)
- **Date:** 2026-11-16
- **Build:** afac1bb72

**Did:** Wrote a new file and edited another in a folder outside the project root. Each call
returned `pending_ack` with the hint "... to write it and approve <folder> for this session";
the agent replayed each `@ack_*`. Later in the same session (after re-activating the same
project twice) wrote two more files and edited the same file in the same folder.

**Expected:** No new prompt for that folder, as the hint promised session-wide approval.

**Got:** Every one of the later calls returned a new `pending_ack` with the same "approve ... for
this session" wording, and needed its own replay (4 more acks).

**Repro:** 1/1 seen. The very next write in that folder (this file), with no activation in
between, went through without a prompt. So the approval does hold within an activation; the
likely trigger is that re-activating the same home project clears the approved set. Not yet
confirmed with a controlled test.

**Evidence:** none saved in raw/.

**Cost:** one extra round-trip per write; no wrong result.

**Known?** no open issue found in a quick search.

**Idea:** Either keep the folder approved across a same-project re-activation, or change the hint
to say how long the approval lasts (e.g. "until the next activation").
