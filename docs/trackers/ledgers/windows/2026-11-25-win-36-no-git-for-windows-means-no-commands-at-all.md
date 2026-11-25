---
kind: entry
status: mitigated
title: 'WIN-36: no Git for Windows means no commands at all'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 mitigated created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-36
**Area:** process-spawn
**Since:** 2026-08-08
**Ref:** docs/issues/2026-08-08-run-command-unusable-without-git-bash.md
**Old status:** mitigated
**Summary:** Since WIN-32 every Windows spawn goes through Git Bash, so a host without Git for Windows cannot run commands **at all** — and the only diagnostic was the OS's bare `program not found`, which names neither the requirement nor the fix. Surfaced as 22 lib failures in the wine cross job on PR #10 (run `31220855460`); the three `windows-latest` cells pass because the GitHub runner ships Git. The fix is a mitigation **on purpose**: Git Bash stays a hard requirement, because falling back to `cmd /C` would re-open exactly what WIN-32 closed — the security layer tokenizing POSIX while the shell executes something else. The resolution chain is now a pure `resolve_git_bash(env, is_file)` returning `Option`, `shell_unavailable_hint()` turns `None` into a `RecoverableError` naming Git for Windows and `CODESCOUT_BASH`, and `run_command` preflights it before any spawn. The 22 wine failures are skipped as environmental, with the un-skip protocol in the workflow comment. Second-order finding: the not-installed branch was **untestable** — real env plus a real filesystem probe — which is why it shipped unexercised; three injected-probe tests now cover it, including the System32/WSL exclusion that was previously undecidable in a test. Root-cause close = install Git for Windows in the wine image and delete the skip block

`process-spawn` · **mitigated** · 2026-08-08 · `docs/issues/archive/2026-08-08-run-command-unusable-without-git-bash.md`
Since WIN-32 every Windows spawn goes through Git Bash, and the only diagnostic was the OS's bare `program not found`. Mitigated on purpose — falling back to `cmd /C` would re-open what WIN-32 closed. Second-order finding: the not-installed branch was untestable, which is why it shipped unexercised.
