---
kind: entry
status: fixed
title: 'WIN-33: MSYS path-conversion opt-out broke native git -C paths'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-33
**Area:** process-spawn
**Since:** 2026-08-07
**Ref:** e4b86447 (experiments); docs/issues/archive/2026-08-07-msys-pathconv-optout-breaks-native-exe-paths.md
**Old status:** fixed
**Summary:** Regression introduced by WIN-32: `shell_command_configured` set `MSYS_NO_PATHCONV=1` + `MSYS2_ARG_CONV_EXCL=*`, which disable the argument rewriting that lets a **native** binary accept an MSYS-form path — so every `git -C /c/...` issued through `run_command` died with `cannot change to '/c/...': No such file or directory`. The justification given in d564c9bb (protecting `sed 's/a/b/'` and `find / -name x` from mangling) was impossible: `sed`/`find` in Git Bash are MSYS binaries, and MSYS only converts arguments crossing into a native program, so there was nothing to protect against — the cost was breaking the crossing that does happen, into `git.exe`. Now `env_remove`d rather than merely left unset, so a parent-exported value cannot change how commands resolve (same reasoning as pinning `GIT_PAGER=cat`). The regression test asserts on the **native** side of the boundary on purpose: a test driving only MSYS builtins (`ls /c/...`) passes either way, because MSYS programs resolve MSYS paths themselves and never see the conversion — that is precisely the green-check-that-cannot-fail which let this ship

`process-spawn` · **fixed** · 2026-08-07 · `e4b86447` (experiments)
A WIN-32 regression: `MSYS_NO_PATHCONV=1` disabled the rewriting that lets a *native* binary accept an MSYS path, so every `git -C /c/...` died. The justification was impossible — `sed`/`find` are MSYS binaries and never see the conversion. Its regression test asserts on the native side on purpose; a test driving only MSYS builtins passes either way, which is the green-check-that-cannot-fail that let it ship.
