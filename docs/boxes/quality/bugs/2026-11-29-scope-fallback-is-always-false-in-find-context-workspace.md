---
kind: entry
status: fixed
title: scope_fallback is always false in find, context, workspace_state_at and doctor, so the key never says anything
anchors:
- src/librarian/tools/context.rs sha256:a1954237f2b4b0f2bd30d00a685001e919142b032eafdac35f19e6fd2e5fa46a
closed: 2026-12-05
created: 2026-11-29
entry_kind: bug
log:
- '2026-11-29 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-05 open -> fixed codescout:af8b5f36-00af-4fbe-a91b-9d57902ffc79'
status_since: 2026-12-05
---

## Symptom

The `scope_fallback` key in the `find`, `context`, `workspace_state_at` and `doctor` responses can never be true. Since E7e-1b every read refuses with no current project before `resolve_scope`, and E7e-5 deleted the last old-path arm that set it. An agent pays tokens for a key that carries no information (IRON LAW 4).

## Evidence

Found by E7e-5 Task 6 and its review. Sites: `src/librarian/tools/context.rs:92`, `src/librarian/tools/doctor.rs:~1774`, the `workspace_state_at` hints, `docs/manual/src/concepts/workspace-state-at.md:46`. About 30 test assertions read the key. The implementer left it because removing it changes three agent-visible responses.

## Fix

Delete the key from the four responses, the tests and the manual page in one task. No compatibility shim (D11).

## Closed

Fixed in d31b16f94: the key is gone from find, context, workspace_state_at and doctor, and resolve_scope returns the Scope alone (it no longer widens project/repo to all).

Evidence: the four call sites each call refuse_no_project first (re-read after E8-4 merged). Five negative assertions went red before the code (doctor, workspace_state_at x2, context x2) and green after. 1823 librarian::tools tests and the full gate pass.

Limits: find has no test, because its hint appeared only when the key was true and no test can express its removal. The probe script probe_librarian_scope.py still names the key; it records an old measurement and was left. No test pins what a new caller that skips refuse_no_project gets (the read's own refusal).
