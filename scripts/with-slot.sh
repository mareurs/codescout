#!/usr/bin/env bash
# Run ONE command inside a leased build tree from the gate's pool:
#
#   scripts/with-slot.sh cargo test --lib -- tools::symbol::
#
# WHY THIS EXISTS. A targeted test run wants a warm `target/`, and the only warm tree a
# session knows about is the one gate.sh printed. So sessions typed
# `CARGO_TARGET_DIR=<that path> cargo test …` by hand. After the pool replaced per-session
# trees, one session kept doing it and grew a 4.5G tree the pool cannot reclaim, because
# no lock proves it idle (bug 097aa5ca2222a91d). With today's gate the printed path is a
# SLOT, and the same habit writes into a tree another session may be leasing. That is
# the concurrent-writer window the lease exists to close (scripts/gate.sh's header).
#
# This takes the lease exactly as gate.sh does (scripts/slot-pool.sh), then `exec`s the
# command. The lock fd survives the exec, so the lease lasts exactly as long as the
# command does, and the command's exit status is this script's.
#
# `cargo test --lib` (or nextest) is offered disk slot 1 first, the slot that keeps rustc's incremental state;
# every other command is offered slot 0 first (SLOT_INCR_N in scripts/slot-pool.sh; CODESCOUT_GATE_INCR_SLOT=off).
#
# ONE LEASE PER CHECKOUT. Two worktrees share the names of their compiled crates, so cargo can take the binary of one for
# the other. When the leased command is a shell or a script, it finds scripts/slot-bin/cargo first on PATH: a cargo for
# another checkout first evicts the crates of the one before, which makes it compile them again, and is refused with
# exit 2 while a cargo of the other checkout still runs. A cargo started by its absolute path is not seen
# (slot_evict_foreign_members in scripts/slot-pool.sh, LIMIT), so lease one slot per checkout.
#
# A preset CARGO_TARGET_DIR is honoured untouched, as in gate.sh: whoever set it chose.
#
# TMPDIR. Test code that takes any `.git` it finds for a repository root fails when the temp
# dir lies below an empty `.git` (or `.jj`) that nobody removed: 13 librarian::tools tests
# failed that way under the ambient TMPDIR and passed in the gate, whose TMPDIR is a tmpfs
# directory (bug 171ecb0b8c6ffdf8; the gate's own look is in scripts/gate.sh). So before the
# command runs, this checks both the given ${TMPDIR:-/tmp} and its physical path for a `.git`
# or `.jj` ancestor. If it finds one, TMPDIR becomes /dev/shm/codescout-targeted-tmp-<uid> (created mode 700 by mkdir -m, kept
# between runs) for this command only, and one line on stderr names the marker directory and
# both values. It only warns, and leaves TMPDIR alone, when /dev/shm is absent or unwritable,
# when that directory exists and is a symlink, is not a directory, is not owned by this user or
# is not mode 700 (it is never repaired: no chmod, so no symlink-following chmod and no gap
# between a check and a chmod), or when it has a marker above it too. It never refuses and
# never changes the exit status. With no marker nothing changes and nothing is printed.
# CODESCOUT_GATE_TMP_PREFLIGHT=off skips all of it, as in gate.sh. CODESCOUT_WITH_SLOT_TMP_BASE
# moves the base (default /dev/shm; tests/gate-slot.sh points it at a private directory so no
# test touches the shared one); an empty value or `off` means warn-only, no redirect, as
# CODESCOUT_GATE_TMPFS_BASE does in gate.sh. A relative value is refused the same way (warn-only,
# TMPDIR unchanged, nothing created): it would resolve against the caller's cwd.
#
# A MACHINE WHOSE /tmp IS RAM names a disk folder in the git-ignored .cargo/config.local.toml
# (`[env] TMPDIR = "/abs/path"`, read by cargo through the include in .cargo/config.toml). With TMPDIR unset,
# this exports TMPDIR to that folder for the command (use_test_tmp_base, scripts/slot-pool.sh), and the
# redirect above defaults to off. With no such file nothing changes.
#
# SCCACHE. For a `cargo` command it also runs sccache_server_fix (scripts/slot-pool.sh): it starts the
# sccache server in this environment when none runs, and restarts one whose TMPDIR no longer exists.
# CODESCOUT_SCCACHE_PREFLIGHT=off skips it.

