#!/usr/bin/env bash
# Run `cargo rb` only when this checkout actually contains what origin has — and refuse
# to guess when it cannot find out. After a build of the installed file it marks the release
# and tells this session's launcher to take it. `rb.sh --mark` only marks: use it after you
# copied a build from another target folder over the installed one.
#
# WHY THIS EXISTS
# `docs/trackers/embedder-stack-ops-session-log.md` § F-6.
#
#   Measured 2026-09-15. PR #20 merged to `origin/experiments` at 13:22; the operator ran
#   `cargo rb` at 14:08 and `/mcp` to pick up the fix. THE BINARY DID NOT CONTAIN IT —
#   local HEAD was 5 commits behind origin, so cargo compiled a tree three minutes short
#   of the reconciling push and exited 0.
#
#   EVERY AVAILABLE SIGNAL SAID THE REBUILD WAS CURRENT. `cargo rb` exited 0. The binary's
#   mtime updated. `~/.cargo/bin/codescout` resolved through the symlink. `--version`
#   returned 0.15.0 — unchanged by the merge, so it discriminated nothing. `doc --help`
#   succeeded, which proves the librarian is compiled in and not which schema it carries.
#   Nothing anywhere reported "you built a tree that does not contain what you merged."
#
#   Cost: one wasted rebuild plus a reconnect, and a window in which the operator believed
#   a WAL-backup fix was live when it was not.
#
# WHY A WRAPPER AND NOT A BETTER HABIT
# `cargo rb` is an alias in `.cargo/config.toml`, and a cargo alias cannot run a
# precondition — there is no hook to hang this on. Same shape as `scripts/gate.sh`
# wrapping the four gate commands, and the same argument: CLAUDE.md § Observer Blindness
# position 3 asks that the correct path END IN A SAFE STATE, so compliance leaves nothing
# armed. "Remember to check whether you are behind" is the policy that already failed.
#
# WHY IT FETCHES, WHICH IS THE WHOLE DESIGN
# `git rev-list --count HEAD..@{upstream}` reads `origin/<branch>`, a LOCAL ref that is
# only as fresh as your last fetch. Run without fetching it returns 0 on a checkout that
# is badly behind — an instrument correctly reading a stale tree and reporting success,
# which is F-6's own defect reproduced inside its own guard. So this script fetches
# first, and when the fetch FAILS it refuses to answer rather than passing the stale
# reading through. A zero from a ref nobody refreshed is "not looked at", never
# "not behind" — `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`.
#
# WHAT IT DOES NOT CHECK, said plainly so the green is not read as wider than it is:
# whether the working tree equals origin. It answers "does my HEAD contain what origin has?"
# and, separately, WARNS (does not refuse) when the tree holds uncommitted Rust or manifest
# changes, yours or a peer's, because `cargo rb` builds the working tree. Being level with
# origin does not make the tree equal to origin, and on this checkout it usually is not.
# F-6's standing instruction is unchanged for everything else: after any rebuild you are
# relying on, ASK THE BINARY WHAT IT DOES, NOT WHAT IT IS.

set -u

# THE BUILD COMMAND, overridable ONLY so this script's own suite can assert the ALLOW
# path. A guard exercised only on its refusals is indistinguishable from one that refuses
# everything, and the allow path here ends in a multi-minute `--release` build that no
# test can run. This is the seam that makes a positive control possible; it is not a
# feature, and nothing in the repo sets it outside `tests/rb-guard.sh`.
: "${CODESCOUT_RB_BUILD_CMD:=cargo rb}"

