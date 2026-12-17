---
kind: entry
status: done
title: 'BL-59: the buddy compact banner names a peer''s session as your own'
closed: 2026-12-17
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 blocked created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 blocked -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**Old id:** BL-59
**Task:** the buddy compact banner's `from=<sid>` names another live session, reading as "your own pre-compaction transcript"
**Status:** blocked
**Status note:** **blocked** — `claude-plugins`, not this repo. Worse than [[2026-11-26-bl-58-listagents-omits-live-cross-profile-sessions-and-the:BL-58]] in kind: that one understates who else writes your files, this overstates what **you** wrote, and cannot be refuted from the inside
**Bug:** [[2026-08-30-buddy-compact-banner-names-a-peers-session-as-your-own]]
**Phase:** 2

### BL-59 — the buddy compact banner names a peer's session as your own

**Status:** blocked — `claude-plugins`, not this repo. **Valid:** dated 2026-08-30

`docs/issues/archive/2026-08-30-buddy-compact-banner-names-a-peers-session-as-your-own.md`, filed
by `codescout-3b`. The SessionStart banner's `from=<sid>` reads as "this session's own
pre-compaction transcript" and can name a **different live session**.

One rung worse than [[2026-11-26-bl-58-listagents-omits-live-cross-profile-sessions-and-the:BL-58]], and the reason is worth keeping: [[2026-11-26-bl-58-listagents-omits-live-cross-profile-sessions-and-the:BL-58]] silently understates who
else is writing your files; this silently overstates what **you yourself** wrote — and a
session cannot refute it from the inside, because "you don't remember" is the hypothesis.
It nearly converted an honest denial into a false confession. What broke it was reading
the named session's actual write history and finding it disjoint.

Second datapoint, unnoticed at the time: this session's own banner named `codescout-3b`'s
sid as its origin.

### Closed

Swept 2026-12-17. The linked bug is superseded. The claude-plugins fix 917a8152 (compact reload keeps its own session) landed, and the compact banner of a live session now shows sid equal to from.
