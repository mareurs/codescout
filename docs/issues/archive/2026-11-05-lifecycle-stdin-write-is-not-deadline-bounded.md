---
id: '2a758a6f17667628'
kind: bug
status: fixed
title: Lifecycle stdin write can exceed the session deadline before reading events
tags:
- cluster/unclassified
closed: 2026-11-05
opened: 2026-11-05
owner: marius
related:
- bf167b83c0166a24
- '7e757ef79f426f29'
severity: high
---

# BUG: Lifecycle stdin write is not deadline bounded

## Summary

The synchronous send function can block before the controller reaches its deadline checks when a client stops reading stdin and a prompt exceeds pipe capacity.

## Class fit

Unclassified pending taxonomy reconciliation: the overall deadline is checked in the read loop but not at a blocking write boundary. Unlike the inherited-stdout bug, the leader remains alive and the controller cannot yet reach cleanup.

## Symptom (Effect)

A 0.15-second timeout took 2.029961430002004 seconds to return when the client slept two seconds without reading stdin. A permanently nonreading live client can block indefinitely.

## Reproduction

Run `python3 -B /tmp/lifecycle-review-20261105/extra_probes.py`; inspect its nonreading_client_large_prompt result. A client executes `import time; time.sleep(2)`. run_session receives a one-million-character prompt and timeout_s=0.15. It returns only after client exit, with BrokenPipeError rather than timely deadline expiry.

## Environment

2026-11-05; private copy of uncommitted research worktree tools/agent_lifecycle/session.py, base 083d95a8b28e55fc3ad5a11caf7cc9b40969bd60. Offline Python subprocesses only.

## Root cause

session.py send lines 90-93 calls buffered write and flush directly. Initial send at line 103 and continuation send at lines 146-148 have no write deadline or concurrent watchdog.

## Evidence

/tmp/lifecycle-review-20261105/extra_probes.py and extra_probes.json. Observed elapsed 2.029961430002004 seconds with configured timeout 0.15 seconds.

## Hypotheses tried

Bounded two-second client prevents an indefinite probe; a 1 MB prompt reliably exceeds pipe capacity.

## Fix

Use nonblocking os.write with select and the same monotonic deadline for initial and continuation messages. Research commit f89af31e371268944b4e5e920f27a591bfe7bf75 on research/fixed-acceptance-population-20261101; stable patch-id b6635eb237a411a4bc62a3184794683a694a15a2. Full worktree gate exited0 (all five lanes0), lifecycle18/18 and native offline controls3/3. Not integrated into experiments or the legacy paid launcher.

## Tests added

DeadlineTests.test_nonreading_stdin_does_not_block_prompt_deadline observed RED at2.026s for0.15s timeout, then GREEN with less than0.8s bound. The real child never reads stdin while a1MB prompt exceeds pipe capacity.

## Workarounds

External enclosing process timeout.

## Resume

No remaining work on this write-boundary defect. Production composition remains tracked by [[2026-11-04-hint-worker-turn-exit-masks-pending-verification]]; keep this unarchived until verification on experiments.

## References

Plan [[2026-11-05-agent-background-continuation]]; issues [[2026-11-04-hint-worker-turn-exit-masks-pending-verification]] and [[2026-11-05-lifecycle-dead-client-inherited-stdout-blocks-deadline]].


## Fix provenance

- **SHA:** `f89af31e371268944b4e5e920f27a591bfe7bf75` (`research/fixed-acceptance-population-20261101`, unmerged)
- **patch-id:** `b6635eb237a411a4bc62a3184794683a694a15a2`

Verified in the research worktree. Do not archive as an experiments fix until integrated and verified there.
