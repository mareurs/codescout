#!/usr/bin/env bash
# Run the light Python lane and the Rust lanes (clippy on the default and the lean feature set, then one test
# lane on default features: a nextest run and a doctest run) in a `target/` LEASED for this run, so the
# lane cannot be corrupted by — or corrupt — another session sharing this checkout.
#
# WHY THIS EXISTS, and why ordering the lanes correctly is not enough.
# `docs/issues/archive/2026-09-14-the-gate-ordering-guarantee-is-false-under-concurrency.md`
#
#   Measured 2026-09-14, with the control that makes it a measurement: cargo holds
#   `target/debug/.cargo-lock` through the BUILD phase (holder pid observed on four
#   consecutive samples) and RELEASES IT BEFORE RUNNING TESTS (no holder, sampled with
#   three `cli_doc` processes alive). So a peer's `--no-default-features` build can
#   replace `target/debug/codescout` inside YOUR OWN lane's run phase, however either
#   session orders its lanes. A peer following the gate perfectly still writes a
#   binary built with a different feature set to the shared path once, mid-sequence. Their
#   compliance cannot help you and neither can yours — which is what makes "provided both lanes actually
#   run" a condition every party satisfies while the guarantee fails.
#
# WHAT THIS DOES NOT TOUCH, deliberately: `cargo rb`. That builds `--release`, and
# `~/.cargo/bin/codescout` is a symlink to `<repo>/target/release/codescout`. Isolating
# the release profile too would point that symlink at a path nothing rebuilds, so the
# live MCP binary would go permanently stale for every session on every profile. The
# gate lanes are isolated; the release loop stays shared and keeps working.
#
# THE POOL, and why a lease rather than a directory per session. The race above lasts one
# RUN, so a slot is held for one run and reused by the next, whichever session starts it:
# keying on the session id left 323G in 17 trees on 2026-09-24 (bug 1da62c896d649aa6).
# The lease lives in scripts/slot-pool.sh, which also bounds the pool on every lease:
# a slot past CODESCOUT_SLOT_CEILING_MB is emptied, and free slots numbered
# CODESCOUT_GATE_POOL_KEEP (default 2) or higher are removed (bug 503fa887ab0ec144), an unnamed lease
# is refused when CODESCOUT_GATE_POOL_MAX (default 2) slots are already held, and a free slot
# whose lessee stamp is older than CODESCOUT_SLOT_IDLE_MIN minutes (default 360, 0 = off) is removed
# (bug e7442516ad9fa057). Why the lock is
# held without `flock -o`, and why only the lock may authorize a removal, is written
# there. This script prints the slot's size and the pool's total when it finishes.
#
# THE PATH IT PRINTS IS LEASED FOR THIS RUN ONLY. Reusing it by hand for a targeted
# `cargo test` writes into a slot another run may hold; scripts/with-slot.sh is the leased
# way to do that, and the line below says so where the path appears (bug
# 097aa5ca2222a91d).
#
# NOT MANDATORY, and that is a real limitation rather than modesty: a session that types
# the four commands directly still shares `target/`, so this is a mechanism for whoever
# runs it and a policy for everyone else. The gate sentence in CLAUDE.md remains the
# canonical statement of WHAT runs, in what order, and is pinned byte-for-byte by
# `claude_md_gate_lists_its_four_commands_in_the_load_bearing_order`.

set -u

