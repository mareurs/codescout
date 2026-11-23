---
kind: entry
status: current
title: Build at a constant path in a private mount namespace
blind_spot: One run per step. The diff is one pair of commits (13 files under src/), so a larger diff may cost more. E4 and this run differ in the history of the target as well as in the path, so the path is the likely cause, not a proven one. Only the default build was timed. The full gate has not run in the namespace.
created: 2026-11-22
entry_kind: recipe
log:
- '2026-11-22 current created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
needs: unprivileged user namespaces (kernel.unprivileged_userns_clone=1), a disk slot or a scratch target dir, scripts/slot-pool.sh for the eviction functions, about 3 minutes
question: Does a constant source path let incremental state survive a change of checkout, and what does the first build in a new checkout then cost?
run: bash e5e.sh  (paths and commits fixed inside the script; edit SC, X, A and the ports)
source: docs/trackers/ledgers/adr/2026-11-23-the-gate-builds-at-one-constant-path-in-nested-namespaces-so.md
status_since: 2026-11-22
verified_at: '2026-11-23, e1706ede3, ripper: ran as filed (E5e)'
---

Runs a cargo build at one constant source path and one constant target path, whatever the real checkout is. A private mount namespace (`unshare -Urm`, no root) bind-mounts the checkout and the target dir at fixed paths. Because rustc sees the same absolute path each time, its incremental state survives a change of checkout. The lease and its eviction run outside the namespace, with the real path, so the existing protection against stale units stays.

The script below is the form that ran (E5e). Its paths are the scratch paths of that session (`SC`, `TD`, `CAN`) and its worktrees `wtM` and `wtN` were made by the script. Change `SC`, the commits and the ports for another use.

```bash
#!/usr/bin/env bash
# E5e: the production combination. The lease (and its eviction) runs OUTSIDE the namespace with the REAL checkout path;
# only the build runs inside, at the constant path. The target was last built from commit X (worktree K).
#   m1  lessee = worktree M (commit A): evict, then build at the constant path      (a real diff, with eviction)
#   m2  lessee = worktree N (commit X): evict, then build at the constant path      (the diff back)
# References: E5b d1/d2 (same diffs, constant path, NO eviction): 96.0 s / 84.2 s.  E4 (eviction, NO constant path): 140.7 s.
set -u
SC=/home/marius/.cache/cc-tmp/claude-1000/-home-marius-work-claude-codescout/8ad21061-c9f3-4a3a-8d6a-8f7d4017da16/scratchpad
OUT=$SC/exp/e5e; rm -rf "$OUT"; mkdir -p "$OUT"
REPO=/home/marius/work/claude/codescout
X=e1706ede3; A=efe4ddfe3e03255bbe7fc9bda908ccccc3bd4f95
TD=$SC/e5-target; CAN=$SC/canon
# shellcheck disable=SC1091
. "$REPO/scripts/slot-pool.sh" || exit 2
git -C "$REPO" worktree add --detach "$SC/wtM" "$A" >/dev/null 2>&1 || exit 2
git -C "$REPO" worktree add --detach "$SC/wtN" "$X" >/dev/null 2>&1 || exit 2

run() { # name worktree port
  local name=$1 wt=$2 port=$3 s0 s1 rc
  s0=$(date +%s.%N)
  SLOT_DIR=$TD
  slot_evict_foreign_build_scripts e5e "$TD" "$wt" "$HOME/.cargo"
  slot_evict_foreign_members e5e "$TD" "$wt" "$HOME/.cargo"
  s1=$(date +%s.%N)
  printf '%s eviction took %.1fs; stamp now: %s\n' "$name" "$(echo "$s1 - $s0" | bc)" "$(cat "$TD/.codescout-lessee" 2>/dev/null | sed 's#.*/##')"
  s0=$(date +%s.%N)
  unshare -Urm bash -c '
    set -u
    export SCCACHE_SERVER_PORT='"$port"'
    mount --bind "'"$TD"'" "'"$CAN"'/target"
    mount --bind "'"$wt"'" "'"$CAN"'/src"
    export CARGO_TARGET_DIR="'"$CAN"'/target"; unset CARGO_INCREMENTAL
    cd "'"$CAN"'/src" && cargo test --workspace --no-run --timings >"'"$OUT"'/'"$name"'.out" 2>"'"$OUT"'/'"$name"'.err"
    rc=$?
    sccache --stop-server >/dev/null 2>&1
    exit $rc'
  rc=$?
  s1=$(date +%s.%N)
  printf '%s build wall=%.1fs rc=%s Compiling-codescout-lines=%s\n' "$name" "$(echo "$s1 - $s0" | bc)" "$rc" "$(grep -c 'Compiling codescout' "$OUT/$name.err")"
}
run m1_to_A_with_eviction "$SC/wtM" 49141
run m2_to_X_with_eviction "$SC/wtN" 49142
echo DONE
```

## Last result (2026-11-23, e1706ede3 and efe4ddfe3e03, a diff of 13 files under `src/`)

| Step | Time |
|---|---|
| X to A, eviction of 73 units (0.4 s), build at the constant path | 79.3 s |
| A to X, the same | 78.2 s |
| the same diffs without eviction (E5b) | 96.0 s and 84.2 s |
| the same content in a new checkout, no eviction (E5) | 31.0 s |
| E4: eviction, real path | 140.7 s |

Read with the ADR `docs/trackers/ledgers/adr/2026-11-23-the-gate-builds-at-one-constant-path-in-nested-namespaces-so.md`.
