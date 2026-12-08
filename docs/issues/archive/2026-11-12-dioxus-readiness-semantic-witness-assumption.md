---
id: '3139969b8f87c24f'
kind: bug
status: wontfix
title: Dioxus readiness semantic canary assumes a filename absent from the measured top3
tags:
- cluster/unclassified
- effort-steering
closed: 2026-12-08
opened: 2026-11-12
owner: marius
severity: medium
---

# Dioxus semantic canary expects an unmeasured filename

## Summary

The frozen Dioxus readiness adapter expects nodes.rs in the top3 results for VNode placeholder dynamic nodes virtual DOM. The actual preserved semantic RPC returns packages/core/src/diff/node.rs and two virtual_dom.rs entries, without that witness. The earlier buffered-status failure masks this subsequent failed assertion.

## Class fit

Unclassified qualification-adapter assumption: a source-derived query was registered with a positive witness before measuring the actual retrieval result. This differs from an absent index or disabled tool surface; the semantic RPC returned real source results.

## Reproduction

Read semantic_search response in /var/tmp/native-feedback-qualified-v2-01a15/attempts/04-X/repair/native/readiness/readiness-calls.json and compare with registered_readiness.probes in the frozen final-registration.json. Query limit is3 and reports truncated:true; this proves only that the required filename is absent from these3 results, not from all retrieval results.

## Root cause

prepare_native_feedback_qualification_v1.py derives the semantic must_contain witness from the symbol probe filename, although semantic ranking is not guaranteed to return that file for the chosen query. The canary contract requires a source-grounded positive witness, not this filename identity.

## Evidence

The real query returned create_dynamic_node from diff/node.rs and VirtualDom entries from virtual_dom.rs. Its source content and relevance must be checked before any versioned canary correction. No repair actor or private outcome caused this selection.

## Tests added

None; this is a frozen configuration assumption. Preserve old registration and observed output. Validate any revised public canary through the exact native runtime before full16 qualification.

## Resume

Scout public source/result, preregister a new justified query/witness without task resampling or private-outcome tuning, and retain original failure. Do not reinterpret this as low or xhigh repair efficacy.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