CHECK_ONLY=0
CONTEXT=""
EXCLUSIVE=""
while [ "$#" -gt 0 ]; do
    arg="$1"; shift
    case "$arg" in
        --check) [ "$CHECK_ONLY" -eq 0 ] || { echo "gate.sh: repeated --check" >&2; exit 2; }; CHECK_ONLY=1 ;;
        --context|--exclusive-checkout)
            [ "$#" -gt 0 ] && [ -n "$1" ] || { echo "gate.sh: $arg requires an absolute path" >&2; exit 2; }
            case "$1" in /*) ;; *) echo "gate.sh: $arg requires an absolute path" >&2; exit 2 ;; esac
            if [ "$arg" = "--context" ]; then
                [ -z "$CONTEXT" ] || exit 2; CONTEXT="$1"
            else
                [ -z "$EXCLUSIVE" ] || exit 2; EXCLUSIVE="$1"
            fi
            shift ;;
        *) echo "gate.sh: unknown argument $arg" >&2; exit 2 ;;
    esac
done
[ "$CHECK_ONLY" -eq 0 ] || [ -z "$EXCLUSIVE" ] || { echo "gate.sh: conflicting formatter modes" >&2; exit 2; }
ROOT=$(git rev-parse --show-toplevel 2>/dev/null) || { echo "gate.sh: not inside a Git checkout" >&2; exit 2; }
cd "$ROOT" || exit 2
ROOT=$(pwd -P)
SCRIPT_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)
# Where this checkout stands against the integration branch, read BEFORE the lanes run (the tip may move during them).
# docs/RELEASE.md step 1 of § Integrating a Branch: the branch is rebased onto `experiments` (behind 0) and holds
# commits of its own (ahead above 0) when an integration gate runs. A gate run at any other position is a run
# before the rebase, which that section says proves nothing about the tip. `none` when `experiments` or HEAD is
# missing (a fixture, a fresh clone): the reader then cannot call the run an integration candidate.
GATE_BASE=experiments; GATE_BEHIND=none; GATE_AHEAD=none
if gate_pos=$(git -C "$ROOT" rev-list --left-right --count "refs/heads/$GATE_BASE...HEAD" 2>/dev/null); then
    read -r GATE_BEHIND GATE_AHEAD <<<"$gate_pos"
fi
GATE_KIND=linked
[ "$(git -C "$ROOT" rev-parse --git-dir 2>/dev/null)" != "$(git -C "$ROOT" rev-parse --git-common-dir 2>/dev/null)" ] || GATE_KIND=main
gate_dirty_tracked() { echo $(( $(git -C "$ROOT" status --porcelain --untracked-files=no 2>/dev/null | wc -l) )); }
# The full gate runs once per release, on `experiments` (docs/RELEASE.md). Ten of the 13 gates that ran in linked
# worktrees from 2026-12-20 to 2026-12-25 were on a branch's own work, at a median of 28.6 minutes a gate, beside the
# builds of the other sessions. So a branch run is refused, before the formatter and the lease. A clean worktree with
# no commit outside `experiments` may gate: that is a release gate pinned to one commit. No `experiments`: no rule.
if [ "$GATE_KIND" = linked ] && [ "$GATE_AHEAD" != none ] && [ "${CODESCOUT_GATE_BRANCH:-}" != 1 ] \
    && { [ "$GATE_AHEAD" -gt 0 ] || [ "$(gate_dirty_tracked)" -gt 0 ]; }; then
    echo "gate.sh: refused: this linked worktree holds work that is not in \`experiments\`, and the full gate runs once per release (docs/RELEASE.md)." >&2
    echo "gate.sh: run the targeted tests: scripts/with-slot.sh cargo test <filter>. To run the full gate here anyway: CODESCOUT_GATE_BRANCH=1 ./scripts/gate.sh" >&2
    exit 2
fi
# nextest runs the test lane (docs/conventions/gate-ordering.md, "Why the test lanes run nextest").
# The check comes before the formatter context, the lease and every lane, and there is NO fallback to
# `cargo test`: a gate that silently ran libtest on one machine and nextest on another would be two
# different gates under one name. `cargo nextest --version` is a subcommand lookup, not a lane.
cargo nextest --version >/dev/null 2>&1 || {
    echo "gate.sh: cargo-nextest is not installed, and the gate's test lane needs it (no fallback to libtest)." >&2
    echo "gate.sh: install it with: cargo install cargo-nextest --locked" >&2
    exit 2
}
# Two more tools that a lane finds missing only at its end. The Python lane runs in the background and its
# "Missing Python test dependencies" line prints after the last Cargo lane, and the tests that start a
# language server fail (they do not skip) without `rust-analyzer`: on a machine restored from a backup
# (2026-12-20) each cost a full gate run of 22 to 42 minutes. The look comes before the lease and every lane,
# names every missing tool at once, and is the same `python3` and `rust-analyzer` the lanes will run.
# CODESCOUT_GATE_TOOLS_PREFLIGHT=off skips it (tests/gate-slot.sh and tests/test_python_runner.py drive this
# script with stubs, on machines that may have neither tool).
if [ "${CODESCOUT_GATE_TOOLS_PREFLIGHT:-on}" != off ]; then
    gate_missing=()
    python3 -c 'import importlib.util,sys; sys.exit(0 if importlib.util.find_spec("pytest") else 1)' >/dev/null 2>&1 \
        || gate_missing+=("pytest (the Python lane): python3 -m pip install -r requirements-python-light.txt, in a venv whose bin directory is first on PATH if the system Python refuses")
    if ! rust-analyzer --version >/dev/null 2>&1; then
        gate_ra=$(ls -d "$HOME"/.rustup/toolchains/*/bin/rust-analyzer 2>/dev/null | head -n 1)
        if [ -n "$gate_ra" ]; then
            gate_missing+=("rust-analyzer (the LSP tests): not on PATH, found at $gate_ra; put $(dirname "$gate_ra") on PATH")
        else
            gate_missing+=("rust-analyzer (the LSP tests): not found; install it with: rustup component add rust-analyzer")
        fi
    fi
    if [ "${#gate_missing[@]}" -gt 0 ]; then
        echo "gate.sh: refusing to start: ${#gate_missing[@]} tool(s) a lane needs are missing, and a lane would say so only after its build (a full gate takes 22 to 42 minutes):" >&2
        for gate_line in "${gate_missing[@]}"; do echo "gate.sh:   $gate_line" >&2; done
        exit 2
    fi