set -u

# relocate_tmp — see the TMPDIR paragraph in the header. Always returns 0.
relocate_tmp() {
    use_test_tmp_base with-slot.sh
    [ "${CODESCOUT_GATE_TMP_PREFLIGHT:-on}" = off ] && return 0
    local old="${TMPDIR:-/tmp}" marker base new why="" again mode
    # A machine that names a disk folder in .cargo/config.local.toml keeps its temp files off RAM: no redirect to
    # /dev/shm there, only the warning.
    if [ -n "$TEST_TMP_BASE" ]; then base="${CODESCOUT_WITH_SLOT_TMP_BASE-off}"; else base="${CODESCOUT_WITH_SLOT_TMP_BASE-/dev/shm}"; fi
    marker=$(tmp_marker_above "$old") || return 0
    new="$base/codescout-targeted-tmp-$(id -u)"
    if [ -z "$base" ] || [ "$base" = off ]; then
        why="the redirect is switched off (CODESCOUT_WITH_SLOT_TMP_BASE is empty or off)"
    elif [ "${base#/}" = "$base" ]; then
        # A relative base would resolve against the caller's cwd: it would create a directory there and
        # could export a relative TMPDIR.
        why="$base is not an absolute path"
    elif [ ! -d "$base" ] || [ ! -w "$base" ]; then
        why="$base is absent or not writable"
    else
        # Only a name nothing holds is created, with its mode set by mkdir itself; whatever is there
        # afterwards (ours, or one that appeared in between) is checked, never repaired.
        [ -e "$new" ] || [ -L "$new" ] || mkdir -m 700 -- "$new" 2>/dev/null
        if [ -L "$new" ]; then
            why="$new is a symlink"
        elif [ ! -d "$new" ]; then
            why="$new is not a directory and cannot be created"
        elif [ ! -O "$new" ]; then
            why="$new is not owned by this user"
        elif mode=$(stat -c %a -- "$new" 2>/dev/null) || mode=; [ "$mode" != 700 ]; then
            if [ -n "$mode" ]; then why="$new has mode $mode, not 700"; else why="$new has a mode that stat could not read"; fi
        elif again=$(tmp_marker_above "$new"); then
            why="$new has a .git or .jj above it too ($again)"
        fi
    fi
    if [ -n "$why" ]; then
        echo "with-slot.sh: $marker holds a .git or .jj above TMPDIR ($old), which fails the tests that expect no repository above their temp dir; TMPDIR stays as it is: $why (bug 171ecb0b8c6ffdf8). CODESCOUT_GATE_TMP_PREFLIGHT=off silences this." >&2
        return 0
    fi
    export TMPDIR="$new"
    echo "with-slot.sh: $marker holds a .git or .jj above TMPDIR ($old), which fails the tests that expect no repository above their temp dir; TMPDIR is now $new for this command (bug 171ecb0b8c6ffdf8). CODESCOUT_GATE_TMP_PREFLIGHT=off keeps the ambient TMPDIR." >&2
    return 0
}

