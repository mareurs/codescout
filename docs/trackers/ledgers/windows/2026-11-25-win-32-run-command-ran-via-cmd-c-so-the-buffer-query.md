---
kind: entry
status: fixed
title: 'WIN-32: run_command ran via cmd /C, so the buffer-query workflow was unrunnable'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-32
**Area:** process-spawn
**Since:** 2026-08-07
**Ref:** b142a514 (experiments)
**Old status:** fixed
**Summary:** run_command ran via `cmd /C`, so codescout's own documented buffer-query workflow (`grep`/`tail` on `@cmd_*` refs, Iron Law 3) was unrunnable on Windows. Now Git Bash `bash -c`: resolver skips %SystemRoot%\System32 (that `bash.exe` is the WSL launcher, which would silently move every command onto /mnt/c — measured 25-170x slower); one POSIX tokenizer so the security layer parses what the shell executes; `shell_path_str` forward-slashes interpolated paths at all 3 sites (`\` is a bash escape) — unquoted, since `is_buffer_only` matches on those strings and quoting would reclassify buffer-only commands past the dangerous-command gate; kill-on-close Job Object reaps the tree on cancel (`kill_on_drop` killed only the shell, and the regression test was vacuous under cmd because `sleep` did not exist). Also fixes `inject_tee`'s SF-4 allowlist rejecting `:`/`\`, which had made tee injection unreachable on Windows. NB: the 3 test targets that fail to launch with `Access is denied (os error 5)` during this work were **misattributed here** to WIN-18 quarantine; they are the **CyberArk EPM** application-control vector (see WIN-35). Distinct mechanism, distinct symptom: WIN-18 *deletes* a freshly written unsigned PE, CyberArk *denies execution* and leaves the file intact — `os error 5` on launch means the file is still there. Confirmed identical at HEAD by stash-and-compare, so still not caused by this change

`process-spawn` · **fixed** · 2026-08-07 · `b142a514` (experiments)
Iron Law 3's own `grep`/`tail` on `@cmd_*` refs could not run on Windows. Now Git Bash `bash -c`, with the System32 `bash.exe` skipped (that is the WSL launcher, 25-170x slower via `/mnt/c`), one POSIX tokenizer so the security layer parses what the shell executes, and a kill-on-close Job Object.
