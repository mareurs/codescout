#!/usr/bin/env bash
# scripts/commit-mine.sh — commit exactly the paths YOU staged, on a shared index.
#
#   usage:  scripts/commit-mine.sh -m "message" [other git-commit message options]
#
# WHY IT EXISTS
#
# On this checkout every session shares one index, and there was a state with no compliant
# commit at all: your staged change is COUPLED to a file a peer is also editing (a bug file
# and the `**Members:**` line naming it). A bare commit is refused because the index holds
# the peer's paths; a pathspec commit is refused because it takes the whole WORKING-TREE file,
# peer's unstaged hunk included; committing the bug file alone is refused because the class
# gained a member its ledger line does not name. Each guard is right, and their intersection
# was empty (docs/issues/archive/2026-09-01-two-correct-pre-commit-guards-have-an-empty-intersection.md).
#
# HOW
#
#   1. Ask the foreign-index guard which staged paths are yours (`--classify`). This script
#      does not look owners up itself: a second copy of that lookup would be a second site of
#      one law, and this repo already paid for one such pair drifting.
#   2. Refuse a staged rename whose two halves have different owners. Committing only your
#      half would turn their move into a copy, or into a deletion.
#   3. Build a PRIVATE index: HEAD, plus the shared index's entry for each path that is yours.
#   4. `git commit` from it. Every commit hook reads GIT_INDEX_FILE, so each one judges exactly
#      this set; the stage-log recorder ignores any index but $GIT_DIR/index, so the durable
#      ownership log is untouched.
#
# The SHARED index needs no repair afterwards. An entry you own holds the blob you just
# committed, so it simply stops differing from HEAD — and a peer's next bare commit carries
# only their own paths. tests/commit-mine.sh F2 is that claim, as an assertion.
#
# WHAT IT DOES NOT SOLVE: one index entry holding two authors' hunks, i.e. a peer re-staged a
# file on top of yours. Ownership is recorded per (blob, path), so that entry is theirs and is
# left out, and any refusal that follows is correct rather than a false alarm. Splitting
# inside one entry would need hunk-level ownership, which nothing records.
#
# Exit: 0 committed | 1 nothing of yours, a split rename, or the commit was refused
#       2 usage (no or conflicting/invalid session identity, missing identity helper, or an
#         argument that re-selects paths) | 3 cannot classify
set -uo pipefail

_identity_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" 2>/dev/null && pwd)"
# Unlike a git hook, this is a user-run script: a missing helper is a clear refusal, not a silent
# fall back to "no identity".
if [ -z "$_identity_dir" ] || ! . "$_identity_dir/publish-identity.sh" 2>/dev/null; then
    echo "commit-mine: cannot load scripts/publish-identity.sh (looked next to this script), so the" >&2
    echo "  caller's session identity cannot be resolved." >&2
    exit 2
fi
# publish_identity prints the principal (bare id for Claude, codex:<id> for Codex, agy:<id> for
# agy), nothing when no identity is set, and exits 2 with its own reason on stderr for a conflict or invalid id.
me="$(publish_identity)" || exit 2
if [ -z "$me" ]; then
    echo "commit-mine: no session identity was found (none of CLAUDE_CODE_SESSION_ID, CODEX_SESSION_ID" >&2
    echo "  or ANTIGRAVITY_CONVERSATION_ID resolves to one); run this from inside a Claude Code, Codex" >&2
    echo "  or agy (Antigravity CLI) session." >&2
    echo "  This helper will not guess whose staged paths are whose." >&2
    exit 2
fi

# Anything that makes git choose paths itself, or skip the hooks, defeats the one thing
# this does. A message that is literally one of these words is refused too: loud and
# harmless, where accepting a real one would be silent.
for arg in "$@"; do
    case "$arg" in
        --|-a|--all|-i|--include|-o|--only|-p|--patch|--interactive|--amend|-n|--no-verify)
            echo "commit-mine: \`$arg\` is refused. It re-selects paths from the working tree," >&2
            echo "  rewrites a commit that may be a peer's, or skips the hooks — each of which" >&2
            echo "  is what this helper exists to avoid. Stage what you mean with \`git add\`," >&2
            echo "  then pass only message options (-m, -F, -C, --signoff, ...)." >&2
            exit 2 ;;
    esac
