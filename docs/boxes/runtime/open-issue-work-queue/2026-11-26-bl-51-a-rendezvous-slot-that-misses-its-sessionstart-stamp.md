---
kind: entry
status: dropped
title: 'BL-51: A rendezvous slot that misses its SessionStart stamp can never be stamped again'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 dropped created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-51
**Task:** a rendezvous slot that misses its SessionStart stamp can never be stamped again — Phase C inactive for that server's life
**Status:** dropped
**Status note:** **dropped** — both claims refuted by their own author 90 min after filing; self-heals at next SessionStart; severity `informational`; code is JS in `claude-plugins`, not this repo
**Bug:** [[2026-08-28-rendezvous-slot-never-stamped-leaves-phase-c-inactive]]
**Phase:** 2

### BL-51 — A rendezvous slot that misses its SessionStart stamp can never be stamped again

**Status:** dropped — the bug is `wontfix`, closed 2026-08-30. Nothing was fixed because nothing was broken: the claim this entry rested on was wrong, which its own bug file says is exactly why it should not have kept an open row here.

**Valid:** dated 2026-08-29

`docs/issues/archive/2026-08-28-rendezvous-slot-never-stamped-leaves-phase-c-inactive.md`. Phase C stays
inactive for the life of that server. Sibling of [[2026-11-26-bl-52-the-rendezvous-gate-latches-open:BL-52]]; both are rendezvous lifecycle and the two
failure modes are complementary (never-entered vs never-left), so fixing one without the other
leaves the gate wrong in the opposite direction.

**Dropped 2026-08-29 on a pre-work scout, before any code was written.** Both of the file's
claims had already been refuted by its own author 90 minutes after filing: a `/mcp` reconnect
DOES inherit the predecessor stamp (a new pid's `hook_at` predated its own start by three
minutes), and the miss is not permanent — invariant 1 governs the *refresh* hook only and says
nothing about the other writer, so a later SessionStart-class event stamps it. The population
improved unaided, 3 of 8 unstamped → 1 of 6, and the survivor is `report-poc`, where the companion
is inactive and gate-closed is correct.

What remains is a frequency question with no known harm — the file's own words, *"not a defect
with a fix"* — plus one unexplained instance that served calls for ~8 hours with a null slot. The
code is JavaScript in `claude-plugins`, so it is not a codescout-repo change in any case.

**Pairing BL-51 with [[2026-11-26-bl-52-the-rendezvous-gate-latches-open:BL-52]] as one piece of work was my error, corrected by the scout.** They are
opposite polarities of one mechanism, which made them look like a single fix; neither is a fix at
all.