fi
if [ -n "$EXCLUSIVE" ]; then
    python3 -c 'import pathlib,sys; p=pathlib.Path(sys.argv[1]); raise SystemExit(0 if p.is_absolute() and p.resolve(strict=True)==pathlib.Path(sys.argv[2]) else 2)' "$EXCLUSIVE" "$ROOT" || {
        echo "gate.sh: exclusive declaration must match the actual Git root" >&2; exit 2;
    }
fi

# The light Python lane (started below) runs in the background beside the Rust lanes. An exit before
# it is joined must not leave it behind, so the EXIT trap stops it: `pkill -P` takes its children by
# parent pid, never by a pattern that could match a peer's process.
PY_PID=""
PY_DIR=""
GATE_TMP=""
gate_stop_python() {
    if [ -n "$PY_PID" ]; then pkill -P "$PY_PID" 2>/dev/null; kill "$PY_PID" 2>/dev/null; fi
    if [ -n "$PY_DIR" ]; then rm -rf -- "$PY_DIR"; fi
    return 0
}
# The private test TMPDIR (made below) goes whatever the exit: green, red or a signal. The pattern guard
# means a bad value of GATE_TMP can never make this remove something that is not the gate's own directory.
gate_remove_tmp() {
    case "$GATE_TMP" in */codescout-gate-tmp.*) rm -rf -- "$GATE_TMP" ;; esac
    return 0
}
# A test lane's output goes to the terminal AND to a file in $PY_DIR, because gate.sh reads it once the lanes
# end: gate_failure_digest names what failed. The wake of a background gate says only "exited N" and tells
# the reader to tail the job; the failing names sit far above the last 50 lines (a Python lane, the doctests
# and the summary lines follow them). `2>&1` puts nextest's stderr in the same stream, in order. The exit code
# is the command's own: PIPESTATUS, not tee's. Without a terminal, which is the case in a background job,
# nextest and cargo print the same as before apart from colour.
gate_lane() {
    local out="$1"; shift
    "$@" 2>&1 | tee "$out"
    return "${PIPESTATUS[0]}"
}
# gate_failure_digest <exit> <label> <file> ... (triples). Prints one GATE FAILURES block when a lane is red:
# the lines a red nextest run (FAIL, TIMEOUT, a signal), a build error and a red doctest print, deduplicated
# (nextest prints each failure twice), at most 20 per lane. A red lane with no such line says so: silence
# must never read as green. Names only; the full output is in the run above. Prints nothing for a green run.
gate_failure_digest() {
    local rc label file lines n any=0 out="" short
    GATE_FAILED=""
    while [ "$#" -ge 3 ]; do
        rc="$1" label="$2" file="$3"; shift 3
        [ "$rc" -ne 0 ] || continue
        lines=$(
            {
                grep -E '^[[:space:]]+(FAIL|TIMEOUT|SIGABRT|SIGSEGV|SIGKILL|SIGBUS|SIGILL|SIGTERM|EXECFAIL|LEAK-FAIL) +\[' "$file" 2>/dev/null \
                    | sed -E 's/^[[:space:]]+//; s/ +\[[^]]*\] */ /; s/ *\( *[0-9]+\/[0-9]+\) */ /'
                grep -E '^error(\[E[0-9]+\])?: ' "$file" 2>/dev/null | grep -v -E '^error: (test run|doctest) failed'
                grep -E '^test .* \.\.\. FAILED$' "$file" 2>/dev/null
            } | awk '!seen[$0]++'
        )
        any=1
        if [ -z "$lines" ]; then
            out+="$label: red (exit $rc), no FAIL or error line found in its output"$'\n'
            GATE_FAILED+="${GATE_FAILED:+ | }$label: red (exit $rc), no name"
            continue
        fi
        n=$(printf '%s\n' "$lines" | wc -l | tr -d ' ')
        short=$(printf '%s\n' "$lines" | head -5 | sed "s/^/$label: /" | awk 'NR > 1 { printf " | " } { printf "%s", $0 }')
        GATE_FAILED+="${GATE_FAILED:+ | }$short"
        [ "$n" -le 5 ] || GATE_FAILED+=" | $label: ... $((n - 5)) more"
        out+=$(printf '%s\n' "$lines" | head -20 | sed "s/^/$label: /")$'\n'
        [ "$n" -le 20 ] || out+="$label: ... $((n - 20)) more in the lane output above"$'\n'
    done
    [ "$any" -eq 1 ] || return 0
    echo
    echo "GATE FAILURES (names only; the lane output is above)"
    printf '%s' "$out"
    echo
}
# The names gate_failure_digest found, joined for the pool-log result line (set -u: it must exist before the digest runs).
GATE_FAILED=""
CONTEXT_SNAPSHOT=""
trap 'rm -f -- "${CONTEXT_SNAPSHOT:-}"; gate_stop_python; gate_remove_tmp' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

