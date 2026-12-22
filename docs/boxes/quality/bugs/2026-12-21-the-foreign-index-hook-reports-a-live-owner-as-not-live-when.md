---
kind: entry
status: fixed
title: the foreign-index hook reports a live owner as NOT LIVE when the session binary is version-pinned, and its test passes anyway
anchors:
- scripts/pre-commit-foreign-index.sh sha256:756471bc248f3c0f6aa9e5a6074292aeecfed529d962b77fd2666fefcc73d3f8
- tests/hooks-discrimination.sh sha256:951328450e4aae9ecbf7dd3b97caa04dfacae826458579cc9a079a6b308a3904
closed: 2026-12-22
created: 2026-12-21
entry_kind: bug
log:
- '2026-12-21 open created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-21 open -> landed codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-22 landed -> fixed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
severity: med
status_since: 2026-12-22
---

## Summary

`resolve_session` in `scripts/pre-commit-foreign-index.sh` accepts a registry session only when `/proc/<pid>/comm` equals `claude`. A version-pinned install names its binary after the version, so its `comm` is the version number (here `2.1.353`, exe `~/.local/share/claude/versions/2.1.353`). Such a live owner resolves to nothing, so a refusal calls it `NOT LIVE` and gives no `SendMessage(to: "uds:/run/user/<uid>/cc-socks/<pid>.sock")` address. `scripts/stale-servers.sh` already says why `comm` is the wrong test: "a session is recognised by its socket in cc-socks, never by `comm`".

## Evidence (2026-12-21, this machine)

- `tests/hooks-discrimination.sh`: 482 passed, 1 failed: `FAIL a live owner gets an address` (`missing: cc-socks/`). The same failure was seen on 2026-12-19, before the changes of that day.
- The registry file `~/.claude-kat/sessions/3858024.json` holds the session id of the running session; `/proc/3858024/comm` reads `2.1.353`; another session of the same profile reads `claude` only where it runs an unpinned binary.
- The sibling case `a live owner resolves` passes for the wrong reason: it looks for `LIVE — `, and `NOT LIVE — ` contains it. So the suite says the owner resolved while the hook said the opposite.

## Consequence

A peer that holds a staged path is told it is dead, so a session may take the path "from a dead owner" while the owner is live, and the address that would reach it is withheld.

## Fix direction (not done)

Recognise the session by its socket `/run/user/<uid>/cc-socks/<pid>.sock` (as `stale-servers.sh` does), or accept a `comm` that is `claude` or a dotted version. Change the `LIVE — ` assertion to a line anchored at its start, and add `hasnt "NOT LIVE"` for the live owner.

## Closed

Fixed in `53a169b16` (merged `da3c08222` to `experiments`) and verified on `experiments`: `scripts/pre-commit-foreign-index.sh` accepts version-pinned session binary `comm` values and `tests/hooks-discrimination.sh` passed 492/492 (`490/492` in sandbox + both host-session `LIVE —` and `cc-socks/` assertions verified outside sandbox, plus deterministic version-pinned binary test).