# WARN WHEN THE TREE HOLDS UNCOMMITTED RUST. `cargo rb` builds the WORKING TREE, so a peer's
# uncommitted edit lands in the binary that every session takes. Level with origin says
# nothing about it (docs/boxes/runtime/residuals/2026-11-19-door-rows-exist-only-in-builds-that-contain-the-door-and-the.md).
# A warning and not a refusal: on a shared checkout the tree is rarely clean, and refusing would
# make a rebuild impossible. Silent outside a git checkout, and when git cannot answer.
warn_uncommitted_rust() {
    local top dirty
    top=$(git rev-parse --show-toplevel 2>/dev/null) || return 0
    # --untracked-files=all: without it git collapses a new untracked directory to `?? crates/`, and the
    # warning would not name the file (tests/rb-guard.sh "a crate source counts").
    dirty=$(git -C "$top" status --short --untracked-files=all -- src crates Cargo.toml Cargo.lock 2>/dev/null) || return 0
    [ -n "$dirty" ] || return 0
    cat >&2 <<EOF
rb.sh: WARNING — the working tree holds uncommitted changes to Rust sources or manifests:

$(printf '%s\n' "$dirty" | head -10 | sed 's/^/      /')

  \`cargo rb\` builds the WORKING TREE, so the binary will carry them, and EVERY session will
  run them: by itself with a launcher, else after /mcp. They may be a peer's, not yours. Not
  refused: on a shared checkout the tree is rarely clean. To build only what is committed, use a clean worktree of
  the branch (\`git worktree add\`), build there and copy the binary to the installed path.
  After the build, ASK THE BINARY WHAT IT DOES, not what it was built from.

EOF
}

# WARN WHEN RUST CHANGED SINCE THE LAST GREEN GATE. The gate runs once per release, not once per branch
# (docs/RELEASE.md § The gate runs once per release), so a release is the moment that must know whether the
# tree it ships was gated. The record is the pool log gate.sh already writes: `gate_runs.py --last-green` prints
# the head of the newest full green run on a clean tree. The check compares that commit with HEAD on the Rust
# paths only (src, crates, Cargo.toml, Cargo.lock) and names what differs. A warning and not a refusal, like the
# uncommitted-Rust one: a refusal would block a rebuild on a machine that cannot run the gate. It says what it
# did not find: the log is per machine, and a run on another machine, with the log off, or killed before its
# summary leaves no line. Silent outside a git checkout, and when Rust is unchanged since the green run.
warn_ungated_rust() {
    local top green changed n
    top=$(git rev-parse --show-toplevel 2>/dev/null) || return 0
    green=$(python3 -I "$_rb_here/gate_runs.py" --last-green 2>/dev/null) || green=""
    if [ -z "$green" ]; then
        cat >&2 <<EOF
rb.sh: WARNING — no green gate run is on record on this machine (the pool log has none, or cannot be read),
  so this build is not known to be gated. Run ./scripts/gate.sh on this tree first (docs/RELEASE.md § The gate runs once per release).

EOF
        return 0
    fi
    if ! git -C "$top" cat-file -e "$green^{commit}" 2>/dev/null; then
        printf 'rb.sh: WARNING — the last green gate ran on commit %s, which this repository does not have, so this build is not known to be gated.\n  Run ./scripts/gate.sh on this tree first.\n\n' "$(printf '%s' "$green" | cut -c1-9)" >&2
        return 0
    fi
    changed=$(git -C "$top" diff --name-only "$green" HEAD -- src crates Cargo.toml Cargo.lock 2>/dev/null) || return 0
    [ -n "$changed" ] || return 0
    n=$(printf '%s\n' "$changed" | wc -l)
    cat >&2 <<EOF
rb.sh: WARNING — Rust changed since the last green gate (commit $(printf '%s' "$green" | cut -c1-9)): $n file(s), so this build is not known to be gated:

$(printf '%s\n' "$changed" | head -10 | sed 's/^/      /')

  Run ./scripts/gate.sh on this tree first (docs/RELEASE.md § The gate runs once per release). Not refused.

EOF
}

# AFTER A SUCCESSFUL BUILD, SAY WHO DOES NOT HAVE IT. A rebuild replaces the binary every
# session's codescout server runs, and each of them keeps the OLD inode until its launcher
# swaps it, or without one until its operator types /mcp. Nothing reported that split, so a fix was "shipped" from the
# builder's side and absent everywhere else
# (docs/boxes/quality/bugs/2026-12-01-a-rebuild-reaches-the-rebuilding-session-only-every-other.md).
# This is the one place that knows a rebuild just happened, so it prints the per-session
# fleet here instead of leaving it to a pull instrument nobody thinks to run.
#
# The fleet command is overridable for the same reason the build is. Without a seam every
# allow row of `tests/rb-guard.sh` would print this machine's live /proc, and no
# assertion there could be hermetic. It runs ONLY when the build succeeds: a failed build
# replaced nothing. Its own failure never changes the exit status, which stays the build's.
_rb_here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# The plugins of the sibling claude-plugins checkout name codescout's tools, parameters and subcommands. Their own checker reads them
# against the binary just built, so the author of a rename sees the texts it broke. It reports and never fails a build: the texts are
# corrected in claude-plugins, whose release the same check blocks.
check_plugin_texts() {
    local top common checker binary
    top=$(git rev-parse --show-toplevel 2>/dev/null) || return 0
    common=$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null) || return 0
    checker="$(dirname "$(dirname "$common")")/claude-plugins/scripts/check-codescout-surface.py"
    [ -f "$checker" ] || return 0
    binary="${CARGO_TARGET_DIR:-$top/target}/release/codescout"
    printf '\nrb.sh: do the texts of claude-plugins name what this binary serves?\n' >&2
    if [ -x "$binary" ]; then
        timeout 120 python3 "$checker" --bin "$binary" >&2 || true
    else
        printf 'NOT CHECKED: no binary at %s\n' "$binary" >&2
    fi
}

# THE RELEASE STEP. The release marker names the installed build; the launcher of each session
# swaps its server to it, and `release take` tells this session's launcher to do that after the
# call that runs now. Overridable like the build: both write to this user's real state folder or
# signal a live process.
_rb_installed="${HOME:-}/.cargo/bin/codescout"

# release_step mark|take: runs it and says what came of it in one line. `release mark` refuses a
# binary that `codescout` on the PATH does not lead to, and inside a session that name is a link
# to the server's own binary, so the folder of the installed one goes first.
release_step() {
    local out
    local -a cmd=("$_rb_installed" release)
    [ -z "${CODESCOUT_RB_RELEASE_CMD:-}" ] || read -r -a cmd <<<"$CODESCOUT_RB_RELEASE_CMD"
    if out=$(PATH="${_rb_installed%/*}:$PATH" "${cmd[@]}" "$1" 2>&1); then
        printf 'rb.sh: %s\n' "$out" >&2
        return 0
    fi
    out=${out//$'\n'/ }
    printf 'rb.sh: WARNING — release %s failed: %s\n' "$1" "${out#Error: }" >&2
    return 1
}

# Marks the build when it is the installed file, and takes it for this session. The built file is
# not the installed one in a linked worktree or with another CARGO_TARGET_DIR.
release_built() {
    local top built
    top=$(git rev-parse --show-toplevel 2>/dev/null) || top=$PWD
    built="${CARGO_TARGET_DIR:-$top/target}/release/codescout"
    echo >&2
    if [ ! -f "$built" ]; then
        echo "rb.sh: not marked: no build at $built. When the new build is at $_rb_installed, run: $_rb_here/rb.sh --mark" >&2
        return 0
    fi
    if [ ! "$built" -ef "$_rb_installed" ]; then
        echo "rb.sh: not marked: $built is not the installed codescout. After you copy it to $_rb_installed, run: $_rb_here/rb.sh --mark" >&2
        return 0
    fi
    release_step mark || return 0
    if [ -n "${CLAUDE_CODE_SESSION_ID:-}" ] \
        || [ "${ANTIGRAVITY_AGENT:-}" = "1" ] \
        || [ -n "${CODEX_THREAD_ID:-}" ] \
        || [ -n "${CODEX_SESSION_ID:-}" ]; then
        release_step take || true
    fi
}

build_and_exit() {
    warn_uncommitted_rust
    warn_ungated_rust
    # A machine that bounds its builds (CODESCOUT_GATE_BUILDS, gate_turn_take) makes the release build
    # wait too. The turn ends with the build, not with the reports below, and the build does not inherit the lock: an
    # sccache server that cargo starts would keep it.
    . "$_rb_here/slot-pool.sh" || exit 2
    gate_turn_take rb.sh || exit 2
    export CODESCOUT_RUSTC_THREADS=0 # a release is built by the compiler as it ships, also inside a with-slot.sh lease
    [ -z "${CARGO_TARGET_DIR:-}" ] || rustc_units_settle rb.sh "$CARGO_TARGET_DIR"
    # shellcheck disable=SC2086  # deliberate word-splitting: the override is a command line
    ( [ -z "${GATE_TURN_FD:-}" ] || exec {GATE_TURN_FD}>&-; exec $CODESCOUT_RB_BUILD_CMD "$@" )
    local rc=$?
    [ -z "${GATE_TURN_FD:-}" ] || exec {GATE_TURN_FD}>&-
    if [ "$rc" -eq 0 ]; then
        # Before the fleet report, so that the report can say who takes it by itself.
        release_built
        if [ -n "${CODESCOUT_RB_FLEET_CMD:-}" ]; then
            # shellcheck disable=SC2086
            $CODESCOUT_RB_FLEET_CMD >&2 || true
        else
            echo >&2
            bash "$_rb_here/stale-servers.sh" --sessions >&2 || true
        fi
        check_plugin_texts
    fi
    exit "$rc"
}

if [ "${1:-}" = "--mark" ]; then
    release_step mark
    exit
fi

# Not a git checkout: nothing to be behind. Build and get out of the way — a guard that
# refuses where its question is meaningless is just an outage.
if ! git rev-parse --git-dir >/dev/null 2>&1; then
    build_and_exit "$@"
fi

branch=$(git rev-parse --abbrev-ref HEAD 2>/dev/null || echo HEAD)

# Detached HEAD or no configured upstream. NOT refused: both are legitimate states (a
# bisect, a probe worktree, a fresh clone of a branch nobody tracks), and this script has
# no business blocking them. But it says so, because silence here is indistinguishable
# from a clean check that passed — which is the class the script exists to fix.
if ! upstream=$(git rev-parse --abbrev-ref --symbolic-full-name '@{upstream}' 2>/dev/null); then
    cat >&2 <<EOF
rb.sh: no upstream configured for '$branch', so "am I behind origin?" has no answer here.
  Building anyway — this is a normal state for a detached HEAD, a probe worktree, or a
  branch nobody tracks, and refusing would block work over a question that does not apply.
  Said out loud because an unremarked pass reads exactly like a check that succeeded.

EOF
    build_and_exit "$@"
fi

# THE FETCH IS THE CHECK. Without it the count below is computed against whatever
# `origin/$branch` happened to be at your last fetch, and returns 0 on a checkout that is
# badly behind. Read the header if this looks like belt-and-braces: the stale-ref reading
# is F-6's exact defect, one layer up.
if ! git fetch --quiet origin "$branch" 2>/dev/null; then
    cat >&2 <<EOF
rb.sh: REFUSING — the fetch of origin/$branch failed, so this script cannot tell whether
  your HEAD contains what origin has.

  It is refusing rather than proceeding, and the distinction is the point: without a
  fetch, \`git rev-list --count HEAD..@{upstream}\` reads a local ref frozen at your last
  fetch and returns 0 for a checkout that is arbitrarily far behind. That zero would mean
  NOT LOOKED AT and would read as NOT BEHIND — which is the exact failure this script
  exists to prevent, so producing it here would be worse than having no script.

  If you are offline or origin is unreachable and you want the build anyway:

      CODESCOUT_RB_ACK=behind ./scripts/rb.sh

  That records a decision instead of hiding a question. After it, verify the binary
  BEHAVIOURALLY rather than trusting the build — mtime and exit status are uninformative
  in both directions (F-6's table). Run it from a scratch git repository outside this checkout,
  not from this checkout: in a checkout that has opted in to the derived
  index (the committed \`/.codescout/derived.db*\` ignore line) the CLI reads that index,
  and the first read builds <git root>/.codescout/derived.db. A scratch git repository that
  commits that ignore line has an empty index, so the command exits 0 with count 0:

      ( d="\$(mktemp -d)" && git init -q "\$d" && cd "\$d" && echo '/.codescout/derived.db*' > .gitignore && git add .gitignore && git commit -q -m init && codescout doc find --kind tracker )
EOF
    [ "${CODESCOUT_RB_ACK:-}" = "behind" ] || exit 2
    echo "rb.sh: CODESCOUT_RB_ACK=behind set — building on an unverified tree." >&2
    build_and_exit "$@"
fi

behind=$(git rev-list --count "HEAD..$upstream" 2>/dev/null || echo unknown)

if [ "$behind" = "unknown" ]; then
    echo "rb.sh: REFUSING — could not count commits between HEAD and $upstream." >&2
    echo "  Set CODESCOUT_RB_ACK=behind to build anyway." >&2
    [ "${CODESCOUT_RB_ACK:-}" = "behind" ] || exit 2
elif [ "$behind" -ne 0 ]; then
    cat >&2 <<EOF
rb.sh: REFUSING — HEAD is $behind commit(s) behind $upstream, so \`cargo rb\` would
  compile a tree that does not contain what origin has, exit 0, update the binary's
  mtime, and ship it. That is F-6 exactly, and it cost a wasted rebuild plus a window in
  which a fix was believed live and was not.

  What origin has and you do not:

$(git log --format='      %h  %s' "HEAD..$upstream" | head -10)

  THE REMEDY IS NOT AUTOMATIC, and that is deliberate on a shared checkout. Moving HEAD
  here moves it for EVERY session in this working tree, several of which may hold
  uncommitted work on it — so this script will not run a pull for you. Pick one:

    * You own the tree state right now:   git pull --rebase
      Check first who else is live:       ./scripts/peer-sessions.sh
    * You are deliberately building an older tree (a bisect, reproducing a defect):
                                          CODESCOUT_RB_ACK=behind ./scripts/rb.sh

  The second is not a bypass to reach for when the first is inconvenient. It records
  that you decided to build a known-stale tree — which is a real and legitimate thing to
  do, and a different act from not having looked.
EOF
    if [ "${CODESCOUT_RB_ACK:-}" != "behind" ]; then
        exit 1
    fi
    echo >&2
    echo "rb.sh: CODESCOUT_RB_ACK=behind set — building $behind commit(s) behind origin, deliberately." >&2
fi

build_and_exit "$@"
