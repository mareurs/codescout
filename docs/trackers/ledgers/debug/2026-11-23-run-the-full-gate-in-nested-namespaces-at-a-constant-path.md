---
kind: entry
status: dropped
title: Run the full gate in nested namespaces at a constant path, with a plain control
blind_spot: 'One pair of runs, in two slots with different histories, on a machine with other sessions running; a gap of a few tens of seconds is not a signal. The red test of the namespace run is an artifact of the namespace (uid 65534), not a product fault. Do not read E8-1 as a result: it is the warm-up.'
closed: 2026-11-23
created: 2026-11-23
entry_kind: recipe
log:
- '2026-11-23 current created codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
- '2026-11-23 current -> dropped codescout:8ad21061-c9f3-4a3a-8d6a-8f7d4017da16'
needs: two free disk slots, three linked worktrees (.worktrees/e8-A, e8-X, e8-C), unprivileged user namespaces, about 30 minutes
question: Is the full gate green and faster when every cargo command runs at a constant path, against the same gate without it?
run: NS_SLOT=2 CTL_SLOT=1 bash e8c.sh  (from a shell with the three worktrees ready)
source: docs/trackers/ledgers/adr/2026-11-23-the-gate-builds-at-one-constant-path-in-nested-namespaces-so.md
status_since: 2026-11-23
verified_at: '2026-11-23, e1706ede3 and efe4ddfe3, ripper: ran as filed'
---

The full `./scripts/gate.sh --check` in nested user and mount namespaces at a constant path, on three linked worktrees. The lease and its eviction run outside, through `scripts/with-slot.sh`, with the real checkout path. `gate.sh` finds `CARGO_TARGET_DIR` preset and does not lease again.

The script below is the form that ran (E8, second attempt). It makes `inner.sh` itself. `NS_SLOT` and `CTL_SLOT` name two free disk slots. Worktrees `.worktrees/e8-A`, `e8-X` and `e8-C` must exist before it runs: A at the older commit, X and C at the newer one.

```bash
#!/usr/bin/env bash
# E8 (second attempt): the full gate with every cargo command inside nested user+mount namespaces at a constant path.
# Outer namespace (uid 0): the two bind mounts. Inner namespace: the real uid and gid again, no capabilities, so tests that
# refuse to run as root and tests that expect a permission error see a normal user. The lease and its eviction run OUTSIDE,
# through scripts/with-slot.sh, with the real checkout path; gate.sh then finds CARGO_TARGET_DIR preset and does not lease.
#   E8-1  commit A, disk slot NS_SLOT, namespaces   (warm-up: first build at the constant path)
#   E8-2  commit X, disk slot NS_SLOT, namespaces   (to measure: a real diff of 13 files under src/)
#   E8-3  commit X, disk slot CTL_SLOT, no namespace (control: same content, same tier, a new lessee)
set -u
NS_SLOT=${NS_SLOT:-2}; CTL_SLOT=${CTL_SLOT:-1}
SC=/home/marius/.cache/cc-tmp/claude-1000/-home-marius-work-claude-codescout/8ad21061-c9f3-4a3a-8d6a-8f7d4017da16/scratchpad
OUT=$SC/exp/e8c; rm -rf "$OUT"; mkdir -p "$OUT"
REPO=/home/marius/work/claude/codescout
export CAN=/home/marius/.cache/codescout-gate-canon
mkdir -p "$CAN/src" "$CAN/target"

waitfree() { for i in $(seq 1 120); do flock -n ~/.cache/codescout-gate/slot-$1.lock true && return 0; sleep 2; done; echo "slot-$1 still held after 4 minutes"; return 1; }

cat > "$OUT/inner.sh" <<'EOF'
#!/usr/bin/env bash
set -eu
export HOST_UID="$(id -u)" HOST_GID="$(id -g)"
exec unshare -Urm bash -c '
  set -eu
  mount --bind "$CARGO_TARGET_DIR" "$CAN/target"
  mount --bind "$PWD" "$CAN/src"
  cd "$CAN/src"
  export CARGO_TARGET_DIR="$CAN/target" SCCACHE_SERVER_PORT="$E8_PORT"
  exec unshare --user --map-user="$HOST_UID" --map-group="$HOST_GID" bash -c "./scripts/gate.sh --check; rc=\$?; sccache --stop-server >/dev/null 2>&1; exit \$rc"'
EOF
chmod +x "$OUT/inner.sh"

report() { # name started
  echo "== $1  (started $2, load $(cut -d' ' -f1-3 /proc/loadavg))"
  grep -E '^GATE SECONDS|^GATE EXITS|^PYTHON LIGHT EXIT|evicted|tree size|Summary \[|^\s+FAIL \[|refus' "$OUT/$1.log" | sed 's/^ *//' | cut -c1-230 | sort | uniq -c | sort -rn | head -20
}

waitfree "$NS_SLOT" || exit 2
t=$(date +%H:%M:%S); ( cd "$REPO/.worktrees/e8-A" && E8_PORT=49161 scripts/with-slot.sh --slot "$NS_SLOT" "$OUT/inner.sh" ) >"$OUT/E8-1_ns_A.log" 2>&1; report E8-1_ns_A $t
sleep 15
waitfree "$NS_SLOT" || exit 2
t=$(date +%H:%M:%S); ( cd "$REPO/.worktrees/e8-X" && E8_PORT=49162 scripts/with-slot.sh --slot "$NS_SLOT" "$OUT/inner.sh" ) >"$OUT/E8-2_ns_X.log" 2>&1; report E8-2_ns_X $t
waitfree "$CTL_SLOT" || exit 2
t=$(date +%H:%M:%S); ( cd "$REPO/.worktrees/e8-C" && scripts/with-slot.sh --slot "$CTL_SLOT" ./scripts/gate.sh --check ) >"$OUT/E8-3_plain_X.log" 2>&1; report E8-3_plain_X $t
echo DONE
```

## Last result (2026-11-23)

| Run | Total | clippy | lean | default | Red tests |
|---|---|---|---|---|---|
| X plain, slot 1 (control) | 660 s | 206 | 229 | 219 | none |
| X in the namespaces, after A, slot 2 | 455 s | 117 | 163 | 170 | `cli_py` uid 65534 |

Read with `docs/trackers/ledgers/adr/2026-11-23-the-gate-builds-at-one-constant-path-in-nested-namespaces-so.md`.

## Closed

Replaced by [[2026-11-23-time-the-full-gate-with-and-without-the-wrapper-paired-and]]. The `inner.sh` of this script is now the committed `scripts/in-canon-ns.sh`, and the paired form ran three pairs at the same time (E10) in place of the one sequential pair (E8). The E8 numbers (660 s plain, 455 s in the namespaces) stay in the ADR decision entry.
