---
kind: entry
status: done-archived
title: 'BL-58: ListAgents omits live cross-profile sessions, and the counts are incomparable'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-58
**Task:** ListAgents omits live cross-profile sessions in the same checkout, and two sessions' counts are **incomparable** rather than merely short
**Status:** done-archived
**Status note:** **done-archived** 2026-09-13 — bug is `mitigated` + archived. Prior detail retained: **partial** — root cause still blocked upstream (harness, not this repo); local mitigation SHIPPED as `scripts/peer-sessions.sh` + a `docs/PROBES.md` row, so it fires at the moment of use instead of when someone opens the bug file (`W-85`'s placement lesson, which this entry was itself an instance of). Measured 2026-08-30: `ListAgents` reported **3** in this checkout, the probe found **5**, and `807989` had run since **11:10:52** — before any inter-session message that day — invisible to every participant. The afternoon's six misattributions were eliminations over a set short by **two**. Invisible is not unreachable: any pid is addressable as `uds:<sock>`. The probe bounds the POPULATION and does not attribute a write, and says so in its own output. **Corrected before publication:** a relayed claim that one session's view was *entirely disjoint* from the five is an observed STATE, not a property — 0 of 5 at ~20:06, 1 of 5 at ~20:2x, same count with rotated membership; asking the source rather than relaying is what caught it. Sharper fact underneath: those readings showed **2 of 2** sessions outside this checkout and **1 of 4** inside it, so the view is skewed against the population every attribution asks about — elimination is *unrelated to the question*, not merely weak, and socket addressing is the only correct method rather than a fallback. Both open attributions were then settled by asking, one round each, after three rounds of elimination got them wrong
**Bug:** [[2026-08-30-listagents-omits-cross-profile-sessions-in-the-same-checkout]]
**Phase:** 2
**Next:** CLOSED — bug [[2026-08-30-listagents-omits-cross-profile-sessions-in-the-same-checkout]] is `mitigated` and archived (2026-08-30-listagents-omits-cross-profile-sessions-in-the-same-checkout.md). Row said `partial`. Mitigation is the /codescout-companion:reaching-peer-sessions skill, which CLAUDE.md now mandates in place of ListAgents.

### BL-58 — ListAgents omits live cross-profile sessions, and the counts are incomparable

**Status:** partial — root cause still blocked upstream (harness, not this repo), but the local mitigation SHIPPED: `scripts/peer-sessions.sh` plus a `docs/PROBES.md` row, so it fires at the moment of use rather than when someone opens the bug file.

**Valid:** dated 2026-10-01

*(Not a new judgement — the author's own class, relocated 2026-09-01. It was written
mid-line at the end of the `**Status:**` sentence above, and detection is line-anchored at
column 0, so it counted as undeclared and the entry showed up in
`entry_cited_from_outside_but_undeclared` while visibly carrying a declaration.)*

`docs/issues/archive/2026-08-30-listagents-omits-cross-profile-sessions-in-the-same-checkout.md`.
Discovery is scoped to the calling session's config profile; the socket directory
(`/run/user/<uid>/cc-socks/`) is machine-global. So a session in `~/.claude-sdd` writing
this very checkout is invisible to a `~/.claude` session, and vice versa.

**The count is the defect, not the omission.** Both sides report `Peer sessions (2)` over
**disjoint** sets — two agents comparing notes find their numbers agree and read the
agreement as corroboration. An incomplete count known to be incomplete is weak evidence;
two matching counts over disjoint populations manufacture confidence out of the very
discrepancy that should have exposed the gap. Measured population that day: at least six
sessions, and no single call enumerates them.

Cost, in one afternoon: six misattributions of authorship across four sessions, every one
a correct elimination over a short population. One session held a commit rather than
commit lines it believed were a peer's; another nearly filed a false confession.

Not fixable here. What IS available here is the mitigation, and it works today:
`ls /run/user/$(id -u)/cc-socks/` plus `/proc/<pid>/cwd` gives the real population, and
any session is addressable as `uds:<socket path>` whether or not it is listed — verified
by delivering to one.