# The pool is outside the repo on purpose: nothing there needs gitignoring, a peer's
# `git clean` cannot reach it, and no tool that walks the worktree will scan it.
. "$(dirname "${BASH_SOURCE[0]}")/slot-pool.sh" || exit 2
# A machine whose /tmp and /dev/shm are RAM names a disk folder in the git-ignored .cargo/config.local.toml
# (`[env] TMPDIR = "/abs/path"`). With TMPDIR unset, the whole gate runs with TMPDIR there, and the tests'
# private temp dir below is made there too, not on tmpfs. With no such file nothing changes. The guard is for
# the Python light lane's fixture, whose slot-pool.sh does not define the function.
TEST_TMP_BASE=""
if declare -F use_test_tmp_base >/dev/null 2>&1; then use_test_tmp_base gate.sh; fi
CONTEXT_BLOCKED=0
FMT_ARGS=()
if [ "$CHECK_ONLY" -eq 1 ]; then
    FMT_ARGS=(--check)
else
    CONTEXT_ARGS=()
    [ -z "$CONTEXT" ] || CONTEXT_ARGS=(--context "$CONTEXT")
    RESOLVE_RC=0
    RESOLUTION=$(python3 "$SCRIPT_DIR/../bundled/session_context.py" --workspace "$ROOT" "${CONTEXT_ARGS[@]}") || RESOLVE_RC=$?
    STATE=$(printf '%s' "$RESOLUTION" | python3 -c 'import json,sys; print(json.load(sys.stdin)["state"])') || STATE=unsupported
    if [ "$RESOLVE_RC" -eq 0 ] && [ "$STATE" = available ]; then
        CONTEXT_SNAPSHOT=$(mktemp "${TMPDIR:-/tmp}/codescout-gate-context.XXXXXX") || exit 2
        printf '%s' "$RESOLUTION" | python3 -c 'import json,sys; json.dump(json.load(sys.stdin)["context"],sys.stdout)' > "$CONTEXT_SNAPSHOT" || exit 2
        export CODESCOUT_CONTEXT_FILE="$CONTEXT_SNAPSHOT"
    elif [ -n "$EXCLUSIVE" ] && [ "$STATE" = missing ]; then
        : # The formatter will report operator-declared exclusive authorization.
    else
        CONTEXT_BLOCKED=1
        echo "gate.sh: formatting context blocked ($STATE); remaining verification lanes will run." >&2
        printf '%s\n' "$RESOLUTION" >&2
    fi
    [ -z "$EXCLUSIVE" ] || FMT_ARGS=(--exclusive-checkout "$EXCLUSIVE")
fi

# The main checkout's own `target/debug` is not a slot; this bounds it. The guard is for the Python
# light lane's fixture, whose slot-pool.sh does not define the function.
if declare -F checkout_target_tend >/dev/null 2>&1; then
    checkout_target_tend gate.sh "$ROOT" || exit 2
fi
# GATE_TIER is this script's own state: only lease_gate_target sets it. With a preset CARGO_TARGET_DIR
# that function never runs, and a GATE_TIER=ram brought in by the environment would turn on tier
# branches whose GATE_POOL, RAM_DEV and report function nothing has set.
GATE_TIER=
# The gate is evidence about the compiler as it ships: never the parallel frontend of with-slot.sh, nor a unit it built
# (rustc_units_settle), also when this script runs inside a with-slot.sh lease.
export CODESCOUT_RUSTC_THREADS=0
if [ -z "${CARGO_TARGET_DIR:-}" ]; then
    lease_gate_target gate.sh || exit 2
elif declare -F gate_turn_take >/dev/null 2>&1; then
    gate_turn_take gate.sh || exit 2
    rustc_units_settle gate.sh "$CARGO_TARGET_DIR"
fi
mkdir -p "$CARGO_TARGET_DIR" || exit 2

echo "gate.sh: CARGO_TARGET_DIR=$CARGO_TARGET_DIR"
# The RAM tier is opt-in and machine-local; a disk run prints nothing about it. The guard is
# `GATE_TIER`, which only the real lease_gate_target sets: the Python light lane's fixture replaces
# slot-pool.sh and presets CARGO_TARGET_DIR, so no ram_* function exists there (tests/test_python_runner.py).
if [ "${GATE_TIER:-}" = ram ]; then
    echo "gate.sh: tier RAM (${RAM_DEV:-?}): leased from $GATE_POOL (CODESCOUT_GATE_RAM_POOL): a zram mount with MemAvailable above the floor and the pool budget covered"
