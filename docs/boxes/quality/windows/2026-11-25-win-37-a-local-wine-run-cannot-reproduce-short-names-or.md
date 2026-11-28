---
kind: entry
status: mitigated
title: 'WIN-37: a local wine run cannot reproduce short names or mandatory locks'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 mitigated created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-37
**Area:** test-portability
**Since:** 2026-11-02
**Ref:** docs/issues/2026-11-01-the-windows-lib-tests-fail-in-299-places-once-they-compile-the-read-door-refuses-the-runners-tempdir-and-most-of-the-rest-is-unclassified.md
**Old status:** mitigated
**Summary:** A local wine run cannot reproduce two Windows behaviours the tests depend on, so a green local run says nothing about them. (1) 8.3 short names: wine does not expand `RUNNER~1`-style names the way Windows does (`GetLongPathNameW` and `canonicalize` both leave them), so every failure that comes from a short-named temp directory reproduces only on a real runner; a hand-made short `TMP` made 255 lib tests fail for the setup alone. (2) Byte-range locks are permissive under wine and mandatory on Windows. Mitigation: `scripts/wine-env.sh` builds a pinned wine profile with PortableGit (bash, git) and a full CPython, which reproduced the four `attribution` failures (cause: `normalize` returned `src\held.rs`, git prints `src/held.rs`). The profile narrows the gap to the CI wine lane; it does not close it. Root-cause close = a Windows VM or runner for the short-name family. Recipe and counterfactual: `bug-fix-session-log` [[bug-fix-session-log:W-156]]

`test-portability` · **mitigated** · 2026-11-02 · `docs/issues/archive/2026-11-01-the-windows-lib-tests-fail-in-299-places-once-they-compile-the-read-door-refuses-the-runners-tempdir-and-most-of-the-rest-is-unclassified.md`
Wine does not expand an 8.3 short name such as `RUNNER~1`, and its byte-range locks are permissive where Windows makes them mandatory, so a green local run says nothing about either. `scripts/wine-env.sh` gives the local loop the lane's own tools (bash, git, a full CPython) from pinned, checksummed downloads and narrows the gap to the CI wine lane; the short-name family still reproduces only on a real runner. Recipe, limits and counterfactual: `bug-fix-session-log` [[bug-fix-session-log:W-156]].
