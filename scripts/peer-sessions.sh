#!/usr/bin/env bash
# peer-sessions.sh — enumerate the Claude Code sessions actually sharing a checkout.
#
# WHY THIS EXISTS
#
# `ListAgents` is scoped to ONE profile's session registry, while the socket
# directory is machine-global. A session started under a different profile is
# therefore invisible to it — and the omission is silent: the short count is
# reported as complete, with no hint that it is a subset.
#
# The profile COUNT is deliberately not stated here. It is a per-machine fact;
# this script discovers it at run time by reading CLAUDE_CONFIG_DIR out of
# /proc, so nothing below ever used a hardcoded list. The count that used to sit
# in this comment had decayed anyway — it named three profiles when seven
# `.claude*` config dirs existed, five of them holding a `sessions/` (measured
# 2026-09-08). CLAUDE.md § Reaching a Peer Session carried the identical
# sentence and lost it for the same reason: a per-machine fact copied into a
# tracked file has no owner and decays silently.
#
# MECHANISM, measured 2026-08-31 (was inferred until then). Two layers, different
# scopes:
#
#   discovery  $CLAUDE_CONFIG_DIR/sessions/<pid>.json   PER-PROFILE
#   delivery   /run/user/<uid>/cc-socks/<pid>.sock      PER-USER, shared
#
# ListAgents renders the registry; SendMessage writes to the socket. That is the
# whole asymmetry: 3 records in ~/.claude/sessions + 4 in ~/.claude-sdd/sessions =
# 7 = every live session, while each session's ListAgents shows only its own
# profile's registry minus itself. Confirmed from BOTH cells, n=7, no exceptions.
#
# This script reads the socket directory, which cannot be scoped by config dir even
# in principle — that is why it sees all of them, and why the PROFILE column below
# can tell you exactly WHICH ONES your own ListAgents is blind to. Knowing the
# partition is enumerable is the difference between "the population is unknowable,
# use sockets" and "here is the population, and here is your blind half."
#
# Measured 2026-08-30: ListAgents reported 3 sessions in the codescout checkout
# (self + 2 peers). This probe found FIVE, one of which had been running since
# 11:10:52 — before any inter-session message that day — and was invisible to
# every participant. Six authorship misattributions were made that afternoon, each
# a correct elimination over a population short by at least two.
#
# See docs/issues/archive/2026-08-30-listagents-omits-cross-profile-sessions-in-the-same-checkout.md
# (BL-58). The underlying defect is in the harness and cannot be fixed here; this
# is the local mitigation, made runnable so it fires at the moment of use rather
# than being remembered.
#
# USAGE
#   ./scripts/peer-sessions.sh            # every session, all checkouts
#   ./scripts/peer-sessions.sh .          # only sessions whose cwd is HERE
#   ./scripts/peer-sessions.sh /some/repo # only sessions in that tree
#
# TEST SEAMS, for tests/peer-sessions.sh
#   CODESCOUT_CC_SOCKS_DIR  the folder of the session sockets
#   CODESCOUT_LAUNCHER_CHANGE_SECS  see scripts/launcher-rule.sh
set -euo pipefail

. "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/launcher-rule.sh"

SOCK_DIR="${CODESCOUT_CC_SOCKS_DIR:-/run/user/$(id -u)/cc-socks}"
FILTER="${1:-}"
if [ -n "$FILTER" ]; then
    FILTER=$(cd "$FILTER" && pwd)
fi

if [ ! -d "$SOCK_DIR" ]; then
    echo "no socket directory at $SOCK_DIR — no Claude Code sessions registered" >&2
    exit 0
fi

# Identify the caller by walking up from THIS shell, which is a child of its own
# MCP server by construction. Do NOT use `pgrep … | head -1`: several codescout
# servers run at once and head -1 samples arbitrarily — measured 2026-08-30
# returning a chain that terminated at a PEER's session, i.e. it identified the
# caller as someone who sends the caller messages.
self_pid=""
p=$$
for _ in 1 2 3 4 5 6; do
    [ -r "/proc/$p/comm" ] || break
    if [ "$(tr -d '\0' < "/proc/$p/comm")" = "claude" ]; then
        self_pid="$p"
        break
    fi
    p=$(awk '{print $4}' "/proc/$p/stat" 2>/dev/null) || break
    [ -z "$p" ] && break
    [ "$p" = "1" ] && break
