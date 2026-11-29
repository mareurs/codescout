#!/usr/bin/env bash
# pre-commit-anchor-gate.sh — WARN when a commit removes code that a live spec or plan is
# anchored at.
#
# WHAT IS ASKED. A document under docs/superpowers/specs or plans may carry anchors
# (`codescout anchors <doc>`): the code symbols it rests on. `codescout anchor-gate --staged`
# lists the live documents whose anchored target can be cut at HEAD and cannot be cut in the
# index (deleted, moved, renamed). This script prints that answer and lets the commit go: it
# WARNS and never refuses, so its exit status is 0 on every path.
#
# WHEN IT RUNS. Whenever the commit stages anything. The binary reads only the staged files that
# some live anchor names, so the cost does not grow with the commit.
#
# READ-ONLY AND NO COMPILE. It reads git through the binary and never builds. GIT_INDEX_FILE is
# inherited on purpose: git points it at the index the commit will use.
#
# DEGRADE OPEN AND LOUDLY. No live binary (probed in order: $CODESCOUT_BIN,
# target/release/codescout in this checkout, `codescout` on PATH; live means `anchor-gate --help`
# runs), an exit 2 (it could not ask), or any other exit passes the commit and says so on stderr.
set -uo pipefail

root="$(git rev-parse --show-toplevel 2>/dev/null)" || {
    echo "anchor-gate: NOT CHECKED — \`git rev-parse --show-toplevel\` failed, so the repository could not be located." >&2
    exit 0
}
cd "$root" || exit 0

# A commit that stages nothing has nothing to remove.
git diff --cached --quiet 2>/dev/null && exit 0

bin=""
for cand in "${CODESCOUT_BIN:-}" "$root/target/release/codescout" "$(command -v codescout 2>/dev/null || true)"; do
    [ -n "$cand" ] && [ -x "$cand" ] && "$cand" anchor-gate --help >/dev/null 2>&1 && { bin="$cand"; break; }
done
if [ -z "$bin" ]; then
    echo "anchor-gate: NOT CHECKED — no live codescout binary with an \`anchor-gate\` command." >&2
    echo "  Passing open: this check cannot ask its question. Build one (\`cargo rb\`) to re-arm it." >&2
    exit 0
fi

errf="$(mktemp)" || exit 0
trap 'rm -f "$errf"' EXIT

out="$("$bin" anchor-gate --staged --project "$root" 2>"$errf")"
rc=$?

case "$rc" in
    0)
        [ ! -s "$errf" ] || cat "$errf" >&2
        exit 0
        ;;
    1)
        echo "anchor-gate: WARNING — this commit removes code that a live document rests on:" >&2
        printf '%s\n' "$out" >&2
        [ ! -s "$errf" ] || cat "$errf" >&2
        exit 0
        ;;
    2)
        if [ -n "$out" ]; then
            printf 'anchor-gate: %s\n' "$out" >&2
        else
            echo "anchor-gate: NOT CHECKED — \`codescout anchor-gate\` exited 2 and printed no reason." >&2
        fi
        [ ! -s "$errf" ] || sed 's/^/  stderr: /' "$errf" >&2
        echo "  Passing open: the gate could not ask its question." >&2
        exit 0
        ;;
    *)
        echo "anchor-gate: NOT CHECKED — \`codescout anchor-gate\` exited $rc, which is not a verdict." >&2
        [ -z "$out" ] || printf '  stdout: %s\n' "$out" >&2
        [ ! -s "$errf" ] || sed 's/^/  stderr: /' "$errf" >&2
        echo "  Passing open: a crash is not grounds to refuse your commit." >&2
        exit 0
        ;;
esac
