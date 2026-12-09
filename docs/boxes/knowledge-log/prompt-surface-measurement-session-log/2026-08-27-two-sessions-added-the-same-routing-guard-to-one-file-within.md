---
kind: entry
status: done
title: Two sessions added the same routing guard to one file within an hour
closed: 2026-08-27
created: 2026-08-27
entry_kind: friction
status_since: 2026-08-27
archived: 2026-12-01
---

## F-40 — Two sessions added the same routing guard to one file within an hour

**Valid:** dated 2026-08-27

**Observed:** 2026-08-27, editing `prompt-engineering:scenarios/blast-radius/run_pilot.sh`
to fix the guard described in [[knowledge-log-prompt-surface-measurement-session-log:F-39]]. Grepping for `ANTHROPIC_BASE_URL` returned **two**
routing guards in the committed file — one at lines 42-66, another at 113-128.

**Got:** `git blame` + `git merge-base --is-ancestor` show `5508336a` (09:26) added the
first and `6d7c664` (an hour later, mine) added the second, above it. Same author
identity, different sessions, same shared checkout. Neither grepped the file for an
existing check before adding one. Both did the same thing — export the variable, curl
it, exit 2 — differing only in cosmetics (`localhost` vs `127.0.0.1`, base path vs
`/v1/messages`, an `LLM_PROXY_OPTIONAL` escape hatch in one).

**And both were wrong the same way**, per [[knowledge-log-prompt-surface-measurement-session-log:F-39]]: an export cannot route Claude Code
past a profile that pins the variable. So the duplication was not merely redundant —
it doubled a check that could not fail in the direction it was built to catch, and the
second copy read as independent corroboration of the first.

**Probable cause:** the shared-checkout concurrency this project runs on. Peer sessions
commit to the same working tree, so "is this already handled?" is a question about a
file that changed since my last read — exactly the seam the reconnaissance skill
covers. I scouted the *proxy's* code carefully this session and did not scout the file
I was about to add a guard to.

**Severity:** med — no wrong behaviour shipped (both guards passed), but it cost a
duplicated maintenance surface and would have cost a confusing double-failure message
the first time the proxy was genuinely down.

**Fix:** collapsed into one guard in `prompt-engineering:8ac0d63`, with a comment at
the removed site recording why there were two.

**Status:** fixed-verified — one guard remains, `bash -n` clean, 379 tests pass.

**Index row:** | F-40 | Two sessions added the same routing guard to one file within an hour, and both were wrong the same way | fixed-verified |