fi
[ -n "${SLOT_FD:-}" ] && echo "gate.sh: leased for THIS run only. For a targeted run, lease your own: scripts/with-slot.sh cargo test --lib -- <filter>"
echo

# The ONNX path (`local-embed`) is opt-in and is in NO test lane here. The clippy lane below
# compiles it (`--features local-embed`), so it cannot rot unnoticed, but neither nextest lane
# builds it, so none of its tests run. That includes the two weight tests in
# `crates/codescout-embed/src/local.rs` (`from_dir_produces_a_stable_384d_vector`,
# `from_dir_matches_the_hub_path_for_the_same_model`): the only tests that catch a
# correctly-shaped but silently WRONG vector (wrong tokenizer or pooling). They demand real
# AllMiniLM-L6-v2 weights on disk via `CODESCOUT_TEST_ONNX_DIR` and PANIC rather than skip when
# it is unset, deliberately, so they cannot go quietly missing. A green gate here is not
# evidence about that property. Their lane is CI's `local-embed` matrix config, which seeds the
# weights and runs them with `--features local-embed --no-default-features`; read that job, not
# this script, before trusting a change to the local ONNX path.
#
# History: from 2026-09-17 to 2026-11-08 `local-embed` was in Cargo's `default`, so the default
# nextest lane compiled those two tests and this script exported CODESCOUT_SKIP_ONNX_TESTS=1 to
# keep the gate from redding on every machine without weights. They then PASSED while skipped:
# a green line asserting nothing. With `local-embed` out of `default` there is nothing here to
# opt out of, the export is gone, and the limit is printed at the end of the run instead.

# Test temp files on tmpfs. Measured 2026-11-05 (box knowledge/reference, entry `gate-tmpdir-on-tmpfs-vs-btrfs-for-the-nextest-test-phase`; closed, read it with `show <key> --full --all`), nextest phase of
# the default lane: faster with TMPDIR on tmpfs in 3 of 3 pairs (4 s at low load, 27 s and 31 s at high load; n=3,
# load not controlled) and more stable, and the tests used at most 38 MB there. Only the two nextest commands
# get it: clippy, the doctest steps and the Python lane were not measured. It is used only when the base is a
# tmpfs with CODESCOUT_GATE_TMPFS_MIN_MB free (default 1024); CODESCOUT_GATE_TMPFS_BASE moves the base, and
# `off` or an empty value switches it off.
#
# The default base is /dev/shm, not /tmp: its ancestors are /dev and /. An empty `.git` directory appeared in
# /tmp (and in ~/.cache/cc-tmp) from a creator nobody has found, and with it above the temp dir about 50 tests
# fail, because each expects no repository above its own temp dir (bug 3c5fa35d9d2754a7, recurrences on
# 2026-11-16). On the machine where it happened, no marker was ever seen in /dev/shm; that is an observation,
# not a guarantee, which is why the preflight below also looks.
#
# A machine that names a disk folder in .cargo/config.local.toml (TEST_TMP_BASE, above) has said its RAM is not
# for temp files: there the default base is that folder, and it need not be a tmpfs.
GATE_TMP=""
gate_tmp_fs=tmpfs
if [ -n "$TEST_TMP_BASE" ]; then
    gate_tmp_base="${CODESCOUT_GATE_TMPFS_BASE-$TEST_TMP_BASE}"
    [ "$gate_tmp_base" != "$TEST_TMP_BASE" ] || gate_tmp_fs=""
else
    gate_tmp_base="${CODESCOUT_GATE_TMPFS_BASE-/dev/shm}"
fi
gate_tmp_min="${CODESCOUT_GATE_TMPFS_MIN_MB:-1024}"
if [ -n "$gate_tmp_base" ] && [ "$gate_tmp_base" != off ] && [ -d "$gate_tmp_base" ] \
        && [[ "$gate_tmp_min" =~ ^[0-9]{1,12}$ ]] \
        && { [ -z "$gate_tmp_fs" ] || [ "$(findmnt -no FSTYPE -T "$gate_tmp_base" 2>/dev/null | head -n 1)" = tmpfs ]; } \
        && [ "$(df -Pm -- "$gate_tmp_base" 2>/dev/null | awk 'NR == 2 { print $4; exit }')" -ge "$gate_tmp_min" ] 2>/dev/null; then
    # A gate killed with SIGKILL cannot run its EXIT trap. Its directory is old by the time a later gate
    # starts, so that gate removes the gate's own stale ones, by name, owner and age. A fresh one may belong
    # to a gate another session is running now, and a directory with another name is not this script's.
    find "$gate_tmp_base" -maxdepth 1 -type d -name 'codescout-gate-tmp.*' -user "$(id -u)" -mmin +720 \
        -exec rm -rf -- {} + 2>/dev/null
    GATE_TMP=$(mktemp -d "$gate_tmp_base/codescout-gate-tmp.XXXXXX") || GATE_TMP=""
