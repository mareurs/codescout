#!/usr/bin/env bash
#
# Refuse a push that would publish another session's commits, until someone says so.
#
# WHY THIS EXISTS
# ---------------
# Several Claude Code sessions share this checkout and commit to `experiments`. A commit
# a session is deliberately WITHHOLDING — pending its operator's say-so — is byte-identical
# to one merely not-yet-pushed. Nothing in git records the difference, because authorisation
# lives in an operator conversation no peer can read. So any peer's `git push` publishes it,
# the push succeeds, the diff is correct, and nothing looks wrong afterwards.
#
# Measured 2026-09-06: exactly that happened. The pusher had run
# `git log origin/experiments..HEAD --stat` BEFORE pushing — more diligence than any stated
# rule asks — and it could not have helped, because that command answers *what am I sending*
# and the question that mattered was *may its author publish it*.
#
# Full class: docs/trackers/observer-blindness.md OB-20.
#
# WHAT THIS GUARD CAN AND CANNOT DO
# ---------------------------------
# It cannot decide authorisation. Nothing can — the fact is not in the substrate. What it
# does is make the QUESTION unskippable at the only moment it is answerable, which is the
# most a mechanism can do for a fact that lives outside the repository.
#
# It covers the pusher, and the author half is a HOLD. An author who is told to withhold a
# commit records that with `scripts/hold-publish.sh set <reason>`, which writes a ref
# refs/holds/<sid> for Claude, refs/holds/_codex/<sid> for Codex or refs/holds/_agy/<sid> for agy
# in the shared repo. Codex and agy trailer/release tokens are codex:<sid> and agy:<sid>. This guard refuses any commit carrying a held
# Session-Id or Co-Authored-Session-Id, and CODESCOUT_PUSH_ACK does not override it: the ack is the pusher's authority
# over someone else's work, the hold is the author saying not yet. The author, or the operator,
# lifts it with `scripts/hold-publish.sh release <sid>`. The hold logic sits between the
# PUBLISH HOLD marker comments (helper, call site, refusal) so a test can delete it from a
# copy and prove the hold cases go red without it. The marker lines are at column 0 on purpose.
# A hold is only as good as the author's habit of setting it: nothing forces a session to.
# (docs/issues/2026-09-06-a-withheld-commit-is-indistinguishable-from-an-unpushed-one.md)
#
# WHY THE `Session-Id` TRAILER IS THE DISCRIMINATOR
# -------------------------------------------------
# `%an` is the same human on every commit in this checkout, so git's own author field
# carries zero ownership signal here. `scripts/prepare-commit-msg-session-id.sh` stamps a
# `Session-Id:` trailer on every commit made by a session; it has been unconditional since
# 2026-09-04 and the field is what separates us.
#
# Read through `%(trailers:key=...)` rather than `grep '^Session-Id:'`. Some commits carry
# the line TWICE — a hand-written trailer above the `Co-Authored-By` block opens a second
# trailer paragraph that the stamping hook's `--if-exists doNothing` does not inspect
# (48 of 802 commits, measured 2026-09-06). git's parser returns the single correct value
# on those; a grep returns two and would report a phantom disagreement.
#
# WHY IT READS STDIN RATHER THAN `@{upstream}..HEAD`
# --------------------------------------------------
# git hands a pre-push hook the refs actually being pushed, one per line:
#
#     <local ref> <local sha> <remote ref> <remote sha>
#
# That is strictly better than assuming the branch tip, because `git push origin
# <sha>:experiments` publishes a PREFIX — that commit and all its ancestors, nothing above
# it. Verified 2026-09-06 by enumerating `origin/experiments..<sha>` for three targets.
# A hook keyed on HEAD would refuse a partial push that is entirely legitimate, and would
# miss the range a partial push actually sends. Reading stdin gets both right for free.
#
# WHAT IT DELIBERATELY DOES NOT REFUSE
# ------------------------------------
#   - A commit with NO trailer. Commits made from a plain terminal get none, by design
#     ("absence is honest; a default would be a fabricated owner"). Refusing them would
#     break every non-session push, so they are REPORTED and allowed. Stated here rather
#     than left to be discovered: this guard cannot see a withheld commit that carries no
#     trailer, and that is a real hole, not an oversight.
#   - Anything, when the pusher has no resolved Claude/Codex root identity. Without one there is no
#     "mine" to compare against, so the guard has no predicate — a human running the
#     release flow is exactly this case, and must not be blocked by a guard that cannot
#     even form its question.
#   - Non-branch refs (tags, refs/wip/*) are NOT exempt: they are scanned with the same range
#     logic as `hold_scan_ref` (since 2026-10-16; before that the foreign check skipped them).
#     A tag of a non-commit and a deletion carry nothing to scan.

set -uo pipefail

ZERO="0000000000000000000000000000000000000000"

# SOURCED ONCE, HERE, BEFORE ANY EARLY EXIT. Both files only DEFINE a function, so the
# no-session-id path below stays silent. If a file is missing or unreadable the guard DEGRADES
# TO THE OLD BEHAVIOUR, never to a wrong answer: resolve_sids answers `?` for every sid (the
# banner prints the bare sid as it always did) and hold_age answers "unknown" (the refusal
# prints `unknown time`). Kept OUTSIDE the PUBLISH HOLD markers: the foreign refusal needs
# resolve_sids even in the copy the negative control strips the hold block from.
_guard_dir="$(dirname "${BASH_SOURCE[0]}")"
if [ -r "$_guard_dir/resolve-sids.sh" ]; then
    # shellcheck source=scripts/resolve-sids.sh
    . "$_guard_dir/resolve-sids.sh"
else
    resolve_sids() { printf '%s\t?\t\n' "$@"; }
fi
if [ -r "$_guard_dir/hold-age.sh" ]; then
    # shellcheck source=scripts/hold-age.sh
    . "$_guard_dir/hold-age.sh"
else
    hold_age() { return 1; }
fi

. "$_guard_dir/publish-identity.sh" || exit 1
me="$(publish_identity)" || exit 1
if [ -z "$me" ]; then
    # No predicate — see "WHAT IT DELIBERATELY DOES NOT REFUSE". Silent: a human running
    # the release flow should not be told about a guard that does not apply to them.
    exit 0
fi

# The escape hatch. Naming the sids is the point: a blanket bypass would let the guard be
# turned off by habit, and the ack is meant to record a decision, not dismiss a prompt.
#   CODESCOUT_PUSH_ACK="<sid>[,<sid>...]"   authorise these specific sessions' commits
#   CODESCOUT_PUSH_ACK="all"                authorise whatever is in this push
ack="${CODESCOUT_PUSH_ACK:-}"
ack_matched=""
# Set by `acked()` when the ack is the wildcard. Kept SEPARATE from `ack_matched` rather
# than overloading it with the literal string `all`, because that variable is the
# notification's DATA SOURCE and not merely its condition -- see `acked()` below.
#
# INITIALISED HERE BECAUSE `set -u` IS ON (`:69`), and omitting it does not fail in the
# safe direction: an unset read aborts the script mid-block. Written without this line
# first, and the red is worth recording -- it killed the per-token staleness note, and of
# the three assertions covering that note only the ONE `has` row caught it. Both
# neighbouring `hasnt` rows passed on the dead script, because an absence assertion is
# monotone under removal and a script that exited produces exactly the silence they assert.
ack_is_wildcard=""

