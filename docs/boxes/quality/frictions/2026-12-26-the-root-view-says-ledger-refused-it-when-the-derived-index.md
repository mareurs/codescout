---
kind: entry
status: fixed-verified
title: The root view says '<ledger> refused it' when the derived-index line is missing from .gitignore, and does not name the fix
closed: 2026-12-27
created: 2026-12-26
entry_kind: friction
log:
- '2026-12-26 inbox created codescout:dccb64c1-06b5-49a7-8584-974c28ba712f'
- '2026-12-27 inbox -> fixed-verified codescout:7ad436d6-1b19-415e-9dc8-5b34b7b0d57f'
severity: low
status_since: 2026-12-27
---

**What happens:** a hand-written ledger in a repository whose `.gitignore` does not hold the committed line `/.codescout/derived.db*`: a bare `codescout box` leaves the open entries of a gone session in scratch with the cause `residuals refused it`. The agent cannot tell what to fix. A repository with no ledger is fine: the skeleton line names the opt-in on each view.

**Seen:** 2026-12-26, end-to-end check of branch `feat/promote-ruling` (`880942d46`); the refusal is older than that branch by reading, not run on `experiments`.

**Proposal:** the automatic step passes on the cause of the refusal (the opt-in line), as the explicit `box add` does.

## Closed

Fixed in 36a072103 and 577c47ac6 (test 266e2aad8), merged into experiments at d0f26aac9 (local). A refusal shows its reason and its hint on a line of its own, once for all boxes; three are shown and the rest is counted. The same line now counts each cause (it showed the first only, so entries that waited for the time budget read as "no target for kind friction"), a missing target names the call that promotes from the box of a gone session, and a Codex session is named by its thread.

Replayed 2026-12-27 in a throwaway repository with a hand-written ledger and no committed `/.codescout/derived.db*` line, bare `codescout box`. Build 817a16f6b: `scratch: gone-2: promoted 0, left open 1 (residuals refused it)` and nothing more. Debug build with the code of 577c47ac6: the same line, then `scratch: residuals refused it: this checkout has not opted in to the derived index, [...]; commit the exact line /.codescout/derived.db* in its root .gitignore [...]`.

### Fix provenance

- **SHA:** `36a0721035829068e41b2a65d4a98287b9b7bd53`, `577c47ac6c68320a6c83de6c6df7c2db908b99c6` (`experiments`)
- **patch-id:** `4c9d51f676512206b585dbef6c1e5d38c71db36a`, `aa36a2bf63e0c0c6b87a9449cb441340d5134922`
