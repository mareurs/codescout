#!/usr/bin/env bash
#
# Record WHICH SESSION staged each blob currently in the index.
#
# WHY THIS EXISTS
# ---------------
# A checkout has exactly one `.git/index`, and on this machine several Claude Code
# sessions share it. `git add <path>` writes to that shared index, and a bare
# `git commit` commits the WHOLE index — so a session that stages one file and then
# commits takes everything any peer left staged, under its own message.
#
# Measured 2026-09-01: a `git add` on a single file joined an index that already held
# 16 foreign staged files; a bare `git commit` would have taken all 16. Separately,
# a peer's entire OB-6 promotion was committed this way inside a commit about
# something else. Full record:
#   docs/boxes/quality/bugs/2026-12-01-a-peer-session-s-commit-captured-this-session-s-in-flight.md
#
# This hook does the recording; scripts/pre-commit-foreign-index.sh does the refusing.
# They are separate because the two moments are separate git hooks, and because
# pre-commit.com CANNOT host this one: `post-index-change` is absent from HOOK_TYPES
# in its clientlib.py (verified against the installed 4.6.2). See
# scripts/install-hooks.sh.
#
# MECHANISM, measured 2026-09-01
# ------------------------------
# `post-index-change` fires on every index write (`man githooks`: "invoked when the
# index is written in read-cache.c do_write_locked_index"), which includes `git add`.
# `CLAUDE_CODE_SESSION_ID` reaches a git hook and is injected per child spawn, so the
# value here is the CURRENT conversation id.
#
# Ownership is keyed on the pair (staged blob, path), not on the path alone. A blob is
# the content itself, so a later index write that does not change the content — a
# `git status` stat-refresh, for instance — introduces no new pair and reassigns
# nothing. Rows for pairs no longer staged are carried forward marked `retained`
# (newest first, at most STAGE_LOG_MAX_RETAINED, 1000 by default), so ownership
# survives a transiently empty index and the log stays bounded. A reader that names a
# stager must match the (blob, path) pair staged NOW, never the path alone.
#
# THE STAGER WINS, NOT THE FIRST OBSERVER. This is the correction that matters.
# `post-index-change` fires on EVERY index write, and measured 2026-09-01 that includes
# `git status --short` as well as `git add`, `git rm --cached` and `git commit`. The
# original rule assigned a new pair to whichever session's hook saw it first — so with
# five sessions polling `git status`, your staged batch was claimed by whoever ran
# `git status` next, not by you. It failed live within two hours: one session came to
# own all 13 staged paths, `src/tools/ast.rs` moved from its real stager to a peer, and
# the guard then passed on a bare commit that swept a staged deletion and broke the build
# (docs/issues/archive/2026-09-01-foreign-index-guard-passed-a-peers-staged-deletion.md).
#
# The discriminator is `/proc/$PPID/cmdline`: this hook runs as a child of the git
# process that wrote the index, so it can read which operation caused the write.
# Measured, one line per invocation:
#
#     git add a.txt        -> [git add a.txt]
#     git commit -qm base  -> [git commit -qm base]
#     git status --short   -> [git status --short]      <- claims nothing now
#     git rm -q --cached   -> [git rm -q --cached a.txt]
#
# A pair first seen during a NON-staging write is recorded `-` (unknown) rather than
# claimed. Unknown reads as foreign to everyone, so the guard over-refuses until the
# pair churns out — recoverable by reading a message — where claiming it goes silent,
# which is not recoverable because nothing is emitted.
#
# WHAT THIS DOES NOT CATCH — say it here, not at the guard
# -------------------------------------------------------
# There is a fail-open race. If a peer runs `git add` and THIS session's hook fires
# first for an unrelated reason before the peer's own hook does, this session records
# the new pair under its own id, and the guard then stays silent on content that is
# not ours. The window is small — a peer's hook runs as part of the same `git add`
# that created the pair — but it is real, and the failure direction is silence rather
# than a false alarm. The common case measured tonight, a peer staging a batch and
# leaving it sitting, is caught reliably, because those rows are written by the
# peer's own hook at their `git add`.
#
# With no resolvable session identity the owner is recorded as `-`. The id comes from
# `scripts/publish-identity.sh`: the bare session id for Claude, `codex:<id>` for Codex, and
# nothing (so `-`) when identity is missing or Claude and Codex variables conflict. That is not a
# fabricated owner: at refuse time `-` is simply not equal to any real session id, so
# terminal-staged content reads as foreign to a session, which is the conservative
# answer. When NOBODY has an id the whole log is `-` and the guard is silent, which is
# honest — without ids there is nothing to discriminate.
set -uo pipefail
# Our own `git diff` can write the index (an opportunistic stat-refresh), which would
# re-enter this hook. Two independent brakes: refuse re-entry, and forbid git from
# taking the optional index lock at all.
[ -n "${CODESCOUT_STAGE_LOG_RUNNING:-}" ] && exit 0
export CODESCOUT_STAGE_LOG_RUNNING=1
export GIT_OPTIONAL_LOCKS=0
git_dir="$(git rev-parse --git-dir 2>/dev/null)" || exit 0
[ -n "$git_dir" ] || exit 0
# A partial commit (`git commit -- <paths>`) runs hooks with GIT_INDEX_FILE pointing at a
# TEMPORARY index -- `$GIT_DIR/next-index-<pid>.lock` -- holding the pathspec content. Any index
# write inside a pre-commit hook fires this recorder, which inherits the variable, so without this
# guard we read that temp index and write rows about it into the DURABLE log: a claim about state
# git deletes moments later, stamped `-` because the writer is not a staging command. The author is
# then refused on their own paths with no route back, since re-`git add`ing byte-identical content
# is not an index write and so never fires this hook.
#
# This log is about ONE resource: the shared index. An index that is not that one has nothing to
# say about ownership, so the correct action is to record NOTHING -- not to attribute better.
# Claiming from a temp index would turn a conservative `-` into a confident wrong owner, which is
# the silent direction this whole design avoids.
#
# `tests/hooks-discrimination.sh`'s `guard()` unsets GIT_INDEX_FILE for the mirror-image reason on
# the reading side; this is the writing side of the same hazard.
# docs/issues/archive/2026-09-02-a-refused-pathspec-commit-stamps-your-own-content-unowned.md
if [ -n "${GIT_INDEX_FILE:-}" ]; then
    case "$GIT_INDEX_FILE" in
        /*) _seen_index="$GIT_INDEX_FILE" ;;
        *) _seen_index="$(pwd -P)/$GIT_INDEX_FILE" ;;
    esac
    _git_dir_abs="$(cd "$git_dir" 2>/dev/null && pwd -P)" || exit 0
    [ -n "$_git_dir_abs" ] || exit 0
    [ "$_seen_index" = "$_git_dir_abs/index" ] || exit 0
fi
log="$git_dir/session-stage-log"
tmp="$log.$$"
# ONE RECORDER RUN AT A TIME. Each run reads the log, builds a replacement and `mv`s it over, so two
# overlapping runs lose a row: the later `mv` installs a file built from a log that did not yet hold the
# earlier run's rows (23 of 60 adds, no lock, three observers in a loop). The lock is held to exit
# (fd 9 closes with the process). The wait is bounded and never fails: a git command must not hang on
# a stuck holder, and a run that cannot lock goes on as before. Without `flock` there is no lock.
# docs/trackers/codescout-usage-frictions.md U-61
if command -v flock >/dev/null 2>&1 && exec 9> "$log.lock" 2>/dev/null; then
    flock -w 5 9 2>/dev/null || true
fi
_identity_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" 2>/dev/null && pwd)"
# A hook must never fail the user's git command because identity could not be resolved: a missing
# helper, a missing python3, an invalid session id, or publish_identity exiting non-zero
# (conflicting Claude/Codex variables) all read as owner `-`.
#
# Identity is read ONLY on the staging path (`me` feeds `claimant` and `foreign_writer`), and
# resolving it costs a python3 start (~150 ms), so it is resolved lazily, once, by `resolve_me`
# below -- an index refresh that stages nothing never pays for it.
# Default stub: replaced by the helper's real definition when it sources cleanly.
publish_principal_equal() { return 1; }
me="-"
resolve_me() {
    local _m=""
    if [ -n "$_identity_dir" ] && . "$_identity_dir/publish-identity.sh" 2>/dev/null; then
        _m="$(publish_identity 2>/dev/null)" || _m=""
    fi
    [ -n "$_m" ] && me="$_m"
    return 0
}
# Retention bound. Tracking only staged pairs is what used to keep this file small, so
# keeping unstaged rows removes that limit and this cap is what replaces it. Overridable
# so the suite can reach the bound -- a cap no test can reach is a cap no test asserts.
max_retained="${STAGE_LOG_MAX_RETAINED:-1000}"
# Did a STAGING operation cause this index write? Only then may we claim a new pair.
# Tokens are NUL-separated; skip argv[0] up to `git`, then skip global flags (`-c`) and
# their `key=value` arguments, and take the first real subcommand. An unreadable or
# unrecognised parent yields "not staging", which downgrades to `-` — the conservative
# direction, since a wrong `-` over-refuses loudly and a wrong claim goes silent.
staging_op() {
    [ -r "/proc/$PPID/cmdline" ] || return 1
    _so_seen_git=0
    _so_skip_value=0
    while IFS= read -r _so_tok; do
        [ -n "$_so_tok" ] || continue
        if [ "$_so_seen_git" = "0" ]; then
            [ "$(basename -- "$_so_tok")" = "git" ] && _so_seen_git=1
            continue
        fi
        if [ "$_so_skip_value" = "1" ]; then
            _so_skip_value=0
            continue
        fi
        case "$_so_tok" in
            # Global flags that consume the NEXT argv token, so the value lands in its
            # own slot. Without this arm the value is classified as the subcommand: a
            # path matches no verb, falls to `*) return 1`, and `git -C <path> add`
            # silently records `-` instead of the stager.
            #
            # SCOPE, measured 2026-09-01 rather than argued: 32 of 1586 real `git add`
            # invocations across this project's session transcripts use `-C` (2.0%), and
            # 0 use the separated `--git-dir <path>` form. Small, not empty -- those 32
            # were mis-attributed, and `-` is recoverable, so the fix is cheap and right.
            #
            # An earlier version of this comment claimed the companion's worktree guard
            # MANDATES `git -C`, making the two guards directly conflict. That was WRONG,
            # and a peer caught it. Probed 2026-09-01: a bare `git add` is NOT blocked by
            # that guard -- it refuses the commit-family verbs (commit/push/reset/rebase/
            # merge/checkout -b). Attribution is recorded at STAGING time, so the
            # compliant path leaves staging bare and attributable, and the mandated `-C`
            # lands on the commit, which claims nothing. The conflict was overstated; the
            # parse bug was not.
            #
            # HAND-MAINTAINED SUBSET, and deliberately so: git exposes no way to ask it
            # which global flags take a value, so this list can only ever be a snapshot.
            # It is safe incomplete. An unlisted value-taking flag leaves its value to be
            # classified below, where it hits `*) return 1` and the pair is recorded `-`
            # -- the OVER-refusing direction this hook already prefers (a987df96):
            # `-` is loud and recoverable, a wrong claim is silent. So a future git flag
            # degrades attribution, never fakes it. Add to this list when one appears.
            #
            # The joined form (`--git-dir=X`) is ONE token and must NOT match here; it
            # falls through to `-*` below, consuming no following token.
            -C | -c | --git-dir | --work-tree | --namespace | --exec-path | --super-prefix)
                _so_skip_value=1
                continue
                ;;
            -*) continue ;;
            *=*) continue ;;
            # `_so_verb` keeps the subcommand for the LOST STAGE check below, which asks
            # a different question of the same token (did this command unstage?).
            add | rm | mv | restore | apply | update-index | stash) _so_verb="$_so_tok"; return 0 ;;
            *) _so_verb="$_so_tok"; return 1 ;;
        esac
    done < <(tr '\0' '\n' < "/proc/$PPID/cmdline" 2>/dev/null)
    return 1
}
# The pathspec the staging command actually NAMED, one per line.
#
# This is what lets a cold log stay honest. Rebuilding from `git diff --cached --raw` sees
# every staged pair, not just the ones this command touched, so claiming all of them for the
# current writer hands a session its peers' work (measured 2026-09-01: A staged f+g, one hook
# run was missed, B staged h, and B owned all three). Naming is the only signal in the write
# itself that separates "pair I just created" from "pair whose row was lost".
#
# Emits nothing for a blanket form (`-A`, `-u`, `.`, a directory), which is deliberate --
# see names_path.
# The paths a patch FILE names, for `git apply`. `apply`'s positional is the patch, never a
# staged path, so without this the verb sits in staging_op()'s list while argv_paths() feeds
# names_path() a filename that can never match -- every `apply --cached` records `-` and the
# foreign-index guard then refuses the stager's own commit
# (docs/issues/archive/2026-09-01-git-apply-cached-stages-but-records-no-owner.md).
#
# STRICT for the same reason names_path is: only DEFAULT-PREFIX headers are read. A patch
# written with --no-prefix, or applied with -p0, emits nothing and the write degrades to `-`.
# Matching loosely here would let a stray `--- ` line inside a patch's own CONTENT -- a diff
# of a diff, which this repo produces -- name a path the invocation never touched, and that
# is the false hit the whole design is built to avoid.
#
# There is deliberately NO separate bail on -p<n>/--directory, and the absence is the
# considered answer rather than an omission. A first version carried one; mutation testing
# killed zero tests with it removed, and no reachable caller could be named for it. Two
# things already cover the ground it claimed: a --no-prefix patch fails the `a/` match above
# and emits nothing, and where a prefixed patch under an odd -p COULD reach names_path, the
# existing-owner lookup (see the `[ -s "$log" ]` branch in the main loop) resolves the row
# before names_path is consulted at all. A guard nothing reaches is decoration however
# loudly it is written, so it was deleted rather than given a test to justify it.
patch_paths() {
    [ -f "$1" ] || return 0
    awk '
        # A pure rename (100% similarity) has no `---`/`+++` lines, only these two. Anchored at
        # column 0, so a diff of a diff, whose content lines start with +, - or a space, cannot
        # name a path the invocation never touched.
        /^rename from / || /^rename to / {
            p = $0
            sub(/^rename (from|to) /, "", p)
            if (p != "") print p
            next
        }
        /^--- a\// || /^\+\+\+ b\// {
            p = substr($0, 5)
            sub(/\t.*$/, "", p)
            # NOT INDEPENDENTLY GUARDED, and that is recorded rather than papered over.
            # Mutation-tested 2026-09-01: deleting this line kills zero tests, because
            # names_path() suffix-matches (`*/$tok`), so an unstripped `a/f.txt` still
            # matches target `f.txt`. No killing case was constructible. It stays because
            # it is a CONTRACT line, not a guard: names_path documents its input as a
            # repo-relative path, and emitting `a/f.txt` would rely on that suffix match to
            # paper over a value that is not one. If names_path ever tightens to exact
            # matching -- the direction its own comment leans -- this line becomes
            # load-bearing with no test to notice it had been removed.
            sub(/^[ab]\//, "", p)
            if (p != "") print p
        }
    ' "$1" 2>/dev/null
}
# The paths a `--pathspec-from-file` list NAMES, one per line (NUL separated lists, from
# `--pathspec-file-nul`, become lines too). The list is explicit, so it names its paths as an argv
# does. `-` is stdin, which the hook cannot read, and an unreadable file names nothing: both
# degrade to the blanket form, as before. A relative file is read from the staging command's
# own working directory, which is not the hook's.
pathspec_file_paths() {
    _pf_file="$1"
    [ "$_pf_file" = "-" ] && return 0
    case "$_pf_file" in
        /*) ;;
        *) _pf_file="/proc/$PPID/cwd/$_pf_file" ;;
    esac
    [ -r "$_pf_file" ] || return 0
    tr '\0' '\n' < "$_pf_file" 2>/dev/null
}
argv_paths() {
    [ -r "/proc/$PPID/cmdline" ] || return 0
    _ap_seen_git=0
    _ap_seen_verb=0
    _ap_verb=""
    _ap_skip=0
    _ap_pf=0
    while IFS= read -r _ap_tok; do
        [ -n "$_ap_tok" ] || continue
        if [ "$_ap_seen_git" = "0" ]; then
            [ "$(basename -- "$_ap_tok")" = "git" ] && _ap_seen_git=1
            continue
        fi
        if [ "$_ap_skip" = "1" ]; then
            _ap_skip=0
            continue
        fi
        if [ "$_ap_pf" = "1" ]; then
            # The word after a bare `--pathspec-from-file`: the list file, whatever it starts with.
            _ap_pf=0
            pathspec_file_paths "$_ap_tok"
            continue
        fi
        if [ "$_ap_seen_verb" = "0" ]; then
            case "$_ap_tok" in
                -C | -c | --git-dir | --work-tree | --namespace | --exec-path | --super-prefix)
                    _ap_skip=1
                    continue
                    ;;
                -*) continue ;;
                *=*) continue ;;
                add | rm | mv | restore | apply | update-index | stash)
                    _ap_seen_verb=1
                    _ap_verb="$_ap_tok"
                    continue
                    ;;
                *) return 0 ;;
            esac
        fi
        case "$_ap_tok" in
            --) continue ;;
            --pathspec-from-file=*)
                pathspec_file_paths "${_ap_tok#*=}"
                continue
                ;;
            --pathspec-from-file)
                _ap_pf=1
                continue
                ;;
            -*) continue ;;
            *)
                if [ "$_ap_verb" = "apply" ]; then
                    patch_paths "$_ap_tok"
                else
                    printf '%s\n' "$_ap_tok"
                fi
                ;;
        esac
    done < <(tr '\0' '\n' < "/proc/$PPID/cmdline" 2>/dev/null)
}
# Did argv name this repo-relative path? STRICT on purpose, and the asymmetry is the whole
# design: a miss records `-`, which over-refuses and a reader recovers from; a false hit
# claims a peer's file, which under-refuses and nothing is emitted for anyone to recover
# from. `a987df96`'s ruling, applied to the fallback it never reached.
#
# Deliberately NOT matched: a directory prefix. `git add src/` stages every file beneath
# src/ INCLUDING a peer's, so treating the subtree as named would be exactly the false hit
# this function exists to avoid. Blanket forms degrade to `-` and that is correct -- a
# blanket add followed by a BARE commit is the capture this guard exists for, so making it
# loud is the point. The pathspec-commit remedy never reads the shared index and is
# unaffected.
names_path() {
    _np_target="$1"
    [ -n "${_NAMED:-}" ] || return 1
    # One lookup per candidate, not a scan of every named path: a bulk add names thousands of
    # paths, and the scan made the run quadratic in them (1226 paths: 38 s). The sets are built
    # once by `build_named_sets`. A token matches the target when it equals it, when it is a
    # `/`-suffix of the target (`*/$tok`), or when the target is a `/`-suffix of the token
    # (`*/$target`).
    [ -n "${_NP_EXACT[$_np_target]+x}" ] && return 0
    [ -n "${_NP_SUFFIX[$_np_target]+x}" ] && return 0
    _np_rest="$_np_target"
    while [[ "$_np_rest" == */* ]]; do
        _np_rest="${_np_rest#*/}"
        [ -n "$_np_rest" ] || break
        [ -n "${_NP_EXACT[$_np_rest]+x}" ] && return 0
    done
    return 1
}
# The lookup sets of `names_path` and `under_named`, built once from `_NAMED`. `_NP_EXACT` holds
# every token, `_NP_SUFFIX` every `/`-suffix of a token, `_UN_DIRS` every token with its trailing
# `/` cut (`.` among them means the whole tree is named).
declare -A _NP_EXACT=() _NP_SUFFIX=() _UN_DIRS=()
build_named_sets() {
    local tok rest
    [ -n "${_NAMED:-}" ] || return 0
    while IFS= read -r tok; do
        [ -n "$tok" ] || continue
        _NP_EXACT[$tok]=1
        rest="$tok"
        while [[ "$rest" == */* ]]; do
            rest="${rest#*/}"
            # An empty subscript is an error in bash and ends the assignment list: a token with
            # a trailing `/` (`git add sub/`) has the empty suffix.
            [ -n "$rest" ] && _NP_SUFFIX[$rest]=1
        done
        rest="${tok%/}"
        [ -n "$rest" ] && _UN_DIRS[$rest]=1
    done <<EOF
$_NAMED
EOF
    return 0
}
# Why the ROUTE is recorded and not just the owner.
#
# `-` is reachable by four branches and the reason is discarded at write time, so the
# paired guard can only ENUMERATE candidates -- and an enumeration in prose froze while
# this file grew two new routes under it
# (docs/issues/archive/2026-09-02-foreign-index-refusal-names-a-cause-no-route-produces.md).
# A fourth column costs one field and makes the true branch knowable at refuse time,
# which is the difference between listing what MIGHT have happened and reporting what
# did. The enumeration cannot be kept correct by care: it was already short by one route
# on the day it was proposed.
#
# STRICTLY DIAGNOSTIC. The refusal decision still keys on the owner column alone, so a
# mis-recorded route can only produce a wrong EXPLANATION -- never a wrong refusal, and
# never a capture. Keep it that way: the moment a route value gates the refusal, a
# recorder bug becomes a correctness bug on a shared index.
# ROUTE ONLY, NEVER OWNERSHIP: is $1 beneath a path argv actually named?
#
# `names_path` deliberately refuses this match, and must keep refusing it -- claiming a
# subtree would hand a session its peers' files, which is the false hit it exists to
# avoid. For the DIAGNOSTIC field the same fact is safe and is the only thing that
# separates a blanket form (argv named a directory covering this path) from a lost row
# (argv named other files, so this pair was already in the index). Getting this wrong is
# not hypothetical: keying the split on "argv named nothing" instead reported every
# directory add as a lost row, because `git add sub/` DOES put `sub` in argv.
under_named() {
    _un_target="$1"
    [ -n "${_NAMED:-}" ] || return 1
    # The same lookup as `names_path`: `.` names the whole tree, and a directory token names the
    # target when it is one of the target's ancestor directories.
    [ -n "${_UN_DIRS[.]+x}" ] && return 0
    _un_rest="$_un_target"
    _un_dir=""
    while [[ "$_un_rest" == */* ]]; do
        _un_dir="${_un_dir:+$_un_dir/}${_un_rest%%/*}"
        _un_rest="${_un_rest#*/}"
        [ -n "$_un_dir" ] || continue
        [ -n "${_UN_DIRS[$_un_dir]+x}" ] && return 0
    done
    return 1
}

# IS THIS RECORDED WRITE ALREADY IN HEAD? Succeeds when the new text the call at usage.db row $2
# put into $4 is found in HEAD's copy of $4 and was NOT already in the copy as of just before the
# write ($3, epoch seconds). Fails -- the write stays live, which is what every earlier version
# of the lookup did -- whenever it cannot show that: no distinctive text, an unreadable row, a
# path HEAD does not hold, a line missing from HEAD, or text that predates the write.
#
# WHY THE TEXT AND NOT A COMMIT. A write is live until a commit carries it, and "a commit of the
# path after the write" is too weak (a commit can take an older staged blob, so it can postdate
# the write and still lack it: measured 2026-10-01, a tracker's HEAD missing two entries a peer
# had appended 25 minutes before another session's commit) while "its own writer's commit" is too
# strong (a session that ends before committing, or a "commit all", leaves the work in HEAD under
# another trailer and the write live for three days). Only the write's own words say whether it
# landed. Measured over three days to 2026-10-01 at tree 32a54dad, 34 (commit, path, writer) triples
# had a foreign writer live under the own-commit rule alone; 20 of them were on text already in HEAD
# (false refusals), 4 were commits that took the writer's text, 7 were writes the commit did not
# take. Asking only the writer's newest live write closed 16 of the 20 and kept live all 4 that took
# the text, all 7 that did not, and the 3 whose writes carry no text to find;
# asking every row separately closed 2, because a later edit rewrites the words an earlier one added.
# Of the 4 left, three are writes whose only text is a divider line the file already held, which
# proves nothing, and one ran in a worktree (docs/issues/archive/2026-10-01-the-recorders-write-
# lookup-matches-a-relative-path-from-a-call-made-in-another-tree.md). The lag between a write and the
# commit that took it overlaps between the cases that landed and those that did not (0 to 1234 min
# against 23 to 2164), so no time bound separates them
# (docs/issues/archive/2026-10-01-a-recorded-write-stays-live-after-another-sessions-commit-
# swept-its-content.md).
#
# THE TEXT: the longest three lines of at least 16 characters, trimmed, from every key a codescout
# write carries new text in (`new_string`, `body`, `content`, `title`, `patch.body`, and the
# same keys of each `edits[]` / `patch.body_edits[]` item). `old_string` is deliberately absent: it is
# the text the write REMOVED. EVERY line must be in HEAD, so a write only part of whose words landed
# stays live, and a line already present before the write proves nothing, so a move or a reorder
# stays live. A short or empty write has no line to find and stays live.
#
# `write_probes` prints those lines and is shared by `write_in_head` (are they committed?) and
# `write_absent_from_index` (are they staged?), so the two cannot disagree on what the write's text is.
write_probes() {
    local db="$1" rowid="$2" text
    local tab=$'\t'
    # The new text of each item of an array-valued argument. `json_type` guards it because json_each over
    # a scalar yields a row whose `value` is not JSON, and json_extract on that raises for the whole row.
    items() {
        printf "COALESCE(CASE WHEN json_type(input_json,'%s') = 'array' THEN
            (SELECT group_concat(COALESCE(json_extract(e.value,'\$.new_string'),'') || char(10)
                                 || COALESCE(json_extract(e.value,'\$.content'),''), char(10))
             FROM json_each(input_json,'%s') e) END,'')" "$1" "$1"
    }
    # No guard on `text`, on `git show` or on `pre`, and no `json_valid` around the query: each ends the same
    # way with the guard absent, because a malformed row (sqlite raises), an unreadable row or a path HEAD does
    # not hold leaves a copy that is empty, and no probe is found in an empty copy. `.timeout 200` is the
    # same tuning as in foreign_writer: no case can tell it from its absence. The `probes` guard IS load-bearing: an empty list would make the loops below match
    # the empty pattern, which `grep -F` finds in everything.
    text="$(sqlite3 -readonly -cmd '.timeout 200' "$db" "SELECT
        COALESCE(json_extract(input_json,'\$.new_string'),'') || char(10)
        || COALESCE(json_extract(input_json,'\$.body'),'') || char(10)
        || COALESCE(json_extract(input_json,'\$.content'),'') || char(10)
        || COALESCE(json_extract(input_json,'\$.title'),'') || char(10)
        || COALESCE(json_extract(input_json,'\$.patch.body'),'') || char(10)
        || $(items '$.edits') || char(10)
        || $(items '$.patch.body_edits')
        FROM tool_calls WHERE id = $rowid;" 2>/dev/null)"
    printf '%s\n' "$text" | awk '{ sub(/^[ \t]+/, ""); sub(/[ \t]+$/, "");
            if (length($0) >= 16) print length($0) "\t" $0 }' | sort -u | sort -t "$tab" -k1,1nr | head -n 3 | cut -f2-
}
# Whether the writer's text, read by `write_probes`, is certainly NOT in the version staged for $rel. It
# answers the question `write_in_head` cannot: a write the record calls live is the writer's only while the
# bytes about to be committed can carry it. Not absent when the call has no distinctive line (nothing to
# find), when ANY probe is in the staged copy (a partly kept write is still theirs), or when the path is not
# in the index (a staged deletion has no blob). `|| return 1` on `git show` is load-bearing: a deletion would
# otherwise read as an empty copy and clear every writer.
write_absent_from_index() {
    local db="$1" rowid="$2" rel="$3" probes staged line
    probes="$(write_probes "$db" "$rowid")"
    [ -n "$probes" ] || return 1
    staged="$(git show ":$rel" 2>/dev/null)" || return 1
    while IFS= read -r line; do
        grep -qF -e "$line" <<< "$staged" && return 1
    done <<< "$probes"
    return 0
}
write_in_head() {
    local db="$1" rowid="$2" epoch="$3" rel="$4" probes head pre rev line
    probes="$(write_probes "$db" "$rowid")"
    [ -n "$probes" ] || return 1
    head="$(git show "HEAD:$rel" 2>/dev/null)"
    while IFS= read -r line; do
        grep -qF -e "$line" <<< "$head" || return 1
    done <<< "$probes"
    rev="$(git rev-list -1 --before="$epoch" HEAD -- "$rel" 2>/dev/null)"
    [ -n "$rev" ] || return 0
    pre="$(git show "$rev:$rel" 2>/dev/null)"
    while IFS= read -r line; do
        grep -qF -e "$line" <<< "$pre" || return 0
    done <<< "$probes"
    return 1
}

# WHERE THE USAGE DATABASE LIVES for the tree rooted at $1: the MAIN checkout's `.codescout/usage.db`.
# Codescout files a call made in a linked worktree in the main checkout's database, tagged with the
# worktree's own `project_root`, because a worktree is deleted at the end of its life and takes its own
# `.codescout/` with it (`worktree_main_root`, src/util/path_security.rs, read by src/usage/mod.rs). The
# recorder has to agree with that WRITER, so it reads the same pointer the same way: a worktree's `.git` is
# a FILE holding `gitdir: <main>/.git/worktrees/<name>`, and the main root is what precedes the first `.git`
# component. (`git rev-parse --git-common-dir` names the same place on every layout seen here, but the
# writer's rule is the one that decides where the rows are.) Anything else -- an ordinary checkout, a pointer
# with no absolute `.git` component -- is the tree itself, which is what this did for every tree before.
# Measured 2026-10-02: the two linked worktrees on this machine carry no `usage.db`, so the default of
# `<show-toplevel>/.codescout/usage.db` named a file that is not there, the open failed, and a staging in a
# worktree was always the legacy claim (docs/issues/archive/2026-10-02-the-stage-log-recorder-run-in-a-linked-
# worktree-reads-a-usage-db-that-does-not-exist.md). Only the DATABASE moves: `root`, `abs`, a doc id and the
# `project_root` predicate stay the tree being staged, because its relative paths are its own.
main_checkout_root() {
    local gd=""
    [ -f "$1/.git" ] && gd="$(sed -n 's/^gitdir:[[:space:]]*//p' "$1/.git" 2>/dev/null)"
    # ABSOLUTE only: git writes an absolute pointer unless asked for `--relative-paths`, and a relative one
    # is relative to the worktree, while the writer would resolve it against the SERVER's working directory,
    # so where its rows went is not knowable here. That is left as the tree itself, which is what it was.
    case "$gd" in
        /*/.git/*) printf '%s' "${gd%%/.git/*}" ;;
        *) printf '%s' "$1" ;;
    esac
}

# WHO ELSE WROTE THIS PATH? Prints the session, other than $me, whose most recent write to $1
# through a codescout tool is still live -- a write is live until its own writer commits $1
# after it, or until its own text is already in HEAD (write_in_head, above) -- and prints
# nothing when $me has a live write too, or when no such write is on record, or when the
# record cannot be read.
#
# WHY THE RECORDER ASKS. `git add <path>` names a path, and the `named` route has always
# made the stager its owner. A peer's untracked file is exactly as nameable as your own, so
# naming it made it yours on the record and the guard then had nothing to refuse
# (docs/boxes/quality/bugs/2026-12-01-staging-a-path-by-name-records-the-stager-as-its-owner-so-a.md,
# reproduced 2026-10-01: a bare commit carried the peer's file). The stager is who STAGED;
# the decision needs whose CONTENT it is, and the working tree cannot say.
#
# THE ANSWER COMES FROM usage.db, NOT file-provenance.py. That script scans every profile's
# transcripts (about 7s a file by the companion hook's own estimate) and this hook fires on
# every index change. `tool_calls` already records the session, tool, outcome, time and the
# arguments of every MCP call, and an id-bounded `instr` over it measured 41 ms with no match.
#
# WHAT IT CAN SEE, so nobody reads silence as "nobody else wrote it":
#   * edit_file / edit_code / create_file, by the `path` argument (relative or absolute);
#   * doc update / append_entry / update_entry / move / delete, by the artifact id, which is
#     the first 16 hex of sha256 of the absolute path (verified against a live artifact). A call
#     through the door (`codescout call doc`) is recorded as `call:doc` and counts the same;
#   * doc move, ALSO by its `new_rel_path` (only a move carries one), because the id it carries
#     is the SOURCE's: an archive move writes a destination whose own id appears in no call
#     (measured: 63 of 194 committed paths with no recorded writer were move destinations);
#   * doc create, by its `rel_path`: the file has no id until the call returns. Only the
#     `create` action, since a `find` carries the same key as a shorthand. The tool name is not
#     tested: `doc` is the only live tool whose calls carry both keys, so a `tool_name = 'doc'`
#     conjunct could not be false on any input (a mutation of it survived, and it was deleted);
#   * call:box, by its `written_paths` array (repo-relative paths the box call actually wrote,
#     including exit-1 partial writes whose `written_paths` array is present);
#   * only calls that SUCCEEDED (except `call:box` rows carrying a `written_paths` array, since
#     an exit-1 partial write can still leave landed files) -- a refused edit wrote nothing.
# A SUBAGENT's rows are filed under `<parent session id>/<agent id>` and read as the PARENT
# (the stager's id and every commit trailer name the parent alone; the suffix is stripped).
# A RELATIVE path (`path`, `rel_path`, `new_rel_path`) counts only for a call whose `project_root` column
# is THIS checkout (NULL or empty is read as this checkout, and a table without the column gets no
# predicate): the same `src/x.rs` written in a linked worktree is not a write to this one. Measured over
# three days to 2026-10-01 at tree 3d3d2b45, 4 of the 18 refusals the lookup would have made named a writer
# whose rows were all in a worktree (docs/issues/archive/2026-10-01-the-recorders-write-lookup-matches-a-
# relative-path-from-a-call-made-in-another-tree.md). An absolute path and a doc id match from any tree.
# WHAT IT CANNOT: a shell write (`run_command`, a native editor) leaves no path in the
# record, and the grain is the FILE. Two sessions' entries in one tracker stay one path, so
# when the stager wrote through a tool as well this prints nothing and the legacy `named`
# claim stands. That is the entry-grain case the bug file records as unreachable here.
# Transcript provenance would reach the shell and native writers; it was measured and not
# built into the guard (the bug file's § *Measured 2026-10-01 (second pass)* has the numbers).
#
# FAILS OPEN, to the old claim: no sqlite3, no database, a locked one, a path whose JSON
# spelling differs from its plain one. The answer is a refinement of `named`, so every
# failure to refine returns exactly what the hook did before (cases 11 and 18).
foreign_writer() {
    local rel="$1" db root out sid epoch ct sids s parts
    root="$_FW_ROOT"
    [ -n "$root" ] || return 0
    db="$_FW_DB"
    # The rows of the call log that wrote this path, read once for the whole run by `fw_prefetch`
    # (the lookup used to run one query over the log per named path: a bulk add of 100 paths took
    # 24 s on a 800 MB log).
    out="${_FW_OUT[$rel]-}"
    [ -n "$out" ] || return 0
    # When each session last COMMITTED this path, from the Session-Id trailer. A write is live
    # until its own writer commits after it, and no one else's commit clears it: a commit takes
    # whatever blob it was handed, which can predate a peer's later write (measured 2026-10-01:
    # a tracker's HEAD lacked two entries a peer appended 25 minutes before another session's
    # commit of the same file, so "since the path's last commit" excluded writes that were
    # still uncommitted).
    #
    # Three days, not longer: a write nobody has committed under the writer's own id stays
    # live until the window ends (its lines may have been taken by someone else's commit),
    # and a long window would name a stale session against a stager who wrote the path some
    # way the record cannot see.
    local -A lastc=()
    while IFS=$'\t' read -r ct sids; do
        [ -n "$ct" ] || continue
        IFS=, read -ra parts <<< "$sids"
        for s in "${parts[@]}"; do
            [ -n "$s" ] || continue
            # A Codex or agy commit's trailer is `codex:<id>` or `agy:<id>` while usage.db (and `$sid` below) hold the
            # BARE id: strip one host qualifier so a writer's own commit closes its write.
            case "$s" in codex:*) s="${s#codex:}" ;; agy:*) s="${s#agy:}" ;; claude-code:*) s="${s#claude-code:}" ;; esac
            [ -n "$s" ] || continue
            [ "${lastc[$s]:-0}" -ge "$ct" ] || lastc[$s]="$ct"
        done
    done < <(git log -n 300 \
        --format='%ct%x09%(trailers:key=Session-Id,valueonly,separator=%x2C)' -- "$rel" 2>/dev/null)
    local other="" rowid
    local -A asked=()
    while IFS='|' read -r sid epoch rowid; do
        [ -n "$sid" ] || continue
        # A subagent's calls are filed as `<parent session id>/<agent id>`, while the stager's id
        # and every commit trailer name the PARENT alone. Read whole, a session's own subagent was
        # a peer, and nothing its parent committed could clear it. The parent is the writer: it is
        # the party the registry resolves and a person can be asked.
        sid="${sid%%/*}"
        # A strict `>`: a write in the same second as its writer's commit is taken as committed,
        # which errs toward not naming a peer.
        [ "$epoch" -gt "${lastc[$sid]:-0}" ] 2>/dev/null || continue
        publish_principal_equal "$sid" "$me" && return 0
        [ -n "$other" ] && continue
        # A live write is still not proof it is UNCOMMITTED: when a DIFFERENT session's commit
        # carries the writer's work (a session that ended before committing, a "commit all"),
        # the writer's own trailer never appears and the write would stay live for the whole
        # lookback. So ask whether the write's own text is already in HEAD.
        #
        # ONLY THE WRITER'S NEWEST LIVE WRITE IS ASKED, and the reason is not thrift. A commit
        # takes a snapshot of the file, so one that holds a writer's newest write holds the
        # earlier ones too; and asking each row separately cannot close a writer who kept
        # working in one place, because a later edit rewrites the words an earlier one added
        # (measured on the reported ledger: two of a session's six live rows named text its own
        # later edits had since changed, so a per-row rule left that session live). The
        # exception is a hunk-split commit that takes a later hunk and not an earlier one,
        # which this reads as closed; a writer whose newest write is NOT in HEAD stays live.
        [ -n "${asked[$sid]:-}" ] && continue
        asked[$sid]=1
        write_in_head "$db" "$rowid" "$epoch" "$rel" && continue
        # Nor is it the writer's when the bytes STAGED for this path hold none of the write's text:
        # the record is per file, so a reverted or never-landed edit stays live for the lookback and
        # named a peer as the owner of a diff that was wholly the stager's (bug 581b05bbe41134f3).
        write_absent_from_index "$db" "$rowid" "$rel" && continue
        other="$sid"
    done <<< "$out"
    printf '%s' "$other"
}

# Read the call log ONCE for every staged path this run names, and keep the rows of each path in
# `_FW_OUT[<path>]`, one `sid|epoch|id` per line, newest first: the rows `foreign_writer` reads. The
# lookup ran one query over the last 50000 rows per named path (json_extract on every row), so a
# bulk add took 24 s for 100 paths on an 800 MB log (migrate names 1226). The query keeps the
# expressions it had: a `want` table holds the paths, a `calls` table holds each row's fields read
# once, and the join applies the four branches of the old WHERE clause to both.
#
# Run from the main shell (not from the `$( )` that calls `foreign_writer`), so the answer is kept
# for the next path. A run that names nothing reads nothing.
_FW_ROOT=""
_FW_DB=""
_FW_READY=""
declare -A _FW_OUT=()
fw_prefetch() {
    local b p root db q_root n=0 abs id values="" here_c="1" pr="NULL" sql out sid epoch rowid
    local -a paths=() abss=() ids=()
    _FW_READY=1
    root="$(git rev-parse --show-toplevel 2>/dev/null)" || return 0
    [ -n "$root" ] || return 0
    db="${CODESCOUT_USAGE_DB:-$(main_checkout_root "$root")/.codescout/usage.db}"
    _FW_ROOT="$root"
    _FW_DB="$db"
    while IFS=$'\t' read -r b p; do
        [ -n "$p" ] || continue
        names_path "$p" || continue
        paths+=("$p")
        abss+=("$root/$p")
    done < <(git diff --cached --raw --no-renames 2>/dev/null |
        awk -F'\t' '{ split($1, a, " "); print a[4] "\t" $2 }')
    [ "${#paths[@]}" -gt 0 ] || return 0
    # The doc id of a path: the first 16 hex digits of the SHA-256 of its absolute path. One
    # process for all of them; one `sha256sum` per path if that fails.
    mapfile -t ids < <(printf '%s\0' "${abss[@]}" | python3 -c '
import hashlib, sys
for p in sys.stdin.buffer.read().split(b"\0")[:-1]:
    print(hashlib.sha256(p).hexdigest()[:16])' 2>/dev/null)
    if [ "${#ids[@]}" -ne "${#paths[@]}" ]; then
        ids=()
        for abs in "${abss[@]}"; do
            ids+=("$(printf '%s' "$abs" | sha256sum | cut -c1-16)")
        done
    fi
    # A top-level key of the call's JSON, read AS JSON, not a substring of its text: an edit whose
    # body merely quotes `"path":"docs/x.md"` (a bug file about this very lookup does) is not a
    # write to docs/x.md. The CASE guards json_valid because SQLite raises on the first malformed
    # row it evaluates, which would fail the query for every row.
    jx() { printf "CASE WHEN json_valid(input_json) THEN json_extract(input_json, '\$.%s') END" "$1"; }
    q_root="${root//\'/\'\'}"
    # A RELATIVE path names a file in the tree the call RAN IN, so it is a write to this checkout's
    # path only when that tree is this checkout. `project_root` records it, already resolved through
    # the call's own `workspace` pin. EQUALITY, not a prefix: a worktree can sit under this checkout's
    # own directory. An absolute path and a doc id name this checkout whatever tree the call ran in,
    # and a row with no recorded tree is read as this checkout, as every row was before the column.
    # A table WITHOUT the column (a database no codescout has opened since it was added) gets no
    # predicate at all: a SQL error prints nothing, which reads as "nobody else wrote it", so naming a
    # missing column would switch the whole lookup off.
    if [ "$(sqlite3 -readonly -cmd '.timeout 200' "$db" "SELECT count(*) FROM pragma_table_info('tool_calls') WHERE name = 'project_root';" 2>/dev/null)" = "1" ]; then
        pr="project_root"
        here_c="(c.proot IS NULL OR c.proot = '' OR c.proot = '$q_root')"
    fi
    for n in "${!paths[@]}"; do
        values+="($n,'${paths[$n]//\'/\'\'}','${abss[$n]//\'/\'\'}','${ids[$n]}'),"
    done
    sql="CREATE TEMP TABLE want(n INTEGER, rel TEXT, abs TEXT, id TEXT);
         INSERT INTO want VALUES ${values%,};
         CREATE TEMP TABLE calls AS
           SELECT id AS rowid_, cc_session_id AS sid,
                  CAST(strftime('%s', called_at) AS INTEGER) AS epoch, tool_name AS tool,
                  $(jx path) AS p, $(jx id) AS jid, $(jx action) AS act,
                  $(jx rel_path) AS rp, $(jx new_rel_path) AS nrp,
                  CASE WHEN json_valid(input_json) AND json_type(input_json, '\$.written_paths') = 'array'
                       THEN json_extract(input_json, '\$.written_paths') END AS wpaths,
                  $pr AS proot
           FROM tool_calls
           WHERE id > (SELECT max(id) - 50000 FROM tool_calls)
             AND (outcome = 'success'
                  OR (tool_name = 'call:box' AND json_valid(input_json)
                      AND json_type(input_json, '\$.written_paths') = 'array'))
             AND called_at >= datetime('now', '-3 days')
             AND cc_session_id IS NOT NULL AND cc_session_id != '';
         SELECT DISTINCT w.n, c.sid || '|' || c.epoch || '|' || c.rowid_, c.rowid_
         FROM want w JOIN calls c ON
              ((c.tool IN ('edit_file','edit_code','create_file')
                AND (c.p = w.abs OR (c.p = w.rel AND $here_c)))
            OR (c.tool IN ('doc','call:doc') AND c.jid = w.id
                AND c.act IN ('update','append_entry','update_entry','move','delete'))
            OR (c.act = 'create' AND c.rp = w.rel AND $here_c)
            OR (c.nrp = w.rel AND $here_c)
            OR (c.tool = 'call:box' AND c.wpaths IS NOT NULL AND $here_c
                AND EXISTS (SELECT 1 FROM json_each(c.wpaths) WHERE value = w.rel)))
         ORDER BY c.rowid_ DESC;"
    # No `[ -r db ]`, `command -v sqlite3`, `timeout` or `|| return` guards, on purpose: each
    # was removed in turn and the suite stayed green, because a missing database, a missing
    # binary and a locked file all end the same way -- sqlite3 prints nothing -- and the loop
    # below then has no row to read. `.timeout 200` is tuning, not a guard: it lets a writer's
    # commit in progress finish instead of refusing at once, and no case can tell the two apart.
    # The statement goes in on stdin: a bulk add's `want` rows pass the 128 KB limit of one argument.
    # `-bail` ends the run at the first error: on a database another process holds locked, each
    # later statement would wait out its own `.timeout` and the add would stall for four of them.
    out="$(sqlite3 -readonly -bail -cmd '.timeout 200' "$db" <<< "$sql" 2>/dev/null)"
    [ -n "$out" ] || return 0
    while IFS='|' read -r n sid epoch rowid _; do
        [ -n "$sid" ] || continue
        _FW_OUT[${paths[$n]}]+="$sid|$epoch|$rowid"$'\n'
    done <<< "$out"
    return 0
}

_so_verb=""
if staging_op; then
    resolve_me
    claimant="$me"
    _NAMED="$(argv_paths)"
    build_named_sets
    # `-` here means the id was absent, which is route 1 and NOT the blanket form.
    [ "$me" = "-" ] && claim_route="id-unset" || claim_route=""
else
    claimant="-"
    _NAMED=""
    claim_route="not-staging"
fi
: > "$tmp" || exit 0
# WHEN THIS RUN BEGAN READING THE INDEX, and when the index was last written, both in microseconds.
# A row records the first, and a staging op's run compares a `not-staging` row against the second:
# an observer (an index write whose parent is not a staging verb) that ran AFTER this op's own write
# saw this op's blobs and logged them `-` first, which is the stager's row to take back; one that ran
# BEFORE it logged a pair some earlier, unseen actor put there, which is not. Index mtime can lag the
# true write by a kernel tick, so a row is replaced only when its time is at or after the mtime.
# docs/trackers/codescout-usage-frictions.md U-61
seen_us="${EPOCHREALTIME:-$(date +%s.%6N)}"
seen_us="${seen_us/./}"
idx_us="$(stat -c %.9Y "${GIT_INDEX_FILE:-$git_dir/index}" 2>/dev/null)"
idx_us="${idx_us/./}"
idx_us="${idx_us%???}"
# `--raw` gives ":<srcmode> <dstmode> <srcsha> <dstsha> <status>\t<path>"; field 4 of
# the first tab-separated column is the staged (post-image) blob.
#
# `--no-renames` IS LOAD-BEARING, and the reason is this parser's own shape. With rename
# detection on -- git's default since 2.9 -- a rename is ONE row carrying TWO paths,
# ":<modes> <shas> R<score>\t<src>\t<dst>", and `$2` is the SOURCE. The pair recorded is
# then (destination blob, SOURCE path): a pair that exists nowhere in the index, while the
# destination path gets no row at all. `pre-commit-foreign-index.sh` looks a pair up by
# (blob, path), finds no owner for the destination, and falls through to `mine` -- so the
# guard passed a peer's staged rename. ARCHIVING A BUG FILE IS A RENAME and is the
# commonest one here, so that was every archive move's destination.
#
# Turning detection OFF is the fix rather than teaching the awk a second row shape: it
# makes the two-field assumption above TRUE instead of adding a special case, git supplies
# the deletion's null blob rather than this script synthesising one, and `-C` copy
# detection is covered by the same flag if anyone ever enables it. Verified: the same awk,
# unchanged, then yields `00000000<TAB><src>` and `<dstblob><TAB><dst>` -- the delete and
# the add, each attributable.
# docs/issues/archive/2026-09-08-the-stage-log-records-a-renames-source-path-and-drops-its-destination.md
while IFS=$'\t' read -r blob path; do
    [ -n "$path" ] || continue
    owner=""
    route=""
    prior_us=""
    stamp="$seen_us"
    if [ -s "$log" ]; then
        # $4 is empty on a row written before route recording; awk still emits the tab,
        # so `read` yields an empty route rather than folding the two fields together.
        # $5 is the retention marker (below) and is empty on a continuously-staged row.
        prior="$(awk -F'\t' -v b="$blob" -v p="$path" \
            '$2 == b && $3 == p { print $1 "\t" ($4 == "" ? "-" : $4) "\t" ($5 == "" ? "-" : $5) "\t" ($6 == "" ? "-" : $6); exit }' "$log")"
        # Empty fields travel as `-`: `read` folds the consecutive tabs of an empty field and would
        # hand the time to `held`. `$owner` is never empty in a row, so it needs no stand-in.
        IFS=$'\t' read -r owner route held prior_us <<< "$prior"
        [ "$route" = "-" ] && route=""
        [ "$held" = "-" ] && held=""
        [ "$prior_us" = "-" ] && prior_us=""
        # A RETAINED row describes a pair that LEFT the index and has come back, so it is
        # a claim about the past. If this staging op explicitly NAMED the path, that op is
        # what is putting the pair back and the claim below should win. Restricted to
        # retained rows on purpose: letting a named claim beat a CONTINUOUSLY-STAGED row
        # would break "the stager wins, not the observer" for the reachable case where one
        # `git add -- unchanged.txt changed.txt` names a pair it does not alter.
        if [ "$held" = "retained" ] && [ "$claimant" != "-" ] && names_path "$path"; then
            owner=""
            route=""
        fi
        # An observer's row is the stager's to take back when the observer ran after this op's own
        # write (see `seen_us` above). Only an unowned, non-retained `not-staging` row carrying a
        # time qualifies, and only for a path this op NAMED: a blanket add names nothing, and a row
        # with no time (written before rows had one) has nothing to compare.
        if [ "$owner" = "-" ] && [ "$route" = "not-staging" ] && [ -z "$held" ] &&
           [ "$claimant" != "-" ] && names_path "$path" &&
           [ -n "$idx_us" ] && [ -n "$prior_us" ] && [ "$prior_us" -ge "$idx_us" ] 2>/dev/null; then
            owner=""
            route=""
            prior_us=""
        fi
    fi
    if [ -n "$owner" ]; then
        # Carried over from an existing row: preserve the route that row recorded, and
        # label a pre-route row as such instead of guessing a branch for it.
        [ -n "$route" ] || route="pre-route"
        stamp="$prior_us"
    elif [ "$claimant" != "-" ] && names_path "$path"; then
        # Naming a path is the stager's act, but whose CONTENT it is can be answered from the
        # write record. `named-foreign` carries the OTHER writer as owner, so the guard's
        # existing machinery (refuse, name them, say whether they are live) applies unchanged.
        [ -n "$_FW_READY" ] || fw_prefetch
        peer="$(foreign_writer "$path")"
        if [ -n "$peer" ]; then
            owner="$peer"
            route="named-foreign"
        else
            owner="$claimant"
            route="named"
        fi
    elif [ -z "${_NAMED:-}" ] || under_named "$path"; then
        owner="-"
        # Argv named nothing (a `-A`/`-u` form, a prefix-less patch, or a pathspec-less
        # verb like `stash`), or it named a directory covering this path. Either way the
        # staging command reached this pair on purpose: its own work, almost certainly.
        route="${claim_route:-unnamed}"
    else
        owner="-"
        # The command DID name paths, just not this one -- so this pair was already in the
        # index when it ran and its row was lost or never written. That is the case the
        # recorder cannot attribute, and it is frequently a PEER's: `unnamed` must not be
        # the fallback here, because `unnamed` asserts a blanket add and the guard turns
        # that into "probably your own staging" -- advice that invites the capture this
        # pair exists to prevent. Caught by codescout-0a reviewing the diff; the class is
        # the one this very fix addresses, one level down.
        #
        # Both arms now key on an OBSERVABLE (did argv name anything?) rather than on an
        # inferred cause, and the two are exhaustive -- so a fifth route reaching here
        # reads as the observable that is true of it, never as a wrong specific answer.
        route="${claim_route:-pre-staged}"
    fi
    # Column 5 is the retention marker (empty here, set by the carry-forward below); column 6 is when the
    # run that wrote the row began reading the index. A carried-over row keeps the time it had, and a row
    # that never had one stays in its old four-column form.
    if [ -n "$stamp" ]; then
        printf '%s\t%s\t%s\t%s\t\t%s\n' "$owner" "$blob" "$path" "$route" "$stamp" >> "$tmp"
    else
        printf '%s\t%s\t%s\t%s\n' "$owner" "$blob" "$path" "$route" >> "$tmp"
    fi
done < <(git diff --cached --raw --no-renames 2>/dev/null |
    awk -F'\t' '{ split($1, a, " "); print a[4] "\t" $2 }')
# LOST STAGE: an owned pair that left the index and did not reach HEAD, by a git command
# that is not its owner's. A peer's `git restore --staged` or `git reset` drops your staged
# path, and a bare commit or commit-mine then lands without it, silently.
# This writes the note; pre-commit-foreign-index.sh refuses the owner's next index commit on
# it, ONCE: the refusal drops the note.
# docs/issues/archive/2026-09-02-staging-is-not-a-state-you-can-hold.md (8941001da3c21636)
#
# Candidates are rows that were STAGED at the previous write (no `retained` marker) and are
# not staged now, and scripts/lost-stage.sh decides whether one is a loss. Two gates come
# first, because content alone cannot tell an unstage from a commit seen late. Measured
# 2026-11-01: `git commit -- a` fires this hook with `a` still staged, and `a` leaves the
# staged set only at the NEXT write. If the owner edited `a` after staging it, the index and
# HEAD then agree on a blob that is not the staged one, which is exactly what an unstage
# leaves. Without the gates a peer's next `git add` wrote a note, and the owner's next commit
# was refused for a path that was committed (found by an independent review, reproduced).
#   1. The command is one that can take an entry out of the index (`_so_verb`, from
#      `staging_op`). An unstage writes the index itself, so it is seen at its own write.
#      This also keeps the cost off ordinary writes: a `git status` or `git add` runs nothing here.
#   2. HEAD has not moved since the previous write. A restore or reset never moves it, so a
#      moved HEAD means a commit (or checkout) came between, and the pair is not judged.
#
# Rows with route `named-foreign` are skipped: their owner is the session that WROTE the file,
# not the one that staged it, so the note would go to a session that staged nothing.
#
# IDENTITY IS RESOLVED HERE TOO, not only on the staging path above, and only once a
# candidate is a loss. `git reset` is not a staging verb to `staging_op`, and without the
# actor the owner's own reset would read as a peer's.
#
# WHAT IT DOES NOT CATCH:
#   - pairs recorded `-`: a `git add -A`, `-u`, `.`, a directory, `add -p`, `update-index`, or a
#     path git quotes (non-ASCII). They have no owner to tell.
#   - an unstage that is the first index write after a commit (gate 2 cannot tell them apart).
#   - concurrency: two hooks racing on this file's replace can lose a note, or name the wrong
#     actor. The refusal fires once, so a wrong note costs one refusal, not a stuck session.
lost_log="$git_dir/session-lost-stage-log"
lost_head_file="$git_dir/session-stage-head"
lost_head_now="$(git rev-parse -q --verify HEAD 2>/dev/null)"
lost_head_prev=""
[ -r "$lost_head_file" ] && IFS= read -r lost_head_prev < "$lost_head_file"
case "$_so_verb" in
    reset | restore | rm | stash | checkout | read-tree | update-index) lost_unstaging=1 ;;
    *) lost_unstaging=0 ;;
esac
if [ "$lost_unstaging" = 1 ] && [ -n "$lost_head_now" ] && [ "$lost_head_now" = "$lost_head_prev" ] &&
   [ -s "$log" ] && [ -n "$_identity_dir" ] && . "$_identity_dir/lost-stage.sh" 2>/dev/null; then
    lost_tmp="$lost_log.$$"
    if : > "$lost_tmp" 2>/dev/null; then
        lost_resolved=0
        lost_cmd="$(tr '\0\t\n' '   ' < "/proc/$PPID/cmdline" 2>/dev/null | cut -c1-160)"
        while IFS=$'\t' read -r lo lb lp; do
            [ -n "$lp" ] || continue
            lost_stage_settled "$lb" "$lp" && continue
            if [ "$lost_resolved" = 0 ]; then
                resolve_me
                lost_resolved=1
            fi
            publish_principal_equal "$lo" "$me" && continue
            printf '%s\t%s\t%s\t%s\t%s\t%s\n' \
                "$lo" "$lb" "$lp" "$me" "$(date +%s)" "${lost_cmd% }" >> "$lost_tmp"
        done < <(awk -F'\t' -v staged_file="$tmp" '
            FILENAME == staged_file { staged[$2 FS $3] = 1; next }
            $1 != "-" && $4 != "named-foreign" && $5 != "retained" &&
                !(($2 FS $3) in staged) { print $1 FS $2 FS $3 }
        ' "$tmp" "$log")
        # Earlier notes, kept while still unsettled and not already re-noted above.
        if [ -s "$lost_log" ]; then
            while IFS=$'\t' read -r lo lb lp la le lc; do
                [ -n "$lp" ] || continue
                lost_stage_settled "$lb" "$lp" && continue
                awk -F'\t' -v o="$lo" -v b="$lb" -v p="$lp" \
                    '$1 == o && $2 == b && $3 == p { f = 1 } END { exit !f }' "$lost_tmp" && continue
                printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$lo" "$lb" "$lp" "$la" "$le" "$lc" >> "$lost_tmp"
            done < "$lost_log"
        fi
        if [ -s "$lost_tmp" ]; then
            head -n "${LOST_STAGE_MAX_ROWS:-200}" "$lost_tmp" > "$lost_tmp.cap" 2>/dev/null &&
                mv -f "$lost_tmp.cap" "$lost_tmp"
            mv -f "$lost_tmp" "$lost_log" 2>/dev/null || rm -f "$lost_tmp"
        else
            rm -f "$lost_tmp" "$lost_log"
        fi
    fi
fi
# HEAD as this write saw it, for gate 2 at the next write.
if [ -n "$lost_head_now" ] && [ "$lost_head_now" != "$lost_head_prev" ]; then
    printf '%s\n' "$lost_head_now" > "$lost_head_file.$$" 2>/dev/null &&
        mv -f "$lost_head_file.$$" "$lost_head_file" 2>/dev/null || rm -f "$lost_head_file.$$"
fi
# Carry forward rows whose pair is no longer staged. Ownership is a durable fact about who
# put a blob into the index; the staged set is not, and emitting only staged pairs
# conflated the two -- so any operation that transiently emptied the index (`git stash`, a
# reset, a failed pre-commit's stash cycle) wrote an empty log and the rows were gone for
# good. The carry-over lookup above cannot repair that: it reads the file this pass has
# already replaced. `git stash` alone is the minimal trigger; no hook failure is needed.
# docs/issues/archive/2026-09-02-a-transiently-empty-index-destroys-stage-log-ownership.md
#
# Rows are copied VERBATIM, owner and route together. Retention PRESERVES an owner and
# never assigns one, so the claiming rule above stays the only writer of a new owner and a
# retained `-` stays `-`. Restoring the owner without the route would be no repair: the
# guard reads the route, and a row back as `not-staging` still reads as unattributable.
#
# FILENAME, not the usual `NR == FNR`, discriminates the two inputs. `$tmp` is EMPTY in
# exactly the case this fix exists for, and an empty first file makes `NR == FNR` true for
# the second file's first record -- which would file the prior log as the staged set and
# retain nothing, silently, in the stash case alone.
if [ -s "$log" ]; then
    retained="$(awk -F'\t' -v keep="$max_retained" -v staged_file="$tmp" '
        FILENAME == staged_file { staged[$2 FS $3] = 1; next }
        !(($2 FS $3) in staged) { buf[++n] = $1 FS $2 FS $3 FS $4 }
        END {
            # Newest-wins. Each pass writes the staged block FIRST and appends retention
            # after it, so the file runs newest to oldest and the HEAD of `buf` is the
            # recently-unstaged -- which is what a stash/pop is about to ask for. Keeping
            # the tail instead satisfies the bound while evicting exactly those rows;
            # measured, not reasoned -- a six-cycle trace showed the newest row dropped.
            for (i = 1; i <= n && i <= keep; i++) print buf[i] FS "retained"
        }
    ' "$tmp" "$log")"
    [ -n "$retained" ] && printf '%s\n' "$retained" >> "$tmp"
fi
# Atomic replace: peers run this hook concurrently against the same file.
mv -f "$tmp" "$log" 2>/dev/null || rm -f "$tmp"
exit 0
