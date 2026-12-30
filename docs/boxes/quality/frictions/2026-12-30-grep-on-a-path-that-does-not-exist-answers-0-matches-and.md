---
kind: entry
status: fixed-verified
title: grep on a path that does not exist answers "0 matches" and blames unreadable directories or file descriptors
closed: 2026-12-30
created: 2026-12-30
entry_kind: friction
friction_kind: other
log:
- '2026-12-30 inbox created codescout:cfebe4bd-4f2c-4e94-b0b9-7eb66970148f'
- '2026-12-30 inbox -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
session: cfebe4bd-4f2c-4e94-b0b9-7eb66970148f
severity: low
status_since: 2026-12-30
tool: grep
---

A misspelled `path` gives a success with 0 matches and the warning "The walk could not read 1 entry — re-run, and if it persists check for unreadable directories or file-descriptor exhaustion". Nothing says that the path is missing, so the agent runs the call again or concludes that the text is absent.

**Seen 2026-12-30:** `grep(pattern="zzzq", path="src/ledger.ts")` with no such file. `symbols` on the same path answers `path not found` and names the nearest directory.

**Suggested fix:** before the walk, refuse a missing `path` with the error and hint that `symbols` gives.

## Now

**Fixed on `experiments` (branch `grep-missing-path-and-symbols-timeout`, commits `c5eee8b4a`, `51baecbc6`), awaiting live install verification:** `grep` now validates a missing `path` pre-walk with `resolve_read_path_for`'s `path not found` error and nearest-directory / neighbour hint (telling glob-shaped missing paths to use `glob`, preserving the unreadable-directory warning on permission errors, and centrally blocking missing paths under symlinks/`..` into deny-listed directories in `validate_read_path`).

## Closed

Live-verified on installed release build 0258a2f00 (includes 51baecbc6 and c5eee8b4a): grep(path="src/does_not_exist_wave6_check", pattern="fn") returns "path not found: .../src/does_not_exist_wave6_check" with nearest-existing-directory hint ".../src" instead of "0 matches".
