---
kind: entry
status: current
title: Time the full gate with and without the wrapper, paired and at the same time
blind_spot: 'One pair per phase, run at the same time on a machine with other sessions (load 39 to 41 in two phases); the wrapper always had slot 2, so the two slots keep different histories. A gap of some tens of seconds in one lane is noise; the sum over three pairs is the signal. TOTAL counts a red lane in full: read the FAIL lines first.'
created: 2026-11-23
entry_kind: recipe
log:
- '2026-11-23 current created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
needs: two free disk slots, unprivileged user namespaces, three commits of main that differ in src/ and all contain scripts/in-canon-ns.sh, about 40 minutes
question: Is the full gate faster with scripts/in-canon-ns.sh than without it, on the same commits, in a new checkout of a reused slot?
run: B=<old> N=<mid> N2=<new> NS=2 CTL=1 bash e10.sh  (the fenced block, from the main checkout, in the background)
source: docs/trackers/ledgers/adr/2026-11-23-the-gate-may-run-at-one-constant-path-in-nested-namespaces.md
status_since: 2026-11-23
verified_at: '2026-11-23, ripper: ran as filed except that OUT and REPO were fixed paths there; the generic form was not run again'
---

A paired A/B of the full `./scripts/gate.sh --check`: the same commits, two disk slots, one run with `scripts/in-canon-ns.sh` and one without, started at the same time so both see the same machine load. Each phase uses a new linked worktree per variant, which is the case the wrapper is for: a new checkout path in a reused slot.

The normal use of the wrapper, without any measurement, is one line from the worktree you work in:

```bash
scripts/with-slot.sh scripts/in-canon-ns.sh ./scripts/gate.sh --check
```

The script below is the form that ran (E10) with two paths made generic: the log directory (`OUT`, a fresh `mktemp -d` by default) and the repository (`git rev-parse --show-toplevel`). It was not run again after that change. `NS` and `CTL` name two free disk slots; `B`, `N` and `N2` are three commits of `main` that differ in `src/`. Run it with `run_in_background=true` from the main checkout. It prints, for each phase, the `GATE SECONDS` and `GATE EXITS` lines, the `Summary` lines of nextest and each `FAIL` line.

```bash
#!/usr/bin/env bash
# E10: paired A/B of the full gate, wrapper (slot NS) against plain (slot CTL), run at the same time so both see the same load.
#   phase 0  warm-up at commit B   (new worktree per variant)
#   phase 1  new worktree, commit N   (27 files changed under src/, tests/)
#   phase 2  new worktree, commit N2  (22 files changed)
set -u
NS=${NS:-2}; CTL=${CTL:-1}
B=f21861b0c; N=19b05b5ff; N2=9da5c6380
OUT=${OUT:-$(mktemp -d)}; echo "logs in $OUT"
REPO=$(git rev-parse --show-toplevel)   # the MAIN checkout: the wrapper is called from here
waitfree() { for i in $(seq 1 150); do flock -n ~/.cache/codescout-gate/slot-$1.lock true && return 0; sleep 2; done; echo "slot-$1 still held"; return 1; }
report() { # log
  echo "-- $1"
  grep -hE '^GATE SECONDS|^GATE EXITS|^PYTHON LIGHT EXIT|evicted|Summary \[|^\s+FAIL \[|Finished `(dev|test)`' "$OUT/$1.log" | sed 's/^ *//' | cut -c1-200
}
phase() { # name commit
  local name=$1 c=$2
  for v in ns pl; do git -C "$REPO" worktree add --detach "$REPO/.worktrees/m-$name-$v" "$c" >/dev/null 2>&1 || { echo "worktree m-$name-$v failed"; exit 2; }; done
  waitfree "$NS" || exit 2; waitfree "$CTL" || exit 2
  echo "== phase $name ($c) start $(date +%H:%M:%S) load $(cut -d' ' -f1-3 /proc/loadavg)"
  ( cd "$REPO/.worktrees/m-$name-ns" && scripts/with-slot.sh --slot "$NS" "$REPO/scripts/in-canon-ns.sh" ./scripts/gate.sh --check ) >"$OUT/$name-ns.log" 2>&1 &
  p1=$!
  ( cd "$REPO/.worktrees/m-$name-pl" && scripts/with-slot.sh --slot "$CTL" ./scripts/gate.sh --check ) >"$OUT/$name-pl.log" 2>&1 &
  p2=$!
  wait $p1; echo "$name-ns rc=$?"; wait $p2; echo "$name-pl rc=$?"
  echo "== phase $name end $(date +%H:%M:%S) load $(cut -d' ' -f1-3 /proc/loadavg)"
  report "$name-ns"; report "$name-pl"
  sleep 15
}
phase B "$B"
phase N "$N"
phase N2 "$N2"
echo DONE
```

## Pitfalls met while running it

- The wrapper is called as `"$REPO/scripts/in-canon-ns.sh"` from the main checkout, not as `scripts/in-canon-ns.sh` from the worktree: a commit older than the wrapper has no such file, and the first run ended with exit 127 for that reason.
- A commit older than the test change (the owner of `/` is read from the file) has a test that asserts `owned by uid 0`. It is red in every namespace run and green in every plain run. Take commits from after the wrapper, or read that test as an artifact. See [[2026-11-23-uid-0-in-a-user-namespace-changes-what-tests-see-nest-a]].
- A red lane has the exit status 100, and `TOTAL` still counts the whole lane. Compare the list of `FAIL` lines of the two variants before you compare the seconds.
- Stopping the job stops the script, not the gate under it: kill the process tree of the script (children first) and check that the two slots are free with `flock -n ~/.cache/codescout-gate/slot-N.lock true`.
- After a reconnect of the MCP server the handle of a background job is no longer valid and no wake arrives. Find the pid with `pgrep -f "[e]xp/e10.sh"` and wait with `tail --pid=<pid> -f /dev/null` as a new background job.

## Last result (2026-11-23, ripper, load 39 to 41 in phases 2 and 3)

| Phase | Commit | Wrapper | Plain | clippy | lean | default |
|---|---|---|---|---|---|---|
| warm-up | `f21861b0c` | 638 s | 729 s | 178 / 214 | 219 / 265 | 235 / 244 |
| 1 | `19b05b5ff` | 521 s | 620 s | 141 / 175 | 176 / 219 | 198 / 221 |
| 2 | `9da5c6380` | 489 s | 666 s | 122 / 202 | 161 / 248 | 200 / 210 |

The pair of cells is wrapper / plain, in seconds. The Python lane took about 130 s in all six runs. One test was red in one wrapper run only (`worktree_remove_script`, case `stop_ends_a_c_compile_child_and_removes`); the suite alone did not fail in 40 runs, 20 of them with the wrapper: `for i in $(seq 10); do CARGO_TARGET_DIR=$(mktemp -d) scripts/in-canon-ns.sh bash tests/worktree-remove.sh; done` against the same loop without the wrapper.

Read with `docs/trackers/ledgers/adr/2026-11-23-the-gate-may-run-at-one-constant-path-in-nested-namespaces.md`.
