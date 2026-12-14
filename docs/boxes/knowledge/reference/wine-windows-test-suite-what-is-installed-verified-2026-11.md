---
kind: entry
status: in-force
title: 'Wine Windows test suite: What is installed (verified 2026-11-08)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- Wine 11.21 (11.23 on 2026-12-14), default prefix `~/.wine` (win64, emulating Windows 10.0.19045; `cmd.exe`, `conhost.exe`,
  `wineconsole.exe` exist). A backup of the prefix from before Node/pyright: `~/.wine.bak-20261108` (1.9 GB);
  delete it when the prefix is known good.
- Rust target `x86_64-pc-windows-gnu` and mingw-w64 gcc.
- Windows Python 3.11.9 at `C:\Python311` with `pytest` 9.2.0. Not on the Wine PATH: use the full path.
- Windows Node 22.23.4 at `C:\node` (zip, sha256 `cbc74b5e0982c9dbb41525fd8fb5dcd32fbee237863f7829072f4639a1ce5f20`,
  checked against nodejs.org `SHASUMS256.txt`).
- pyright 1.1.413 (the version of the Windows report in bug 5d2b664a26dfaee3) at `C:\pyright\node_modules`, with
  the `.cmd` shims. Entry: `C:\pyright\node_modules\pyright\langserver.index.js`.
- Windows `codescout.exe` builds in `C:\codescout-bin\`: `codescout-base.exe` = `267d8cd01` (before any fix to
  5d2b664a26dfaee3), `codescout-head.exe` = `5cf72a154` (with the first-call settle wait `ec450d195`). Both built with
  `--no-default-features --features http` (~30 s each in a warm slot).
- Reproduction project `C:\pybig` (2169 `.py` files: the Python 3.11.9 standard library plus a package `pkg`), made by
  `tools/wine-repro/make-project.sh`. `C:\pyproj` is a small 8-file variant, too small to show the defect.
- MSYS2 base at `C:\msys64` (a partial `bash.exe`, see "MSYS2 `bash.exe` under Wine" below).
- Git for Windows 2.56.0.windows.4 (PortableGit) at `C:\PortableGit` (`bin\bash.exe`, `cmd\git.exe`), see "Git for
  Windows (PortableGit) under Wine" below. This is the shell to use, not MSYS2.
- NOT installed: `winetricks`, `wine-mono`, `wine-gecko`. On 2026-11-08 from about 12:54 EET `api.github.com` answered 504
  and `github.com` stalled in TLS: a GitHub incident, over by 13:57 EET (`~/agents/system/GITHUB_TLS_STALL_2026-11-08.md`,
  SYS-022). The user approved
  installing `winetricks` (pacman `extra`, 20260125-2) if it is needed; `sudo -n` printed no error. Not needed so far.
- Python installer provenance: `python-3.11.9-amd64.exe` from python.org, 26216840 bytes, GPG signature good, key
  `FC624643487034E5` (Steve Dower), fingerprint `7ED1 0B65 31D7 C8E1 BC29  6021 FC62 4643 4870 34E5`. Silent options:
  `/quiet InstallAllUsers=0 TargetDir=C:\Python311 PrependPath=0 Include_launcher=0 InstallLauncherAllUsers=0
  Include_doc=0 Include_test=0 Shortcuts=0 AssociateFiles=0`.

**Part of:** [[wine-windows-test-suite-set-up-2026-11-08]]
