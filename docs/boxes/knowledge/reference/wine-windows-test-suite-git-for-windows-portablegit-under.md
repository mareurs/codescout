---
kind: entry
status: in-force
title: 'Wine Windows test suite: Git for Windows (PortableGit) under Wine, 2026-11-08'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- Installed: `PortableGit-2.56.0.4-64-bit.7z.exe` from the release `v2.56.0.windows.4`, 60087472 bytes, sha256
  `b1f3e52216e2ed6882d1bebfd4d3fdf319bec40d2edbbf9fd26ec4fd3fce7ed1`, read from the release page's own asset list (it
  matched the value a search snippet gave) and checked with `sha256sum -c`. Extracted with `7z x` (no Wine run of the
  self-extractor): `7z x -y -o~/.wine/drive_c/PortableGit <file>`; 9616 files, 407 MB. No GPG signature was checked.
- `git.exe` (native Windows, `C:\PortableGit\cmd\git.exe`) works: `--version`, `-C <dir> status|log|config`, and
  `-c user.name=... -c user.email=... commit -m` (made commit `2850714`).
- `bash.exe` (`C:\PortableGit\bin\bash.exe`), unlike the MSYS2 one, starts external programs without `--login`, from any
  current directory. Same Cygwin warning `Couldn't compute FAST_CWD pointer` on every start. With the default PATH a test
  script gave the right answers: `$(echo hello | tr a-z A-Z)` = HELLO, `( )` subshell, ten `$(echo $i | cat)` summing to 55,
  `ls /usr/bin | wc -l` = 366, `uname -a` = `MINGW64_NT-10.0-19045 ... Msys`, `mkdir`, `git` inside bash.
- Do NOT put `export PATH=/usr/bin` in a test script: after it `ls | wc` printed nothing and `mkdir` returned 1 with no
  message. It looked like a Wine defect and was my own override.
- `/c` is the current directory's drive: with the current directory `C:\`, `pwd` printed `/c`. Use `/c/...` for files in the
  prefix, `/z/...` for Linux paths. In a bash script, a `git commit` without an identity fails with `Author identity
  unknown` (exit 128): set `-c user.name=... -c user.email=...`.
- Unexplained, not chased: in one script run (`git init`, `git add`, `git commit -q`, `git log | cat`, `git status | wc`) the
  stderr of the commands after `git add` was not shown, so the missing identity error was invisible. The same commit run
  through `bash.exe -c '...'` printed the error correctly. If a script under Wine seems to do nothing, rerun the step
  through `-c` and check the exit code before blaming the code under test.
- Not tested: `run_command` of a Windows codescout through this bash, long-running children, signals, `git` with hooks or
  `core.autocrlf` effects (`git add` warned that LF becomes CRLF).

**Part of:** [[wine-windows-test-suite-set-up-2026-11-08]]
