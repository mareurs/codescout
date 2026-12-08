---
id: a0989c96c24a1ce4
kind: bug
status: wontfix
title: Native readiness rejects a buffered workspace status without reopening its payload
tags:
- cluster/unclassified
- effort-steering
closed: 2026-12-08
opened: 2026-11-12
owner: marius
severity: medium
---

# Native readiness rejects a buffered workspace status

## Summary

The actual zero-provider qualification stops on its first Dioxus invocation before the actor starts. The MCP workspace status is a buffer envelope rather than the structured status expected by readiness.

## Class fit

Unclassified protocol-consumer defect: a valid large tool response uses progressive disclosure, while the readiness consumer treats the envelope as the final data. This differs from missing project languages or missing semantic index content.

## Symptom (Effect)

Attempt04-X reports ReadinessViolation: one structured project status required; actor_started false, zero turns and final known client cost zero. Qualification v2 stops after five attempt receipts. No claim of completed16-record qualification is justified.

## Reproduction

Preserved input: /var/tmp/native-feedback-qualified-v2-01a15/attempts/04-X/repair/native/readiness/readiness-calls.json. The workspace tools/call response's first content block is an output_id envelope for @tool_d0fbd253 with buffered_bytes14177 and summary status/testbed/index1053files19131chunks. No read_file retrieval is recorded before validation.

## Root cause

The collector never reopened a valid buffered workspace status. Root's first fix then used read_from_buffer's internal JSON metadata as the wire schema, despite MCP's format_read_file_body rendering that Value as N line(s), blank line and body. The independent reviewer reproduced both raw Dioxus/Ironclaw replies failing the first fix. Current correction issues exactly two read_file queries through the same live session and independently validates their recorded handle/selectors and bounded actual text framing before the existing root/languages checks. No raw output_id hint is executed. Full runtime validation still pending.

## Evidence

The preserved attempt.json states actor_started false and ReadinessViolation. readiness.stderr records successful workspace/references/symbol_at/call_graph/semantic_search/index RPCs; this does not by itself establish all canary or index assertions.

## Tests added

Consuming RED reproduces the original missing structured status (16tests,3fail1error). First correction wrongly modeled read_file's internal Value as the MCP reply:54targeted and656full tests passed, but actual Dioxus/Ironclaw MCP returned line-counted text and was rejected. Both failed probes remain intact. Corrected real-framing RED18tests gives3fail2error before parser change; actual-frame parser plus provenance negative cases now passes108targeted tests. Independent raw-recorded response replay/review and new actual runtime qualification remain pending.

## Resume

Reopen buffer through the same live MCP process with exact registered response validation, preserving original envelope and fetched payload. Add negative retrieval tests and rerun a newly bound qualification only after correction. Source141 remains frozen for the independent review; no paid actor launched.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
