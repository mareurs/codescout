---
kind: entry
status: done
title: 'BL-52: The rendezvous gate latches open'
closed: 2026-12-17
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 blocked created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 blocked -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**Old id:** BL-52
**Task:** the rendezvous gate latches open, so a hook going quiet mid-process leaves `/clear` invisible again
**Status:** blocked
**Status note:** **blocked** — sketched fix refuted (`hook_at` ages 0.6–25h, so no window discriminates); viable fix is cross-repo + a design decision; next step is measurement, not code
**Bug:** [[2026-08-19-rendezvous-gate-latches-open-when-the-hook-goes-quiet]]
**Phase:** 2

### BL-52 — The rendezvous gate latches open

**Status:** blocked — the sketched fix is refuted (`hook_at` ages span 0.6–25h, so no window discriminates); a viable fix is cross-repo and needs a design decision. Next step is measurement, not code.

**Valid:** dated 2026-08-29

`docs/issues/archive/2026-08-19-rendezvous-gate-latches-open-when-the-hook-goes-quiet.md`. A companion
hook that goes quiet mid-process leaves `/clear` invisible again. See [[2026-11-26-bl-51-a-rendezvous-slot-that-misses-its-sessionstart-stamp:BL-51]] — treat as one piece
of work.

**Blocked, not open — established on a pre-work scout 2026-08-29.** Three findings, all already
in the bug file and none of them visible from its title:

1. **The sketched fix is refuted in that form.** *"Treat the gate as open only while the last
   `hook_at` is within some window"* cannot work: measured across five healthy hook-installed
   sessions, `hook_at` ages span **0.6 h to 25.0 h**, and two of the five predate their own
   process by 7.8 h and 24.4 h through deliberate reconnect inheritance. A window would have to
   exceed ~25 h to avoid false-deactivating a healthy session, which detects nothing. Structural,
   not a tuning problem — the companion stamps only on `SessionStart`, so `hook_at` measures
   time-since-conversation-start and liveness is a different quantity.
2. **The viable fix is cross-repo and a design decision.** It needs an existing recurring hook to
   also stamp the slot, in `../claude-plugins/codescout-companion/`, at a real per-prompt write
   cost. The file names it explicitly as *"a design decision rather than a defect repair — so it
   is named here, not taken unilaterally."*
3. **The next step is measurement, not code.** Frequency has a first number — **0 of 5** stamped
   slots showed the latch-open-while-quiet state, joined against `usage.db` activity — but that is
   one ~20-minute snapshot. The file's own instruction is *re-run the join before closing*.

So the actionable item here is a longer-window frequency join, which is in-repo and cheap. Held
for the operator: it is a measurement to commission, not a defect to repair.

### Closed

Swept 2026-12-17. The bug 2026-08-19-rendezvous-gate-latches-open-when-the-hook-goes-quiet is fixed: commit 2ccea49e (2026-09-19) derives staleness at read time in is_active(), so a quiet hook expires the gate. The refuted window fix in this entry was replaced by that design.