done

# Which config profile a session belongs to — the axis ListAgents is scoped to.
# An UNREADABLE environ yields "?" rather than the default: "we could not look"
# and "it is the default profile" are different facts, and collapsing them would
# make this probe commit the same sin it exists to expose.
profile_of() {
    _pp_pid="$1"
    if [ ! -r "/proc/$_pp_pid/environ" ]; then
        echo "?"
        return
    fi
    _pp_cfg=$(tr '\0' '\n' < "/proc/$_pp_pid/environ" 2>/dev/null \
              | sed -n 's/^CLAUDE_CONFIG_DIR=//p') || _pp_cfg=""
    # Unset is meaningful: it means the default profile, not "unknown".
    [ -z "$_pp_cfg" ] && _pp_cfg="$HOME/.claude"
    basename "$_pp_cfg"
}

# Which BINARY a process is running, and whether that binary has since been
# replaced. `readlink /proc/<pid>/exe` appends a literal " (deleted)" once the
# inode has been unlinked, which is exactly what a rebuild or a CC upgrade does.
#
# THAT SUFFIX IS THE ANSWER. Do not compare process start time against binary
# mtime, which was the fix originally proposed for this: it is a proxy for an
# event the script cannot observe (*did this process load the current bytes?*)
# and it is wrong in both directions — a process started between the build
# finishing and the rename completing reads fresh and is not, and a
# byte-identical rebuild reads stale and is not. Worse, it FAILS OPEN in exactly
# the case it targets: `stat` on the "(deleted)" string errors, the comparison
# gets an empty operand, `[ N -lt "" ]` errors to stderr and evaluates false,
# and the stale row prints nothing at all. Measured 2026-09-01 against pid
# 997544. See docs/issues/archive/2026-08-31-peer-sessions-never-compares-start-time-to-build-time.md.
binary_state() {
    _bs=$(readlink "/proc/$1/exe" 2>/dev/null) || { echo "?"; return; }
    [ -z "$_bs" ] && { echo "?"; return; }
    case "$_bs" in
        *" (deleted)") echo "REPLACED" ;;
        *)            echo "current" ;;
    esac
}

# The identifying part of a binary's path. For `claude` this is the version
# directory (2.1.252) — the axis that actually varies between sessions, and one
# worth printing: six distinct CC versions were live in this checkout on
# 2026-09-01. For codescout it is always "codescout", so callers print the state
# word alone rather than a name that carries no information.
binary_name() {
    _bn=$(readlink "/proc/$1/exe" 2>/dev/null) || { echo "?"; return; }
    [ -z "$_bn" ] && { echo "?"; return; }
    basename "${_bn% (deleted)}"
}

# Whether a process can ANSWER at all, which no other column says. A session in state T
# (SIGSTOPped) keeps its socket and its registry row, so it is listed, addressable and
# LISTED=yes exactly like a busy peer. But it cannot read a message, and any lock it or
# its codescout server holds stays held until it resumes. Measured 2026-09-14: a session
# stopped for four days held a SHARED lock on the production catalog while this table
# offered it as a peer to ask
# (docs/issues/archive/2026-09-14-a-stopped-session-holds-a-catalog-lock-and-reads-as-a-live-peer.md).
#
# The state is the first field after the LAST ')' of /proc/<pid>/stat, never the third
# whitespace field: field 2 is the comm in parentheses, and a comm may itself contain
# spaces and ')'. A process named `a) T b` has a naive third field of `T` while it sleeps.
proc_state() {
    _ps=$(cat "/proc/$1/stat" 2>/dev/null) || { echo "?"; return; }
    [ -z "$_ps" ] && { echo "?"; return; }
    _ps=${_ps##*) }
    case "${_ps%% *}" in
        T | t) echo "STOPPED" ;;
        Z | X) echo "ZOMBIE" ;;
        R | S | D | I | W | P | K) echo "ok" ;;
        *) echo "?" ;;
    esac
}

