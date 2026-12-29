#!/usr/bin/env bash
# Run ONE command with the checkout and the build tree at constant paths, in nested user and
# mount namespaces:
#
#   scripts/with-slot.sh scripts/in-canon-ns.sh ./scripts/gate.sh --check
#
# WHY THIS EXISTS. A leased slot keeps its rustc incremental state between runs, but the state
# is keyed by the absolute path of the source. A new checkout (a linked worktree) has a new
# path, so the first build in a reused slot rebuilds every workspace unit: 135 s to 150 s,
# against about 31 s at an unchanged path (measured 2026-11-23, experiments E4 and E5, and a
# full gate 455 s against 660 s in E8; the record is the box `adr` entry "The gate builds at
# one constant path in nested namespaces ...").
#
# WHAT IT DOES. It bind-mounts the current directory at $BASE/src and $CARGO_TARGET_DIR at
# $BASE/target inside a private mount namespace, then runs the command from $BASE/src with
# CARGO_TARGET_DIR=$BASE/target. Run it under scripts/with-slot.sh, so that the lease and its
# eviction (scripts/slot-pool.sh) work with the real checkout path, outside the namespaces.
# Without a CARGO_TARGET_DIR it refuses: a bind mount of nothing has no use.
#
# TWO NAMESPACES. The outer one (`unshare -Urm`) maps the caller to uid 0, which is the only
# way to call mount(2) without privileges. Tests see uid 0 there: two refuse to run as root and
# two expect `Permission denied`. So the inner one (`unshare --user --map-user=<uid>`) maps the
# real uid and gid back and keeps no capabilities. The mounts stay, because the inner namespace
# owns no mount namespace of its own.
#
# SCCACHE. Its server cannot see a bind mount from outside, so the command gets a server of
# its own, on SCCACHE_SERVER_PORT (a random port from 20000 up unless the caller set one). It is
# stopped when the command ends. In E8 the next lease of the same slot was once refused as held
# right after a run; the cause was not isolated, and a server that still holds the lock fd is
# the plausible one.
#
# FALLBACK. When unprivileged user namespaces are not allowed, it prints one line on stderr and
# runs the command as it is, at the real path. It never changes the exit status of the command.
#
# THE MARKER. Before it starts the command it writes `.codescout-canon-path` in $CARGO_TARGET_DIR.
# scripts/slot-pool.sh removes the incremental state of a plain slot when its lessee changes, and
# leaves a slot with this marker alone: here the next lessee builds at the same path and uses it.
#
# CODESCOUT_NS_BASE moves the base (default ~/.cache/codescout-gate-canon).

set -u

[ $# -gt 0 ] || { echo "usage: scripts/with-slot.sh scripts/in-canon-ns.sh <command> [args...]" >&2; exit 2; }
[ -n "${CARGO_TARGET_DIR:-}" ] || { echo "in-canon-ns.sh: CARGO_TARGET_DIR is not set; run this under scripts/with-slot.sh" >&2; exit 2; }

base="${CODESCOUT_NS_BASE:-$HOME/.cache/codescout-gate-canon}"
case "$base" in /*) ;; *) echo "in-canon-ns.sh: CODESCOUT_NS_BASE must be an absolute path" >&2; exit 2;; esac
mkdir -p "$base/src" "$base/target" || exit 2

if ! unshare -Urm true 2>/dev/null; then
    echo "in-canon-ns.sh: unprivileged user namespaces are not available; running at the real path" >&2
    exec "$@"
fi

# Inside the namespaces every checkout is $BASE/src, so scripts/slot-bin/cargo cannot tell two of them apart there. The
# slot changes hands here instead, at the real path, and the run is on record until this process ends (friction
# 2026-12-28: a second checkout in one lease ran the first one's tests).
if [ -n "${CODESCOUT_SLOT_DIR:-}" ] && [ "$CARGO_TARGET_DIR" -ef "$CODESCOUT_SLOT_DIR" ]; then
    ( . "$(dirname "${BASH_SOURCE[0]}")/slot-pool.sh" && SLOT_DIR="$CODESCOUT_SLOT_DIR" \
        && slot_cargo_enter in-canon-ns.sh build ) || exit 2
fi
unset CODESCOUT_SLOT_DIR

export CODESCOUT_NS_BASE_DIR="$base" HOST_UID="$(id -u)" HOST_GID="$(id -g)"
export SCCACHE_SERVER_PORT="${SCCACHE_SERVER_PORT:-$((20000 + RANDOM % 20000))}"
# The marker tells scripts/slot-pool.sh that this slot builds at one constant path, so the incremental
# state of its last lessee is still of use to the next one and is not removed when the lessee changes.
: > "$CARGO_TARGET_DIR/.codescout-canon-path" || echo "in-canon-ns.sh: could not write the marker $CARGO_TARGET_DIR/.codescout-canon-path; the next lease may remove the incremental state" >&2

exec unshare -Urm bash -c '
    set -eu
    mount --bind "$CARGO_TARGET_DIR" "$CODESCOUT_NS_BASE_DIR/target"
    mount --bind "$PWD" "$CODESCOUT_NS_BASE_DIR/src"
    cd "$CODESCOUT_NS_BASE_DIR/src"
    export CARGO_TARGET_DIR="$CODESCOUT_NS_BASE_DIR/target"
    exec unshare --user --map-user="$HOST_UID" --map-group="$HOST_GID" bash -c '"'"'
        "$@"; rc=$?
        sccache --stop-server >/dev/null 2>&1
        exit $rc'"'"' inner "$@"
' outer "$@"
