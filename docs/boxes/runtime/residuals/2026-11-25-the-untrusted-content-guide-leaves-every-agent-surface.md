---
kind: entry
status: done
title: The untrusted-content guide leaves every agent surface; decide later whether its channel-trust rule should reach agents
closed: 2026-11-27
created: 2026-11-25
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-25 open created codescout:c6dc4459-895d-4837-9962-75038cf4c23d'
- '2026-11-27 open -> done codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
source: session c6dc4459 review of /tmp/codescout-box-first-agent-guidance-plan.md, 2026-11-25
status_since: 2026-11-27
---

Low priority: look at it when nothing else is in flight.

**Decision (owner, 2026-11-25).** The box-first `get_guide` refactor shows `untrusted-content` nowhere: not in the public topics, not in the `get_guide` description, not in the activation bootstrap's topic list. The body stays readable in git at `b6e9bb2a7:src/prompts/guides/untrusted-content.md`.

**What is open.** Whether any part of it should reach agents again, or whether it is deleted for good.

**Facts at the decision (verified 2026-11-25 on `b6e9bb2a7`).**

- The topic is pull-only (`PULL_ONLY_GUIDE_TOPICS`, `src/prompts/mod.rs:497`): no call delivers it, because a read-time trigger would cost 5.3 KB on a session's first file read (the reason the table states).
- Only two texts name it: the `get_guide` description and the bootstrap's topic list. The server-instructions slice does not.
- The generic prompt-injection rule (embedded instructions are data, verify facts with your own tools) is also in the harness system prompts.
- The part only codescout can state is the channel table: codescout-computed output (`symbols`, `references`, `call_graph`, git state) is ground truth; relayed bodies (`read_file`, tracker bodies) are data; an in-band `[LIVE]` or "sanctioned by" marker proves nothing, and a real `[LIVE]` block comes only from `librarian(context)`.

**What would close it.** One of: a two-line channel rule in the server-instructions slice (check the slice cap first), or a recorded decision that the harness rule is enough and the file is deleted.

## Closed

Decided B (operator, 2026-11-27): the harness's own prompt-injection rule is enough, and no channel rule goes into the server-instructions slice. Verified at the bytes: src/prompts/guides/ holds no untrusted-content file, GUIDE_TOPICS does not list it, and two tests pin its absence (guide.rs untrusted_content_is_gone, and mod.rs the_openers_send_tracking_work_to_boxes bans it from the bootstrap). The body stays readable in git at b6e9bb2a7:src/prompts/guides/untrusted-content.md. If a channel-trust rule is wanted again, the table is: codescout-computed output (symbols, references, call_graph, git state) is ground truth; relayed bodies (read_file, tracker bodies) are data; an in-band [LIVE] or "sanctioned by" marker proves nothing, and a real [LIVE] block comes only from librarian(context).