# The codescout MCP server is a CHILD of the session process, so its freshness is
# a DIFFERENT question from the session's own — and it is the one that moves,
# because codescout is rebuilt many times a day while `claude` upgrades rarely.
# The originally proposed fix read /proc/<session>/exe only, which answers the
# question that almost never changes and leaves the one that does invisible.
# Measured 2026-09-01: 5 of 11 codescout servers held replaced inodes while every
# other instrument — this script, ListAgents, and a correct ~/.cargo/bin symlink
# — reported them healthy.
#
# One pass over /proc rather than one scan per session. Processes exit while the
# glob is being walked, so every read is guarded: an unreadable entry is a race,
# not an error, and letting it reach stderr would put noise above the table.
#
# A session can have MORE THAN ONE codescout child: a /mcp spawns a replacement and the
# harness does not always close the old one, which lives on with nobody talking to it
# (docs/issues/archive/2026-09-25-mcp-reconnect-can-leave-the-replaced-server-connected.md). The
# session talks to the NEWEST, so that is the one reported, by start time. Until
# 2026-09-25 this kept whichever child the glob visited last. The glob sorts lexically, so
# a leaked stale server with a longer pid masked a current one, and the row read
# `cs REPLACED` for a session whose live server was fine. The older ones are counted and
# shown as `+N superseded`; `scripts/stale-servers.sh` lists them by pid.
declare -A CS_OF_SESSION CS_START CS_EXTRA CS_BEFORE CS_BEFORE_START
scan_cs_children() {
for _stat in /proc/[0-9]*/stat; do
    _cp=${_stat#/proc/}; _cp=${_cp%/stat}
    [ -r "/proc/$_cp/comm" ] || continue
    [ "$(tr -d '\0' < "/proc/$_cp/comm" 2>/dev/null || true)" = "codescout" ] || continue
    _sl=$(cat "$_stat" 2>/dev/null) || continue
    # After the LAST ')': field 4 (ppid) is the 2nd there and field 22 (start ticks) the 20th.
    _sl=${_sl##*) }
    read -r _cpp _cst < <(awk '{ print $2, $20 }' <<< "$_sl")
    [ -n "${_cpp:-}" ] && [ -n "${_cst:-}" ] || continue
    if [ -n "${CS_OF_SESSION[$_cpp]:-}" ]; then
        CS_EXTRA[$_cpp]=$(( ${CS_EXTRA[$_cpp]:-0} + 1 ))
        if [ "$_cst" -le "${CS_START[$_cpp]}" ]; then
            if [ "$_cst" -gt "${CS_BEFORE_START[$_cpp]:-0}" ]; then
                CS_BEFORE[$_cpp]=$_cp
                CS_BEFORE_START[$_cpp]=$_cst
            fi
            continue
        fi
        CS_BEFORE[$_cpp]=${CS_OF_SESSION[$_cpp]}
        CS_BEFORE_START[$_cpp]=${CS_START[$_cpp]}
    fi
    CS_OF_SESSION[$_cpp]=$_cp
    CS_START[$_cpp]=$_cst
done
}
scan_cs_children

# A server that a launcher started (docs/superpowers/specs/2026-12-25-server-swaps-itself-design.md):
# `codescout start` is then a small launcher that runs the server as its child, and swaps it at a
# release.
is_launched() {
    case "$(tr '\0' ' ' 2>/dev/null < "/proc/$1/cmdline" || true)" in
        *" --launched-by "* | *" --launched-by="*) return 0 ;;
    esac
    return 1
}

self_profile="?"
if [ -n "$self_pid" ]; then
    self_profile=$(profile_of "$self_pid")
fi

printf '%-9s %-4s %-8s %-13s %-6s %-40s %-24s %s\n' PID SELF STATE PROFILE LISTED CWD STARTED BINARIES
live=0
stale=0
matched=0
blind=0
visible=0
replaced=0
by_itself=no
unanswerable=0
for sock in "$SOCK_DIR"/*.sock; do
    [ -e "$sock" ] || continue
    pid=$(basename "$sock" .sock)

    if [ ! -d "/proc/$pid" ]; then
        stale=$((stale + 1))
        printf '%-9s %-4s %-8s %-13s %-6s %-40s %-24s %s\n' \
            "$pid" "" "?" "?" "?" "" "" "stale socket (no process)"
        continue
    fi

    comm=$(tr -d '\0' < "/proc/$pid/comm" 2>/dev/null || echo "?")
    cwd=$(readlink "/proc/$pid/cwd" 2>/dev/null || echo "(unreadable)")
    started=$(ps -o lstart= -p "$pid" 2>/dev/null | sed 's/^ *//')
    live=$((live + 1))

    if [ -n "$FILTER" ] && [ "$cwd" != "$FILTER" ]; then
        continue
    fi
    matched=$((matched + 1))

    mark=""
    [ "$pid" = "$self_pid" ] && mark="<--"

    prof=$(profile_of "$pid")
    # Would the CALLER's ListAgents show this row? It lists its own profile's
    # registry minus itself, so: same profile and not us.
    if [ "$pid" = "$self_pid" ]; then
        vis="self"
    elif [ "$prof" = "?" ] || [ "$self_profile" = "?" ]; then
        vis="?"
    elif [ "$prof" = "$self_profile" ]; then
        vis="yes"
        visible=$((visible + 1))
    else
        vis="NO"
        blind=$((blind + 1))
    fi

    # Two binaries, two independent freshness questions. `cc` is the Claude Code
    # version this session runs; `cs` is the codescout MCP server it talks to.
    # They move on different clocks — codescout is rebuilt many times a day,
    # `claude` upgrades rarely — which is why reading only the session's own exe
    # answers the question that almost never changes.
    cc_ver=$(binary_name "$pid")
    cc_st=$(binary_state "$pid")
    [ "$cc_st" = "current" ] && cc_show="cc $cc_ver" || cc_show="cc $cc_ver $cc_st"
    cs_pid="${CS_OF_SESSION[$pid]:-}"
    # Under a launcher the session's codescout child is the launcher, and the server it talks to
    # is one of the launcher's children: scripts/launcher-rule.sh has the rule.
    launcher=""
    if [ -n "$cs_pid" ] && [ -n "${CS_OF_SESSION[$cs_pid]:-}" ] && is_launched "${CS_OF_SESSION[$cs_pid]}"; then
        launcher=$cs_pid
        cs_pid=${CS_OF_SESSION[$launcher]}
        if [ -n "${CS_BEFORE[$launcher]:-}" ]; then
            _age=$(ps -o etimes= -p "$cs_pid" 2>/dev/null | tr -d ' ') || _age=""
            [ "${_age:-0}" -le "$LAUNCHER_CHANGE_SECS" ] || cs_pid=${CS_BEFORE[$launcher]}
        fi
    fi
    if [ -n "$cs_pid" ]; then
        cs_show="cs $(binary_state "$cs_pid")"
        if [ -n "$launcher" ] && [ "$cs_show" = "cs REPLACED" ]; then
            cs_show="$cs_show, takes the release by itself"
            by_itself=yes
        fi
        # The server is the one that holds catalog locks, and it stops with its session,
        # so its state is reported beside its freshness rather than folded into STATE.
        cs_st=$(proc_state "$cs_pid")
        [ "$cs_st" = "ok" ] || cs_show="$cs_show $cs_st"
        if [ -n "$launcher" ]; then
            [ "$(binary_state "$launcher")" != REPLACED ] || cs_show="$cs_show (launcher, no action)"
            launcher_st=$(proc_state "$launcher")
            [ "$launcher_st" = "ok" ] || cs_show="$cs_show, launcher $launcher_st"
        fi
        _extra="${CS_EXTRA[$pid]:-0}"
        [ "$_extra" -gt 0 ] && cs_show="$cs_show +$_extra superseded"
    else
        cs_show="cs none"
    fi
    binaries="$cc_show / $cs_show"
    case "$binaries" in *REPLACED*) replaced=$((replaced + 1)) ;; esac

    state=$(proc_state "$pid")
    case "$state $cs_show" in *STOPPED* | *ZOMBIE*) unanswerable=$((unanswerable + 1)) ;; esac

    printf '%-9s %-4s %-8s %-13s %-6s %-40s %-24s %s\n' \
        "$pid" "$mark" "$state" "$prof" "$vis" "$cwd" "$started" "$binaries"
