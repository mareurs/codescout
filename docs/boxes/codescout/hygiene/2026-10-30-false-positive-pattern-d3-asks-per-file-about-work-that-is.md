---
kind: entry
status: done
title: 'False-positive pattern: D3 asks per file about work that is live per stream, and four rejects in a row stopped it'
closed: 2026-12-25
created: 2026-10-30
entry_kind: meta
log:
- '2026-12-25 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

## HY-30 — False-positive pattern: D3 asks per file about work that is live per stream, and four rejects in a row stopped it

**Valid:** dated 2026-10-30

**Observed:** the 2026-10-30 sweep presented D3 findings one by one. Findings 1 to 7 split five approvals (the SHA-reconciliation queue, the discovery eval, the 2026-08-28 handoff, the code-dupes backlog, the external agent-behavior analysis) and two rejects (the 2026-08-15 tool-usage investigation and the 2026-08-16 gate-firing audit, both "still live"). Findings 8 to 11, the four `fable-tuning-*` files asked as one question, were all rejected ("the Fable tuning work stream is still live"). Four rejects in a row is past the skill's three-in-a-row stop. The remaining 12 findings (`claim-decay`, `artifact-augmentation-followups`, `archive-cadence-policy-2026-11-24`, `gate-contract-consolidation-2026-11-24`, `index-scope-default-ignores`, five `resume-*` queues, `resume-queue-index`, `tracker-management-redesign-2026-11-24`) deferred unasked.

**Verdict:** a `false-positive-pattern`. D3 fires per file, but liveness belongs to a work stream. Four files of one stream give one answer. Convention surfaces (`archive-cadence-policy-2026-11-24`, rejected in the 2026-08-16 sweep as well) and the resume queues, which exist to hold remaining work, fire the same way.

**Proposal:** group D3 findings by stream before asking. A stream is a shared `topic:` or a shared entry prefix family (`FND-N`, `FT-N`, `SM-N`). The sweep asks once per stream. Add the [[codescout-hygiene:HY-29]] clock fix, because the files that fired this time were stale only by their last bulk touch.

**Reject reasons:** for the TU audit, the GF audit and the Fable family the owner chose the option "Still live" (or "All four still live") and gave no longer reason. The sweep recorded that choice as the reason. For the first approval, the evidence came from the sweep, not from the owner: `docs/RELEASE.md` step 4 no longer reconciles SHAs, so the queue had no consumer.

**A finding is not automatically a fix.** The two rejected investigations have 13 and 15 live citers and 2 and 5 of them in code.

## Closed

idle files come on one screen, not one question per file

Evidence: ../claude-plugins/codescout-companion/skills/tracker-hygiene/SKILL.md:110
