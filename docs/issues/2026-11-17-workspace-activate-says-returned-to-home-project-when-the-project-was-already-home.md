---
id: db94377b7afdaa60
kind: bug
status: open
title: 'BUG: workspace(activate) says "Returned to home project" when the project was already home'
owners:
- marius
tags:
- cluster/hint-composed-without-the-request
- albert-feedback
- workspace
opened: 2026-11-17
severity: low
---

# BUG: workspace(activate) says "Returned to home project" when the project was already home

## Summary

The activate hint reads "Returned to home project. CWD: <project>. Run workspace(action='status') to check memory staleness." even when the call is the first activation of the session and the server had not been pointed anywhere else. "Returned" implies a move that did not happen. Reported by Albert (finding A-102, batch `albert-feedback-2026-11-part2`).

## Class fit

The hint is composed from the response shape (the target is the home root) and not from the request (what the server was pointed at before). That is the trait of this class: a next-step hint or causal explanation composed without the request.

## Symptom (Effect)

Build `325a43f86`, 2026-11-17: the first call of the session, `workspace(action="activate", path="/home/marius/work/claude/codescout")`, returned `"hint": "Returned to home project. CWD: …"`. No other project had been active.

## Reproduction

1/1 on `325a43f86`, on the first activation of the session. A later activate after a read-only visit to a fixture also returned "Returned to home project", which is correct there. Albert: 2/2 on `afac1bb72`.

## Environment

Linux, Claude Code, server build `325a43f86`.

## Root cause

Not investigated.

## Evidence

- The first activate response of this session, 2026-11-17.

## Hypotheses tried

None.

## Workarounds

None needed; the agent may run an extra `workspace(status)`.

## Resume

Distinguish "re-activated (already home)" from "returned to home from <other project>", or give no hint.

## References

- Ledger entry `2026-11-17-workspace-activate-says-returned-to-home-project-when-the` in `docs/trackers/ledgers/albert-feedback/`.
