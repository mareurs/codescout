#!/usr/bin/env bash
# What one hooked native call costs, end to end: `codescout box --json at <path> ...` in a fresh
# process, a cold anchored index and a new principal every time, on a code path and a spec path.
#
#   scripts/bench_native_delivery.sh <binary> <n> [<repo>]
#
# Isolation. The verb writes one `native:<Tool>` usage row per call, with a `bench-` principal,
# into the `.codescout/usage.db` of the repository the file is in, and delivers nothing without
# one. So by default this clones the repository holding this script (`git clone --local
# --no-hardlinks`, at its HEAD) into a scratch directory and gives the clone an EMPTY usage.db
# with the schema of the real one (schema only, never data). The rows go to that clone's
# usage.db; the ledgers go to a temporary XDG_STATE_HOME. Nothing touches the real usage.db or
# the real ~/.local/state/codescout/guide_hints. The scratch directory is removed on exit.
# An explicit <repo> (or BENCH_REPO) is measured as it is: its usage.db receives the rows.
#
# Paths measured: BENCH_CODE (default src/tools/core/types.rs) and BENCH_SPEC (default
# docs/superpowers/specs/2026-12-08-native-tools-deliver-the-box-design.md), relative to the repo.
# Before the timed runs one first call per path prints what it delivered. Per path the report
# gives the runs that returned a non-empty `blocks` array, so a timing of an empty delivery
# shows as such, and p50, p95 (nearest rank on the sorted values) and max, in ms. Timing covers
# only the verb process.
#
# BENCH_KEEP=<dir>: keep the raw timings. <dir> is a directory the caller names (never a real
# state dir); it is created if missing, and each path gets one file there, `raw.code` and
# `raw.spec`, one line per timed run: `<i> <principal> <ms> <number of blocks>`. Without it
# nothing outlives the script.

set -u

BIN=${1:?usage: bench_native_delivery.sh <binary> <n> [<repo>]}
N=${2:?usage: bench_native_delivery.sh <binary> <n> [<repo>]}
REPO=${3:-${BENCH_REPO:-}}
CODE=${BENCH_CODE:-src/tools/core/types.rs}
SPEC=${BENCH_SPEC:-docs/superpowers/specs/2026-12-08-native-tools-deliver-the-box-design.md}

case $BIN in /*) ;; *) BIN=$PWD/$BIN ;; esac
[ -x "$BIN" ] || { echo "not executable: $BIN" >&2; exit 2; }
case $N in '' | *[!0-9]* | 0) echo "n must be a positive integer" >&2; exit 2 ;; esac

if [ -n "${BENCH_KEEP:-}" ]; then
  mkdir -p "$BENCH_KEEP" && : >"$BENCH_KEEP/raw.code" && : >"$BENCH_KEEP/raw.spec" || exit 2
fi
SELF_REPO=$(cd "$(dirname "$0")/.." && git rev-parse --show-toplevel) || exit 2
SCRATCH=$(mktemp -d "${BENCH_TMP_BASE:-/dev/shm}/bench-native-delivery.XXXXXX") || exit 2
cleanup() { [ -n "${SCRATCH:-}" ] && [ -d "$SCRATCH" ] && rm -rf -- "$SCRATCH"; }
trap cleanup EXIT

if [ -z "$REPO" ]; then
  REPO=$SCRATCH/clone
  git clone --quiet --local --no-hardlinks "$SELF_REPO" "$REPO" || exit 2
  mkdir -p "$REPO/.codescout"
  REAL_DB=${BENCH_SCHEMA_DB:-$SELF_REPO/.codescout/usage.db}
  if [ -f "$REAL_DB" ]; then
    sqlite3 "$REAL_DB" .schema | grep -v "sqlite_sequence" | sqlite3 "$REPO/.codescout/usage.db" || exit 2
  else
    echo "no usage.db to take the schema from ($REAL_DB): set BENCH_SCHEMA_DB" >&2
    exit 2
  fi
  echo "scratch clone: $(git -C "$REPO" rev-parse --short HEAD) (rows go to its own usage.db)"
else
  echo "measuring $REPO as it is: its usage.db receives the rows"
fi
export XDG_STATE_HOME=$SCRATCH/state
mkdir -p "$XDG_STATE_HOME"

now_ns() { date +%s%N; }

# run_once <path> <kind> <tool> <i>: prints "<ms> <nblocks> <principal>"; the output stays in $SCRATCH/out.
run_once() {
  local path=$1 kind=$2 tool=$3 i=$4 principal t0 t1
  principal="bench-$(now_ns)-$i"
  t0=$(now_ns)
  (cd "$REPO" && "$BIN" box --json at "$path" --kind "$kind" --tool "$tool" --principal "$principal") \
    >"$SCRATCH/out" 2>"$SCRATCH/err"
  t1=$(now_ns)
  local nb
  nb=$(python3 -I -c 'import json,sys; print(len(json.load(open(sys.argv[1])).get("blocks", [])))' "$SCRATCH/out" 2>/dev/null || echo bad)
  echo "$(((t1 - t0) / 1000000)) $nb $principal"
}

load() { echo "  uptime:$(uptime | sed 's/.*up/ up/'); cargo/rustc processes: $(ps -eo comm= | grep -cE '^(cargo|rustc|cargo-nextest|cargo-clippy)$')"; }

echo "machine before:"; load

measure() {
  local label=$1 path=$2 first
  first=$(run_once "$path" read Read first)
  first=${first% *}
  echo "--- $label ($path): first call"
  python3 -I -c 'import json,sys
d=json.load(open(sys.argv[1])); b=d.get("blocks", [])
print("  blocks:", len(b))
for x in b: print("  |", x[:160].replace("\n", " "))' "$SCRATCH/out"
  echo "  (first-call wall ms, blocks: $first)"
  : >"$SCRATCH/times.$label"
  local i r nonempty=0 bad=0
  for i in $(seq 1 "$N"); do
    r=$(run_once "$path" read Read "$i")
    set -- $r
    echo "$1" >>"$SCRATCH/times.$label"
    [ -n "${BENCH_KEEP:-}" ] && echo "$i $3 $1 $2" >>"$BENCH_KEEP/raw.$label"
    case $2 in 0) ;; bad) bad=$((bad + 1)) ;; *) nonempty=$((nonempty + 1)) ;; esac
  done
  python3 -I - "$SCRATCH/times.$label" "$label" "$nonempty" "$bad" "$N" <<'EOF'
import math, sys
v = sorted(int(x) for x in open(sys.argv[1]).read().split())
def rank(p):  # nearest rank on the sorted values
    return v[max(1, math.ceil(p / 100 * len(v))) - 1]
print(f"{sys.argv[2]}: n={len(v)} non-empty blocks={sys.argv[3]}/{sys.argv[5]} unparsable={sys.argv[4]} "
      f"p50={rank(50)} ms p95={rank(95)} ms max={v[-1]} ms")
EOF
}

measure code "$CODE"
measure spec "$SPEC"

echo "machine after:"; load
echo "ledger files written under the temporary state dir: $(find "$XDG_STATE_HOME" -type f | wc -l)"
echo "rows in the measured repo's usage.db: $(sqlite3 "$REPO/.codescout/usage.db" "select count(*) from tool_calls where tool_name like 'native:%'" 2>&1)"
