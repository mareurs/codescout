#!/usr/bin/env bash
# Suite for scripts/gate.sh's slot pool — bug 1da62c896d649aa6.
#
# gate.sh used to key CARGO_TARGET_DIR on the session id, so every session that ever ran
# the gate left a 16-33G tree behind (323G across 17 trees on 2026-09-24). The isolation
# the 2026-09-14 race needs lasts one RUN, not one session, so the pool leases a slot for
# the duration of one run and hands it to the next run afterwards. Disk then grows with
# peak concurrency instead of with the number of sessions ever started.
#
# A pool of long-lived trees then needs two more bounds, and cases G-J pin both. Cargo
# never garbage-collects a target dir, so one slot grows toward the longest-lived tree on
# the machine (104G measured beside a 17G slot): a slot over CODESCOUT_SLOT_CEILING_MB is
# emptied under its own lock. And a burst of concurrent runs leaves high-numbered slots
# behind forever, so free slots numbered CODESCOUT_GATE_POOL_KEEP or higher are removed
# under THEIR locks by whichever run comes next (bug 503fa887ab0ec144). Case K covers
# scripts/with-slot.sh, the leased way to run one ad-hoc command, which exists because a
# session reused a path the gate printed and grew a tree outside the lease (bug
# 097aa5ca2222a91d).
#
# Cases L-N cover the last bound, by cause rather than size: a lease evicts a compiled build
# script recorded as built for another checkout (bug f1162428494d0ad1). L and N read fixtures
# and pin which scripts go and which stay; M is the half only cargo can answer, that the
# eviction makes cargo compile the script again for the lessee.
#
# Cases P-R cover the fourth bound, the same cause for the workspace crates (2026-10-16, E0432
# on a module the source declares, in a slot another checkout last built): a lease stamps the
# slot with its checkout and, when the stamp changes, evicts every workspace crate's units and
# their build-script units. P reads fixtures, R calls the function directly for the edges the
# gate cannot reach (an interrupted eviction, a nested checkout, an empty cargo-home, no
# checkout), and Q is the half only cargo can answer, in three shapes: a member whose output
# differs, a build script whose OUT_DIR differs, and the E0432 itself.
# Q2 to Q4 cover the same hole inside ONE lease, whose command runs cargo in two checkouts
# (friction 2026-12-28): the shim scripts/slot-bin/cargo, with real cargo, a stub, and two at once.
# P2 is P and L for the target layout of cargo 1.101 and for an unknown one; Q5 is M and Q with a cargo that writes it.
#
# The suite sets no CARGO_HOME of its own for the scripts it drives: `run_gate` and `run_with`
# unset it, so an exported one cannot move the registry exemption the fixtures assume. They
# likewise unset XDG_CONFIG_HOME and every CODESCOUT_GATE_RAM_* variable, so an operator's real
# RAM-tier config cannot move cases A-R off the disk pool.
#
# Case S covers the admission half of the opt-in RAM tier (docs/superpowers/specs/2026-10-31-gate-ram-tier-design.md):
# the config file is parsed, never sourced, and a pool is admitted only if it is a capped zram
# mount on a machine with memory to spare. `findmnt` is a stub on PATH and the two kernel files
# are fixtures, so nothing here reads this machine's real zram state.
#
# Case T covers the lease itself: a gate run takes a RAM slot before the disk pool, bounded to
# CODESCOUT_GATE_RAM_SLOTS, and `with-slot.sh --slot ram-N` names exactly one RAM slot and never
# falls back to the other tier. It reuses case S's stubs and adds a `df` stub that models a filesystem.
#
# Case W covers the reporting (spec 7): a RAM run names its tier near the top and prints the zram
# figures after the tree size, a red lane in a RAM slot adds one line that names the tier, and a disk
# run prints none of it (W0 pins the unconfigured run, W6 an inherited GATE_TIER). The stub cargo exits
# with GATE_TEST_EXIT, so a lane can be red. S11-S13 cover the config edges that must not abort or hang a
# lease: too many slots, HOME unset, a pool directory this user cannot write.
#
# The real gate.sh is driven here, not a copy of its logic: `cargo` is a stub on PATH that
# records the CARGO_TARGET_DIR each lane saw, `./bundled/fmt-mine.sh` is a stub in a fake
# checkout (gate.sh calls it relative to its cwd), and HOME plus CODESCOUT_GATE_POOL point
# into a temp dir, so no run of this suite can write into the real ~/.cache.
#
# Every background process this suite starts is recorded and killed BY PID on exit. A
# `pkill -f` pattern can match a peer's process on a shared machine
# (bug-fix-session-log:F-173).

set -u

# Run in a lease, the suite would find scripts/slot-bin first on PATH; its cases compare PATH and start their own leases.
unset CODESCOUT_SLOT_DIR
PATH="$(printf '%s' "$PATH" | tr ':' '\n' | grep -v '/scripts/slot-bin$' | paste -sd: -)"

# The cases with a real cargo build toy crates outside this repository, where rustup would pick the machine's default
# toolchain. They use the pinned one, whose target layout the slots hold; GATE_TEST_TOOLCHAIN names another. Cargo
# 1.101 writes another layout, which case P2 covers by fixture and Q5 with a real one when `stable` is that new.
RUSTUP_TOOLCHAIN="${GATE_TEST_TOOLCHAIN:-}"
[ -n "$RUSTUP_TOOLCHAIN" ] || RUSTUP_TOOLCHAIN="$(sed -n 's/^channel = "\(.*\)"/\1/p' "$(dirname "${BASH_SOURCE[0]}")/../rust-toolchain.toml")"
[ -z "$RUSTUP_TOOLCHAIN" ] || export RUSTUP_TOOLCHAIN

# sccache_server_fix (scripts/slot-pool.sh) starts and restarts the sccache server of the machine. No case
# here may touch it, so every driven script gets the opt-out; case AH turns it on with a port of its own.
export CODESCOUT_SCCACHE_PREFLIGHT=off
# The look for pytest and rust-analyzer (case F2b) refuses a gate on a machine that has neither, and these cases
# drive the script with stubs. Every driven script gets the opt-out; F2b turns it on with its own arguments.
export CODESCOUT_GATE_TOOLS_PREFLIGHT=off

PASS=0; FAIL=0
ok()   { echo "  PASS  $1"; PASS=$((PASS + 1)); }
no()   { echo "  FAIL  $1"; echo "        $2"; FAIL=$((FAIL + 1)); }
eq()   { [ "$2" = "$3" ] && ok "$1" || no "$1" "expected $3, got $2"; }

GATE="$(cd "$(dirname "$0")/.." && pwd)/scripts/gate.sh"
[ -f "$GATE" ] || { echo "no scripts/gate.sh at $GATE"; exit 2; }

WORK="$(mktemp -d "${TMPDIR:-/tmp}/gate-slot-XXXXXX")"
PIDS=()
cleanup() {
    rm -f "$WORK"/hold-*
    # Kill each gate by ITS pid: a timed-out gate must never outlive the suite, since a
    # spinning mutant once filled /tmp with ~500k lock files after its wrapper was killed.
    for f in "$WORK"/gatepid-*; do [ -e "$f" ] && kill -9 "$(cat "$f")" 2>/dev/null; done
    for p in "${PIDS[@]:-}"; do [ -n "$p" ] && kill "$p" 2>/dev/null; done
    # A lease watcher (scripts/gate_pool_log.py) is detached and follows its leader for up to a second after it
    # ends, then appends an `end` line: that write would recreate $WORK, or its log, behind `rm -rf`. Its command
    # line names a pool or slot dir under $WORK, a path no peer shares, so this cannot hit a peer's process.
    pkill -KILL -f -- "gate_pool_log\.py watch .*$WORK/" 2>/dev/null
    for _ in $(seq 1 20); do pgrep -f -- "gate_pool_log\.py watch .*$WORK/" >/dev/null 2>&1 || break; sleep 0.1; done
    [ -n "${CLEAN_TMP:-}" ] && rm -rf "$CLEAN_TMP"
    # The sccache server of case AH is on a port of its own, so this stops no peer's server.
    [ -n "${AH_PORT:-}" ] && SCCACHE_SERVER_PORT="$AH_PORT" SCCACHE_DIR="$WORK/ah-cache" sccache --stop-server >/dev/null 2>&1
    rm -rf "$WORK"
}
trap cleanup EXIT
# The pool log (scripts/gate_pool_log.py) goes into $WORK, never into the operator's real state directory.
export CODESCOUT_GATE_POOL_LOG="$WORK/gate-pool.log"
# The free-space rule (case AF) reads the real `df`, so a small CI disk would refuse every lease below. It is off
# for every case but AF, which sets it on purpose.
export CODESCOUT_GATE_DISK_MIN_FREE_MB=0
# The memory floor (case AL) reads the real /proc/meminfo, so a busy machine would make every lease below wait. It is
# off for every case but AL, which sets it on purpose.
export CODESCOUT_GATE_MEM_FLOOR_MB=0
# The wait for a free slot (case AM) would hold every refusal case below for up to 30 minutes. It is off for every case
# but AM, which sets it on purpose.
export CODESCOUT_GATE_POOL_WAIT_S=0

POOL="$WORK/pool"
mkdir -p "$WORK/repo/scripts" "$WORK/repo/bundled" "$WORK/bin" "$WORK/home"
# Case AD drives this hook: a lease watcher that outlives its leader by two seconds, then an immediate exit, so
# `cleanup` runs while the watcher is alive. The watcher writes an `end` line when its leader ends.
if [ -n "${GATE_SLOT_CLEANUP_SELFTEST:-}" ]; then
    mkdir -p "$POOL/slot-0"
    setsid sleep 2 </dev/null >/dev/null 2>&1 &
    setsid python3 -I "$(dirname "$GATE")/gate_pool_log.py" watch --pid "$!" --pool "$POOL" --tier disk \
        --slot-dir "$POOL/slot-0" --who selftest </dev/null >/dev/null 2>&1 &
    for _ in $(seq 1 50); do [ -s "$CODESCOUT_GATE_POOL_LOG" ] && break; sleep 0.1; done
    exit 0
fi
git -C "$WORK/repo" init -q
cp "$(dirname "$GATE")/session-context-v1.schema.json" "$WORK/repo/scripts/"
cp "$(dirname "$GATE")/../bundled/session_context.py" "$WORK/repo/bundled/"
# Both exit 0 unless the case sets GATE_TEST_PY_EXIT / GATE_TEST_FMT_EXIT (case W).
printf '# Fixture Python lane.\nimport os, sys\nsys.exit(int(os.environ.get("GATE_TEST_PY_EXIT", "0")))\n' > "$WORK/repo/scripts/python-tests.py"
printf '#!/usr/bin/env bash\nexit "${GATE_TEST_FMT_EXIT:-0}"\n' > "$WORK/repo/bundled/fmt-mine.sh"
chmod +x "$WORK/repo/bundled/fmt-mine.sh"

# The stub records one line per lane. With `hold-<tag>` present, its FIRST call parks
# until the file is removed, so a test can act while a gate run is inside its lanes.
cat > "$WORK/bin/cargo" <<'EOF'
#!/usr/bin/env bash
tag="${GATE_TEST_TAG:?}"; w="${GATE_TEST_WORK:?}"
# The nextest presence check is a subcommand lookup that gate.sh runs BEFORE the lease, so it is
# neither a lane nor a leased call: recording it would make the first line of seen-<tag> `<unset>`.
[ "$1 ${2:-}" = "nextest --version" ] && { [ -z "${GATE_TEST_NO_NEXTEST:-}" ]; exit $?; }
echo "${CARGO_TARGET_DIR:-<unset>}" >> "$w/seen-$tag"
if [ -e "$w/hold-$tag" ] && [ ! -e "$w/started-$tag" ] && { [ "${GATE_TEST_HOLD_DEFAULT:-0}" != 1 ] || [ "$*" = "nextest run --workspace --no-fail-fast" ]; }; then
    echo $$ > "$w/worker-$tag.pid"
    # The stub's parent IS the gate's bash. `$!` in the suite is only a wrapper subshell.
    echo "$PPID" > "$w/gate-$tag.pid"
    : > "$w/started-$tag"
    for _ in $(seq 1 300); do [ -e "$w/hold-$tag" ] || break; sleep 0.1; done
fi
# Case AB: a lane prints what a red nextest or doctest run prints.
case "$*" in
    "nextest run --workspace"*)                       [ -z "${GATE_TEST_NEXTEST_DEFAULT_OUT:-}" ] || printf '%b\n' "$GATE_TEST_NEXTEST_DEFAULT_OUT" ;;
    "test --workspace --doc")                         [ -z "${GATE_TEST_DOC_OUT:-}" ] || printf '%b\n' "$GATE_TEST_DOC_OUT" ;;
esac
exit "${GATE_TEST_EXIT:-0}"
EOF
chmod +x "$WORK/bin/cargo"
# The tools preflight (case F2b) runs `rust-analyzer --version` and asks the real `python3` whether pytest can be
# found. The stub answers the first (GATE_TEST_NO_RA=1: a proxy that exists and fails). The second runs the real
# expression: PYTHONPATH=$WORK/haspytest holds an empty pytest.py (found, never imported), PYTHONPATH=$WORK/nopytest
# holds a sitecustomize.py that sets sys.modules["pytest"] to None, which makes find_spec answer None.
printf '#!/usr/bin/env bash\n[ -z "${GATE_TEST_NO_RA:-}" ]\n' > "$WORK/bin/rust-analyzer"; chmod +x "$WORK/bin/rust-analyzer"
mkdir -p "$WORK/haspytest" "$WORK/nopytest"
: > "$WORK/haspytest/pytest.py"
printf 'import sys\nsys.modules["pytest"] = None\n' > "$WORK/nopytest/sitecustomize.py"

# `exec` makes the stub's parent the gate's own bash; the backgrounded `$!` of this
# FUNCTION is a wrapper subshell, so case D kills the pid the stub records instead.
#
# prestamp_slots [VAR=value ...] — a fixture slot is one that was BUILT under the lease's own settings, unless a
# case says otherwise (AG). A lease empties a slot that holds content and no record of its build settings
# (lease_gate_target, slot_reset_on_settings_change), so without this every case that fills a slot by hand
# and expects another rule to keep or remove part of it would see an empty tree. It records the default
# settings in each slot of the disk pool and of a RAM pool named by $RAMCFG or by a CODESCOUT_GATE_RAM_POOL
# argument. NO_PRESTAMP=1 turns it off.
prestamp_slots() {
    [ -z "${NO_PRESTAMP:-}" ] || return 0
    local p d
    for p in "${POOL:-}" $(sed -n 's/^CODESCOUT_GATE_RAM_POOL=//p' "${RAMCFG:-/dev/null}" 2>/dev/null) \
             $(printf '%s\n' "$@" | sed -n 's/^CODESCOUT_GATE_RAM_POOL=//p'); do
        [ -n "$p" ] || continue
        for d in "$p"/slot-[0-9]*/; do
            [ -d "$d" ] && [ ! -e "${d}.codescout-build-env" ] || continue
            # Slot 1 of the disk pool is the incremental slot (case AN).
            [ "$d" != "${POOL:-}/slot-1/" ] || { printf '%s\n' 'debug=line-tables-only incremental=<unset>' > "${d}.codescout-build-env"; continue; }
            printf '%s\n' 'debug=line-tables-only incremental=0' > "${d}.codescout-build-env"
        done
    done
}
run_gate() {
    local tag="$1" sid="$2"; shift 2
    prestamp_slots "$@"
    local session_env=(CLAUDE_CODE_SESSION_ID="$sid") mode=()
    case "$sid" in
        codex:*) session_env=(CODEX_SESSION_ID="${sid#codex:}") ;;
        "") session_env=(); mode=(--check) ;;
    esac
    scrub_ram_env
    ( echo "$BASHPID" > "$WORK/gatepid-$tag"; cd "$WORK/repo" && exec env -u CARGO_TARGET_DIR -u CARGO_HOME "${SCRUB[@]}" \
        -u CLAUDE_CODE_SESSION_ID -u CODEX_SESSION_ID -u CODEX_THREAD_ID -u CODESCOUT_CONTEXT_FILE \
        -u ANTIGRAVITY_CONVERSATION_ID -u ANTIGRAVITY_SOURCE_METADATA \
        HOME="$WORK/home" PATH="$WORK/bin:$PATH" "${session_env[@]}" CODESCOUT_GATE_POOL="$POOL" CODESCOUT_GATE_TMPFS_BASE=off CODESCOUT_GATE_TMP_PREFLIGHT=off CODESCOUT_GATE_RAM_MEMINFO="$MEMINFO_HOST" CODESCOUT_GATE_RAM_WAIT_S=0 \
        GATE_TEST_TAG="$tag" GATE_TEST_WORK="$WORK" "$@" bash "$GATE" "${mode[@]}" ) \
        > "$WORK/out-$tag" 2>&1
}
# The memory of the machine that runs the suite must not choose the defaults (machine_ram_mb): no MemTotal here.
MEMINFO_HOST="$WORK/meminfo-host"; printf '%s\n' "MemAvailable:   67108864 kB" > "$MEMINFO_HOST"
# `env` arguments that remove the operator's RAM-tier setup from a driven script: the config
# file's directory (XDG_CONFIG_HOME), every CODESCOUT_GATE_RAM_* variable of THIS shell, and the
# three internal names a leaked export would let into the scripts (GATE_TIER, RAM_DEV, RAM_MMSTAT),
# so a real ~/.config/codescout/gate-pool.env, an exported knob or a stray tier name cannot move
# cases A-R off the disk pool. Computed per call: case S exports one on purpose. Fills the array `SCRUB`.
scrub_ram_env() {
    SCRUB=(-u XDG_CONFIG_HOME -u GATE_TIER -u RAM_DEV -u RAM_MMSTAT -u CODESCOUT_GATE_ONE_BUILD -u CODESCOUT_GATE_BUILDS -u CODESCOUT_GATE_TURN -u CODESCOUT_RUSTC_THREADS -u RUSTC_WRAPPER)
    local v
    while read -r v; do [ -n "$v" ] && SCRUB+=(-u "$v"); done < <(compgen -v CODESCOUT_GATE_RAM_)
}
first_seen() { head -1 "$WORK/seen-$1" 2>/dev/null; }
wait_for()   { for _ in $(seq 1 100); do [ -e "$1" ] && return 0; sleep 0.1; done; return 1; }
slot_dirs()  { find "$POOL" -mindepth 1 -maxdepth 1 -type d 2>/dev/null | wc -l | tr -d ' '; }
# 2 MiB of real blocks: `du -sm` must read it as over a 1M ceiling and under a 64M one. Random bytes,
# not zeros: a filesystem that compresses or sparsifies zero blocks (btrfs, zfs, a zram-backed
# tmpfs) would read all-zero data as nearly empty and move every size this suite sets.
fill()       { mkdir -p "$(dirname "$1")"; head -c 2097152 /dev/urandom > "$1"; }
state()      { [ -e "$1" ] && echo kept || echo gone; }
# Hold a lock from a background shell until $WORK/hold-<tag> is removed. It exits by
# itself on that, and cleanup kills it by pid in case it does not.
hold_lock() {
    : > "$WORK/hold-$1"
    ( exec {fd}>"$2"; flock -n "$fd" || exit 1; : > "$WORK/locked-$1"
      while [ -e "$WORK/hold-$1" ]; do sleep 0.1; done ) & PIDS+=("$!")
    wait_for "$WORK/locked-$1"
}

echo "A. an empty pool leases slot-0 for the whole run"
run_gate a sid-a
eq "first run leases slot-0" "$(first_seen a)" "$POOL/slot-0"
eq "the stub was reached once per cargo command" "$(wc -l < "$WORK/seen-a" | tr -d ' ')" "4"
eq "all four cargo commands share ONE target dir" "$(sort -u "$WORK/seen-a" | wc -l | tr -d ' ')" "1"
# The remedy for bug 097aa5ca2222a91d has to sit where the path appears, or the path
# stays the invitation.
eq "the printed path names the leased way to reuse it" "$(grep -c 'leased for THIS run only.*scripts/with-slot.sh' "$WORK/out-a")" "1"

echo "B. a later run from a DIFFERENT session reuses the freed slot"
run_gate b sid-b
eq "the second session gets slot-0 again" "$(first_seen b)" "$POOL/slot-0"
eq "two sessions left ONE tree behind, not two" "$(slot_dirs)" "1"

echo "C. a concurrent run never shares a held slot"
: > "$WORK/hold-c"
run_gate c "" GATE_TEST_HOLD_DEFAULT=1 & PC=$!; PIDS+=("$PC")
if wait_for "$WORK/started-c"; then
    : > "$WORK/hold-d"
    run_gate d codex:sid-d GATE_TEST_HOLD_DEFAULT=1 & PD=$!; PIDS+=("$PD")
    if wait_for "$WORK/started-d"; then
        eq "a Codex run started during a no-identity check leases slot-1" "$(first_seen d)" "$POOL/slot-1"
        flock -n "$POOL/slot-0.lock" true; eq "check-only lease stays held during DEFAULT" "$?" "1"
        flock -n "$POOL/slot-1.lock" true; eq "Codex lease stays held during DEFAULT" "$?" "1"
    else
        no "Codex holder reached DEFAULT" "$(cat "$WORK/out-d")"
    fi
    rm -f "$WORK/hold-d"; wait "$PD" 2>/dev/null
    flock -n "$POOL/slot-1.lock" true; eq "Codex lease releases after DEFAULT" "$?" "0"
else
    no "holder reached its lanes" "run c never started a cargo lane: $(cat "$WORK/out-c")"
fi
rm -f "$WORK/hold-c"; wait "$PC" 2>/dev/null
eq "the holder kept slot-0 throughout" "$(sort -u "$WORK/seen-c")" "$POOL/slot-0"
flock -n "$POOL/slot-0.lock" true; eq "check-only lease releases after DEFAULT" "$?" "0"

echo "D. SIGKILLing a gate while its cargo still runs does NOT free the slot"
: > "$WORK/hold-e"
run_gate e sid-e 2>/dev/null & PE=$!; PIDS+=("$PE")
if wait_for "$WORK/started-e"; then
    W="$(cat "$WORK/worker-e.pid")"; G="$(cat "$WORK/gate-e.pid")"; PIDS+=("$W" "$G")
    kill -9 "$G"; wait "$PE" 2>/dev/null
    # Both preconditions matter: killing a wrapper instead of the gate once made every
    # assertion below pass whatever the lock did.
    if kill -0 "$G" 2>/dev/null; then no "the gate itself is dead" "gate $G survived kill -9"
    else ok "the gate itself is dead"; fi
    if kill -0 "$W" 2>/dev/null; then ok "the worker outlives its SIGKILLed gate"
    else no "the worker outlives its SIGKILLed gate" "worker $W died with the gate"; fi
    run_gate f sid-f
    eq "slot-0 stays leased to the orphaned worker" "$(first_seen f)" "$POOL/slot-1"
    rm -f "$WORK/hold-e"
    for _ in $(seq 1 100); do kill -0 "$W" 2>/dev/null || break; sleep 0.1; done
    run_gate g sid-g
    eq "once the orphaned worker exits, slot-0 is reused" "$(first_seen g)" "$POOL/slot-0"
else
    no "holder reached its lanes" "run e never started a cargo lane: $(cat "$WORK/out-e")"
fi

# Existing behaviour, kept: this case passes against the pre-pool script too.
echo "E. a preset CARGO_TARGET_DIR is honoured"
run_gate h sid-h CARGO_TARGET_DIR="$WORK/mine"
eq "every lane sees the preset dir" "$(sort -u "$WORK/seen-h")" "$WORK/mine"
eq "a preset dir is not called a lease" "$(grep -c 'leased for THIS run' "$WORK/out-h")" "0"

echo "F. a flock that cannot run stops the gate instead of spinning"
mkdir -p "$WORK/noflock"
printf '#!/usr/bin/env bash\nexit 127\n' > "$WORK/noflock/flock"; chmod +x "$WORK/noflock/flock"
run_gate i sid-i PATH="$WORK/noflock:$WORK/bin:$PATH" & PI=$!; PIDS+=("$PI")
for _ in $(seq 1 100); do kill -0 "$PI" 2>/dev/null || break; sleep 0.1; done
if kill -0 "$PI" 2>/dev/null; then
    no "the gate stops within 10s" "still running; killed"; kill -9 "$(cat "$WORK/gatepid-i")" 2>/dev/null
else
    wait "$PI"; eq "the gate exits 2" "$?" "2"
fi
eq "no cargo lane ran without a lease" "$([ -e "$WORK/seen-i" ] && echo ran || echo none)" "none"

echo "F2. a missing cargo-nextest stops the gate BEFORE the lease, not after"
# The check is a subcommand lookup the stub answers with GATE_TEST_NO_NEXTEST. A gate that took its
# lease first and then found nextest missing would exit 2 just the same, and every other assertion
# here would pass; only an empty pool tells the two orders apart (final review 2026-11-01).
POOL="$WORK/pool-nx"
run_gate nx sid-nx GATE_TEST_NO_NEXTEST=1; NX_RC=$?
eq "the gate exits 2" "$NX_RC" "2"
eq "and names the install command" "$(grep -c 'cargo install cargo-nextest --locked' "$WORK/out-nx")" "1"
eq "no cargo lane ran" "$([ -e "$WORK/seen-nx" ] && echo ran || echo none)" "none"
eq "and the pool holds nothing, so no lease was taken" "$(find "$POOL" -mindepth 1 2>/dev/null | wc -l | tr -d ' ')" "0"

echo "F2b. a missing pytest or rust-analyzer stops the gate BEFORE the lease, naming each tool"
# Each lane found these two only at its end (a full gate: 22 to 42 minutes), so the look must come first, name
# every missing tool in one answer, and leave the pool empty. run_gate turns it off; these cases turn it on.
TP_ENV=(CODESCOUT_GATE_TOOLS_PREFLIGHT=on PYTHONPATH="$WORK/haspytest")
POOL="$WORK/pool-tp-ok"
run_gate tp0 sid-tp0 "${TP_ENV[@]}"; TP0_RC=$?
eq "both tools present: the gate runs" "$TP0_RC" "0"
POOL="$WORK/pool-tp"
run_gate tp1 sid-tp1 "${TP_ENV[@]}" GATE_TEST_NO_RA=1; TP1_RC=$?
eq "rust-analyzer failing: the gate exits 2" "$TP1_RC" "2"
eq "and names rust-analyzer" "$(grep -c 'gate.sh:   rust-analyzer' "$WORK/out-tp1")" "1"
eq "and does not name pytest" "$(grep -c 'pytest' "$WORK/out-tp1")" "0"
eq "and says it is not found, with the install command" "$(grep -c 'rustup component add rust-analyzer' "$WORK/out-tp1")" "1"
eq "and no cargo lane ran" "$([ -e "$WORK/seen-tp1" ] && echo ran || echo none)" "none"
mkdir -p "$WORK/home/.rustup/toolchains/t1/bin"; : > "$WORK/home/.rustup/toolchains/t1/bin/rust-analyzer"
run_gate tp1b sid-tp1b "${TP_ENV[@]}" GATE_TEST_NO_RA=1
eq "a copy in a toolchain folder is named, with its folder" "$(grep -c "found at $WORK/home/.rustup/toolchains/t1/bin/rust-analyzer; put $WORK/home/.rustup/toolchains/t1/bin on PATH" "$WORK/out-tp1b")" "1"
rm -rf "$WORK/home/.rustup"
run_gate tp2 sid-tp2 "${TP_ENV[@]}" PYTHONPATH="$WORK/nopytest"; TP2_RC=$?
eq "pytest missing: the gate exits 2" "$TP2_RC" "2"
eq "and names pytest and its requirements file" "$(grep -c 'gate.sh:   pytest.*requirements-python-light.txt' "$WORK/out-tp2")" "1"
eq "and does not name rust-analyzer" "$(grep -c 'rust-analyzer' "$WORK/out-tp2")" "0"
run_gate tp3 sid-tp3 "${TP_ENV[@]}" PYTHONPATH="$WORK/nopytest" GATE_TEST_NO_RA=1; TP3_RC=$?
eq "both missing: the gate exits 2" "$TP3_RC" "2"
eq "and counts two tools in one answer" "$(grep -c '2 tool(s)' "$WORK/out-tp3")" "1"
eq "no cargo lane ran in any refused case" "$(ls "$WORK"/seen-tp1 "$WORK"/seen-tp1b "$WORK"/seen-tp2 "$WORK"/seen-tp3 2>/dev/null | wc -l | tr -d ' ')" "0"
eq "and the pool of the refused cases holds nothing, so no lease was taken" "$(find "$POOL" -mindepth 1 2>/dev/null | wc -l | tr -d ' ')" "0"
POOL="$WORK/pool-tp-off"
run_gate tp4 sid-tp4 PYTHONPATH="$WORK/nopytest" GATE_TEST_NO_RA=1; TP4_RC=$?
eq "the switch off: a gate without either tool runs" "$TP4_RC" "0"

echo "F3. a .git above the tests' temp dir stops the gate before any lane, in one line naming it"
# run_gate turns the preflight off, because this suite's own temp dir may lie below a stray marker on a machine
# that has the hazard (bug 3c5fa35d9d2754a7). The cases here turn it back on, with a TMPDIR whose parent holds
# the marker, and the opt-out is shown to let the same TMPDIR through.
POOL="$WORK/pool-pf"
mkdir -p "$WORK/polluted/.git" "$WORK/polluted/tmp"
POLLUTED="$(cd "$WORK/polluted" && pwd -P)"
run_gate pf sid-pf CODESCOUT_GATE_TMP_PREFLIGHT=on TMPDIR="$WORK/polluted/tmp"; PF_RC=$?
eq "the gate exits 2" "$PF_RC" "2"
eq "it names the directory that holds the marker" "$(grep -c -F "$POLLUTED holds a .git or .jj" "$WORK/out-pf")" "1"
eq "and says which bug it is" "$(grep -c '3c5fa35d9d2754a7' "$WORK/out-pf")" "1"
eq "no cargo lane ran" "$([ -e "$WORK/seen-pf" ] && echo ran || echo none)" "none"
mkdir -p "$WORK/polluted-jj/.jj" "$WORK/polluted-jj/tmp"
run_gate pj sid-pj CODESCOUT_GATE_TMP_PREFLIGHT=on TMPDIR="$WORK/polluted-jj/tmp"; PJ_RC=$?
eq "a .jj marker stops it the same way" "$PJ_RC" "2"
run_gate po sid-po CODESCOUT_GATE_TMP_PREFLIGHT=off TMPDIR="$WORK/polluted/tmp"; PO_RC=$?
eq "with the preflight off the same TMPDIR runs the lanes" "$PO_RC" "0"
eq "and a cargo lane was reached" "$([ -e "$WORK/seen-po" ] && echo ran || echo none)" "ran"

echo "G. a slot grown past the ceiling is emptied under its lock before the lanes run"
POOL="$WORK/pool-g"; fill "$POOL/slot-0/stale"
run_gate j sid-j CODESCOUT_SLOT_CEILING_MB=64
eq "a slot under the ceiling keeps its contents" "$(state "$POOL/slot-0/stale")" "kept"
run_gate k sid-k CODESCOUT_SLOT_CEILING_MB=1
eq "a slot over the ceiling is emptied" "$(state "$POOL/slot-0/stale")" "gone"
eq "and the run still builds in that slot" "$(first_seen k)" "$POOL/slot-0"

echo "H. free slots from KEEP up are reclaimed; a held one and the ones below KEEP are not"
POOL="$WORK/pool-h"
for n in 1 2 3 4; do mkdir -p "$POOL/slot-$n"; : > "$POOL/slot-$n/marker"; : > "$POOL/slot-$n.lock"; done
if hold_lock h4 "$POOL/slot-4.lock"; then
    run_gate l sid-l CODESCOUT_GATE_POOL_KEEP=3
    eq "the run leases the lowest free slot" "$(first_seen l)" "$POOL/slot-0"
    eq "slot-1, below KEEP, is kept" "$(state "$POOL/slot-1/marker")" "kept"
    eq "slot-2, below KEEP, is kept" "$(state "$POOL/slot-2/marker")" "kept"
    eq "slot-3, free and at KEEP, is reclaimed" "$(state "$POOL/slot-3")" "gone"
    eq "slot-4, past KEEP but held, is kept" "$(state "$POOL/slot-4/marker")" "kept"
    run_gate m sid-m CODESCOUT_GATE_POOL_KEEP=3
    # Lock files are never unlinked (see scripts/slot-pool.sh), so a pass that reported
    # every lock file would repeat the same line on every run, forever.
    eq "a slot already reclaimed is not reported again" "$(grep -c reclaim "$WORK/out-m")" "0"
else
    no "the slot-4 holder took its lock" "it never did"
fi
rm -f "$WORK/hold-h4"

echo "I. with KEEP=0 every free slot goes, but never the run's own, nor a tree no lock covers"
POOL="$WORK/pool-i"
for d in slot-0 slot-1 sid-unleased; do mkdir -p "$POOL/$d"; : > "$POOL/$d/marker"; done
: > "$POOL/slot-1.lock"
run_gate n sid-n CODESCOUT_GATE_POOL_KEEP=0
eq "the run leases slot-0" "$(first_seen n)" "$POOL/slot-0"
eq "its own slot survives its own reclaim pass" "$(state "$POOL/slot-0/marker")" "kept"
eq "a free slot-1 is reclaimed" "$(state "$POOL/slot-1")" "gone"
# Nothing can prove such a tree idle, so nothing may delete it.
eq "a tree with no lock file is never touched" "$(state "$POOL/sid-unleased/marker")" "kept"

echo "J. a ceiling or KEEP that is not a whole number stops the gate before any lane"
POOL="$WORK/pool-j"
run_gate o sid-o CODESCOUT_SLOT_CEILING_MB=48G; eq "a bad ceiling exits 2" "$?" "2"
eq "and runs no lane" "$([ -e "$WORK/seen-o" ] && echo ran || echo none)" "none"
run_gate p sid-p CODESCOUT_GATE_POOL_KEEP=three; eq "a bad KEEP exits 2" "$?" "2"
eq "and runs no lane" "$([ -e "$WORK/seen-p" ] && echo ran || echo none)" "none"

echo "J2. a free slot idle past CODESCOUT_SLOT_IDLE_MIN (or the older IDLE_DAYS) is removed; a held, fresh, unstamped or own slot is not"
# A size ceiling and a count never expire a slot that stays small and low-numbered, so a slot
# whose lessee had left (a deleted worktree) kept its tree for ever (bug e7442516ad9fa057, 22G
# idle for three days). KEEP is raised past every slot here, so only the idle rule can act.
j2_slot() { # j2_slot <dir> [stamp age for touch -d, e.g. '-10 days']
    mkdir -p "$1"; : > "$1/marker"; : > "$1.lock"
    if [ -n "${2:-}" ]; then printf '%s\n' /elsewhere > "$1/.codescout-lessee"; touch -d "$2" "$1/.codescout-lessee"; fi
}
POOL="$WORK/pool-j2"
j2_slot "$POOL/slot-0" '-10 days'; j2_slot "$POOL/slot-1" '-10 days'; j2_slot "$POOL/slot-2" '-1 day'
j2_slot "$POOL/slot-3"; j2_slot "$POOL/slot-4" '-10 days'
if hold_lock j2h "$POOL/slot-4.lock"; then
    run_gate j2a sid-j2a CODESCOUT_SLOT_IDLE_DAYS=3 CODESCOUT_GATE_POOL_KEEP=9
    eq "the run leases slot-0" "$(first_seen j2a)" "$POOL/slot-0"
    eq "its own slot survives its own pass, whatever its old stamp says" "$(state "$POOL/slot-0/marker")" "kept"
    eq "a free slot idle past the limit is removed" "$(state "$POOL/slot-1")" "gone"
    eq "and the removal is reported" "$(grep -c 'removing idle slot' "$WORK/out-j2a")" "1"
    eq "a free slot idle under the limit is kept" "$(state "$POOL/slot-2/marker")" "kept"
    eq "a free slot with no stamp is kept, because its age is unknown" "$(state "$POOL/slot-3/marker")" "kept"
    eq "a held slot is kept although its stamp is old" "$(state "$POOL/slot-4/marker")" "kept"
    run_gate j2b sid-j2b CODESCOUT_SLOT_IDLE_DAYS=3 CODESCOUT_GATE_POOL_KEEP=9
    eq "a slot already removed is not reported again" "$(grep -c 'removing idle slot' "$WORK/out-j2b")" "0"
else
    no "the slot-4 holder took its lock" "it never did"
fi
rm -f "$WORK/hold-j2h"
POOL="$WORK/pool-j3"; j2_slot "$POOL/slot-0" '-10 days'; j2_slot "$POOL/slot-1" '-10 days'
run_gate j2c sid-j2c CODESCOUT_SLOT_IDLE_DAYS=0 CODESCOUT_GATE_POOL_KEEP=9
eq "IDLE_DAYS=0 turns the rule off" "$(state "$POOL/slot-1/marker")" "kept"
POOL="$WORK/pool-j4"; j2_slot "$POOL/slot-0"; j2_slot "$POOL/slot-1" '-7 hours'; j2_slot "$POOL/slot-2" '-5 hours'
run_gate j2d sid-j2d CODESCOUT_GATE_POOL_KEEP=9
eq "with no setting the limit is 6 hours: a 7-hour stamp goes" "$(state "$POOL/slot-1")" "gone"
eq "and a 5-hour stamp stays" "$(state "$POOL/slot-2/marker")" "kept"
POOL="$WORK/pool-j5"
run_gate j2e sid-j2e CODESCOUT_SLOT_IDLE_DAYS=three; eq "a bad IDLE_DAYS exits 2" "$?" "2"
eq "and runs no lane" "$([ -e "$WORK/seen-j2e" ] && echo ran || echo none)" "none"
# CODESCOUT_SLOT_IDLE_MIN is the same rule in minutes, so a limit shorter than a day can be set.
POOL="$WORK/pool-j6"; j2_slot "$POOL/slot-0"; j2_slot "$POOL/slot-1" '-7 hours'; j2_slot "$POOL/slot-2" '-5 hours'
run_gate j2f sid-j2f CODESCOUT_SLOT_IDLE_MIN=360 CODESCOUT_GATE_POOL_KEEP=9
eq "IDLE_MIN=360: a 7-hour stamp goes" "$(state "$POOL/slot-1")" "gone"
eq "IDLE_MIN=360: a 5-hour stamp stays" "$(state "$POOL/slot-2/marker")" "kept"
POOL="$WORK/pool-j7"; j2_slot "$POOL/slot-0"; j2_slot "$POOL/slot-1" '-2 hours'
run_gate j2g sid-j2g CODESCOUT_SLOT_IDLE_MIN=60 CODESCOUT_SLOT_IDLE_DAYS=3 CODESCOUT_GATE_POOL_KEEP=9
eq "IDLE_MIN wins over IDLE_DAYS: a 2-hour stamp goes at IDLE_MIN=60" "$(state "$POOL/slot-1")" "gone"
POOL="$WORK/pool-j8"; j2_slot "$POOL/slot-0"; j2_slot "$POOL/slot-1" '-10 days'
run_gate j2h sid-j2h CODESCOUT_SLOT_IDLE_MIN=0 CODESCOUT_SLOT_IDLE_DAYS=3 CODESCOUT_GATE_POOL_KEEP=9
eq "IDLE_MIN=0 turns the rule off, whatever IDLE_DAYS says" "$(state "$POOL/slot-1/marker")" "kept"
POOL="$WORK/pool-j9"
run_gate j2i sid-j2i CODESCOUT_SLOT_IDLE_MIN=6h; eq "a bad IDLE_MIN exits 2" "$?" "2"
eq "and runs no lane" "$([ -e "$WORK/seen-j2i" ] && echo ran || echo none)" "none"

echo "K. with-slot.sh runs one command inside a leased slot"
WITH="$(dirname "$GATE")/with-slot.sh"
run_with() { # run_with <tag> [VAR=value ...] bash "$WITH" <command...>
    local tag="$1"; shift
    prestamp_slots "$@"
    scrub_ram_env
    # CODESCOUT_GATE_TMP_PREFLIGHT=off for every case but K2: $WORK lies below the ambient TMPDIR, which may
    # have a `.git` above it on a machine that has the hazard (bug 171ecb0b8c6ffdf8), and with-slot.sh would
    # then move TMPDIR and add a line to the output these cases read. K2 passes =on after it, which wins.
    ( cd "${WITH_CWD:-$WORK/repo}" && exec env -u CARGO_TARGET_DIR -u CARGO_HOME "${SCRUB[@]}" HOME="$WORK/home" PATH="$WORK/bin:$PATH" \
        CODESCOUT_GATE_POOL="$POOL" CODESCOUT_GATE_TMP_PREFLIGHT=off CODESCOUT_GATE_RAM_MEMINFO="$MEMINFO_HOST" CODESCOUT_GATE_RAM_WAIT_S=0 "$@" ) > "$WORK/out-$tag" 2>&1
}
POOL="$WORK/pool-k"
run_with k1 bash "$WITH" sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-k1"
eq "the command sees the leased slot as its target dir" "$(cat "$WORK/tdir-k1" 2>/dev/null)" "$POOL/slot-0"
run_with k2 bash "$WITH" sh -c 'exit 7'; eq "the command's exit status passes through" "$?" "7"
run_with k3 bash "$WITH"; eq "no command is a usage error" "$?" "2"
run_with k4 CARGO_TARGET_DIR="$WORK/mine-k" bash "$WITH" sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-k4"
eq "a preset CARGO_TARGET_DIR is honoured" "$(cat "$WORK/tdir-k4" 2>/dev/null)" "$WORK/mine-k"
: > "$WORK/hold-k5"
run_with k5 bash "$WITH" sh -c ': > "$1"; while [ -e "$2" ]; do sleep 0.1; done' _ \
    "$WORK/started-k5" "$WORK/hold-k5" & PK=$!; PIDS+=("$PK")
if wait_for "$WORK/started-k5"; then
    run_gate q sid-q
    eq "a gate started while the command runs gets another slot" "$(first_seen q)" "$POOL/slot-1"
else
    no "the held command started" "it never did: $(cat "$WORK/out-k5")"
fi
rm -f "$WORK/hold-k5"; wait "$PK" 2>/dev/null
POOL="$WORK/pool-k6"; fill "$POOL/slot-0/stale"
run_with k6 CODESCOUT_SLOT_CEILING_MB=1 bash "$WITH" true
eq "the ceiling applies to a with-slot.sh lease too" "$(state "$POOL/slot-0/stale")" "gone"
# Falling through here would run the command in the shared target/, the exact place the
# lease exists to keep it out of.
run_with k7 CODESCOUT_GATE_POOL_KEEP=x bash "$WITH" sh -c ': > "$1"' _ "$WORK/ran-k7"
eq "a failed lease exits 2" "$?" "2"
eq "and never runs the command" "$(state "$WORK/ran-k7")" "gone"

echo "K3. with-slot.sh refuses a --manifest-path outside the checkout of the working directory"
# The slot's lessee is the checkout of the cwd, so a scratch build leased from the real tree would not evict the
# real tree's units, and the next real run could execute the scratch binary.
mkdir -p "$WORK/k3bin" "$WORK/scratch-k3" "$WORK/scratch-k3g" "$WORK/repo/sub-k3"
git -C "$WORK/scratch-k3g" init -q
printf '#!/bin/sh\n: > "$WORK/k3ran"\n' > "$WORK/k3bin/cargo"; chmod +x "$WORK/k3bin/cargo"
k3_run() { # k3_run <tag> <cargo args...> — runs the stub cargo through with-slot.sh from the repository
    local tag="$1"; shift
    rm -f "$WORK/k3ran"
    run_with "$tag" PATH="$WORK/k3bin:$PATH" WORK="$WORK" bash "$WITH" cargo "$@"
}
POOL="$WORK/pool-k3"
k3_run k3a test --manifest-path "$WORK/scratch-k3/Cargo.toml"; eq "a manifest outside any git tree exits 2" "$?" "2"
eq "and the command did not run" "$([ -e "$WORK/k3ran" ] && echo ran || echo none)" "none"
eq "and the message names both trees" "$(grep -c "scratch-k3.*$WORK/repo\|$WORK/repo.*scratch-k3" "$WORK/out-k3a")" "1"
k3_run k3b test --manifest-path="$WORK/scratch-k3g/Cargo.toml"; eq "the = form in another git tree exits 2" "$?" "2"
eq "and the command did not run" "$([ -e "$WORK/k3ran" ] && echo ran || echo none)" "none"
k3_run k3c test --manifest-path "$WORK/repo/sub-k3/Cargo.toml"; eq "a manifest inside the checkout runs" "$?" "0"
eq "and the command ran" "$([ -e "$WORK/k3ran" ] && echo ran || echo none)" "ran"
k3_run k3d test -- --manifest-path "$WORK/scratch-k3/Cargo.toml"; eq "an argument after -- is the test binary's, not cargo's" "$?" "0"
eq "and the command ran" "$([ -e "$WORK/k3ran" ] && echo ran || echo none)" "ran"

echo "K2. with-slot.sh moves TMPDIR off a root that has a .git or .jj above it (bug 171ecb0b8c6ffdf8)"
# The command records the TMPDIR it sees. Each marker is an EMPTY directory, as on the machine that has
# the hazard: the code under test tests `.git` with exists(), so an empty one counts.
# The marker-free base is /dev/shm, or the disk folder that this machine names in .cargo/config.local.toml (a
# machine whose RAM is not for temp files; test_tmp_base in scripts/slot-pool.sh).
CLEAN_BASE="$(bash -c '. "$1" && test_tmp_base' _ "$(dirname "$GATE")/slot-pool.sh" 2>/dev/null)"
[ -z "$CLEAN_BASE" ] || mkdir -p -m 700 -- "$CLEAN_BASE"
CLEAN_TMP="$(mktemp -d -p "${CLEAN_BASE:-/dev/shm}" gate-slot-clean-XXXXXX 2>/dev/null || true)"
# Every case here points CODESCOUT_WITH_SLOT_TMP_BASE at a private directory below that base (K2_SB), so no case
# touches the real, shared /dev/shm/codescout-targeted-tmp-<uid>. The whole tree is removed by the exit trap.
K2_SB="${CLEAN_TMP:-$WORK}/shm"; mkdir -p "$K2_SB"
TMPK="$K2_SB/codescout-targeted-tmp-$(id -u)"
K2_ENV=(CODESCOUT_GATE_TMP_PREFLIGHT=on CODESCOUT_WITH_SLOT_TMP_BASE="$K2_SB")
# The marked bases sit under the marker-free /dev/shm base, so the marker they hold is the only one above them:
# below $WORK a pass could come from a .git at the ambient TMPDIR and hide a broken .jj half.
K2_BASE="${CLEAN_TMP:-$WORK}"
MARKED="$K2_BASE/tmp-marked"; mkdir -p "$MARKED/.git" "$MARKED/tmp"; MARKED_REAL="$(cd "$MARKED" && pwd -P)"
JJTMP="$K2_BASE/tmp-jj"; mkdir -p "$JJTMP/.jj" "$JJTMP/tmp"; JJ_REAL="$(cd "$JJTMP" && pwd -P)"
SEE_TMP='printf "%s\n" "${TMPDIR-<unset>}" > "$1"'
k2_run() { # k2_run <tag> [VAR=value ...] — one command through with-slot.sh that records its TMPDIR (tmpseen-<tag>)
    local tag="$1"; shift
    rm -f "$WORK/tmpseen-$tag"
    run_with "$tag" "${K2_ENV[@]}" "$@" bash "$WITH" sh -c "$SEE_TMP" _ "$WORK/tmpseen-$tag"
}
k2_seen() { cat "$WORK/tmpseen-$1" 2>/dev/null; }
k2_lines() { grep -c 'holds a .git or .jj above TMPDIR' "$WORK/out-$1"; }
# The clean base must really have no marker above it, or case b would blame the script for the machine.
k2_marker_free() { local d; d=$(cd "$1" 2>/dev/null && pwd -P) || { echo unresolvable; return; }
    while :; do { [ -e "$d/.git" ] || [ -e "$d/.jj" ]; } && { echo "marker at $d"; return; }; [ "$d" = / ] && break; d=$(dirname -- "$d"); done; echo yes; }
eq "the marker-free base has no .git or .jj at or above it" "$([ -n "$CLEAN_TMP" ] && k2_marker_free "$CLEAN_TMP" || echo "no clean base")" "yes"

k2_run k8 CODESCOUT_GATE_TMP_PREFLIGHT=on TMPDIR="$MARKED/tmp"
eq "a) below an empty .git, the command runs with the per-user /dev/shm TMPDIR" "$(k2_seen k8)" "$TMPK"
eq "a) the one line names the marker directory, the old and the new TMPDIR and the bug" \
    "$(grep -cF "with-slot.sh: $MARKED_REAL holds a .git or .jj above TMPDIR ($MARKED/tmp), which fails the tests that expect no repository above their temp dir; TMPDIR is now $TMPK for this command (bug 171ecb0b8c6ffdf8)." "$WORK/out-k8")" "1"
eq "a) and it is the only such line" "$(k2_lines k8)" "1"
eq "a) the directory is created mode 700 (mkdir -m, no chmod) and owned by this user" "$(stat -c '%a %u' "$TMPK" 2>/dev/null)" "700 $(id -u)"
k2_run k8b CODESCOUT_GATE_TMP_PREFLIGHT=on TMPDIR="$MARKED/tmp"
eq "a) a second run reuses the directory the same way" "$(k2_seen k8b)" "$TMPK"
k2_run k8c CODESCOUT_GATE_TMP_PREFLIGHT=on TMPDIR="$JJTMP/tmp"
eq "a) a .jj alone moves TMPDIR too" "$(k2_seen k8c)" "$TMPK"
eq "a) and the line names the .jj directory" "$(grep -cF "with-slot.sh: $JJ_REAL holds a .git or .jj above TMPDIR" "$WORK/out-k8c")" "1"
k2_run k8d CODESCOUT_GATE_TMP_PREFLIGHT=on TMPDIR="$MARKED/tmp" CARGO_TARGET_DIR="$WORK/mine-k2"
eq "a) a preset CARGO_TARGET_DIR (the early exec) gets it too" "$(k2_seen k8d)" "$TMPK"
eq "a) and prints the line once" "$(k2_lines k8d)" "1"
run_with k8e "${K2_ENV[@]}" TMPDIR="$MARKED/tmp" bash "$WITH" sh -c 'exit 7'
eq "a) the command's exit status still passes through" "$?" "7"
{ run_with k8f "${K2_ENV[@]}" TMPDIR="$MARKED/tmp" bash "$WITH" sh -c 'kill -TERM $$'; } 2>/dev/null
eq "a) and so does its death by signal (143)" "$?" "143"

k2_run k9 CODESCOUT_GATE_TMP_PREFLIGHT=on TMPDIR="$CLEAN_TMP"
eq "b) with no marker above it, TMPDIR is untouched" "$(k2_seen k9)" "$CLEAN_TMP"
eq "b) and no such line is printed" "$(k2_lines k9)" "0"
k2_run k9b CODESCOUT_GATE_TMP_PREFLIGHT=on TMPDIR="$CLEAN_TMP" CARGO_TARGET_DIR="$WORK/mine-k2"
eq "b) the same on the preset CARGO_TARGET_DIR path" "$(k2_seen k9b)|$(k2_lines k9b)" "$CLEAN_TMP|0"
k2_run k9c CODESCOUT_GATE_TMP_PREFLIGHT=on TMPDIR="$WORK/no-such-tmp-dir"
eq "b) a TMPDIR that cannot be resolved is left alone" "$(k2_seen k9c)|$(k2_lines k9c)" "$WORK/no-such-tmp-dir|0"

# The target is clean, but walking up the name passed as TMPDIR reaches the marker.
mkdir -p "$K2_BASE/symlink-target"
ln -s -- "$K2_BASE/symlink-target" "$MARKED/link-to-clean"
k2_run k9link TMPDIR="$MARKED/link-to-clean"
eq "b) a symlink out of a marked ancestor still moves TMPDIR" "$(k2_seen k9link)" "$TMPK"
eq "b) the redirect names the ancestor in the input path" \
    "$(grep -cF "$MARKED_REAL holds a .git or .jj above TMPDIR" "$WORK/out-k9link")" "1"

run_gate pflink sid-pflink CODESCOUT_GATE_TMP_PREFLIGHT=on TMPDIR="$MARKED/link-to-clean"; PF_LINK_RC=$?
eq "F3. the gate also refuses the marked symlink path" "$PF_LINK_RC" "2"
eq "F3. it names the ancestor in the input path" \
    "$(grep -cF "$MARKED_REAL holds a .git or .jj" "$WORK/out-pflink")" "1"
eq "F3. no cargo lane ran through the marked symlink path" \
    "$([ -e "$WORK/seen-pflink" ] && echo ran || echo none)" "none"

k2_run k10 CODESCOUT_GATE_TMP_PREFLIGHT=off TMPDIR="$MARKED/tmp"
eq "c) CODESCOUT_GATE_TMP_PREFLIGHT=off leaves TMPDIR untouched even with a marker" "$(k2_seen k10)" "$MARKED/tmp"
eq "c) and prints no such line" "$(k2_lines k10)" "0"
k2_run k10b CODESCOUT_GATE_TMP_PREFLIGHT=off TMPDIR="$MARKED/tmp" CARGO_TARGET_DIR="$WORK/mine-k2"
eq "c) the same on the preset CARGO_TARGET_DIR path" "$(k2_seen k10b)|$(k2_lines k10b)" "$MARKED/tmp|0"

# d) Refusals. Each leaves TMPDIR as it was, prints ONE line that says why (and still names the marker), and
# repairs nothing. Each uses a base of its own, so a case cannot inherit what another one left.
k2_stays() { # k2_stays <tag> <why-fragment> <desc> — TMPDIR unchanged, one warning line carrying the reason
    eq "d) $3: TMPDIR stays as it was" "$(k2_seen "$1")" "$MARKED/tmp"
    eq "d) $3: one warning line says why" "$(grep -cF "TMPDIR stays as it is: $2" "$WORK/out-$1")" "1"
    eq "d) $3: and no line claims a redirect" "$(grep -c 'TMPDIR is now' "$WORK/out-$1")" "0"
}
B1="$K2_BASE/base-mode"; mkdir -p "$B1"; mkdir -m 755 "$B1/codescout-targeted-tmp-$(id -u)"
k2_run kd1 CODESCOUT_WITH_SLOT_TMP_BASE="$B1" TMPDIR="$MARKED/tmp"
k2_stays kd1 "$B1/codescout-targeted-tmp-$(id -u) has mode 755, not 700" "a directory that exists with mode 755"
eq "d) and it is not repaired (no chmod)" "$(stat -c %a "$B1/codescout-targeted-tmp-$(id -u)")" "755"
# The link target is mode 755 so a chmod that followed the link would show (it would turn it into 700).
B2="$K2_BASE/base-link"; mkdir -p "$B2" "$K2_BASE/link-target"; chmod 755 "$K2_BASE/link-target"
ln -s "$K2_BASE/link-target" "$B2/codescout-targeted-tmp-$(id -u)"
k2_run kd2 CODESCOUT_WITH_SLOT_TMP_BASE="$B2" TMPDIR="$MARKED/tmp"
k2_stays kd2 "$B2/codescout-targeted-tmp-$(id -u) is a symlink" "a symlink to a directory"
eq "d) and the link's target is left as it was" "$(stat -c %a "$K2_BASE/link-target"):$(ls -A "$K2_BASE/link-target" | wc -l | tr -d ' ')" "755:0"
# A second link whose target is mode 700 and ours. The mode check would refuse it too (stat reports the link's
# own mode, 777), so this case does not prove the symlink branch is the only guard; it pins that branch's message.
B2B="$K2_BASE/base-link2"; mkdir -p "$B2B" "$K2_BASE/link-target2"; chmod 700 "$K2_BASE/link-target2"
ln -s "$K2_BASE/link-target2" "$B2B/codescout-targeted-tmp-$(id -u)"
k2_run kd2b CODESCOUT_WITH_SLOT_TMP_BASE="$B2B" TMPDIR="$MARKED/tmp"
k2_stays kd2b "$B2B/codescout-targeted-tmp-$(id -u) is a symlink" "a symlink to a private directory"
B5="$K2_BASE/base-file"; mkdir -p "$B5"; : > "$B5/codescout-targeted-tmp-$(id -u)"
k2_run kd7 CODESCOUT_WITH_SLOT_TMP_BASE="$B5" TMPDIR="$MARKED/tmp"
k2_stays kd7 "$B5/codescout-targeted-tmp-$(id -u) is not a directory" "the name exists as a regular file"
B3="$K2_BASE/no-such-base"
run_with kd3 "${K2_ENV[@]}" CODESCOUT_WITH_SLOT_TMP_BASE="$B3" TMPDIR="$MARKED/tmp" bash "$WITH" sh -c 'printf "%s\n" "$TMPDIR" > "$1"; exit 7' _ "$WORK/tmpseen-kd3"
eq "d) a base that does not exist: the command's exit status is unchanged" "$?" "7"
k2_stays kd3 "$B3 is absent or not writable" "a base that does not exist"
eq "d) and the base is not created" "$(state "$B3")" "gone"
B4="$MARKED/shm"; mkdir -p "$B4"
k2_run kd4 CODESCOUT_WITH_SLOT_TMP_BASE="$B4" TMPDIR="$MARKED/tmp"
k2_stays kd4 "$B4/codescout-targeted-tmp-$(id -u) has a .git or .jj above it too ($MARKED_REAL)" "a base with a marker above it"
k2_run kd5 CODESCOUT_WITH_SLOT_TMP_BASE= TMPDIR="$MARKED/tmp"
k2_stays kd5 "the redirect is switched off" "an empty base"
k2_run kd6 CODESCOUT_WITH_SLOT_TMP_BASE=off TMPDIR="$MARKED/tmp"
k2_stays kd6 "the redirect is switched off" "a base of off"
# A relative base would resolve against the caller's cwd. Each runs in a private, empty cwd and must leave it empty
# (with `.`, an unguarded script would make ./codescout-targeted-tmp-<uid> there and export it).
RELCWD="$K2_BASE/cwd-rel"; mkdir -p "$RELCWD"
WITH_CWD="$RELCWD" k2_run kd8 CODESCOUT_WITH_SLOT_TMP_BASE=rel TMPDIR="$MARKED/tmp"
k2_stays kd8 "rel is not an absolute path" "a relative base"
WITH_CWD="$RELCWD" k2_run kd9 CODESCOUT_WITH_SLOT_TMP_BASE=. TMPDIR="$MARKED/tmp"
k2_stays kd9 ". is not an absolute path" "a base of ."
eq "d) and neither made anything in the caller's cwd" "$(ls -A "$RELCWD" | wc -l | tr -d ' ')" "0"

echo "O. with-slot.sh --slot N leases exactly that slot, or refuses"
# bug f1162428494d0ad1: a repair meant for one tree was run in whichever slot happened to be
# free, and 17.6 GiB of the wrong one went.
POOL="$WORK/pool-o"; mkdir -p "$POOL/slot-0" "$POOL/slot-1"
run_with o1 bash "$WITH" --slot 1 sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-o1"
eq "a named slot is leased even when a lower one is free" "$(cat "$WORK/tdir-o1" 2>/dev/null)" "$POOL/slot-1"
if hold_lock o2 "$POOL/slot-0.lock"; then
    run_with o2 bash "$WITH" --slot 0 sh -c ': > "$1"' _ "$WORK/ran-o2"; eq "a held slot is refused with exit 2" "$?" "2"
    eq "and the command does not fall back to another slot" "$(state "$WORK/ran-o2")" "gone"
    eq "and the refusal names the slot" "$(grep -c 'slot-0 is held by another run' "$WORK/out-o2")" "1"
else
    no "the slot-0 holder took its lock" "it never did"
fi
rm -f "$WORK/hold-o2"
run_with o3 bash "$WITH" --slot 7 sh -c ': > "$1"' _ "$WORK/ran-o3"; eq "an absent slot is refused with exit 2" "$?" "2"
eq "and the command never runs" "$(state "$WORK/ran-o3")" "gone"
eq "and the pool grows no slot-7" "$(state "$POOL/slot-7.lock")" "gone"
run_with o4 bash "$WITH" --slot x sh -c ': > "$1"' _ "$WORK/ran-o4"; eq "a malformed slot is refused with exit 2" "$?" "2"
eq "and the command never runs" "$(state "$WORK/ran-o4")" "gone"
# `slot-0/../slot-1` is a directory that exists and a lock path that resolves, so only the
# whole-number check stands between a named slot and a path that names another one.
run_with o4b bash "$WITH" --slot '0/../slot-1' sh -c ': > "$1"' _ "$WORK/ran-o4b"; eq "a slot spelled as a path is refused with exit 2" "$?" "2"
eq "and the command never runs" "$(state "$WORK/ran-o4b")" "gone"
# slot-1 and not slot-0: the o2 holder above may not have released slot-0 yet, and a held
# slot is refused with the same exit 2, so a usage error here would pass for the wrong reason.
run_with o5 bash "$WITH" --slot 1; eq "--slot with no command is a usage error" "$?" "2"
eq "and it is the usage error, not a refusal of the slot" "$(grep -c 'wants a slot number and a command' "$WORK/out-o5")" "1"
run_with o6 CARGO_TARGET_DIR="$WORK/mine-o" bash "$WITH" --slot 1 sh -c ': > "$1"' _ "$WORK/ran-o6"
eq "--slot against a preset CARGO_TARGET_DIR is refused" "$?" "2"
eq "and says why" "$(grep -c 'contradicts the preset' "$WORK/out-o6")" "1"
eq "and the command never runs" "$(state "$WORK/ran-o6")" "gone"
: > "$WORK/hold-o7"
run_with o7 bash "$WITH" --slot 1 sh -c ': > "$1"; while [ -e "$2" ]; do sleep 0.1; done' _ \
    "$WORK/started-o7" "$WORK/hold-o7" & PO=$!; PIDS+=("$PO")
if wait_for "$WORK/started-o7"; then
    run_with o8 bash "$WITH" --slot 1 true; eq "a second --slot 1 while it runs is refused" "$?" "2"
else
    no "the named-slot command started" "it never did: $(cat "$WORK/out-o7")"
fi
rm -f "$WORK/hold-o7"; wait "$PO" 2>/dev/null

echo "L. a lease evicts a build script compiled for another checkout, and nothing else"
# bug f1162428494d0ad1. Cargo shares one compiled build script across checkouts and never
# reads the manifest dir baked into it, so a lessee can run a script built for someone else.
# The only owner field a slot carries is the `# env-dep:CARGO_MANIFEST_DIR=` line in the
# script's dep-info; the lease compares it with the lessee's git toplevel.
git init -q "$WORK/repo"
REPO="$WORK/repo"
# A compiled build script as cargo leaves it: its dep-info, the binary, and (when the third
# argument is `-`) no env-dep line at all, which is what a script that reads the variable at
# run time records.
script_for() { # script_for <slot dir> <name> <manifest dir | ->
    local d="$1/debug/build/$2"; mkdir -p "$d" "$1/debug/.fingerprint/$2"
    : > "$1/debug/.fingerprint/$2/build-script-build-script-build"
    { echo "$d/build_script_build-${2##*-}.d: build.rs"
      [ "$3" = - ] || echo "# env-dep:CARGO_MANIFEST_DIR=$3"; } > "$d/build_script_build-${2##*-}.d"
    : > "$d/build_script_build-${2##*-}"
}
fixture_l() { # fixture_l <slot dir>, stamped for the lessee: slot_evict_foreign_members then leaves the scripts alone
    mkdir -p "$1"; echo "$REPO" > "$1/.codescout-lessee"
    script_for "$1" own-1111     "$REPO"
    script_for "$1" member-2222  "$REPO/crates/codescout-embed"
    script_for "$1" sibling-3333 "$REPO.worktrees/other"
    script_for "$1" foreign-4444 "/elsewhere/checkout"
    script_for "$1" registry-5555 "$WORK/home/.cargo/registry/src/idx/libsqlite3-sys-0.37.0"
    script_for "$1" plain-6666   -
    # Cross-compiled layout: one level deeper, same rule.
    script_for "$1/x86_64-unknown-linux-gnu" triple-8888 "/elsewhere/checkout"
    # The same file name outside build/<pkg>-<hash> must never take its directory with it.
    mkdir -p "$1/debug/deps"
    echo "# env-dep:CARGO_MANIFEST_DIR=/elsewhere/checkout" > "$1/debug/deps/build_script_build-9999.d"
    : > "$1/debug/deps/neighbour.rlib"
    # The run unit's directory beside a foreign script's: only the compiled script goes.
    : > "$1/debug/build/foreign-4444/output"
}
slot_script() { state "$POOL/slot-0/debug/build/$1/build_script_build-${1##*-}.d"; }
POOL="$WORK/pool-l"; fixture_l "$POOL/slot-0"
run_gate l1 sid-l1
eq "a script compiled for another checkout is evicted" "$(slot_script foreign-4444)" "gone"
eq "and its whole build/<pkg>-<hash> directory goes with it" "$(state "$POOL/slot-0/debug/build/foreign-4444")" "gone"
eq "a script compiled for a sibling that merely shares the prefix is evicted" "$(slot_script sibling-3333)" "gone"
eq "a script compiled for the lessee's own tree is kept" "$(slot_script own-1111)" "kept"
eq "a script compiled for a workspace member under the lessee is kept" "$(slot_script member-2222)" "kept"
eq "a script in a --target <triple> layout is evicted too" \
    "$(state "$POOL/slot-0/x86_64-unknown-linux-gnu/debug/build/triple-8888")" "gone"
eq "the same file name outside build/<pkg>-<hash> is left alone" "$(state "$POOL/slot-0/debug/deps/build_script_build-9999.d")" "kept"
eq "and so is everything else in that directory" "$(state "$POOL/slot-0/debug/deps/neighbour.rlib")" "kept"
eq "a registry dependency's script is kept" "$(slot_script registry-5555)" "kept"
eq "a script that records no manifest dir is kept" "$(slot_script plain-6666)" "kept"
eq "the eviction is named on stderr, with the checkout it was compiled for" \
    "$(grep -c 'evicting .*foreign-4444.*compiled for /elsewhere/checkout' "$WORK/out-l1")" "1"
eq "and nothing else was reported" "$(grep -c 'evicting' "$WORK/out-l1")" "3"
run_gate l2 sid-l2
eq "a lease with nothing foreign to evict says nothing" "$(grep -c 'evicting' "$WORK/out-l2")" "0"

POOL="$WORK/pool-l3"; fixture_l "$POOL/slot-0"
script_for "$POOL/slot-0" cargohome-7777 "$WORK/cargohome/registry/src/idx/dep-1.0.0"
run_gate l3 sid-l3 CARGO_HOME="$WORK/cargohome"
eq "a script under \$CARGO_HOME is kept" "$(slot_script cargohome-7777)" "kept"
eq "and a path under the default ~/.cargo is no longer exempt once CARGO_HOME names another" \
    "$(slot_script registry-5555)" "gone"

POOL="$WORK/pool-l4"; fixture_l "$POOL/slot-0"
run_with l4 bash "$WITH" true
eq "with-slot.sh evicts on its lease too" "$(slot_script foreign-4444)" "gone"

POOL="$WORK/pool-l5"; fixture_l "$POOL/slot-0"; mkdir -p "$WORK/nogit"
WITH_CWD="$WORK/nogit" run_with l5 bash "$WITH" true
eq "outside a git tree there is no lessee, so nothing is evicted" "$(slot_script foreign-4444)" "kept"

POOL="$WORK/pool-l6"; fixture_l "$WORK/preset-l"
run_gate l6 sid-l6 CARGO_TARGET_DIR="$WORK/preset-l"
eq "a preset CARGO_TARGET_DIR is not ours to tend" \
    "$(state "$WORK/preset-l/debug/build/foreign-4444/build_script_build-4444.d")" "kept"

echo "N. the function's own edge cases, called directly"
POOLDIR="$(dirname "$GATE")"
POOL="$WORK/pool-n1"; fixture_l "$POOL/slot-0"
( . "$POOLDIR/slot-pool.sh"; slot_evict_foreign_build_scripts direct "$POOL/slot-0" "$REPO" "" ) 2>/dev/null
# An empty cargo-home would otherwise make the exemption `/*`, which matches every path and
# switches eviction off without a word, the way a mistyped ceiling would.
eq "an empty cargo-home does not exempt everything" "$(slot_script foreign-4444)" "gone"
eq "and the lessee's own script is still kept" "$(slot_script own-1111)" "kept"
POOL="$WORK/pool-n2"; fixture_l "$POOL/slot-0"
( . "$POOLDIR/slot-pool.sh"; slot_evict_foreign_build_scripts direct "$POOL/slot-0" "" "$WORK/home/.cargo" ) 2>/dev/null
eq "with no checkout nothing is evicted" "$(slot_script foreign-4444)$(slot_script sibling-3333)" "keptkept"
# The command's stdout is the command's: with-slot.sh sits in front of things like
# `cargo metadata | jq`, so a lease may speak only on stderr.
POOL="$WORK/pool-n3"; fixture_l "$POOL/slot-0"
scrub_ram_env
got="$( cd "$WORK/repo" && env -u CARGO_TARGET_DIR -u CARGO_HOME "${SCRUB[@]}" HOME="$WORK/home" PATH="$WORK/bin:$PATH" \
    CODESCOUT_GATE_POOL="$POOL" CODESCOUT_GATE_RAM_MEMINFO="$MEMINFO_HOST" bash "$WITH" echo hi 2>/dev/null )"
eq "an eviction is reported on stderr only" "$got" "hi"
eq "and the eviction did happen in that run" "$(slot_script foreign-4444)" "gone"

echo "M. with real cargo, the second checkout builds from its own tree"
# Everything above reads a fixture. This is the half only cargo can answer: that removing
# the directory makes cargo compile the script again, and that cargo would otherwise have
# run the first checkout's. Tree B's build.rs is older than anything in the slot, which is a
# checkout whose build.rs has not changed in a while.
REAL_CARGO="$(PATH="$PATH" command -v cargo)"
if [ -z "$REAL_CARGO" ]; then
    echo "  SKIP  no cargo on PATH"
else
    toy() { # toy <dir> <marker>
        mkdir -p "$1/src"
        printf '[package]\nname = "probe"\nversion = "0.0.0"\nedition = "2021"\nbuild = "build.rs"\n\n[workspace]\n' > "$1/Cargo.toml"
        printf 'fn main() {\n    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/marker.txt");\n    let s = std::fs::read_to_string(p).unwrap_or_else(|e| panic!("read {p}: {e}"));\n    println!("cargo:rustc-env=MARK={}", s.trim());\n}\n' > "$1/build.rs"
        printf 'fn main() { println!("{}", env!("MARK")); }\n' > "$1/src/main.rs"
        echo "$2" > "$1/marker.txt"
        git init -q "$1"
    }
    toy "$WORK/toy-a" marker-A; toy "$WORK/toy-b" marker-B
    touch -d 2020-01-01 "$WORK/toy-b/build.rs"
    POOL="$WORK/pool-m"
    # HOME points at the temp dir, so hand rustup and cargo the real ones.
    real() { WITH_CWD="$1" run_with "$2" CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" \
        RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" PATH="$PATH" \
        bash "$WITH" cargo run --offline -q; }
    real "$WORK/toy-a" m1
    eq "control: tree A prints its own marker" "$(grep -c '^marker-A$' "$WORK/out-m1")" "1"
    real "$WORK/toy-b" m2
    eq "tree B, leasing A's slot, prints its own marker" "$(grep -c '^marker-B$' "$WORK/out-m2")" "1"
    eq "and not A's" "$(grep -c 'marker-A' "$WORK/out-m2")" "0"
fi

echo "P. a lease evicts the workspace crates another checkout compiled, and nothing else"
# Cargo hashes a workspace member by its path relative to the workspace root, so every
# checkout of a repository shares one fingerprint per unit, and it trusts that fingerprint
# when the lessee's files are no newer than the other checkout's dep-info. The owner field
# a slot lacks is the `.codescout-lessee` stamp the lease writes (2026-10-16, E0432 on a
# module the source declares). Cases P-R pin which units go, when, and what the stamp does;
# Q is the half only cargo can answer.
unit_p() { # unit_p <slot dir> <crate> <hash> <first source>
    local d="$1/debug"; mkdir -p "$d/deps" "$d/.fingerprint/$2-$3"
    echo "$d/deps/${2//-/_}-$3.d: $4" > "$d/deps/${2//-/_}-$3.d"
    : > "$d/.fingerprint/$2-$3/lib-$2"
}
# A package's build-script units, as cargo leaves them: the compile unit and the run unit have
# DIFFERENT hashes, neither has a deps/*.d, and the run unit's OUT_DIR is build/<pkg>-<hash>/out.
bs_p() { # bs_p <slot dir> <package> <compile hash> <run hash>
    local d="$1/debug"
    mkdir -p "$d/.fingerprint/$2-$3" "$d/.fingerprint/$2-$4" "$d/build/$2-$3" "$d/build/$2-$4/out"
    : > "$d/.fingerprint/$2-$3/build-script-build-script-build"
    : > "$d/.fingerprint/$2-$3/build-script-build-script-build.json"
    : > "$d/.fingerprint/$2-$4/run-build-script-build-script-build"
    : > "$d/.fingerprint/$2-$4/run-build-script-build-script-build.json"
    : > "$d/build/$2-$4/out/server_instructions.md"
}
fixture_p() { # fixture_p <slot dir>
    unit_p "$1" codescout-embed aaaa111122223333 crates/codescout-embed/src/lib.rs
    unit_p "$1" codescout bbbb111122223333 src/lib.rs
    unit_p "$1" serde cccc111122223333 "$WORK/home/.cargo/registry/src/idx/serde-1.0.0/src/lib.rs"
    # A foreign member under a --target <triple> layout: same rule, one level deeper.
    unit_p "$1/x86_64-unknown-linux-gnu" codescout-embed dddd111122223333 crates/codescout-embed/src/lib.rs
    # A path dependency outside the workspace lists an absolute source that is not the registry's.
    unit_p "$1" outside eeee999922223333 /elsewhere/outside/src/lib.rs
    bs_p "$1" codescout eeee111122223333 ffff111122223333
    bs_p "$1" serde 9999aaaabbbbcccc 8888aaaabbbbcccc
}
fp_p() { state "$POOL/slot-0/debug/.fingerprint/$1"; }
bd_p() { state "$POOL/slot-0/debug/build/$1"; }
POOL="$WORK/pool-p1"; fixture_p "$POOL/slot-0"
run_gate p1 sid-p1
eq "a tree with no recorded lessee has its workspace crates evicted" "$(fp_p codescout-embed-aaaa111122223333)" "gone"
eq "the root crate too" "$(fp_p codescout-bbbb111122223333)" "gone"
eq "a path dependency outside the workspace and the registry too" "$(fp_p outside-eeee999922223333)" "gone"
eq "a registry dependency is kept" "$(fp_p serde-cccc111122223333)" "kept"
eq "its dep-info is kept" "$(state "$POOL/slot-0/debug/deps/codescout_embed-aaaa111122223333.d")" "kept"
eq "a member under a --target <triple> layout is evicted" \
    "$(state "$POOL/slot-0/x86_64-unknown-linux-gnu/debug/.fingerprint/codescout-embed-dddd111122223333")" "gone"
# The build-script units carry no deps/*.d, so only the package name leads to them. Without
# them cargo reruns no build script, and OUT_DIR keeps the other checkout's files.
eq "an evicted package's build-script COMPILE unit is evicted" "$(fp_p codescout-eeee111122223333)" "gone"
eq "an evicted package's build-script RUN unit is evicted" "$(fp_p codescout-ffff111122223333)" "gone"
eq "and the run unit's OUT_DIR goes with it" "$(bd_p codescout-ffff111122223333)" "gone"
eq "and the compiled script's directory" "$(bd_p codescout-eeee111122223333)" "gone"
eq "a registry package's build-script units are kept" "$(fp_p serde-9999aaaabbbbcccc)$(fp_p serde-8888aaaabbbbcccc)" "keptkept"
eq "and its OUT_DIR" "$(bd_p serde-8888aaaabbbbcccc/out)" "kept"
eq "the lessee is recorded" "$(cat "$POOL/slot-0/.codescout-lessee" 2>/dev/null)" "$REPO"
eq "the eviction is ONE line, naming the count and the checkout it was for" \
    "$(grep -c "evicted 6 compiled units of workspace crates .*last leased for no recorded checkout, not for $REPO" "$WORK/out-p1")" "1"
eq "and nothing else was reported" "$(grep -c 'evict' "$WORK/out-p1")" "1"
# Same checkout again: its own edits bump its own mtimes, so cargo's rule is sound there and
# a rebuild on every lease would throw the warm slot away.
fixture_p "$POOL/slot-0"
run_gate p2 sid-p2
eq "the same checkout leasing again evicts nothing" "$(fp_p codescout-embed-aaaa111122223333)$(fp_p codescout-ffff111122223333)" "keptkept"
eq "and says nothing" "$(grep -c 'evict' "$WORK/out-p2")" "0"
echo "/elsewhere/checkout" > "$POOL/slot-0/.codescout-lessee"
run_gate p3 sid-p3
eq "a tree stamped for another checkout is evicted" "$(fp_p codescout-embed-aaaa111122223333)" "gone"
eq "and re-stamped for this one" "$(cat "$POOL/slot-0/.codescout-lessee" 2>/dev/null)" "$REPO"

POOL="$WORK/pool-p4"; fixture_p "$POOL/slot-0"
run_with p4 bash "$WITH" true
eq "with-slot.sh evicts on its lease too" "$(fp_p codescout-embed-aaaa111122223333)" "gone"
POOL="$WORK/pool-p5"; fixture_p "$POOL/slot-0"
WITH_CWD="$WORK/nogit" run_with p5 bash "$WITH" true
eq "outside a git tree there is no lessee, so nothing is evicted" "$(fp_p codescout-embed-aaaa111122223333)" "kept"
eq "and none is recorded" "$([ -e "$POOL/slot-0/.codescout-lessee" ] && echo stamped || echo none)" "none"
# A stale stamp would let a build under THIS lease write units the stamped owner then trusts.
POOL="$WORK/pool-p5b"; fixture_p "$POOL/slot-0"; echo "$REPO" > "$POOL/slot-0/.codescout-lessee"
WITH_CWD="$WORK/nogit" run_with p5b bash "$WITH" true
eq "a lease with no lessee removes the previous owner's stamp" \
    "$([ -e "$POOL/slot-0/.codescout-lessee" ] && echo stamped || echo none)" "none"
eq "and still evicts nothing" "$(fp_p codescout-embed-aaaa111122223333)" "kept"
POOL="$WORK/pool-p6"; fixture_p "$POOL/slot-0"
run_gate p6 sid-p6 CARGO_HOME="$WORK/cargohome"
eq "a path under the default ~/.cargo is no longer exempt once CARGO_HOME names another" "$(fp_p serde-cccc111122223333)" "gone"
POOL="$WORK/pool-p7"; fixture_p "$WORK/preset-p"
run_gate p7 sid-p7 CARGO_TARGET_DIR="$WORK/preset-p"
eq "a preset CARGO_TARGET_DIR is not ours to tend" \
    "$(state "$WORK/preset-p/debug/.fingerprint/codescout-embed-aaaa111122223333")" "kept"
POOL="$WORK/pool-p8"; fixture_p "$POOL/slot-0"
CARGO_HOME="$WORK/not-the-default" run_gate p8 sid-p8
eq "an exported CARGO_HOME does not leak into the suite's leases" "$(fp_p serde-cccc111122223333)" "kept"

echo "P2. the target layout of cargo 1.101, and one that nobody has seen yet"
# Cargo 1.101 writes no `deps/` and no `.fingerprint/`: each unit is `<profile>/build/<package>/<hash>/`, with its
# `fingerprint/`, its `out/` (the dep-info too) and, for a build script's run, `run/`. Read off trees that cargo
# 1.101.0 built on 2026-12-30. The evictions looked for the old directories only, found none and said nothing.
unit_n() { # unit_n <slot dir> <package> <hash> <dep-info name | -> [first source]
    local d="$1/debug/build/$2/$3"; mkdir -p "$d/fingerprint" "$d/out"; : > "$1/debug/.cargo-lock"
    : > "$d/fingerprint/invoked.timestamp"
    [ "$4" = - ] || echo "$d/out/$4.d: $5" > "$d/out/$4.d"
}
script_n() { # script_n <slot dir> <package> <compile hash> <run hash> <source dir> <manifest dir> [script name]
    local s="${7:-build_script_build}"
    unit_n "$1" "$2" "$3" "$s" "$5/build.rs"
    echo "# env-dep:CARGO_MANIFEST_DIR=$6" >> "$1/debug/build/$2/$3/out/$s.d"
    unit_n "$1" "$2" "$4" -; mkdir -p "$1/debug/build/$2/$4/run"
    # What a build script leaves in OUT_DIR is its own: a C compiler's dep-info there names no owner.
    echo "$1/debug/build/$2/$4/out/sqlite3.d: sqlite3.c" > "$1/debug/build/$2/$4/out/sqlite3.d"
}
REG_N="$WORK/home/.cargo/registry/src/idx"
fixture_n() { # fixture_n <slot dir>
    unit_n "$1" codescout-embed a1 codescout_embed-a1 crates/codescout-embed/src/lib.rs
    unit_n "$1" codescout b1 codescout-b1 src/lib.rs
    unit_n "$1" codescout b2 codescout src/main.rs
    unit_n "$1" codescout b3 -
    script_n "$1" codescout b4 b5 . "$REPO"
    unit_n "$1" outside c1 outside-c1 /elsewhere/outside/src/lib.rs
    # A member with the name of a registry crate. The directory holds the units of both.
    unit_n "$1" twin c2 twin-c2 crates/twin/src/lib.rs
    unit_n "$1" twin c3 twin-c3 "$REG_N/twin-1.0.0/src/lib.rs"
    unit_n "$1" serde d1 serde-d1 "$REG_N/serde-1.0.0/src/lib.rs"
    script_n "$1" serde d2 d3 "$REG_N/serde-1.0.0" "$REG_N/serde-1.0.0"
    unit_n "$1" serde d4 -
    unit_n "$1/x86_64-unknown-linux-gnu" codescout-embed e1 codescout_embed-e1 crates/codescout-embed/src/lib.rs
    unit_n "$1/x86_64-unknown-linux-gnu" serde e2 serde-e2 "$REG_N/serde-1.0.0/src/lib.rs"
    mkdir -p "$1/debug/incremental/codescout-abc" "$1/debug/examples" "$1/doc/release/all" "$1/tmp/debug/keep"
}
un_p() { state "$POOL/slot-0/debug/build/$1"; }
POOL="$WORK/pool-p21"; fixture_n "$POOL/slot-0"
run_gate p21 sid-p21
eq "P2 a member's units are evicted" "$(un_p codescout-embed/a1)$(un_p codescout/b1)" "gonegone"
eq "P2 so is a binary, whose dep-info carries no hash" "$(un_p codescout/b2)" "gone"
eq "P2 so is a member's unit with no dep-info (rustdoc)" "$(un_p codescout/b3)" "gone"
eq "P2 so are its build script and the OUT_DIR of the script's run" "$(un_p codescout/b4)$(un_p codescout/b5)" "gonegone"
eq "P2 so is a path dependency outside the workspace" "$(un_p outside/c1)" "gone"
eq "P2 so is a package whose name a registry crate has too" "$(un_p twin)" "gone"
eq "P2 a registry dependency is kept, its build script and that script's OUT_DIR too" \
    "$(un_p serde/d1)$(un_p serde/d2)$(un_p serde/d3/out/sqlite3.d)$(un_p serde/d4)" "keptkeptkeptkept"
eq "P2 the same under a --target <triple> layout" \
    "$(state "$POOL/slot-0/x86_64-unknown-linux-gnu/debug/build/codescout-embed")$(state "$POOL/slot-0/x86_64-unknown-linux-gnu/debug/build/serde/e2")" "gonekept"
eq "P2 the incremental state of the old lessee goes" "$(state "$POOL/slot-0/debug/incremental")" "gone"
eq "P2 what is not a profile directory stays" "$(state "$POOL/slot-0/doc/release/all")$(state "$POOL/slot-0/tmp/debug/keep")" "keptkept"
eq "P2 the eviction is ONE line with the count of the units" \
    "$(grep -c "evicted 10 compiled units of workspace crates .*no recorded checkout, not for $REPO" "$WORK/out-p21")$(grep -c evict "$WORK/out-p21")" "11"
fixture_n "$POOL/slot-0"; run_gate p22 sid-p22
eq "P2 the same checkout leasing again evicts nothing and says nothing" \
    "$(un_p codescout-embed/a1)$(un_p codescout/b5)$(state "$POOL/slot-0/debug/incremental")$(grep -c evict "$WORK/out-p22")" "keptkeptkept0"

# The checkout is the stamped one here, so only slot_evict_foreign_build_scripts can remove a script.
POOL="$WORK/pool-p23"; mkdir -p "$POOL/slot-0"; echo "$REPO" > "$POOL/slot-0/.codescout-lessee"
script_n "$POOL/slot-0" own f1 f2 . "$REPO"; script_n "$POOL/slot-0" foreign f3 f4 . /elsewhere/checkout
script_n "$POOL/slot-0" renamed f5 f6 . /elsewhere/checkout build_script_main
script_n "$POOL/slot-0" serde d2 d3 "$REG_N/serde-1.0.0" "$REG_N/serde-1.0.0"
script_n "$POOL/slot-0/x86_64-unknown-linux-gnu" foreign f7 f8 . /elsewhere/checkout
script_for "$POOL/slot-0" oldstyle-7777 /elsewhere/checkout
mv "$POOL/slot-0/debug/build/oldstyle-7777/build_script_build-7777.d" "$POOL/slot-0/debug/build/oldstyle-7777/build_script_main-7777.d"
run_gate p23 sid-p23
eq "P2 a build script compiled for another checkout is evicted, whatever its file is called" "$(un_p foreign/f3)$(un_p renamed/f5)" "gonegone"
eq "P2 only that unit of the package" "$(un_p foreign/f4)" "kept"
eq "P2 also under a --target <triple> layout" "$(state "$POOL/slot-0/x86_64-unknown-linux-gnu/debug/build/foreign/f7")" "gone"
eq "P2 the lessee's own script and a registry script are kept" "$(un_p own/f1)$(un_p serde/d2)" "keptkept"
eq "P2 the old layout finds a renamed script too" "$(un_p oldstyle-7777)" "gone"
eq "P2 each one is named with its checkout" "$(grep -c 'evicting .*compiled for /elsewhere/checkout' "$WORK/out-p23")" "4"

# A slot keeps its tree when the pin moves, so both layouts stand in one profile directory.
POOL="$WORK/pool-p24"; fixture_p "$POOL/slot-0"; fixture_n "$POOL/slot-0"
mkdir -p "$WORK/p24-away/units/a1"; ln -s "$WORK/p24-away" "$POOL/slot-0/release"
run_gate p24 sid-p24
eq "P2 both layouts in one tree: the foreign units of each go" "$(fp_p codescout-embed-aaaa111122223333)$(bd_p codescout-ffff111122223333)$(un_p codescout/b1)" "gonegonegone"
eq "P2 and the registry units of each stay" "$(fp_p serde-cccc111122223333)$(bd_p serde-8888aaaabbbbcccc/out)$(un_p serde/d1)" "keptkeptkept"

# The next layout. What names no owner is nobody's: it goes, and one line says that the script cannot read it.
POOL="$WORK/pool-p25"; fixture_p "$POOL/slot-0"; fixture_n "$POOL/slot-0"
mkdir -p "$POOL/slot-0/debug/units/codescout/a1" "$POOL/slot-0/debug/.store/a1" "$POOL/slot-0/debug/build/newshape/x/y" "$POOL/slot-0/debug/.fingerprint/codescout-0123456789abcdef"
: > "$POOL/slot-0/debug/.fingerprint/codescout-0123456789abcdef/example-probe"
unit_n "$POOL/slot-0" nosource a1 nosource-a1 x; echo "not a dep-info" > "$POOL/slot-0/debug/build/nosource/a1/out/nosource-a1.d"
# A member that never compiled (its build failed, or only rustdoc ran): its build script is its one unit with a source.
script_for "$POOL/slot-0" lone-4321 "$REPO"; bs_p "$POOL/slot-0" lone 4321 8765
script_for "$POOL/slot-0" regscript-4322 -; bs_p "$POOL/slot-0" regscript 4322 8766
sed -i "s|: build.rs|: $REG_N/regscript-1.0.0/build.rs|" "$POOL/slot-0/debug/build/regscript-4322/build_script_build-4322.d"
run_gate p25 sid-p25
eq "P2 an unknown directory of a profile is evicted, a hidden one too" "$(state "$POOL/slot-0/debug/units")$(state "$POOL/slot-0/debug/.store")" "gonegone"
eq "P2 so is a package in build/ whose units name no source" "$(un_p newshape)$(un_p nosource)" "gonegone"
eq "P2 so are the build script of a member that has no other unit, its run and its OUT_DIR" \
    "$(fp_p lone-4321)$(fp_p lone-8765)$(bd_p lone-4321)$(bd_p lone-8765)" "gonegonegonegone"
eq "P2 those of such a registry crate stay" "$(fp_p regscript-4322)$(bd_p regscript-8766/out)" "keptkept"
eq "P2 so is a unit of .fingerprint/ with no dep-info in deps/ (an example, rustdoc)" "$(fp_p codescout-0123456789abcdef)" "gone"
eq "P2 the known registry units stay" "$(fp_p serde-cccc111122223333)$(fp_p serde-9999aaaabbbbcccc)$(un_p serde/d1)$(state "$POOL/slot-0/debug/examples")" "keptkeptkeptkept"
eq "P2 one line names the unknown directories" "$(grep -c 'evicted .*debug/units.*debug/.store\|evicted .*debug/.store.*debug/units' "$WORK/out-p25")" "1"

# Which directories are a profile: one mark of either layout is enough, and so is the name alone.
POOL="$WORK/pool-p26"; mkdir -p "$POOL/slot-0" "$WORK/p26-away"
unit_p "$WORK/p26" codescout aaaa111122223333 src/lib.rs; mv "$WORK/p26/debug" "$POOL/slot-0/oldmark"
unit_n "$WORK/p26" codescout a1 codescout-a1 src/lib.rs; cp -r "$WORK/p26/debug" "$WORK/p26-away/debug"; mv "$WORK/p26/debug" "$POOL/slot-0/newmark"
mkdir -p "$POOL/slot-0/release/units/a1" "$POOL/slot-0/flycheck0/units/a1" "$POOL/slot-0/criterion/debug/report"
mkdir "$POOL/slot-0/x86_64-unknown-linux-gnu"; ln -s "$WORK/p26-away/debug" "$POOL/slot-0/x86_64-unknown-linux-gnu/linked"
run_gate p26 sid-p26
eq "P2 a custom profile is found by the mark of either layout" \
    "$(state "$POOL/slot-0/oldmark/.fingerprint/codescout-aaaa111122223333")$(state "$POOL/slot-0/newmark/build/codescout")" "gonegone"
eq "P2 and release by its name" "$(state "$POOL/slot-0/release/units")" "gone"
eq "P2 a directory with no mark is no profile, and a link is not followed" \
    "$(state "$POOL/slot-0/flycheck0/units")$(state "$POOL/slot-0/criterion/debug/report")$(state "$WORK/p26-away/debug/build/codescout/a1")" "keptkeptkept"
mkdir -p "$POOL/slot-0/debug/units/a"; run_gate p27 sid-p27
eq "P2 the same checkout keeps an unknown directory: it is its own" "$(state "$POOL/slot-0/debug/units")" "kept"

eq "P2 a release directory that is a link is not followed" "$(state "$WORK/p24-away/units/a1")" "kept"

echo "Q. with real cargo, the second checkout builds from its own tree"
# The half only cargo can answer. Tree B is a checkout whose sources have not changed in a
# while: everything in it is OLDER than A's build, except where a merge touched it. Without the
# eviction cargo trusts A's compiled units for B's crates.
if [ -z "$REAL_CARGO" ]; then
    echo "  SKIP  no cargo on PATH"
else
    # HOME points at the temp dir, so hand rustup and cargo the real ones.
    realc() { # realc <cwd> <tag> <cargo args...>
        WITH_CWD="$1" run_with "$2" CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" \
            RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" PATH="$PATH" bash "$WITH" cargo "${@:3}"; }
    # q1-q3: a member crate whose output differs between the trees.
    ws() { # ws <dir> <marker>
        mkdir -p "$1/emb/src" "$1/src"
        printf '[package]\nname = "probe"\nversion = "0.0.0"\nedition = "2021"\n\n[dependencies]\nemb = { path = "emb" }\n\n[workspace]\nmembers = ["emb"]\n' > "$1/Cargo.toml"
        printf '[package]\nname = "emb"\nversion = "0.0.0"\nedition = "2021"\n' > "$1/emb/Cargo.toml"
        printf 'pub fn mark() -> &'"'"'static str { "%s" }\n' "$2" > "$1/emb/src/lib.rs"
        printf 'fn main() { println!("{}", emb::mark()); }\n' > "$1/src/main.rs"
        git init -q "$1"
    }
    ws "$WORK/ws-a" member-A; ws "$WORK/ws-b" member-B
    touch -d 2020-01-01 "$WORK/ws-b/emb/src/lib.rs" "$WORK/ws-b/src/main.rs" "$WORK/ws-b/emb/Cargo.toml" "$WORK/ws-b/Cargo.toml"
    POOL="$WORK/pool-q"
    realc "$WORK/ws-a" q1 run --offline -q
    eq "control: tree A prints its own member" "$(grep -c '^member-A$' "$WORK/out-q1")" "1"
    realc "$WORK/ws-b" q2 run --offline -q
    eq "tree B, leasing A's slot, prints its own member" "$(grep -c '^member-B$' "$WORK/out-q2")" "1"
    eq "and not A's" "$(grep -c 'member-A' "$WORK/out-q2")" "0"

    # q4-q5: a build script writing into OUT_DIR from its own tree's file, the shape of
    # build.rs's include_str! of server_instructions.md. The run unit has no deps/*.d.
    bs() { # bs <dir> <marker>
        mkdir -p "$1/src"
        printf '[package]\nname = "bsprobe"\nversion = "0.0.0"\nedition = "2021"\n\n[workspace]\n' > "$1/Cargo.toml"
        printf 'fn main() {\n    let d = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());\n    let s = std::fs::read_to_string(d.join("marker.txt")).unwrap();\n    std::fs::write(std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("m.txt"), s.trim()).unwrap();\n    println!("cargo:rerun-if-changed=marker.txt");\n    println!("cargo:rerun-if-changed=build.rs");\n}\n' > "$1/build.rs"
        printf 'fn main() { println!("{}", include_str!(concat!(env!("OUT_DIR"), "/m.txt"))); }\n' > "$1/src/main.rs"
        echo "$2" > "$1/marker.txt"
        git init -q "$1"
    }
    bs "$WORK/bs-a" marker-A; bs "$WORK/bs-b" marker-B
    find "$WORK/bs-b" -path '*/.git' -prune -o -type f -exec touch -d 2020-01-01 {} +
    POOL="$WORK/pool-q2"
    realc "$WORK/bs-a" q4 run --offline -q
    eq "control: tree A's build script writes A's marker into OUT_DIR" "$(grep -c '^marker-A$' "$WORK/out-q4")" "1"
    realc "$WORK/bs-b" q5 run --offline -q
    eq "tree B, leasing A's slot, gets its own OUT_DIR contents" "$(grep -c '^marker-B$' "$WORK/out-q5")" "1"
    eq "and not A's" "$(grep -c 'marker-A' "$WORK/out-q5")" "0"

    # The same when tree A never compiled its crate: rustdoc runs the build script and writes no dep-info.
    POOL="$WORK/pool-q2d"
    realc "$WORK/bs-a" q4d doc --offline -q
    eq "control: tree A documented its crate, so its build script ran" "$(find "$POOL/slot-0" -name m.txt -exec cat {} +)" "marker-A"
    realc "$WORK/bs-b" q5d run --offline -q
    eq "tree B gets its own OUT_DIR contents after A's cargo doc" "$(grep '^marker-' "$WORK/out-q5d")" "marker-B"

    # Q5: M, Q and q4 again with `stable`, when it is there and writes the layout of cargo 1.101.
    q5_stable() { # q5_stable <cwd> <tag>
        WITH_CWD="$1" run_with "$2" CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" \
            RUSTUP_TOOLCHAIN=stable PATH="$PATH" bash "$WITH" cargo run --offline -q; }
    Q5_MINOR="$(rustup toolchain list 2>/dev/null | grep -q '^stable-' && RUSTUP_TOOLCHAIN=stable cargo --version | cut -d. -f2)"
    if [ "${Q5_MINOR:-0}" -lt 101 ]; then
        echo "  SKIP  Q5: no stable toolchain with cargo 1.101 or later"
    else
        for t in toy:marker ws:member bs:marker; do
            POOL="$WORK/pool-q5-${t%:*}"
            q5_stable "$WORK/${t%:*}-a" "q5a"; q5_stable "$WORK/${t%:*}-b" "q5b"
            eq "Q5 ${t%:*}: each checkout runs its own code" "$(cat "$WORK/out-q5a" "$WORK/out-q5b" | grep -o "^${t#*:}-[AB]$" | tr '\n' ' ')" "${t#*:}-A ${t#*:}-B "
            eq "Q5 ${t%:*}: control: the tree has the new layout" "$(state "$POOL/slot-0/debug/.fingerprint")" "gone"
        done
    fi

    # q6-q7: the 2026-10-16 failure. B's member gains a module and a lib-test unit. Only the
    # member's NEW unit is dirty, so cargo prints `Compiling emb` and then links the binary
    # against A's stale lib unit: E0432 on a module B's source declares.
    ceil() { # ceil <dir> <with-module 0|1>
        mkdir -p "$1/emb/src" "$1/src"
        printf '[package]\nname = "probe"\nversion = "0.0.0"\nedition = "2021"\n\n[dependencies]\nemb = { path = "emb" }\n\n[workspace]\nmembers = ["emb"]\n' > "$1/Cargo.toml"
        printf '[package]\nname = "emb"\nversion = "0.0.0"\nedition = "2021"\n' > "$1/emb/Cargo.toml"
        if [ "$2" = 1 ]; then
            printf 'pub mod ceiling;\npub fn mark() -> u32 { 1 }\n#[cfg(test)] mod t { #[test] fn x() {} }\n' > "$1/emb/src/lib.rs"
            printf 'pub fn judge() -> u32 { 7 }\n' > "$1/emb/src/ceiling.rs"
            printf 'use emb::ceiling::judge;\nfn main() { println!("{}", judge() + emb::mark()); }\n' > "$1/src/main.rs"
        else
            printf 'pub fn mark() -> u32 { 1 }\n#[cfg(test)] mod t { #[test] fn x() {} }\n' > "$1/emb/src/lib.rs"
            printf 'fn main() { println!("{}", emb::mark()); }\n' > "$1/src/main.rs"
        fi
        git init -q "$1"
    }
    ceil "$WORK/ce-a" 0; ceil "$WORK/ce-b" 1
    find "$WORK/ce-b" -path '*/.git' -prune -o -type f -exec touch -d 2020-01-01 {} +
    POOL="$WORK/pool-q3"
    realc "$WORK/ce-a" q6 build --offline -q
    sleep 1; touch "$WORK/ce-b/src/main.rs"
    realc "$WORK/ce-b" q7 test --offline --workspace --no-run; rc=$?
    eq "tree B's test build, leasing A's slot, does not hit E0432 on its own module" "$(grep -c 'E0432' "$WORK/out-q7")" "0"
    eq "and succeeds" "$rc" "0"
fi

echo "Q2. one lease, cargo in two checkouts: each builds from its own tree"
# The lessee stamp named the checkout of the leasing command, so a `cd` between two cargo runs gave the second
# checkout the first one's test binary, printed as a green verdict (friction 2026-12-28). A leased command that is not
# cargo itself therefore finds scripts/slot-bin/cargo first on PATH.
SLOTBIN="$(dirname "$GATE")/slot-bin"
WORKP="$(cd "$WORK" && pwd -P)" # git names a toplevel by its physical path
if [ -z "$REAL_CARGO" ]; then
    echo "  SKIP  no cargo on PATH"
else
    q2_run() { # q2_run <tag> <script> — the script runs in qa, under one lease, with real cargo
        WITH_CWD="$WORK/qa" run_with "$1" CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" \
            RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" PATH="$PATH" bash "$WITH" bash -c "$2"; }
    q2_seen() { grep -oE 'only_in_q[ab]' "$WORK/out-$1" | tr '\n' ' '; }
    for t in qa qb; do
        mkdir -p "$WORK/$t/src"
        printf '[package]\nname = "qprobe"\nversion = "0.0.0"\nedition = "2021"\n\n[workspace]\n' > "$WORK/$t/Cargo.toml"
        printf '#[test] fn only_in_%s() {}\n' "$t" > "$WORK/$t/src/lib.rs"
        git init -q "$WORK/$t"
        find "$WORK/$t" -path '*/.git' -prune -o -type f -exec touch -d 2020-01-01 {} +
    done
    POOL="$WORK/pool-q21"
    q2_run q21 'cargo test --offline; cd ../qb; cargo test --offline; cd ../qa; cargo test --offline'
    eq "each run of A, B, A in one lease runs its own tree's test" "$(q2_seen q21)" "only_in_qa only_in_qb only_in_qa "
    eq "each change of checkout is one line that names both trees" \
        "$(grep -c "last leased for $WORKP/qa, not for $WORKP/qb\|last leased for $WORKP/qb, not for $WORKP/qa" "$WORK/out-q21")" "2"
    POOL="$WORK/pool-q22"
    q2_run q22 'cd ../qb; cargo test --offline'
    q2_run q22b 'cargo test --offline'
    eq "control: a lease from A builds B after a cd" "$(q2_seen q22)" "only_in_qb "
    eq "the next lease from A runs A's test, not B's" "$(q2_seen q22b)" "only_in_qa "
    q2_run q22c 'cd ../qb; cargo test --offline'
    WITH_CWD="$WORK/qa" run_with q22d CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" \
        PATH="$PATH" bash "$WITH" cargo test --offline
    eq "and so does a lease of cargo itself" "$(q2_seen q22d)" "only_in_qa "
    POOL="$WORK/pool-q23"
    q2_run q23 'cargo test --offline; cargo test --offline --manifest-path ../qb/Cargo.toml; cd ..; cargo test --offline --manifest-path=qa/Cargo.toml'
    eq "--manifest-path names the checkout, in both forms" "$(q2_seen q23)" "only_in_qa only_in_qb only_in_qa "
    POOL="$WORK/pool-q24"
    q2_run q24 'cargo test --offline; mkdir -p sub; cd sub; cargo test --offline'
    eq "a second run in the same checkout compiles nothing again" "$(grep -c 'Compiling' "$WORK/out-q24")" "1"
    eq "and evicts nothing" "$(grep -c 'evicted' "$WORK/out-q24")" "0"
    # scripts/in-canon-ns.sh mounts the slot at another path and every checkout at one path, so a cargo inside cannot
    # tell the checkouts apart: the script itself enters the slot, before the namespaces start.
    if unshare -Urm true 2>/dev/null; then
        export CODESCOUT_NS_BASE="$WORK/canon" CN="$(dirname "$GATE")/in-canon-ns.sh" CN_OWN="$WORK/q25own"
        POOL="$WORK/pool-q25"
        q2_run q25 '"$CN" cargo test --offline --lib; cd ../qb; "$CN" cargo test --offline --lib; "$CN" cargo test --offline --lib'
        eq "in-canon-ns.sh in two checkouts of one lease runs each tree's test" "$(q2_seen q25)" "only_in_qa only_in_qb only_in_qb "
        eq "and evicts once, for the change of checkout" "$(grep -c 'evicted' "$WORK/out-q25")" "1"
        q2_run q25b '"$CN" cargo test --offline --lib'
        eq "and so does the next lease" "$(q2_seen q25b)" "only_in_qa "
        q2_run q25c '"$CN" cargo test --offline --lib'
        eq "a second lease of the same checkout evicts nothing" "$(grep -c 'evicted' "$WORK/out-q25c")" "0"
        q2_run q25d '"$CN" sleep 4 & for _ in $(seq 1 60); do [ -s "${CARGO_TARGET_DIR%/*}/cargo-runs-0/$!" ] && break; sleep 0.05; done
            cd ../qb; cargo test --offline --lib; echo "rc:$?"; "$CN" true; echo "cn:$?"; wait'
        eq "another checkout is refused while in-canon-ns.sh runs" "$(grep '^rc:' "$WORK/out-q25d")" "rc:2"
        eq "and so is in-canon-ns.sh in that checkout" "$(grep '^cn:' "$WORK/out-q25d")" "cn:2"
        mkdir -p "$WORK/q25own"
        q2_run q25e 'cd ../qb; CARGO_TARGET_DIR="$CN_OWN" "$CN" true'
        eq "in-canon-ns.sh with a target directory of its own leaves the slot's owner" "$(cat "$POOL/slot-0/.codescout-lessee")" "$WORKP/qa"
        unset CODESCOUT_NS_BASE CN CN_OWN
    else
        echo "  SKIP  no unprivileged user namespaces"
    fi
fi

echo "Q3. the shim changes nothing else"
# A stub cargo that prints what the real one would see.
mkdir -p "$WORK/q3bin" "$WORK/q3a" "$WORK/q3b"; git init -q "$WORK/q3a"; git init -q "$WORK/q3b"
cat > "$WORK/q3bin/cargo" <<'EOS'
#!/usr/bin/env bash
printf 'args:'; printf ' [%s]' "$@"; echo
echo "path:$PATH"
echo "marker:${CODESCOUT_SLOT_DIR-<unset>}"
echo "vars:${path-} ${real-} ${bin-} ${slot-} ${SLOT_DIR-}"
[ -z "${Q3_HOLD:-}" ] || { : > "$Q3_HOLD.started"; while [ -e "$Q3_HOLD" ]; do sleep 0.1; done; }
exit "${Q3_EXIT:-0}"
EOS
chmod +x "$WORK/q3bin/cargo"
q3_run() { WITH_CWD="$WORK/q3a" run_with "$1" PATH="$WORK/q3bin:$PATH" WORK="$WORK" "${@:2}"; }
q3_stamp() { cat "$POOL/slot-0/.codescout-lessee" 2>/dev/null; }
POOL="$WORK/pool-q3s"
q3_run q31 Q3_EXIT=101 bash "$WITH" bash -c 'cargo test "a b" "" -- --x'; rc=$?
eq "the exit status of cargo passes through" "$rc" "101"
eq "and so do its arguments" "$(grep '^args:' "$WORK/out-q31")" "args: [test] [a b] [] [--] [--x]"
eq "cargo and its tests get the caller's PATH, without the shim" "$(grep '^path:' "$WORK/out-q31")" "path:$WORK/q3bin:$PATH"
eq "and no marker variable" "$(grep '^marker:' "$WORK/out-q31")" "marker:<unset>"
q3_run q32 bash "$WITH" bash -c 'command -v cargo'
eq "a leased command that is not cargo finds the shim" "$(tail -n 1 "$WORK/out-q32")" "$SLOTBIN/cargo"
q3_run q32b bash "$WITH" bash -c "PATH=\"$SLOTBIN:$SLOTBIN:\$PATH:$SLOTBIN\" cargo test"
eq "a PATH that holds the shim more than once still reaches the real cargo, without it" "$(grep '^path:' "$WORK/out-q32b")" "path:$WORK/q3bin:$PATH"
mkdir -p "$WORK/q3tools"
for t in bash env git flock find mkdir rm cat grep sed head dirname readlink timeout; do ln -s "$(command -v "$t")" "$WORK/q3tools/$t"; done
q3_run q32c bash "$WITH" bash -c "PATH=\"$SLOTBIN:$WORK/q3tools\" timeout 20 cargo test"; rc=$?
eq "with no cargo behind the shim it is not found, and the shim does not loop" "$rc" "127"
eq "and the message says so" "$(grep -c 'no cargo on PATH' "$WORK/out-q32c")" "1"
q3_run q33 CARGO_TARGET_DIR="$WORK/q3preset" bash "$WITH" bash -c 'command -v cargo'
eq "a preset CARGO_TARGET_DIR gets no shim" "$(tail -n 1 "$WORK/out-q33")" "$WORK/q3bin/cargo"
POOL="$WORK/pool-q3d"
q3_run q33b bash "$WITH" cargo test
eq "a lease of cargo itself does not go through the shim" "$(grep '^path:' "$WORK/out-q33b")$([ -e "$POOL/cargo-runs-0" ] && echo recorded)" "path:$WORK/q3bin:$PATH"
POOL="$WORK/pool-q3s"
q3_run q33c CDPATH=".:$WORK" bash -c 'cd "$1" && exec bash scripts/with-slot.sh bash -c "command -v cargo"' _ "$(dirname "$(dirname "$GATE")")"
eq "an exported CDPATH does not lose the shim" "$(tail -n 1 "$WORK/out-q33c")" "$SLOTBIN/cargo"
mkdir -p "$WORK/q3a/sub"
q3_run q33d CDPATH=".:$WORK" bash "$WITH" cargo test --manifest-path sub/Cargo.toml
eq "nor does it refuse a manifest inside the checkout" "$?" "0"
q3_run q34 bash "$WITH" bash -c 'cd ../q3b; CARGO_TARGET_DIR=/elsewhere cargo test; env -u CARGO_TARGET_DIR cargo test'
eq "a cargo that builds outside the slot leaves the slot's owner" "$(q3_stamp)" "$WORKP/q3a"
q3_run q34b bash "$WITH" bash -c 'cd ../q3b; CARGO_TARGET_DIR="$CARGO_TARGET_DIR/" cargo test'
eq "another spelling of the slot is still the slot" "$(q3_stamp)" "$WORKP/q3b"
q3_run q34c bash "$WITH" bash -c 'export GIT_DIR="$WORK/q3a/.git" GIT_WORK_TREE="$WORK/q3a"; cd ../q3b; cargo test'
eq "an exported GIT_DIR and GIT_WORK_TREE do not name the checkout" "$(q3_stamp)" "$WORKP/q3b"
q3_run q35 bash "$WITH" bash -c 'cd ../q3b; cargo test'
eq "a cargo of another checkout becomes the slot's owner" "$(q3_stamp)" "$WORKP/q3b"
q3_run q35b bash "$WITH" bash -c 'cd ../q3b; cargo fmt; cargo +stable -q metadata --no-deps; cargo --version
    cargo --color never tree; cargo -Z x fetch; cargo update; cargo generate-lockfile; cargo locate-project; cargo version; cargo help'
eq "a cargo command that builds nothing leaves the slot's owner" "$(q3_stamp)" "$WORKP/q3a"
q3_run q35c bash "$WITH" bash -c 'cd ../q3b; cargo --config fmt test'
eq "a value that looks like such a command does not hide a build" "$(q3_stamp)" "$WORKP/q3b"
q3_run q36 bash "$WITH" bash -c 'mkdir -p "$WORK/q3none"; cd "$WORK/q3none"; cargo test'
eq "a cargo outside any git tree leaves the slot with no owner" "$(q3_stamp)" ""
q3_run q36b bash "$WITH" bash -c 'cargo test -- --manifest-path "$WORK/q3b/Cargo.toml"'
eq "an argument after -- names no checkout" "$(q3_stamp)" "$WORKP/q3a"
q3_run q37 bash "$WITH" bash -c 'export path=1 real=2 bin=3 slot=4 SLOT_DIR=5; cargo test --manifest-path /nowhere/Cargo.toml'
eq "a manifest in a directory that does not exist is left to cargo, without a message" "$(grep -c 'nowhere' "$WORK/out-q37")" "1"
eq "and the caller's own variables reach cargo unchanged" "$(grep '^vars:' "$WORK/out-q37")" "vars:1 2 3 4 5"

echo "Q4. two checkouts at the same time in one lease"
# Cargo releases its lock while the tests run, so a second checkout could replace the binary under the first.
POOL="$WORK/pool-q4"; : > "$WORK/hold-q41"
q3_run q41 bash "$WITH" bash -c '
    Q3_HOLD="$WORK/hold-q41" cargo test one & p=$!
    for _ in $(seq 1 100); do [ -e "$WORK/hold-q41.started" ] && break; sleep 0.1; done
    cargo test same; echo "same:$?"
    ( cd ../q3b && cargo test two ); echo "other:$?"
    ( cd ../q3b && cargo fmt four ); echo "fmt:$?"
    rm -f "$WORK/hold-q41"; wait "$p"
    ( cd ../q3b && cargo test three ); echo "after:$?"'
eq "a second cargo of the same checkout runs" "$(grep '^same:' "$WORK/out-q41")" "same:0"
eq "a cargo of another checkout is refused while the first one runs" "$(grep '^other:' "$WORK/out-q41")" "other:2"
eq "and does not run" "$(grep -c '\[two\]' "$WORK/out-q41")" "0"
eq "and the message names both checkouts, once" "$(grep -c "$WORKP/q3a.*$WORKP/q3b" "$WORK/out-q41")" "1"
eq "but one that builds nothing runs" "$(grep '^fmt:' "$WORK/out-q41")" "fmt:0"
eq "when the first one has ended, the other checkout runs" "$(grep '^after:' "$WORK/out-q41")" "after:0"
eq "and owns the slot" "$(q3_stamp)" "$WORKP/q3b"
# The record is the pid AND its start time: a pid used again by another process, or one nobody has reaped, is no run.
POOL="$WORK/pool-q42"
q3_run q42 bash "$WITH" bash -c '
    cargo test; r="${CARGO_TARGET_DIR%/*}/cargo-runs-0"
    sleep 60 & p=$!; printf "1\n\n%s\n" "$(readlink /proc/self/ns/pid)" > "$r/$p"
    ( cd ../q3b && cargo test ); echo "reused:$?"; kill "$p"
    [ -e "$r/$p" ]; echo "record:$?"'
eq "a record whose pid now names another process refuses nothing" "$(grep '^reused:' "$WORK/out-q42")" "reused:0"
eq "and is removed" "$(grep '^record:' "$WORK/out-q42")" "record:1"
q3_run q43 bash "$WITH" python3 -c '
import subprocess, time
p = subprocess.Popen(["cargo", "test", "one"], cwd="'"$WORK"'/q3a"); time.sleep(2) # ended, and not reaped
print("zombie:%d" % subprocess.run(["cargo", "test", "two"], cwd="'"$WORK"'/q3b").returncode)'
eq "a cargo that ended but was not reaped refuses nothing" "$(grep '^zombie:' "$WORK/out-q43")" "zombie:0"
q3_run q44 bash "$WITH" bash -c 'ls "${CARGO_TARGET_DIR%/*}/cargo-runs-0" 2>/dev/null | wc -l'
eq "a lease starts with no record of an earlier one" "$(tail -n 1 "$WORK/out-q44")" "0"
# The look and the record are one step under a lock, or two that start together would both run.
q3_run q45 bash "$WITH" bash -c '
    cargo test; exec {l}> "${CARGO_TARGET_DIR%/*}/cargo-runs-0/lock"; flock "$l"
    Q3_HOLD="$WORK/hold-q45" cargo test held {l}>&- & p=$!
    sleep 1; [ -e "$WORK/hold-q45.started" ]; echo "locked:$?"
    exec {l}>&-; wait "$p"; [ -e "$WORK/hold-q45.started" ]; echo "free:$?"'
eq "a cargo waits while another one enters the slot, then runs" "$(grep -E '^(locked|free):' "$WORK/out-q45" | tr '\n' ' ')" "locked:1 free:0 "
# `cargo clean` removes the slot's directory; the next cargo still enters the slot, and is on record.
: > "$WORK/hold-q47"
q3_run q47 bash "$WITH" bash -c '
    rm -rf "$CARGO_TARGET_DIR"; Q3_HOLD="$WORK/hold-q47" cargo test one & p=$!
    for _ in $(seq 1 100); do [ -e "$WORK/hold-q47.started" ] && break; sleep 0.1; done
    ( cd ../q3b && cargo test two ); echo "clean:$?"; rm -f "$WORK/hold-q47"; wait "$p"'
eq "after a cargo clean another checkout is still refused" "$(grep '^clean:' "$WORK/out-q47")" "clean:2"
# ... also when the clean comes while a cargo runs: the records are beside the slot, not in it, and each names its
# checkout, because the owner stamp goes with the directory.
: > "$WORK/hold-q48"
q3_run q48 bash "$WITH" bash -c '
    Q3_HOLD="$WORK/hold-q48" cargo test one & p=$!
    for _ in $(seq 1 100); do [ -e "$WORK/hold-q48.started" ] && break; sleep 0.1; done
    rm -rf "$CARGO_TARGET_DIR"
    ( cd ../q3b && cargo test two ); echo "other:$?"
    cargo test three; echo "same:$?"; echo "stamp:$(cat "$CARGO_TARGET_DIR/.codescout-lessee")"
    rm -f "$WORK/hold-q48"; wait "$p"; ( cd ../q3b && cargo test four ); echo "after:$?"'
eq "a cargo clean during a run does not let another checkout in" "$(grep '^other:' "$WORK/out-q48")" "other:2"
eq "and the message names the checkout that runs" "$(grep -c "still runs in this slot for $WORKP/q3a, so cargo for $WORKP/q3b" "$WORK/out-q48")" "1"
eq "nor does it keep out the checkout that runs" "$(grep '^same:' "$WORK/out-q48")" "same:0"
eq "which stamps the slot again, or gate-ram-evict.sh would empty it" "$(grep '^stamp:' "$WORK/out-q48")" "stamp:$WORKP/q3a"
eq "and when the run has ended the other checkout runs" "$(grep '^after:' "$WORK/out-q48")" "after:0"
# A pid means something in its own PID namespace only: a record of another one is neither believed nor removed.
if unshare -Urpf --mount-proc true 2>/dev/null; then
    q3_run q49 bash "$WITH" bash -c 'unshare -Urpf cargo test; ( cd ../q3b && cargo test ); echo "ended:$?"'
    eq "a cargo that ended in a PID namespace of its own refuses nothing" "$(grep '^ended:' "$WORK/out-q49")" "ended:0"
    : > "$WORK/hold-q49b"
    q3_run q49b bash "$WITH" bash -c '
        Q3_HOLD="$WORK/hold-q49b" cargo test one & p=$!
        for _ in $(seq 1 100); do [ -e "$WORK/hold-q49b.started" ] && break; sleep 0.1; done
        unshare -Urpf --mount-proc cargo test same; echo "same:$?"
        ( cd ../q3b && cargo test two ); echo "other:$?"; rm -f "$WORK/hold-q49b"; wait "$p"'
    eq "a cargo in a PID namespace of its own runs beside one of its checkout" "$(grep '^same:' "$WORK/out-q49b")" "same:0"
    eq "and leaves the record of that one, so another checkout is still refused" "$(grep '^other:' "$WORK/out-q49b")" "other:2"
else
    echo "  SKIP  no unprivileged PID namespaces"
fi
q3_run q46 bash "$WITH" bash -c 'cargo test; chmod 500 "${CARGO_TARGET_DIR%/*}/cargo-runs-0"; cargo test unrecorded; echo "rc:$?"; chmod 700 "${CARGO_TARGET_DIR%/*}/cargo-runs-0"'
if [ "$(id -u)" != 0 ]; then
    eq "a cargo whose run cannot be recorded is not started" "$(grep '^rc:' "$WORK/out-q46")$(grep -c 'unrecorded' "$WORK/out-q46")" "rc:20"
fi

echo "R. the eviction's own edge cases, called directly"
POOLDIR="$(dirname "$GATE")"
direct() { # direct <tree> <checkout> <cargo-home> [shell prelude]
    ( . "$POOLDIR/slot-pool.sh"; eval "${4:-:}"; slot_evict_foreign_members direct "$1" "$2" "$3" ) 2>/dev/null; }
# The stamp is the last thing written: a lease killed part-way must leave the OLD owner on
# record, or the next lease would trust units this one never finished removing.
POOL="$WORK/pool-r1"; fixture_p "$POOL/slot-0"; echo "/elsewhere/checkout" > "$POOL/slot-0/.codescout-lessee"
direct "$POOL/slot-0" "$REPO" "$WORK/home/.cargo" 'rm() { exit 1; }'
eq "an eviction interrupted at its first removal leaves the previous stamp" "$(cat "$POOL/slot-0/.codescout-lessee")" "/elsewhere/checkout"
direct "$POOL/slot-0" "$REPO" "$WORK/home/.cargo"
eq "and the next lease then completes it" "$(fp_p codescout-embed-aaaa111122223333)" "gone"
eq "and stamps the lessee" "$(cat "$POOL/slot-0/.codescout-lessee")" "$REPO"
# The stamp is compared whole. A worktree nested under the stamped checkout (the shape of
# .claude/worktrees/agent-x) is another lessee, not the same one.
POOL="$WORK/pool-r2"; fixture_p "$POOL/slot-0"; echo "$REPO" > "$POOL/slot-0/.codescout-lessee"
direct "$POOL/slot-0" "$REPO/.claude/worktrees/agent-x" "$WORK/home/.cargo"
eq "a checkout nested under the stamped one is a different lessee" "$(fp_p codescout-embed-aaaa111122223333)" "gone"
eq "and a checkout merely sharing the stamped path as a prefix is too" "$(
    POOL="$WORK/pool-r2b"; fixture_p "$POOL/slot-0"; echo "$REPO" > "$POOL/slot-0/.codescout-lessee"
    direct "$POOL/slot-0" "$REPO.worktrees/x" "$WORK/home/.cargo"; fp_p codescout-embed-aaaa111122223333)" "gone"
# An empty cargo-home would make the exemption `/*`, which matches every absolute source and
# switches the eviction of a path dependency off without a word.
POOL="$WORK/pool-r3"; fixture_p "$POOL/slot-0"
direct "$POOL/slot-0" "$REPO" ""
eq "an empty cargo-home does not exempt every absolute source" "$(fp_p outside-eeee999922223333)" "gone"
eq "and the registry unit is no longer exempt" "$(fp_p serde-cccc111122223333)" "gone"
POOL="$WORK/pool-r4"; fixture_p "$POOL/slot-0"; echo "$REPO" > "$POOL/slot-0/.codescout-lessee"
direct "$POOL/slot-0" "" "$WORK/home/.cargo"
eq "with no checkout nothing is evicted" "$(fp_p codescout-embed-aaaa111122223333)" "kept"
eq "and the previous owner's stamp is removed" "$([ -e "$POOL/slot-0/.codescout-lessee" ] && echo stamped || echo none)" "none"

echo "R5. the incremental state and the test pins: removed when the lessee changes, kept where a later lessee uses them"
mk_inc() { # mk_inc <slot dir>: an incremental directory per profile, a pin link, and a stray `incremental` that no .fingerprint sits beside
    mkdir -p "$1/debug/incremental/codescout-abc/s-1" "$1/x86_64-unknown-linux-gnu/debug/incremental/codescout-def/s-1" "$1/other/incremental/keep-me"
    echo data > "$1/debug/incremental/codescout-abc/s-1/dep-graph.bin"
    echo bin > "$1/debug/codescout"; ln "$1/debug/codescout" "$1/debug/.cli_doc-pin-111"
}
inc_p() { state "$POOL/slot-0/debug/incremental"; }
POOL="$WORK/pool-r5"; fixture_p "$POOL/slot-0"; mk_inc "$POOL/slot-0"; echo "/elsewhere/checkout" > "$POOL/slot-0/.codescout-lessee"
direct "$POOL/slot-0" "$REPO" "$WORK/home/.cargo"
eq "R5 a lessee that changed: the incremental state of the profile goes" "$(inc_p)" "gone"
eq "R5 and the one under a --target <triple> layout" "$(state "$POOL/slot-0/x86_64-unknown-linux-gnu/debug/incremental")" "gone"
eq "R5 an incremental directory with no .fingerprint beside it stays" "$(state "$POOL/slot-0/other/incremental/keep-me")" "kept"
eq "R5 the shared dependency units stay" "$(state "$POOL/slot-0/debug/deps/serde-cccc111122223333.d")$(fp_p serde-cccc111122223333)" "keptkept"
eq "R5 the pins are not the business of the eviction" "$(state "$POOL/slot-0/debug/.cli_doc-pin-111")" "kept"
POOL="$WORK/pool-r5b"; fixture_p "$POOL/slot-0"; mk_inc "$POOL/slot-0"; echo "$REPO" > "$POOL/slot-0/.codescout-lessee"
direct "$POOL/slot-0" "$REPO" "$WORK/home/.cargo"
eq "R5 the same lessee keeps its incremental state" "$(inc_p)" "kept"
POOL="$WORK/pool-r5c"; fixture_p "$POOL/slot-0"; mk_inc "$POOL/slot-0"; echo "/elsewhere/checkout" > "$POOL/slot-0/.codescout-lessee"; : > "$POOL/slot-0/.codescout-canon-path"
direct "$POOL/slot-0" "$REPO" "$WORK/home/.cargo"
eq "R5 a constant-path slot keeps its incremental state when the lessee changes" "$(inc_p)" "kept"
eq "R5 though its foreign units are evicted all the same" "$(fp_p codescout-embed-aaaa111122223333)" "gone"
POOL="$WORK/pool-r5d"; fixture_p "$POOL/slot-0"; mk_inc "$POOL/slot-0"; echo "/elsewhere/checkout" > "$POOL/slot-0/.codescout-lessee"
direct "$POOL/slot-0" "$REPO" "$WORK/home/.cargo" 'export CODESCOUT_SLOT_GC=off'
eq "R5 CODESCOUT_SLOT_GC=off keeps the incremental state" "$(inc_p)" "kept"
eq "R5 and still evicts the foreign units" "$(fp_p codescout-embed-aaaa111122223333)" "gone"
POOL="$WORK/pool-r5e"; fixture_p "$POOL/slot-0"; mk_inc "$POOL/slot-0"; echo "/elsewhere/checkout" > "$POOL/slot-0/.codescout-lessee"
run_gate r5e sid-r5e
eq "R5 through a lease: the changed lessee loses the incremental state" "$(inc_p)" "gone"
eq "R5 and the lease says so in one line" "$(grep -c 'removed the incremental state of .* (directories: 2): its lessee changed' "$WORK/out-r5e")" "1"
eq "R5 a lease removes the pin links of a slot nobody else holds" "$(state "$POOL/slot-0/debug/.cli_doc-pin-111")" "gone"
eq "R5 and the binary they linked to stays" "$(state "$POOL/slot-0/debug/codescout")" "kept"
eq "R5 and says so in one line" "$(grep -c 'removed test pin links of .* (links: 1)' "$WORK/out-r5e")" "1"
mk_inc "$POOL/slot-0"
run_gate r5f sid-r5f
eq "R5 a second lease of the same lessee keeps the new incremental state" "$(inc_p)" "kept"
eq "R5 and still removes the new pin" "$(state "$POOL/slot-0/debug/.cli_doc-pin-111")" "gone"
POOL="$WORK/pool-r5g"; fixture_p "$POOL/slot-0"; mk_inc "$POOL/slot-0"
run_gate r5g sid-r5g CODESCOUT_SLOT_GC=off
eq "R5 through a lease with CODESCOUT_SLOT_GC=off nothing is removed" "$(inc_p)$(state "$POOL/slot-0/debug/.cli_doc-pin-111")" "keptkept"

echo "R5b. a cached failed rustc call goes at a lease, a good one stays"
RI_GOOD='{"rustc_fingerprint":1,"outputs":{"2":{"success":true,"status":"","code":0,"stdout":"says \\"success\\":false","stderr":""}}}'
RI_BAD='{"rustc_fingerprint":1,"outputs":{"2":{"success":true,"status":"","code":0,"stdout":"","stderr":""},"3":{"success":false,"status":"exit status: 2","code":2,"stdout":"","stderr":"sccache: error: Connection refused"}}}'
POOL="$WORK/pool-r5h"; fixture_p "$POOL/slot-0"; printf '%s' "$RI_BAD" > "$POOL/slot-0/.rustc_info.json"
run_gate r5h sid-r5h
eq "R5b a lease removes a .rustc_info.json that holds a failed call" "$(state "$POOL/slot-0/.rustc_info.json")" "gone"
eq "R5b and says so in one line" "$(grep -c 'removed .*/.rustc_info.json: it held a failed rustc call' "$WORK/out-r5h")" "1"
printf '%s' "$RI_GOOD" > "$POOL/slot-0/.rustc_info.json"
run_gate r5i sid-r5i
eq "R5b one with only good calls stays, whatever their output quotes" "$(cat "$POOL/slot-0/.rustc_info.json" 2>/dev/null)" "$RI_GOOD"
eq "R5b and the lease says nothing" "$(grep -c 'rustc_info' "$WORK/out-r5i")" "0"

echo "R6. a lease sets CARGO_ENCODED_RUSTFLAGS once from the checkout's own config, so a nested checkout and the main one build the same hashes"
# The probe prints "<flags with 0x1f shown as ,>|<marker>"; `<unset>` marks a name that is not in the environment.
RF_HOST="$(rustc -vV 2>/dev/null | sed -n 's/^host: //p')"
RF_PROBE='printf "%s|%s" "$(printf %s "${CARGO_ENCODED_RUSTFLAGS-<unset>}" | tr "\037" ",")" "${CODESCOUT_GATE_RUSTFLAGS_SET-<unset>}" > "$1"'
RF_CLEAN=(env -u RUSTFLAGS -u CARGO_ENCODED_RUSTFLAGS -u CODESCOUT_GATE_RUSTFLAGS -u CODESCOUT_GATE_RUSTFLAGS_SET)
# run_with gives the command a fake HOME, and the rustup shim of `rustc` finds its toolchains under HOME.
RF_RUSTUP="RUSTUP_HOME=${RUSTUP_HOME:-$HOME/.rustup}"
rf_cfg() { # rf_cfg <dir> <config body>: a checkout directory with a .cargo/config.toml
    rm -rf "$1"; mkdir -p "$1/.cargo"; printf '%s\n' "$2" > "$1/.cargo/config.toml"; }
rf_run() { # rf_run <tag> <checkout dir> [VAR=value ...]: the probe's output, one with-slot.sh run
    local tag="$1" dir="$2"; shift 2
    POOL="$WORK/pool-r6-$tag"; rm -f "$WORK/rfseen-$tag"
    WITH_CWD="$dir" run_with "r6$tag" "${RF_CLEAN[@]}" "$RF_RUSTUP" "$@" bash "$WITH" sh -c "$RF_PROBE" _ "$WORK/rfseen-$tag"
    cat "$WORK/rfseen-$tag" 2>/dev/null
}
RF_ONE="[target.$RF_HOST]
rustflags = [\"-C\", \"link-arg=-fuse-ld=mold\"]"
if [ -z "$RF_HOST" ]; then
    echo "  SKIP  R6: rustc is not on PATH"
else
    rf_cfg "$WORK/rf-co" "$RF_ONE"
    eq "R6 a lease sets the flags of the host target, joined for CARGO_ENCODED_RUSTFLAGS, and the marker" "$(rf_run a "$WORK/rf-co")" "-C,link-arg=-fuse-ld=mold|1"
    eq "R6 and says so in one line" "$(grep -c 'CARGO_ENCODED_RUSTFLAGS is set once from .cargo/config.toml' "$WORK/out-r6a")" "1"
    rf_cfg "$WORK/rf-parent" "$RF_ONE"; rf_cfg "$WORK/rf-parent/.worktrees/x" "$RF_ONE"
    eq "R6 a checkout under another one that has the same config gets the one list, not two" "$(rf_run b "$WORK/rf-parent/.worktrees/x")" "-C,link-arg=-fuse-ld=mold|1"
    eq "R6 a caller's RUSTFLAGS wins, and nothing is exported" "$(rf_run c "$WORK/rf-co" RUSTFLAGS='-C debuginfo=0')" "<unset>|<unset>"
    eq "R6 and the lease says nothing about it" "$(grep -c 'CARGO_ENCODED_RUSTFLAGS is set once' "$WORK/out-r6c")" "0"
    eq "R6 a caller's CARGO_ENCODED_RUSTFLAGS stays" "$(rf_run d "$WORK/rf-co" CARGO_ENCODED_RUSTFLAGS=keep)" "keep|<unset>"
    eq "R6 even an empty one stays" "$(rf_run e "$WORK/rf-co" CARGO_ENCODED_RUSTFLAGS=)" "|<unset>"
    eq "R6 CODESCOUT_GATE_RUSTFLAGS=off keeps the merge of the config files" "$(rf_run f "$WORK/rf-co" CODESCOUT_GATE_RUSTFLAGS=off)" "<unset>|<unset>"
    rf_cfg "$WORK/rf-none" "[alias]
x = \"check\""
    eq "R6 a config with no rustflags exports nothing" "$(rf_run g "$WORK/rf-none")" "<unset>|<unset>"
    rf_cfg "$WORK/rf-build" "$RF_ONE
[build]
rustflags = [\"-C\", \"debuginfo=0\"]"
    eq "R6 a config with a second source of rustflags ([build]) exports nothing" "$(rf_run h "$WORK/rf-build")" "<unset>|<unset>"
    rf_cfg "$WORK/rf-cfg" "$RF_ONE
[target.'cfg(unix)']
rustflags = [\"-C\", \"debuginfo=0\"]"
    eq "R6 so does a cfg() table with rustflags" "$(rf_run i "$WORK/rf-cfg")" "<unset>|<unset>"
    rf_cfg "$WORK/rf-str" "[target.$RF_HOST]
rustflags = \"-C link-arg=-fuse-ld=mold\""
    eq "R6 the string form of rustflags is split on spaces" "$(rf_run j "$WORK/rf-str")" "-C,link-arg=-fuse-ld=mold|1"
    rm -rf "$WORK/rf-noconf"; mkdir -p "$WORK/rf-noconf"
    eq "R6 a checkout with no .cargo/config.toml exports nothing" "$(rf_run k "$WORK/rf-noconf")" "<unset>|<unset>"
    # scripts/build-windows.sh drops the flags of a lease: they are for the Linux host. The stubs stand in for the
    # cross toolchain; the cargo stub prints what it sees and exits.
    BW="$(cd "$POOLDIR/.." && pwd)/scripts/build-windows.sh"
    RFB="$WORK/rf-bin"; rm -rf "$RFB"; mkdir -p "$RFB"
    printf '#!/bin/sh\necho "${CARGO_ENCODED_RUSTFLAGS-<unset>}|${CODESCOUT_GATE_RUSTFLAGS_SET-<unset>}"\n' > "$RFB/cargo"
    printf '#!/bin/sh\necho x86_64-pc-windows-gnu\n' > "$RFB/rustup"
    printf '#!/bin/sh\nexit 0\n' > "$RFB/x86_64-w64-mingw32-gcc"
    chmod +x "$RFB/cargo" "$RFB/rustup" "$RFB/x86_64-w64-mingw32-gcc"
    eq "R6 build-windows.sh drops the flags of a lease" "$(env CARGO_ENCODED_RUSTFLAGS=x CODESCOUT_GATE_RUSTFLAGS_SET=1 PATH="$RFB:$PATH" bash "$BW" check 2>/dev/null | tail -n 1)" "<unset>|<unset>"
    eq "R6 and keeps a caller's own CARGO_ENCODED_RUSTFLAGS" "$(env -u CODESCOUT_GATE_RUSTFLAGS_SET CARGO_ENCODED_RUSTFLAGS=x PATH="$RFB:$PATH" bash "$BW" check 2>/dev/null | tail -n 1)" "x|<unset>"
fi

echo "S. the opt-in RAM tier: a config is parsed, and a mount is admitted only if it is a capped zram"
# Admission is observed through what `lease_gate_target` says on stderr (case T pins the lease
# itself, and its order against the disk pool). Every fixture
# that expects admission sets CODESCOUT_GATE_RAM_MEMINFO far above the floor, because the real
# /proc/meminfo of a CI runner or a busy machine may sit below 12G and turn the case into a flake.
RAMCFG="$WORK/home/.config/codescout/gate-pool.env"
mkdir -p "$WORK/ramstub" "$(dirname "$RAMCFG")"
printf '#!/usr/bin/env bash\ncat "%s/findmnt-source"\n' "$WORK" > "$WORK/ramstub/findmnt"
chmod +x "$WORK/ramstub/findmnt"
# A `df` that models a real filesystem, so the pool rule sees free space fall as a slot grows and
# rise as the evictor empties one: it prints, in `df -Pm` format, Available = $WORK/df-cap (MiB,
# default 1000000) minus `du -sm` of the path it is asked about (its last argument, the RAM pool).
# `du -sm` rounds UP and counts directory blocks, which is how the rule itself measures a slot.
cat > "$WORK/ramstub/df" <<EOF
#!/usr/bin/env bash
cap=\$(cat "$WORK/df-cap" 2>/dev/null || echo 1000000)
used=\$(du -sm "\${@: -1}" 2>/dev/null | cut -f1)
avail=\$((cap - \${used:-0})); [ "\$avail" -ge 0 ] || avail=0
printf 'Filesystem 1048576-blocks Used Available Capacity Mounted on\n'
printf '/dev/zram1 %s %s %s 1%% /mnt/zram1\n' "\$cap" "\${used:-0}" "\$avail"
EOF
chmod +x "$WORK/ramstub/df"
printf '%s\n' "MemAvailable:   33554432 kB" > "$WORK/meminfo-high"      # 32 GiB
printf '%s\n' "MemAvailable:    4194304 kB" > "$WORK/meminfo-low"       #  4 GiB
printf '%s\n' "MemAvailable:   12582912 kB" > "$WORK/meminfo-edge"      # exactly 12288 MiB
printf '%s\n' "1048576 524288 600000 8589934592 700000 0 0 0 0" > "$WORK/mmstat-capped"
printf '%s\n' "0 0 0 0 0 0 0 0 0" > "$WORK/mmstat-uncapped"
printf '%s\n' /dev/zram1 > "$WORK/findmnt-zram"
ram_cfg()  { rm -f "$RAMCFG"; [ "$#" -eq 0 ] || printf '%s\n' "$@" > "$RAMCFG"; }
ram_src()  { printf '%s\n' "$1" > "$WORK/findmnt-source"; }
# s_run <tag> [VAR=value ...] — one lease through with-slot.sh, with the findmnt stub first on PATH.
s_run() {
    local tag="$1"; shift
    rm -f "$WORK/tdir-$tag"
    run_with "$tag" PATH="$WORK/ramstub:$WORK/bin:$PATH" "$@" bash "$WITH" \
        sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-$tag"
}
s_target() { cat "$WORK/tdir-$1" 2>/dev/null; }
POOL="$WORK/pool-s"
S_OK=(CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-high" CODESCOUT_GATE_RAM_MMSTAT="$WORK/mmstat-capped")

ram_cfg; ram_src /dev/nvme0n1p2; rm -rf "$POOL"
s_run s1
eq "S1 no config: the disk slot is leased" "$(s_target s1)" "$POOL/slot-0"
eq "S1 and the lease says nothing about a RAM tier" "$(grep -c 'RAM tier' "$WORK/out-s1")" "0"

ram_cfg "CODESCOUT_GATE_RAM_POOL=$WORK/ram"; ram_src /dev/nvme0n1p2; rm -rf "$POOL"
s_run s2 "${S_OK[@]}"
eq "S2 a pool that is not a zram mount: the disk slot is leased" "$(s_target s2)" "$POOL/slot-0"
eq "S2 and the skip is reported" "$(grep -c 'RAM tier skipped' "$WORK/out-s2")" "1"
eq "S2 with its cause" "$(grep -c 'not a zram mount' "$WORK/out-s2")" "1"
eq "S2 and the knob that names the pool" "$(grep -c 'CODESCOUT_GATE_RAM_POOL' "$WORK/out-s2")" "1"

ram_cfg "CODESCOUT_GATE_RAM_POOL=$WORK/ram" "CODESCOUT_GATE_RAM_MEM_FLOOR_MB=12G"; ram_src /dev/zram1; rm -rf "$POOL"
s_run s3 "${S_OK[@]}"; rc=$?
eq "S3 a floor that is not a whole number: the disk slot is leased" "$(s_target s3)" "$POOL/slot-0"
eq "S3 and the lease still exits 0" "$rc" "0"
eq "S3 the message names the knob" "$(grep -c 'CODESCOUT_GATE_RAM_MEM_FLOOR_MB' "$WORK/out-s3")" "1"
eq "S3 and the value" "$(grep -c '12G' "$WORK/out-s3")" "1"

ram_cfg "CODESCOUT_GATE_RAM_POOL=$WORK/ram"; ram_src /dev/zram1; rm -rf "$POOL"
s_run s4 CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-low" CODESCOUT_GATE_RAM_MMSTAT="$WORK/mmstat-capped"
eq "S4 MemAvailable under the floor: the disk slot is leased" "$(s_target s4)" "$POOL/slot-0"
eq "S4 the message names MemAvailable" "$(grep -c 'MemAvailable 4096M is below the 12288M floor' "$WORK/out-s4")" "1"
eq "S4 and the knob" "$(grep -c 'CODESCOUT_GATE_RAM_MEM_FLOOR_MB' "$WORK/out-s4")" "1"

ram_cfg "CODESCOUT_GATE_RAM_POOL=$WORK/ram"; ram_src /dev/zram1; rm -rf "$POOL"
s_run s5 CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-high" CODESCOUT_GATE_RAM_MMSTAT="$WORK/mmstat-uncapped"
eq "S5 a zram with no RAM cap: the disk slot is leased" "$(s_target s5)" "$POOL/slot-0"
eq "S5 the message says there is no cap" "$(grep -c 'no RAM cap' "$WORK/out-s5")" "1"

# The file is parsed, never sourced: a value that is a command must not run.
ram_cfg "CODESCOUT_GATE_RAM_POOL=$WORK/ram" "CODESCOUT_GATE_RAM_SLOTS=\$(touch $WORK/pwned)"; ram_src /dev/zram1
rm -rf "$POOL" "$WORK/pwned"
s_run s6 "${S_OK[@]}"
eq "S6 a command in the file does not run" "$([ -e "$WORK/pwned" ] && echo ran || echo not-run)" "not-run"
eq "S6 the disk slot is leased" "$(s_target s6)" "$POOL/slot-0"
eq "S6 the message names the key" "$(grep -c 'CODESCOUT_GATE_RAM_SLOTS' "$WORK/out-s6")" "1"
ram_cfg "CODESCOUT_GATE_RAM_POOL=$WORK/ram" "CODESCOUT_GATE_RAM_SLOTS=\$(touch"$'\t'"$WORK/pwned2)"; rm -rf "$POOL" "$WORK/pwned2"
s_run s6b "${S_OK[@]}"
eq "S6 nor does one split across whitespace" "$([ -e "$WORK/pwned2" ] && echo ran || echo not-run)" "not-run"
ram_cfg "CODESCOUT_GATE_RAM_POOL=\$(touch $WORK/pwned3)"; rm -rf "$POOL" "$WORK/pwned3"
s_run s6c "${S_OK[@]}"
eq "S6 nor one in the pool path" "$([ -e "$WORK/pwned3" ] && echo ran || echo not-run)" "not-run"

# Only CODESCOUT_GATE_RAM_* keys are read from the file.
ram_cfg "CODESCOUT_GATE_POOL=$WORK/elsewhere" "CODESCOUT_GATE_RAM_POOL_NOTE_IS_IGNORED_BUT_WELL_FORMED=1"; rm -rf "$POOL"
s_run s7 "${S_OK[@]}"
eq "S7 a non-RAM key in the file does not move the pool" "$(s_target s7)" "$POOL/slot-0"
eq "S7 and nothing is said about a RAM tier" "$(grep -c 'RAM tier' "$WORK/out-s7")" "0"
eq "S7 nor is anything leased under the key's path" "$([ -e "$WORK/elsewhere" ] && echo created || echo absent)" "absent"

# The operator's own exported knob must not reach a driven script (the hermetic harness).
ram_cfg; rm -rf "$POOL"
export CODESCOUT_GATE_RAM_POOL="$WORK/ram-leak"
run_gate s8 sid-s8
unset CODESCOUT_GATE_RAM_POOL
eq "S8 an exported CODESCOUT_GATE_RAM_POOL does not reach run_gate: the disk slot is leased" "$(first_seen s8)" "$POOL/slot-0"
eq "S8 and the run says nothing about a RAM tier" "$(grep -c 'RAM tier' "$WORK/out-s8")" "0"

# Admitted: no message, and the RAM slot is the one leased.
ram_cfg "CODESCOUT_GATE_RAM_POOL=$WORK/ram"; ram_src /dev/zram1; rm -rf "$POOL"
s_run s9 "${S_OK[@]}"
eq "S9 a capped zram with memory to spare is admitted without a word" "$(grep -c 'RAM tier' "$WORK/out-s9")" "0"
eq "S9 and the RAM slot is the one leased" "$(s_target s9)" "$WORK/ram/slot-0"
rm -rf "$POOL"
# A need of 22 MiB logical is 10 MiB of RAM at the ratio 2.2, so the floor is 12288 - 10.
S9_EDGE=(CODESCOUT_GATE_RAM_MMSTAT="$WORK/mmstat-capped" CODESCOUT_GATE_RAM_COLD_MB=22 CODESCOUT_GATE_RAM_GROWTH_MB=22 CODESCOUT_GATE_RAM_MEM_FLOOR_MB=12278)
s_run s9b CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-edge" "${S9_EDGE[@]}"
eq "S9 MemAvailable exactly at the floor plus the need is admitted" "$(grep -c 'RAM tier' "$WORK/out-s9b")" "0"
printf '%s\n' "MemAvailable:   12582911 kB" > "$WORK/meminfo-edge-1"
rm -rf "$POOL"
s_run s9c CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-edge-1" "${S9_EDGE[@]}"
eq "S9 and one kB under it is not (the floor is in whole MiB, rounded down)" "$(grep -c 'MemAvailable 12287M less the 10M that 1 held RAM slot(s) may still take is below the 12278M floor' "$WORK/out-s9c")" "1"

# An environment value overrides the file; the file alone may carry the whole config.
ram_cfg "CODESCOUT_GATE_RAM_POOL=$WORK/ram" "CODESCOUT_GATE_RAM_MEM_FLOOR_MB=99999999"; rm -rf "$POOL"
s_run s10 "${S_OK[@]}" CODESCOUT_GATE_RAM_MEM_FLOOR_MB=1
eq "S10 an environment floor overrides the file's" "$(grep -c 'RAM tier' "$WORK/out-s10")" "0"
rm -rf "$POOL"
s_run s10b "${S_OK[@]}"
eq "S10 while the file's floor holds when the environment is silent" "$(grep -c 'is below the 99999999M floor' "$WORK/out-s10b")" "1"
ram_cfg; ram_src /dev/nvme0n1p2; rm -rf "$POOL"
s_run s10c "${S_OK[@]}" CODESCOUT_GATE_RAM_POOL="$WORK/ram"
eq "S10 an environment pool needs no file" "$(grep -c 'not a zram mount' "$WORK/out-s10c")" "1"
ram_cfg "CODESCOUT_GATE_RAM_POOL=$WORK/ram"; ram_src /dev/zram1; rm -rf "$POOL"
s_run s10d "${S_OK[@]}" CODESCOUT_GATE_RAM_COLD_MB=lots
eq "S10 a bad value in the environment is named too" "$(grep -c 'CODESCOUT_GATE_RAM_COLD_MB' "$WORK/out-s10d")" "1"
ram_cfg "CODESCOUT_GATE_RAM_POOL=$WORK/ram" "# a comment" "" "CODESCOUT_GATE_RAM_SLOTS=1"; rm -rf "$POOL"
s_run s10e "${S_OK[@]}"
eq "S10 comments and blank lines are skipped" "$(grep -c 'RAM tier' "$WORK/out-s10e")" "0"
ram_cfg "CODESCOUT_GATE_RAM_POOL=$WORK/ram" "CODESCOUT_GATE_RAM_SLOTS"; rm -rf "$POOL"
s_run s10f "${S_OK[@]}"
eq "S10 a RAM key with no value is invalid and named" "$(grep -c 'CODESCOUT_GATE_RAM_SLOTS' "$WORK/out-s10f")" "1"

# S11: SLOTS is bounded at 64. Every unnamed lease and the evictor walk the slot numbers one `[ -e ]`
# at a time, so an unbounded value (12 digits pass the shape check) is a hang, not a refusal. The
# lease runs under `timeout 30` so a hang is RED (124) instead of stalling the suite.
ram_cfg "CODESCOUT_GATE_RAM_POOL=$WORK/ram"; ram_src /dev/zram1; rm -rf "$POOL"; rm -f "$WORK/tdir-s11"
run_with s11 PATH="$WORK/ramstub:$WORK/bin:$PATH" "${S_OK[@]}" CODESCOUT_GATE_RAM_SLOTS=99999999999 \
    timeout 30 bash "$WITH" sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-s11"; rc=$?
eq "S11 SLOTS=99999999999: the lease finishes and exits 0 (124 would be a hang)" "$rc" "0"
eq "S11 and lands on the disk pool" "$(s_target s11)" "$POOL/slot-0"
eq "S11 the message names the knob and the range" "$(grep -c "CODESCOUT_GATE_RAM_SLOTS must be 0 to 64, got '99999999999'" "$WORK/out-s11")" "1"
eq "S11 as a RAM tier skip" "$(grep -c 'RAM tier skipped: CODESCOUT_GATE_RAM_SLOTS' "$WORK/out-s11")" "1"
rm -rf "$POOL" "$WORK/ram"
s_run s11b "${S_OK[@]}" CODESCOUT_GATE_RAM_SLOTS=64
eq "S11 64 slots is the largest accepted: the RAM slot is leased" "$(s_target s11b)" "$WORK/ram/slot-0"
eq "S11 without a word" "$(grep -c 'RAM tier' "$WORK/out-s11b")" "0"
rm -rf "$POOL" "$WORK/ram"
s_run s11c "${S_OK[@]}" CODESCOUT_GATE_RAM_SLOTS=65
eq "S11 65 slots is refused: the disk slot is leased" "$(s_target s11c)" "$POOL/slot-0"
eq "S11 saying so" "$(grep -c "must be 0 to 64, got '65'" "$WORK/out-s11c")" "1"

# S12: HOME unset. The config file's directory is ${XDG_CONFIG_HOME:-$HOME/.config}, and a bare
# $HOME aborts a `set -u` script under `env -i` even for a lease that never needed the file. No
# directory means no file; the environment can still name the whole config. `env -i` also drops the
# suite's export of CODESCOUT_GATE_DISK_MIN_FREE_MB=0, so the disk lease below sets it itself: on a
# machine whose $TMPDIR has little free space (a 15G tmpfs gives a -5916M limit) the real `df` refuses it.
rm -rf "$POOL" "$WORK/ram"; rm -f "$WORK/tdir-s12" "$WORK/tdir-s12b"
( cd "$WORK/repo" && exec env -i PATH="$WORK/bin:$PATH" CODESCOUT_GATE_POOL="$POOL" CARGO_HOME="$WORK/home/.cargo" \
    CODESCOUT_GATE_DISK_MIN_FREE_MB=0 CODESCOUT_GATE_RAM_MEMINFO="$MEMINFO_HOST" bash "$WITH" sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-s12" ) > "$WORK/out-s12" 2>&1; rc=$?
eq "S12 a lease with HOME and XDG_CONFIG_HOME unset exits 0" "$rc" "0"
eq "S12 with no unbound variable" "$(grep -c 'unbound variable' "$WORK/out-s12")" "0"
eq "S12 on the disk pool" "$(s_target s12)" "$POOL/slot-0"
( cd "$WORK/repo" && exec env -i PATH="$WORK/ramstub:$WORK/bin:$PATH" CODESCOUT_GATE_POOL="$POOL" CARGO_HOME="$WORK/home/.cargo" \
    "${S_OK[@]}" CODESCOUT_GATE_RAM_POOL="$WORK/ram" \
    bash "$WITH" sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-s12b" ) > "$WORK/out-s12b" 2>&1; rc=$?
eq "S12 with HOME unset the environment alone can still name the RAM pool: exit 0" "$rc" "0"
eq "S12 and the RAM slot is leased" "$(s_target s12b)" "$WORK/ram/slot-0"
eq "S12 with no unbound variable there either" "$(grep -c 'unbound variable' "$WORK/out-s12b")" "0"

# S13: a pool directory this user cannot write. The lease falls back to disk and says why in ONE
# line of the tier's own, not in the shell's raw `mkdir:` / `Permission denied`.
if [ "$(id -u)" != 0 ]; then
    ram_cfg "CODESCOUT_GATE_RAM_POOL=$WORK/ram-ro"; rm -rf "$POOL" "$WORK/ram-ro"; mkdir -p "$WORK/ram-ro"; chmod 555 "$WORK/ram-ro"
    s_run s13 "${S_OK[@]}"; rc=$?
    chmod 755 "$WORK/ram-ro"
    eq "S13 an unwritable pool directory: exit 0" "$rc" "0"
    eq "S13 the disk slot is leased" "$(s_target s13)" "$POOL/slot-0"
    eq "S13 one RAM tier skipped line" "$(grep -c 'RAM tier skipped' "$WORK/out-s13")" "1"
    eq "S13 which names the pool and the knob" "$(grep 'RAM tier skipped' "$WORK/out-s13" | grep -c "$WORK/ram-ro.*CODESCOUT_GATE_RAM_POOL")" "1"
    eq "S13 and no raw shell error" "$(grep -c -E 'Permission denied|mkdir:' "$WORK/out-s13")" "0"
    rm -rf "$POOL" "$WORK/ro-parent"; mkdir -p "$WORK/ro-parent"; chmod 555 "$WORK/ro-parent"
    ram_cfg "CODESCOUT_GATE_RAM_POOL=$WORK/ro-parent/pool"
    s_run s13b "${S_OK[@]}"; rc=$?
    chmod 755 "$WORK/ro-parent"
    eq "S13 a pool that cannot be created: exit 0" "$rc" "0"
    eq "S13 the disk slot is leased" "$(s_target s13b)" "$POOL/slot-0"
    eq "S13 one RAM tier skipped line" "$(grep -c 'RAM tier skipped' "$WORK/out-s13b")" "1"
    eq "S13 and no raw shell error" "$(grep -c -E 'Permission denied|mkdir:' "$WORK/out-s13b")" "0"
else
    echo "  SKIP  S13 runs as root, which can write a mode 555 directory"
fi
ram_cfg

echo "T. a lease takes a RAM slot before the disk pool, bounded to RAM_SLOTS; --slot ram-N never falls back"
# Case S's stubs (the `df` among them), plus the 20 GiB mm_stat fixture below.
RAM="$WORK/ram-t"
printf '%s\n' "1048576 524288 600000 21474836480 700000 0 0 0 0" > "$WORK/mmstat-20g"       # a 20 GiB cap
T_OK=(CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-high" CODESCOUT_GATE_RAM_MMSTAT="$WORK/mmstat-20g")
T_PATH="$WORK/ramstub:$WORK/bin:$PATH"
# t_run <tag> [VAR=value ...] bash "$WITH" ... — one with-slot.sh run on the RAM-tier fixtures.
t_run() { local tag="$1"; shift; rm -f "$WORK/tdir-$tag"; run_with "$tag" PATH="$T_PATH" "${T_OK[@]}" "$@"; }
seen_all() { sort -u "$WORK/seen-$1" 2>/dev/null | tr '\n' ' ' | sed 's/ $//'; }
# Wait until nothing holds <lock>: the holder polls for its hold-file every 0.1 s.
wait_free() { local f; for _ in $(seq 1 50); do ( exec {f}>"$1"; flock -n "$f" ) 2>/dev/null && return 0; sleep 0.1; done; return 1; }
t_release() { rm -f "$WORK/hold-$1"; wait_free "$2"; }
CHECKOUT="$(git -C "$WORK/repo" rev-parse --show-toplevel)"

POOL="$WORK/pool-t"; rm -rf "$POOL" "$RAM"; mkdir -p "$RAM"; ram_src /dev/zram1
ram_cfg "CODESCOUT_GATE_RAM_POOL=$RAM"
run_gate t1 sid-t1 PATH="$T_PATH" "${T_OK[@]}"
eq "T1 a gate run's lanes all see the first RAM slot" "$(seen_all t1)" "$RAM/slot-0"
eq "T1 and the disk pool is untouched" "$([ -e "$POOL" ] && echo created || echo absent)" "absent"
eq "T6 the lessee stamp is written in the RAM slot (the eviction runs there)" "$(cat "$RAM/slot-0/.codescout-lessee" 2>/dev/null)" "$CHECKOUT"

if hold_lock t2 "$RAM/slot-0.lock"; then
    run_gate t2 sid-t2 PATH="$T_PATH" "${T_OK[@]}"
    eq "T2 with slot-0 held, the run sees the second RAM slot" "$(seen_all t2)" "$RAM/slot-1"
    eq "T2 and slot-1 was created for it" "$([ -d "$RAM/slot-1" ] && echo dir || echo none)" "dir"
    t_release t2 "$RAM/slot-0.lock"
else
    no "T2 the lock was held" "hold_lock failed"
fi

if hold_lock t3a "$RAM/slot-0.lock" && hold_lock t3b "$RAM/slot-1.lock"; then
    run_gate t3 sid-t3 PATH="$T_PATH" "${T_OK[@]}"
    eq "T3 with both RAM slots held, the run sees the disk slot" "$(seen_all t3)" "$POOL/slot-0"
    eq "T3 and no RAM slot-2 directory is created" "$([ -e "$RAM/slot-2" ] && echo created || echo absent)" "absent"
    eq "T3 nor a RAM slot-2 lock file" "$([ -e "$RAM/slot-2.lock" ] && echo created || echo absent)" "absent"
    eq "T3 and one line says why: all the RAM slots are held, with the knob" \
        "$(grep -c 'gate.sh: RAM tier skipped: all 2 RAM slots are held (CODESCOUT_GATE_RAM_SLOTS)' "$WORK/out-t3")" "1"
    eq "T3 and it is the only RAM tier line" "$(grep -c 'RAM tier' "$WORK/out-t3")" "1"
    t_release t3a "$RAM/slot-0.lock"; t_release t3b "$RAM/slot-1.lock"
else
    no "T3 both locks were held" "hold_lock failed"
fi

# A named RAM slot: exactly that one, or a refusal that runs nothing.
mkdir -p "$RAM/slot-1"
t_run t4 bash "$WITH" --slot ram-1 sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-t4"; rc=$?
eq "T4 --slot ram-1 leases exactly RAM slot-1 although slot-0 is free" "$(s_target t4)" "$RAM/slot-1"
eq "T4 and exits 0" "$rc" "0"
if hold_lock t4h "$RAM/slot-1.lock"; then
    t_run t4b bash "$WITH" --slot ram-1 sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-t4b"; rc=$?
    eq "T4 a held RAM slot-1 exits 2" "$rc" "2"
    eq "T4 and runs nothing, not even on the free RAM slot-0 or on disk" "$([ -e "$WORK/tdir-t4b" ] && echo ran || echo none)" "none"
    t_release t4h "$RAM/slot-1.lock"
else
    no "T4 slot-1 lock was held" "hold_lock failed"
fi
t_run t4c bash "$WITH" --slot ram-1 sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-t4c"
eq "T4 freed, it is leased again" "$(s_target t4c)" "$RAM/slot-1"
rm -rf "$RAM/slot-1"
t_run t4d bash "$WITH" --slot ram-1 sh -c ': > "$1"' _ "$WORK/ran-t4d"; rc=$?
eq "T4 an absent RAM slot exits 2" "$rc" "2"
eq "T4 and runs nothing" "$([ -e "$WORK/ran-t4d" ] && echo ran || echo none)" "none"
t_run t4e bash "$WITH" --slot ram-2 sh -c ': > "$1"' _ "$WORK/ran-t4e"; rc=$?
eq "T4 a RAM slot at RAM_SLOTS exits 2" "$rc" "2"
eq "T4 and creates no lock file for it" "$([ -e "$RAM/slot-2.lock" ] && echo created || echo absent)" "absent"
# With slot-2's directory PRESENT, only the range check stands between RAM_SLOTS=2 and a third slot.
mkdir -p "$RAM/slot-2"
t_run t4e2 bash "$WITH" --slot ram-2 sh -c ': > "$1"' _ "$WORK/ran-t4e2"; rc=$?
eq "T4 an existing directory at RAM_SLOTS is still out of range: exit 2" "$rc" "2"
eq "T4 saying it is outside the RAM tier's slots" "$(grep -c "outside the RAM tier's slots (CODESCOUT_GATE_RAM_SLOTS=2" "$WORK/out-t4e2")" "1"
eq "T4 running nothing" "$([ -e "$WORK/ran-t4e2" ] && echo ran || echo none)" "none"
eq "T4 and creating no lock file for it" "$([ -e "$RAM/slot-2.lock" ] && echo created || echo absent)" "absent"
rm -rf "$RAM/slot-2"
t_run t4f bash "$WITH" --slot ram- sh -c ': > "$1"' _ "$WORK/ran-t4f"; rc=$?
eq "T4 'ram-' with no number exits 2" "$rc" "2"
eq "T4 and runs nothing (it must not turn into an unnamed lease)" "$([ -e "$WORK/ran-t4f" ] && echo ran || echo none)" "none"
t_run t4g bash "$WITH" --slot ram-x sh -c ': > "$1"' _ "$WORK/ran-t4g"; rc=$?
eq "T4 a RAM slot that is not a number exits 2" "$rc" "2"
t_run t4h2 CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-low" bash "$WITH" --slot ram-0 sh -c ': > "$1"' _ "$WORK/ran-t4h"; rc=$?
eq "T4 an unadmitted tier exits 2 rather than fall back to disk" "$rc" "2"
eq "T4 saying why" "$(grep -c 'is below the 12288M floor' "$WORK/out-t4h2")" "1"
eq "T4 and runs nothing" "$([ -e "$WORK/ran-t4h" ] && echo ran || echo none)" "none"

# Numeric --slot is the disk pool, as before, even with a RAM tier configured and free.
mkdir -p "$POOL/slot-0"
t_run t4i bash "$WITH" --slot 0 sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-t4i"
eq "T4 a numeric --slot leases the disk slot" "$(s_target t4i)" "$POOL/slot-0"
eq "T4 and says nothing about the tier" "$(grep -c 'RAM tier' "$WORK/out-t4i")" "0"

ram_cfg
t_run t5 bash "$WITH" --slot ram-1 sh -c ': > "$1"' _ "$WORK/ran-t5"; rc=$?
eq "T5 --slot ram-1 with no RAM config exits 2" "$rc" "2"
eq "T5 naming the RAM tier" "$(grep -c 'RAM tier' "$WORK/out-t5")" "1"
eq "T5 and runs nothing" "$([ -e "$WORK/ran-t5" ] && echo ran || echo none)" "none"

# RAM_SLOTS=0 is a valid config with no RAM slots: the disk slot, silently, exit 0.
RAM7="$WORK/ram-t7"; rm -rf "$RAM7" "$POOL"
ram_cfg "CODESCOUT_GATE_RAM_POOL=$RAM7" "CODESCOUT_GATE_RAM_SLOTS=0"
t_run t7 bash "$WITH" sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-t7"; rc=$?
eq "T7 RAM_SLOTS=0: the disk slot is leased" "$(s_target t7)" "$POOL/slot-0"
eq "T7 and says nothing about a RAM tier" "$(grep -c 'RAM tier' "$WORK/out-t7")" "0"
eq "T7 and exits 0" "$rc" "0"
eq "T7 and touches nothing under the RAM pool" "$([ -e "$RAM7" ] && echo created || echo absent)" "absent"
t_run t7b bash "$WITH" --slot ram-0 sh -c ': > "$1"' _ "$WORK/ran-t7b"; rc=$?
eq "T7 --slot ram-0 with no RAM slots exits 2" "$rc" "2"
ram_cfg

echo "U. the RAM slots share one budget: a lease counts every held slot, and idle slots are emptied least-recently-leased first"
# The pool rule (spec 2, 4.d) is: need_i = max(GROWTH, COLD - size_i) summed over the own slot and
# every OTHER slot whose lock is held; admit when df free >= sum AND (mm_stat cap - used) * 22 >= sum * 10.
# `du -sm` rounds up and counts directory blocks, so the sizes the rule sees are read the same way
# here: an empty slot (a directory and a stamp) reads 1 MiB, a slot of N `fill`s (2 MiB each) reads
# 2N+1. Each sub-case sets df-cap to the measured `du -sm` of the pool plus the free space it wants,
# and keeps the free space 2 MiB or more away from the threshold.
RAM_U="$WORK/ram-u"; POOL="$WORK/pool-u"
U_KNOBS=(CODESCOUT_GATE_RAM_COLD_MB=8 CODESCOUT_GATE_RAM_GROWTH_MB=2)
ram_src /dev/zram1
ram_cfg "CODESCOUT_GATE_RAM_POOL=$RAM_U"
# u_slot <n> <fills> [<touch -d age of the stamp>] — an idle RAM slot with its lock file; no age, no stamp.
u_slot() {
    local d="$RAM_U/slot-$1" i
    rm -rf "$d"; mkdir -p "$d"; : > "$RAM_U/slot-$1.lock"
    for i in $(seq 1 "$2"); do fill "$d/f$i"; done
    if [ -n "${3:-}" ]; then printf '%s\n' /elsewhere > "$d/.codescout-lessee"; touch -d "$3" "$d/.codescout-lessee"; fi
}
u_fresh() { rm -rf "$RAM_U" "$POOL" "$WORK/df-cap"; mkdir -p "$RAM_U"; }
u_cap()   { echo $(( $(du -sm "$RAM_U" | cut -f1) + $1 )) > "$WORK/df-cap"; }
# u_run <tag> [VAR=value ...] — one with-slot.sh lease. The command records its target dir and
# whether the lock of RAM slot-0 can be taken from inside it: a lock fd that leaked from a given-up
# RAM lease would still be held there.
u_run() {
    local tag="$1"; shift
    rm -f "$WORK/state-$tag"
    t_run "$tag" "${U_KNOBS[@]}" "$@" bash "$WITH" bash -c \
        'echo "$CARGO_TARGET_DIR" > "$1"; exec {f}>"$2"; flock -n "$f" && echo free > "$3" || echo held > "$3"' \
        _ "$WORK/tdir-$tag" "$RAM_U/slot-0.lock" "$WORK/state-$tag"
}
u_state() { cat "$WORK/state-$1" 2>/dev/null; }
mkdir -p "$WORK/probe-u" "$WORK/probe-u0"; echo /x > "$WORK/probe-u0/.codescout-lessee"; fill "$WORK/probe-u/a"; fill "$WORK/probe-u/b"
eq "U0 precondition: a directory and a stamp read 1 MiB" "$(du -sm "$WORK/probe-u0" | cut -f1)" "1"
eq "U0 precondition: two fills read at least 4 MiB" "$([ "$(du -sm "$WORK/probe-u/a" "$WORK/probe-u/b" | awk '{s+=$1} END {print s}')" -ge 4 ] && echo yes || echo no)" "yes"

# An empty own slot needs max(2, 8-1) = 7 MiB.
u_fresh; u_cap 5
u_run u1; rc=$?
eq "U1 5 MiB free against a need of 7: the run goes to the disk pool" "$(s_target u1)" "$POOL/slot-0"
eq "U1 and exits 0" "$rc" "0"
eq "U1 the message names the logical budget" "$(grep -c 'logical (df) [0-9]*M free, 7M needed' "$WORK/out-u1")" "1"
eq "U1 and the RAM budget" "$(grep -c 'RAM (mm_stat) [0-9]*M left, 4M needed' "$WORK/out-u1")" "1"
eq "U1 the given-up RAM lease holds no lock fd in the disk run" "$(u_state u1)" "free"
eq "U1 the disk lease was whole: its slot carries the lessee stamp" "$(cat "$POOL/slot-0/.codescout-lessee" 2>/dev/null)" "$CHECKOUT"
u_fresh; u_cap 9
u_run u2
eq "U2 9 MiB free against a need of 7: the run stays in RAM slot-0" "$(s_target u2)" "$RAM_U/slot-0"
eq "U2 without a word about the tier" "$(grep -c 'RAM tier' "$WORK/out-u2")" "0"
eq "U2 and the lease still holds that lock inside the run" "$(u_state u2)" "held"
eq "U2 and the disk pool is untouched" "$([ -e "$POOL" ] && echo created || echo absent)" "absent"

# Idle slots are emptied oldest stamp first, and only as many as the rule needs. The own slot's
# need is 7, free is 5; each idle slot of 3 fills holds at least 6 MiB, so one is enough.
u_fresh; u_slot 1 3 "2 hours ago"; u_slot 2 3 "1 hour ago"; u_cap 5
u_run u3 CODESCOUT_GATE_RAM_SLOTS=3
eq "U3 the run is in RAM slot-0" "$(s_target u3)" "$RAM_U/slot-0"
eq "U3 the slot leased 2 h ago is emptied" "$(state "$RAM_U/slot-1")" "gone"
eq "U3 the slot leased 1 h ago is kept" "$(state "$RAM_U/slot-2/f1")" "kept"
eq "U3 the emptied slot's lock file is not unlinked" "$(state "$RAM_U/slot-1.lock")" "kept"
eq "U3 and the message names it" "$(grep -c 'emptying idle RAM slot-1' "$WORK/out-u3")" "1"
eq "U3 with the date of its last lease" "$(grep -c -E 'emptying idle RAM slot-1 \(last leased [0-9]{4}-[0-9]{2}-[0-9]{2} [0-9:]{8}\)' "$WORK/out-u3")" "1"
u_fresh; u_slot 1 3 "1 hour ago"; u_slot 2 3 "2 hours ago"; u_cap 5
u_run u3b CODESCOUT_GATE_RAM_SLOTS=3
eq "U3 with the ages swapped, slot-2 is the one emptied" "$(state "$RAM_U/slot-2")" "gone"
eq "U3 and slot-1 is kept" "$(state "$RAM_U/slot-1/f1")" "kept"
# A slot with no stamp counts as the oldest.
u_fresh; u_slot 1 3 "2 hours ago"; u_slot 2 3; u_cap 5
u_run u4 CODESCOUT_GATE_RAM_SLOTS=3
eq "U4 the run is in RAM slot-0" "$(s_target u4)" "$RAM_U/slot-0"
eq "U4 the slot with no stamp is emptied first" "$(state "$RAM_U/slot-2")" "gone"
eq "U4 and the message says it was never stamped, not a 1970 date" "$(grep -c 'emptying idle RAM slot-2 (never stamped) to make room' "$WORK/out-u4")" "1"
eq "U4 with no date in it" "$(grep -c '1970' "$WORK/out-u4")" "0"
eq "U4 and the one stamped 2 h ago is kept" "$(state "$RAM_U/slot-1/f1")" "kept"
# The rule is computed again after each removal: with 1 MiB free, one idle slot (at least 4 MiB) is not enough.
u_fresh; u_slot 1 2 "2 hours ago"; u_slot 2 2 "1 hour ago"; u_cap 1
u_run u4b CODESCOUT_GATE_RAM_SLOTS=3
eq "U4 two removals needed: the run is in RAM slot-0" "$(s_target u4b)" "$RAM_U/slot-0"
eq "U4 the older is emptied" "$(state "$RAM_U/slot-1")" "gone"
eq "U4 and the newer too" "$(state "$RAM_U/slot-2")" "gone"

# A held slot is counted and never emptied; with GROWTH 4 a slot of 4 fills (reads 9) needs 4 MiB,
# so own 4 + held 4 = 8, against an own need alone of 4.
u_fresh; u_slot 0 4; u_slot 1 4 "1 hour ago"; u_cap 6
if hold_lock u5 "$RAM_U/slot-1.lock"; then
    u_run u5 CODESCOUT_GATE_RAM_GROWTH_MB=4
    eq "U5 6 MiB free covers the own slot (4) but not the held one too (8): the run goes to disk" "$(s_target u5)" "$POOL/slot-0"
    eq "U5 the held slot keeps its contents" "$(state "$RAM_U/slot-1/f4")" "kept"
    eq "U5 and so does the own slot, which is not emptied to make room" "$(state "$RAM_U/slot-0/f4")" "kept"
    eq "U5 the message counts both slots (a sum of 8)" "$(grep -c 'logical (df) [0-9]*M free, 8M needed' "$WORK/out-u5")" "1"
    t_release u5 "$RAM_U/slot-1.lock"
    u_cap 10
    hold_lock u5b "$RAM_U/slot-1.lock" >/dev/null
    u_run u5b CODESCOUT_GATE_RAM_GROWTH_MB=4
    eq "U5 10 MiB free covers both: the run stays in RAM slot-0" "$(s_target u5b)" "$RAM_U/slot-0"
    t_release u5b "$RAM_U/slot-1.lock"
else
    no "U5 the lock was held" "hold_lock failed"
fi
# Only the own slot is there and it cannot fit: nothing else to empty, and its contents stay.
u_fresh; u_slot 0 2; u_cap 0
u_run u7
eq "U7 a lone own slot that does not fit: the run goes to disk" "$(s_target u7)" "$POOL/slot-0"
eq "U7 and the own slot keeps its contents" "$(state "$RAM_U/slot-0/f2")" "kept"
eq "U7 the verdict is a short budget, not an unreadable one" "$(grep -c 'logical (df) [0-9]*M free, 3M needed' "$WORK/out-u7")" "1"

# Only the RAM budget is short: free space is large (df-cap defaults to 1000000), mm_stat leaves
# cap - used = 1 MiB. The own need is 7, so the RAM side wants 7 * 10 / 22 = 4 MiB (rounded up).
printf '%s\n' "1048576 524288 8588886016 8589934592 8589934592 0 0 0 0" > "$WORK/mmstat-left1"
printf '%s\n' "1048576 524288 8585740288 8589934592 8589934592 0 0 0 0" > "$WORK/mmstat-left4"
printf '%s\n' "1048576 524288 8586788864 8589934592 8589934592 0 0 0 0" > "$WORK/mmstat-left3"
u_fresh
u_run u6 CODESCOUT_GATE_RAM_MMSTAT="$WORK/mmstat-left1"
eq "U6 RAM short, space plentiful: the run goes to the disk pool" "$(s_target u6)" "$POOL/slot-0"
eq "U6 the message names mm_stat and what is left" "$(grep -c 'RAM (mm_stat) 1M left, 4M needed' "$WORK/out-u6")" "1"
u_fresh
u_run u6b CODESCOUT_GATE_RAM_MMSTAT="$WORK/mmstat-left4"
eq "U6 4 MiB left against 4 needed: the run stays in RAM" "$(s_target u6b)" "$RAM_U/slot-0"
u_fresh
u_run u6c CODESCOUT_GATE_RAM_MMSTAT="$WORK/mmstat-left3"
eq "U6 3 MiB left is under it: the run goes to disk" "$(s_target u6c)" "$POOL/slot-0"

# A NAMED RAM slot is the operator's explicit choice, often to repair that very tree, so the pool
# rule never applies to it: with a budget far too short (free 0 against a need of 7 or more), the
# command still runs in exactly that slot, no idle neighbour is emptied, and the status passes through.
u_fresh; u_slot 0 3 "2 hours ago"; u_slot 1 1; u_cap 0
t_run u8 "${U_KNOBS[@]}" bash "$WITH" --slot ram-1 sh -c 'echo "$CARGO_TARGET_DIR" > "$1"; exit 7' _ "$WORK/tdir-u8"; rc=$?
eq "U8 --slot ram-1 with the budget short runs in RAM slot-1" "$(s_target u8)" "$RAM_U/slot-1"
eq "U8 and its exit status passes through" "$rc" "7"
eq "U8 the named slot carries the lessee stamp of the checkout" "$(cat "$RAM_U/slot-1/.codescout-lessee" 2>/dev/null)" "$CHECKOUT"
eq "U8 the idle neighbour slot-0 keeps its contents" "$(state "$RAM_U/slot-0/f3")" "kept"
eq "U8 and its stamp" "$(state "$RAM_U/slot-0/.codescout-lessee")" "kept"
eq "U8 nothing is said about the pool budget" "$(grep -c 'pool budget' "$WORK/out-u8")" "0"
eq "U8 the lock of slot-1 is released after the command" "$(wait_free "$RAM_U/slot-1.lock" && echo free || echo held)" "free"
eq "U8 the disk pool is untouched" "$([ -e "$POOL" ] && echo created || echo absent)" "absent"
t_run u8c "${U_KNOBS[@]}" bash "$WITH" --slot ram-1 sh -c 'rm -rf "$CARGO_TARGET_DIR"/*'; rc=$?
eq "U8 the repair, rm -rf of the named tree's contents, succeeds with the budget short" "$rc" "0"
eq "U8 and removes the tree's files" "$(state "$RAM_U/slot-1/f1")" "gone"
eq "U8 while the neighbour still keeps its contents" "$(state "$RAM_U/slot-0/f3")" "kept"
# No neighbour to empty at all: the budget alone must not refuse a named slot.
u_fresh; u_slot 1 1; u_cap 0
t_run u8e "${U_KNOBS[@]}" bash "$WITH" --slot ram-1 sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-u8e"; rc=$?
eq "U8 a short budget with no neighbour does not refuse a named slot" "$rc" "0"
eq "U8 and the command ran in that slot" "$(s_target u8e)" "$RAM_U/slot-1"
rm -f "$WORK/df-cap"; ram_cfg

echo "V. every slot, RAM or disk, is built with line-tables-only debug info and no incremental"
# A RAM lease takes them unless CODESCOUT_GATE_RAM_CARGO_ENV=0, a disk lease unless
# CODESCOUT_GATE_DISK_CARGO_ENV=0 (pool log, 2026-12-14 to 15: 62 disk leases without them held 29 to 31 GB a slot, 443 RAM
# leases with them 11 to 13 GB, for the same code). They are exported after the pool rule, so the tier a lease
# ends in decides which knob applies. The caller's own value wins, per variable, even an empty one. This shell's own CARGO_* values must not decide the cases.
unset CARGO_PROFILE_DEV_DEBUG CARGO_INCREMENTAL
RAM_V="$WORK/ram-v"; POOL="$WORK/pool-v"; rm -rf "$RAM_V" "$POOL" "$WORK/df-cap"; mkdir -p "$RAM_V"
ram_src /dev/zram1
ram_cfg "CODESCOUT_GATE_RAM_POOL=$RAM_V"
# v_seen <tag> — what the command recorded: "<debug> <incremental>", `<unset>` for an unset or empty one.
v_seen() { cat "$WORK/vseen-$1" 2>/dev/null; }
# v_run <tag> [VAR=value ...] — one with-slot.sh run whose command records its target dir (tdir-<tag>)
# and the two settings (vseen-<tag>).
V_PROBE='echo "$CARGO_TARGET_DIR" > "$2"; echo "${CARGO_PROFILE_DEV_DEBUG:-<unset>} ${CARGO_INCREMENTAL:-<unset>}" > "$1"'
v_run() {
    local tag="$1"; shift
    rm -f "$WORK/vseen-$tag"
    t_run "$tag" "$@" bash "$WITH" sh -c "$V_PROBE" _ "$WORK/vseen-$tag" "$WORK/tdir-$tag"
}
v_run_slot() { # v_run_slot <tag> <slot> [VAR=value ...]
    local tag="$1" slot="$2"; shift 2
    rm -f "$WORK/vseen-$tag"
    t_run "$tag" "$@" bash "$WITH" --slot "$slot" sh -c "$V_PROBE" _ "$WORK/vseen-$tag" "$WORK/tdir-$tag"
}
v_run v1
eq "V1 a RAM lease is in a RAM slot" "$(s_target v1 2>/dev/null)" "$RAM_V/slot-0"
eq "V1 and sees line-tables-only and no incremental" "$(v_seen v1)" "line-tables-only 0"
v_run v2 CARGO_INCREMENTAL=1
eq "V2 a preset CARGO_INCREMENTAL=1 stays, the other is still exported" "$(v_seen v2)" "line-tables-only 1"
v_run v2b CARGO_PROFILE_DEV_DEBUG=full
eq "V2 a preset CARGO_PROFILE_DEV_DEBUG=full stays, the other is still exported" "$(v_seen v2b)" "full 0"
rm -f "$WORK/vempty"
t_run v2c CARGO_INCREMENTAL= CARGO_PROFILE_DEV_DEBUG= bash "$WITH" sh -c 'echo "${CARGO_PROFILE_DEV_DEBUG+set}:${CARGO_PROFILE_DEV_DEBUG} ${CARGO_INCREMENTAL+set}:${CARGO_INCREMENTAL}" > "$1"' _ "$WORK/vempty"
eq "V2 a variable present but empty counts as set and stays empty" "$(cat "$WORK/vempty" 2>/dev/null)" "set: set:"
v_run v3 CODESCOUT_GATE_RAM_CARGO_ENV=0
eq "V3 CODESCOUT_GATE_RAM_CARGO_ENV=0 exports neither" "$(v_seen v3)" "<unset> <unset>"
eq "V3 and the run was still in the RAM tier" "$(s_target v3 2>/dev/null)" "$RAM_V/slot-0"
if hold_lock v4a "$RAM_V/slot-0.lock" && hold_lock v4b "$RAM_V/slot-1.lock"; then
    v_run v4
    eq "V4 with both RAM slots held, the run is on disk" "$(s_target v4 2>/dev/null)" "$POOL/slot-0"
    eq "V4 and a disk run sees line-tables-only and no incremental too" "$(v_seen v4)" "line-tables-only 0"
    eq "V4 and says why the RAM tier was skipped" "$(grep -c 'RAM tier skipped: all 2 RAM slots are held (CODESCOUT_GATE_RAM_SLOTS)' "$WORK/out-v4")" "1"
    t_release v4a "$RAM_V/slot-0.lock"; t_release v4b "$RAM_V/slot-1.lock"
else
    no "V4 both locks were held" "hold_lock failed"
fi
# V5: the pool rule gives the RAM lease up, and the disk run takes the settings by its own knob.
RAM_U="$RAM_V"; U_KNOBS=(CODESCOUT_GATE_RAM_COLD_MB=8 CODESCOUT_GATE_RAM_GROWTH_MB=2)
u_fresh; u_cap 5
v_run v5 "${U_KNOBS[@]}"
eq "V5 the rule gives the RAM lease up: the run is on disk" "$(s_target v5 2>/dev/null)" "$POOL/slot-0"
eq "V5 and the disk run sees both settings" "$(v_seen v5)" "line-tables-only 0"
u_fresh; u_cap 9
v_run v5b "${U_KNOBS[@]}"
eq "V5 the same budget with room keeps the RAM lease" "$(s_target v5b 2>/dev/null)" "$RAM_V/slot-0"
eq "V5 and that kept lease carries both settings" "$(v_seen v5b)" "line-tables-only 0"
# V6: a named RAM slot is a RAM-slot lease too.
u_fresh; mkdir -p "$RAM_V/slot-1"
v_run_slot v6 ram-1
eq "V6 --slot ram-1 leases RAM slot-1" "$(s_target v6 2>/dev/null)" "$RAM_V/slot-1"
eq "V6 and sees line-tables-only, and no CARGO_INCREMENTAL in the incremental slot" "$(v_seen v6)" "line-tables-only <unset>"
v_run_slot v6b ram-1 CODESCOUT_GATE_RAM_CARGO_ENV=0
eq "V6 with CODESCOUT_GATE_RAM_CARGO_ENV=0 a named slot gets neither" "$(v_seen v6b)" "<unset> <unset>"
# A numeric --slot is the disk pool: it takes the disk knob.
mkdir -p "$POOL/slot-0"
v_run_slot v6c 0
eq "V6 a numeric --slot is the disk pool, with both settings" "$(v_seen v6c)" "line-tables-only 0"
# V7: CODESCOUT_GATE_DISK_CARGO_ENV=0 exports neither on disk; the RAM knob does not reach the disk run.
v_run_slot v7 0 CODESCOUT_GATE_DISK_CARGO_ENV=0
eq "V7 CODESCOUT_GATE_DISK_CARGO_ENV=0 exports neither on a disk slot" "$(v_seen v7)" "<unset> <unset>"
v_run_slot v7b 0 CODESCOUT_GATE_RAM_CARGO_ENV=0
eq "V7 CODESCOUT_GATE_RAM_CARGO_ENV=0 does not reach a disk slot" "$(v_seen v7b)" "line-tables-only 0"
# V8: the caller's own values win on disk too, per variable, even an empty one.
v_run_slot v8 0 CARGO_INCREMENTAL=1
eq "V8 a preset CARGO_INCREMENTAL=1 stays on disk, the other is still exported" "$(v_seen v8)" "line-tables-only 1"
v_run_slot v8b 0 CARGO_PROFILE_DEV_DEBUG=full
eq "V8 a preset CARGO_PROFILE_DEV_DEBUG=full stays on disk, the other is still exported" "$(v_seen v8b)" "full 0"
eq "V6 and the slot used is the disk slot" "$(s_target v6c 2>/dev/null)" "$POOL/slot-0"
rm -f "$WORK/df-cap"; ram_cfg

echo "W. gate.sh names the tier it used, prints the zram figures, and says so when a lane is red in a RAM slot"
# Spec 7. Three lines, each printed only for a RAM lease: the tier and why near the top, the figures
# after the tree size, and on any red lane one line after GATE EXITS that names the tier and says that
# a `No space left on device` or I/O error in the lane output is the tier, not the code. gate.sh does not
# read lane output to decide, so the line is printed on every red RAM run. A disk run, configured or not,
# prints none of them. The stub cargo exits with GATE_TEST_EXIT, the fixture fmt and python lanes with
# GATE_TEST_FMT_EXIT and GATE_TEST_PY_EXIT. mmstat-w is chosen to print as 10.1G / 3.5G / 20.0G.
RAM_W="$WORK/ram-w"; POOL="$WORK/pool-w"; rm -rf "$RAM_W" "$POOL"; mkdir -p "$RAM_W"
printf '%s\n' "10842275840 524288 3758096384 21474836480 700000 0 0 0 0" > "$WORK/mmstat-w"
echo 20480 > "$WORK/df-cap"
ram_src /dev/zram1; ram_cfg "CODESCOUT_GATE_RAM_POOL=$RAM_W"
W_OK=(PATH="$T_PATH" CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-high" CODESCOUT_GATE_RAM_MMSTAT="$WORK/mmstat-w")
W_REPORT='gate.sh: tier RAM (zram1): 10.1G logical, 3.5G RAM of 20.0G cap, 20.0G free'
w_line()  { grep -n -m1 -F -- "$2" "$WORK/out-$1" | cut -d: -f1; }                  # w_line <tag> <text>: first line number
w_count() { grep -c -F -- "$2" "$WORK/out-$1"; }                                   # w_count <tag> <text>
w_red()   { grep -F 'RAM tier' "$WORK/out-$1" | grep -c -F 'No space left on device'; }
w_after() { [ "$(w_line "$1" "$2")" -gt "$(w_line "$1" "$3")" ] 2>/dev/null && echo after || echo not-after; }

# W0 (spec 9): a machine with no RAM-tier config runs the gate exactly as it did before the tier
# existed. Without the `GATE_TIER` guard around `ram_tier_report`, RAM_DEV is never set and the
# report dies on `RAM_DEV: unbound variable` before the gate can print GATE EXITS. The `gate.sh:`
# lines are compared as a whole list (volatile tails cut off), so a new line of the tier's cannot
# slip into a disk run unnoticed.
ram_cfg; rm -rf "$POOL"
run_gate w0 sid-w0; rc=$?
eq "W0 an unconfigured green run exits 0" "$rc" "0"
eq "W0 with no unbound variable" "$(w_count w0 'unbound variable')" "0"
eq "W0 and no command not found" "$(w_count w0 'command not found')" "0"
eq "W0 the GATE EXITS line is reached, every lane at 0" "$(w_count w0 'GATE EXITS -> FMT=0 CLIPPY=0 DEFAULT=0')" "1"
eq "W0 and so is what green does not cover" "$(w_count w0 'gate.sh: green here does not cover:')" "1"
eq "W0 no 'RAM tier' text" "$(w_count w0 'RAM tier')" "0"
eq "W0 no 'tier RAM' line" "$(w_count w0 'tier RAM')" "0"
eq "W0 the disk lease is the one used" "$(seen_all w0)" "$POOL/slot-0"
eq "W0 the gate.sh: lines are the pre-tier ones, in order" \
    "$(grep '^gate\.sh:' "$WORK/out-w0" | sed -E 's/^(gate\.sh: (CARGO_TARGET_DIR=|leased for THIS run only|Python light lane output|tree size|pool total|PYTHON ran beside|green here does not cover:)).*/\1/')" \
    "$(printf '%s\n' 'gate.sh: CARGO_TARGET_DIR=' 'gate.sh: leased for THIS run only' 'gate.sh: Python light lane output' 'gate.sh: tree size' 'gate.sh: pool total' 'gate.sh: PYTHON ran beside' 'gate.sh: green here does not cover:')"
ram_cfg "CODESCOUT_GATE_RAM_POOL=$RAM_W"; rm -rf "$POOL"

run_gate w1 sid-w1 "${W_OK[@]}"; rc=$?
eq "W1 a green RAM run exits 0" "$rc" "0"
eq "W1 it ran in the RAM slot" "$(seen_all w1)" "$RAM_W/slot-0"
eq "W1 two 'gate.sh: tier RAM (' lines: one near the top, one with the figures" "$(w_count w1 'gate.sh: tier RAM (')" "2"
eq "W1 the first follows the CARGO_TARGET_DIR line directly" \
    "$(w_line w1 'gate.sh: tier RAM (')" "$(( $(w_line w1 'gate.sh: CARGO_TARGET_DIR=') + 1 ))"
eq "W1 and names the RAM pool" "$(grep -m1 -F 'gate.sh: tier RAM (' "$WORK/out-w1" | grep -c -F -- "$RAM_W")" "1"
eq "W1 the figures line is exact" "$(grep -c -Fx -- "$W_REPORT" "$WORK/out-w1")" "1"
eq "W1 and comes after the tree size" "$(w_after w1 "$W_REPORT" 'gate.sh: tree size')" "after"
eq "W1 a green run prints no red-run line" "$(w_count w1 'RAM tier')" "0"
eq "W1 the pool total is labelled as the RAM pool's, with its path" "$(grep -c -E "^gate\.sh: RAM pool total [^ ]+ at $RAM_W\$" "$WORK/out-w1")" "1"
eq "W1 and there is no unlabelled pool total" "$(w_count w1 'gate.sh: pool total')" "0"

run_gate w2 sid-w2 "${W_OK[@]}" GATE_TEST_EXIT=1; rc=$?
eq "W2 a red RAM run still exits non-zero" "$([ "$rc" -ne 0 ] && echo nonzero || echo "$rc")" "nonzero"
eq "W2 it prints one line naming the RAM tier and No space left on device" "$(w_red w2)" "1"
eq "W2 after GATE EXITS" "$(w_after w2 'No space left on device' 'GATE EXITS ->')" "after"
eq "W2 with the I/O error half" "$(grep -F 'RAM tier' "$WORK/out-w2" | grep -c -F 'I/O error')" "1"
eq "W2 and the mm_stat figures and free space" "$(grep -F 'RAM tier' "$WORK/out-w2" | grep -c -F -- '10.1G logical, 3.5G RAM of 20.0G cap, 20.0G free')" "1"
eq "W2 and the figures line is still printed" "$(grep -c -Fx -- "$W_REPORT" "$WORK/out-w2")" "1"
# Every lane in the red set counts, not only the cargo ones.
run_gate w2b sid-w2b "${W_OK[@]}" GATE_TEST_FMT_EXIT=2; rc=$?
eq "W2 a red formatter lane alone prints the line" "$(w_red w2b)" "1"
eq "W2 and exits non-zero" "$([ "$rc" -ne 0 ] && echo nonzero || echo "$rc")" "nonzero"
run_gate w2c sid-w2c "${W_OK[@]}" GATE_TEST_PY_EXIT=1; rc=$?
eq "W2 a red Python lane alone prints the line" "$(w_red w2c)" "1"
eq "W2 and exits non-zero" "$([ "$rc" -ne 0 ] && echo nonzero || echo "$rc")" "nonzero"

# A disk run prints none of it: unconfigured, and configured but not admitted.
ram_cfg; rm -rf "$POOL"
run_gate w3 sid-w3 PATH="$T_PATH" GATE_TEST_EXIT=1; rc=$?
eq "W3 a red disk run (no RAM config) names no RAM tier" "$(w_count w3 'RAM tier')" "0"
eq "W3 prints no tier line" "$(w_count w3 'tier RAM')" "0"
eq "W3 nor the No space left on device hint" "$(w_count w3 'No space left on device')" "0"
eq "W3 and exits non-zero" "$([ "$rc" -ne 0 ] && echo nonzero || echo "$rc")" "nonzero"
ram_cfg "CODESCOUT_GATE_RAM_POOL=$RAM_W"; rm -rf "$POOL"
run_gate w3b sid-w3b PATH="$T_PATH" CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-low" CODESCOUT_GATE_RAM_MMSTAT="$WORK/mmstat-w" GATE_TEST_EXIT=1; rc=$?
eq "W3 a red run that fell back to disk says the tier was skipped" "$(w_count w3b 'RAM tier skipped')" "1"
eq "W3 and prints no tier line" "$(w_count w3b 'tier RAM')" "0"
eq "W3 nor the red-run hint" "$(w_count w3b 'No space left on device')" "0"
eq "W3 and ran on disk" "$(seen_all w3b)" "$POOL/slot-0"

# W4: the Python light lane's fixture (tests/test_python_runner.py gate_fixture) replaces slot-pool.sh with
# a one-line comment and presets CARGO_TARGET_DIR, so no ram_* function exists and GATE_TIER is unset. An
# unguarded call there prints `command not found` yet leaves the exit status alone, which is why the pytest
# lane does not see it. Run gate.sh in that shape here, green and red, and read its output.
FX="$WORK/fixture-w4"; mkdir -p "$FX/scripts" "$FX/bundled"
cp "$POOLDIR/gate.sh" "$POOLDIR/session-context-v1.schema.json" "$WORK/repo/scripts/python-tests.py" "$FX/scripts/"
cp "$POOLDIR/../bundled/session_context.py" "$WORK/repo/bundled/fmt-mine.sh" "$FX/bundled/"
printf '# Fixture supplies CARGO_TARGET_DIR.\n' > "$FX/scripts/slot-pool.sh"
git -C "$FX" init -q
w4_run() { # w4_run <tag> [VAR=value ...]
    local tag="$1"; shift
    scrub_ram_env
    ( cd "$FX" && env "${SCRUB[@]}" -u GATE_TIER -u RAM_DEV -u RAM_MMSTAT -u CODESCOUT_CONTEXT_FILE \
        HOME="$WORK/home" PATH="$WORK/bin:$PATH" CARGO_TARGET_DIR="$WORK/fixture-w4-target" CODESCOUT_GATE_TMP_PREFLIGHT=off \
        GATE_TEST_TAG="$tag" GATE_TEST_WORK="$WORK" "$@" bash scripts/gate.sh --check ) > "$WORK/out-$tag" 2>&1
}
w4_run w4; rc=$?
eq "W4 the empty slot-pool fixture, green: exits 0" "$rc" "0"
eq "W4 with no 'command not found'" "$(w_count w4 'command not found')" "0"
eq "W4 and no unbound variable" "$(w_count w4 'unbound variable')" "0"
eq "W4 and no tier line" "$(w_count w4 'tier RAM')" "0"
eq "W4 the lanes ran in the preset tree" "$(seen_all w4)" "$WORK/fixture-w4-target"
w4_run w4b GATE_TEST_EXIT=1; rc=$?
eq "W4 the same fixture, red: exits non-zero" "$([ "$rc" -ne 0 ] && echo nonzero || echo "$rc")" "nonzero"
eq "W4 with no 'command not found'" "$(w_count w4b 'command not found')" "0"
eq "W4 no unbound variable" "$(w_count w4b 'unbound variable')" "0"
eq "W4 and no RAM tier line" "$(w_count w4b 'RAM tier')" "0"

# W6: an inherited GATE_TIER=ram must not turn the tier branches on. With a preset CARGO_TARGET_DIR
# lease_gate_target never runs, so nothing but gate.sh itself can clear a name the environment brought
# in; left alone, the branches read GATE_POOL, RAM_DEV and ram_tier_report, which nothing has set.
run_gate w6 sid-w6 CARGO_TARGET_DIR="$WORK/mine-w6" GATE_TIER=ram RAM_DEV=zram9; rc=$?
eq "W6 a preset CARGO_TARGET_DIR with an inherited GATE_TIER=ram: exits 0" "$rc" "0"
eq "W6 with no unbound variable" "$(w_count w6 'unbound variable')" "0"
eq "W6 and no command not found" "$(w_count w6 'command not found')" "0"
eq "W6 every lane ran, in the preset tree" "$(seen_all w6)" "$WORK/mine-w6"
eq "W6 the normal summary is printed" "$(w_count w6 'GATE EXITS -> FMT=0 CLIPPY=0 DEFAULT=0')" "1"
eq "W6 no tier line" "$(w_count w6 'tier RAM')" "0"
eq "W6 and no RAM pool total" "$(w_count w6 'RAM pool total')" "0"
run_gate w6b sid-w6b CARGO_TARGET_DIR="$WORK/mine-w6" GATE_TIER=ram RAM_DEV=zram9 GATE_TEST_EXIT=1; rc=$?
eq "W6 the same, red: exits non-zero" "$([ "$rc" -ne 0 ] && echo nonzero || echo "$rc")" "nonzero"
eq "W6 and prints no red-run RAM line" "$(w_count w6b 'RAM tier')" "0"
eq "W6 nor an unbound variable" "$(w_count w6b 'unbound variable')" "0"

# Unreadable mm_stat or df must not break the gate: the report prints what it can and returns 0.
W_FIG="$( . "$POOLDIR/slot-pool.sh"; GATE_TIER=ram; RAM_DEV=zram9; RAM_MMSTAT="$WORK/no-such-mmstat"; GATE_POOL="$WORK/no-such-pool"
          PATH="$WORK/ramstub-none:$PATH"; ram_tier_report; echo "rc=$?" )"
eq "W5 an unreadable mm_stat and pool still report, saying what is unknown" \
    "$W_FIG" "$(printf 'gate.sh: tier RAM (zram9): ? logical, ? RAM of ? cap, ? free\nrc=0')"
rm -f "$WORK/df-cap"; ram_cfg

echo "X. scripts/gate-ram-evict.sh empties idle or pressured RAM slots, and only under the slot's lock"
# Spec 6. A machine-local timer runs this when no gate does. A slot is emptied when `flock -n` takes
# its lock AND (its .codescout-lessee stamp is at least RAM_IDLE_MIN minutes old, or it has no stamp, or
# MemAvailable is under the floor). The directory goes, the lock file stays, and nothing numbered
# RAM_SLOTS or higher is touched. Case S-W's stubs and fixtures are reused; x_run scrubs every
# CODESCOUT_GATE_RAM_* variable and XDG_CONFIG_HOME, as run_gate does, so the operator's config cannot leak.
EVICT="$POOLDIR/gate-ram-evict.sh"
RAM_X="$WORK/ram-x"; POOL="$WORK/pool-x"
X_OK=(CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-high" CODESCOUT_GATE_RAM_MMSTAT="$WORK/mmstat-20g")
X_ARGV=()
# x_run <tag> [VAR=value ...] — one evictor run: stdout to out-<tag>, stderr to err-<tag>.
x_run() {
    local tag="$1"; shift
    scrub_ram_env
    ( cd "$WORK/repo" && exec env "${SCRUB[@]}" HOME="$WORK/home" PATH="$T_PATH" CODESCOUT_GATE_RAM_MEMINFO="$MEMINFO_HOST" "$@" timeout 30 bash "$EVICT" "${X_ARGV[@]}" ) \
        > "$WORK/out-$tag" 2> "$WORK/err-$tag"
}
x_fresh() { rm -rf "$RAM_X" "$POOL"; mkdir -p "$RAM_X"; }
# x_slot <n> [<touch -d age of the stamp>] — a RAM slot with a file in it and its lock file; no age, no stamp.
x_slot() {
    local d="$RAM_X/slot-$1"
    rm -rf "$d"; mkdir -p "$d"; echo data > "$d/f"; : > "$RAM_X/slot-$1.lock"
    if [ -n "${2:-}" ]; then printf '%s\n' /elsewhere > "$d/.codescout-lessee"; touch -d "$2" "$d/.codescout-lessee"; fi
}
x_lines() { grep -c . "$WORK/out-$1"; }                       # non-empty stdout lines
x_has()   { grep -c -F -- "$2" "$WORK/out-$1"; }
x_err()   { grep -c -F -- "$2" "$WORK/err-$1"; }
ram_src /dev/zram1

# X1: nothing configured, nothing said, nothing touched.
x_fresh; ram_cfg; x_slot 0 '-3 hours'
x_run x1 "${X_OK[@]}"; rc=$?
eq "X1 no config: exit 0" "$rc" "0"
eq "X1 prints nothing on stdout" "$(x_lines x1)" "0"
eq "X1 nor on stderr" "$(wc -c < "$WORK/err-x1" | tr -d ' ')" "0"
eq "X1 and the slot is untouched" "$(state "$RAM_X/slot-0")" "kept"
# The operator's own exported knob must not reach the evictor either (the hermetic harness).
export CODESCOUT_GATE_RAM_POOL="$RAM_X"
x_run x1b "${X_OK[@]}"; rc=$?
unset CODESCOUT_GATE_RAM_POOL
eq "X1 an exported CODESCOUT_GATE_RAM_POOL does not reach x_run: exit 0" "$rc" "0"
eq "X1 and the slot is still untouched" "$(state "$RAM_X/slot-0")" "kept"

# X2: a stamp 61 min old is idle; the directory goes, the lock file stays.
x_fresh; ram_cfg "CODESCOUT_GATE_RAM_POOL=$RAM_X"; x_slot 0 '-61 minutes'
x_run x2 "${X_OK[@]}"; rc=$?
eq "X2 exit 0" "$rc" "0"
eq "X2 the idle slot's directory is gone" "$(state "$RAM_X/slot-0")" "gone"
eq "X2 its lock file is still there" "$(state "$RAM_X/slot-0.lock")" "kept"
eq "X2 one stdout line" "$(x_lines x2)" "1"
eq "X2 naming the slot" "$(x_has x2 "$RAM_X/slot-0")" "1"
eq "X2 and the reason, with the age in whole minutes" "$(x_has x2 'idle for 61 min')" "1"
eq "X2 nothing on stderr" "$(wc -c < "$WORK/err-x2" | tr -d ' ')" "0"
x_run x2b "${X_OK[@]}"; rc=$?
eq "X2 a second run finds the emptied slot (lock file only) and says nothing" "$(x_lines x2b)" "0"
eq "X2 exit 0 again" "$rc" "0"

# X6 (Review Focus 5): the next lease recreates the emptied slot and builds in it.
run_gate x6 sid-x6 PATH="$T_PATH" "${X_OK[@]}"; rc=$?
eq "X6 a gate run after the eviction exits 0" "$rc" "0"
eq "X6 its lanes all see the emptied RAM slot" "$(seen_all x6)" "$RAM_X/slot-0"
eq "X6 whose directory exists again" "$([ -d "$RAM_X/slot-0" ] && echo dir || echo none)" "dir"
eq "X6 and carries the lessee stamp" "$(cat "$RAM_X/slot-0/.codescout-lessee" 2>/dev/null)" "$CHECKOUT"
x_run x6b "${X_OK[@]}"
eq "X6 the lease's stamp makes it fresh: the evictor keeps it" "$(state "$RAM_X/slot-0")" "kept"

# X3: a 10 min stamp is not idle. Boundaries use seconds: the age is (now - mtime) / 60, rounded down.
# The "under" case keeps a 10 s margin on purpose: the stamp's mtime and `date +%s` both have 1 s
# resolution, so a stamp set to -299 s turns into 300 s whenever a second boundary falls between the
# `touch` and the script's `date` (4 of 300 runs measured). The "exactly" case needs no margin: a delay
# only makes that slot more due.
x_fresh; x_slot 0 '-10 minutes'
x_run x3 "${X_OK[@]}"; rc=$?
eq "X3 a 10 min old stamp: kept" "$(state "$RAM_X/slot-0")" "kept"
eq "X3 with no output" "$(x_lines x3)" "0"
eq "X3 and exit 0" "$rc" "0"
x_slot 0 '-290 seconds'
x_run x3b "${X_OK[@]}" CODESCOUT_GATE_RAM_IDLE_MIN=5
eq "X3 just under RAM_IDLE_MIN minutes: kept" "$(state "$RAM_X/slot-0")" "kept"
x_slot 0 '-300 seconds'
x_run x3c "${X_OK[@]}" CODESCOUT_GATE_RAM_IDLE_MIN=5
eq "X3 exactly RAM_IDLE_MIN minutes: emptied (due is >=, not >)" "$(state "$RAM_X/slot-0")" "gone"
eq "X3 saying so" "$(x_has x3c 'idle for 5 min')" "1"
# The age comes from the stamp, not from the lock file: a fresh lock file must not hide an old stamp.
x_slot 0 '-3 hours'; touch "$RAM_X/slot-0.lock"
x_run x3d "${X_OK[@]}"
eq "X3 a fresh lock file does not make an old stamp young" "$(state "$RAM_X/slot-0")" "gone"
x_slot 0 '-1 minute'; touch -d '-3 hours' "$RAM_X/slot-0.lock"
x_run x3e "${X_OK[@]}"
eq "X3 nor an old lock file make a fresh stamp old" "$(state "$RAM_X/slot-0")" "kept"

# X4: a held slot is never emptied, whatever its stamp or the memory says.
x_fresh; x_slot 0 '-2 hours'
if hold_lock x4 "$RAM_X/slot-0.lock"; then
    x_run x4 "${X_OK[@]}"; rc=$?
    eq "X4 a held slot with a 2 h old stamp: kept" "$(state "$RAM_X/slot-0")" "kept"
    eq "X4 its file is intact" "$(cat "$RAM_X/slot-0/f" 2>/dev/null)" "data"
    eq "X4 with no output" "$(x_lines x4)" "0"
    eq "X4 and nothing on stderr: a held slot is the normal case, not a failure" "$(wc -c < "$WORK/err-x4" | tr -d ' ')" "0"
    eq "X4 and exit 0" "$rc" "0"
    x_run x4b CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-low" CODESCOUT_GATE_RAM_MMSTAT="$WORK/mmstat-20g"
    eq "X4 held under memory pressure: kept" "$(state "$RAM_X/slot-0")" "kept"
    rm -f "$RAM_X/slot-0/.codescout-lessee"
    x_run x4c "${X_OK[@]}"
    eq "X4 held with no stamp: kept" "$(state "$RAM_X/slot-0")" "kept"
    t_release x4 "$RAM_X/slot-0.lock"
    x_run x4d "${X_OK[@]}"
    eq "X4 released, the same slot (no stamp) is emptied" "$(state "$RAM_X/slot-0")" "gone"
else
    no "X4 the lock was held" "hold_lock failed"
fi

# X5: memory pressure empties an idle slot that is not old.
x_fresh; x_slot 0 '-10 minutes'
x_run x5 CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-low" CODESCOUT_GATE_RAM_MMSTAT="$WORK/mmstat-20g"; rc=$?
eq "X5 a 10 min stamp with MemAvailable under the floor: emptied" "$(state "$RAM_X/slot-0")" "gone"
eq "X5 saying memory pressure" "$(x_has x5 'memory pressure')" "1"
eq "X5 naming the slot" "$(x_has x5 "$RAM_X/slot-0")" "1"
eq "X5 and exit 0" "$rc" "0"
x_slot 0 '-10 minutes'
x_run x5b CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-edge" CODESCOUT_GATE_RAM_MMSTAT="$WORK/mmstat-20g"
eq "X5 MemAvailable exactly at the floor is not pressure: kept" "$(state "$RAM_X/slot-0")" "kept"
x_run x5c CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-edge-1" CODESCOUT_GATE_RAM_MMSTAT="$WORK/mmstat-20g"
eq "X5 one kB under it is pressure (the floor is in whole MiB, rounded down)" "$(state "$RAM_X/slot-0")" "gone"
x_slot 0 '-10 minutes'
x_run x5d CODESCOUT_GATE_RAM_MEMINFO="$WORK/no-such-meminfo" CODESCOUT_GATE_RAM_MMSTAT="$WORK/mmstat-20g"; rc=$?
eq "X5 an unreadable MemAvailable is not pressure: kept" "$(state "$RAM_X/slot-0")" "kept"
eq "X5 but it is said on stderr" "$(x_err x5d 'MemAvailable')" "1"
eq "X5 and the exit status is 0" "$rc" "0"
x_slot 0 '-10 minutes'
x_run x5e "${X_OK[@]}" CODESCOUT_GATE_RAM_MEM_FLOOR_MB=99999999
eq "X5 the floor is the configured one, not the default" "$(state "$RAM_X/slot-0")" "gone"

# A slot with no stamp counts as due.
x_fresh; x_slot 0; x_slot 1 '-1 minute'
x_run x7 "${X_OK[@]}"; rc=$?
eq "X7 a slot with no stamp is emptied" "$(state "$RAM_X/slot-0")" "gone"
eq "X7 saying so" "$(x_has x7 'no stamp')" "1"
eq "X7 while its fresh neighbour is kept" "$(state "$RAM_X/slot-1")" "kept"
eq "X7 one line only" "$(x_lines x7)" "1"

# Only slots 0 ... RAM_SLOTS-1 are the evictor's.
x_fresh; x_slot 0 '-3 hours'; x_slot 1 '-3 hours'; x_slot 2 '-3 hours'; x_slot 5
x_run x8 "${X_OK[@]}" CODESCOUT_GATE_RAM_SLOTS=1
eq "X8 RAM_SLOTS=1: slot-0 is emptied" "$(state "$RAM_X/slot-0")" "gone"
eq "X8 slot-1 (= RAM_SLOTS) survives although old" "$(state "$RAM_X/slot-1")" "kept"
eq "X8 so does slot-2" "$(state "$RAM_X/slot-2")" "kept"
eq "X8 and a stampless slot-5" "$(state "$RAM_X/slot-5")" "kept"
x_run x8b "${X_OK[@]}"
eq "X8 the default is two slots: slot-1 goes" "$(state "$RAM_X/slot-1")" "gone"
eq "X8 and slot-2 still stays" "$(state "$RAM_X/slot-2")" "kept"
x_slot 0 '-3 hours'
x_run x8c "${X_OK[@]}" CODESCOUT_GATE_RAM_SLOTS=0; rc=$?
eq "X8 RAM_SLOTS=0: nothing to do, exit 0" "$rc" "0"
eq "X8 nothing is emptied" "$(state "$RAM_X/slot-0")" "kept"
eq "X8 nothing is said" "$(x_lines x8c)" "0"

# A lock file is never created, and a slot without one cannot be proven idle.
x_fresh; x_slot 0 '-3 hours'; rm -f "$RAM_X/slot-0.lock"
x_run x9 "${X_OK[@]}"; rc=$?
eq "X9 a slot with no lock file is kept" "$(state "$RAM_X/slot-0")" "kept"
eq "X9 and no lock file is created for it" "$(state "$RAM_X/slot-0.lock")" "gone"
eq "X9 nor for the slot that has no directory" "$(state "$RAM_X/slot-1.lock")" "gone"
eq "X9 exit 0 and silence" "$rc$(x_lines x9)" "00"

# A slot directory that is a symlink is not followed.
x_fresh; x_slot 0 '-3 hours'; x_slot 1 '-3 hours'
rm -rf "$WORK/x-target"; mkdir -p "$WORK/x-target"; echo data > "$WORK/x-target/f"
printf '%s\n' /elsewhere > "$WORK/x-target/.codescout-lessee"; touch -d '-3 hours' "$WORK/x-target/.codescout-lessee"
rm -rf "$RAM_X/slot-0"; ln -s "$WORK/x-target" "$RAM_X/slot-0"
x_run x10 "${X_OK[@]}"; rc=$?
eq "X10 a symlinked slot directory is left in place" "$([ -L "$RAM_X/slot-0" ] && echo link || echo gone)" "link"
eq "X10 and its target keeps its contents" "$(cat "$WORK/x-target/f" 2>/dev/null)" "data"
eq "X10 while the real neighbour is emptied" "$(state "$RAM_X/slot-1")" "gone"
eq "X10 and only that one is reported" "$(x_lines x10)" "1"
eq "X10 exit 0" "$rc" "0"

# An invalid config, or a pool that is not a capped zram, is exit 2 on stderr and removes nothing.
x_fresh; x_slot 0 '-3 hours'
ram_cfg "CODESCOUT_GATE_RAM_POOL=$RAM_X" "CODESCOUT_GATE_RAM_SLOTS=two"
x_run x11 "${X_OK[@]}"; rc=$?
eq "X11 an invalid config: exit 2" "$rc" "2"
eq "X11 the message is on stderr and names the knob" "$(x_err x11 'CODESCOUT_GATE_RAM_SLOTS')" "1"
eq "X11 the message already carries the script name once" "$(x_err x11 'gate-ram-evict.sh: RAM tier skipped')" "1"
eq "X11 nothing on stdout" "$(x_lines x11)" "0"
eq "X11 and nothing is removed" "$(state "$RAM_X/slot-0")" "kept"
ram_cfg "CODESCOUT_GATE_RAM_POOL=relative/path"
x_run x11b "${X_OK[@]}"; rc=$?
eq "X11 a relative pool path: exit 2" "$rc" "2"
ram_cfg "CODESCOUT_GATE_RAM_POOL=$RAM_X"
ram_src /dev/nvme0n1p2
x_run x12 "${X_OK[@]}"; rc=$?
eq "X12 a pool that is not a zram mount: exit 2" "$rc" "2"
eq "X12 saying so on stderr" "$(x_err x12 'not a zram mount')" "1"
eq "X12 and nothing on a disk-backed path is removed" "$(state "$RAM_X/slot-0")" "kept"
ram_src /dev/zram1
x_run x12b CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-high" CODESCOUT_GATE_RAM_MMSTAT="$WORK/mmstat-uncapped"; rc=$?
eq "X12 a zram with no RAM cap: exit 2" "$rc" "2"
eq "X12 saying so on stderr" "$(x_err x12b 'no RAM cap')" "1"
eq "X12 and nothing is removed" "$(state "$RAM_X/slot-0")" "kept"
# Low memory is a reason to evict, not to stop: the evictor never calls the admission floor check.
x_run x12c CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-low" CODESCOUT_GATE_RAM_MMSTAT="$WORK/mmstat-20g"; rc=$?
eq "X12 MemAvailable under the floor is not a refusal: exit 0" "$rc" "0"
eq "X12 and the slot is emptied" "$(state "$RAM_X/slot-0")" "gone"

# The script takes no arguments; one that looks like a switch must not be read as consent to anything.
x_fresh; x_slot 0 '-3 hours'
X_ARGV=(--dry-run)
x_run x13 "${X_OK[@]}"; rc=$?
X_ARGV=()
eq "X13 an argument is a usage error: exit 2" "$rc" "2"
eq "X13 with a usage line on stderr" "$(x_err x13 'usage')" "1"
eq "X13 and nothing is removed" "$(state "$RAM_X/slot-0")" "kept"

# SLOTS is bounded at 64 by the shared loader: the evictor walks the slot numbers one `[ -e ]` at a
# time, so 12 digits would be a hang. x_run runs under `timeout 30`, so a hang shows as 124.
x_fresh; x_slot 0 '-3 hours'; ram_cfg "CODESCOUT_GATE_RAM_POOL=$RAM_X"
x_run x15 "${X_OK[@]}" CODESCOUT_GATE_RAM_SLOTS=99999999999; rc=$?
eq "X15 SLOTS=99999999999 is refused: exit 2 (124 would be a hang)" "$rc" "2"
eq "X15 the message on stderr names the knob and the range" "$(x_err x15 "CODESCOUT_GATE_RAM_SLOTS must be 0 to 64, got '99999999999'")" "1"
eq "X15 nothing on stdout" "$(x_lines x15)" "0"
eq "X15 and nothing is removed" "$(state "$RAM_X/slot-0")" "kept"
x_run x15b "${X_OK[@]}" CODESCOUT_GATE_RAM_SLOTS=65; rc=$?
eq "X15 65 slots is refused too" "$rc" "2"
x_run x15c "${X_OK[@]}" CODESCOUT_GATE_RAM_SLOTS=64; rc=$?
eq "X15 64 slots is accepted: exit 0" "$rc" "0"
eq "X15 and the idle slot is emptied" "$(state "$RAM_X/slot-0")" "gone"

# A flock that fails with a status other than 1 (1 is "held") proves nothing about the slot. It must be
# said on stderr, once per slot it hid, or a broken flock looks like a machine with nothing to empty.
mkdir -p "$WORK/flock3"; printf '#!/usr/bin/env bash\nexit 3\n' > "$WORK/flock3/flock"; chmod +x "$WORK/flock3/flock"
x_fresh; x_slot 0 '-3 hours'; x_slot 1 '-3 hours'
x_run x16 "${X_OK[@]}" PATH="$WORK/flock3:$T_PATH"; rc=$?
eq "X16 a flock failing with exit 3 is reported on stderr, naming the status" "$(x_err x16 'flock failed with exit 3')" "2"
eq "X16 once for each of the two slots it hid" "$(x_err x16 "$RAM_X/slot-")" "2"
eq "X16 neither slot is emptied" "$(state "$RAM_X/slot-0")$(state "$RAM_X/slot-1")" "keptkept"
eq "X16 and nothing is said on stdout" "$(x_lines x16)" "0"

# A removal that fails is reported, not announced as done (a directory that cannot be emptied).
if [ "$(id -u)" != 0 ]; then
    x_fresh; x_slot 0 '-3 hours'; mkdir -p "$RAM_X/slot-0/ro"; echo x > "$RAM_X/slot-0/ro/f"; chmod 555 "$RAM_X/slot-0/ro"
    x_run x14 "${X_OK[@]}"; rc=$?
    chmod 755 "$RAM_X/slot-0/ro"
    eq "X14 a removal that fails exits 1" "$rc" "1"
    eq "X14 does not claim the slot was emptied" "$(x_has x14 'emptied')" "0"
    eq "X14 and says on stderr which slot" "$(x_err x14 "could not empty $RAM_X/slot-0")" "1"
fi
ram_cfg; rm -rf "$RAM_X" "$POOL" "$WORK/x-target"

echo "Y. the pool log: the watcher beside a lease never holds the lease's lock, and every lease leaves a lease line and an end line (bug 1a6ad4aa9d098477)"
# The watcher starts beside the lease and takes tens of milliseconds to start. A copy of the lock fd that it
# inherited and had not yet closed would show the slot as held after a short command had ended: the next lease
# would take another slot, and a named one would refuse. Twenty short leases in a row make that visible.
# The log of every other case is the file exported at the top of this suite; Y gives its own, so its line counts are its own.
POOL="$WORK/pool-y"; YLOG="$WORK/pool-y.log"; busy=0
for i in $(seq 1 20); do
    run_with y$i CODESCOUT_GATE_POOL_LOG="$YLOG" bash "$WITH" true
    ( exec {yfd}>"$POOL/slot-0.lock" && flock -n "$yfd" ) || busy=$((busy + 1))
done
eq "Y1 the slot lock is free the moment the command has ended, 20 times of 20" "$busy" "0"
for _ in $(seq 1 100); do [ "$(grep -c 'event=end' "$YLOG" 2>/dev/null)" -ge 20 ] && break; sleep 0.1; done
eq "Y2 every lease left a lease line" "$(grep -c 'event=lease' "$YLOG" 2>/dev/null)" "20"
eq "Y3 and an end line, so no watcher outlived its leader" "$(grep -c 'event=end' "$YLOG" 2>/dev/null)" "20"
eq "Y4 the lease line names who leased and from which tier" "$(grep 'event=lease' "$YLOG" 2>/dev/null | head -1 | grep -c 'who=with-slot.sh tier=disk' )" "1"
rm -rf "$POOL" "$YLOG"

echo "Z. the pool log: a finished gate run leaves one result line, with its lane exits, its seconds and the kind of checkout (the count behind the worktree rule of 2026-11-21)"
# gate.sh printed GATE EXITS and GATE SECONDS to stdout only, so a red that scrolled away left no record, and the
# rule "a linked worktree gates once, at integration" had no count of how often that gate is red. The result line
# is best effort like every pool-log line: it prints nothing, and W4's fixture (a slot-pool.sh that defines no
# gate_pool_event) must still reach the end of the gate with no error, which W4 already pins. Z15-Z20 run a LINKED
# worktree with a fake gate_pool_event that records its arguments, so the call is read as gate.sh makes it.
ram_cfg; POOL="$WORK/pool-z"; ZLOG="$WORK/pool-z.log"; rm -rf "$POOL" "$ZLOG"
z_n()     { grep -c -F 'event=result who=gate.sh' "$ZLOG" 2>/dev/null; }
z_line()  { grep -F 'event=result who=gate.sh' "$ZLOG" 2>/dev/null | sed -n "${1}p"; }
z_field() { printf '%s\n' "$1" | tr ' ' '\n' | sed -n "s/^$2=//p" | head -1; }
z_exits() { for k in python fmt clippy default; do z_field "$1" "exit_$k"; done | tr '\n' ' '; }
run_gate z1 sid-z1 CODESCOUT_GATE_POOL_LOG="$ZLOG"; rc=$?
eq "Z1 a green run exits 0" "$rc" "0"
eq "Z2 and leaves exactly one result line" "$(z_n)" "1"
zl="$(z_line 1)"
eq "Z3 whose four lane exits are all 0" "$(z_exits "$zl")" "0 0 0 0 "
eq "Z3b and it writes no lean field" "$(printf '%s' "$zl" | grep -c -E 'exit_lean|seconds_lean')" "0"
eq "Z4 its pid is the gate's own, which pairs it with the lease and end lines" "$(z_field "$zl" pid)" "$(cat "$WORK/gatepid-z1")"
eq "Z5 a plain checkout is kind=main" "$(z_field "$zl" kind)" "main"
eq "Z6 its checkout is the toplevel the gate ran in" "$(z_field "$zl" checkout)" "$(git -C "$WORK/repo" rev-parse --show-toplevel)"
eq "Z7 head is HEAD of that checkout, or none when it has no commit" "$(z_field "$zl" head)" "$(git -C "$WORK/repo" rev-parse --verify -q HEAD 2>/dev/null || echo none)"
eq "Z8 the total seconds are a whole number" "$(z_field "$zl" seconds_total | grep -c -E '^[0-9]+$')" "1"
eq "Z9 and each lane has its seconds" "$(for k in python fmt clippy default; do z_field "$zl" "seconds_$k"; done | grep -c -E '^[0-9]+$')" "4"
eq "Z10 the line is not printed on the gate's own output" "$(grep -c -F 'event=result' "$WORK/out-z1")" "0"
eq "Z10b a disk lease is recorded as tier=disk" "$(z_field "$zl" tier)" "disk"
run_gate z2 sid-z2 CODESCOUT_GATE_POOL_LOG="$ZLOG" GATE_TEST_EXIT=1; rc=$?
eq "Z11 a red run still exits non-zero" "$([ "$rc" -ne 0 ] && echo nonzero || echo "$rc")" "nonzero"
eq "Z12 and its line names the red cargo lanes and the green others" "$(z_exits "$(z_line 2)")" "0 0 1 1 "
run_gate z3 sid-z3 CODESCOUT_GATE_POOL_LOG="$ZLOG" GATE_TEST_PY_EXIT=1; rc=$?
eq "Z13 a red Python lane alone is exit_python=1 and no other lane" "$(z_exits "$(z_line 3)")" "1 0 0 0 "
run_gate z3b sid-z3b CODESCOUT_GATE_POOL_LOG="$ZLOG" GATE_TEST_FMT_EXIT=2; rc=$?
eq "Z13b a formatter that could not run is exit_fmt=2 with its state named" "$(z_exits "$(z_line 4)")$(z_field "$(z_line 4)" fmt_state)" "0 2 0 0 tool-error"
rm -f "$ZLOG"
run_gate z4 sid-z4 CODESCOUT_GATE_POOL_LOG=off; rc=$?
# No assertion on a missing file: the watchers of the runs above append their `end` lines to $ZLOG after the
# gate has exited, so the file may come back. `off` is pinned where it is decided (gate_pool_event, append).
eq "Z14 with the log off the run exits 0 with no command-not-found and no traceback" \
    "$rc$(grep -c -E 'command not found|Traceback' "$WORK/out-z4")" "00"
# The reader reads the line the real gate wrote: a rename on one side fails here.
rm -f "$ZLOG"
run_gate z1r sid-z1r CODESCOUT_GATE_POOL_LOG="$ZLOG" >/dev/null 2>&1
run_gate z2r sid-z2r CODESCOUT_GATE_POOL_LOG="$ZLOG" GATE_TEST_EXIT=1 >/dev/null 2>&1
eq "Z14b gate_runs.py reads both real lines: two runs, one red, the red lanes named" \
    "$(python3 -I "$POOLDIR/gate_runs.py" --log "$ZLOG" --json | python3 -I -c 'import json,sys; o=json.load(sys.stdin); print(o["summary"]["runs"], o["summary"]["red"], ",".join(o["runs"][1]["red_lanes"]))')" \
    "2 1 clippy,default"
# A linked worktree, with a fake gate_pool_event that records what gate.sh passes it.
ZR="$WORK/z-main"; ZW="$WORK/z-linked"; ZE="$WORK/z-events"; rm -rf "$ZR" "$ZW" "$ZE"
git init -q "$ZR"
git -C "$ZR" -c user.name=t -c user.email=t@t commit -q --allow-empty -m base
git -C "$ZR" branch experiments
git -C "$ZR" worktree add -q "$ZW" -b z-branch
mkdir -p "$ZW/scripts" "$ZW/bundled"
cp "$POOLDIR/gate.sh" "$POOLDIR/session-context-v1.schema.json" "$WORK/repo/scripts/python-tests.py" "$ZW/scripts/"
cp "$POOLDIR/../bundled/session_context.py" "$WORK/repo/bundled/fmt-mine.sh" "$ZW/bundled/"
printf 'gate_pool_event() { printf "%%s\\n" "$*" >> "%s"; }\n' "$ZE" > "$ZW/scripts/slot-pool.sh"
scrub_ram_env
( cd "$ZW" && env "${SCRUB[@]}" -u GATE_TIER -u RAM_DEV -u RAM_MMSTAT -u CODESCOUT_CONTEXT_FILE \
    HOME="$WORK/home" PATH="$WORK/bin:$PATH" CARGO_TARGET_DIR="$WORK/z-target" CODESCOUT_GATE_TMP_PREFLIGHT=off \
    GATE_TEST_TAG=z5 GATE_TEST_WORK="$WORK" bash scripts/gate.sh --check ) > "$WORK/out-z5" 2>&1; rc=$?
eq "Z15 the linked fixture with a fake gate_pool_event exits 0" "$rc" "0"
zf="$(grep -m1 '^result ' "$ZE")"
eq "Z16 gate.sh calls it with the event name result and who=gate.sh first" "$(printf '%s' "$zf" | cut -d' ' -f1-2)" "result who=gate.sh"
eq "Z17 a linked worktree is kind=linked" "$(z_field "$zf" kind)" "linked"
eq "Z18 its head is that worktree's commit" "$(z_field "$zf" head)" "$(git -C "$ZW" rev-parse HEAD)"
eq "Z19 its checkout is the worktree, not the main checkout" "$(z_field "$zf" checkout)" "$(git -C "$ZW" rev-parse --show-toplevel)"
eq "Z20 with no lease the tier is none, and the changed tracked files are a whole number" \
    "$(z_field "$zf" tier) $(z_field "$zf" dirty_tracked | grep -c -E '^[0-9]+$')" "none 1"
eq "Z20b and the run is a --check run" "$(z_field "$zf" check_only)" "1"
# The position against `experiments`, read before the lanes ran: the signal that tells the integration gate (rebased on the
# tip, commits ahead) from a run before the rebase. z-branch starts level with `experiments`.
z_pos() { z_field "$1" base; z_field "$1" behind; z_field "$1" ahead; }
z_at()  { grep '^result ' "$ZE" | sed -n "${1}p"; }
ZD="$ZW"
z_linked_gate() {
    ( cd "$ZD" && env "${SCRUB[@]}" -u GATE_TIER -u RAM_DEV -u RAM_MMSTAT -u CODESCOUT_CONTEXT_FILE \
        HOME="$WORK/home" PATH="$WORK/bin:$PATH" CARGO_TARGET_DIR="$WORK/z-target" CODESCOUT_GATE_TMP_PREFLIGHT=off \
        GATE_TEST_TAG="$1" GATE_TEST_WORK="$WORK" CODESCOUT_GATE_BRANCH="${2:-}" bash scripts/gate.sh --check ) > "$WORK/out-$1" 2>&1
}
eq "Z21 a branch level with experiments is behind 0 ahead 0" "$(z_pos "$zf" | tr '\n' ' ')" "experiments 0 0 "
git -C "$ZW" -c user.name=t -c user.email=t@t commit -q --allow-empty -m own
# The full gate runs once per release, on `experiments`: a branch run is refused before any lane, and names both ways out.
z_linked_gate zr1; rc=$?
eq "Z21b a linked worktree with a commit of its own is refused with exit 2, and no result line" "$rc$(grep -c '^result ' "$ZE")" "21"
eq "Z21c no lane started" "$(state "$WORK/seen-zr1")" "gone"
eq "Z21d the refusal names the targeted tests and the variable" \
    "$(grep -c -E 'scripts/with-slot.sh cargo test <filter>.*CODESCOUT_GATE_BRANCH=1 ./scripts/gate.sh' "$WORK/out-zr1")" "1"
z_linked_gate z6 1; rc=$?
eq "Z22 a commit of its own makes it ahead 1, behind 0: the integration position" "$rc$(z_pos "$(z_at 2)" | tr '\n' ' ')" "0experiments 0 1 "
git -C "$ZR" -c user.name=t -c user.email=t@t update-ref refs/heads/experiments \
    "$(git -C "$ZR" -c user.name=t -c user.email=t@t commit-tree -m tip -p experiments 'experiments^{tree}')"
z_linked_gate z7 1; rc=$?
eq "Z23 a commit that experiments gained makes it behind 1, ahead 1: a run before the rebase" "$rc$(z_pos "$(z_at 3)" | tr '\n' ' ')" "0experiments 1 1 "
# Level and behind with a clean tree is a release gate pinned to a commit: it runs. A changed tracked file is refused.
git -C "$ZW" reset -q --hard "$(git -C "$ZR" rev-parse 'experiments^')"
z_linked_gate zr2; rc=$?
eq "Z23b a clean worktree with no commit outside experiments runs, also behind the tip" "$rc$(z_pos "$(z_at 4)" | tr '\n' ' ')" "0experiments 1 0 "
git -C "$ZW" add scripts/python-tests.py
z_linked_gate zr3; rc=$?
eq "Z23c the same worktree with a changed tracked file is refused" "$rc$(grep -c '^result ' "$ZE")" "24"
# The rule is for linked worktrees: the main checkout gates with work of its own.
git -C "$ZR" -c user.name=t -c user.email=t@t commit -q --allow-empty -m main-work
cp -r "$ZW/scripts" "$ZW/bundled" "$ZR/"
ZD="$ZR"; z_linked_gate zr4; rc=$?; ZD="$ZW"
eq "Z23d the main checkout with a commit outside experiments runs" "$rc$(z_field "$(z_at 5)" kind)$(z_field "$(z_at 5)" ahead)" "0main1"
git -C "$ZR" branch -q -D experiments
z_linked_gate z8; rc=$?
eq "Z24 with no experiments branch both are none, so the reader cannot call it an integration" "$rc$(z_pos "$(z_at 6)" | tr '\n' ' ')" "0experiments none none "
rm -rf "$POOL" "$ZLOG" "$ZR" "$ZW" "$ZE" "$WORK/z-target"

echo "AA. a kept RAM slot over the ceiling is emptied before it is admitted, so one slot cannot grow until the pool is full (bug 1a6ad4aa9d098477)"
# The pool log of 2026-11-21 and 22: a warm slot grows 8 to 11 GB in one run after a source change, because cargo keeps the
# old test executables, and slot-0 stood at 30 GB when the 44 GB pool filled (0 MB free, ENOSPC). The fixtures are case U's:
# a slot of N fills reads 2N+1 MiB.
RAM_U="$WORK/ram-u"; POOL="$WORK/pool-u"
U_KNOBS=(CODESCOUT_GATE_RAM_COLD_MB=8 CODESCOUT_GATE_RAM_GROWTH_MB=2)
ram_src /dev/zram1
ram_cfg "CODESCOUT_GATE_RAM_POOL=$RAM_U"
# 10 fills read 21 MiB, over a ceiling of 10: the lease empties the slot and the run builds cold in that same slot.
u_fresh; u_slot 0 10
u_run aa1 CODESCOUT_GATE_RAM_CEILING_MB=10
eq "AA1 an unnamed lease over the ceiling still runs in the RAM slot" "$(s_target aa1)" "$RAM_U/slot-0"
eq "AA1 its contents are gone" "$(state "$RAM_U/slot-0/f10")" "gone"
eq "AA1 the message names the size, the ceiling and the knob" \
    "$(grep -c 'is [0-9]*M, over the 10M ceiling (CODESCOUT_GATE_RAM_CEILING_MB)' "$WORK/out-aa1")" "1"
eq "AA1 the lease is whole afterwards: the slot carries the lessee stamp" "$(cat "$RAM_U/slot-0/.codescout-lessee" 2>/dev/null)" "$CHECKOUT"
# 3 fills read 7 MiB, under the ceiling: nothing is emptied and nothing is said.
u_fresh; u_slot 0 3
u_run aa2 CODESCOUT_GATE_RAM_CEILING_MB=10
eq "AA2 a slot under the ceiling keeps its contents" "$(state "$RAM_U/slot-0/f3")" "kept"
eq "AA2 and the run says nothing about a ceiling" "$(grep -c 'ceiling' "$WORK/out-aa2")" "0"
# A value that is not a whole number stops the tier by name, like every other key.
u_fresh
u_run aa3 CODESCOUT_GATE_RAM_CEILING_MB=lots
eq "AA3 a bad ceiling sends the run to the disk pool" "$(s_target aa3)" "$POOL/slot-0"
eq "AA3 and one line names the key" "$(grep -c 'CODESCOUT_GATE_RAM_CEILING_MB' "$WORK/out-aa3")" "1"
# A named slot is the operator's explicit choice, often to inspect or repair that very tree: never emptied.
u_fresh; u_slot 0 10
t_run aa4 "${U_KNOBS[@]}" CODESCOUT_GATE_RAM_CEILING_MB=10 bash "$WITH" --slot ram-0 sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-aa4"
eq "AA4 --slot ram-0 leases that slot" "$(s_target aa4)" "$RAM_U/slot-0"
eq "AA4 and keeps its contents although it is over the ceiling" "$(state "$RAM_U/slot-0/f10")" "kept"
# A machine with no ceiling in its config still gets one: 20480 MiB is the full tree (11.3 GB measured) plus one
# generation of test executables (8 to 9.4 GB), so a third generation cannot pile up.
eq "AA5 the default ceiling is 20480 MiB" \
    "$( (unset XDG_CONFIG_HOME; HOME="$WORK/home"; . "$POOLDIR/slot-pool.sh"; CODESCOUT_GATE_RAM_POOL=/x ram_tier_load_config t >/dev/null 2>&1; echo "${RAM_CEILING_MB:-unset}") )" "20480"
u_fresh

echo "AB. a red test lane names what failed, next to GATE EXITS (the wake says only 'exited N', and a tail of the run holds only the summary)"
# The wake hook reports the exit code and tells the reader to `tail -50` the job. The failing test names
# are in the nextest and doctest output, far above the last 50 lines, and gate.sh read none of it. It now
# keeps each test lane's output and prints a GATE FAILURES block before GATE SECONDS, so the names sit
# inside that tail. The stub prints the lines a red nextest, a build error and a red doctest print.
rm -rf "$POOL"
# The shape nextest printed in the gate run of 2026-11-23: a time in brackets, then a progress counter in
# parentheses, which differs between the two lines a failing test gets (the counter is not part of the name).
AB_NEXTEST='        FAIL [   0.120s] (  851/13007) codescout::lib tools::foo::tests::lean_one\n        FAIL [   0.200s] ( 13007/13007) codescout::lib tools::foo::tests::lean_one\n        TIMEOUT [  60.001s] (  900/13007) codescout::lib tools::bar::tests::slow\nerror[E0432]: unresolved import `x`\nerror: could not compile `codescout` (lib test) due to 1 previous error'
AB_DOC='test src/lib.rs - widget::make (line 12) ... FAILED\ntest src/lib.rs - widget::ok (line 30) ... ok'
run_gate ab1 sid-ab1 GATE_TEST_EXIT=101 GATE_TEST_NEXTEST_DEFAULT_OUT="$AB_NEXTEST" GATE_TEST_DOC_OUT="$AB_DOC"; rc=$?
eq "AB1 a red run still exits non-zero" "$([ "$rc" -ne 0 ] && echo nonzero || echo "$rc")" "nonzero"
eq "AB1 one GATE FAILURES block is printed" "$(grep -c '^GATE FAILURES' "$WORK/out-ab1")" "1"
eq "AB1 it comes before GATE EXITS" "$(awk '/^GATE FAILURES/{a=NR} /^GATE EXITS/{b=NR} END{print (a>0 && a<b) ? "before" : "after"}' "$WORK/out-ab1")" "before"
eq "AB1 it names the failing test once, with no timing" "$(grep -c -x 'default: FAIL codescout::lib tools::foo::tests::lean_one' "$WORK/out-ab1")" "1"
eq "AB1 it names a test that timed out" "$(grep -c -x 'default: TIMEOUT codescout::lib tools::bar::tests::slow' "$WORK/out-ab1")" "1"
eq "AB1 it names the build error" "$(grep -c -F 'default: error[E0432]: unresolved import `x`' "$WORK/out-ab1")" "1"
eq "AB1 it names the failing doctest" "$(grep -c -F 'default-doc: test src/lib.rs - widget::make (line 12) ... FAILED' "$WORK/out-ab1")" "1"
eq "AB1 the last 50 lines of the run hold the block" "$(tail -50 "$WORK/out-ab1" | grep -c '^GATE FAILURES')" "1"
# A red lane with no line to name: say so, so a reader does not take silence for green.
run_gate ab2 sid-ab2 GATE_TEST_EXIT=101; rc=$?
eq "AB2 a red lane with no recognisable line says so" "$(grep -c -F 'default: red (exit 101), no FAIL or error line found in its output' "$WORK/out-ab2")" "1"
# A green run prints no block, whatever the lane printed.
run_gate ab3 sid-ab3 GATE_TEST_NEXTEST_DEFAULT_OUT="$AB_NEXTEST"; rc=$?
eq "AB3 a green run prints no GATE FAILURES block" "$(grep -c '^GATE FAILURES' "$WORK/out-ab3")" "0"
eq "AB3 and exits 0" "$rc" "0"
# The names also reach the pool log, so scripts/gate_runs.py can say why a run was red, not only that it was.
ABLOG="$WORK/pool-ab.log"; rm -f "$ABLOG"
run_gate ab5 sid-ab5 CODESCOUT_GATE_POOL_LOG="$ABLOG" GATE_TEST_EXIT=101 GATE_TEST_NEXTEST_DEFAULT_OUT="$AB_NEXTEST"; rc=$?
eq "AB5 the result line of a red run carries the failing test names" "$(grep -F 'event=result who=gate.sh' "$ABLOG" | grep -c -F 'default: FAIL codescout::lib tools::foo::tests::lean_one')" "1"
eq "AB5 and the build error" "$(grep -F 'event=result who=gate.sh' "$ABLOG" | grep -c -F 'default: error[E0432]')" "1"
run_gate ab6 sid-ab6 CODESCOUT_GATE_POOL_LOG="$ABLOG.green"; rc=$?
eq "AB6 a green run writes an empty failed field" "$(grep -F 'event=result who=gate.sh' "$ABLOG.green" | grep -c -F 'failed=""')" "1"
# The lane's exit code must survive the pipe that keeps its output.
eq "AB4 GATE EXITS keeps the lane codes" "$(grep -c -F 'GATE EXITS -> FMT=0 CLIPPY=101 DEFAULT=101' "$WORK/out-ab1")" "1"
rm -rf "$POOL"

echo "AC. a disk lease is admitted against a pool budget: sizes plus what the cold leases still have to grow"
# Bug 2026-11-25-disk-gate-leases-lack-a-shared-space-budget-and-cleanup. Four disk slots were held at once
# and grew 26 to 99 GiB in 34 minutes, because the disk branch of lease_gate_target looked at no space and
# at no other lease. The rule, in MiB: committed = the size of every slot in the pool + for each HELD slot,
# the one being leased included, max(0, COLD - its size), the growth a cold build still owes. A lease is
# admitted when committed <= CODESCOUT_GATE_DISK_BUDGET_MB (default 131072) and COLD is
# CODESCOUT_GATE_DISK_COLD_MB (default 16384, case AJ). When it does not fit, the run empties FREE slots other than
# its own, even fresh ones below KEEP, and measures again. If it still does not fit it exits 2, prints the
# figures and the setting, runs no command and keeps no lock. A held slot is never touched. A NAMED slot
# (--slot N) is never refused. BUDGET=0 turns the rule off; a value that is not a whole number exits 2.
# Fixtures are 2 MiB files, so a slot of N fills measures about 2N+1 MiB (`du -sm` rounds up).
ac_slot() { # ac_slot <dir> [fills]
    local i; mkdir -p "$1"; : > "$1.lock"
    for i in $(seq 1 "${2:-0}"); do fill "$1/f$i"; done
}
ac_mb()  { du -sm "$1" 2>/dev/null | cut -f1; }
ac_run() { # ac_run <tag> [VAR=value ...] — one anonymous lease; budget 20 MiB, a cold lease owes 8 MiB
    local tag="$1"; shift
    rm -f "$WORK/tdir-$tag"
    # POOL_MAX=0 and KEEP=3: these cases pin the BUDGET with two held slots and with three free ones, which the
    # defaults of case AI (a bound of 2, and KEEP 2 removing a free slot-2 first) would change before the budget looks.
    run_with "$tag" CODESCOUT_GATE_DISK_BUDGET_MB=20 CODESCOUT_GATE_DISK_COLD_MB=8 CODESCOUT_GATE_POOL_MAX=0 CODESCOUT_GATE_POOL_KEEP=3 "$@" bash "$WITH" \
        sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-$tag"
}
ac_ran() { [ -s "$WORK/tdir-$1" ] && echo ran || echo none; }
POOL="$WORK/pool-ac0"; ac_slot "$POOL/slot-0" 5; ac_slot "$POOL/slot-1" 6; ac_slot "$POOL/slot-2" 7
eq "AC0 a 5-fill slot measures 10 to 12 MiB" "$([ "$(ac_mb "$POOL/slot-0")" -ge 10 ] && [ "$(ac_mb "$POOL/slot-0")" -le 12 ] && echo yes || echo "$(ac_mb "$POOL/slot-0")")" "yes"
eq "AC0 a 6-fill slot measures 12 to 14 MiB" "$([ "$(ac_mb "$POOL/slot-1")" -ge 12 ] && [ "$(ac_mb "$POOL/slot-1")" -le 14 ] && echo yes || echo "$(ac_mb "$POOL/slot-1")")" "yes"
eq "AC0 a 7-fill slot measures 14 to 16 MiB" "$([ "$(ac_mb "$POOL/slot-2")" -ge 14 ] && [ "$(ac_mb "$POOL/slot-2")" -le 16 ] && echo yes || echo "$(ac_mb "$POOL/slot-2")")" "yes"
# AC1: an empty pool owes 8 MiB, under the 20 MiB budget.
POOL="$WORK/pool-ac1"
ac_run ac1; eq "AC1 an empty pool admits a cold lease" "$?" "0"
eq "AC1 and the command ran" "$(ac_ran ac1)" "ran"
# AC2: two held empty slots owe 8 each and the new lease 8 more: 24 over 20. One held slot is 16, which fits.
POOL="$WORK/pool-ac2"; ac_slot "$POOL/slot-0"; ac_slot "$POOL/slot-1"
if hold_lock ac2a "$POOL/slot-0.lock"; then
    ac_run ac2a; eq "AC2 one held cold slot and a new lease (16 of 20) is admitted" "$?" "0"
    eq "AC2 and the command ran" "$(ac_ran ac2a)" "ran"
    if hold_lock ac2b "$POOL/slot-1.lock"; then
        ac_run ac2b; eq "AC2 two held cold slots and a new lease (24 of 20) exit 2" "$?" "2"
        eq "AC2 the command did not run" "$(ac_ran ac2b)" "none"
        eq "AC2 the refusal names the setting" "$(grep -c 'CODESCOUT_GATE_DISK_BUDGET_MB' "$WORK/out-ac2b")" "1"
        flock -n "$POOL/slot-2.lock" true; eq "AC2 the refused run keeps no lock" "$?" "0"
        eq "AC2 the held slots are untouched" "$(state "$POOL/slot-0")$(state "$POOL/slot-1")" "keptkept"
    else
        no "the slot-1 holder took its lock" "it never did"
    fi
    rm -f "$WORK/hold-ac2b"
else
    no "the slot-0 holder took its lock" "it never did"
fi
rm -f "$WORK/hold-ac2a"
# AC3: two free slots of 5 fills (about 22 MiB) over 20. The run leases slot-0 and empties slot-1, a fresh
# free slot that KEEP=3 and the idle limit would both leave alone.
POOL="$WORK/pool-ac3"; ac_slot "$POOL/slot-0" 5; ac_slot "$POOL/slot-1" 5
ac_run ac3; eq "AC3 a pool over budget with a free slot to spare is admitted" "$?" "0"
eq "AC3 the command ran" "$(ac_ran ac3)" "ran"
eq "AC3 the other free slot was emptied" "$(state "$POOL/slot-1/f1")" "gone"
eq "AC3 the run's own slot was not" "$(state "$POOL/slot-0/f1")" "kept"
# AC4: two held slots of 6 fills (about 26 MiB) and a new lease: nothing may be emptied, so it is refused.
POOL="$WORK/pool-ac4"; ac_slot "$POOL/slot-0" 6; ac_slot "$POOL/slot-1" 6
if hold_lock ac4a "$POOL/slot-0.lock" && hold_lock ac4b "$POOL/slot-1.lock"; then
    ac_run ac4; eq "AC4 a pool of held slots over budget exits 2" "$?" "2"
    eq "AC4 the command did not run" "$(ac_ran ac4)" "none"
    eq "AC4 no held slot lost a file" "$(state "$POOL/slot-0/f1")$(state "$POOL/slot-1/f1")" "keptkept"
    # A NAMED slot is the operator's choice: the same pool does not refuse it. Slot-1 is held here, so the
    # named run goes to a free slot-2 that the pool already has.
    ac_slot "$POOL/slot-2" 6
    rm -f "$WORK/tdir-ac4n"
    run_with ac4n CODESCOUT_GATE_DISK_BUDGET_MB=20 CODESCOUT_GATE_DISK_COLD_MB=8 bash "$WITH" --slot 2 \
        sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-ac4n"
    eq "AC4 a named slot is never refused for budget" "$(cat "$WORK/tdir-ac4n" 2>/dev/null)" "$POOL/slot-2"
else
    no "the AC4 holders took their locks" "they never did"
fi
rm -f "$WORK/hold-ac4a" "$WORK/hold-ac4b"
# AC5: a warm slot owes only what is missing to COLD. A 7-fill slot (about 15 MiB) is over COLD already, so
# it owes nothing and 15 fits; charging it the full 8 would make 23.
POOL="$WORK/pool-ac5"; ac_slot "$POOL/slot-0" 7
ac_run ac5; eq "AC5 a warm slot is not charged a cold build" "$?" "0"
eq "AC5 and the command ran" "$(ac_ran ac5)" "ran"
# AC6: BUDGET=0 turns the rule off, on the pool that AC2 refused.
POOL="$WORK/pool-ac6"; ac_slot "$POOL/slot-0"; ac_slot "$POOL/slot-1"
if hold_lock ac6a "$POOL/slot-0.lock" && hold_lock ac6b "$POOL/slot-1.lock"; then
    ac_run ac6 CODESCOUT_GATE_DISK_BUDGET_MB=0; eq "AC6 BUDGET=0 admits what the budget refused" "$?" "0"
    eq "AC6 and the command ran" "$(ac_ran ac6)" "ran"
else
    no "the AC6 holders took their locks" "they never did"
fi
rm -f "$WORK/hold-ac6a" "$WORK/hold-ac6b"
# AC7: a setting that is not a whole number stops the run before any command, as a bad IDLE_MIN does.
POOL="$WORK/pool-ac7"
ac_run ac7a CODESCOUT_GATE_DISK_BUDGET_MB=20g; eq "AC7 a bad BUDGET exits 2" "$?" "2"
eq "AC7 and the command did not run" "$(ac_ran ac7a)" "none"
eq "AC7 and the message names the setting" "$(grep -c 'CODESCOUT_GATE_DISK_BUDGET_MB' "$WORK/out-ac7a")" "1"
ac_run ac7b CODESCOUT_GATE_DISK_COLD_MB=x; eq "AC7 a bad COLD exits 2" "$?" "2"
eq "AC7 and the command did not run" "$(ac_ran ac7b)" "none"
eq "AC7 and the message names the setting" "$(grep -c 'CODESCOUT_GATE_DISK_COLD_MB' "$WORK/out-ac7b")" "1"
# AC8: reclaim empties the largest free slot first and stops once the pool fits. Slot-0 is the new lease (owes
# 8), slot-1 holds 3 fills (about 7) and slot-2 holds 7 (about 15): about 30 over 20. Emptying the 15 fits, so
# the 7 stays; smallest-first would empty both.
POOL="$WORK/pool-ac8"; ac_slot "$POOL/slot-0"; ac_slot "$POOL/slot-1" 3; ac_slot "$POOL/slot-2" 7
ac_run ac8; eq "AC8 a pool over budget with two free slots is admitted" "$?" "0"
eq "AC8 the command ran" "$(ac_ran ac8)" "ran"
eq "AC8 the larger free slot was emptied" "$(state "$POOL/slot-2/f1")" "gone"
eq "AC8 the smaller free slot was kept" "$(state "$POOL/slot-1/f1")" "kept"
rm -rf "$POOL"

echo "AF. a disk lease also leaves the disk a minimum of free space"
# Bug 2026-12-15: the pool reached 67 GB on a disk that was 91% full, because the budget (131072 MiB) looks at
# the pool and never at the disk. The rule, in MiB: limit = the size of every slot + the free space of the pool's
# filesystem (df) - CODESCOUT_GATE_DISK_MIN_FREE_MB (default 20480). A lease is admitted when committed
# (see AC) <= min(BUDGET, limit). Emptying a free slot lowers committed and leaves limit as it was, because the
# space it held becomes free. When nothing is left to empty it exits 2 and names the setting. 0 turns the
# rule off; a value that is not a whole number exits 2. An unreadable df leaves the rule off. A stub `df`
# prints a fixed free space, so the numbers do not depend on this machine's disk.
mkdir -p "$WORK/afbin" "$WORK/afbin-broken"
cat > "$WORK/afbin/df" <<AF_DF
#!/usr/bin/env bash
printf 'Filesystem 1048576-blocks Used Available Capacity Mounted on\n'
printf '/dev/stub 100000 1 %s 1%% /\n' "\$(cat "$WORK/df-af")"
AF_DF
printf '#!/usr/bin/env bash\nexit 1\n' > "$WORK/afbin-broken/df"
chmod +x "$WORK/afbin/df" "$WORK/afbin-broken/df"
af_run() { # af_run <tag> <free MiB> <min free MiB> — AC's lease with a roomy budget (AF tests the free-space rule alone)
    echo "$2" > "$WORK/df-af"
    ac_run "$1" CODESCOUT_GATE_DISK_BUDGET_MB=1000000 CODESCOUT_GATE_DISK_MIN_FREE_MB="$3" PATH="$WORK/afbin:$PATH"
}
# AF1: slot-0 is the new lease (1 MiB, owes 7), slots 1 and 2 hold 5 fills each (about 11): committed is
# sizes + 7. With 20 free and 17 kept, limit is sizes + 3, so one free slot must go; the pool then fits.
POOL="$WORK/pool-af1"; ac_slot "$POOL/slot-0"; ac_slot "$POOL/slot-1" 5; ac_slot "$POOL/slot-2" 5
af_run af1 20 17; eq "AF1 a pool over the free-space limit with a free slot to spare is admitted" "$?" "0"
eq "AF1 the command ran" "$(ac_ran af1)" "ran"
eq "AF1 exactly one other free slot was emptied" "$(( $([ "$(state "$POOL/slot-1/f1")" = gone ] && echo 1 || echo 0) + $([ "$(state "$POOL/slot-2/f1")" = gone ] && echo 1 || echo 0) ))" "1"
# AF2: the same pool, with 40 kept: even with both free slots emptied it does not fit. Exit 2, no command.
POOL="$WORK/pool-af2"; ac_slot "$POOL/slot-0"; ac_slot "$POOL/slot-1" 5; ac_slot "$POOL/slot-2" 5
af_run af2 20 40; eq "AF2 a disk that cannot keep its minimum free exits 2" "$?" "2"
eq "AF2 the command did not run" "$(ac_ran af2)" "none"
eq "AF2 the refusal names the setting" "$(grep -c 'CODESCOUT_GATE_DISK_MIN_FREE_MB' "$WORK/out-af2")" "1"
flock -n "$POOL/slot-0.lock" true; eq "AF2 the refused run keeps no lock" "$?" "0"
# AF3: MIN_FREE=0 turns the rule off, whatever the disk says.
POOL="$WORK/pool-af3"; ac_slot "$POOL/slot-0"; ac_slot "$POOL/slot-1" 5; ac_slot "$POOL/slot-2" 5
af_run af3 1 0; eq "AF3 MIN_FREE=0 admits on a disk with 1 MiB free" "$?" "0"
eq "AF3 and empties nothing" "$(state "$POOL/slot-1/f1")$(state "$POOL/slot-2/f1")" "keptkept"
# AF4: a held slot is never emptied for it, and the refusal then stands.
POOL="$WORK/pool-af4"; ac_slot "$POOL/slot-0"; ac_slot "$POOL/slot-1" 5
if hold_lock af4 "$POOL/slot-1.lock"; then
    af_run af4 20 40; eq "AF4 a held slot is not emptied and the lease exits 2" "$?" "2"
    eq "AF4 the held slot is untouched" "$(state "$POOL/slot-1/f1")" "kept"
else
    no "the AF4 holder took its lock" "it never did"
fi
rm -f "$WORK/hold-af4"
# AF5: a value that is not a whole number stops the run before any command.
POOL="$WORK/pool-af5"
af_run af5 20 20g; eq "AF5 a bad MIN_FREE exits 2" "$?" "2"
eq "AF5 the command did not run" "$(ac_ran af5)" "none"
eq "AF5 and the message names the setting" "$(grep -c 'CODESCOUT_GATE_DISK_MIN_FREE_MB' "$WORK/out-af5")" "1"
# AF6: a df that fails leaves the rule off.
POOL="$WORK/pool-af6"; ac_slot "$POOL/slot-0"
ac_run af6 CODESCOUT_GATE_DISK_BUDGET_MB=1000000 CODESCOUT_GATE_DISK_MIN_FREE_MB=999999 PATH="$WORK/afbin-broken:$PATH"; eq "AF6 an unreadable df leaves the rule off" "$?" "0"
rm -rf "$WORK"/pool-af*

echo "AG. a slot whose build settings changed is emptied before the build, because cargo keeps the old outputs"
# Measured 2026-12-15 on a small crate: after CARGO_PROFILE_DEV_DEBUG and CARGO_INCREMENTAL changed, the same target
# dir held 71 MB where a cold build with the new settings held 55 MB, because the hash of every unit changes and the
# old files stay. A slot that moved to the new settings (pool log: slot-0, 34 GB to 50 GB) then holds both sets. The
# lease records the two settings in the slot. An UNNAMED lease that finds another record, or content and no record
# (a slot built before the record existed), empties the tree, keeps the lessee stamp and says so. A NAMED slot
# (--slot N) is the operator's, to repair or inspect, and is never emptied for this.
ag_run() { # ag_run <tag> [VAR=value ...] — one anonymous disk lease; the budget is off, nothing else is
    local tag="$1"; shift
    rm -f "$WORK/tdir-$tag"
    run_with "$tag" CODESCOUT_GATE_DISK_BUDGET_MB=0 "$@" bash "$WITH" \
        sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-$tag"
}
ag_run_named() { # ag_run_named <tag> <slot> [VAR=value ...]
    local tag="$1" slot="$2"; shift 2
    rm -f "$WORK/tdir-$tag"
    run_with "$tag" CODESCOUT_GATE_DISK_BUDGET_MB=0 "$@" bash "$WITH" --slot "$slot" \
        sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-$tag"
}
unset CARGO_PROFILE_DEV_DEBUG CARGO_INCREMENTAL
NO_PRESTAMP=1   # these cases decide for themselves what a slot recorded
POOL="$WORK/pool-ag"; rm -rf "$POOL"
# AG1: a slot built with the settings OFF, then leased with them ON, is emptied.
ag_run ag1a CODESCOUT_GATE_DISK_CARGO_ENV=0; eq "AG1 the first lease (settings off) runs" "$?" "0"
fill "$POOL/slot-0/debug/deps/warm-old"
ag_run ag1b; eq "AG1 the lease with the settings on runs" "$?" "0"
eq "AG1 the output of the old settings is gone" "$(state "$POOL/slot-0/debug/deps/warm-old")" "gone"
eq "AG1 and the message says the tree was emptied for the settings" "$(grep -c 'build settings' "$WORK/out-ag1b")" "1"
eq "AG1 the lessee stamp survives" "$(state "$POOL/slot-0/.codescout-lessee")" "kept"
# AG2: the same settings again keep the tree, and print nothing about it.
fill "$POOL/slot-0/debug/deps/warm-new"
ag_run ag2
eq "AG2 the same settings keep the warm tree" "$(state "$POOL/slot-0/debug/deps/warm-new")" "kept"
eq "AG2 and the lease says nothing about build settings" "$(grep -c 'build settings' "$WORK/out-ag2")" "0"
# AG3: a value the caller presets counts as a setting.
ag_run ag3 CARGO_INCREMENTAL=1
eq "AG3 a preset CARGO_INCREMENTAL=1 is another setting, so the tree is emptied" "$(state "$POOL/slot-0/debug/deps/warm-new")" "gone"
# AG4: a slot that holds content and no record (built before the record existed) is emptied once.
POOL="$WORK/pool-ag4"; rm -rf "$POOL"; ac_slot "$POOL/slot-0" 2
ag_run ag4a
eq "AG4 content with no record is emptied" "$(state "$POOL/slot-0/f1")" "gone"
fill "$POOL/slot-0/f9"
ag_run ag4b
eq "AG4 and the next lease keeps what the build wrote" "$(state "$POOL/slot-0/f9")" "kept"
# AG5: a fresh slot is not reported as emptied.
POOL="$WORK/pool-ag5"; rm -rf "$POOL"
ag_run ag5
eq "AG5 a fresh slot says nothing about build settings" "$(grep -c 'build settings' "$WORK/out-ag5")" "0"
# AG6: a NAMED slot is never emptied for this, whatever the record says.
POOL="$WORK/pool-ag6"; rm -rf "$POOL"
ag_run ag6a
fill "$POOL/slot-0/debug/deps/warm"
ag_run_named ag6b 0 CODESCOUT_GATE_DISK_CARGO_ENV=0
eq "AG6 a named slot keeps its tree when the settings differ" "$(state "$POOL/slot-0/debug/deps/warm")" "kept"
rm -rf "$WORK"/pool-ag*
unset NO_PRESTAMP

# AE: the checkout's own `target/debug` is bounded too. Nothing else removes from it: cargo never does,
# and the slot pool only tends its slots (146G on 2026-12-11).
echo "AE. the checkout's own target/debug is emptied once it outgrows its cap"
AE_REPO="$WORK/ae-repo"; git init -q "$AE_REPO"
ae_fill() { # ae_fill <checkout> — about 3 MiB that no compression shrinks, with cargo's lock files
    mkdir -p "$1/target/debug/incremental" "$1/target/release"
    head -c 3000000 /dev/urandom > "$1/target/debug/incremental/blob"
    : > "$1/target/debug/.cargo-lock"; : > "$1/target/debug/.cargo-build-lock"
    : > "$1/target/release/bin"
}
ae_tend() { # ae_tend <tag> <checkout> <VAR=value>
    ( export "$3"; . "$POOLDIR/slot-pool.sh"; checkout_target_tend gate.sh "$2" ) > "$WORK/out-$1" 2>&1
}

ae_fill "$AE_REPO"
ae_tend ae1 "$AE_REPO" CODESCOUT_TARGET_CAP_MB=1; eq "AE1 over the cap exits 0" "$?" "0"
eq "AE1 target/debug is gone" "$(state "$AE_REPO/target/debug")" "gone"
eq "AE1 target/release is kept" "$(state "$AE_REPO/target/release/bin")" "kept"
eq "AE1 nothing renamed is left behind" "$(ls -A "$AE_REPO/target")" "release"
eq "AE1 one line names the setting" "$(grep -c 'CODESCOUT_TARGET_CAP_MB' "$WORK/out-ae1")" "1"

ae_fill "$AE_REPO"
ae_tend ae2 "$AE_REPO" CODESCOUT_TARGET_CAP_MB=100
eq "AE2 under the cap is kept" "$(state "$AE_REPO/target/debug/incremental/blob")" "kept"
eq "AE2 and nothing is said" "$(wc -c < "$WORK/out-ae2" | tr -d ' ')" "0"

# A build holds these locks while it runs; each one alone must save the directory.
for AE_LOCK in .cargo-lock .cargo-build-lock; do
    if hold_lock "ae3$AE_LOCK" "$AE_REPO/target/debug/$AE_LOCK"; then
        ae_tend ae3 "$AE_REPO" CODESCOUT_TARGET_CAP_MB=1; eq "AE3 a held $AE_LOCK exits 0" "$?" "0"
        eq "AE3 and keeps the directory" "$(state "$AE_REPO/target/debug/incremental/blob")" "kept"
        eq "AE3 and says it is in use" "$(grep -c 'in use' "$WORK/out-ae3")" "1"
    else
        no "the AE3 holder took $AE_LOCK" "it never did"
    fi
    rm -f "$WORK/hold-ae3$AE_LOCK"
    wait "${PIDS[-1]}" 2>/dev/null
done

ae_tend ae4 "$AE_REPO" CODESCOUT_TARGET_CAP_MB=0
eq "AE4 a cap of 0 turns the rule off" "$(state "$AE_REPO/target/debug/incremental/blob")" "kept"
ae_tend ae5 "$AE_REPO" CODESCOUT_TARGET_CAP_MB=40G; eq "AE5 a cap that is not a number exits 2" "$?" "2"
eq "AE5 and removes nothing" "$(state "$AE_REPO/target/debug/incremental/blob")" "kept"

# From a linked worktree the tended directory is still the main checkout's.
git -C "$AE_REPO" -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false commit -q --allow-empty -m seed
git -C "$AE_REPO" worktree add -q --detach "$WORK/ae-wt" 2>/dev/null
ae_tend ae6 "$WORK/ae-wt" CODESCOUT_TARGET_CAP_MB=1
eq "AE6 a linked worktree tends the main checkout" "$(state "$AE_REPO/target/debug")" "gone"

# A target/debug that is a link points somewhere this rule knows nothing about.
ae_fill "$WORK/ae-elsewhere"; ln -s "$WORK/ae-elsewhere/target/debug" "$AE_REPO/target/debug"
ae_tend ae7 "$AE_REPO" CODESCOUT_TARGET_CAP_MB=1
eq "AE7 a linked target/debug is left alone" "$(state "$WORK/ae-elsewhere/target/debug/incremental/blob")" "kept"
rm -f "$AE_REPO/target/debug"

# A removal that was killed half way leaves a renamed directory; the next run finishes it.
mkdir -p "$AE_REPO/target/debug.reclaim.99999/deps"
ae_tend ae9 "$AE_REPO" CODESCOUT_TARGET_CAP_MB=100
eq "AE9 the leftover of an interrupted removal is removed" "$(state "$AE_REPO/target/debug.reclaim.99999")" "gone"

POOL="$WORK/pool-ae"; ae_fill "$WORK/repo"
run_gate ae sid-ae CODESCOUT_TARGET_CAP_MB=1
eq "AE8 the gate itself tends the checkout it runs in" "$(state "$WORK/repo/target/debug")" "gone"
rm -rf "$WORK/repo/target" "$POOL"

# AD: a suite run leaves nothing of its temp dir behind, though a lease watcher still runs when `cleanup` starts
# (bug 2026-11-25-tests-gate-slot-sh-leaves-its-temp-dir-behind-with-only-gate). The watcher's `end` line used to
# recreate the removed directory, or its log file inside it, and `rm -rf` printed 'Directory not empty'.
AD_TMP="$WORK/ad-tmp"; mkdir -p "$AD_TMP"
env -u CODESCOUT_GATE_POOL_LOG TMPDIR="$AD_TMP" GATE_SLOT_CLEANUP_SELFTEST=1 bash "$0" > "$WORK/out-ad" 2>&1; ad_rc=$?
sleep 4.5
eq "AD the self-test run exits 0" "$ad_rc" "0"
eq "AD it leaves no temp dir behind" "$(ls -A "$AD_TMP" | wc -l | tr -d ' ')" "0"
eq "AD and cleanup prints no 'Directory not empty'" "$(grep -c 'Directory not empty' "$WORK/out-ad")" "0"

# AH: the sccache server keeps the TMPDIR of the command that started it (2026-12-19: three gates lost). A
# server started by a gate's nextest command kept that gate's private TMPDIR; the gate removed the directory on
# exit, and every later compile of every session failed with `Failed to create temp dir`. The cases use a port
# and a cache directory of their own, and compile with the flags cargo gives rustc, because a plain compile
# never asks the server for a temp dir and would pass on a broken server too.
echo "AH. a sccache server whose TMPDIR is gone is restarted, and one that is missing is started, before a cargo run"
if command -v sccache >/dev/null 2>&1 && command -v ss >/dev/null 2>&1; then
    AH_PORT=$((30000 + RANDOM % 20000)); AH_CACHE="$WORK/ah-cache"; AH_POOLSH="$(dirname "$GATE")/slot-pool.sh"
    mkdir -p "$AH_CACHE" "$WORK/ah-ok" "$WORK/ah-src"
    echo 'pub fn f() -> u8 { 7 }' > "$WORK/ah-src/a.rs"
    ah_pid() { ss -H -ltnp "sport = :$AH_PORT" 2>/dev/null | sed -n 's/.*users:(("sccache",pid=\([0-9]*\),.*/\1/p' | head -n 1; }
    ah_tmp() { tr '\0' '\n' < "/proc/$1/environ" 2>/dev/null | sed -n 's/^TMPDIR=//p'; }
    ah_env() { tr '\0' '\n' < "/proc/$2/environ" 2>/dev/null | sed -n "s/^$1=//p"; }
    ah_scc() { env SCCACHE_SERVER_PORT="$AH_PORT" SCCACHE_DIR="$AH_CACHE" "$@"; }
    AH_LOG="$WORK/ah-server.log"
    ah_fix() { # ah_fix <tag> <command word> [VAR=value ...]: the helper alone, in the TMPDIR $WORK/ah-ok
        local tag="$1" word="$2"; shift 2
        ah_scc CODESCOUT_SCCACHE_PREFLIGHT=on TMPDIR="$WORK/ah-ok" "$@" bash -c '. "$1"; sccache_server_fix "$2"' _ "$AH_POOLSH" "$word" > "$WORK/out-$tag" 2>&1
    }
    ah_broken() { # a server whose TMPDIR was removed; sets AH_OLD to its pid
        ah_scc sccache --stop-server >/dev/null 2>&1; rm -rf "$WORK/ah-gone"; mkdir -p "$WORK/ah-gone"
        ah_scc TMPDIR="$WORK/ah-gone" sccache --start-server >/dev/null 2>&1
        AH_OLD=$(ah_pid); rm -rf "$WORK/ah-gone"
    }
    ah_compile() { ah_scc sccache rustc --crate-type lib --crate-name "$1" --emit=dep-info,metadata,link --error-format=json --out-dir "$WORK/ah-src" "$WORK/ah-src/a.rs" > "$WORK/out-$1" 2>&1; }

    ah_broken
    ah_compile ah0; eq "AH0 the fixture: a compile through a server with no TMPDIR fails as it did" "$([ $? -ne 0 ] && grep -c 'Failed to create temp dir' "$WORK/out-ah0" | sed 's/^[1-9][0-9]*$/found/')" "found"
    ah_fix ah1 cargo
    eq "AH1 a broken server is replaced" "$([ -n "$(ah_pid)" ] && [ "$(ah_pid)" != "$AH_OLD" ] && echo new)" "new"
    eq "AH1 the new server has the TMPDIR of the caller" "$(ah_tmp "$(ah_pid)")" "$WORK/ah-ok"
    eq "AH1 and says so in one line" "$(grep -c "restarted the server on port $AH_PORT" "$WORK/out-ah1")" "1"
    ah_compile ah1c; eq "AH1 a compile through it now works" "$?" "0"

    AH_OLD=$(ah_pid); ah_fix ah2 cargo
    eq "AH2 a healthy server is left running" "$(ah_pid)" "$AH_OLD"
    eq "AH2 and nothing is printed" "$(wc -c < "$WORK/out-ah2" | tr -d ' ')" "0"

    ah_scc sccache --stop-server >/dev/null 2>&1; ah_fix ah3 cargo
    eq "AH3 with no server one is started" "$([ -n "$(ah_pid)" ] && echo up)" "up"
    eq "AH3 under the TMPDIR of the caller" "$(ah_tmp "$(ah_pid)")" "$WORK/ah-ok"

    # A server that goes away mid-request fails the client with `Failed to read response header` and leaves no
    # trace. The server the helper starts keeps a log of its starts and stops, under HOME unless the caller names one.
    ah_scc sccache --stop-server >/dev/null 2>&1; rm -rf "$WORK/ah-home"; mkdir -p "$WORK/ah-home/.cache"
    ah_fix ah7 cargo HOME="$WORK/ah-home"; ah_scc sccache --stop-server >/dev/null 2>&1; sleep 1
    eq "AH7 the started server logs its start under HOME" "$(grep -c 'server started' "$WORK/ah-home/.cache/sccache-server.log" 2>/dev/null)" "1"
    eq "AH7 and its stop" "$(grep -c 'shutting down due to' "$WORK/ah-home/.cache/sccache-server.log" 2>/dev/null)" "1"
    ah_fix ah8 cargo SCCACHE_ERROR_LOG="$AH_LOG"; ah_scc sccache --stop-server >/dev/null 2>&1; sleep 1
    eq "AH8 a log the caller names is used" "$(grep -c 'server started' "$AH_LOG" 2>/dev/null)" "1"
    # sccache refuses to start when it cannot open its log, so a log that cannot be written is left out.
    ah_scc sccache --stop-server >/dev/null 2>&1; rm -rf "$WORK/ah-nocache"; mkdir -p "$WORK/ah-nocache"
    ah_fix ah9 cargo HOME="$WORK/ah-nocache"
    eq "AH9 a log that cannot be written does not stop the server from starting" "$([ -n "$(ah_pid)" ] && echo up)" "up"

    # A server counts itself idle from the last NEW request, not from the last answer. The default limit of 600 s
    # therefore ended servers in the middle of one long compile of this crate, 10 s after the limit, and the client
    # failed with `Failed to read response header`. The helper and .cargo/config.toml (for a server that a plain
    # cargo starts) name one longer limit.
    # The value comes from a TOML reader, so a line outside the [env] table, which cargo ignores, does not count.
    AH_IDLE=$(python3 -c 'import sys, tomllib; print(tomllib.load(open(sys.argv[1], "rb"))["env"]["SCCACHE_IDLE_TIMEOUT"])' \
        "$(dirname "$GATE")/../.cargo/config.toml" 2>/dev/null)
    eq "AH10 the idle limit in [env] of .cargo/config.toml is at least an hour" "$([ "${AH_IDLE:-0}" -ge 3600 ] && echo long)" "long"
    ah_scc sccache --stop-server >/dev/null 2>&1; ah_fix ah10 cargo SCCACHE_IDLE_TIMEOUT=
    eq "AH10 the started server has that limit" "$(ah_env SCCACHE_IDLE_TIMEOUT "$(ah_pid)")" "${AH_IDLE:-none}"
    ah_scc sccache --stop-server >/dev/null 2>&1; ah_fix ah10b cargo SCCACHE_IDLE_TIMEOUT= HOME="$WORK/ah-nocache"
    eq "AH10 also when its log cannot be written" "$(ah_env SCCACHE_IDLE_TIMEOUT "$(ah_pid)")" "${AH_IDLE:-none}"
    ah_scc sccache --stop-server >/dev/null 2>&1; ah_fix ah11 cargo SCCACHE_IDLE_TIMEOUT=77
    eq "AH11 a limit the caller names is used" "$(ah_env SCCACHE_IDLE_TIMEOUT "$(ah_pid)")" "77"
    # A copy of the script with no .cargo/config.toml beside it, in a caller that stops at the first failure.
    ah_scc sccache --stop-server >/dev/null 2>&1; mkdir -p "$WORK/ah-copy/scripts"; cp "$AH_POOLSH" "$WORK/ah-copy/scripts/"
    ah_scc CODESCOUT_SCCACHE_PREFLIGHT=on TMPDIR="$WORK/ah-ok" SCCACHE_IDLE_TIMEOUT= bash -euc '. "$1"; sccache_server_fix cargo; echo went-on' _ "$WORK/ah-copy/scripts/slot-pool.sh" > "$WORK/out-ah12" 2>&1
    eq "AH12 a missing config does not end a set -e caller" "$(cat "$WORK/out-ah12")" "went-on"
    eq "AH12 and the server starts with the default of sccache" "$(ah_env SCCACHE_IDLE_TIMEOUT "$(ah_pid)")" "600"

    ah_broken; ah_fix ah4a sh
    eq "AH4 a command that is not cargo leaves a broken server" "$(ah_pid)" "$AH_OLD"
    ah_fix ah4b cargo RUSTC_WRAPPER=
    eq "AH4 an empty RUSTC_WRAPPER (builds skip sccache) leaves it" "$(ah_pid)" "$AH_OLD"
    ah_fix ah4c cargo CODESCOUT_SCCACHE_PREFLIGHT=off
    eq "AH4 CODESCOUT_SCCACHE_PREFLIGHT=off leaves it" "$(ah_pid)" "$AH_OLD"
    eq "AH4 and each of the three prints nothing" "$(cat "$WORK/out-ah4a" "$WORK/out-ah4b" "$WORK/out-ah4c" | wc -c | tr -d ' ')" "0"

    # The two scripts call it: with-slot.sh before it runs cargo, gate.sh before its lanes.
    ah_scc sccache --stop-server >/dev/null 2>&1; mkdir -p "$WORK/ah-target"
    run_with ah5 SCCACHE_SERVER_PORT="$AH_PORT" SCCACHE_DIR="$AH_CACHE" CODESCOUT_SCCACHE_PREFLIGHT=on \
        PATH="$WORK/k3bin:$PATH" WORK="$WORK" CARGO_TARGET_DIR="$WORK/ah-target" bash "$WITH" cargo build
    eq "AH5 with-slot.sh starts the server before it runs cargo" "$([ -n "$(ah_pid)" ] && echo up)" "up"
    ah_scc sccache --stop-server >/dev/null 2>&1
    POOL="$WORK/pool-ah"
    run_gate ah6 sid-ah6 SCCACHE_SERVER_PORT="$AH_PORT" SCCACHE_DIR="$AH_CACHE" CODESCOUT_SCCACHE_PREFLIGHT=on
    eq "AH6 gate.sh starts the server before its lanes" "$([ -n "$(ah_pid)" ] && echo up)" "up"
    eq "AH6 and the gate ran its lanes" "$([ -e "$WORK/seen-ah6" ] && echo ran || echo none)" "ran"
    ah_scc sccache --stop-server >/dev/null 2>&1
else
    echo "  SKIP  AH: sccache or ss is not installed"
fi

echo "AI. the disk pool holds at most CODESCOUT_GATE_POOL_MAX (default 2) unnamed leases at once"
# 2026-12-20: two sessions held the pool and a third run was refused for the cold growth of all three (65536M over a
# 21536M limit) on a laptop disk. The budget bounds the SUM and nothing bounded the number of runs, so the worst case
# grew with the number of sessions. The pool is now two slots: an unnamed lease tries slot-0 and slot-1 only, and when
# both are held it exits 2, runs nothing, opens no lock for a third and names the setting. A NAMED slot (--slot N) is
# the operator's choice and is never bounded; MAX=0 turns the bound off; a value that is not a whole number exits 2.
ai_run() { # ai_run <tag> [VAR=value ...] — one anonymous lease through with-slot.sh
    local tag="$1"; shift
    rm -f "$WORK/tdir-$tag"
    run_with "$tag" "$@" bash "$WITH" sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-$tag"
}
POOL="$WORK/pool-ai1"; ac_slot "$POOL/slot-0"; ac_slot "$POOL/slot-1"
if hold_lock ai1a "$POOL/slot-0.lock" && hold_lock ai1b "$POOL/slot-1.lock"; then
    ai_run ai1; eq "AI1 two held slots and a third run exit 2" "$?" "2"
    eq "AI1 the command did not run" "$(ac_ran ai1)" "none"
    eq "AI1 the refusal names the setting" "$(grep -c 'CODESCOUT_GATE_POOL_MAX' "$WORK/out-ai1")" "1"
    eq "AI1 no lock file was made for a third slot" "$([ -e "$POOL/slot-2.lock" ] && echo made || echo none)" "none"
    eq "AI1 the held slots are untouched" "$(state "$POOL/slot-0")$(state "$POOL/slot-1")" "keptkept"
    ai_run ai3 CODESCOUT_GATE_POOL_MAX=3; eq "AI3 MAX=3 admits the third run" "$?" "0"
    eq "AI3 and it leased slot-2" "$(cat "$WORK/tdir-ai3" 2>/dev/null)" "$POOL/slot-2"
    ai_run ai4 CODESCOUT_GATE_POOL_MAX=0; eq "AI4 MAX=0 turns the bound off" "$?" "0"
    ac_slot "$POOL/slot-5"
    rm -f "$WORK/tdir-ai5"
    run_with ai5 bash "$WITH" --slot 5 sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-ai5"
    eq "AI5 a named slot is never bounded" "$(cat "$WORK/tdir-ai5" 2>/dev/null)" "$POOL/slot-5"
    run_gate ai7 sid-ai7; eq "AI7 gate.sh is bounded the same way" "$?" "2"
    eq "AI7 and ran no lane" "$([ -e "$WORK/seen-ai7" ] && echo ran || echo none)" "none"
else
    no "the AI1 holders took their locks" "they never did"
fi
rm -f "$WORK/hold-ai1a" "$WORK/hold-ai1b"
POOL="$WORK/pool-ai2"; ac_slot "$POOL/slot-0"; ac_slot "$POOL/slot-1"
if hold_lock ai2a "$POOL/slot-0.lock"; then
    ai_run ai2; eq "AI2 one held slot and a second run is admitted" "$?" "0"
    eq "AI2 and it leased slot-1" "$(cat "$WORK/tdir-ai2" 2>/dev/null)" "$POOL/slot-1"
else
    no "the AI2 holder took its lock" "it never did"
fi
rm -f "$WORK/hold-ai2a"
POOL="$WORK/pool-ai6"
ai_run ai6 CODESCOUT_GATE_POOL_MAX=two; eq "AI6 a bad MAX exits 2" "$?" "2"
eq "AI6 and the command did not run" "$(ac_ran ai6)" "none"
eq "AI6 and the message names the setting" "$(grep -c 'CODESCOUT_GATE_POOL_MAX' "$WORK/out-ai6")" "1"
# The default KEEP follows the bound: a free slot-2 goes, a free slot-1 stays.
POOL="$WORK/pool-ai8"; ac_slot "$POOL/slot-1" 1; ac_slot "$POOL/slot-2" 1
ai_run ai8; eq "AI8 a run on a pool with free slots 1 and 2 succeeds" "$?" "0"
eq "AI8 slot-1, below the default KEEP, is kept" "$(state "$POOL/slot-1/f1")" "kept"
eq "AI8 slot-2, at the default KEEP, is reclaimed" "$(state "$POOL/slot-2")" "gone"

echo "AJ. the default COLD figure of a disk slot is 12288 MiB, and the default ceiling of a slot 15360"
# 2026-12-26, pool log: 613 finished disk runs, median peak about 10200 MiB, largest 13935. The default of 16384 made 57
# runs wait 6.1 h for disk that no run used; 54 of them fit at 12288. With no COLD set and a budget no cold lease can meet, the refusal
# prints the figure it used.
POOL="$WORK/pool-aj"
rm -f "$WORK/tdir-aj1"
run_with aj1 CODESCOUT_GATE_DISK_BUDGET_MB=20 CODESCOUT_GATE_POOL_MAX=0 bash "$WITH" sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-aj1"
eq "AJ1 an empty pool under a 20 MiB budget is refused" "$?" "2"
eq "AJ1 and the refusal says a cold build owes 12288M" "$(grep -c 'owe at 12288M per cold build' "$WORK/out-aj1")" "1"
# AJ2: a `du` that reports a size of our choice for the slot, because a real tree of 15 GiB is too slow to write.
AJ_DU="$(command -v du)"; mkdir -p "$WORK/ajbin"
printf '#!/bin/sh\ncase "$1 $2" in "-sm "*/slot-[0-9]) printf "%%s\\t%%s\\n" "$AJ_MB" "$2" ;; *) exec %s "$@" ;; esac\n' "$AJ_DU" > "$WORK/ajbin/du"
chmod +x "$WORK/ajbin/du"
aj_big() { # aj_big <tag> <slot size in MiB>: lease a slot-0 of that size with every default, print whether its file is left
    POOL="$WORK/pool-$1"; fill "$POOL/slot-0/stale"
    run_with "$1" AJ_MB="$2" CODESCOUT_GATE_DISK_BUDGET_MB=0 PATH="$WORK/ajbin:$PATH" bash "$WITH" true
    state "$POOL/slot-0/stale"
}
eq "AJ2 a slot of 15360 MiB is kept" "$(aj_big aj2a 15360)" "kept"
eq "AJ2 a slot of 15361 MiB is emptied" "$(aj_big aj2b 15361)" "gone"

echo "AK. a machine that names a disk TMPDIR in .cargo/config.local.toml runs the command with it, as cargo's [env] does"
# On 2026-12-21 /tmp and /dev/shm of the operator's machine were RAM, and the OOM killer ended a merge gate. The
# git-ignored file names a disk folder; with-slot.sh exports it when TMPDIR is unset (use_test_tmp_base).
POOL="$WORK/pool-ak"
AK_BASE="$WORK/ak-tmp"
mkdir -p "$WORK/repo/.cargo"
printf '[env]\nTMPDIR = "%s"\n' "$AK_BASE" > "$WORK/repo/.cargo/config.local.toml"
AK_UNSET='unset TMPDIR; exec bash "$0" "$@"'
ak_run() { # ak_run <tag> [VAR=value ...] — with-slot.sh with TMPDIR unset, recording the TMPDIR the command sees
    local tag="$1"; shift
    rm -f "$WORK/tmpseen-$tag"
    run_with "$tag" "$@" bash -c "$AK_UNSET" "$WITH" sh -c "$SEE_TMP" _ "$WORK/tmpseen-$tag"
}
ak_run ak1
eq "AK1 with TMPDIR unset, the command sees the folder the file names" "$(k2_seen ak1)" "$AK_BASE"
eq "AK1 and the folder is created mode 700" "$(stat -c %a "$AK_BASE" 2>/dev/null)" "700"
run_with ak2 TMPDIR="$WORK/ak-own" bash "$WITH" sh -c "$SEE_TMP" _ "$WORK/tmpseen-ak2"
eq "AK2 a TMPDIR the caller set wins over the file" "$(k2_seen ak2)" "$WORK/ak-own"
mkdir -p "$WORK/repo/.worktrees/ak"; git -C "$WORK/repo/.worktrees/ak" init -q
WITH_CWD="$WORK/repo/.worktrees/ak" ak_run ak3
eq "AK3 a checkout below finds the file of the checkout above, as cargo does" "$(k2_seen ak3)" "$AK_BASE"
printf '[env]\nTMPDIR = "%s"\n' "$MARKED/tmp" > "$WORK/repo/.cargo/config.local.toml"
ak_run ak4 CODESCOUT_GATE_TMP_PREFLIGHT=on
eq "AK4 below a .git, the file's folder stays: no move to /dev/shm on such a machine" "$(k2_seen ak4)" "$MARKED/tmp"
eq "AK4 and the warning says the redirect is off" "$(grep -c 'TMPDIR stays as it is: the redirect is switched off' "$WORK/out-ak4")" "1"
printf '[env]\nTMPDIR = "relative/tmp"\n' > "$WORK/repo/.cargo/config.local.toml"
ak_run ak5
eq "AK5 a value that is not an absolute path is ignored" "$(k2_seen ak5)" "<unset>"
rm -f "$WORK/repo/.cargo/config.local.toml"
ak_run ak6
eq "AK6 with no file nothing changes" "$(k2_seen ak6)" "<unset>"

echo "AL. a lease waits while MemAvailable is under CODESCOUT_GATE_MEM_FLOOR_MB, then runs, or refuses when the wait ends"
# 2026-12-21 11:50: earlyoom (--prefer rustc) sent SIGTERM to a with-slot.sh rustc that started with 2 GiB available
# and 11 compiles of other sessions running; cargo said only "terminated by signal 15". The floor is checked before
# any slot is taken, so a waiting run holds nothing. Every other case runs with the floor off (the export at the top).
printf '%s\n' "MemAvailable:    6291456 kB" > "$WORK/meminfo-6144"      # exactly 6144 MiB
printf '%s\n' "MemAvailable:    6290432 kB" > "$WORK/meminfo-6143"
al_run() { # al_run <tag> [VAR=value ...] — one lease through with-slot.sh that records the target it ran in
    local tag="$1"; shift
    rm -f "$WORK/tdir-$tag"
    run_with "$tag" CODESCOUT_GATE_MEM_FLOOR_MB=6144 CODESCOUT_GATE_MEM_POLL_S=1 "$@" bash "$WITH" \
        sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-$tag"
}
POOL="$WORK/pool-al1"
al_run al1 CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-low" CODESCOUT_GATE_MEM_WAIT_S=0; rc=$?
eq "AL1 under the floor with no wait left: exit 2" "$rc" "2"
eq "AL1 and the command did not run" "$(ac_ran al1)" "none"
eq "AL1 and no slot was taken" "$([ -e "$POOL/slot-0" ] && echo taken || echo none)" "none"
eq "AL1 the message names MemAvailable, the floor and its knob" "$(grep -c 'MemAvailable 4096M is below the 6144M floor (CODESCOUT_GATE_MEM_FLOOR_MB)' "$WORK/out-al1")" "1"
eq "AL1 and says nothing was run" "$(grep -c 'nothing was run' "$WORK/out-al1")" "1"
eq "AL1 the pool log records the refusal" "$(grep -c 'mem_refused' "$CODESCOUT_GATE_POOL_LOG" 2>/dev/null)" "1"
POOL="$WORK/pool-al2"
al_run al2 CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-high"; rc=$?
eq "AL2 above the floor: the command runs" "$rc:$(ac_ran al2)" "0:ran"
eq "AL2 and nothing is said about memory" "$(grep -c 'MemAvailable' "$WORK/out-al2")" "0"
POOL="$WORK/pool-al3"
cp "$WORK/meminfo-low" "$WORK/meminfo-al3"
( sleep 2; cp "$WORK/meminfo-high" "$WORK/meminfo-al3" ) & PIDS+=("$!")
al_run al3 CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-al3" CODESCOUT_GATE_MEM_WAIT_S=30; rc=$?
eq "AL3 memory that frees during the wait: the command runs" "$rc:$(ac_ran al3)" "0:ran"
eq "AL3 and the lease said it waits, and for how long at most" "$(grep -c 'waiting up to 30s' "$WORK/out-al3")" "1"
eq "AL3 and that it goes on" "$(grep -c 'going on' "$WORK/out-al3")" "1"
POOL="$WORK/pool-al4"
al_run al4 CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-low" CODESCOUT_GATE_MEM_FLOOR_MB=0 CODESCOUT_GATE_MEM_WAIT_S=0; rc=$?
eq "AL4 a floor of 0 turns the rule off" "$rc:$(ac_ran al4)" "0:ran"
POOL="$WORK/pool-al5"
al_run al5 CODESCOUT_GATE_RAM_MEMINFO="$WORK/no-such-meminfo" CODESCOUT_GATE_MEM_WAIT_S=0; rc=$?
eq "AL5 an unreadable meminfo leaves the rule off, as an unreadable df does" "$rc:$(ac_ran al5)" "0:ran"
POOL="$WORK/pool-al6"
al_run al6 CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-high" CODESCOUT_GATE_MEM_FLOOR_MB=6G; rc=$?
eq "AL6 a floor that is not a whole number: exit 2, nothing run" "$rc:$(ac_ran al6)" "2:none"
eq "AL6 and the message names the knob" "$(grep -c 'CODESCOUT_GATE_MEM_FLOOR_MB must be a whole number' "$WORK/out-al6")" "1"
POOL="$WORK/pool-al7"
al_run al7 CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-6143" CODESCOUT_GATE_MEM_FLOOR_MB= CODESCOUT_GATE_MEM_WAIT_S=0; rc=$?
eq "AL7 the default floor is 6144 MiB: 6143 is refused" "$rc:$(ac_ran al7)" "2:none"
POOL="$WORK/pool-al8"
al_run al8 CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-6144" CODESCOUT_GATE_MEM_FLOOR_MB= CODESCOUT_GATE_MEM_WAIT_S=0; rc=$?
eq "AL8 and exactly 6144 runs" "$rc:$(ac_ran al8)" "0:ran"
POOL="$WORK/pool-al9"
run_gate al9 sid-al9 CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-low" CODESCOUT_GATE_MEM_FLOOR_MB=6144 CODESCOUT_GATE_MEM_WAIT_S=0; rc=$?
eq "AL9 the gate leases through the same rule: exit 2" "$rc" "2"
eq "AL9 and runs no cargo lane" "$([ -e "$WORK/seen-al9" ] && echo ran || echo none)" "none"

echo "AM. a lease waits for a free slot, under the pool bound or the disk budget, up to CODESCOUT_GATE_POOL_WAIT_S"
# 2026-12-19 to 21: with two peers holding the pool, with-slot.sh and gate.sh exited 2 at once and the caller had to
# run again by hand (a pipeline through `tail` even hid the exit status). A refusal that a slot ending would cure now
# waits instead, holding nothing: it polls every CODESCOUT_GATE_POOL_POLL_S (default 10) for at most
# CODESCOUT_GATE_POOL_WAIT_S (default 1800; 0 refuses at once). A budget refusal that no peer can cure (no other slot
# is held) still refuses at once. Every other case runs with the wait off (the export at the top).
am_run() { # am_run <tag> [VAR=value ...] — one anonymous lease through with-slot.sh that records the target it ran in
    local tag="$1"; shift
    rm -f "$WORK/tdir-$tag"
    run_with "$tag" CODESCOUT_GATE_POOL_POLL_S=1 "$@" bash "$WITH" \
        sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-$tag"
}
am_release() { ( sleep "$1"; rm -f "$WORK/hold-$2" ) & PIDS+=("$!"); } # am_release <seconds> <holder tag>
POOL="$WORK/pool-am1"; ac_slot "$POOL/slot-0"; ac_slot "$POOL/slot-1"
if hold_lock am1a "$POOL/slot-0.lock" && hold_lock am1b "$POOL/slot-1.lock"; then
    am_run am1 CODESCOUT_GATE_POOL_WAIT_S=0; rc=$?
    eq "AM1 a wait of 0 refuses at once: exit 2, nothing run" "$rc:$(ac_ran am1)" "2:none"
    eq "AM1 and says nothing of waiting" "$(grep -c 'waiting up to' "$WORK/out-am1")" "0"
    eq "AM1 the refusal names the bound" "$(grep -c 'all 2 disk slots are held by other runs (CODESCOUT_GATE_POOL_MAX)' "$WORK/out-am1")" "1"
else
    no "the AM1 holders took their locks" "they never did"
fi
rm -f "$WORK/hold-am1a" "$WORK/hold-am1b"
POOL="$WORK/pool-am2"; ac_slot "$POOL/slot-0"; ac_slot "$POOL/slot-1"
if hold_lock am2a "$POOL/slot-0.lock" && hold_lock am2b "$POOL/slot-1.lock"; then
    am_release 2 am2a
    am_run am2 CODESCOUT_GATE_POOL_WAIT_S=30; rc=$?
    eq "AM2 a slot that frees during the wait: the command runs" "$rc:$(ac_ran am2)" "0:ran"
    eq "AM2 and it leased the freed slot" "$(cat "$WORK/tdir-am2" 2>/dev/null)" "$POOL/slot-0"
    eq "AM2 the lease said it waits, and for how long at most" "$(grep -c 'waiting up to 30s' "$WORK/out-am2")" "1"
    eq "AM2 and that it goes on" "$(grep -c 'going on' "$WORK/out-am2")" "1"
    eq "AM2 the pool log records the wait" "$(grep -c 'pool_waited' "$CODESCOUT_GATE_POOL_LOG" 2>/dev/null)" "1"
else
    no "the AM2 holders took their locks" "they never did"
fi
rm -f "$WORK/hold-am2a" "$WORK/hold-am2b"
POOL="$WORK/pool-am3"; ac_slot "$POOL/slot-0"; ac_slot "$POOL/slot-1"
if hold_lock am3a "$POOL/slot-0.lock" && hold_lock am3b "$POOL/slot-1.lock"; then
    t0=$SECONDS; n0=$(grep -c 'pool_full' "$CODESCOUT_GATE_POOL_LOG" 2>/dev/null)
    am_run am3 CODESCOUT_GATE_POOL_WAIT_S=2; rc=$?
    eq "AM3 a wait that ends with the pool still full: exit 2, nothing run" "$rc:$(ac_ran am3)" "2:none"
    eq "AM3 and it did wait the 2 seconds" "$([ $((SECONDS - t0)) -ge 2 ] && echo yes || echo no)" "yes"
    eq "AM3 the refusal is said once, not at every poll" "$(grep -c 'all 2 disk slots are held by other runs' "$WORK/out-am3")" "1"
    eq "AM3 and says nothing was run" "$(grep -c 'nothing was run' "$WORK/out-am3")" "1"
    eq "AM3 the pool log records the refusal once" "$(( $(grep -c 'pool_full' "$CODESCOUT_GATE_POOL_LOG" 2>/dev/null) - n0 ))" "1"
else
    no "the AM3 holders took their locks" "they never did"
fi
rm -f "$WORK/hold-am3a" "$WORK/hold-am3b"
POOL="$WORK/pool-am4"; ac_slot "$POOL/slot-0"; ac_slot "$POOL/slot-1"
if hold_lock am4a "$POOL/slot-0.lock" && hold_lock am4b "$POOL/slot-1.lock"; then
    am_release 2 am4a
    am_run am4 CODESCOUT_GATE_POOL_WAIT_S=30 CODESCOUT_GATE_DISK_BUDGET_MB=20 CODESCOUT_GATE_DISK_COLD_MB=8 CODESCOUT_GATE_POOL_MAX=0; rc=$?
    eq "AM4 a disk budget over by two held slots waits, and runs when one ends" "$rc:$(ac_ran am4)" "0:ran"
    eq "AM4 and said it waits" "$(grep -c 'waiting up to 30s' "$WORK/out-am4")" "1"
else
    no "the AM4 holders took their locks" "they never did"
fi
rm -f "$WORK/hold-am4a" "$WORK/hold-am4b"
POOL="$WORK/pool-am5"; ac_slot "$POOL/slot-0"
t0=$SECONDS
am_run am5 CODESCOUT_GATE_POOL_WAIT_S=30 CODESCOUT_GATE_DISK_BUDGET_MB=5 CODESCOUT_GATE_DISK_COLD_MB=8 CODESCOUT_GATE_POOL_MAX=0; rc=$?
eq "AM5 a budget that no peer can cure refuses at once: exit 2, nothing run" "$rc:$(ac_ran am5)" "2:none"
eq "AM5 without waiting" "$([ $((SECONDS - t0)) -lt 10 ] && echo yes || echo no)" "yes"
eq "AM5 and says nothing of waiting" "$(grep -c 'waiting up to' "$WORK/out-am5")" "0"
eq "AM5 the refusal is the budget text" "$(grep -c 'the disk pool needs' "$WORK/out-am5")" "1"
POOL="$WORK/pool-am6"
am_run am6 CODESCOUT_GATE_POOL_WAIT_S=ten; rc=$?
eq "AM6 a wait that is not a whole number: exit 2, nothing run" "$rc:$(ac_ran am6)" "2:none"
eq "AM6 and the message names the knob" "$(grep -c 'CODESCOUT_GATE_POOL_WAIT_S must be a whole number' "$WORK/out-am6")" "1"
POOL="$WORK/pool-am7"; ac_slot "$POOL/slot-0"; ac_slot "$POOL/slot-1"
if hold_lock am7a "$POOL/slot-0.lock" && hold_lock am7b "$POOL/slot-1.lock"; then
    am_release 2 am7a
    am_run am7 CODESCOUT_GATE_POOL_WAIT_S=; rc=$?
    eq "AM7 the default wait lets the lease run when a slot frees" "$rc:$(ac_ran am7)" "0:ran"
    eq "AM7 and the default is 1800 seconds" "$(grep -c 'waiting up to 1800s' "$WORK/out-am7")" "1"
else
    no "the AM7 holders took their locks" "they never did"
fi
rm -f "$WORK/hold-am7a" "$WORK/hold-am7b"
POOL="$WORK/pool-am8"; ac_slot "$POOL/slot-0"; ac_slot "$POOL/slot-1"
if hold_lock am8a "$POOL/slot-0.lock" && hold_lock am8b "$POOL/slot-1.lock"; then
    am_release 2 am8a
    run_gate am8 sid-am8 CODESCOUT_GATE_POOL_WAIT_S=30 CODESCOUT_GATE_POOL_POLL_S=1; rc=$?
    eq "AM8 gate.sh waits through the same rule and runs its lanes" "$rc:$([ -e "$WORK/seen-am8" ] && echo ran || echo none)" "0:ran"
else
    no "the AM8 holders took their locks" "they never did"
fi
rm -f "$WORK/hold-am8a" "$WORK/hold-am8b"

echo "AN. disk slot 1 is the incremental slot: it leaves CARGO_INCREMENTAL unset, and a cargo test --lib prefers it"
# 2026-12-26, pool log: a rebuild after an edit of one file held its lease 91 to 113 s with incremental state and 203 to
# 242 s without. The setting belongs to the slot NUMBER, so a slot never changes its settings and is never emptied for
# them. The preference is no reservation: a run takes the other slot when its own is held. sccache refuses an explicit
# CARGO_INCREMENTAL, so slot 1 leaves it unset. CODESCOUT_GATE_INCR_SLOT=off gives every slot CARGO_INCREMENTAL=0.
mkdir -p "$WORK/bin-an"
printf '#!/usr/bin/env bash\necho "${CARGO_TARGET_DIR##*/} ${CARGO_INCREMENTAL-<unset>} ${CARGO_PROFILE_DEV_DEBUG-<unset>}" > "$AN_OUT"\n' > "$WORK/bin-an/cargo"
chmod +x "$WORK/bin-an/cargo"
an_run() { # an_run <tag> [VAR=value ...] -- <with-slot.sh arguments>: prints "<slot> <incremental> <debug>" of the command
    local tag="$1" vars=(); shift
    while [ "$1" != -- ]; do vars+=("$1"); shift; done; shift
    rm -f "$WORK/an-$tag"
    run_with "$tag" PATH="$WORK/bin-an:$WORK/bin:$PATH" AN_OUT="$WORK/an-$tag" CODESCOUT_SCCACHE_PREFLIGHT=off \
        CODESCOUT_GATE_DISK_BUDGET_MB=0 "${vars[@]}" bash "$WITH" "$@"
    cat "$WORK/an-$tag" 2>/dev/null || echo none
}
unset CARGO_PROFILE_DEV_DEBUG CARGO_INCREMENTAL
AN_INC="slot-1 <unset> line-tables-only"; AN_PLAIN="slot-0 0 line-tables-only"
POOL="$WORK/pool-an1"
eq "AN1 cargo test --lib takes slot 1, with CARGO_INCREMENTAL unset" "$(an_run an1a -- cargo test --lib -- some::filter)" "$AN_INC"
eq "AN1 and so does cargo +toolchain nextest run --lib" "$(an_run an1b -- cargo +stable nextest run --lib)" "$AN_INC"
eq "AN1 clippy takes slot 0, with CARGO_INCREMENTAL=0" "$(an_run an1c -- cargo clippy --lib)" "$AN_PLAIN"
eq "AN1 cargo test without --lib takes slot 0" "$(an_run an1d -- cargo test --test some_file)" "$AN_PLAIN"
eq "AN1 a --lib after the -- is a filter, not a target" "$(an_run an1e -- cargo test -- --lib)" "$AN_PLAIN"
run_gate an1f sid-an1f
eq "AN1 gate.sh takes slot 0" "$(first_seen an1f)" "$POOL/slot-0"
POOL="$WORK/pool-an2"; ac_slot "$POOL/slot-0"; ac_slot "$POOL/slot-1"
if hold_lock an2a "$POOL/slot-1.lock"; then
    eq "AN2 slot 1 held: the --lib run takes slot 0 and its setting" "$(an_run an2a -- cargo test --lib)" "$AN_PLAIN"
else
    no "the AN2 holder of slot 1 took its lock" "it never did"
fi
rm -f "$WORK/hold-an2a"; wait_free "$POOL/slot-1.lock"
if hold_lock an2b "$POOL/slot-0.lock"; then
    eq "AN2 slot 0 held: clippy takes slot 1 and its setting" "$(an_run an2b -- cargo clippy)" "$AN_INC"
    if hold_lock an2c "$POOL/slot-1.lock"; then
        eq "AN2 both held: the --lib run is refused as any other" "$(an_run an2c CODESCOUT_GATE_POOL_WAIT_S=0 -- cargo test --lib)" "none"
        eq "AN2 and no third slot was made" "$([ -e "$POOL/slot-2.lock" ] && echo made || echo none)" "none"
    else
        no "the AN2 holder of slot 1 took its lock again" "it never did"
    fi
else
    no "the AN2 holder of slot 0 took its lock" "it never did"
fi
rm -f "$WORK/hold-an2b" "$WORK/hold-an2c"
POOL="$WORK/pool-an3"
eq "AN3 INCR_SLOT=off: a --lib run takes slot 0, with CARGO_INCREMENTAL=0" "$(an_run an3a CODESCOUT_GATE_INCR_SLOT=off -- cargo test --lib)" "$AN_PLAIN"
if hold_lock an3 "$POOL/slot-0.lock"; then
    eq "AN3 and slot 1 is a plain slot" "$(an_run an3b CODESCOUT_GATE_INCR_SLOT=off -- cargo test --lib)" "slot-1 0 line-tables-only"
else
    no "the AN3 holder took its lock" "it never did"
fi
rm -f "$WORK/hold-an3"
eq "AN3 any other value is refused, running nothing" "$(an_run an3c CODESCOUT_GATE_INCR_SLOT=2 -- cargo test --lib)" "none"
eq "AN3 and the message names the knob" "$(grep -c 'CODESCOUT_GATE_INCR_SLOT' "$WORK/out-an3c")" "1"
POOL="$WORK/pool-an4"
eq "AN4 a bound of one slot has no slot 1 to prefer" "$(an_run an4a CODESCOUT_GATE_POOL_MAX=1 -- cargo test --lib)" "$AN_PLAIN"
eq "AN4 and opens no lock for it" "$([ -e "$POOL/slot-1.lock" ] && echo made || echo none)" "none"
eq "AN4 a CARGO_INCREMENTAL that the caller set wins in slot 1" "$(an_run an4b CARGO_INCREMENTAL=0 -- cargo test --lib)" "slot-1 0 line-tables-only"
# AN5: the two kinds of run take turns, and neither empties the tree of the other.
POOL="$WORK/pool-an5"
an_run an5a -- cargo test --lib >/dev/null; an_run an5b -- cargo clippy >/dev/null
fill "$POOL/slot-1/debug/deps/warm"; fill "$POOL/slot-0/debug/deps/warm"
an_run an5c -- cargo test --lib >/dev/null; an_run an5d -- cargo clippy >/dev/null
eq "AN5 both slots stay warm" "$(state "$POOL/slot-0/debug/deps/warm")$(state "$POOL/slot-1/debug/deps/warm")" "keptkept"
# AN6: over the ceiling a slot loses its incremental state first, and its compiled units only when it is still over.
an6_fill() { fixture_p "$1"; mk_inc "$1"; fill "$1/debug/incremental/codescout-abc/s-1/big"; echo "$REPO" > "$1/.codescout-lessee"; }
POOL="$WORK/pool-an6"; an6_fill "$POOL/slot-1"; an6_fill "$POOL/slot-0"
an_run an6a CODESCOUT_SLOT_CEILING_MB=64 -- cargo test --lib >/dev/null
eq "AN6 under the ceiling the state stays" "$(state "$POOL/slot-1/debug/incremental")" "kept"
an_run an6b CODESCOUT_SLOT_CEILING_MB=1 -- cargo test --lib >/dev/null
eq "AN6 over the ceiling the state goes" "$(state "$POOL/slot-1/debug/incremental")" "gone"
eq "AN6 and the dependency units stay" "$(state "$POOL/slot-1/debug/deps/serde-cccc111122223333.d")" "kept"
eq "AN6 and one line names the ceiling" "$(grep -c 'removed the incremental state of .*CODESCOUT_SLOT_CEILING_MB' "$WORK/out-an6b")" "1"
fill "$POOL/slot-1/debug/deps/big"; mk_inc "$POOL/slot-1"
an_run an6c CODESCOUT_SLOT_CEILING_MB=1 -- cargo test --lib >/dev/null
eq "AN6 a slot whose units alone are over the ceiling is emptied" "$(state "$POOL/slot-1/debug/deps/big")" "gone"
# AN7: --slot 1 names the same tree, so it takes the same setting.
POOL="$WORK/pool-an7"; mkdir -p "$POOL/slot-1"
eq "AN7 --slot 1 leaves CARGO_INCREMENTAL unset too" "$(an_run an7 -- --slot 1 cargo clean)" "$AN_INC"

echo "AP. RAM slot 1 is the incremental slot too: same preference, setting, fallback and switch as on disk"
# 2026-12-28, a 64-thread machine with the RAM tier: `cargo test --lib --no-run` after an edit of one file took 132 to
# 136 s in a RAM slot and 32 to 33 s in disk slot 1, which no run reached because the RAM tier is tried first.
RAM_P="$WORK/ram-ap"; rm -rf "$RAM_P" "$WORK/df-cap"; mkdir -p "$RAM_P"; ram_src /dev/zram1
ram_cfg "CODESCOUT_GATE_RAM_POOL=$RAM_P"
ap_run() { local tag="$1"; shift; an_run "$tag" PATH="$WORK/bin-an:$T_PATH" "${T_OK[@]}" "$@"; }
POOL="$WORK/pool-ap"
eq "AP1 cargo test --lib takes RAM slot 1, with CARGO_INCREMENTAL unset" "$(ap_run ap1a -- cargo test --lib)" "$AN_INC"
eq "AP1 clippy takes RAM slot 0, with CARGO_INCREMENTAL=0" "$(ap_run ap1b -- cargo clippy)" "$AN_PLAIN"
eq "AP1 both in the RAM pool, the disk pool untouched" \
    "$(state "$RAM_P/slot-0/.codescout-lessee")$(state "$RAM_P/slot-1/.codescout-lessee")$(state "$POOL")" "keptkeptgone"
fill "$RAM_P/slot-1/debug/deps/warm"
ap_run ap1c -- cargo test --lib >/dev/null
eq "AP1 a second --lib run keeps the slot warm" "$(state "$RAM_P/slot-1/debug/deps/warm")" "kept"
if hold_lock ap2 "$RAM_P/slot-1.lock"; then
    eq "AP2 RAM slot 1 held: the --lib run takes RAM slot 0 and its setting" "$(ap_run ap2a -- cargo test --lib)" "$AN_PLAIN"
else
    no "the AP2 holder took its lock" "it never did"
fi
rm -f "$WORK/hold-ap2"; wait_free "$RAM_P/slot-1.lock"
eq "AP3 INCR_SLOT=off: a --lib run takes RAM slot 0" "$(ap_run ap3a CODESCOUT_GATE_INCR_SLOT=off -- cargo test --lib)" "$AN_PLAIN"
rm -rf "$RAM_P"; mkdir -p "$RAM_P"
eq "AP3 a RAM tier of one slot has no slot 1 to prefer" "$(ap_run ap3b CODESCOUT_GATE_RAM_SLOTS=1 -- cargo test --lib)" "$AN_PLAIN"
eq "AP3 and opens no lock for it" "$([ -e "$RAM_P/slot-1.lock" ] && echo made || echo none)" "none"
# AP4: over the ceiling the incremental state goes first, and the compiled units only when the slot is still over.
ap_run ap4 -- cargo test --lib >/dev/null; an6_fill "$RAM_P/slot-1"   # the lease records the build settings
ap_run ap4a CODESCOUT_GATE_RAM_CEILING_MB=1 -- cargo test --lib >/dev/null
eq "AP4 over the ceiling the state goes" "$(state "$RAM_P/slot-1/debug/incremental")" "gone"
eq "AP4 and the dependency units stay" "$(state "$RAM_P/slot-1/debug/deps/serde-cccc111122223333.d")" "kept"
eq "AP4 and says so" "$(grep -c 'removed the incremental state of .*CODESCOUT_GATE_RAM_CEILING_MB' "$WORK/out-ap4a")" "1"
# AP5: with more incremental slots, a run gets the one of its own checkout, else the one leased longest ago.
rm -rf "$RAM_P"; mkdir -p "$RAM_P"
AP5=(CODESCOUT_GATE_RAM_SLOTS=5 CODESCOUT_GATE_RAM_INCR_SLOTS=3)
ap_owner() { mkdir -p "$RAM_P/slot-$1"; echo "$2" > "$RAM_P/slot-$1/.codescout-lessee"; touch -d "$3" "$RAM_P/slot-$1/.codescout-lessee"; }
ap_owner 1 /other/a "1 hour ago"; ap_owner 2 /other/b "3 hours ago"; ap_owner 3 "$CHECKOUT" "1 minute ago"
eq "AP5 the slot of this checkout wins over older ones" "$(ap_run ap5a "${AP5[@]}" -- cargo test --lib)" "slot-3 <unset> line-tables-only"
if hold_lock ap5 "$RAM_P/slot-3.lock"; then
    eq "AP5 with it held, the slot leased longest ago" "$(ap_run ap5b "${AP5[@]}" -- cargo test --lib)" "slot-2 <unset> line-tables-only"
else
    no "the AP5 holder took its lock" "it never did"
fi
rm -f "$WORK/hold-ap5"; wait_free "$RAM_P/slot-3.lock"
if hold_lock ap5c "$RAM_P/slot-0.lock"; then
    eq "AP5 a clippy run takes the other plain slot, not an incremental one" "$(ap_run ap5c "${AP5[@]}" -- cargo clippy)" "slot-4 0 line-tables-only"
else
    no "the AP5 holder of slot 0 took its lock" "it never did"
fi
rm -f "$WORK/hold-ap5c"; wait_free "$RAM_P/slot-0.lock"
eq "AP5 INCR_SLOTS=0: no incremental slot" "$(ap_run ap5d CODESCOUT_GATE_RAM_INCR_SLOTS=0 -- cargo test --lib)" "$AN_PLAIN"
ram_cfg

echo "AQ. the RAM tier follows the real memory: idle slots go first, and a busy tier is waited for"
RAM_X="$WORK/ram-aq"; RAM_U="$RAM_X"; POOL="$WORK/pool-aq"; x_fresh; ram_src /dev/zram1; rm -f "$WORK/df-cap"
ram_cfg "CODESCOUT_GATE_RAM_POOL=$RAM_X"
# A meminfo that rises by 2 GiB for each slot that is gone, from <base> MiB with slots 1 to 3 in place.
aq_mem() { # aq_mem <base MiB>: a sync stub writes the file again, as the kernel would after the discard
    mkdir -p "$WORK/bin-aq"
    cat > "$WORK/bin-aq/sync" <<AQ
#!/usr/bin/env bash
gone=0; for n in 1 2 3; do [ -d "$RAM_X/slot-\$n" ] || gone=\$((gone + 1)); done
echo "MemAvailable: \$((($1 + gone * 2048) * 1024)) kB" > "$WORK/meminfo-aq"
AQ
    chmod +x "$WORK/bin-aq/sync"; "$WORK/bin-aq/sync"
}
AQ=(PATH="$WORK/bin-aq:$T_PATH" CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-aq" CODESCOUT_GATE_RAM_MMSTAT="$WORK/mmstat-20g" CODESCOUT_GATE_RAM_SLOTS=4)
aq_slots() { x_slot 1 '-30 minutes'; x_slot 2 '-40 minutes'; x_slot 3 '-20 minutes'; }
aq_left()  { local n; for n in 0 1 2 3; do [ ! -d "$RAM_X/slot-$n" ] || printf '%s ' "$n"; done; }
aq_slots; aq_mem 9000
x_run aq1 "${AQ[@]}"
eq "AQ1 under the floor the evictor empties the oldest slots, and stops above it" "$(aq_left)" "3 "
eq "AQ1 with one line for each" "$(x_lines aq1)" "2"
x_fresh; aq_slots; aq_mem 11000
t_run aq2 "${AQ[@]}" "${U_KNOBS[@]}" CODESCOUT_GATE_RAM_INCR_SLOTS=0 bash "$WITH" sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-aq2"
eq "AQ2 a lease under the floor empties the oldest idle slot and takes a RAM slot" "$(s_target aq2)" "$RAM_X/slot-0"
eq "AQ2 and leaves the others" "$(aq_left)" "0 1 3 "
# AQ3: the tier is busy, then free: the run waits and stays in RAM.
x_fresh; mkdir -p "$RAM_X/slot-0"
AQ3=("${T_OK[@]}" CODESCOUT_GATE_RAM_SLOTS=1 CODESCOUT_GATE_POOL_POLL_S=1)
if hold_lock aq3 "$RAM_X/slot-0.lock"; then
    ( sleep 2; rm -f "$WORK/hold-aq3" ) &
    t_run aq3 "${AQ3[@]}" CODESCOUT_GATE_RAM_WAIT_S=30 bash "$WITH" sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-aq3"
    eq "AQ3 a run that finds every RAM slot held waits for one" "$(s_target aq3)" "$RAM_X/slot-0"
    eq "AQ3 and says so once" "$(grep -c 'RAM tier busy: all 1 RAM slots are held.*waiting up to 30s' "$WORK/out-aq3")" "1"
    wait_free "$RAM_X/slot-0.lock"
fi
if hold_lock aq4 "$RAM_X/slot-0.lock"; then
    t_run aq4 "${AQ3[@]}" CODESCOUT_GATE_RAM_WAIT_S=2 bash "$WITH" sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-aq4"
    eq "AQ4 when the wait ends the run takes the disk pool" "$(s_target aq4)" "$POOL/slot-0"
    eq "AQ4 and says why" "$(grep -c 'RAM tier skipped: all 1 RAM slots are held' "$WORK/out-aq4")" "1"
    t_release aq4 "$RAM_X/slot-0.lock"
fi
start=$SECONDS; ram_src /dev/nvme0n1p2; rm -rf "$POOL"
t_run aq4b "${AQ3[@]}" CODESCOUT_GATE_RAM_WAIT_S=30 bash "$WITH" sh -c 'echo "$CARGO_TARGET_DIR" > "$1"' _ "$WORK/tdir-aq4b"
eq "AQ4 a tier that is broken, not busy, is not waited for" "$(s_target aq4b):$([ $((SECONDS - start)) -lt 15 ] && echo soon || echo late)" "$POOL/slot-0:soon"
ram_src /dev/zram1
ram_cfg

echo "AR. the defaults are a share of the RAM of the machine, and a local value wins"
RAM_X="$WORK/ram-ar"; POOL="$WORK/pool-ar"; ram_src /dev/zram1; rm -f "$WORK/df-cap"
# ar_cfg <MemTotal GiB, or none> [VAR=value ...] — "<slots> <incremental slots> <floor> <one build: the turn is taken?>"
ar_cfg() {
    local gib="$1"; shift
    echo "MemAvailable: 67108864 kB" > "$WORK/meminfo-ar"
    [ "$gib" = none ] || echo "MemTotal: $((gib * 1048576)) kB" >> "$WORK/meminfo-ar"
    scrub_ram_env
    env "${SCRUB[@]}" HOME="$WORK/home" CODESCOUT_GATE_POOL="$POOL" CODESCOUT_GATE_RAM_POOL="$RAM_X" \
        CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-ar" "$@" bash -c '. "$1"; ram_tier_load_config t || echo "$RAM_SKIP"
            gate_turn_take t; echo "$RAM_SLOTS $RAM_INCR_SLOTS $RAM_MEM_FLOOR_MB ${GATE_TURN_FD:+turn}"' _ "$POOLDIR/slot-pool.sh" 2>&1
}
eq "AR1 125 GiB: 6 slots, 4 incremental, a tenth stays free" "$(ar_cfg 125)" "6 4 12800 "
eq "AR1 62 GiB, a 64 GB laptop: 3 slots, a bounded number of builds" "$(ar_cfg 62)" "3 1 6348 turn"
eq "AR1 30 GiB, a 32 GB laptop: no RAM slot, one build at a time" "$(ar_cfg 30)" "0 1 6144 turn"
eq "AR1 46 GiB, a 48 GB machine, is not small" "$(ar_cfg 46)" "2 1 6144 turn"
eq "AR1 a very large machine stays in the range of the slot count" "$(ar_cfg 4000 | cut -d' ' -f1)" "64"
eq "AR2 no readable MemTotal: the fixed defaults" "$(ar_cfg none)" "2 1 12288 "
eq "AR3 a local value wins, and the incremental slots follow the count" \
    "$(ar_cfg 30 CODESCOUT_GATE_RAM_SLOTS=5 CODESCOUT_GATE_RAM_MEM_FLOOR_MB=100 CODESCOUT_GATE_ONE_BUILD=0)" "5 3 100 "
mkdir -p "$WORK/home/.config/codescout"
printf 'CODESCOUT_GATE_ONE_BUILD=0\nCODESCOUT_GATE_RAM_SLOTS=1\n' > "$WORK/home/.config/codescout/gate-pool.env"
eq "AR3 so does a line of the file" "$(ar_cfg 30)" "1 1 6144 "
rm -f "$WORK/home/.config/codescout/gate-pool.env"

echo "AO. CODESCOUT_GATE_ONE_BUILD=1 lets one build run at a time on the machine, and keeps both slots"
ONE=CODESCOUT_GATE_ONE_BUILD=1; NOWAIT=CODESCOUT_GATE_POOL_WAIT_S=0
POOL="$WORK/pool-ao1"; mkdir -p "$POOL"
if hold_lock ao1 "$POOL/turn.lock"; then
    ai_run ao1a; eq "AO1 off by default: a held turn stops nobody" "$?" "0"
    ai_run ao1b $ONE $NOWAIT; eq "AO1 a held turn refuses the run" "$?" "2"
    eq "AO1 and the command did not run" "$(ac_ran ao1b)" "none"
    eq "AO1 and the refusal names the setting" "$(grep -c 'nothing was run.*CODESCOUT_GATE_BUILDS' "$WORK/out-ao1b")" "1"
    run_gate ao1c sid-ao1c $ONE $NOWAIT; eq "AO1 gate.sh takes the same turn" "$?" "2"
    eq "AO1 and ran no lane" "$([ -e "$WORK/seen-ao1c" ] && echo ran || echo none)" "none"
    ai_run ao1d $ONE $NOWAIT CARGO_TARGET_DIR="$WORK/mine-ao"; eq "AO1 a preset CARGO_TARGET_DIR does not go round it" "$?" "2"
    run_gate ao1i sid-ao1i $ONE $NOWAIT CARGO_TARGET_DIR="$WORK/mine-ao"; eq "AO1 nor does it for gate.sh" "$?" "2"
    ac_slot "$POOL/slot-0"
    run_with ao1e $ONE $NOWAIT bash "$WITH" --slot 0 true; eq "AO1 a named slot takes no turn" "$?" "0"
    ai_run ao1f $ONE $NOWAIT CODESCOUT_GATE_TURN="$POOL/turn.lock"; eq "AO1 a run inside the turn does not wait for its parent" "$?" "0"
    ai_run ao1g $ONE $NOWAIT CODESCOUT_GATE_TURN="$WORK/other/turn.lock"; eq "AO1 the turn of another pool is not this one" "$?" "2"
    mkdir -p "$WORK/home/.config/codescout"
    printf '# one build\nCODESCOUT_GATE_ONE_BUILD=1\n' > "$WORK/home/.config/codescout/gate-pool.env"
    ai_run ao1h $NOWAIT; eq "AO1 the line in gate-pool.env turns it on" "$?" "2"
    ai_run ao1j $NOWAIT CODESCOUT_GATE_ONE_BUILD=0; eq "AO1 and the environment wins over the line" "$?" "0"
    rm -f "$WORK/home/.config/codescout/gate-pool.env"
else
    no "the AO1 holder took the turn" "it never did"
fi
rm -f "$WORK/hold-ao1"
# AO2: a real holder is named to the run that waits, and that run goes on when it ends. The slots differ, so the
# second run waited for the turn and not for a slot.
POOL="$WORK/pool-ao2"; : > "$WORK/hold-ao2"
( run_with ao2a $ONE bash "$WITH" sh -c ': > "$1"; while [ -e "$2" ]; do sleep 0.1; done' _ "$WORK/in-ao2" "$WORK/hold-ao2" ) & PIDS+=("$!")
if wait_for "$WORK/in-ao2"; then
    ( run_with ao2b $ONE CODESCOUT_GATE_POOL_WAIT_S=60 CODESCOUT_GATE_POOL_POLL_S=1 bash "$WITH" sh -c ': > "$1"' _ "$WORK/ran-ao2b"; echo "$?" > "$WORK/rc-ao2b" ) & PIDS+=("$!")
    for _ in $(seq 1 100); do grep -q 'one build at a time' "$WORK/out-ao2b" 2>/dev/null && break; sleep 0.1; done
    eq "AO2 the waiting run names the holder" "$(grep -c 'one build at a time.*with-slot.sh pid [0-9]* in .*, no slot held' "$WORK/out-ao2b")" "1"
    eq "AO2 and has not run" "$([ -e "$WORK/ran-ao2b" ] && echo ran || echo none)" "none"
    eq "AO2 and opened no slot" "$([ -e "$POOL/slot-1.lock" ] && echo made || echo none)" "none"
    rm -f "$WORK/hold-ao2"; wait_for "$WORK/rc-ao2b"
    eq "AO2 it runs when the holder ends" "$(cat "$WORK/rc-ao2b" 2>/dev/null)" "0"
else
    no "the AO2 holder started" "it never did"; rm -f "$WORK/hold-ao2"
fi
# AO3: the pool log's watcher outlives nothing: right after a run the turn is free. With the log ON, unlike above.
POOL="$WORK/pool-ao3"
ai_run ao3a $ONE $NOWAIT CODESCOUT_GATE_POOL_LOG="$WORK/log-ao3"; ai_run ao3b $ONE $NOWAIT CODESCOUT_GATE_POOL_LOG="$WORK/log-ao3"
eq "AO3 the turn is free as soon as the run ends" "$?" "0"
eq "AO3 a --lib run still gets the incremental slot 1" "$(an_run ao3c $ONE -- cargo test --lib)" "$AN_INC"
ai_run ao3d CODESCOUT_GATE_ONE_BUILD=yes; eq "AO3 any other value is refused" "$?" "2"
eq "AO3 and the message names the knob" "$(grep -c 'CODESCOUT_GATE_ONE_BUILD must be 1 or 0' "$WORK/out-ao3d")" "1"

# Helper for AO4-AO7: count `.ticket` files currently in `$POOL/turn-queue`.
ao_tickets() { find "$POOL/turn-queue" -maxdepth 1 -name '*.ticket' 2>/dev/null | wc -l | tr -d ' '; }
ao_wait_tickets() {
    local want="$1"
    for _ in $(seq 1 100); do [ "$(ao_tickets)" -ge "$want" ] && return 0; sleep 0.1; done
    return 1
}

# AO4: FIFO queue order: W1 (slower poll) enters first, W2 (faster poll) enters second, and newcomer W3 arrives
# right as H exits (when turn.lock is momentarily free). Order must be strictly W1, W2, W3, with zero leftover tickets.
POOL="$WORK/pool-ao4"; : > "$WORK/hold-ao4"; : > "$WORK/order-ao4"
( run_with ao4h $ONE bash "$WITH" sh -c ': > "$1"; while [ -e "$2" ]; do sleep 0.05; done' _ "$WORK/in-ao4h" "$WORK/hold-ao4" ) & PIDS+=("$!")
if wait_for "$WORK/in-ao4h"; then
    ( run_with ao4w1 $ONE CODESCOUT_GATE_POOL_WAIT_S=60 CODESCOUT_GATE_POOL_POLL_S=2 bash "$WITH" sh -c 'echo W1 >> "$1"; sleep 0.2' _ "$WORK/order-ao4"; echo "$?" > "$WORK/rc-ao4w1" ) & PIDS+=("$!")
    ao_wait_tickets 1 || no "AO4 W1 enqueued its ticket" "ticket never appeared"
    ( run_with ao4w2 $ONE CODESCOUT_GATE_POOL_WAIT_S=60 CODESCOUT_GATE_POOL_POLL_S=1 bash "$WITH" sh -c 'echo W2 >> "$1"; sleep 0.2' _ "$WORK/order-ao4"; echo "$?" > "$WORK/rc-ao4w2" ) & PIDS+=("$!")
    ao_wait_tickets 2 || no "AO4 W2 enqueued its ticket" "second ticket never appeared"
    # Release H and wait until turn.lock is momentarily free, then launch newcomer W3 right away:
    # W3 must NOT jump ahead of queued W1 and W2 on the fast path.
    rm -f "$WORK/hold-ao4"
    for _ in $(seq 1 50); do flock -n "$POOL/turn.lock" true 2>/dev/null && break; sleep 0.05; done
    ( run_with ao4w3 $ONE CODESCOUT_GATE_POOL_WAIT_S=60 CODESCOUT_GATE_POOL_POLL_S=1 bash "$WITH" sh -c 'echo W3 >> "$1"' _ "$WORK/order-ao4"; echo "$?" > "$WORK/rc-ao4w3" ) & PIDS+=("$!")
    wait_for "$WORK/rc-ao4w1"; wait_for "$WORK/rc-ao4w2"; wait_for "$WORK/rc-ao4w3"
    eq "AO4 all three waiters succeeded" "$(cat "$WORK/rc-ao4w1" "$WORK/rc-ao4w2" "$WORK/rc-ao4w3" 2>/dev/null | tr '\n' ',')" "0,0,0,"
    eq "AO4 waiters run strictly in FIFO order (W1 before faster-polling W2 and newcomer W3)" "$(tr '\n' ',' < "$WORK/order-ao4")" "W1,W2,W3,"
    eq "AO4 no ticket files remain after the queue drains" "$(ao_tickets)" "0"
else
    no "the AO4 holder started" "it never did"; rm -f "$WORK/hold-ao4"
fi

# AO5: dead/stale ticket pruning (both manually planted stale tickets and a real SIGKILLed waiter).
POOL="$WORK/pool-ao5"; mkdir -p "$POOL/turn-queue"
: > "$POOL/turn-queue/00000000000000000001-0000000001.ticket"
ai_run ao5a $ONE $NOWAIT
eq "AO5 fast path prunes an unlocked stale ticket and proceeds immediately" "$?" "0"
eq "AO5 and removes the stale ticket file" "$(ao_tickets)" "0"
# Now simulate a real SIGKILLed waiter ahead of a live waiter, plus a planted stale ticket.
: > "$WORK/hold-ao5"
( run_with ao5h $ONE bash "$WITH" sh -c ': > "$1"; while [ -e "$2" ]; do sleep 0.05; done' _ "$WORK/in-ao5h" "$WORK/hold-ao5" ) & PIDS+=("$!")
if wait_for "$WORK/in-ao5h"; then
    # Start a waiter that records its own pid so we can SIGKILL it directly (no trap runs).
    # POLL_S=1 so any orphaned sleep child exits within 1s after SIGKILL.
    ( cd "$WORK/repo" && exec env -u CARGO_TARGET_DIR -u CARGO_HOME "${SCRUB[@]}" HOME="$WORK/home" PATH="$WORK/bin:$PATH" \
        CODESCOUT_GATE_POOL="$POOL" CODESCOUT_GATE_TMP_PREFLIGHT=off $ONE CODESCOUT_GATE_POOL_WAIT_S=60 CODESCOUT_GATE_POOL_POLL_S=1 \
        bash -c 'echo "$$" > "$1"; exec bash "$2" true' _ "$WORK/pid-ao5dead" "$WITH" ) > "$WORK/out-ao5dead" 2>&1 & PIDS+=("$!")
    ao_wait_tickets 1 || no "AO5 doomed waiter enqueued its ticket" "ticket never appeared"
    wait_for "$WORK/pid-ao5dead"
    kill -9 "$(cat "$WORK/pid-ao5dead")" 2>/dev/null || true
    # Plant an older stale ticket as well; wait briefly for kernel to reap fd of the SIGKILLed waiter.
    : > "$POOL/turn-queue/00000000000000000002-0000000002.ticket"
    sleep 0.1
    ( run_with ao5live $ONE CODESCOUT_GATE_POOL_WAIT_S=60 CODESCOUT_GATE_POOL_POLL_S=1 bash "$WITH" sh -c ': > "$1"' _ "$WORK/ran-ao5live"; echo "$?" > "$WORK/rc-ao5live" ) & PIDS+=("$!")
    rm -f "$WORK/hold-ao5"
    wait_for "$WORK/rc-ao5live"
    eq "AO5 live waiter is not blocked by a SIGKILLed waiter or stale ticket" "$(cat "$WORK/rc-ao5live" 2>/dev/null)" "0"
    eq "AO5 and the live waiter ran its command" "$([ -e "$WORK/ran-ao5live" ] && echo ran || echo none)" "ran"
    eq "AO5 both dead tickets were pruned" "$(ao_tickets)" "0"
else
    no "the AO5 holder started" "it never did"; rm -f "$WORK/hold-ao5"
fi

# AO6: holder-change reporting during wait: H1 holds turn, H2 queues first, W queues second.
# When H1 hands off to H2, W prints a second line naming H2 and its updated queue position,
# and stderr stays intact for the command once it runs.
POOL="$WORK/pool-ao6"; mkdir -p "$WORK/h1-dir" "$WORK/h2-dir"
: > "$WORK/hold-ao6-h1"; : > "$WORK/hold-ao6-h2"
( WITH_CWD="$WORK/h1-dir" run_with ao6h1 $ONE bash "$WITH" sh -c ': > "$1"; while [ -e "$2" ]; do sleep 0.05; done' _ "$WORK/in-ao6-h1" "$WORK/hold-ao6-h1" ) & PIDS+=("$!")
if wait_for "$WORK/in-ao6-h1"; then
    ( WITH_CWD="$WORK/h2-dir" run_with ao6h2 $ONE CODESCOUT_GATE_POOL_WAIT_S=60 CODESCOUT_GATE_POOL_POLL_S=1 bash "$WITH" sh -c ': > "$1"; while [ -e "$2" ]; do sleep 0.05; done' _ "$WORK/in-ao6-h2" "$WORK/hold-ao6-h2" ) & PIDS+=("$!")
    ao_wait_tickets 1 || no "AO6 H2 enqueued" "ticket never appeared"
    ( run_with ao6w $ONE CODESCOUT_GATE_POOL_WAIT_S=60 CODESCOUT_GATE_POOL_POLL_S=1 bash "$WITH" sh -c 'echo ao6-stderr-alive >&2; : > "$1"' _ "$WORK/ran-ao6w"; echo "$?" > "$WORK/rc-ao6w" ) & PIDS+=("$!")
    for _ in $(seq 1 100); do grep -q 'one build at a time' "$WORK/out-ao6w" 2>/dev/null && break; sleep 0.1; done
    eq "AO6 initial waiting line names queue position and H1" "$(grep -c "one build at a time.*queue position 2, 1 older run(s) queued; last holder: .*$WORK/h1-dir.*no slot held" "$WORK/out-ao6w")" "1"
    rm -f "$WORK/hold-ao6-h1"
    wait_for "$WORK/in-ao6-h2" || no "AO6 H2 took the turn" "H2 never started"
    for _ in $(seq 1 100); do grep -q "turn is now held by .*$WORK/h2-dir" "$WORK/out-ao6w" 2>/dev/null && break; sleep 0.1; done
    eq "AO6 holder change prints an update line naming H2 and queue position 1" "$(grep -c "still waiting (.*queue position 1): turn is now held by .*$WORK/h2-dir" "$WORK/out-ao6w")" "1"
    eq "AO6 initial line is not repeated" "$(grep -c 'one build at a time' "$WORK/out-ao6w")" "1"
    rm -f "$WORK/hold-ao6-h2"
    wait_for "$WORK/rc-ao6w"
    eq "AO6 W proceeds after H2 finishes" "$(cat "$WORK/rc-ao6w" 2>/dev/null)" "0"
    eq "AO6 stderr stays intact after waiting in queue" "$(grep -c '^ao6-stderr-alive$' "$WORK/out-ao6w")" "1"
else
    no "the AO6 H1 holder started" "it never did"; rm -f "$WORK/hold-ao6-h1" "$WORK/hold-ao6-h2"
fi

# AO7: timeout cleanup, signal cleanup (both caller-trap and default-signal branches), promptness,
# no orphan sleep, $? preservation in EXIT trap, and returning caller TERM trap.
POOL="$WORK/pool-ao7"; mkdir -p "$POOL"; : > "$WORK/hold-ao7"
if hold_lock ao7 "$POOL/turn.lock"; then
    run_with ao7to $ONE CODESCOUT_GATE_POOL_WAIT_S=1 CODESCOUT_GATE_POOL_POLL_S=1 bash "$WITH" true
    eq "AO7 timed-out waiter exits 2" "$?" "2"
    eq "AO7 refusal mentions nothing was run" "$(grep -c 'nothing was run.*CODESCOUT_GATE_BUILDS' "$WORK/out-ao7to")" "1"
    eq "AO7 the first in line gives up at twice the limit, and names the setting that raises it" \
        "$(grep -c 'after 2s .*nothing was run.*raise CODESCOUT_GATE_POOL_WAIT_S (now 1)' "$WORK/out-ao7to")" "1"
    eq "AO7 timed-out waiter cleans up its ticket file" "$(ao_tickets)" "0"

    # 1. Caller EXIT + exiting TERM trap: prompt exit (<5s), $? preserved as 143 in EXIT trap, no orphan sleep.
    AO7_POOLSH="$(dirname "$GATE")/slot-pool.sh"
    ( env -u CODESCOUT_GATE_TURN CODESCOUT_GATE_ONE_BUILD=1 CODESCOUT_GATE_POOL="$POOL" \
        CODESCOUT_GATE_POOL_WAIT_S=60 CODESCOUT_GATE_POOL_POLL_S=30 CODESCOUT_GATE_POOL_LOG=off \
        bash -eu -c '
            OUT_FILE="$1"
            trap '\''echo "caller-exit:$?" > "$OUT_FILE"'\'' EXIT
            trap '\''exit 143'\'' TERM
            echo "$$" > "$2"
            . "$3"
            gate_turn_take ao7sig
        ' _ "$WORK/trap-ao7sig" "$WORK/pid-ao7sig" "$AO7_POOLSH" ) > "$WORK/out-ao7sig" 2>&1 &
    AO7_SIG_BG=$!; PIDS+=("$AO7_SIG_BG")
    ao_wait_tickets 1 || no "AO7 signal waiter enqueued" "ticket never appeared"
    wait_for "$WORK/pid-ao7sig"
    AO7_SIG_PID=$(cat "$WORK/pid-ao7sig")
    # Capture the background sleep child PID before sending SIGTERM so we can verify it is cleaned up.
    AO7_SLEEP_PID=""
    for _ in $(seq 1 30); do AO7_SLEEP_PID=$(pgrep -P "$AO7_SIG_PID" sleep 2>/dev/null | head -n 1 || true); [ -n "$AO7_SLEEP_PID" ] && break; sleep 0.05; done
    AO7_T0=$SECONDS
    kill -TERM "$AO7_SIG_PID" 2>/dev/null || true
    wait "$AO7_SIG_BG"; AO7_SIG_RC=$?
    AO7_ELAPSED=$((SECONDS - AO7_T0))
    eq "AO7 SIGTERM exits with caller TERM trap status 143" "$AO7_SIG_RC" "143"
    eq "AO7 SIGTERM interrupts wait promptly (<5s)" "$([ "$AO7_ELAPSED" -lt 5 ] && echo prompt || echo "slow:${AO7_ELAPSED}s")" "prompt"
    eq "AO7 SIGTERM cleans up the ticket file" "$(ao_tickets)" "0"
    eq "AO7 caller EXIT trap ran and observed exact \$?=143 under set -e" "$(cat "$WORK/trap-ao7sig" 2>/dev/null)" "caller-exit:143"
    sleep 0.1
    eq "AO7 no orphan sleep child remains after SIGTERM" "$([ -n "$AO7_SLEEP_PID" ] && kill -0 "$AO7_SLEEP_PID" 2>/dev/null && echo alive || echo gone)" "gone"

    # 2. Default-signal branch (no caller TERM trap, via with-slot.sh): prompt exit, ticket cleaned, no orphan sleep.
    ( cd "$WORK/repo" && exec env -u CARGO_TARGET_DIR -u CARGO_HOME -u CODESCOUT_GATE_TURN "${SCRUB[@]}" \
        HOME="$WORK/home" PATH="$WORK/bin:$PATH" CODESCOUT_GATE_POOL="$POOL" CODESCOUT_GATE_TMP_PREFLIGHT=off \
        $ONE CODESCOUT_GATE_POOL_WAIT_S=60 CODESCOUT_GATE_POOL_POLL_S=10 \
        bash -c 'echo "$$" > "$1"; exec bash "$2" true' _ "$WORK/pid-ao7def" "$WITH" ) > "$WORK/out-ao7def" 2>&1 &
    AO7_DEF_BG=$!; PIDS+=("$AO7_DEF_BG")
    ao_wait_tickets 1 || no "AO7 default-signal waiter enqueued" "ticket never appeared"
    wait_for "$WORK/pid-ao7def"
    AO7_DEF_PID=$(cat "$WORK/pid-ao7def")
    AO7_DEF_SLEEP=""
    for _ in $(seq 1 30); do AO7_DEF_SLEEP=$(pgrep -P "$AO7_DEF_PID" sleep 2>/dev/null | head -n 1 || true); [ -n "$AO7_DEF_SLEEP" ] && break; sleep 0.05; done
    AO7_T0=$SECONDS
    kill -TERM "$AO7_DEF_PID" 2>/dev/null || true
    wait "$AO7_DEF_BG"; AO7_DEF_RC=$?
    AO7_ELAPSED=$((SECONDS - AO7_T0))
    eq "AO7 default-signal SIGTERM exits with 143 (signal 15)" "$AO7_DEF_RC" "143"
    eq "AO7 default-signal SIGTERM interrupts promptly (<5s)" "$([ "$AO7_ELAPSED" -lt 5 ] && echo prompt || echo "slow:${AO7_ELAPSED}s")" "prompt"
    eq "AO7 default-signal SIGTERM cleans up its ticket file" "$(ao_tickets)" "0"
    sleep 0.1
    eq "AO7 default-signal SIGTERM leaves no orphan sleep child" "$([ -n "$AO7_DEF_SLEEP" ] && kill -0 "$AO7_DEF_SLEEP" 2>/dev/null && echo alive || echo gone)" "gone"

    # 3. Returning caller TERM trap: ticket stays live, wait loop resumes and wins once holder releases.
    ( env -u CODESCOUT_GATE_TURN CODESCOUT_GATE_ONE_BUILD=1 CODESCOUT_GATE_POOL="$POOL" \
        CODESCOUT_GATE_POOL_WAIT_S=60 CODESCOUT_GATE_POOL_POLL_S=1 CODESCOUT_GATE_POOL_LOG=off \
        bash -u -c '
            TERM_FILE="$1"; EXIT_FILE="$2"
            trap '\''echo got-term >> "$TERM_FILE"'\'' TERM
            trap '\''echo "caller-ok:$?" > "$EXIT_FILE"'\'' EXIT
            echo "$$" > "$3"
            . "$4"
            gate_turn_take ao7ret
        ' _ "$WORK/term-ao7ret" "$WORK/trap-ao7ret" "$WORK/pid-ao7ret" "$AO7_POOLSH" ) > "$WORK/out-ao7ret" 2>&1 &
    AO7_RET_BG=$!; PIDS+=("$AO7_RET_BG")
    ao_wait_tickets 1 || no "AO7 returning-trap waiter enqueued" "ticket never appeared"
    wait_for "$WORK/pid-ao7ret"
    kill -TERM "$(cat "$WORK/pid-ao7ret")" 2>/dev/null || true
    wait_for "$WORK/term-ao7ret"
    eq "AO7 returning TERM trap fired" "$(cat "$WORK/term-ao7ret" 2>/dev/null)" "got-term"
    eq "AO7 ticket stays alive after returning TERM trap" "$(ao_tickets)" "1"
    rm -f "$WORK/hold-ao7"
    wait "$AO7_RET_BG"
    eq "AO7 waiter still succeeds after returning TERM trap when holder ends" "$?" "0"
    eq "AO7 caller EXIT trap stays intact after gate_turn_take returns 0 (saw \$?=0)" "$(cat "$WORK/trap-ao7ret" 2>/dev/null)" "caller-ok:0"
    eq "AO7 no tickets remain" "$(ao_tickets)" "0"
else
    no "the AO7 holder took the turn" "it never did"; rm -f "$WORK/hold-ao7"
fi

# AO10: a run that is first in line keeps its place when the limit ends, up to twice the limit; one behind it gives up
# at the limit. W2 starts after W1 with the same limit, so its refusal shows that W1 is past the limit too.
POOL="$WORK/pool-ao10"; : > "$WORK/hold-ao10"
( run_with ao10h $ONE bash "$WITH" sh -c ': > "$1"; while [ -e "$2" ]; do sleep 0.05; done' _ "$WORK/in-ao10h" "$WORK/hold-ao10" ) & PIDS+=("$!")
if wait_for "$WORK/in-ao10h"; then
    ( run_with ao10w1 $ONE CODESCOUT_GATE_POOL_WAIT_S=5 CODESCOUT_GATE_POOL_POLL_S=1 bash "$WITH" sh -c ': > "$1"' _ "$WORK/ran-ao10w1"; echo "$?" > "$WORK/rc-ao10w1" ) & PIDS+=("$!")
    ao_wait_tickets 1 || no "AO10 W1 enqueued" "ticket never appeared"
    ( run_with ao10w2 $ONE CODESCOUT_GATE_POOL_WAIT_S=5 CODESCOUT_GATE_POOL_POLL_S=1 bash "$WITH" true; echo "$?" > "$WORK/rc-ao10w2" ) & PIDS+=("$!")
    wait_for "$WORK/rc-ao10w2"; sleep 1.5
    eq "AO10 the run behind gives up at the limit" "$(cat "$WORK/rc-ao10w2" 2>/dev/null)" "2"
    eq "AO10 and its refusal names the setting" "$(grep -c '1 older run(s) still ahead in queue after 5s.*nothing was run.*raise CODESCOUT_GATE_POOL_WAIT_S (now 5)' "$WORK/out-ao10w2")" "1"
    eq "AO10 the first in line still waits past the limit" "$([ -e "$WORK/rc-ao10w1" ] && echo gone || echo waiting)/$(ao_tickets)" "waiting/1"
    rm -f "$WORK/hold-ao10"; wait_for "$WORK/rc-ao10w1"
    eq "AO10 and runs when the holder ends" "$(cat "$WORK/rc-ao10w1" 2>/dev/null)/$([ -e "$WORK/ran-ao10w1" ] && echo ran || echo none)" "0/ran"
    eq "AO10 the waiting lines name both limits" "$(grep -c 'waiting up to 10s for' "$WORK/out-ao10w1")/$(grep -c 'waiting up to 5s, or 10s once first in line' "$WORK/out-ao10w2")" "1/1"
else
    no "the AO10 holder started" "it never did"; rm -f "$WORK/hold-ao10"
fi

# AO8: sccache_server_start closes SLOT_FD and GATE_TURN_FD so a spawned sccache daemon cannot inherit or hold them,
# and also works cleanly under `set -u` when neither fd variable is set.
POOL="$WORK/pool-ao8"; mkdir -p "$POOL" "$WORK/ao8-bin"
cat > "$WORK/ao8-bin/sccache" <<'EOF'
#!/usr/bin/env bash
out="${AO8_SEEN:?}"
found=""
for f in /proc/self/fd/*; do
    t=$(readlink "$f" 2>/dev/null || true)
    case "$t" in
        */slot-0.lock|*/turn.lock) found="${found}${found:+,}$(basename "$t")" ;;
    esac
done
echo "${found:-clean}" >> "$out"
exit 0
EOF
chmod +x "$WORK/ao8-bin/sccache"
AO8_POOLSH="$(dirname "$GATE")/slot-pool.sh"
: > "$WORK/ao8-seen"
# Test both writable log branch and unwritable log branch while holding SLOT_FD and GATE_TURN_FD.
PATH="$WORK/ao8-bin:$PATH" AO8_SEEN="$WORK/ao8-seen" bash -u -c '
    . "$1"
    exec {SLOT_FD}>"$2/slot-0.lock"; flock -n "$SLOT_FD"
    exec {GATE_TURN_FD}>"$2/turn.lock"; flock -n "$GATE_TURN_FD"
    SCCACHE_ERROR_LOG="$2/sccache.log" sccache_server_start
    SCCACHE_ERROR_LOG="$2/no-such-dir/sccache.log" sccache_server_start
    # Parent still holds both locks after sccache_server_start returns.
    flock -n "$2/slot-0.lock" true; s_rc=$?
    flock -n "$2/turn.lock" true; t_rc=$?
    echo "parent=$s_rc,$t_rc" >> "$AO8_SEEN"
' _ "$AO8_POOLSH" "$POOL"
eq "AO8 sccache_server_start closes SLOT_FD and GATE_TURN_FD in both log branches while parent keeps locks" \
    "$(tr '\n' ';' < "$WORK/ao8-seen")" "clean;clean;parent=1,1;"
: > "$WORK/ao8-unset"
PATH="$WORK/ao8-bin:$PATH" AO8_SEEN="$WORK/ao8-unset" bash -u -c '
    . "$1"
    unset SLOT_FD GATE_TURN_FD
    SCCACHE_ERROR_LOG="$2/sccache.log" sccache_server_start
' _ "$AO8_POOLSH" "$POOL"
eq "AO8 sccache_server_start works under set -u with SLOT_FD and GATE_TURN_FD unset" \
    "$(cat "$WORK/ao8-unset" 2>/dev/null)" "clean"

# AO9: SIGSTOPped head waiter is bypassed once stale (without unlinking its ticket) and still runs on SIGCONT;
# queued POOL_WAIT_S=0 refusal reports queued count; abandoned .tmp.* files are pruned.
POOL="$WORK/pool-ao9"; mkdir -p "$POOL/turn-queue"
: > "$POOL/turn-queue/.tmp.99999.1"
touch -d '10 seconds ago' "$POOL/turn-queue/.tmp.99999.1"
ai_run ao9tmp $ONE $NOWAIT
eq "AO9 uncontended run succeeds and prunes stale .tmp.* files" "$?/$([ -e "$POOL/turn-queue/.tmp.99999.1" ] && echo kept || echo gone)" "0/gone"

: > "$WORK/hold-ao9"
( run_with ao9h $ONE bash "$WITH" sh -c ': > "$1"; while [ -e "$2" ]; do sleep 0.05; done' _ "$WORK/in-ao9h" "$WORK/hold-ao9" ) & PIDS+=("$!")
if wait_for "$WORK/in-ao9h"; then
    # Start head waiter W_stop, wait for its ticket, then pause it with SIGSTOP.
    ( cd "$WORK/repo" && exec env -u CARGO_TARGET_DIR -u CARGO_HOME -u CODESCOUT_GATE_TURN "${SCRUB[@]}" \
        HOME="$WORK/home" PATH="$WORK/bin:$PATH" CODESCOUT_GATE_POOL="$POOL" CODESCOUT_GATE_TMP_PREFLIGHT=off \
        $ONE CODESCOUT_GATE_POOL_WAIT_S=60 CODESCOUT_GATE_POOL_POLL_S=1 CODESCOUT_GATE_TURN_STALE_S=1 \
        bash -c 'echo "$$" > "$1"; exec bash "$2" sh -c ": > \"\$1\"" _ "$3"' _ "$WORK/pid-ao9stop" "$WITH" "$WORK/ran-ao9stop" ) > "$WORK/out-ao9stop" 2>&1 &
    AO9_STOP_BG=$!; PIDS+=("$AO9_STOP_BG")
    ao_wait_tickets 1 || no "AO9 W_stop enqueued" "ticket never appeared"
    wait_for "$WORK/pid-ao9stop"
    # While W_stop is still fresh and queued, verify POOL_WAIT_S=0 refusal names queued count (I3).
    ai_run ao9nowait $ONE $NOWAIT
    eq "AO9 queued NOWAIT refusal exits 2" "$?" "2"
    eq "AO9 queued NOWAIT refusal reports older queued runs" "$(grep -c '1 older run(s) are already queued.*nothing was run.*CODESCOUT_GATE_BUILDS' "$WORK/out-ao9nowait")" "1"
    # Freeze W_stop with SIGSTOP so its heartbeat stops updating.
    AO9_STOP_PID=$(cat "$WORK/pid-ao9stop")
    kill -STOP "$AO9_STOP_PID" 2>/dev/null || true
    # Enqueue live waiter behind W_stop with stale cutoff 1s, then release holder H.
    ( run_with ao9live $ONE CODESCOUT_GATE_POOL_WAIT_S=60 CODESCOUT_GATE_POOL_POLL_S=1 CODESCOUT_GATE_TURN_STALE_S=1 \
        bash "$WITH" sh -c ': > "$1"' _ "$WORK/ran-ao9live"; echo "$?" > "$WORK/rc-ao9live" ) & PIDS+=("$!")
    rm -f "$WORK/hold-ao9"
    wait_for "$WORK/rc-ao9live"
    eq "AO9 live waiter bypasses SIGSTOPped head waiter once stale" "$(cat "$WORK/rc-ao9live" 2>/dev/null)" "0"
    eq "AO9 live waiter ran its command" "$([ -e "$WORK/ran-ao9live" ] && echo ran || echo none)" "ran"
    eq "AO9 stopped waiter's ticket was NOT unlinked while bypassed" "$(ao_tickets)" "1"
    eq "AO9 stopped waiter has not run yet" "$([ -e "$WORK/ran-ao9stop" ] && echo ran || echo none)" "none"
    # Resume W_stop with SIGCONT; it refreshes its ticket, takes turn.lock, and cleans up.
    kill -CONT "$AO9_STOP_PID" 2>/dev/null || true
    wait "$AO9_STOP_BG"
    eq "AO9 resumed waiter succeeds after SIGCONT" "$?" "0"
    eq "AO9 resumed waiter ran its command" "$([ -e "$WORK/ran-ao9stop" ] && echo ran || echo none)" "ran"
    eq "AO9 no tickets remain after resumed waiter finishes" "$(ao_tickets)" "0"
else
    no "the AO9 holder started" "it never did"; rm -f "$WORK/hold-ao9"
fi

echo "AS. a mid-size machine runs two builds at a time, a third with memory to spare, and keeps a tree per checkout"
# 2026-12-30, a laptop with 54 GiB: every run waited for one of 2 slots with no order (11 of 31 were overtaken), and the
# incremental slot changed checkout in each of its 15 leases.
as_mem() { printf 'MemTotal: %s kB\nMemAvailable: %s kB\n' "$((54 * 1048576))" "$(($1 * 1048576))" > "$WORK/meminfo-as$1"; echo "CODESCOUT_GATE_RAM_MEMINFO=$WORK/meminfo-as$1"; }
MID="$(as_mem 20)"; ROOMY="$(as_mem 40)"
POOL="$WORK/pool-as1"; mkdir -p "$POOL"
if hold_lock as1a "$POOL/turn.lock"; then
    ai_run as1a "$MID" $NOWAIT; eq "AS1 one build runs: the second goes on" "$?" "0"
    if hold_lock as1b "$POOL/turn-1.lock"; then
        ai_run as1b "$MID" $NOWAIT; eq "AS1 two run: the third is refused" "$?" "2"
        eq "AS1 and the refusal names the setting" "$(grep -c 'nothing was run.*CODESCOUT_GATE_BUILDS' "$WORK/out-as1b")" "1"
        ai_run as1c "$ROOMY" $NOWAIT; eq "AS1 with 40 GiB free the third runs" "$?" "0"
        ai_run as1d "$ROOMY" $NOWAIT CODESCOUT_GATE_BUILDS=2; eq "AS1 a count that was set has no extra build" "$?" "2"
        ai_run as1e "$MID" $NOWAIT CODESCOUT_GATE_BUILDS=3; eq "AS1 CODESCOUT_GATE_BUILDS=3 admits a third" "$?" "0"
        ai_run as1f "$MID" $NOWAIT CODESCOUT_GATE_BUILDS=0; eq "AS1 0 takes the bound off" "$?" "0"
        ai_run as1g "$MID" $NOWAIT $ONE CODESCOUT_GATE_BUILDS=3; eq "AS1 the new setting wins over the old one" "$?" "0"
        ai_run as1h "$MID" $NOWAIT CODESCOUT_GATE_TURN="$POOL/turn.lock"; eq "AS1 a run inside a turn does not wait" "$?" "0"
        ( run_with as1w "$MID" CODESCOUT_GATE_POOL_WAIT_S=60 CODESCOUT_GATE_POOL_POLL_S=1 bash "$WITH" sh -c ': > "$1"' _ "$WORK/ran-as1w"; echo "$?" > "$WORK/rc-as1w" ) & PIDS+=("$!")
        ao_wait_tickets 1 || no "AS1 the waiter enqueued" "ticket never appeared"
        rm -f "$WORK/hold-as1b"; wait_for "$WORK/rc-as1w"
        eq "AS1 the waiter takes the second permit when it is free" "$(cat "$WORK/rc-as1w" 2>/dev/null)$([ -e "$WORK/ran-as1w" ] && echo ran)" "0ran"
    else
        no "the AS1 holder of the second permit took it" "it never did"
    fi
else
    no "the AS1 holder of the first permit took it" "it never did"
fi
rm -f "$WORK/hold-as1a" "$WORK/hold-as1b"
# The count decides, not the number of the permit: the extra one is held and a plain one is free.
POOL="$WORK/pool-as1x"; mkdir -p "$POOL"
if hold_lock as1x "$POOL/turn-1.lock" && hold_lock as1y "$POOL/turn-2.lock"; then
    ai_run as1x "$MID" $NOWAIT; eq "AS1 the extra build still runs: a free plain permit needs the memory too" "$?" "2"
    ai_run as1y "$ROOMY" $NOWAIT; eq "AS1 and is taken with 40 GiB free" "$?" "0"
    rm -f "$WORK/hold-as1y"; for _ in $(seq 1 50); do flock -n "$POOL/turn-2.lock" true && break; sleep 0.1; done
    ai_run as1z "$MID" $NOWAIT; eq "AS1 once the extra build ended it is a second build" "$?" "0"
else
    no "the AS1 holders of permits 1 and 2 took them" "one never did"
fi
rm -f "$WORK/hold-as1x" "$WORK/hold-as1y"
ai_run as1i CODESCOUT_GATE_BUILDS=two; eq "AS1 a bad count exits 2" "$?" "2"
eq "AS1 and the message names the setting" "$(grep -c 'CODESCOUT_GATE_BUILDS must be' "$WORK/out-as1i")" "1"
# AS2: which tree a run takes.
POOL="$WORK/pool-as2"
git init -q "$WORK/as-b"; git init -q "$WORK/as-c"
as_cwd() { local d="$1"; shift; WITH_CWD="$d" an_run "$@"; }
eq "AS2 a first run takes tree 1, incremental, whatever its command" "$(an_run as2a "$MID" -- cargo clippy)" "$AN_INC"
eq "AS2 another checkout takes the next tree" "$(as_cwd "$WORK/as-b" as2b "$MID" -- cargo test --lib)" "slot-2 <unset> line-tables-only"
eq "AS2 the first checkout comes back to its own" "$(an_run as2c "$MID" -- cargo test --test x)" "$AN_INC"
eq "AS2 and so does the second" "$(as_cwd "$WORK/as-b" as2d "$MID" -- cargo test --lib)" "slot-2 <unset> line-tables-only"
eq "AS2 the free tree 2 is not reclaimed as a leftover" "$([ -d "$POOL/slot-2" ] && echo kept)" "kept"
touch -d '-1 hour' "$POOL/slot-1/.codescout-lessee"; cp "$POOL/slot-1/.codescout-lessee" "$WORK/as-own"
mkdir -p "$POOL/slot-3"; cat "$WORK/as-own" > "$POOL/slot-3/.codescout-lessee"
eq "AS2 a checkout with two trees takes the newer one" "$(an_run as2h "$MID" -- cargo test --lib)" "slot-3 <unset> line-tables-only"
eq "AS2 and stays on it" "$(an_run as2i "$MID" -- cargo test --lib)" "slot-3 <unset> line-tables-only"
rm -rf "$POOL/slot-3"
run_gate as2e sid-as2e "$MID"; eq "AS2 gate.sh takes tree 0" "$(first_seen as2e)" "$POOL/slot-0"
eq "AS2 with every tree used, a new checkout takes the one leased longest ago" "$(
    for n in 3 4 5 6 7; do mkdir -p "$POOL/slot-$n"; echo /elsewhere > "$POOL/slot-$n/.codescout-lessee"; done
    touch -d '-2 hours' "$POOL/slot-5/.codescout-lessee"
    as_cwd "$WORK/as-c" as2f "$MID" -- cargo test --lib)" "slot-5 <unset> line-tables-only"
eq "AS2 INCR_SLOT=off: plain slots from 0" "$(an_run as2g "$MID" CODESCOUT_GATE_INCR_SLOT=off -- cargo test --lib)" "$AN_PLAIN"
# Two checkouts wait for the turn together: each reads the trees when its turn comes.
POOL="$WORK/pool-as3"; mkdir -p "$POOL"
as_wait() { ( as_cwd "$1" "$2" "$MID" CODESCOUT_GATE_BUILDS=1 CODESCOUT_GATE_POOL_WAIT_S=60 CODESCOUT_GATE_POOL_POLL_S=1 -- cargo test --lib > "$WORK/tree-$2"; : > "$WORK/done-$2" ) & PIDS+=("$!"); }
if hold_lock as3 "$POOL/turn.lock"; then
    as_wait "$WORK/as-b" as3b; as_wait "$WORK/as-c" as3c
    ao_wait_tickets 2 || no "AS3 both runs enqueued" "a ticket never appeared"
    rm -f "$WORK/hold-as3"; wait_for "$WORK/done-as3b"; wait_for "$WORK/done-as3c"
    eq "AS3 runs that waited together take different trees" "$(cut -d' ' -f1 "$WORK/tree-as3b" "$WORK/tree-as3c" | sort | tr '\n' ' ')" "slot-1 slot-2 "
else
    no "the AS3 holder took the turn" "it never did"
fi

echo "AT. a leased build runs rustc through scripts/slot-bin/rustc-wrapper"
WRAP="$POOLDIR/slot-bin/rustc-wrapper"; mkdir -p "$WORK/bin-at"
printf '#!/usr/bin/env bash\necho "sccache ${CARGO_TARGET_DIR-<unset>} ${CARGO_INCREMENTAL-<unset>} $*"\n' > "$WORK/bin-at/sccache"
printf '#!/usr/bin/env bash\necho "rustc ${RUSTC_BOOTSTRAP-<unset>} $*"\n' > "$WORK/bin-at/rustc"
chmod +x "$WORK/bin-at/sccache" "$WORK/bin-at/rustc"
at_wrap() { env -u CODESCOUT_RUSTC_THREADS -u RUSTC_BOOTSTRAP PATH="$WORK/bin-at:$PATH" CARGO_TARGET_DIR=/t CARGO_INCREMENTAL=0 "$@"; }
eq "AT1 a dependency goes to sccache without the two variables that split its key" \
    "$(at_wrap CODESCOUT_RUSTC_THREADS=8 "$WRAP" rustc --crate-name serde x.rs)" "sccache <unset> <unset> rustc --crate-name serde x.rs"
eq "AT1 the crate codescout gets the parallel frontend, without sccache" \
    "$(at_wrap CODESCOUT_RUSTC_THREADS=8 "$WRAP" rustc --crate-name codescout src/lib.rs)" "rustc 1 --crate-name codescout src/lib.rs -Zthreads=8"
eq "AT1 and not when the threads are off, as in gate.sh" \
    "$(at_wrap "$WRAP" rustc --crate-name codescout src/lib.rs)" "sccache <unset> <unset> rustc --crate-name codescout src/lib.rs"
eq "AT1 a probe with no crate name goes to sccache" "$(at_wrap CODESCOUT_RUSTC_THREADS=8 "$WRAP" rustc -vV)" "sccache <unset> <unset> rustc -vV"
mkdir -p "$WORK/bin-at2"; printf '#!/usr/bin/env bash\necho "${RUSTC_WRAPPER-<unset>} ${CODESCOUT_RUSTC_THREADS-<unset>}" > "$AN_OUT"\n' > "$WORK/bin-at2/cargo"; chmod +x "$WORK/bin-at2/cargo"
at_run() { an_run "$1" PATH="$WORK/bin-at2:$WORK/bin:$PATH" "${@:2}"; }
POOL="$WORK/pool-at2"
eq "AT2 a checkout that names no sccache gets no wrapper" "$(at_run at2a "$MID" -- cargo test)" "<unset> 8"
mkdir -p "$WORK/repo/.cargo"; printf '[build]\nrustc-wrapper = "sccache"\n' > "$WORK/repo/.cargo/config.toml"
eq "AT2 one that names it gets ours" "$(at_run at2b "$MID" -- cargo test)" "$WRAP 8"
eq "AT2 a RUSTC_WRAPPER of the caller wins" "$(at_run at2c "$MID" RUSTC_WRAPPER=mine -- cargo test)" "mine 8"
eq "AT2 CODESCOUT_RUSTC_THREADS of the caller wins" "$(at_run at2d "$MID" CODESCOUT_RUSTC_THREADS=0 -- cargo test)" "$WRAP 0"
eq "AT2 a machine of unknown or small memory keeps the threads off" "$(at_run at2e -- cargo test)" "$WRAP 0"
printf 'MemTotal: %s kB\nMemAvailable: %s kB\n' "$((125 * 1048576))" "$((60 * 1048576))" > "$WORK/meminfo-at125"
eq "AT2 and so does one of 96 GiB and more" "$(at_run at2h CODESCOUT_GATE_RAM_MEMINFO="$WORK/meminfo-at125" -- cargo test)" "$WRAP 0"
eq "AT2 a preset CARGO_TARGET_DIR gets the wrapper too" "$(at_run at2f "$MID" CARGO_TARGET_DIR="$WORK/at-t" -- cargo test)" "$WRAP 8"
eq "AT2 a bad number runs nothing" "$(at_run at2g CODESCOUT_RUSTC_THREADS=x -- cargo test)" "none"
rm -rf "$WORK/repo/.cargo"
# AT3: cargo cannot tell a unit of the parallel frontend from another, so a run without it drops them.
POOL="$WORK/pool-at3"; fixture_p "$POOL/slot-0"; echo "$REPO" > "$POOL/slot-0/.codescout-lessee"; : > "$POOL/slot-0/.codescout-rustc-threads"
run_gate at3 sid-at3
eq "AT3 gate.sh drops the workspace units built with it" "$(grep -c 'evicted .* workspace crates' "$WORK/out-at3")" "1"
eq "AT3 and the mark" "$(state "$POOL/slot-0/.codescout-rustc-threads")" "gone"
eq "AT3 and keeps the dependencies" "$(state "$POOL/slot-0/debug/deps/serde-cccc111122223333.d")" "kept"
# The mark is written by a real lease, by a preset tree and again after a clean; gate.sh drops the units in each.
at_mark() { state "$1/.codescout-rustc-threads"; }
POOL="$WORK/pool-at4"; at_run at4a "$MID" -- cargo test > /dev/null
eq "AT4 a with-slot.sh lease marks its tree" "$(at_mark "$POOL/slot-1")" "kept"
at_run at4b "$MID" CODESCOUT_RUSTC_THREADS=0 -- cargo test > /dev/null
eq "AT4 a run without the threads takes the mark off" "$(at_mark "$POOL/slot-1")" "gone"
T4="$WORK/at4-t"; fixture_p "$T4"; at_run at4c "$MID" CARGO_TARGET_DIR="$T4" -- cargo test > /dev/null
eq "AT4 a preset tree is marked too" "$(at_mark "$T4")" "kept"
run_gate at4d sid-at4d "$MID" CARGO_TARGET_DIR="$T4" CODESCOUT_RUSTC_THREADS=8
eq "AT4 gate.sh in a preset tree drops the units, also with the threads exported" "$(grep -c 'evicted .* workspace crates' "$WORK/out-at4d")$(at_mark "$T4")" "1gone"
eq "AT4 and records no lessee in a tree that had none" "$(state "$T4/.codescout-lessee")" "gone"
eq "AT4 a cargo run in a lease marks the tree again" "$( export CODESCOUT_RUSTC_THREADS=8 SLOT_DIR="$POOL/slot-1"; cd "$WORK/repo" && . "$POOLDIR/slot-pool.sh" && slot_cargo_enter t build 2>/dev/null; at_mark "$SLOT_DIR" )" "kept"

echo
echo "  $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]
