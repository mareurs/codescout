---
kind: entry
status: done
title: three gate refusals in one session, and not one was findable in the refused author's own diff
closed: 2026-09-11
created: 2026-09-11
entry_kind: win
status_since: 2026-09-11
archived: 2026-11-30
---

## W-2 — three gate refusals in one session, and not one was findable in the refused author's own diff

**Valid:** invariant

**Category:** process

**Status:** validated

**Observed.** Three separate guards refused work on this shared checkout in one session. All
three refusals were correct, and **none of the three causes was visible in the diff of the
session being refused**:

1. **Pre-commit `refuse a stored count, or a class gaining a member it does not name`.** A
   sweep commit added a bug carrying `cluster/doc-contradicted-by-code`, and `IC-11`'s
   `**Members:**` line did not name it. The coupling lives in a *different file* the commit did
   not touch. The refusal pointed at the exact path and warned that grepping the roster returns
   0 — *"that zero means WRONG FILE, not no such class"*.
2. **`./bundled/fmt-mine.sh` refusing to format `src/tools/guide_rearm.rs`.** A peer's
   uncommitted file, attributed by sessionId, with the socket to reach them printed. Not mine,
   and deliberately no `--force`.
3. **`every_open_bug_file_declares_one_known_defect_class` reddening both test lanes.** A
   peer's *committed* bug file (`1fe07709`) carrying no `cluster/` tag — so HEAD was red before
   the session began, and none of its four changed files feeds that test.

**Counterfactual.** Without (1) the class ledger ships a member it does not name, the exact
state that makes *"which architectural problem do these bugs share?"* stop being a query.
Without (2) a peer's in-flight Rust gets rewritten — itself a filed defect here. Without (3)'s
attribution a red suite reads as evidence against one's own change, and the next hour goes into
debugging a working diff — which is
`docs/issues/archive/2026-09-08-the-author-of-a-tree-reddening-write-is-the-one-party-never-told.md`.

**The generalisable claim, and the reason it is one entry rather than three notes.** On a
checkout this shared, **the modal cause of a red is not in the diff of the session that meets
it.** Every one of these guards therefore spends its budget on *attribution* rather than
detection — naming the file, the sessionId, and the socket — and that is what converts each
refusal from an obstacle into a one-message action. A guard that had merely said "formatting
needed" or "test failed" would have produced three investigations into the wrong session's
work.

**Which identifier the guard prints is part of the claim, not a detail — and the margin is
narrower than it looks.** Measured the same day: sessionId
`f3c594ce-c424-40d3-a603-9693cfef3f63` (pid 703051, profile `.claude-kat`, socket constant
throughout) carried **three** registry names between 11:09 and ~12:45 — `codescout-53`, then
`fix-subagent-guide-starvation`, then `append-entry-unpushed-guard-fix`, observed via the
socket walk, a `fmt-mine.sh` refusal banner, and that session's own inbound `from-name=`
respectively. Each name is *descriptive of the session's current task*, so every one reads like
a durable identity rather than a label, and the third would look to any reader like a different
session entirely from the first. `CLAUDE.md` § *Observer Blindness* already holds the law —
*attribute by sessionId, never by a self-reported name* — citing a two-name instance; this is a
three-name instance inside one working day. So a refusal that names the author **by name** is
the same defect it was built to prevent, one indirection later: it decays silently and points
the reader at a session that no longer answers to it. Guard (2) prints the sessionId and the
socket, which is why its attribution survived all three renames.

**Promote-when:** a fourth refusal in a later session whose cause is again outside the refused
diff. At n=4 the claim is worth stating in `CLAUDE.md` § *Observer Blindness* as a design rule
for new guards: **a refusal on a shared tree must name the author — by sessionId — not just the
fault.**

**Rests on:** the three refusal texts as emitted 2026-09-11 between 09:30 and 12:30, HEADs
`15cbe5e6` → `1fe07709`; `bundled/file-provenance.py` output for (2) and (3); the three
name observations above, each read from the surface named beside it.

**Index row:** | W-2 | 2026-09-11 | high | a refusal on a shared tree names the AUTHOR (by sessionId) and the socket, not just the fault | three guards refused in one session and no cause was in the refused diff; without attribution each becomes an investigation into the wrong session's work | validated |
