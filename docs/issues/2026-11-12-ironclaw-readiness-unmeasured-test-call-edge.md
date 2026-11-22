---
id: df0f28eeb5eaa082
kind: bug
status: investigating
title: Ironclaw graph readiness assumes an unmeasured edge from a test function
tags:
- cluster/unclassified
- effort-steering
opened: 2026-11-12
owner: marius
severity: medium
---

# Ironclaw readiness assumes a test-function call edge

## Summary

The initial public readiness adapter registers tests/sha256_hex_matches_known_vector as a positive graph witness after reading source but before measuring that operation in the exact native project. The actual corrected-MCP probe returns zero edges. Production references do resolve across three files.

## Class fit

Unclassified source-adapter assumption: a lexical call in a test was taken as evidence that the frozen runtime's call graph would expose it. This differs from a missing tool or inactive source language; actual references and symbol lookup work.

## Evidence

/var/tmp/native-feedback-readiness-buffers-v2-01a15/nearai__ironclaw-6724/readiness/readiness-calls.json preserves zero callees for tests/sha256_hex_matches_known_vector. The source test calls sha256_hex, but this alone does not establish whether the reason is test configuration, call hierarchy support or another tool boundary. No such cause is claimed.

## Tests added

Actual public-MCP probe reproduces the assumption. No product correction has been inferred. The new source-qualified production caller opaque_state_hash in crates/ironclaw_auth/src/oauth.rs403-405 calls sha256_hex and is preregistered for a new public-only capability probe. That new graph call remains unverified.

## Resume

Keep the original zero-edge result and qualification failure. Require a measured production positive witness before full16CLI qualification. No task or private-label resampling, re-onboarding, paid actor or source-index mutation.
