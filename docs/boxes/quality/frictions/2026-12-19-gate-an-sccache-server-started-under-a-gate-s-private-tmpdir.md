---
kind: entry
status: fixed-verified
title: 'gate: an sccache server started under a gate''s private TMPDIR fails every later compile once that gate removes the directory'
closed: 2026-12-19
created: 2026-12-19
entry_kind: friction
friction_kind: other
log:
- '2026-12-19 inbox created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-19 inbox -> fixed-verified codescout:53442150-b8fe-42da-8e11-5db8672645c2'
session: 53442150-b8fe-42da-8e11-5db8672645c2
severity: low
status_since: 2026-12-19
tool: gate.sh
---

**What happened (2026-12-19):** three gate runs in a row failed with `sccache: error: Failed to create temp dir ... No such file or directory at /dev/shm/codescout-gate-tmp.C8oFif/sccache...` (clippy, lean and default lanes; the lean test lane of the second run passed 14502 tests). The sccache server (pid 3850787, started 07:29:57) had `TMPDIR=/dev/shm/codescout-gate-tmp.C8oFif`, the private test TMPDIR of an earlier, killed gate; `gate_remove_tmp` had removed that folder, and the long-lived server kept the stale value.

**Cost:** one killed gate, two gates lost to a failure that names no fix, about 25 minutes, plus reading /proc to find the server's environment.

**Workaround:** `mkdir -m 700 /dev/shm/codescout-gate-tmp.C8oFif` (the folder the server expects). Stopping the server was not done: another session's gate was running through it.

**Suggested fix:** start the sccache server with a TMPDIR that outlives the gate (for example `SCCACHE_START_SERVER` under the user's own tmp), or give the gate's cargo commands the private TMPDIR only for the test binaries (`GATE_TMP_ENV` is also set for the build), or have the gate check that the running server's TMPDIR exists and say how to fix it.


## Evidence (auto)

- row 665919 · call:box · - · 2026-12-19 05:58:14.298 · exit code 1: git commit refused: pre-commit hook refuse a pathspec commit carrying unstaged content Passed refuse an index commit carrying another session's staged paths Passed refuse a stored count, 
- row 665710 · call:box · - · 2026-12-19 05:50:30.671 · exit code 1: git commit refused: pre-commit hook refuse a pathspec commit carrying unstaged content Passed refuse an index commit carrying another session's staged paths Passed refuse a stored count, 

## Closed

Fixed in 764ea2d0a. `sccache_server_fix` (scripts/slot-pool.sh) runs before a cargo run, from gate.sh and with-slot.sh: it starts the server in the caller's own environment when none listens, and restarts one whose TMPDIR no longer exists (one line on stderr). Verified on a scratch server (own port): a cargo-style compile fails with 'Failed to create temp dir' once its TMPDIR is removed, and works after the helper ran. Case AH of tests/gate-slot.sh drives it; with the helper as a no-op 8 checks fail. Gate green. Not run: the broken case on the machine's shared server (port 4226), which was left alone. CODESCOUT_SCCACHE_PREFLIGHT=off skips the helper.
