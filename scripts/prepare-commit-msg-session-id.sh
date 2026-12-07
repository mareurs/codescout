#!/usr/bin/env bash
#
# Stamp resolved root session ownership into commits.
# Claude keeps its legacy bare Session-Id; Codex uses codex:<sid> and agy uses agy:<sid>.
# Context resolution rejects competing native/explicit roots before editing the message.
# Historical motivation and the preserved trailer replay/coauthor policy follow.
#
# WHY THIS EXISTS
# ---------------
# Several Claude Code sessions work this checkout at once. Every one of them commits
# as the SAME git author, from the SAME working tree, seconds apart. So `%an`, commit
# adjacency and the dirty-file list are constant across sessions BY CONSTRUCTION —
# they carry zero ownership signal, and no amount of care extracts one from them.
#
# Measured 2026-09-01: five misattributions across three sessions in one evening.
# Every one was resolved by ASKING a peer; not one by inference. Two of them were made
# inside a message correcting the previous one. That is
# docs/trackers/issue-clusters.md IC-10 (`authorship-unrecoverable-after-the-fact`),
# which until this hook had `Mechanism status: none yet`.
#
# One line in the commit makes the question answerable from the artifact itself,
# forever, with no registry and no live session to ask.
#
# MECHANISM, measured 2026-09-01
# ------------------------------
# `CLAUDE_CODE_SESSION_ID` reaches a git hook. Verified through git itself:
#
#     git -c 'alias.x=!echo $CLAUDE_CODE_SESSION_ID' x   ->  c0ab9bc4-...
#
# It is INJECTED per child spawn rather than inherited: it is absent from the claude
# process's own /proc/<pid>/environ and present in every child. That is the stronger
# property — a hook spawned at commit time gets the CURRENT conversation id, so it
# does not suffer the `/clear` staleness that forced codescout to build the
# rendezvous mechanism in src/server.rs for its long-lived MCP subprocess.
#
# WHAT IS DELIBERATELY NOT RECORDED
# ---------------------------------
# The profile (`$CLAUDE_CONFIG_DIR`), the pid, and the messaging socket are all
# available here and all omitted on purpose.
#
#   - The profile is a personal home path. tests/committed_paths.rs fails the build
#     for one in a script; a commit message is the same leak into a surface that test
#     does not scan. CLAUDE.md already holds that per-machine paths must not be
#     committed, because they read as FALSE to anyone on another machine.
#   - The pid is recyclable, and — measured 2026-09-01 — it is not even present on
#     half the commit paths in this repo: `CLAUDE_PID` is set in native Bash and
#     UNSET in codescout's `run_command`, while `CLAUDE_CODE_SESSION_ID` is identical
#     in both. A hook keyed on the pid would have stamped an empty field for every
#     codescout-side commit while working perfectly wherever it was tested from Bash.
#     The socket dies with the session. Both are rotting pointers in a permanent
#     record; one of them is also intermittently absent.
#
# The uuid alone answers the question that actually failed — "is this hunk from my
# session or another?" — and it answers it without any lookup at all. Resolving an id
# to a human name stays a local scan of ~/.claude*/sessions/*.json for the matching
# `sessionId` field, needed only while a session is live, which is exactly when you
# can just ask it.
#
# SCOPE LIMIT, stated rather than glossed
# ---------------------------------------
# A subagent inherits its parent window's CLAUDE_CODE_SESSION_ID (measured: the only
# distinguishing marker is CLAUDE_CODE_CHILD_SESSION=1). So a commit made from a
# subagent carries the PARENT window's id. That is the intended granularity here —
# the unit of ownership is the window, because that is the unit that shares a working
# tree — but it means this hook does not distinguish parent from subagent.
#
# A commit from a plain terminal has no such variable and gets NO trailer, rather than
# a guessed one. Absence is honest; a default would be a fabricated owner.

set -uo pipefail

msg_file="${1:-}"
[ -n "$msg_file" ] || exit 0
[ -f "$msg_file" ] || exit 0

_identity_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
. "$_identity_dir/publish-identity.sh" || exit 1
session_id="$(publish_identity)" || exit 1
[ -n "$session_id" ] || exit 0

