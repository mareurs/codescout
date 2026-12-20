---
kind: entry
status: superseded
title: Sharing one OAuth credential across Claude Code profiles broke three of them mid-pilot
closed: 2026-12-20
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-20 open -> superseded codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
severity: med
status_since: 2026-12-20
---

## F-11 — Sharing one OAuth credential across Claude Code profiles broke three of them mid-pilot

**Valid:** invariant

**Observed:** 2026-08-25, six runs into the first Task 5 pilot. `hidden-native` returned
`is_error: true`, `terminal_reason: api_error`, `duration_api_ms: 0`, zero tokens, zero
tools, `$0`, carrying *"Failed to authenticate: OAuth session expired and could not be
refreshed"*.

**Expected:** two eval profiles cloned from an existing working profile, each symlinking
`.credentials.json` to a shared source, would both authenticate.

**Got:** the first profile to run authenticated; every other holder of that credential —
including the shared source itself — could not.

**Mechanism, established at the bytes.** An OAuth **refresh rotates the refresh token**, and
Claude Code writes the new credential by **replacing the symlink with a regular file inside
that profile**. So the rotation is captured by whichever profile refreshed first, and every
other holder is left with a consumed token. Confirmed by `expiresAt`: the profile that ran
first held a token valid for eight more hours; the shared source and the second profile both
sat at epoch 0. Confirmed again in the other direction later — when the shared token was
still valid, no refresh occurred, the symlinks **survived**, and both profiles worked.

**Severity:** high — it broke `~/.claude-kat`, a profile in daily use, and it did so
silently. Nothing announced the rotation; the next user of that profile simply could not
authenticate.

**Repair:** the freshly-refreshed credential was written back into the shared source, and
both affected profiles verified authenticating afterwards. Expired state kept at
a backup file in `/tmp` (gone) that held the expired credential of the `claude-kat` profile.

**Workaround, now automated.** `scenarios/hidden-info/run_pilot.sh` gained a `sync_creds`
guard that runs after every arm: if a profile's credential materialised into a regular file,
it validates the new token, pushes it back to the shared source, and restores the symlink.
That is the manual repair above, made idempotent, so a rotation can never be stranded.

**The real lesson is not about credentials.** Two claims were made too early during the
diagnosis, and both were corrected the same session:

1. *"Your live profiles are fine"* — asserted after reading a streamed `init` envelope with
   a full tool list, without checking the terminal `result` object. One of the three was
   broken at that moment. **A streamed envelope proves the CLI started, never that it
   succeeded.**
2. The first probe loop reported all three live profiles *"unparseable"* because it assumed
   one JSON object where `--output-format json` had emitted a stream. Two of the three were
   healthy. **A parser failure is not a subject failure** — and reporting it as one nearly
   raised a false alarm about working infrastructure.

Both are the [[W-10]] class: a real signal, read as evidence about the wrong subject.

**Status:** mitigated — the mechanism is understood, the damage is repaired and verified,
and the guard prevents recurrence in this harness. Not `fixed`, because nothing prevents the
next person from symlinking a credential into a new profile; the structural fix is a
separate credential per profile, or an API key.

**Rests on:** [[reconnaissance-patterns-archived-entries:R-30]] in `.superpowers/sdd/2026-08-23-hidden-information-eval/progress.md`.

**Index row:** | F-11 | Sharing one OAuth credential across Claude Code profiles broke three of them mid-pilot | mitigated |

## Now

Re-checked 2026-12-17: `scenarios/hidden-info/run_pilot.sh` now carries a hardened credential section (a hardcoded shared `.credentials.json` stood there until 2026-08-31; comments at lines 38-79 describe the symlink behaviour of Claude Code). The structural fix named here, one credential per profile or an API key, is not recorded as done, so the status stays mitigated.

**Promoted from:** [[2026-08-25-sharing-one-oauth-credential-across-claude-code-profiles]]

## Closed

Moved on 2026-12-20 to the prompt-engineering repository, where the code it describes lives (the credential-sharing guard of scenarios/hidden-info/run_pilot.sh). Its quality/bugs box there holds the entry with the same text, severity and status notes, and from now on it is the entry to read and to update. This is not a defect of codescout code, so nothing is left to do here. The entry was promoted into this box on 2026-12-17 from a work-stream log of the prompt-surface measurement, which keeps its history.