done

root="$(git rev-parse --show-toplevel 2>/dev/null)" || { echo "commit-mine: not in a git repo" >&2; exit 2; }
guard="$root/scripts/pre-commit-foreign-index.sh"

# The SHARED index, whatever the caller exported: the classification is about it.
classified="$(env -u GIT_INDEX_FILE bash "$guard" --classify)"
rc=$?
if [ "$rc" -ne 0 ]; then
    echo "commit-mine: could not tell whose staged paths are whose (guard exit $rc)." >&2
    echo "  If the index holds only your own work, a plain \`git commit\` is judged by the" >&2
    echo "  same guard; this helper will not guess ownership it cannot read." >&2
    exit "$rc"
fi

mine=()
declare -A is_mine=() owner_of=()
while IFS=$'\t' read -r kind owner path; do
    [ -n "$path" ] || continue
    case "$kind" in
        mine) mine+=("$path"); is_mine["$path"]=1 ;;
        theirs) owner_of["$path"]="$owner" ;;
    esac
done <<< "$classified"

# `-` is the recorder's "could not attribute" stamp, and it is NOT a peer: the same file's
# other readers (pre-commit-foreign-index.sh) name it "unrecorded" and warn it "is frequently a
# peer's" and may equally be the caller's own, because `git add -p` and `git update-index
# --cacheinfo` are not staging commands to the recorder. So the two kinds are told apart here.
# Printing `-` as "staged by -" and closing with "left N for their owners" (fe8affc7) claimed an
# owner exists, which is false for exactly the paths most likely to be a coupled part of the
# caller's own change.
named_left=() unattributed_left=()
for p in "${!owner_of[@]}"; do
    if [ "${owner_of[$p]}" = "-" ]; then
        unattributed_left+=("$p")
    else
        named_left+=("$p")
    fi
done

