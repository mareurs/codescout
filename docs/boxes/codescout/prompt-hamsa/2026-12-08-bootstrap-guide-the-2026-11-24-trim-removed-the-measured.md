---
kind: entry
status: partial
title: 'Bootstrap guide: the 2026-11-24 trim removed the measured ALWAYS-VERIFY imperative; draft restores it and drops duplicates'
closed: 2026-12-08
created: 2026-12-08
entry_kind: audit
log:
- '2026-12-08 open created codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
- '2026-12-08 open -> partial codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
status_since: 2026-12-08
---

**Symptom:** none observed in a failing run. Request: make the activation prompt smaller.

**Prompt under audit:** `src/prompts/guides/project-activation-bootstrap.md` (1667 B at 6e7a43da8).

**Read-as-stranger gap:** the "Verify at the bytes" section is an explanation, not the unconditional imperative that A-21 measured. `5917e37e` shipped the string "Do not hypothesise but ALWAYS VERIFY. Do not state what a doc, a memory, or a prior belief says the code does — open the artifact or run the command, and ALWAYS VERIFY." (arm `s1-shipped-bootstrap`, n=35, 100% verified). `6c851b0e3` (2026-11-24) replaced it with prose; only the heading keeps "ALWAYS VERIFY". The subagent form still carries the imperative.

**Decoration to cut:** the subagent-briefing section (repeats Iron Law 6 of the server instructions); the explanatory verify prose; `memory(action="list")` before reading topics.

**Contract missing:** nothing.

**Placement defects:** none seen.

**Eval status:** absent for the draft (unverified, N=0). Instrument available: prompt-engineering `scenarios/conclude-last`, which measures verification only.

**Recommended next move:** replace the verify prose with the measured string, drop the duplicates (draft 1047 B), run current vs draft on conclude-last.

**Prediction:** the draft's plausibility verified rate is not below the current guide's, and is higher. Memory reading, box search, background waiting and reconnaissance are not measured by this instrument.

**Confidence:** medium. The string is measured, its new surroundings are not.

**Outcome:**

## Closed

Shipped. Probe of 10 sessions (conclude-last t1-t5, one run per cell, sonnet): old guide verified 2/5, correct 4/5; draft verified 3/5, correct 4/5. The "not below" half of the prediction held at this n; the "higher" half is not shown (one run apart). Plausibility verification was 0/3 and 1/3, far under the August 100% of the same sentence. Memory reading, box search, background waiting and reconnaissance were not measured.
