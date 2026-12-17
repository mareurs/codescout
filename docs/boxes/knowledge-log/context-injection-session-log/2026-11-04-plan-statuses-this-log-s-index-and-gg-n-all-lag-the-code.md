---
kind: entry
status: done
title: Plan statuses, this log's Index and GG-N all lag the code — unbuilt steps are indistinguishable from shipped ones
closed: 2026-12-17
created: 2026-11-04
entry_kind: friction
log:
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-19 — Plan statuses, this log's Index and GG-N all lag the code — unbuilt steps are indistinguishable from shipped ones

**Valid:** dated 2026-11-04

**Observed:** A five-stream audit of the context-injection plan family (operator rules, retrieval-engine coordination, guide ledger + section grain, subagent-principal ADR, System 1 measurement) found that no status surface in the family reports what the code holds:
- Every Layer 2a plan, both operator-rules plans and the section-grain plan read `draft` (Phase 1 operator-rules reads `active`), yet their tasks shipped; the operator-rules plans show 0 of 41 and 0 of 38 boxes ticked.
- This log's own Index marks [[knowledge-log-context-injection-session-log:F-5]], [[knowledge-log-context-injection-session-log:F-6]], [[knowledge-log-context-injection-session-log:F-11]], [[knowledge-log-context-injection-session-log:F-12]] and [[knowledge-log-context-injection-session-log:F-13]] `open`; their bodies, the ADR and archived bugs `bebe1b228d668b40` / `5201164f55ec16ff` show the work done. Only [[knowledge-log-context-injection-session-log:F-1]] is really open.
- `resume-get-guide-section-grain-phases-2-3` marks [[resume-get-guide-section-grain-phases-2-3:GG-1]] and [[resume-get-guide-section-grain-phases-2-3:GG-9]] open; `d34c398e8` shipped Phase 2 and the coordinator exists.
- The two deep-agent observation trackers still say "collecting" a month after their window closed with no review held.

**Cost:** a reader who trusts any of these fields either re-plans shipped work or misses that 2b/2c/3/4 of the retrieval spec, Phase 3 arms of the operator spec and section-grain Phase 3 were never built *and never declined*. The audit needed a file:line / test / SHA per item to tell the two apart.

**Live defect surfaced alongside:** `OP-4`'s compiled-in imperative still says "all three profiles — `~/.claude`, `~/.claude-sdd`, `~/.claude-kat`" while `PROFILE_DIRS` has four; `emit_operator_rules` delivers that text on routed config writes.

**Fix idea:** reconcile statuses in one hygiene pass; for the unbuilt-and-undeclined steps, record an explicit decision (build / park with trigger / decline) so the gap stops being invisible.

**Status:** mitigated (2026-11-04, same session) — the hygiene pass landed in `3addb3e7d` ([[knowledge-log-context-injection-session-log:F-1]]/5/6/11/12/13, GG-1/9, ten plans, two ADRs, both deep-agent trackers closed with their review), the [[operator-rules:OP-4]] defect in `a80c8eaec`, and the never-built gates 1 (post half) and 5 in `4516d674c`. The unmeasured rules were measured (`prompt-hamsa-audit-log:A-44`, `:A-45`, `:A-46`). Still open, and the operator's call rather than work: build or decline retrieval steps 2b/3/2c/4 and section-grain Phase 3, so they stop reading as pending.

**Index row:** | F-19 | 2026-11-04 | med | plan-prose | mitigated | Plan statuses, this log's Index and GG-N all lag the code — unbuilt steps are indistinguishable from shipped ones |

## Closed

The entry's own status was mitigated on 2026-11-04: the hygiene pass (commit 3addb3e7d), the OP-4 fix (a80c8eaec) and the missing gates (4516d674c) landed. The fix idea, reconcile statuses and record a decision for each unbuilt step, was carried out.