fi
GATE_TMP_ENV=()
if [ -n "$GATE_TMP" ]; then
    GATE_TMP_ENV=(env "TMPDIR=$GATE_TMP")
    echo "gate.sh: test temp files in $GATE_TMP (${gate_tmp_fs:-disk, .cargo/config.local.toml}), removed when the gate exits"
fi
# The sccache server must not take the TMPDIR of the first command that needs it: GATE_TMP is removed on exit,
# and a server that kept it made every later compile fail (see sccache_server_fix in scripts/slot-pool.sh).
# It runs after the sweep above, which may have removed the directory of an older server, and in this
# script's own environment, which has no private TMPDIR: GATE_TMP_ENV is a prefix of single commands.
# The guard is for the Python lane's fixture, whose slot-pool.sh holds no function.
if declare -F sccache_server_fix >/dev/null 2>&1; then sccache_server_fix cargo; fi

# Leaked test coordination roots. Every test process that reaches coordination_root() makes
# $TMPDIR/codescout-native-provenance-test-<pid>-<ns>-<thread> (src/tools/native_provenance_fence.rs) with
# up to 5 entries, and nothing removes it (under the gate it lies in GATE_TMP, which goes): 87295 of them held
# 504484 of the 4194304 tmpfs inodes on 2026-11-18, about 55k more a day (docs/issues/2026-11-17-test-
# coordination-directories-in-tmp-are-never-removed-and-exhaust-tmpfs-inodes.md). A sweep in each test
# process would read /tmp once per test (about 0.26 s at that size, about 11700 processes a run), so it
# is made here, once per gate: by name, by owner and by age. `-type d` leaves a link or a file alone, and
# a directory under a day old may belong to a test run another session has now. Errors are ignored: the
# sweep is a courtesy, never a reason to fail the gate. CODESCOUT_GATE_TEST_ROOTS_BASE moves the base,
# and `off` or an empty value switches the sweep off.
gate_roots_base="${CODESCOUT_GATE_TEST_ROOTS_BASE-${TEST_TMP_BASE:-/tmp}}"
if [ -n "$gate_roots_base" ] && [ "$gate_roots_base" != off ] && [ -d "$gate_roots_base" ]; then
    find "$gate_roots_base" -maxdepth 1 -type d -name 'codescout-native-provenance-test-*' \
        -user "$(id -u)" -mmin +1440 -exec rm -rf -- {} + 2>/dev/null
fi

# A `.git` or `.jj` at or above the directory the tests make their temp dirs in turns every "no repository
# above me" test red, and only three grep tests say why, minutes into a lane (bug 3c5fa35d9d2754a7: about 50
# tests red on 2026-11-16 from an empty `.git` in /tmp). Check the given path and its physical path before
# any lane starts, and say it in one line.
# CODESCOUT_GATE_TMP_PREFLIGHT=off skips the look (tests/gate-slot.sh drives this script from a temp dir of
# its own, which may lie below such a marker on a machine that has the hazard).
if [ "${CODESCOUT_GATE_TMP_PREFLIGHT:-on}" != off ]; then
    gate_tmp_root="${GATE_TMP:-${TMPDIR:-/tmp}}"
    if gate_marker_dir=$(tmp_marker_above "$gate_tmp_root"); then
        echo "gate.sh: refusing to start: $gate_marker_dir holds a .git or .jj, and the tests' temp dir ($gate_tmp_root) lies below it, so every test that expects no repository above its temp dir would fail (bug 3c5fa35d9d2754a7). Remove the marker (rmdir refuses a non-empty directory), or set CODESCOUT_GATE_TMPFS_BASE to a tmpfs directory with none above it." >&2
        exit 2
    fi
fi

# The light Python lane needs neither the leased target dir nor a built binary (tests/test_python_runner.py
# pins that by making the fixture lane wait for a Cargo lane), so it runs in the background beside the
# Rust lanes and is joined after the default lane. The default Cargo lane therefore still finishes last
# among the Cargo lanes, and a red Python lane still lets every Cargo lane run. Its output is held in a
# file and printed whole once it is joined, so it cannot interleave with a Cargo lane's.
GATE_T0=$SECONDS
# Wall seconds per lane, printed in the summary below: the gate's duration was recorded
# nowhere (bug e1515917e4215c93), and duration is the dimension that grows with the tests.
PY_DIR=$(mktemp -d "${TMPDIR:-/tmp}/codescout-gate-python.XXXXXX") || exit 2
(
    PY_START=$SECONDS
    python3 ./scripts/python-tests.py --lane light >"$PY_DIR/out" 2>&1
    echo "$? $((SECONDS - PY_START))" >"$PY_DIR/done"
) &
PY_PID=$!
T_PREV=$SECONDS