# A `Session-Id:` LINE THE PARSER CANNOT SEE. git reads only the message's FINAL paragraph as
# trailers, and `--if-exists doNothing` below is scoped to that same paragraph. A `Session-Id:`
# an author wrote by hand ABOVE the final block is therefore prose to every query, and invisible
# to the guard, so the stamp below lands beside it: the text carries two, the parser reads one.
# Measured on 48 of 802 commits between 2026-09-01 and 2026-09-06
# (docs/issues/archive/2026-09-06-a-hand-written-trailer-above-the-final-block-defeats-if-exists-donothing.md).
#
# This NAMES it and changes nothing. Stripping the line would be a larger act than stamping an
# absent field -- it edits a message the author wrote, which the bug file keeps as the contested
# option -- while stderr here is the committing session's own output, so the one party who can
# act on it (amend the message) is the one who reads it. Raw lines minus parsed lines, rather
# than a search for "the line above the block": the parser is the authority on where the block
# starts, so this cannot disagree with it. A stamped message re-run by --amend has equal counts
# and stays silent.
# THE SESSION-ID STAMP AND THIS WARNING NOW LIVE IN THE VENDORED CORE
# (scripts/session-bridge-git-hooks/prepare-commit-msg, copied from the claude-plugins repository by
# scripts/sync-session-bridge-hooks.sh). This hook resolves the identity once, hands it to the core
# through SESSION_BRIDGE_IDENTITY_CMD, and the core stamps the trailer and names a hand-written
# line above the final paragraph. What stays here is codescout-only: the identity resolver
# (publish-identity.sh, which knows Codex), the bare Co-Authored-Session-Id warning and the
# co-author stamping from CODESCOUT_INDEX_ACK.
#
# DEGRADE OPEN, AND LOUDLY. A missing or failing core must not refuse the commit: this hook runs
# for every commit of every session, and the shim that execs it already treats a missing script
# that way. The cost is a commit with no trailer, which the pre-push guard reports as untrailered.
_core="$_identity_dir/session-bridge-git-hooks/prepare-commit-msg"
if [ -r "$_core" ]; then
    export CODESCOUT_RESOLVED_SESSION_ID="$session_id"
    SESSION_BRIDGE_IDENTITY_CMD='printf "%s\n" "$CODESCOUT_RESOLVED_SESSION_ID"' \
        bash "$_core" "$msg_file" \
        || echo "prepare-commit-msg-session-id: warning: the vendored core exited non-zero; the Session-Id trailer may be missing." >&2
else
    echo "prepare-commit-msg-session-id: warning: $_core is missing or unreadable; no Session-Id trailer was written. Run scripts/sync-session-bridge-hooks.sh --check." >&2
fi

# A BARE `Co-Authored-Session-Id:` TOKEN. The guard resolves a token with no `codex:` or
# `claude-code:` prefix to a CLAUDE hold ref (`publish_hold_ref`), on purpose: legacy trailers are
# bare Claude ids. A Codex thread id written bare is therefore read as a Claude session, and its
# hold is looked up in the wrong namespace (867546ab6; docs/issues/archive/2026-11-06-codex-coauthor-trailer-missing-namespace.md).
# A uuid does not name its harness, so this cannot tell a legacy Claude id from a mistaken Codex
# one. It NAMES the token and changes nothing, like the Session-Id check above: stderr here is the
# committing session's own output, and that session can amend the message. Only the final
# paragraph is read (`--parse`), the one place git reads trailers from.
#
# A token that THIS RUN's CODESCOUT_INDEX_ACK names is skipped: the hook writes that token itself
# (below), the pre-commit guard has already validated it, and on an --amend it is already in the
# message. Reporting it would make every amend of an acked commit warn about a line the hook put
# in the right place (tests/prepare-commit-msg-session-id.sh, "and so is an --amend of it"). A
# bare token the run's ack does not name is still reported.
index_ack="$(printf '%s' "${CODESCOUT_INDEX_ACK:-}" | tr -d '[:space:]')"
bare_co=""
while IFS= read -r _tok; do
    [ -n "$_tok" ] || continue
    case ",$index_ack," in *",$_tok,"*) continue ;; esac
    bare_co="${bare_co:+$bare_co,}$_tok"
done < <(git interpret-trailers --parse "$msg_file" \
    | sed -n 's/^Co-Authored-Session-Id:[[:space:]]*//p' \
    | grep -Ev '^(codex:|agy:|claude-code:|-$|$)')