done

echo
if [ -n "$FILTER" ]; then
    echo "$matched session(s) with cwd = $FILTER; $live live overall, $stale stale socket(s)."
    if [ "$stale" -gt 0 ]; then
        echo "Stale sockets are listed regardless of the filter and are NOT in the $matched:"
        echo "a dead process has no readable cwd, so whether it was in this tree is unknowable."
    fi
else
    echo "$live live session(s), $stale stale socket(s)."
fi

# The payoff line. Counted from the rows rather than derived by arithmetic, so it
# cannot drift when a row lands in the "?" bucket that is neither visible nor blind.
echo
if [ "$self_profile" = "?" ]; then
    echo "Could not read this session's own profile, so the LISTED column is unknown"
    echo "rather than false. Do not read the blanks as \"visible\"."
else
    # `visible` and `blind` are incremented AFTER the filter's `continue`, so under a
    # filter they count matching rows only. Pairing them with $live would state a
    # filtered numerator against an unfiltered denominator — a count answering a
    # different question than the sentence it sits in, which is the exact defect this
    # script exists to expose. Measured 2026-08-31: it read "2 of the 7" when the
    # scope held 5.
    if [ -n "$FILTER" ]; then
        scope_n="$matched"
        scope_word="session(s) with cwd = $FILTER"
    else
        scope_n="$live"
        scope_word="live session(s)"
    fi
    echo "ListAgents in THIS session (profile $self_profile) shows $visible of the $scope_n"
    echo "$scope_word. $blind are invisible to it — the LISTED=NO rows — and it reports its"
    echo "short count as complete. The blind half is ENUMERABLE, not unknowable: that is the"
    echo "whole difference this column buys you."
