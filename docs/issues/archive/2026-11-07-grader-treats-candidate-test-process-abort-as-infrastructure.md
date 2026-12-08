---
id: '03ce327f7fb3173b'
kind: bug
status: wontfix
title: Grader treats candidate test-process abort as infrastructure
tags:
- cluster/unclassified
closed: 2026-12-08
opened: 2026-11-07
severity: low-medium
---

# Candidate test-process abort is classified as infrastructure

## Class fit

Unclassified classifier-provenance defect. The fatal-process regex recognizes any process name or an unqualified shell signal line, then callers treat that textual match as infrastructure evidence. A candidate-owned test process can produce the same text, so the diagnostic does not establish a toolchain fault.

## Observation

Independently reproduced on frozen source a2ffc143266c5e828afd7d8ef2ceb665318df49f / policy867c680924cb75575bec7ccd7068b8dfd7fd5889. toolchain_crash returns a match for a Cargo process-did-not-exit line naming /testbed/target/debug/deps/nu_command-1a2b with SIGABRT, and for bare Segmentation fault (core dumped). The actual classify_public returns measurement_invalid for the candidate-process line; adjudicate_private does so even with all synthetic selected statuses passing. These are synthetic counterexamples, not an observed paid candidate failure.

## Evidence

/home/marius/.cache/codescout-resident/codescout/semantic-contract-policy-review-20261107/reproduce.py and reproductions.json preserve executable cases, raw results and unchanged source hashes. No model or Docker call; runtime evidence is explicitly a test fixture. Peer independently reproduced the direct classifier case and owns a follow-up on fix/grader-classifier-20261107 in a different worktree.

## Containment and ownership

Keep original grader-validity worktree/commits and active pilot bound sources unchanged. Peer handles raw classifier/tests; Codex01a15ca9 retains policy compatibility/integration. Original partial-status rule belongs to the raw grader; a proven toolchain fault is intentionally invalid under prospective policy even when statuses exist. Candidate process versus toolchain provenance is the defect, not that declared stricter rule.

Session: codex:01a15ca9-f939-7603-acb5-01c6b02f68e2.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
