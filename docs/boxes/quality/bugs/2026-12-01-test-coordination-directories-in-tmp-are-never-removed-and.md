---
kind: entry
status: mitigated
title: test coordination directories in /tmp are never removed and will exhaust the tmpfs inodes
closed: 2026-12-01
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 mitigated created codescout:8c541498-0714-4837-82e3-307dbc08b5d7'
severity: med
status_since: 2026-12-01
---

## Summary

Every test process that reaches `coordination_root()` under `cfg(test)` creates `/tmp/codescout-native-provenance-test-*` (a directory with up to 5 entries) and nothing ever removes it. `/tmp` is a tmpfs with a fixed inode cap, so at the measured rate the free inodes run out after about two to three months of uptime, and then everything that uses `/tmp` fails.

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

`scripts/gate.sh` sweeps the leaked roots once per gate run: `find /tmp -maxdepth 1 -type d -name 'codescout-native-provenance-test-*' -user <uid> -mmin +1440 -exec rm -rf`. `CODESCOUT_GATE_TEST_ROOTS_BASE` moves the base and `off` switches it off. The sweep is not in the test process: nextest starts one process per test (about 11700 a run), and a read of `/tmp` at 87295 entries costs about 0.26 s, so a per-process sweep would add about 50 minutes of CPU to a run (arithmetic on a measurement, not a run). `-type d` leaves a link or a file alone, and an age bound of one day keeps the sweep away from a test run another session has now.

The leak itself is not closed: every test process still makes one root, and a run outside the gate (`cargo test`, `scripts/with-slot.sh`) leaves it until the next gate sweeps it. That is why the status is `mitigated`. A cleanup on 2026-11-18 removed 71465 directories older than a day: used inodes in `/tmp` fell from 504484 (13%) to 199363 (5%), and 15983 younger ones stayed.

## Tests added

`tests/test_python_runner.py`: `test_a_stale_test_coordination_root_left_by_a_test_process_is_swept` (an old root goes; a young root, an unrelated directory, an old link whose target keeps its file, and an old plain file with the name stay) and `test_the_sweep_of_test_coordination_roots_can_be_switched_off`. The first was red before the change. Mutations killed: dropping `-type d` (the link is removed) and an age bound of 0 (the young root is removed). The `-user` clause has no test: a test would need a second user.

## Workarounds

Remove `/tmp/codescout-native-provenance-test-*` older than a day when no test is running, or reboot (tmpfs); the gate now does the first.

## Resume

To close the leak, not only bound it, a test process would have to own and remove its root, which nextest's kill on timeout and the absence of a drop for statics prevent; or the root would have to move under a directory the gate removes (`TMPDIR`), which bug 014d191263c78130 shows can leave directories in a checkout when `TMPDIR` is inside a workspace. Neither is planned.

**Update 2026-12-21 (`555aa30d6`, still mitigated, leak not closed):** the root now goes under `std::env::temp_dir()`, not `/tmp`. On a machine whose git-ignored `.cargo/config.local.toml` names a TMPDIR, `scripts/with-slot.sh` and `scripts/gate.sh` export it, and the gate's sweep base becomes that folder (`CODESCOUT_GATE_TEST_ROOTS_BASE` defaults to `TEST_TMP_BASE`, else `/tmp`). Seen: the targeted run `scripts/with-slot.sh cargo test --no-default-features --lib native_provenance_fence` of 2026-12-21 12:02 left two empty roots `codescout-native-provenance-test-153814-…-ThreadId(14|15)` in `~/.cache/codescout-test-tmp`. They cost disk inodes there, not tmpfs RAM. Two consequences: roots made in `/tmp` before `555aa30d6` (1642 under a day old on 2026-12-21) are no longer swept by the gate on such a machine and need a manual sweep; and a run with TMPDIR inside a workspace (bug 014d191263c78130) would now leave roots in that workspace.

## Fix provenance

- **SHA:** `ec6b6e889` (`experiments`)
- **patch-id:** `c5227b02b0db`

## References

- `src/tools/native_provenance_fence.rs`
- `docs/issues/archive/2026-11-17-formatter-tests-fail-on-a-reused-pid-because-the-test-coordination-directory-is-named-by-pid-alone.md` (the fix of that bug made the directory name unique per process)
- `.superpowers/sdd/2026-11-17-python-script-runner/task-5-report.md`, sections "Round 2 (flake)" and "Round 3"