# `;` throughout, never `&&` — see the heredoc above. The default lane does two jobs,
# reporting AND rebuilding, and only the first should ever be short-circuited.
if [ "$CONTEXT_BLOCKED" -eq 1 ]; then
    FMT=2
    FMT_STATE=context-blocked
else
    ./bundled/fmt-mine.sh "${FMT_ARGS[@]}"
    FMT=$?
    if [ "$FMT" -eq 0 ]; then FMT_STATE=passed
    elif [ "$FMT" -eq 1 ] && [ "$CHECK_ONLY" -eq 1 ]; then FMT_STATE=differences
    elif [ "$FMT" -eq 1 ]; then FMT_STATE=ownership-refused
    else FMT_STATE=tool-error
    fi
fi
T_FMT=$((SECONDS - T_PREV)); T_PREV=$SECONDS
cargo clippy --workspace --all-targets --features local-embed -- -D warnings
CLIPPY=$?
# The lean set (`--no-default-features`) is linted in the same lane. No default feature is on
# there, so an item that only a default-feature path uses is dead code, and `-D warnings` makes
# that an error. Until 2026-11-09 no clippy command anywhere ran this set, and it was red on
# `ReadDenyList` (docs/issues/archive/2026-11-09-no-lane-runs-clippy-on-the-lean-feature-set-and-it-is-red-on-readdenylist.md).
# The lane is red when EITHER command is, and `;` and `||` only, never `&&`: both always run.
# The lean set is linted and NOT test-run here: the lint catches what no default-feature command compiles. A diff
# that touches `cfg(not(feature...))` or `cfg!(feature...)` runs those tests targeted (printed below).
cargo clippy --workspace --all-targets --no-default-features -- -D warnings
CLIPPY_LEAN=$?
[ "$CLIPPY" -ne 0 ] || CLIPPY=$CLIPPY_LEAN
T_CLIPPY=$((SECONDS - T_PREV)); T_PREV=$SECONDS
gate_lane "$PY_DIR/default.out" ${GATE_TMP_ENV[@]+"${GATE_TMP_ENV[@]}"} cargo nextest run --workspace --no-fail-fast
DEFAULT=$?
DEFAULT_NEXTEST=$DEFAULT
# nextest does not run doctests, so the test lane has a second command. The lane is red when EITHER is:
# the nextest exit wins when it is non-zero, else the doctest exit is the lane's. `;` and `||` only,
# never `&&` (see the heredoc above): the doctest step must run even when the nextest step is red.
gate_lane "$PY_DIR/default-doc.out" cargo test --workspace --doc
DEFAULT_DOC=$?
[ "$DEFAULT" -ne 0 ] || DEFAULT=$DEFAULT_DOC
T_DEFAULT=$((SECONDS - T_PREV))
# Join the Python lane: the verdict needs its exit code. A lane that left no result is red, not green.
wait "$PY_PID" 2>/dev/null
PY_PID=""
echo
echo "gate.sh: Python light lane output (it ran beside the Rust lanes):"
cat "$PY_DIR/out" 2>/dev/null
if ! read -r PYTHON_LIGHT T_PYTHON <"$PY_DIR/done" 2>/dev/null; then
    PYTHON_LIGHT=1; T_PYTHON=0
    echo "gate.sh: the Python light lane left no result; counting it red" >&2
fi
T_TOTAL=$((SECONDS - GATE_T0))

echo
echo "gate.sh: tree size $(du -sh "$CARGO_TARGET_DIR" 2>/dev/null | cut -f1) at $CARGO_TARGET_DIR"
if [ -n "${SLOT_FD:-}" ]; then
    # After a RAM lease the pool is the RAM pool; the disk text stays as it was.
    if [ "${GATE_TIER:-}" = ram ]; then POOL_LABEL="RAM pool total"; else POOL_LABEL="pool total"; fi
    echo "gate.sh: $POOL_LABEL $(du -sh "$GATE_POOL" 2>/dev/null | cut -f1) at $GATE_POOL"
