---
kind: entry
status: current
title: Clone a warm target dir with reflink and time the first build in it
blind_spot: One run. The no-op build in the clone took 60.3 s and which units rebuilt was not recorded (no --timings), so the cost of a move is not explained. The Exclusive column of btrfs filesystem du showed 10.25 GiB for the clone right after the clone; that is unexplained, so do not read sharing from it.
created: 2026-11-22
entry_kind: recipe
log:
- '2026-11-22 current created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
needs: a btrfs mount (xfs also supports reflink; the RAM pool is ext4 and refuses it); a worktree of the commit; about 2 minutes
question: Can a new build tree start from a warm target dir of the same configuration, and what does the first build cost?
run: bash clone.sh <source-target-dir> <clone-path> [<worktree>]
status_since: 2026-11-22
verified_at: 2026-11-23, with paths fixed in the script; the filed copy takes them as arguments and has not run
---

`cp --reflink=always` copies a warm target dir in about a second and shares the bytes until a file changes. The script clones one, runs a no-op build in the clone, then a one-line edit of `src/lib.rs`, and prints `btrfs filesystem du` before and after. Run it from a worktree of the commit, with incremental on and `sccache` off (see the entry on `steps.sh`).

```
bash clone.sh <source-target-dir> <clone-path> [<worktree>]
```

The filed copy takes its paths as arguments; the run below used paths fixed in the script. Treat the argument handling as not run.

```bash
#!/usr/bin/env bash
# Reflink-clone experiment. Runs in the scratch worktree; touches only scratchpad paths.
set -u
B="${1:?source target dir}"; C="${2:?clone path}"; cd "${3:-$PWD}" || exit 2
echo "fs: $(findmnt -no FSTYPE -T "$B")"
s=$(date +%s.%N); cp -a --reflink=always "$B" "$C"; rc=$?; e=$(date +%s.%N)
printf 'reflink clone rc=%s of %s MiB: %.1fs\n' "$rc" "$(du -sm "$B" | cut -f1)" "$(echo "$e - $s" | bc)"
[ "$rc" -eq 0 ] || { echo "reflink refused; stop"; exit 1; }
sync; btrfs filesystem du -s "$B" "$C" 2>&1 | tail -3
export CARGO_INCREMENTAL=1 RUSTC_WRAPPER= CARGO_BUILD_RUSTC_WRAPPER= CARGO_TARGET_DIR=$C
echo "--- no-op build in the clone (is a moved target dir still valid?)"
s=$(date +%s.%N); cargo test --workspace --no-run 2>&1 | tail -2; e=$(date +%s.%N)
printf 'noop in clone: %.1fs\n' "$(echo "$e - $s" | bc)"
echo "--- one-line lib change in the clone"
printf '\npub const GATE_PROBE_CLONE: u32 = 1;\n' >> src/lib.rs
s=$(date +%s.%N); cargo test --workspace --no-run 2>&1 | tail -1; e=$(date +%s.%N)
printf 'lib one-line in clone: %.1fs\n' "$(echo "$e - $s" | bc)"
git checkout -q -- src/lib.rs
sync; btrfs filesystem du -s "$B" "$C" 2>&1 | tail -3
echo DONE
```

## Last result (2026-11-23, btrfs, 16.1 GiB incremental target)

- Clone: 1.0 s. `btrfs filesystem du`: 15.71 GiB total, 14.62 GiB shared with the original.
- No-op build in the clone: 60.3 s, not under a second. A moved target dir is not fully valid. Which units rebuilt was not recorded (no `--timings`); a cold build of the same tree took 172.6 s.
- One-line edit of `src/lib.rs` in the clone: 47.5 s, against 38.3 s in the original.
- The gate's RAM pool is ext4 on zram (`mount` shows `ext4 (rw,noatime,discard)`): ext4 has no reflink support; `--reflink=always` was not tried on the pool.

## Correction to the fields above (2026-11-23)

`needs` says the RAM pool "refuses" reflink. Read it as: ext4 has no reflink support, and this was not tried on the pool. `codescout box debug edit` cannot change a field.