# TIGHTENED 2026-09-09. The previous form was `[ "$ack" = "all" ]` plus a comma-wrapped
# SUBSTRING test, which was looser and stricter than it looked in three separate ways:
#   * `ALL` and ` all` fell through the equality test and matched nothing, silently;
#   * the list was never split, so `CODESCOUT_PUSH_ACK="a, b"` did not ack `b` -- the stored
#     token is " b", with the space;
#   * an ack naming a sid that is not in the push was INERT and said so nowhere, which is the
#     failure mode that matters: you believe you authorised something and you did not.
# The first two are silent no-ops on an input the operator clearly meant; the third is a
# silent no-op on an input they clearly meant AND cannot see the effect of.
acked() {
    _a="$(printf '%s' "$ack" | tr -d '[:space:]' | tr '[:upper:]' '[:lower:]')"
    # THE WILDCARD MUST ACCUMULATE, NOT SHORT-CIRCUIT, because `ack_matched` answers two
    # questions at once: "is this sid authorised?" and "who is owed a notification?". The
    # arm removed from here was `[ "$_a" = "all" ] && { ack_matched="all"; return 0; }` --
    # a correct answer to the first question that collects nothing for the second. One
    # resolution path satisfied the predicate over the FULL population while accumulating
    # over NONE of it, so the note downstream had the right sentence and an empty list:
    # `all` published every foreign session's work and told none of them, on the one ack
    # path whose blast radius is maximal and which the header above already discourages.
    if [ "$_a" = "all" ]; then
        ack_is_wildcard=1
    else
        case ",$_a," in
            *",$1,"*) ;;
            *) return 1 ;;
        esac
    fi
    # ONE ACCUMULATION PATH FOR BOTH FORMS, shared rather than copied into the wildcard
    # branch. A second copy is what lets the two drift, and a branch that skipped this
    # step is precisely the defect being replaced.
    case ",$ack_matched," in
        *",$1,"*) ;;
        *) ack_matched="${ack_matched:+$ack_matched,}$1" ;;
    esac
    return 0
}

foreign_sids=""
foreign_report=""
foreign_branch_ref=0         # 1 once a BRANCH ref contributed an unacked foreign commit
foreign_nonbranch_rows=""    # `<ref>\x1f<tip>` per tag / refs/wip/* ref that did: the remedy names them
untrailered_report=""
untrailered_n=0
# PUBLISH HOLD state (refs/holds/<sid>, written by scripts/hold-publish.sh). All initialised
# here because `set -u` is on and an unset read aborts the script mid-run.
held_sids=""          # comma list of held sids found in the push
held_report=""         # `    <sha8>  <sid>  <subject>` rows, newest first
held_prefix_rows=""    # one `<branch>\x1f<oldest held sha>\x1f<remote sha>` row PER pushed branch ref that carries a held commit
hold_yes=","           # lookup cache: sids known held
hold_no=","            # lookup cache: sids known not held (or unreadable)
hold_warned=0          # the unreadable-store warning prints once per run
hold_unlistable=0      # a push range could not be listed while holds exist
hold_lookup_error=""  # a Codex hold lookup failed; never interpret it as absence
push_remote="${1:-origin}"   # the remote NAME git hands a pre-push hook; names the prefix push
_held=""               # held_sid_of's result
# Every commit in the push, oldest first, for the computed stack table in the refusal.
# 0x1F for the same reason the git log format uses it below: an untrailered commit emits an
# EMPTY sid field, and tab is IFS whitespace, so a tab-delimited row would collapse and put
# the SUBJECT into the sid. Prepended rather than appended because git log runs newest-first
# and the ladder is only legible bottom-up.
commit_rows=""
# HOW MANY OF THE COMMITS IN THIS PUSH ARE THE PUSHER'S OWN. The refusal's refspec advice
# ("use a refspec at EVERY rung") substitutes a sha the reader must own, so it is
# unfollowable at mine_n == 0 -- and the reader's natural next move is the branch form the
# same paragraph warns against. The guard already holds both inputs (the trailers and $me),
# so it can branch the advice instead of presuming.
# docs/issues/archive/2026-09-09-the-pre-push-remedy-names-a-refspec-a-zero-commit-pusher-cannot-form.md
mine_n=0
total_n=0
# COUNTED BEFORE THE ACK TEST, and that is the whole reason it exists. `$foreign_report` and
# `$foreign_sids` are both appended AFTER `acked "$sid" && continue`, so a fully-matching ack
# leaves both empty -- indistinguishable from a push that carried no foreign commits at all.
# Nothing else in this script records the pre-ack population, so the note below could not
# tell "the ack did all of its work" from "there was no work", and reported the second.
# Measured in production by sessionId c86ebb51: 52 commits, 6 foreign sids, all acked, and
# the guard said there was no foreign population. Filed a60bdb57.
foreign_pre_ack_n=0

