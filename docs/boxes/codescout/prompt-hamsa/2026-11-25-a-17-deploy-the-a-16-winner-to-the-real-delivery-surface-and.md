---
kind: entry
status: open
title: 'A-17: deploy the A-16 winner to the real delivery surface and confirm it reaches subagents'
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-17
**Date:** 2026-07-10
**Artifact:** SHIPPED: exploration-protocol v1.1 into codescout-companion/hooks/subagent-guidance.sh (SubagentStart), released as plugin 1.13.1
**Gap:** Deploy the [[2026-11-25-a-16-recon-and-protocol-arms-vs-control-known-marking-held:A-16]] winner to the real delivery surface and confirm it reaches subagents
**Move:** Feature commit 841ee93 (hook + plugin README changelog) + scripts/release.sh codescout-companion 1.13.1 (tests green, chore commit, cache rsync to .claude/.claude-sdd/.claude-kat, records repointed, sanity, pushed c113b14..a675f9f). Cut the vague nav paragraph; kept CODESCOUT RULES; added Phase 0 (memory+ledger+guide), Phase 1 routing, Phase 2 evidence discipline (recon ingredients), and a 'Ledger checked:' report contract.
**Prediction:** After the three CC instances COLD-RESTART onto 1.13.1 (resume insufficient; hooks resolve installPath at launch), a no-prepend bug-hunt subagent (a) calls memory+artifact(find,kind=bug) in Phase 0, (b) routes concept lookups via semantic_search/symbols not grep, and (c) ends its report with a 'Ledger checked: <ids|none>' line. The report-contract anti-skip lever and the paragraph cut are the two unverified elements; base arm for the ledger line is 0/9 (no prior agent emitted it unprompted). Re-eval must grade the shipped bytes, not the proxy-prepend (cap-forces-untested-wording-retest).
**Confidence:** delivery: confirmed (bytes verified in all 3 profile caches + records at 1.13.1). Efficacy: unverified pending shipped-string re-eval.

## A-17 — deploy the A-16 winner to the real delivery surface and confirm it reaches subagents

**Not run.** Gap only: take [[2026-11-25-a-16-recon-and-protocol-arms-vs-control-known-marking-held:A-16]]'s winning arm to the actual delivery surface and verify it arrives
for subagents rather than only for the main agent — which is [[2026-11-25-a-15-same-repo-subagents-never-learn-project-memories-exist:A-15]]'s mechanism restated as a
deployment question.
