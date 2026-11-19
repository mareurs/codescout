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
# A preset CARGO_TARGET_DIR is honoured untouched, as in gate.sh: whoever set it chose.
#
# TMPDIR. Test code that takes any `.git` it finds for a repository root fails when the temp
# dir lies below an empty `.git` (or `.jj`) that nobody removed: 13 librarian::tools tests
# failed that way under the ambient TMPDIR and passed in the gate, whose TMPDIR is a tmpfs
# directory (bug 171ecb0b8c6ffdf8; the gate's own look is in scripts/gate.sh). So before the
# command runs, this walks from ${TMPDIR:-/tmp} up to / for a `.git` or `.jj`. If it finds
# one, TMPDIR becomes /dev/shm/codescout-targeted-tmp-<uid> (mode 700, kept between runs) for
# this command only, and one line on stderr names the marker directory and both values. It
# only warns, and leaves TMPDIR alone, when /dev/shm is absent or unwritable, when that
# directory is not a real directory owned by this user, or when it has a marker above it
# too. It never refuses and never changes the exit status. With no marker nothing changes
# and nothing is printed. CODESCOUT_GATE_TMP_PREFLIGHT=off skips all of it, as in gate.sh.

set -u

# tmp_marker_above <dir> — print the nearest directory at or above <dir> that holds a `.git` or
# `.jj` (tested with -e, as the code under test does, so an empty directory counts) and return 0.
# Return 1 when there is none, 2 when <dir> cannot be resolved.
tmp_marker_above() {
    local d
    d=$(cd "$1" 2>/dev/null && pwd -P) || return 2
    while [ -n "$d" ]; do
        if [ -e "$d/.git" ] || [ -e "$d/.jj" ]; then printf '%s\n' "$d"; return 0; fi
        [ "$d" = / ] && break
        d=$(dirname -- "$d")
    done
    return 1
}

# relocate_tmp — see the TMPDIR paragraph in the header. Always returns 0.
relocate_tmp() {
    [ "${CODESCOUT_GATE_TMP_PREFLIGHT:-on}" = off ] && return 0
    local old="${TMPDIR:-/tmp}" marker new why="" again
    marker=$(tmp_marker_above "$old") || return 0
    new="/dev/shm/codescout-targeted-tmp-$(id -u)"
    if [ ! -d /dev/shm ] || [ ! -w /dev/shm ]; then
        why="/dev/shm is absent or not writable"
    elif ! mkdir -p -- "$new" 2>/dev/null; then
        why="$new cannot be created"
    elif [ -L "$new" ] || [ ! -d "$new" ] || [ ! -O "$new" ]; then
        why="$new is not a directory owned by this user"
    elif ! chmod 700 -- "$new" 2>/dev/null; then
        why="$new cannot be made mode 700"
    elif again=$(tmp_marker_above "$new"); then
        why="$new has a .git or .jj above it too ($again)"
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
usage: scripts/with-slot.sh [--slot N | --slot ram-N] <command> [args...]
  Runs the command with CARGO_TARGET_DIR set to a build tree leased from the gate's pool
  (~/.cache/codescout-gate, or a free slot of the opt-in RAM tier when this machine configures
  one). The lease ends when the command exits.
  --slot N leases exactly disk slot-N, to repair or inspect that tree (for example
  `--slot 0 cargo clean -p codescout`). It refuses, running nothing, when slot-N is held
  or does not exist, rather than falling back to another slot.
  --slot ram-N does the same for RAM slot-N. A named slot never falls back to the other
  tier: it also refuses, with exit 2 and nothing run, when the RAM tier is not configured or
  not admitted, or N is outside 0 ... CODESCOUT_GATE_RAM_SLOTS-1.
EOF
    exit 2
fi

slot=
if [ "$1" = "--slot" ]; then
    [ $# -ge 3 ] || { echo "with-slot.sh: --slot wants a slot number and a command" >&2; exit 2; }
    slot="$2"; shift 2
    # Honouring the preset would run the command in a tree the caller did not ask for.
    [ -z "${CARGO_TARGET_DIR:-}" ] || { echo "with-slot.sh: --slot contradicts the preset CARGO_TARGET_DIR" >&2; exit 2; }
fi

[ -n "${CARGO_TARGET_DIR:-}" ] && { relocate_tmp; exec "$@"; }

. "$(dirname "${BASH_SOURCE[0]}")/slot-pool.sh" || exit 2
lease_gate_target with-slot.sh "$slot" || exit 2
echo "with-slot.sh: CARGO_TARGET_DIR=$CARGO_TARGET_DIR (leased until this command exits)" >&2
relocate_tmp
exec "$@"