# BEGIN PUBLISH HOLD (helper)
# held_sid_of <comma-separated tokens> -> sets `_held` to the first token with a hold ref,
# or to empty. A GLOBAL RESULT, NOT A PRINTED ONE, on purpose: a `$(...)` call would run in a
# subshell and lose `hold_warned` and the lookup caches, so the unreadable-store warning would
# print once per commit instead of once per run.
#
# The argument combines Session-Id and Co-Authored-Session-Id from Git trailers. Each is empty for an
# untrailered commit and a COMMA-SEPARATED LIST for a commit carrying two Session-Id values, so
# every token is tested, not just the first.
#
# The legacy Claude path retains rev-parse plus its warning for hard failures; Git can
# collapse a corrupt loose ref into absence there. The new Codex namespace uses show-ref
# --exists so missing (2) and lookup failure (1) remain distinct and failures refuse.
held_sid_of() {
    _held=""
    local _toks=() _t _rc _ref
    IFS=, read -ra _toks <<< "${1:-}"
    for _t in ${_toks[@]+"${_toks[@]}"}; do
        _t="${_t//[[:space:]]/}"
        [ -n "$_t" ] || continue
        case "$hold_yes" in *",$_t,"*) _held="$_t"; return 0 ;; esac
        case "$hold_no" in *",$_t,"*) continue ;; esac
        _ref="$(publish_hold_ref "$_t")" || { hold_unlistable=1; continue; }
        case "$_ref" in
            refs/holds/_*/*)
                # rev-parse collapses a corrupt loose ref into its "absent" exit 1.
                # --exists separates absence (2) from a lookup failure (1).
                git show-ref --exists "$_ref" >/dev/null 2>&1 </dev/null
                _rc=$?
                case "$_rc" in
                    0) ;;
                    2) _rc=1 ;;
                    *) hold_lookup_error="$_t"; continue ;;
                esac
                ;;
            *)
                # Preserve the legacy Claude lookup/error policy.
                git rev-parse -q --verify "$_ref" >/dev/null 2>&1 </dev/null
                _rc=$?
                ;;
        esac
        case "$_rc" in
            0) hold_yes="${hold_yes}${_t},"; _held="$_t"; return 0 ;;
            1) hold_no="${hold_no}${_t}," ;;
            *)
                hold_no="${hold_no}${_t},"
                if [ "$hold_warned" -eq 0 ]; then
                    hold_warned=1
                    printf '  note: could not read %s (git exited %s); commits are treated as not held.\n' "$_ref" "$_rc" >&2
                fi
                ;;
        esac
    done
    return 0
}

# hold_scan_ref <local sha> <remote ref> <remote sha>: records every held commit a push of THIS
# ref would publish, into held_sids / held_report / held_prefix_rows. Called for EVERY pushed ref
# that is not a deletion, before the foreign scan below, because a tag or refs/wip/x push
# publishes a commit exactly as a branch push does.
#
# This is a scan of its own, not a clause of the foreign scan's per-commit loop: a hold must
# fail CLOSED, and the foreign scan's `git log ... 2>/dev/null` fails OPEN (an unlistable range
# lists zero commits; by decision it stays that way when no hold exists). The foreign scan now
# uses the same range selection as this one, so an unfetched remote tip is no longer unlistable
# for it either.
#
# RANGE: the remote tip is trusted only if it is a commit in the local object store. Otherwise
# (a new ref, or a force push over a tip never fetched here, or a remote tag that points at a
# non-commit) the range is everything not on any remote-tracking ref: it can over-refuse, and with
# several remotes a commit published to a different remote than the pushed one counts as published.
#
# THE PUSHED SHA IS PEELED to a commit (an annotated tag points at a tag object). One that does
# not peel (a tag of a tree or blob) cannot carry a held commit: skipped silently.
#
# The commits are checked BEFORE the ack test and the mine/foreign branches, and that ordering
# is the feature: an ack is the PUSHER's authority over another session's work, a hold is the
# AUTHOR saying "not yet", and CODESCOUT_PUSH_ACK=all must not outrank it. `acked` is never
# called for a held commit: it accumulates `ack_matched`, which would make the ack notes
# report an authorisation that applied to nothing.
hold_scan_ref() {
    local _ls="$1" _rr="$2" _rs="$3" _tip _out _rc _sha _sid _subj _oldest=""
    local _range=()
    _tip="$(git rev-parse -q --verify "${_ls}^{commit}" 2>/dev/null </dev/null)" || return 0
    if [ "$_rs" != "$ZERO" ] && git cat-file -e "${_rs}^{commit}" 2>/dev/null </dev/null; then
        _range=("$_rs..$_tip")
    else
        _range=("$_tip" --not --remotes)
    fi
    _out="$(git log --format='%H%x1f%(trailers:key=Session-Id,valueonly,separator=%x2C),%(trailers:key=Co-Authored-Session-Id,valueonly,separator=%x2C)%x1f%s' "${_range[@]}" 2>/dev/null </dev/null)"
    _rc=$?
    if [ "$_rc" -ne 0 ]; then
        if [ -n "$(git for-each-ref --count=1 refs/holds/ 2>/dev/null </dev/null)" ]; then
            hold_unlistable=1
        fi
        return 0
    fi
    while IFS=$'\x1f' read -r _sha _sid _subj; do
        [ -n "${_sha:-}" ] || continue
        held_sid_of "${_sid:-}"
        [ -n "$_held" ] || continue
        case ",$held_sids," in
            *",$_held,"*) ;;
            *) held_sids="${held_sids:+$held_sids,}$_held" ;;
        esac
        held_report="${held_report}    ${_sha:0:8}  ${_held}  ${_subj}"$'\n'
        case "$_rr" in
            refs/heads/*) _oldest="$_sha" ;;
        esac
    done <<< "$_out"
    if [ -n "$_oldest" ]; then
        held_prefix_rows="${held_prefix_rows}${_rr#refs/heads/}"$'\x1f'"${_oldest}"$'\x1f'"${_rs}"$'\n'
    fi
    return 0
}
# END PUBLISH HOLD (helper)

while read -r local_ref local_sha remote_ref remote_sha; do
    [ -n "${local_sha:-}" ] || continue
    [ "$local_sha" = "$ZERO" ] && continue          # branch deletion
# BEGIN PUBLISH HOLD
    # EVERY non-deletion ref, tags and refs/wip/* included: this runs BEFORE the foreign scan
    # below and fails closed where that one fails open.
    hold_scan_ref "$local_sha" "$remote_ref" "$remote_sha"
# END PUBLISH HOLD
    # WHICH FIELD NAMES THE BRANCH DEPENDS ON THE PUSH FORM, and field 1 does not
    # always. `git push <remote> <branch>` sends `refs/heads/<branch>` in field 1;
    # a refspec push from a raw sha (`git push origin <sha>:experiments`) has no
    # local ref to name, so git sends the BARE SHA there. Filtering on field 1
    # alone therefore skipped the entire scan for the refspec form -- exit 0,
    # nothing examined, every foreign commit published in silence -- and that form
    # is the one this guard's OWN remedy text recommends ("use a refspec at EVERY
    # rung"), so following the refusal disarmed the guard that emitted it.
    # Field 3 is the ref being UPDATED and carries the branch in both forms, so it
    # decides whenever field 1 has no name to give.
    #
    # NON-BRANCH REFS (tags, refs/wip/*) ARE SCANNED TOO. They were skipped here until
    # 2026-10-16, and a tag or refs/wip/x push publishes its commits exactly as a branch
    # push does -- including the second step of docs/RELEASE.md's `git push` + `git push --tags`.
    # Operator decision (option D) in
    # docs/issues/archive/2026-10-06-the-foreign-session-check-skips-non-branch-refs-and-fails-open-on-an-unlistable-range.md.
    # Only the branch-shaped ENTRY-ID COLLISION SCAN below stays branch-only: it is about merge
    # commits resolving a rejected branch push and is not part of that decision.
    # Deletions are already handled above.
    is_branch=0
    case "$local_ref" in
        refs/heads/*) is_branch=1 ;;
        *) case "$remote_ref" in refs/heads/*) is_branch=1 ;; esac ;;
    esac

    # THE PUSHED SHA IS PEELED to a commit (an annotated tag points at a tag object). One that
    # does not peel (a tag of a tree or blob) carries no commit: skipped silently.
    tip="$(git rev-parse -q --verify "${local_sha}^{commit}" 2>/dev/null </dev/null)" || continue

    # RANGE: the remote tip is trusted only if it is a commit in the local object store. For a new
    # ref (zero sha), or a force push over a tip never fetched here, or a remote tag that points
    # at a non-commit, the range is everything not on any remote-tracking ref. That can over-refuse
    # (a commit pushed here but never fetched back is still counted). It is NOT a guarantee of
    # never under-refusing: `--remotes` spans EVERY remote, so with several remotes a commit that
    # was published to a different remote than the one being pushed to counts as published.
    # Before 2026-10-16 an unfetched tip made `git log` fail, stderr was
    # discarded and zero commits were listed: the push passed in silence with foreign commits in it.
    # (The same selection as `hold_scan_ref`'s.) An unlistable range with NO hold present still
    # fails open, by decision: the hold check owns the fail-closed case.
    range_trusted=0
    if [ "$remote_sha" != "$ZERO" ] && git cat-file -e "${remote_sha}^{commit}" 2>/dev/null </dev/null; then
        range_trusted=1
        range=("$remote_sha..$tip")
    else
        # Without --not this would enumerate the entire history and refuse on the first
        # ancestor it met.
        range=("$tip" --not --remotes)
    fi

    # --- ENTRY-ID COLLISION SCAN --------------------------------------------------
    #
    # codescout:docs/issues/archive/2026-09-10-append-entry-refuses-on-unpushed-commits-with-a-remedy-no-session-may-perform.md
    # (Fix Part 1). `append_entry` used to refuse at ALLOCATE time whenever a
    # declared ledger had unpushed commits, on the theory that this was the moment
    # to catch two hosts independently allocating the same `PREFIX-N` id. It never
    # actually prevented that collision (a peer at origin allocates from origin's
    # mark regardless of whether this caller is refused) and its only remedy named
    # an action ("push this ledger's commits") no session may perform unasked. That
    # check is gone; THIS is where the collision is actually catchable.
    #
    # WHY A MERGE COMMIT, NOT "remote_sha is not an ancestor of local_sha". The
    # obvious siting -- refuse when this push is "divergent" -- fires on the WRONG
    # push. The collision is born in the merge that resolves a REJECTED push: host A
    # pushes first and succeeds; host B's push is rejected non-fast-forward (git's
    # own doing, before this hook can act on it); B fetches and merges, producing
    # merge commit M; B pushes M. At THAT push, `remote_sha` (A's tip) is trivially
    # an ancestor of `local_sha` (M's own parent) -- an ordinary fast-forward, the
    # opposite of "divergent". A check gated on ancestry fires on the doomed first
    # attempt (before any merge exists, nothing to inspect yet) and is silent on the
    # second attempt, which is the one that actually publishes the collision.
    #
    # So: inspect every MERGE COMMIT newly present in the range being pushed, not
    # the outer local/remote relationship. Every object this needs -- the merge and
    # both its parents -- is guaranteed present locally; you cannot hold a commit
    # without its parents. Unlike a check that tries to read `remote_sha`'s tree on
    # a divergent first attempt (that object may genuinely not be fetched yet -- a
    # real network dependency), this has no missing-object blind spot.
    #
    # THE TEST: for a merge M with parents P1, P2 and base=merge-base(P1,P2), if a
    # ledger's `entry_high_water_<PREFIX>` (a plain committed frontmatter scalar --
    # `src/librarian/text/entry_section.rs`'s `ENTRY_HIGH_WATER_PREFIX`, no catalog
    # access needed) advanced past base on BOTH sides, a collision in the resulting
    # id range is mathematically guaranteed -- two hosts each allocated from the same
    # base mark before either saw the other's commit. A targeted `git grep` for each
    # candidate `## PREFIX-N` heading inside M's own tree then NAMES the duplicate,
    # or confirms the merge already resolved it (a careful human bumped the mark and
    # renumbered, leaving one occurrence, not two).
    #
    # Best-effort throughout, matching this script's own contract: any git failure
    # degrades to "found nothing", never to blocking a push this scan cannot judge.
    entry_id_collisions=""
    if [ "$is_branch" -eq 1 ] && [ "$range_trusted" -eq 1 ]; then
        while read -r mc; do
            [ -n "$mc" ] || continue
            # shellcheck disable=SC2207
            parents=($(git show -s --format='%P' "$mc" 2>/dev/null))
            [ "${#parents[@]}" -eq 2 ] || continue   # non-merge, or octopus: skip, best-effort
            p1="${parents[0]}"; p2="${parents[1]}"
            base="$(git merge-base "$p1" "$p2" 2>/dev/null)" || continue
            [ -n "$base" ] || continue

            # Ledger paths touched by the merge at all -- cheap prefilter before the
            # per-prefix high-water reads below.
            while read -r path; do
                [ -n "$path" ] || continue
                case "$path" in *.md) ;; *) continue ;; esac

                mark_at() {  # <sha> <prefix> -> the committed high-water number, or empty
                    git show "$1:$path" 2>/dev/null \
                        | grep -m1 -E "^entry_high_water_${2}:[[:space:]]*[0-9]+" \
                        | grep -oE '[0-9]+$'
                }
                for prefix in $(git show "$mc:$path" 2>/dev/null \
                                | grep -oE '^entry_high_water_[A-Za-z0-9]+:' \
                                | sed -E 's/^entry_high_water_//; s/:$//'); do
                    b="$(mark_at "$base" "$prefix")"
                    a="$(mark_at "$p1" "$prefix")"
                    c="$(mark_at "$p2" "$prefix")"
                    [ -n "$b" ] && [ -n "$a" ] && [ -n "$c" ] || continue
                    [ "$a" -gt "$b" ] 2>/dev/null || continue
                    [ "$c" -gt "$b" ] 2>/dev/null || continue

                    lo=$((b + 1)); hi=$(( a < c ? a : c ))
                    n="$lo"
                    while [ "$n" -le "$hi" ]; do
                        tok="${prefix}-${n}"
                        hits="$(git grep -c -E "^## ${tok}([[:space:]]|$)" "$mc" -- "$path" 2>/dev/null)"
                        # `git grep -c` output is `<path>:<count>`; a real duplicate is count >= 2.
                        cnt="${hits##*:}"
                        if [ -n "$cnt" ] && [ "$cnt" -ge 2 ] 2>/dev/null; then
                            entry_id_collisions="${entry_id_collisions}    ${tok}  in ${path}  (merge ${mc:0:8})\n"
                        fi
                        n=$((n + 1))
                    done
                done
            done < <(git diff --name-only "$p1" "$mc" -- '*.md' 2>/dev/null)
        done < <(git log --format='%H' --merges "${range[@]}" 2>/dev/null)
    fi

    if [ -n "$entry_id_collisions" ]; then
        printf '\n  REFUSING THE PUSH: it carries a merge that defines an entry id twice.\n\n' >&2
        printf '  Two clones each allocated the token below from their own committed\n' >&2
        printf '  entry_high_water_ mark before either saw the others commit; the merge\n' >&2
        printf '  combined both definitions rather than resolving them. Duplicate id(s):\n\n' >&2
        printf '%b' "$entry_id_collisions" >&2
        printf '\n  Fix in your local merge commit: renumber the LATER definition to a fresh\n' >&2
        printf '  id (never a suffix), re-point any citation that meant it, amend, and push\n' >&2
        printf '  again. If the duplicate has no citations yet this is mechanical; if it is\n' >&2
        printf '  already cited elsewhere, decide which definition keeps the token.\n\n' >&2
        exit 1
    fi

    # One `git log` for the whole range, not one per commit: this runs on every push and a
    # guard people find slow is a guard people uninstall.
    #
    # DELIMITER IS 0x1F (unit separator), NOT TAB, and that is load-bearing. Tab is IFS
    # *whitespace*, and bash collapses runs of IFS-whitespace into a single delimiter — so
    # a commit with no trailer emits `sha<TAB><TAB>subject`, the two tabs read as one, and
    # the SUBJECT lands in `sid`. Every untrailered commit was then reported as foreign,
    # authored by its own subject line. Caught by the T10 case in
    # `tests/pre-push-foreign-session-guard.sh`; keep that case if you touch this line.
    # 0x1F is not whitespace, so empty fields survive.
    _fr_before=${#foreign_report}
    while IFS=$'\x1f' read -r sha sid subject; do
        [ -n "${sha:-}" ] || continue
        commit_rows="${sha:0:8}"$'\x1f'"${sid:-}"$'\x1f'"${subject}"$'\n'"${commit_rows}"
        total_n=$((total_n + 1))
        if [ -z "${sid:-}" ]; then
            untrailered_n=$((untrailered_n + 1))
            untrailered_report="${untrailered_report}    ${sha:0:8}  ${subject}"$'\n'
        elif [ "$sid" != "$me" ]; then
            # BEFORE the ack test, deliberately. See `foreign_pre_ack_n`'s declaration.
            foreign_pre_ack_n=$((foreign_pre_ack_n + 1))
            acked "$sid" && continue
            case ",$foreign_sids," in
                *",$sid,"*) ;;
                *) foreign_sids="${foreign_sids:+$foreign_sids,}$sid" ;;
            esac
            foreign_report="${foreign_report}    ${sha:0:8}  ${sid}  ${subject}"$'\n'
        else
            mine_n=$((mine_n + 1))
        fi
    done < <(git log --format='%H%x1f%(trailers:key=Session-Id,valueonly,separator=%x2C)%x1f%s' "${range[@]}" 2>/dev/null)
    # Which pushed refs the refusal is ABOUT, so the remedy can name them: one `<ref>\x1f<tip>`
    # row per NON-BRANCH ref that contributed an unacked foreign commit, and a flag for a branch.
    if [ "${#foreign_report}" -gt "$_fr_before" ]; then
        if [ "$is_branch" -eq 1 ]; then
            foreign_branch_ref=1
        else
            foreign_nonbranch_rows="${foreign_nonbranch_rows}${remote_ref}"$'\x1f'"${tip}"$'\n'
        fi
    fi
done

# BEGIN PUBLISH HOLD (refusal)
# Refuses, and exits 1 itself, BEFORE the untrailered note and the ack notes: a held commit is
# never part of the ordinary refuse-or-ack path. Text is printf lines, never an unquoted
# heredoc (see the heredoc-backtick case in the test suite).
if [ -n "$hold_lookup_error" ]; then
    printf '\n  REFUSING THE PUSH: cannot check publish hold for session %s; the hold ref is unreadable.\n\n' "$hold_lookup_error" >&2
    exit 1
fi
if [ -z "$held_sids" ] && [ "$hold_unlistable" -eq 1 ]; then
    printf '\n  REFUSING THE PUSH: PUBLISH HOLD. The push range could not be listed while holds exist,\n' >&2
    printf '  so this guard cannot tell whether the push carries a held commit.\n\n' >&2
    printf '  Run git fetch, check scripts/hold-publish.sh list, and push again once the range lists.\n\n' >&2
    exit 1
fi
if [ -n "$held_sids" ]; then
    _hs=()
    IFS=, read -ra _hs <<< "$held_sids"
    held_table="$(resolve_sids "${_hs[@]}")"

    printf '\n  REFUSING THE PUSH: PUBLISH HOLD. It carries commit(s) whose author has withheld them:\n\n' >&2
    printf '%s\n' "$held_report" >&2
    for _s in "${_hs[@]}"; do
        _ref="$(publish_hold_ref "$_s")" || exit 1
        _blob="$(git cat-file -p "$_ref" 2>/dev/null </dev/null)"
        _reason="$(printf '%s\n' "$_blob" | awk 'sub(/^reason: ?/, "") { print; exit }')"
        _setat="$(printf '%s\n' "$_blob" | awk '/^set-at: / { print $2; exit }')"
        _state="$(printf '%s\n' "$held_table" | awk -F'\t' -v s="$_s" '$1 == s { print $2; exit }')"
        _age="$(hold_age "$_setat")" || _age="unknown time"
        printf '  Held session %s  [%s]  held for %s\n' "$_s" "${_state:-?}" "$_age" >&2
        printf '    reason: %s\n' "$_reason" >&2
        printf '    release (the author or the operator decides): scripts/hold-publish.sh release %s\n\n' "$_s" >&2
    done
    printf '  A hold is its author saying these commits are not ready. Do not publish them.\n' >&2
    printf '  Only the author, or the operator, can release it.\n\n' >&2
    if [ "$hold_unlistable" -eq 1 ]; then
        printf '  Another pushed ref could not be listed while holds exist; that one is refused too until it lists.\n\n' >&2
    fi

    # The commits BELOW the oldest held one are not held, and pushing exactly that prefix is
    # allowed. Advised PER PUSHED REF, each line labelled with the branch: a push of several refs
    # has a different oldest held commit and a different remote tip for each, and taking the last
    # ref's would advise a prefix for the wrong branch.
    _below=0       # any ref has a pushable prefix (the own-hold sentence below reads it)
    while IFS=$'\x1f' read -r _pb _po _pr; do
        [ -n "${_pb:-}" ] || continue
        _parent="$(git rev-parse -q --verify "${_po}^" 2>/dev/null </dev/null)" || _parent=""
        _this=0; _unknown=0
        if [ -n "$_parent" ]; then
            if [ "$_pr" = "$ZERO" ]; then
                # A new remote branch: only what is not already on SOME remote is unpublished.
                _n="$(git rev-list --count "$_parent" --not --remotes 2>/dev/null </dev/null)" || _n=0
            elif git cat-file -e "${_pr}^{commit}" 2>/dev/null </dev/null; then
                _n="$(git rev-list --count "$_pr..$_parent" 2>/dev/null </dev/null)" || _n=0
            else
                # The remote tip is not in the local object store, so how much is unpublished
                # cannot be counted. Saying "nothing is unpublished" here would be a false claim.
                _n=0; _unknown=1
            fi
            [ "${_n:-0}" -gt 0 ] 2>/dev/null && _this=1
        fi
        if [ "$_this" -eq 1 ]; then
            _below=1
            printf '  [%s] The commits below the oldest held one are not held. To publish exactly those:\n\n' "$_pb" >&2
            printf '    git push %s %s:%s\n\n' "$push_remote" "$_parent" "$_pb" >&2
            printf '  That prefix is still subject to the ordinary foreign-session check.\n\n' >&2
        elif [ "$_unknown" -eq 1 ]; then
            printf '  [%s] No prefix can be computed: the remote tip %s is not in the local object store. Run git fetch, then push again.\n\n' "$_pb" "${_pr:0:8}" >&2
        else
            printf '  [%s] There is no prefix to push: nothing below the held commit is unpublished.\n\n' "$_pb" >&2
        fi
    done <<< "$held_prefix_rows"

    case ",$held_sids," in
        *",$me,"*)
            if [ "$_below" -eq 1 ]; then
                printf '  Your own commit is held: release your own hold first (scripts/hold-publish.sh release %s), or push only the prefix named above.\n\n' "$me" >&2
            else
                printf '  Your own commit is held: release your own hold first (scripts/hold-publish.sh release %s).\n\n' "$me" >&2
            fi
            ;;
    esac

    # The ack is compared the way `acked` does -- whitespace stripped, lowercased -- but WITHOUT
    # calling it, because `acked` accumulates `ack_matched` as a side effect.
    _ack_h="$(printf '%s' "$ack" | tr -d '[:space:]' | tr '[:upper:]' '[:lower:]')"
    _ack_hit=0
    if [ -n "$_ack_h" ]; then
        if [ "$_ack_h" = "all" ]; then
            _ack_hit=1
        else
            for _s in "${_hs[@]}"; do
                _sl="$(printf '%s' "$_s" | tr '[:upper:]' '[:lower:]')"
                case ",$_ack_h," in *",$_sl,"*) _ack_hit=1 ;; esac
            done
        fi
    fi
    if [ "$_ack_hit" -eq 1 ]; then
        printf '  An ack does not clear a hold: CODESCOUT_PUSH_ACK covers other sessions'"'"' unheld commits only.\n\n' >&2
    fi
    exit 1
fi
# END PUBLISH HOLD (refusal)

if [ "$untrailered_n" -gt 0 ]; then
    printf '\n  note: %d commit(s) in this push carry no Session-Id trailer, so this guard\n' "$untrailered_n" >&2
    printf '  cannot tell whose they are. Allowed, not vouched for:\n\n%s\n' "$untrailered_report" >&2
fi

# AN ACK THAT MATCHED NOTHING IS THE ONE WORTH SAYING OUT LOUD. The two looseness bugs fixed
# above produce a REFUSAL, which is visible. This one produces a PUSH: you typed a sid, the
# guard let the push through for unrelated reasons, and nothing anywhere records that your
# authorisation applied to no commit in the range. Reported, never fatal -- a stale ack left in
# a shell history is a harmless habit, and refusing on it would punish the careful.
#
# THE `!= "all"` REMOVED FROM THIS LINE GATED THREE JOBS WITH ONE CONDITION, and it was
# right for one of them. Skipping the per-token staleness loop under `all` is correct --
# no tokens were named, so there is no "you named the wrong sid" to report, and that loop
# is now gated on its own below. Skipping the empty-population note is harmless. Skipping
# the SID-NAMING branch is the defect: that branch fires precisely when a foreign
# population exists and was authorised, which is exactly what `all` does, and its readers
# are the sessions whose work just became public. They cannot audit a message that was
# never sent -- receiving nothing is byte-identical to nobody having pushed -- so the only
# party positioned to notice the omission is the pusher, who has no reason to look.
# docs/issues/archive/2026-09-15-push-ack-all-publishes-every-foreign-sessions-work-and-tells-none-of-them.md
if [ -n "$ack" ]; then
    _ifs2="$IFS"; IFS=,
    # shellcheck disable=SC2086
    set -- $(printf '%s' "$ack" | tr -d '[:space:]')
    IFS="$_ifs2"
    # THREE STATES, NOT TWO, AND THE MIDDLE ONE USED TO BE REPORTED AS THE FIRST. Per-token,
    # "X authored no commit in this push" is a claim about X and reads as "you named the wrong
    # sid" -- correct when foreign commits remain and X is absent from them. The other two
    # states are about the RANGE, not about a sid, so each is said once.
    #
    # WHY NOT `$foreign_report`, WHICH THIS BRANCH USED TO TEST: it is appended AFTER
    # `acked "$sid" && continue`, so a fully-matching ack empties it. Testing it here reported
    # "there was no foreign population" on a push whose ack had authorised six of them --
    # measured in production, sessionId c86ebb51, 52 commits, filed a60bdb57.
    #
    # A CORRECT REASON FOR THE WRONG QUESTION IS WHAT PRODUCED THAT. The comment removed from
    # here argued that borrowing `:228`'s `[ -n "$foreign_report" ] || exit 0` discriminator
    # "cannot disagree with it", and that is sound -- about WHETHER TO REFUSE. It is unsound
    # about WHETHER AN ACK APPLIED, because the ack is precisely what empties the variable.
    # The soundness of one question was transferred to the other and written down as a
    # coupling. Keep the two apart: `:228` asks whether foreign work REMAINS,
    # `$foreign_pre_ack_n` asks whether any EXISTED.
    if [ "$foreign_pre_ack_n" -eq 0 ]; then
        printf '\n  note: CODESCOUT_PUSH_ACK was set, but this push carries\n' >&2
        printf '  no commits by another session -- there was no foreign population for it to\n' >&2
        printf '  apply to, and the push was allowed on that basis, not on the ack. Nothing\n' >&2
        printf '  was authorised because nothing needed authorising. Harmless; a stale ack in\n' >&2
        printf '  a shell history is a habit, not an error.\n' >&2
    elif [ -z "$foreign_report" ]; then
        # THE ACK DID ALL OF ITS WORK. Say so plainly: naming every sid rather than reaching
        # for `all` is the behaviour this guard wants, and the note it used to print told
        # that pusher their care bought nothing.
        printf '\n  note: your ack authorised %d commit(s) by another session, and that is\n' \
            "$foreign_pre_ack_n" >&2
        printf '  why this push is allowed -- every foreign author in the range was named.\n' >&2
        printf '  The ack records YOUR operator decision about them; it does not speak for\n' >&2
        printf '  theirs, and it leaves each of them exactly as UNCLEARED as they were.\n' >&2
        # NAMING THEM IS WHAT MAKES THAT LAST SENTENCE ACTIONABLE, and until 2026-09-15 it
        # was not. `ack_matched` has held these sids since `:103` and was discarded here, so
        # the note stated a residual obligation and gave the reader no party to discharge it
        # against. Measured, with the author of this line as the instance: push 56f33bd2
        # carried 33 commits across four sessions, the note printed `24`, and THREE sessions
        # had work published with ZERO told. It surfaced three hours later because one of
        # them noticed origin had moved and reconstructed the range by hand -- undercounting
        # their own commits 5 against 12, which is precisely the work this print removes.
        #
        # The pusher is the one reader who cannot see the omission: they derived this list to
        # write the ack, so the note reads complete to them and to nobody else.
        # `docs/issues/archive/2026-09-15-the-ack-note-states-a-residual-obligation-and-names-no-one-to-discharge-it.md`
        #
        # NOT A REFUSAL and deliberately placed after the push is allowed: the push is
        # correct and authorised, and this is a courtesy owed afterwards. Blocking on it
        # would punish the path the guard is trying to encourage.
        printf '\n  Their sessions have NOT been told. Yours to do, now:\n' >&2
        # `%s\n`, and the newline is load-bearing. `printf '%s'` emits no trailing newline,
        # so `tr` hands `while read` a final UNTERMINATED line, `read` returns non-zero on
        # it, and the loop silently drops the LAST sid. Written that way first and caught by
        # this block's own test naming both sids — which matters because the failure is the
        # defect this note exists to fix, one level down: a list of who is owed a
        # notification that quietly omits one of them.
        printf '%s\n' "$ack_matched" | tr ',' '\n' | while IFS= read -r _s; do
            [ -n "$_s" ] || continue
            printf '      %s\n' "$_s" >&2
        done
        # The sid is the durable identifier and the route from it to a live session is not:
        # pid, socket and registry name all decay, and this guard runs in a git hook with no
        # way to know who is still alive. So it names the sids and points at the one
        # procedure that resolves them, rather than printing an address that may already be
        # stale -- `CLAUDE.md` § Reaching a Peer Session, RE-DERIVE AT USE AND NEVER CACHE.
        printf '  Resolve each to a live session with\n' >&2
        printf '  /codescout-companion:reaching-peer-sessions, then tell them their work is\n' >&2
        printf '  on origin. They cannot see this note, and their own standing instruction is\n' >&2
        printf '  the same as yours: push only when their user asks. So for them this is an\n' >&2
        printf '  outward-facing action on their work that their operator did not sanction,\n' >&2
        printf '  and they have to report it -- from your account, or from a reconstruction.\n' >&2
    elif [ -z "$ack_is_wildcard" ]; then
        # UNREACHABLE UNDER THE WILDCARD TODAY, AND GUARDED ANYWAY -- annotated so the next
        # reader need not re-derive the reachability, and so the guard is not mistaken for
        # a live branch. Under `all` every `acked` returns 0, so every foreign commit is
        # skipped, `$foreign_report` is always empty, and the `elif` above always wins.
        # The guard costs nothing and fails safe if that ever changes: without it `$@`
        # holds the single token `all`, which `ack_matched` no longer contains, and this
        # loop would print "CODESCOUT_PUSH_ACK named all, which authored no commit in this
        # push" -- a plausible sentence naming a session that does not exist.
        for _tok in "$@"; do
            [ -n "$_tok" ] || continue
            case ",$ack_matched," in
                *",$_tok,"*) ;;
                *) printf '\n  note: CODESCOUT_PUSH_ACK named %s, which authored no commit in\n' "$_tok" >&2
                   printf '  this push, so the ack had no effect on it. Check you named the sid\n' >&2
                   printf '  you meant -- an ack matching nothing is silent otherwise.\n' >&2 ;;
            esac
        done
    fi
fi

# A SECOND READER DEPENDS ON THIS EXPRESSION, not just on this early return. The inert-ack
# note above branches on `-z "$foreign_report"` to distinguish "you named a sid that authored
# nothing" from "there was no foreign population at all", and it does so by borrowing THIS
# line's discriminator rather than computing its own -- deliberately, so the two cannot
# disagree. Switching this to a count, a `$foreign_sids` test, or an earlier return without
# updating that branch leaves it answering a question the guard no longer asks, and the note
# then fires on the wrong side. Both ends carry this clause; neither is the whole record.
[ -n "$foreign_report" ] || exit 0

branch="$(git rev-parse --abbrev-ref HEAD 2>/dev/null || echo '<branch>')"

_ifs="$IFS"; IFS=,
# shellcheck disable=SC2086
set -- $foreign_sids
IFS="$_ifs"
addr_table="$(resolve_sids "$@")"

state_of() { printf '%s\n' "$addr_table" | awk -F'\t' -v s="$1" '$1==s{print $2; exit}'; }
addr_of()  { printf '%s\n' "$addr_table" | awk -F'\t' -v s="$1" '$1==s{print $3; exit}'; }

# THE LADDER, COMPUTED. This was ~60 lines of prose asking the reader to derive their own rung
# with rev-list. The guard holds the range and the trailers, so it can name the rung outright.
# Prose that asks for a derivation the emitter could have performed is prose that gets skipped.
plan=""
rung_sha=""
rung_sid=""
while IFS=$'\x1f' read -r _sha _sid _subj; do
    [ -n "${_sha:-}" ] || continue
    if [ -z "$_sid" ]; then
        plan="${plan}    ${_sha}  (no Session-Id trailer -- allowed, not vouched for)"$'\n'"              ${_subj}"$'\n'
    elif [ "$_sid" = "$me" ]; then
        plan="${plan}    ${_sha}  (yours)"$'\n'"              ${_subj}"$'\n'
    else
        if [ -z "$rung_sha" ]; then rung_sha="$_sha"; rung_sid="$_sid"; fi
        plan="${plan}    ${_sha}  ${_sid}  [$(state_of "$_sid")]  $(addr_of "$_sid")"$'\n'"              ${_subj}"$'\n'
    fi
done <<TABLE
$commit_rows
TABLE

case "$(state_of "$rung_sid")" in
    LIVE) rung_line="its author is LIVE at $(addr_of "$rung_sid") -- ask them to push it" ;;
    gone) rung_line="its author has exited, so it is unowned; ack it and say so in your next commit message" ;;
    *)    rung_line="its author could not be resolved from this host -- that is not the same as gone" ;;
esac

# THE REMEDY BRANCHES ON WHETHER THE READER OWNS ANYTHING IN THE RANGE, because the refspec
# form needs a sha of theirs to substitute. Composed from the computed ladder alone -- a
# property of the RANGE -- it prescribed a refspec to readers who had no sha of their own,
# and the move that state actually produces is the branch push the same sentence warns
# against. Observed live 2026-09-09 by a session whose only unpushed work had been swept into
# a peer's pathspec commit, leaving a range it had authored none of.
# cluster/hint-composed-without-the-request (IC-22).
#
# DO NOT COLLAPSE THE BRANCHES BY DELETING THE REFSPEC SENTENCE. At mine_n >= 1 it prevents a
# real hazard, and the field-3 repair above is what finally lets this guard SEE that form.
if [ "$mine_n" -gt 0 ]; then
remedy="$(cat <<EOF
  THE LADDER CLEARS THIS WITH ZERO ACKS, and it is the resolution rather than a fallback:
  each commit becomes pushable BY ITS OWN AUTHOR the moment the one below it is published.
  The lowest foreign rung is

    $rung_sha
    $rung_line

  You push yours by refspec once nothing foreign sits beneath it, say "done", they push
  theirs, up to the top. Every commit is published by whoever wrote it and no sid is ever
  acked. Use a refspec at EVERY rung -- pushing the branch name publishes the whole stack
  including commits above you:

      git push origin <your-sha>:$branch
EOF
)"
else
remedy="$(cat <<EOF
  YOU AUTHOR 0 OF THE $total_n COMMIT(S) IN THIS PUSH. There is no refspec for you to form,
  because a refspec names a sha of your own and you hold none in this range. Every route
  from here publishes work that is not yours.

  THE LADDER STILL CLEARS THIS WITH ZERO ACKS -- but not by you pushing. Each commit becomes
  pushable BY ITS OWN AUTHOR the moment the one below it is published. The lowest foreign
  rung is

    $rung_sha
    $rung_line

  ASK THAT AUTHOR TO PUSH IT THEMSELVES, and ask them the three-state question below rather
  than "may I push this" -- you are not waiting for your turn on the ladder, you are waiting
  for THEIR push. When the stack clears you will still have nothing of your own to send.

  Pushing the branch name is the move this state invites and the one to refuse: it sends the
  entire foreign stack and adds nothing of yours to it.
EOF
)"
fi

# A TAG OR refs/wip/* REFUSAL NAMES THE REF, NOT HEAD'S BRANCH. The branch remedy above ends in
# `git push origin <your-sha>:$branch`, which for a refused `refs/tags/v9` pointed at the branch
# HEAD happens to be on and never named the tag (2026-10-16). A tag points at one fixed commit, so
# it cannot be narrowed to "your prefix" with a refspec: the honest routes are the authors
# publishing first, or the ack. Text is printf lines (no unquoted heredoc, no backtick hazard).
publish_name="$branch"
if [ -n "$foreign_nonbranch_rows" ]; then
    nb_remedy="  THE REFUSED REF IS NOT A BRANCH. It is a tag or refs/wip/* name and it points at ONE fixed"$'\n'
    nb_remedy="${nb_remedy}  commit: publishing it publishes EVERY unpublished commit beneath that commit, the foreign"$'\n'
    nb_remedy="${nb_remedy}  ones listed above included. A refspec cannot narrow it to a prefix of yours -- pushing"$'\n'
    nb_remedy="${nb_remedy}  your sha under that name would publish a different commit as the ref. The refused ref(s):"$'\n\n'
    _nb_first=""
    while IFS=$'\x1f' read -r _nr _nt; do
        [ -n "${_nr:-}" ] || continue
        [ -n "$_nb_first" ] || _nb_first="$_nr"
        nb_remedy="${nb_remedy}    ${_nr}  (at ${_nt:0:8})"$'\n'
    done <<< "$foreign_nonbranch_rows"
    nb_remedy="${nb_remedy}"$'\n'"  Two ways forward: the authors above publish their commits (each by its own sha, to its"$'\n'
    nb_remedy="${nb_remedy}  branch) and you push the ref again, or your operator authorises it and you ack, naming the ref:"$'\n\n'
    nb_remedy="${nb_remedy}      CODESCOUT_PUSH_ACK=\"$foreign_sids\" git push $push_remote $_nb_first"
    if [ "$foreign_branch_ref" -eq 0 ]; then
        # No branch is being refused, so the branch remedy (a refspec onto HEAD's branch) is
        # dropped; what stays is what is true of the range: who the pusher is to it, and the rung.
        remedy=""
        if [ "$mine_n" -eq 0 ]; then
            remedy="  YOU AUTHOR 0 OF THE $total_n COMMIT(S) IN THIS PUSH."$'\n\n'
        fi
        remedy="${remedy}  The lowest foreign rung is"$'\n\n'"    $rung_sha"$'\n'"    $rung_line"$'\n\n'"${nb_remedy}"
        publish_name="$_nb_first"
    else
        remedy="${remedy}"$'\n\n'"${nb_remedy}"
    fi
fi

cat >&2 <<EOF

  REFUSING THE PUSH: it would publish commits belonging to another session.

  A commit held back pending its operator's decision and one merely not yet pushed are
  byte-identical, and git records nothing that separates them. This guard does not decide
  that. It asks the question at the one moment it is still answerable.

  THE STACK, oldest first. Addresses resolved live, just now:

$plan
  Your session id:  $me

$remedy

  IT STALLS ON AN UNCLEARED AUTHOR, which is the common case and not the exception. Ask the
  AUTHOR which of three states they are in:

    withheld                 pending their operator. You hold.
    not withheld, UNCLEARED  ordinary mid-task work -- and they hold no push authorisation
                             of their own either, because "push only when the user asks" is
                             every session's standing instruction. This is the usual answer.
    cleared                  their operator said push.

  "Not withheld" is about their INTENT, never about your authorisation. Reading it as
  clearance is how this guard gets satisfied and bypassed in the same breath.

  THEN ASK YOUR OPERATOR. A peer can report what they were told; a peer CANNOT grant.
  Routing the ask sideways is what makes a standoff -- four sessions held for eight hours
  that way, each correctly refusing to decide what none of them had authority over.

  AND THE MIRROR, WHICH IS THE HALF THIS BANNER USED TO STATE IN ONE DIRECTION ONLY: your
  ack records YOUR operator's decision and does not speak for the operators of the sessions
  it names. "A peer cannot grant" and "your grant does not cover a peer" are the same rule
  read from the two ends, and only the first was written down.

  A RUNG ASSIGNMENT EXPIRES. "I am last, blocking nobody" is true when formed and decays
  with no signal, and a session that believes it is last stops using refspecs -- which is
  exactly when a branch push publishes everyone beneath it. Carry the instant: "I am last as
  of $(date -u '+%H:%M:%SZ')" can expire; "I am last" does not know how to.

  IF EVERY AUTHOR BELOW YOU IS UNCLEARED, YOU HAVE NO RUNG AND NO REFSPEC. The ack is then
  the only route, and it goes to your operator, never to a peer:

      CODESCOUT_PUSH_ACK="$foreign_sids" git push <args>

  THAT LIST IS THE GUARD'S ARITHMETIC, NOT A WITNESSED BINDING. It computed those sids from
  the range; it did not witness your operator's decision about them, and it cannot -- the
  decision is formed in prose and the ack carries sids, with no surface joining the two.
  Handing you a ready-made list reads like a check that happened. Nothing here verifies that
  what you described to your operator is what you are about to send.

  AND TAKING THIS ROUTE OVERTAKES THE THREE-STATE QUESTION RATHER THAN ANSWERING IT. An ack
  is not a fourth author state and it does not move anyone into "cleared": every author below
  you stays exactly as UNCLEARED as they were, and the push proceeds on a different authority
  instead. So the table above does not describe the outcome -- do not record the result as
  consent by the named authors, and do not read your own ack back later as evidence that any
  of them agreed. Raised independently by 3 of 5 authors polled after a real ack push on
  2026-09-10; the sharpest form was "never resolved, only overtaken".

  AN AUTHORISATION NAMES A SET; A BRANCH PUSH SENDS A PREFIX. They coincide only when nothing
  lands between the decision and the push, which on a shared tree is the unusual case.
  \`git push origin $publish_name\` satisfies "push what I authorised" to the letter while sending
  whatever arrived since. Re-derive the range, compare it to what was actually decided, then
  send the decided set by sha. Measured window: ninety seconds.

  Full derivations, and why every line above exists: docs/RELEASE.md § Concurrent-Work Rules.
  Class: docs/trackers/observer-blindness.md OB-20.
EOF
exit 1