fi
echo
if [ "$replaced" -gt 0 ]; then
    echo "$replaced of the $matched row(s) above run a binary that has since been REPLACED —"
    echo "the process holds an inode that no longer exists at that path. A rebuild or a CC"
    echo "upgrade does that, and nothing else reports it: start time, cwd and a correct"
    echo "~/.cargo/bin symlink all read healthy. Such a session's numbers are evidence about"
    echo "the build it LOADED, not about the tree on disk — the same discipline the note below"
    echo "applies to authorship, extended to the other thing a peer report invites you to infer."
    if [ "$by_itself" = yes ]; then
        echo "A release that a server takes by itself is held back by a job or another active"
        echo "project, and given up after two failed starts: there workspace(action=\"status\")"
        echo "shows blocked_by; if it stays, type /mcp."
    fi
else
    echo "No row above runs a replaced binary. Note what that does and does not say: it means"
    echo "each process still holds the inode at its path, not that the path holds current"
    echo "source — an unbuilt commit is invisible to this check."
fi

echo
if [ "$unanswerable" -gt 0 ]; then
    echo "$unanswerable of the $matched row(s) above cannot answer: the session, or the codescout"
    echo "server it owns, is STOPPED (state T) or a ZOMBIE. It keeps its socket and its registry"
    echo "row, so everything else here lists it like a busy peer, but a message to it is queued"
    echo "and never read, and a lock it holds stays held until it resumes. Do not wait on it, and"
    echo "do not signal another session's process yourself: resuming it (SIGCONT) or ending it is"
    echo "its operator's call, and the operator is the one to ask."
    echo
fi
echo "Any pid above is addressable whether or not ListAgents lists it:"
echo "  SendMessage(to: \"uds:$SOCK_DIR/<pid>.sock\", …)"
echo
echo "This bounds the POPULATION. It does not attribute a write — eliminating over"
echo "a complete set is still elimination. To attribute, ask, or find a positive"
echo "identification; do not infer authorship from who else was present."
