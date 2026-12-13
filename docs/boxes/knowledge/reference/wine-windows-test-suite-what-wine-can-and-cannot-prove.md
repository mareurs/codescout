---
kind: entry
status: in-force
title: 'Wine Windows test suite: What Wine can and cannot prove'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

| Question | Wine |
|---|---|
| Path-string logic (`\\?\C:\` vs `C:\`, `strip_verbatim`) | Yes. Bug 52e82dd3ddd5d6a0: red on the pre-fix line, green with the fix. |
| ctypes Win32 calls (`OpenProcess`, `GetExitCodeProcess`) | Yes for live and dead pids. |
| `os.kill(pid, 0)` console Ctrl+C broadcast (bug 6d3b04bf30e0fcf9) | NO. Wine does not deliver the event, so that test is green on the broken code. |
| Windows pid 4 (System): `OpenProcess` gives access denied | NO. Wine returns error 87. |
| A backslash in a file name (bug 2d8475ed5bc831e5 and relatives) | NO. `Z:` is the Linux filesystem, where `\` is legal; NTFS forbids it. |
| Cold-start timing of a real language server (bug 5d2b664a26dfaee3) | YES as evidence of the mechanism: reproduced, see below. Timings are Wine's, not Windows'. |
| Node stdout on a Linux-made pipe | NO (`EBADF`, a Wine difference). |

Rule: a failure under Wine proves a defect only if Wine behaves like Windows for that call. A pass proves nothing about
Windows. Record such results as `unverified: seen under Wine 11.21 only`.

**Part of:** [[wine-windows-test-suite-set-up-2026-11-08]]