fi
# The RAM figures are how the revisit trigger (a ratio worse than 1/2.2) becomes visible.
if [ "${GATE_TIER:-}" = ram ]; then ram_tier_report; fi
# Before GATE SECONDS and GATE EXITS, so the names sit inside the last 50 lines a wake tells the reader to read.
gate_failure_digest "$DEFAULT_NEXTEST" default "$PY_DIR/default.out" "$DEFAULT_DOC" default-doc "$PY_DIR/default-doc.out"
echo "GATE SECONDS -> TOTAL=$T_TOTAL PYTHON=$T_PYTHON FMT=$T_FMT CLIPPY=$T_CLIPPY DEFAULT=$T_DEFAULT"
echo "gate.sh: PYTHON ran beside the Rust lanes, so TOTAL is not the sum of the lane times"
echo "PYTHON LIGHT EXIT -> PYTHON_LIGHT=$PYTHON_LIGHT"
echo "GATE EXITS -> FMT=$FMT CLIPPY=$CLIPPY DEFAULT=$DEFAULT FMT_STATE=$FMT_STATE"
# One result line in the pool log, read by scripts/gate_runs.py: the lane exits and seconds printed above, and the kind of
# checkout. The rule of 2026-11-21 (a linked worktree gates once, at integration) is judged by how often that gate is red,
# and the two summary lines above reach stdout only. Best effort and silent like every pool-log line; a fixture whose
# slot-pool.sh defines no gate_pool_event skips it (tests/gate-slot.sh case Z, W4).
if declare -F gate_pool_event >/dev/null 2>&1; then
    gate_pool_event result who=gate.sh pid="$$" checkout="$ROOT" kind="$GATE_KIND" \
        head="$(git -C "$ROOT" rev-parse --verify -q HEAD 2>/dev/null || echo none)" \
        dirty_tracked="$(gate_dirty_tracked)" \
        check_only="$CHECK_ONLY" tier="${GATE_TIER:-none}" base="$GATE_BASE" behind="$GATE_BEHIND" ahead="$GATE_AHEAD" \
        exit_python="$PYTHON_LIGHT" exit_fmt="$FMT" exit_clippy="$CLIPPY" exit_default="$DEFAULT" fmt_state="$FMT_STATE" \
        seconds_total="$T_TOTAL" seconds_python="$T_PYTHON" seconds_fmt="$T_FMT" seconds_clippy="$T_CLIPPY" seconds_default="$T_DEFAULT" \
        failed="$(printf '%s' "$GATE_FAILED" | cut -c1-1200)"
fi
# A red lane in a RAM slot may be the tier, not the code. The gate does not read lane output, so this
# is printed on every red RAM run, with the figures a reader needs to judge it.
if [ "${GATE_TIER:-}" = ram ] && { [ "$PYTHON_LIGHT" -ne 0 ] || [ "$FMT" -ne 0 ] || [ "$CLIPPY" -ne 0 ] || [ "$DEFAULT" -ne 0 ]; }; then
    echo "gate.sh: this red run built in the RAM tier (${RAM_DEV:-?}; $(ram_tier_figures)): a 'No space left on device' or I/O error in a lane's output above means the RAM tier, not the code (CODESCOUT_GATE_RAM_POOL, CODESCOUT_GATE_RAM_GROWTH_MB, CODESCOUT_GATE_RAM_COLD_MB)"
fi

# What a green run here does NOT cover. Printed every time because this output is what a
# session reads when it decides "green". Pinned by gate_script_prints_what_green_does_not_cover
# (src/prompts/mod.rs), which reads these echo lines.
echo "gate.sh: green here does not cover:"
echo "  - lean tests (--no-default-features), which clippy compiles and no lane runs: after a change to cfg(not(feature..)) or cfg!(feature..) run scripts/with-slot.sh cargo nextest run -p codescout --lib --no-default-features <filter> (CI matrix config no-features)"
echo "  - the three heavy Python suites: install requirements-python-heavy.txt and run python3 scripts/python-tests.py --lane heavy (CI job python-heavy)"
echo "  - server-stack, which cargo rb ships and no lane compiles: read CI job test-server-stack (kept alive by every_declared_feature_has_a_lane_or_a_reason)"
echo "  - the local ONNX path (local-embed): clippy compiles it but no test lane here runs it, the two weight tests included: CI's local-embed job runs them"

if [ "$FMT" -ne 0 ]; then
    echo "gate.sh: formatting outcome $FMT_STATE (exit $FMT); read its diagnostics above. Other lanes still ran." >&2
fi

# Exit non-zero if ANY lane failed. The five codes above are the real report — this
# status exists so a caller that checks `$?` is not told everything passed, which is
# exactly what a trailing `echo` does to a `;`-chained sequence.
[ "$PYTHON_LIGHT" -eq 0 ] && [ "$FMT" -eq 0 ] && [ "$CLIPPY" -eq 0 ] && [ "$DEFAULT" -eq 0 ]
