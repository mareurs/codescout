---
id: '9be2636148879f0f'
kind: bug
status: wontfix
title: External workspace preparation indexes only root while onboarding recommends member project scopes
tags:
- cluster/selector-narrower-than-its-population
- evaluation
- indexing
closed: 2026-12-08
opened: 2026-11-05
severity: low-medium
---

# BUG: External semantic preparation leaves member scopes empty

## Class fit

The preparation selector is narrower than the population the generated onboarding names: the setup runs one native index of /testbed, while the onboarding memory recommends semantic_search with a member project_id (nu-json). The root-store coverage check passes over its own population and says nothing about the member scopes, which is the [[ic-18-selector-narrower-than-its-population:IC-18]] trait. It differs from the class's other members because the empty result was not silent: the native hint says only testbed holds chunks, and the gap sits in an experiment preparation script rather than in a tool-facing selector.

## Symptom (Effect)

On the selected Nushell immutable image, a cloned MiniLM root index passes its own eligible-code coverage check and answers an unscoped boolean-conversion query. The generated nu-json architecture memory recommends semantic_search(query="hjson parse comments unquoted strings", project_id="nu-json"). Running that exact query returns results=[], total=0, with the explicit hint that no chunks are indexed under nu-json and that only testbed holds chunks.

## Reproduction

Source-only native probe `/tmp/external-knowledge-audit-01a15ca9-20261105.py`, root `/home/marius/.cache/codescout-resident/codescout/external-knowledge-audit-20261105/nushell__nushell-18863/`. Compare `semantic-result.json`, `coverage-result.json` and `member-semantic-result.json`. No provider/model/credential access. Root cache came from the completed `external-default-index-20261105` source-only build. Authored recommendation is in `external-onboarding-once-20261105/nushell__nushell-18863/knowledge/projects/nu-json/memories/architecture.md`.

## Root cause

The setup script invokes native `codescout index --project /testbed` once per selected workspace. Generated workspace onboarding uses individual member project IDs. Root index completion and code coverage do not prove those separate scope populations exist. The native empty-result hint is useful and is not itself the defect.

## Containment

External repair admission remains false. Preserve the observed empty result; provision member retrieval scopes once from source-only data, reuse the resulting immutable cache across arms, and require a positive member-scoped query. Do not repeat LLM onboarding, modify expected tests or relabel the root-only result as full workspace readiness.

## Tests added

Negative witness: root cache returns no nu-json chunks for the exact authored query. Minimal native CLI member build, with CODESCOUT_SQLITE_DIR=/testbed/.codescout/embeddings, completed0 in25.734s, noOOM, exact owned container absent. A fresh physical clone then returns three source results under nu-json for the SAME query/id. Evidence external-member-index-probe-20261105 and external-member-positive-20261105 under the resident cache. Root/member read-path coordinate issue d3a90bec4f8f5ced is separate and preserved. Full workspace member provisioning is now running under external-workspace-index-cache-20261105 (@bgb6 Nushell,@bgb7 rust-analyzer); no claim all scopes are qualified until those commands and final member queries complete. No repeated LLM onboarding or repair calls.

## Triage (2026-12-08)

The archived workspace preparation receipts list successful builds for all registered member scopes in both selected images. A captured replay of the exact `nu-json` query returned three source results, confirming that the selected Nushell member scope was provisioned. The original root-only experiment path is retired. See [the effort-steering archive index](../../trackers/effort-steering/README.md).
