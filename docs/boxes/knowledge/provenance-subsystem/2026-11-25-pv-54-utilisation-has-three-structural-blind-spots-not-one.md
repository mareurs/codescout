---
kind: entry
status: settled
title: 'PV-54: Utilisation has THREE structural blind spots, not one — and the chosen policy survives all of them'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-54]]
**Type:** finding
**Status:** settled
**Priority:** high
**Title:** Utilisation has THREE structural blind spots, not one — and the chosen policy survives all of them
**Detail:** Utilisation prices REFERENTIAL value: content counts as used if a codebase-specific token from it reappears later. Three kinds of value are invisible to that by construction. (1) NON-CODE CONTENT — HTML, prose, logs; [[provenance-subsystem-recovered-entries:PV-52]]. (2) VERIFICATION READS — the agent reads test output to confirm a fix worked or a build log to confirm it compiled; the content is consumed as a BOOLEAN, nothing is referenced, and the read was the entire point of the loop. (3) NEGATIVE INFORMATION — content that causes the agent to STOP: a file that turns out not to contain the bug, a search returning nothing relevant. Correct, valuable, referentially silent. IMPLICATION FOR INTERPRETATION: shell utilisation at 19-41% is understated by a meaningful margin, since verification is much of what shell output is FOR in an agent loop; same for tests and diagnostics. IMPLICATION FOR THE DECISION: none — and that is the useful part. Buffering never bets against value the metric cannot see, it only defers the cost of retrieving it; truncation would have been exposed to all three. A decision that survives an enumeration of everything its evidence cannot see is a stronger position than the 76:1 ratio ever was.
**Evidence:** [[provenance-subsystem-recovered-entries:PV-52]]; design review
**Gated on:** -
