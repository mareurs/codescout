---
kind: entry
status: live
title: What commits of this branch are not pushed yet, and which session made each?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- provenance
---

**Measures:** **What is unpushed right now, and whose.** The authoritative implementation of this derivation already exists in [`scripts/pre-push-foreign-session-guard.sh`](../../../../scripts/pre-push-foreign-session-guard.sh), which is merge-aware, handles untrailered commits, and reads through `%(trailers:key=…)` rather than `grep '^Session-Id:'` because some commits carry the trailer in a body line. **That guard runs only on push**, so its answer is published to the one audience that already knows it — this row exists to move the scope to the read surface (CLAUDE.md § *Observer Blindness*, position 3), not to add a second copy of a derivation that would drift

**Run:** `git log origin/experiments..experiments --format='%h\|%(trailers:key=Session-Id,valueonly)\|%s'`; pipe through `cut -c1-8 \| sort \| uniq -c` for per-session counts. `git fetch` FIRST — `origin/<branch>` is a **local** ref and answers for the last fetch, not the remote

**Know before you run it:** **Derive it at the instant you report it; never carry one forward.** Measured 2026-09-16: a session reported *"8 unpushed, all mine"* when the branch held **18 across 4 sessions, 6 of them theirs** — both the count and the scope word wrong, from a figure that had been correct roughly an hour earlier. Peers landed 12 commits in between. **The scope word is the sharper half** (`IC-24`, the *scope-word* axis): *mine* and *the branch* are different questions and 6 is the right answer to one of them. So report the unit explicitly — `N unpushed across M sessions, K mine, at <UTC>` — never a bare number. **And a peer may push your commits between your derivation and your sentence**: six such pushes happened on this checkout that day, so an unpushed figure is valid only at its instant, exactly like a peer count

**Row source:** `git log origin/<branch>..<branch> --format='%h %(trailers:key=Session-Id,valueonly)'` — **no script; the derivation IS the instrument**
