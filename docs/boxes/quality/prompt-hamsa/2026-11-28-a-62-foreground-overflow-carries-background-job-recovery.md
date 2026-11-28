---
kind: entry
status: held
title: 'A-62: foreground overflow carries background job recovery'
closed: 2026-11-28
created: 2026-11-28
entry_kind: audit
log:
- '2026-11-28 open created codescout:anonymous'
- '2026-11-28 open -> held codescout:anonymous'
status_since: 2026-11-28
---

**Symptom:** A completed foreground command returning an overflow handle carried the 2,119-byte no-wake section on the installed stdio server after the session opener was warm.

**Prompt under audit:** The Background jobs section in progressive-disclosure and the inline spawn hint in run_command.

**Read-as-stranger gap:** The foreground envelope has neither a background handle nor a completion record. A real spawn offers a handle read, but the inline hint does not name the completion fields in the record when there is no wake.

**Decoration to cut:** Drop the no-wake section from automatic delivery. The process-wait refusal and the server-ended wake already give the next action at the point of failure. Keep the complete recipe in the guide source.

**Contract missing:** A spawn with a completion record names state and exit_code as the fallback. A spawn whose record write failed retains the existing no-record advice.

**Placement defects:** Job recovery is attached to unrelated foreground output and deduplicated before a job may start.

**Eval status:** Preregistered paired transport check. First observed baseline is a scouting trace. No model adherence claim.

**Recommended next move:** Route no-wake recovery through the existing spawn hint and remove the foreground section declaration.

**Prediction:** In the candidate's actual stdio response, the warmed foreground overflow has zero Background jobs blocks and both existing buffer blocks, and one real background start that wrote a record names the record, state and exit_code. Ship only if the record and the handle both report exit 7 from that job. The existing rejected wait-loop response and dead-server wake should continue to identify their next action.

**Observable:** A transport trace reports (foreground recovery block count, spawn record-fallback bit, terminal checks passed). Treatment works: (0, 1, 2). Treatment missing the fallback: (0, 0, 2). Treatment absent: (1, 0, 2). A missing terminal observation is a separate failure. Check the parser using the base trace, the candidate trace, and a candidate trace with the spawn fallback removed.

**Confidence:** High on trace-observable delivery, unmeasured on model actions.

## Closed

Held on transport. In the paired stdio fixture after warming the opener, foreground text blocks went from 7,284 B to 5,165 B. The absent section was 2,119 B and both core buffer sections still arrived. The hint on actual background start went from 414 B to 497 B. The record and the handle both exposed exit 7 and the wait-loop refusal still gave the PID route. The installed companion's server-ended message named the invalid handle and job PID.

The checker separated the base (1, 0, 2), the candidate (0, 1, 2), and the candidate with its fallback hint replaced by the baseline (0, 0, 2). The two regressions failed before the fix. All 847 targeted Rust tests and the paired transport check passed on the candidate. Model adherence was outside the transport check.

Code commit 4093ceb2dc6b688427a6cd99506ec60657d23095, patch-id b7d36d576e68ae0af59effa4d5187bf3f8725805. Integration and installation are pending.