if [ $# -eq 0 ]; then
    cat >&2 <<'EOF'
usage: scripts/with-slot.sh [--slot N | --slot ram-N | --ram] <command> [args...]
  Runs the command with CARGO_TARGET_DIR set to a build tree leased from the gate's pool
  (~/.cache/codescout-gate, or a free slot of the opt-in RAM tier when this machine configures
  one). The lease ends when the command exits. Take one lease per checkout: a change of checkout
  inside a lease compiles the workspace crates again.
  --slot N leases exactly disk slot-N, to repair or inspect that tree (for example
  `--slot 0 cargo clean -p codescout`). It refuses, running nothing, when slot-N is held
  or does not exist, rather than falling back to another slot.
  --slot ram-N does the same for RAM slot-N. A named slot never falls back to the other
  tier: it also refuses, with exit 2 and nothing run, when the RAM tier is not configured or
  not admitted, or N is outside 0 ... CODESCOUT_GATE_RAM_SLOTS-1.
  --ram takes a free RAM slot, never a disk one: with none, the command runs with no lease and cargo
  builds in the target/ of its checkout. scripts/mutation-probe.sh runs cargo this way.
EOF
    exit 2
fi

slot=
SLOT_RAM_ONLY=0
if [ "$1" = "--ram" ]; then
    [ $# -ge 2 ] || { echo "with-slot.sh: --ram wants a command" >&2; exit 2; }
    SLOT_RAM_ONLY=1; shift
elif [ "$1" = "--slot" ]; then
    [ $# -ge 3 ] || { echo "with-slot.sh: --slot wants a slot number and a command" >&2; exit 2; }
    slot="$2"; shift 2
    # Honouring the preset would run the command in a tree the caller did not ask for.
    [ -z "${CARGO_TARGET_DIR:-}" ] || { echo "with-slot.sh: --slot contradicts the preset CARGO_TARGET_DIR" >&2; exit 2; }
fi

. "$(dirname "${BASH_SOURCE[0]}")/slot-pool.sh" || exit 2
rustc_threads_default with-slot.sh || exit 2
[ -n "${CARGO_TARGET_DIR:-}" ] && { gate_turn_take with-slot.sh || exit 2; rustc_wrapper_apply; rustc_units_settle with-slot.sh "$CARGO_TARGET_DIR"; relocate_tmp; sccache_server_fix "$1"; exec "$@"; }

# manifest_outside_checkout <args...> — the lease is recorded for the checkout of the working directory
# (scripts/slot-pool.sh, lease_evict_lessee). A cargo command whose --manifest-path (before any `--`) lies in
# another git tree, or in none, would build that tree in this checkout's slot and leave units the next real run
# in the slot takes as fresh. Prints one line and returns 0 for such a path; returns 1 otherwise.
# A manifest whose directory does not exist, or a working directory outside git, is not checked.
manifest_outside_checkout() {
    local here there p dir
    here=$(checkout_of .) || return 1
    p=$(cargo_manifest_arg "$@") || return 1
    dir=$(CDPATH='' cd -- "$(dirname -- "$p")" 2>/dev/null && pwd -P) || return 1
    there=$(checkout_of "$dir") || there="no git tree"
    [ "$there" != "$here" ] || return 1
    printf '%s (%s) is not in %s' "$p" "$there" "$here"
}
if why=$(manifest_outside_checkout "$@"); then
    echo "with-slot.sh: --manifest-path $why; the slot is leased for the checkout of the working directory, so a scratch build would leave units there that the next real run takes as fresh. Run it from inside the scratch directory; nothing was run." >&2
    exit 2
fi

# prefers_incr_slot <command...> — true for `cargo [+toolchain] test|nextest … --lib …`, with --lib before any `--`:
# the run that compiles the whole crate again after an edit. lease_gate_target then offers it slot 1, the
# incremental one, first (scripts/slot-pool.sh, SLOT_INCR_N).
prefers_incr_slot() {
    local a test=0 lib=0
    [ "${1##*/}" = cargo ] || return 1
    for a in "$@"; do
        case "$a" in --) break ;; test|nextest) test=1 ;; --lib) lib=1 ;; esac
    done
    [ "$test$lib" = 11 ]
}
SLOT_PREFER_INCR=0
SLOT_BY_CHECKOUT=1 # a machine with a tree per checkout sends every command there, not only `--lib`
[ -n "$slot" ] || ! prefers_incr_slot "$@" || SLOT_PREFER_INCR=1

lease_gate_target with-slot.sh "$slot"; rc=$?
[ "$rc" -ne 3 ] || { rustc_wrapper_apply; rustc_units_settle with-slot.sh "$(checkout_of .)/target"; relocate_tmp; sccache_server_fix "$1"; exec "$@"; }
[ "$rc" -eq 0 ] || exit 2
echo "with-slot.sh: CARGO_TARGET_DIR=$CARGO_TARGET_DIR (leased until this command exits)" >&2
relocate_tmp
sccache_server_fix "$1"
# cargo itself builds the checkout the lease was just made for. Any other command may run cargo in several checkouts.
if [ "${1##*/}" != cargo ]; then
    # The slot was free, so every run on record that kept the lease's lock has ended.
    rm -rf -- "${SLOT_DIR%/*}/cargo-runs-${SLOT_DIR##*-}"
    export CODESCOUT_SLOT_DIR="$SLOT_DIR"
    PATH="$(CDPATH='' cd -- "$(dirname "${BASH_SOURCE[0]}")" && pwd)/slot-bin:$PATH"
fi
exec "$@"
