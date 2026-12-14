---
kind: entry
status: in-force
title: 'Wine Windows test suite: MSYS2 bash.exe under Wine (instead of Git for Windows), 2026-11-08'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

Git for Windows could not be downloaded while `github.com:443` stalled in the TLS handshake (TCP connected, no ServerHello;
`--curves X25519` changed nothing; `api.github.com` the same; `git-scm.com` answered but links to `github.com`). That was a
GitHub incident ("Increase in timeouts for some unauthenticated users", 10:36Z to 11:56Z), not a fault of this machine, and
GitHub answered again at 13:57 EET. `repo.msys2.org` answered throughout, so MSYS2 was used meanwhile. Do not assume the
block is permanent: retry the PortableGit download first, and treat MSYS2 as the fallback.

- Installed: `msys2-base-x86_64-20260927.tar.xz` from `repo.msys2.org/distrib/x86_64/`, extracted to `C:\msys64` (no
  `pacman` run to install it). The signature is good: key `5A62D0CAB6264964`, primary fingerprint
  `0EBF 782C 5D53 F7E5 FB02  A667 46BD 761F 7A49 B0EC` (Christoph Reiter), the same fingerprint that `msys2.org/docs/installer/`
  publishes. `C:\drivers` (a copy of `system32\drivers`) and `C:\fork-test.sh` were also added to the prefix.
- It is NOT a faithful shell. Measured, and the same on every run:
  - `bash.exe -c` without `--login`: builtins and `( )` subshells work, but every external program it starts fails with
    `Bad address` (rc 126), with or without `MSYS2_PATH_TYPE=inherit` and `MSYS2_ARG_CONV_EXCL='*'`.
  - `--login` fails with `Directory \drivers\etc does not exist` when the current directory is on `Z:` (any Linux path such
    as `/tmp`). Run it with the current directory INSIDE `~/.wine/drive_c`, so Wine maps it to `C:`. The first `--login`
    run does the MSYS2 first-run setup and generates the pacman keyring; it did not hang here (WineHQ bug 53574 reports
    that it can).
  - With `--login` from `C:`: `echo hi | /usr/bin/cat` prints `hi`, `uname -a` once printed `MSYS_NT-10.0-19045 ... 3.6.10 ...
    Msys`, and `$(echo hello | tr a-z A-Z)` works. But in one script `uname -a` and `ls /usr/bin | wc -l` printed nothing,
    and `x=$(echo $i | cat)` came back empty ten times. So some child programs run and some lose their output.
  - Every start prints a Cygwin warning `Couldn't compute FAST_CWD pointer`.
- Correction, same day, after Git for Windows was tested: the lost `ls /usr/bin | wc -l` output above was caused by my own
  `export PATH=/usr/bin` in the test script. Without it `ls | wc -l` works on MSYS2 too (458). Still wrong on MSYS2 with
  the default PATH: `x=$(echo $i | cat)` in a loop returns empty (sum 0), and `uname -a` prints nothing in a script.
- So: do not use this to judge a shell-dependent Windows bug. It shows only that a `bash.exe` process can exist in the
  process tree. Run as: `cd ~/.wine/drive_c && MSYS2_PATH_TYPE=inherit WINEDEBUG=-all wine 'C:\msys64\usr\bin\bash.exe' --login
  /c/<script>`, with MSYS paths (`/c/...`, `/z/...`).
- Sources: the WineHQ forum thread `viewtopic.php?t=42551` (a workaround for bug 53574, not readable with curl: 403) says to
  set `MSYS2_PATH_TYPE=inherit` and run `bash.exe --login`; Wine 11.0 and 11.2/3-staging are named as tested there.

**Part of:** [[wine-windows-test-suite-set-up-2026-11-08]]
