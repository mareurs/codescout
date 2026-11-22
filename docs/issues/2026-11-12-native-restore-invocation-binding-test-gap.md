---
id: b88e9b4afca062dc
kind: bug
status: mitigated
title: Native restore invocation receipt binding guard lacks a consuming regression test
tags:
- cluster/unclassified
- effort-steering
closed: 2026-11-12
no_fix_commit: WIP consuming tests added; production guard unchanged. No commit or publication.
opened: 2026-11-12
owner: marius
severity: medium
unverified: Tests uncommitted in research worktree. Full661/68skips and focused72tests plus2actual guard mutants pass; no production guard change or publication.
---

## Observed

Reviewer applied U04 removing both standalone invocation.json digest and parsed-content equality checks from NativeCampaignBackend.restore_closed. All70 targeted tests passed. A concrete consumer probe changed invocation_id in the first invocation.json while preserving the closed attempt and decision. Pristine code rejects closed native invocation receipt changed; mutant restores all16 and enters closed_only mode.

## Impact

Production guards are correct. Existing tests do not protect the two checks against removal. No paid outcome or original frozen candidate changed. Mutations and probes were applied only in reviewer scratch.

## Evidence and next action

Observed4 mutants:3 killed,1 survived,0 inconclusive. Evidence: /tmp/native-feedback-resume-review-fbu7mdfe/U04.diff, U04.log, mutation-results.json and restore-probe-results.json. Add a concrete standalone receipt-tamper regression after the active qualification source bindings have closed. Reapply U04 and observe failure, then rerun the target suite and preserve the evidence.

## Verification — 2026-11-12

After the observed U04 survivor, two tests were added at the concrete native restore consumer: changed standalone invocation identity, and changed bytes with equal parsed JSON. Root11resume tests pass. Independent fresh72-test baseline passes; exact original U04 is killed with2failures, and SHA-only U05 is killed with1failure. Zero survivors/inconclusive in this replay. Production native_campaign.py guard bytes are unchanged. Evidence /tmp/native-resume-guard-replay-mlathqi3/review-report.json and mutation-results.json. No actual actor/private/provider launch. The first new-test run exposed a mistaken postfailure assertion on a constructor-absent authorization attribute; the corrected assertions check registrationNone/invocations{}, and the failed log is retained.

## Class fit

Unclassified regression-coverage gap in an existing production integrity guard: correct receipt binding can be deleted while current tests remain green. This differs from an actual missing guard or a private grading failure.
