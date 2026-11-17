---
status: open
opened: 2026-11-17
closed:
severity: medium
owner: marius
related: []
tags:
- cluster/shared-resource-carries-no-owner
- testing
kind: bug
---

# BUG: test coordination directories in /tmp are never removed and will exhaust the tmpfs inodes

## Summary

Every test process that reaches `coordination_root()` under `cfg(test)` creates `/tmp/codescout-native-provenance-test-*` (a directory with up to 5 entries) and nothing ever removes it. `/tmp` is a tmpfs with a fixed inode cap, so at the measured rate the free inodes run out after about two to three months of uptime, and then everything that uses `/tmp` fails.

## Class fit

The directory is a shared resource in a shared location that records no owner and no lifetime, so no later process may tell whether it is live, and nothing is entitled to remove it. This is the trait of the class (a shared resource carries no owner); it differs from the class's other members in that the harm is accumulation over time (a leak), not misattribution between live peers.

## Symptom (Effect)

Not yet failing. Measured 2026-11-17 14:22 EET, boot 2026-11-11 08:58:

```
Filesystem      Inodes  IUsed   IFree IUse% Mounted on
tmpfs          4194304 370441 3823863    9% /tmp
tmpfs rw,nosuid,nodev,size=33554432k,nr_inodes=4194304,inode64,huge=advise,usrquota
```

## Reproduction

```
find /tmp -maxdepth 1 -name 'codescout-native-provenance-test-*' | wc -l
find /tmp -path '/tmp/codescout-native-provenance-test-*' -printf '.' | wc -c
df -i /tmp
```

Any run of the lean or default test lane (or `cargo test --lib`) adds directories.

## Environment

Linux, `/tmp` on tmpfs, `nr_inodes=4194304`, uptime since 2026-11-11. Branch `feat/script-runner-20261117`, parent of the fix `1d579374b`.

## Root cause

`coordination_root()` under `cfg(test)` builds `/tmp/codescout-native-provenance-test-<pid>-<first-use ns>-<ThreadId>` and creates it (`src/tools/native_provenance_fence.rs`, the `#[cfg(test)] let root` block); no code path removes it. A process cannot remove it on exit: statics are not dropped, and nextest kills a test on timeout. Before commit `1d579374b` the name had no time component, so a pid reused after a wrap reused the directory; that bounded nothing below the inode cap either, and the fix does not make it worse.

measured 2026-11-17 14:22 EET:

- `find /tmp -maxdepth 1 -name 'codescout-native-provenance-test-*' | wc -l` gives 69533 directories (4413 in the new name format, from after the fix).
- `find /tmp -path '/tmp/codescout-native-provenance-test-*' -printf '.' | wc -c` gives 297986 entries under that pattern, about 80% of the 370441 inodes in use. A sample directory with the marker holds 5 entries (directory, `.codescout`, `unverified-shell-v1`, `native-provenance-v1.counter`, `native-provenance-v1.lock`).
- Directories by modification day since boot: 14878 (11-11), 21436 (11-12), 2786 (11-13), 5647 (11-14), 3259 (11-15), 4715 (11-16), 16812 (11-17, inflated by about 4.4k loop runs of the flake investigation and gate runs). Average over the 6.2 days up: about 11k directories and about 48k inodes per day, so the 3.82M free inodes last about 80 days of uptime at that rate; a day with many gate runs adds 100k or more inodes.

## Evidence

The `df -i` output above and the day-by-day counts (`find ... -printf '%TY-%Tm-%Td\n' | sort | uniq -c`). The inode cap is a property of this machine's tmpfs mount; a machine with a disk-backed `/tmp` has a disk-space cost instead of an inode one.

## Hypotheses tried

1. **Hypothesis:** another cleaner already removes them (systemd-tmpfiles). **Test:** 6 days of directories from 2026-11-11 are all present. **Verdict:** rejected on this machine.

## Fix

Not implemented here. Recommended: in the `cfg(test)` block, on the first call per process (inside the same `OnceLock` initialiser that reads the first-use time), sweep `/tmp/codescout-native-provenance-test-*` entries owned by the effective uid whose modification time is older than 24 hours, ignoring every error. An exit-time removal is weaker for the reasons above. The sweep must not remove a directory a live process holds a lock on; the 24-hour age bound is what keeps it away from a live test run.

## Tests added

N/A: the bug is open and has no fix yet. A test for the sweep would plant an old directory and a fresh one with an injected clock or an injected root, and assert that only the old one is removed.

## Workarounds

Remove `/tmp/codescout-native-provenance-test-*` when no test is running, or reboot (tmpfs).

## Resume

Implement the sweep in `src/tools/native_provenance_fence.rs` as described under Fix; take the sweep's root and age as parameters (test-env-isolation: no process-global state in the test). Run `cargo test --lib native_provenance_fence` and the gate.

## References

- `src/tools/native_provenance_fence.rs`
- `docs/issues/2026-11-17-formatter-tests-fail-on-a-reused-pid-because-the-test-coordination-directory-is-named-by-pid-alone.md` (the fix of that bug made the directory name unique per process)
- `.superpowers/sdd/2026-11-17-python-script-runner/task-5-report.md`, sections "Round 2 (flake)" and "Round 3"