if [ -n "$bare_co" ]; then
    echo "prepare-commit-msg-session-id: Co-Authored-Session-Id has a token with no harness prefix" \
        "($bare_co). The publish guard reads it as a Claude Code session. If a Codex thread wrote the" \
        "work, write codex:<id> instead (git commit --amend). A bare Claude Code id is correct as it is." >&2
fi

# `interpret-trailers` rather than an append: this repo's commits already carry a
# Co-Authored-By trailer, and appending after a blank line would open a SECOND
# trailer block, which `git log --format='%(trailers:key=...)'` does not read as one.
# `--if-exists doNothing` is what makes re-runs idempotent, so --amend, rebase and
# squash never accumulate duplicates.
# (The Session-Id stamp itself is done above by the vendored core, with the same
# `--if-exists doNothing` policy described here.)

# THE OTHER AUTHORS, WRITTEN RATHER THAN PASTED.
#
# `scripts/pre-commit-foreign-index.sh` admits a commit carrying another session's staged
# paths when CODESCOUT_INDEX_ACK names every one of their sids, and it PRINTS the matching
# `Co-Authored-Session-Id:` trailers for the committer to paste. Pasting is where it broke:
# git parses ONLY the message's final paragraph as trailers, so a line placed above an
# existing `Co-Authored-By` block is readable prose and invisible to every query. Three
# instances are filed in
# docs/issues/archive/2026-09-06-a-hand-written-trailer-above-the-final-block-defeats-if-exists-donothing.md,
# and in one of them (`7a986ac3`) a third party's content was committed with no attribution
# surface at all -- `git blame` hands an auditor one session, confidently, and nothing in
# the commit contradicts it.
#
# So the hook writes them. The paste step is removed rather than documented better.
#
# ORDER IS WHAT MAKES THIS SOUND, and it is measured: git fires pre-commit BEFORE
# prepare-commit-msg. By the time this runs, the guard has already refused unless the ack
# named EVERY foreign owner -- so the list below is one the guard validated as complete, on
# a commit it let through. This hook is not deciding anything; it is recording a decision
# already made and already checked.
#
# A SEPARATE INVOCATION, and the flag is the reason rather than tidiness. `--if-exists` is
# global to one `interpret-trailers` call, and the two keys need opposite policies:
#
#   Session-Id            doNothing       single-valued, and on a rebase replaying a peer's
#                                         commit `addIfDifferent` would ADD ours beside
#                                         theirs -- inventing a second author.
#   Co-Authored-Session-Id addIfDifferent MULTI-valued. Measured: with `doNothing`, two
#                                         distinct sids write ONE trailer -- every co-author
#                                         after the first is silently dropped, which is the
#                                         exact failure this block exists to prevent.
#                                         `addIfDifferent` writes both and stays idempotent
#                                         across --amend, rebase and squash (verified: a
#                                         second pass still yields two, not four).
#
# Absent or empty ack -> nothing written, not an empty trailer. A commit with no other
# authors must look like one.
# (`index_ack` is computed above, where the bare-token check needs it too.)
if [ -n "$index_ack" ]; then
    ack_trailers=()
    while IFS= read -r _sid; do
        [ -n "$_sid" ] || continue
        # `-` is the stage log's UNATTRIBUTED sentinel, never a session. The guard refuses
        # an ack naming it, so reaching here with one means the ack was set by hand on a
        # commit the guard did not gate. Recording `Co-Authored-Session-Id: -` would put a
        # co-author that does not exist into a permanent record.
        [ "$_sid" = "-" ] && continue
        ack_trailers+=(--trailer "Co-Authored-Session-Id: $_sid")
        # `printf '%s\n'`, NOT `printf '%s'`. Without the trailing newline `read` returns
        # non-zero on the final element and the loop body never runs for it, so the LAST
        # sid is silently dropped -- and with one sid that is the only sid. Measured: it
        # made a two-element ack look like the sentinel filter working, because the element
        # being dropped happened to be the one the filter was meant to drop.
    done < <(printf '%s\n' "$index_ack" | tr ',' '\n')

    if ((${#ack_trailers[@]})); then
        git interpret-trailers \
            --in-place \
            --if-exists addIfDifferent \
            "${ack_trailers[@]}" \
            "$msg_file"
    fi
fi
