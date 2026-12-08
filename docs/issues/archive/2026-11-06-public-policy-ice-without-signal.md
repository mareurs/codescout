---
id: e6ca1ffc981b1105
kind: bug
status: wontfix
title: Public policy does not recognize a rustc ICE without a signal diagnostic
tags:
- cluster/guard-narrower-than-its-name
closed: 2026-12-08
opened: 2026-11-06
severity: low
---

# Public policy does not recognize a rustc ICE without a signal diagnostic

## Class fit

The qualified toolchain_crash predicate is named for a toolchain crash but its signature set (_TOOLCHAIN_SIGNAL) covers only process-signal diagnostics, so a rustc internal compiler error with exit 101 falls through to functional_failure. This is the [[ic-14-guard-narrower-than-its-name:IC-14]] trait: the name promises more than the implementation covers. It differs from the class's other members in being shown only by a synthetic offline fixture, with no native run exhibiting it and no causation assigned.

## Observation

Offline adapter test on 2026-11-06, with healthy complete runtime proof and exit 101, calls the committed grade_policy.classify_public on `rustc: internal compiler error: unexpected panic`. It returns valid functional_failure. The qualified toolchain_crash predicate recognizes process signal diagnostics, not this ICE text. This is a synthetic fixture, not a native repair observation.

## Scope

A future run with only that diagnostic could receive functional feedback. Current qualified policy is limited to its registered signatures. No frozen policy, control, raw record or historical verdict was changed. Extension needs a versioned policy; no efficacy conclusion follows from this fixture.

Evidence: semantic-contract-adapter-20261106/supervisor-green-attempt.log. Source: grader-validity tools/setup-ab-eval/grade_policy.py and multilang_grade.py::_TOOLCHAIN_SIGNAL. Session: codex:01a15ca9-f939-7603-acb5-01c6b02f68e2.

## Triage (2026-12-08)

The exact no-signal ICE still returned a valid functional failure in the preserved policy (`5325709b3`). The grading route belongs to the retired measurement workflow and is closed for that reason.
