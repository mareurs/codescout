---
id: '2797b8440612a9f4'
kind: bug
status: wontfix
title: Raw crash classifier misses note-prefixed and ANSI linker diagnostics
tags:
- cluster/selector-narrower-than-its-population
closed: 2026-12-08
opened: 2026-11-07
severity: low
---

# Raw crash classifier misses decorated linker diagnostics

## Class fit

The raw crash classifier is a pattern selector that matches the bare collect2 linker-fatal text but not the same message behind a Rust note prefix or ANSI colour, so it is narrower than the population of crash diagnostics it is meant to recognise and returns None, a well-formed negative. That is the [[ic-18-selector-narrower-than-its-population:IC-18]] trait. It differs from the class's other members because it is a false negative on presentation variants of one known message, and the prospective grade_policy already strips ANSI, so the demonstrated miss is limited to the raw classifier.

## Observation and reproduction

Pure independent reproduction on a2ffc1432: toolchain_crash("  = note: collect2: fatal error: ld terminated with signal 7") returns None. The same direct function returns None for ANSI-red collect2 fatal-error text. Exact inputs/outputs and unchanged source hashes are in semantic-contract-policy-review-20261107/{reproduce.py,reproductions.json}. No model or Docker call.

## Scope and containment

This observation concerns the raw crash classifier. Prospective grade_policy strips ANSI separately, so the direct ANSI miss must not be reported as a demonstrated wrapper miss. Missing-status handling may still refuse a measurement via another check; no affected historical or paid verdict is asserted. Peer owns raw classifier follow-up in isolated grader-classifier worktree; original registered sources remain frozen.

Session: codex:01a15ca9-f939-7603-acb5-01c6b02f68e2.

## Triage (2026-12-08)

The preserved policy (`5325709b3`) recognizes the note-decorated Rust crash and the public wrapper handles the ANSI-decorated case. The raw ANSI matcher still missed the diagnostic in an offline check. The grading route is retired.