if ((${#named_left[@]})); then
    echo "commit-mine: leaving staged — not yours:" >&2
    for p in "${named_left[@]}"; do
        printf '    %s    (staged by %s)\n' "$p" "${owner_of[$p]}" >&2
    done
fi
if ((${#unattributed_left[@]})); then
    echo "commit-mine: leaving staged — UNATTRIBUTED (the stage log cannot say whose; \`-\` is not a peer):" >&2
    for p in "${unattributed_left[@]}"; do
        printf '    %s\n' "$p" >&2
    done
    echo "  One of these can be YOUR OWN hunk: the recorder does not see \`git add -p\` or \`update-index\`" >&2
    echo "  as staging, and a directory, \`.\`, \`-A\` or \`git rm --cached -r\` names no file, so it stamps" >&2
    echo "  what they stage \`-\`. Unstage (git reset -q -- <file>) and stage again by exact file name" >&2
    echo "  (git add -- <file>; git rm --cached -- <file>); a repeat add of identical content does not" >&2
    echo "  re-record. This commit does NOT contain them, so if what you are committing depends on one," >&2
    echo "  it lands without it. Read \`git diff --cached -- <path>\`:" >&2
    echo "  yours and needed -> stage it so the recorder attributes it (docs/conventions/" >&2
    echo "  shared-checkout-commit-sequence.md § The entangled single file, \"A hunk the recorder can" >&2
    echo "  attribute\"), then re-run; not yours -> leave it; cannot tell -> scripts/peer-sessions.sh." >&2
fi

if ! ((${#mine[@]})); then
    echo "commit-mine: nothing staged is yours — nothing to commit." >&2
    exit 1
fi

# A rename is ONE change stored as two index paths. `--classify` reads with --no-renames, so
# it sees the halves separately; pair them here, and refuse if they are split across owners.
split=0
while IFS=$'\t' read -r status src dst; do
    case "$status" in R*) ;; *) continue ;; esac
    if { [ -n "${is_mine[$src]:-}" ] && [ -n "${owner_of[$dst]:-}" ]; } ||
       { [ -n "${is_mine[$dst]:-}" ] && [ -n "${owner_of[$src]:-}" ]; }; then
        printf 'commit-mine: a staged rename spans two owners: %s -> %s\n' "$src" "$dst" >&2
        split=1
    fi
done < <(env -u GIT_INDEX_FILE git diff --cached --name-status -M 2>/dev/null)
if ((split)); then
    echo "  Committing only your half would turn the move into a copy or a deletion. Ask the" >&2
    echo "  other owner (/codescout-companion:reaching-peer-sessions), or commit it as the" >&2
    echo "  joint archive it is — the foreign-index refusal names the ack for that." >&2
    exit 1
fi

git_dir_abs="$(cd "$(git rev-parse --git-dir)" && pwd -P)" || exit 1
priv="$git_dir_abs/commit-mine-index.$$"
trap 'rm -f "$priv" "$priv.lock"' EXIT

commit_base=$(git rev-parse --verify HEAD) || exit 1
commit_ref=$(git symbolic-ref --quiet HEAD) || commit_ref=""
GIT_INDEX_FILE="$priv" git read-tree "$commit_base" || exit 1
staged_entries=()
for p in "${mine[@]}"; do
    # --literal-pathspecs: a path containing `*` or `?` must name itself, not a glob.
    entry="$(env -u GIT_INDEX_FILE git --literal-pathspecs ls-files -s -- "$p")" || exit 1
    staged_entries+=("$entry")
    if [ -z "$entry" ]; then
        GIT_INDEX_FILE="$priv" git update-index --force-remove -- "$p" || exit 1
        continue
    fi
    read -r mode blob stage _ <<< "$entry"
    if [ "$stage" != "0" ]; then
        printf 'commit-mine: %s is unmerged (stage %s); resolve it first\n' "$p" "$stage" >&2
        exit 1
    fi
    GIT_INDEX_FILE="$priv" git update-index --add --cacheinfo "$mode,$blob,$p" || exit 1
done

GIT_INDEX_FILE="$priv" git commit "$@"
rc=$?
if [ "$rc" -eq 0 ]; then
    closing="commit-mine: committed ${#mine[@]} path(s) of yours"
    # "For their owners" asserts an owner exists, so it is said only when one is named, or when
    # nothing at all was left (the unchanged line for the ordinary case).
    if ((${#named_left[@]})) || ! ((${#unattributed_left[@]})); then
        closing="$closing; left ${#named_left[@]} staged for their owners"
    fi
    if ((${#unattributed_left[@]})); then
        closing="$closing; ${#unattributed_left[@]} unattributed (one may be yours — see above)"
    fi
    printf '%s.\n' "$closing" >&2
elif [ "$rc" -eq 128 ] &&
     head_now=$(git rev-parse --verify HEAD) &&
     [ "$head_now" != "$commit_base" ] &&
     [ "$(git symbolic-ref --quiet HEAD)" = "$commit_ref" ] &&
     git merge-base --is-ancestor "$commit_base" "$head_now" &&
     git --literal-pathspecs diff --quiet "$commit_base" "$head_now" -- "${mine[@]}"; then
    # Compare the shared entries with the ones copied to the private index, including deletions.
    for i in "${!mine[@]}"; do
        if ! entry=$(env -u GIT_INDEX_FILE git --literal-pathspecs ls-files -s -- "${mine[$i]}") ||
           [ "$entry" != "${staged_entries[$i]}" ]; then
            exit "$rc"
        fi
    done
    printf '%s\n' 'commit-mine: HEAD moved. Your staged entries are unchanged and the new HEAD leaves those paths alone.' >&2
    printf '%s\n' '  To retry, rerun the same `commit-mine.sh` command.' >&2
fi
exit "$rc"
