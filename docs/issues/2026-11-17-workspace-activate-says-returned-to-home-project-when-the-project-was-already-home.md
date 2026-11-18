---
id: db94377b7afdaa60
kind: bug
status: fixed
title: 'BUG: workspace(activate) says "Returned to home project" when the project was already home'
owners:
- marius
tags:
- cluster/hint-composed-without-the-request
- albert-feedback
- workspace
closed: 2026-11-17
opened: 2026-11-17
severity: low
unverified: The focus-switch path (activating a workspace member by id) was not changed and was not checked for the same wording.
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

Fixed by `7eab3a15d`. See Fix.

## Fix

The cause: the MCP server already has a home project when the first `workspace(activate)` arrives, so the scenario was `ReturnToHome` whenever the target was home. `activate` (`src/tools/config/mod.rs`) now reads `switched` (whether the default root changes), which it computed already for the guide ledger, and uses a new scenario `AlreadyHome` when the root did not change: `Already the active home project; nothing changed. CWD: …`. A real return from another project still says `Returned to home project`. The hint table in `docs/manual/src/concepts/activate-project-output-optimization.md` has the new row.

## Fix provenance

- **SHA:** `7eab3a15d` (`experiments`)
- **patch-id:** `f9c0fb70b38f234191e492a3555791fbb996d24c`

The same commit fixes eight other findings of Albert's batch.

## Tests added

`activate_hint_says_already_home_when_the_root_did_not_change` in `src/tools/config/tests.rs`. It failed against the old code with exactly the hint Albert reported (measured 2026-11-17). `activate_hint_shows_returned_when_back_home` still passes.

## Verified live

2026-11-17 on server build `60382d8d6`: re-activating the active home project (a worktree) answers `Already the active home project; nothing changed. CWD: …`.

## References

- Ledger entry `2026-11-17-workspace-activate-says-returned-to-home-project-when-the` in `docs/trackers/ledgers/albert-feedback/`.
