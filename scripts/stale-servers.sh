#!/usr/bin/env bash
#
# Which running codescout processes are executing a binary that no longer exists on disk,
# and which of them is a thing you can actually do something about?
#
# THE THIRD KIND: A LAUNCHER (docs/superpowers/specs/2026-12-25-server-swaps-itself-design.md)
#   `codescout start` over stdio is then a small launcher that holds the client's pipes and
#   runs the server as its child, with `--launched-by`. The launcher swaps that child at a
#   release, so a stale server under it needs no /mcp. A launcher is told by its child, not by
#   its own command line. A launcher on a replaced binary needs no action: it only passes
#   lines on. For a while after a swap the old server is still its child and ends by itself.
#
# WHY THIS EXISTS
#   `cargo rb` + `/mcp` makes the new code run in THIS session. It does nothing for every
#   other Claude Code session already holding a codescout server: those keep executing the
#   binary they started from, serving that build's guides, prompt surfaces and guide
#   routing until they are reconnected. Measured 2026-08-21 on this machine: 22 of 26
#   processes stale, oldest 17 days. Nothing raises — the commits are on the branch, the
#   binary on disk is current, the suite is green, and only /proc disagrees.
#
# WHY IT REPORTS TWO POPULATIONS AND NO COMBINED TOTAL
#   `pgrep -x codescout` matches on the process NAME, and a mux runs the same binary — so
#   an LSP multiplexer (`codescout mux --socket …`) is indistinguishable from an MCP server
#   (`codescout start`) by name alone. Until 2026-09-14 this script counted them together
#   and printed one `total=`, under a header that said "servers". Two things were wrong
#   with that, and the second is the one that cost a reader something:
#
#     - the number was a mixed unit. Measured 2026-09-14 05:45:56: `total=22` where one
#       row was a kotlin mux, i.e. 1 of the 4 rows reported `current`. The share is not
#       reliably small — a partition verified 2026-09-01 read 9 servers + 3 muxes.
#     - the closing remedy said "Reconnect those sessions (/mcp)", which a mux row cannot
#       obey. A mux has no Claude Code session and no /mcp; it is spawned by a server,
#       keyed by project hash, shared across sessions, and it EXITS BY ITSELF once idle
#       past its `--idle-timeout` (its own cmdline carries the value). A server has no
#       idle-timeout option, so a stale one never recycles. Opposite correct actions,
#       one sentence, nothing in the output telling them apart.
#
#   So there is deliberately no `total=` line to bring back. The unit error is not policed,
#   it is unrepresentable: every count this prints names its population.
#   (docs/issues/archive/2026-09-14-the-stale-server-probe-counts-lsp-muxes-under-a-name-that-excludes-them.md)
#
# WHAT THE PREDICATE LITERALLY COUNTS
#   Processes named exactly `codescout` whose /proc/<pid>/exe symlink resolves to a path
#   ending in " (deleted)" — the kernel reporting that the inode the process is executing
#   has been unlinked, which is what a release build does to the previous binary.
#
#   It is NOT a version comparison. A process started from a byte-identical rebuild also
#   reads STALE, because the inode changed even though the contents did not. And a process
#   reading `current` is only current relative to the inode now at that path.
#
# BLIND SPOTS — note which DIRECTION each one bounds the count in
#   Under-count (the number is a floor):
#     - Only processes whose /proc this user can read.
#     - `pgrep -x codescout` matches argv[0] exactly: a process launched through a wrapper
#       or a differently-named symlink is invisible here. (~/.cargo/bin/codescout is a
#       symlink to target/release/codescout, so `exe` resolves to the target — that case
#       IS covered.)
#     - The count is a floor if a process is mid-start.
#   Over-count (the number is a ceiling):
#     - A mux is counted, as a mux. Before the split above it was counted as a server, and
#       that was the only blind spot running in this direction while all the documented
#       ones ran the other way — so a reader who read the caveats carefully concluded the
#       number was a floor when it was neither.
#   Neither:
#     - Says nothing about WHICH build a stale process runs, only that it is not the
#       current inode. A deleted inode carries no version.
#
# TEST SEAMS
#   --classify        read one cmdline per line on stdin, print `server` or `mux` per line
#   --conn            read `pid|ppid|start|kind|parent|age` lines on stdin, print `pid|CONN`;
#                     kind is `server`, `launched` (a server with --launched-by) or `mux`;
#                     age is in seconds, 0 when left out
#   --table-report    read `age|pid|ppid|kind|flag|conn|started` lines on stdin, print the
#                     table, its counts and the remedy, as the live run does
#   --remedy N M [K [L]]  print the remedy for N reconnectable stale servers, M stale muxes,
#                     K superseded servers and L stale servers under a launcher
#   --sessions-report read `pid|ppid|kind|flag|conn|cwd|self` lines on stdin, print the
#                     per-session fleet report that `--sessions` prints live
#   CODESCOUT_CC_SOCKS_DIR  the folder of the session sockets, for the suite's live rows
#   CODESCOUT_LAUNCHER_CHANGE_SECS  see scripts/launcher-rule.sh
#   The flags exist so `tests/stale-servers.sh` can drive the real classifiers and the real
#   remedy text without live processes of any kind: a mux exists only while a language
#   server is warm, which is exactly why the mux defect was absent from most runs, and a
#   superseded server exists only after a /mcp the harness failed to close.
#
# --sessions: THE FLEET, PER SESSION (added 2026-09-27, run by scripts/rb.sh after a build)
#   The table above is per PROCESS. The person who just rebuilt needs it per SESSION: which
#   Claude Code sessions still talk to a server on the replaced binary, so do not have the
#   build yet. /mcp is a slash command only a session's operator can type, so the report
#   is addressed to that operator, not to the sessions. Right after a real build every
#   pre-existing server is on the replaced inode, the builder's own included, so the list
#   is normally EVERY session, and the builder's row is marked. That is the point, not
#   noise: a fix reaches exactly the sessions that reconnect
#   (docs/boxes/quality/bugs/2026-12-01-a-rebuild-reaches-the-rebuilding-session-only-every-other.md).
#
# THE SECOND AXIS: CONN, whether anything still TALKS to a server (added 2026-09-25)
#   STATUS answers "is this the binary on disk?". It cannot answer "is anyone connected?",
#   and the two come apart. A `/mcp` spawns a new server, but the harness does not always
#   close the old one's stdin, so the old process lives on with nobody to send it a request
#   (docs/issues/archive/2026-09-25-mcp-reconnect-can-leave-the-replaced-server-connected.md). On a
#   live binary it read `current` here, the one label guaranteed to stop a reader looking.
#   CONN marks a server or a launcher:
#     live        the NEWEST server under a Claude Code session: the one it talks to
#     launcher    a launcher; under a session, the newest one
#     launched    the server of a session's launcher that the session talks to: the newest, or
#                 the one before it while the newest waits (scripts/launcher-rule.sh)
#     launched-other  the served server of a launcher under a non-Claude parent (agy/codex swap)
#     waiting     a newest server under a launcher that has not taken over yet
#     kept        an older server under a launcher. It ends by itself.
#     SUPERSEDED  an older server or launcher under the same session. A newer one replaced it.
#     NO-PARENT   its parent process no longer exists
#     -           a mux, or a parent that is not a Claude Code session
#   "Newest is the one it talks to" holds by construction of /mcp, which spawns the
#   replacement, and was observed directly: workspace(status) named the newest of three.
#   It is NOT applied to other parents. A codex process has been seen running four
#   servers at once, and nothing here says it uses only one, so those rows get `-`.
#   A session is recognised by its socket in cc-socks, never by `comm`: a version-pinned
#   install names its binary after the version, so its comm is `2.1.258`, not `claude`.
#   Starts are compared as NUMBERS (clock ticks), because the text "1000" sorts before "999".
#
# Reports only; never gates. Always exits 0.

set -uo pipefail

. "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/launcher-rule.sh" || exit 0

# The whole partition, in one place. Sourced by both the live loop and `--classify`, so a
# test that drives the flag is driving production and not a re-implementation of it.
#
# Matched on the process's OWN cmdline rather than on its parent's, deliberately. The
# parent test — "is the parent a `claude`?" — carries a latent false positive on any
# checkout whose own path contains a `claude` component, which this one does: a mux whose
# parent server was launched from `target/release/codescout` classifies as a server under it. That test
# happens not to fire only because live servers run via the ~/.cargo/bin/codescout symlink,
# which is an accident of launch path and not a property of the test. Found by a peer
# 2026-09-01 by checking the snippet against every live mux instead of assuming; the
# `mux --socket` form needs no parent lookup and gave the identical partition on the same
# population (9 servers + 3 muxes). Also recorded in memory `gotchas` § MCP Binary Symlink.
kind_of_cmdline() {
    case "$1" in
        *"mux --socket"*) echo mux ;;
        *)                echo server ;;
    esac
}

cmdline_of() {
    tr '\0' ' ' < "/proc/$1/cmdline" 2>/dev/null
}

# A server that a launcher started.
is_launched() {
    case "$1" in
        *" --launched-by "* | *" --launched-by="*) return 0 ;;
    esac
    return 1
}

SOCK_DIR="${CODESCOUT_CC_SOCKS_DIR:-/run/user/$(id -u)/cc-socks}"

# `session` / `other` / `gone`. /proc first: a dead session can leave its socket file behind,
# and a socket with no process is not a session anyone is in.
parent_kind() {
    if [ ! -d "/proc/$1" ]; then
        echo gone
    elif [ -S "$SOCK_DIR/$1.sock" ]; then
        echo session
    else
        echo other
    fi
}

# Start time in clock ticks since boot: /proc/<pid>/stat field 22, read after the LAST ')'
# because a comm may contain spaces and ')'. Finer than `etimes`, whose one-second
# resolution ties a server with its replacement when /mcp runs twice in a second.
start_ticks() {
    _st=$(cat "/proc/$1/stat" 2>/dev/null) || { echo 0; return; }
    _st=${_st##*) }
    awk '{ print $20 }' <<< "$_st"
}

# The CONN axis, over the whole population at once, because "superseded" is a property of
# a server RELATIVE to its siblings and no per-process test can see it. Reads
# `pid|ppid|start|kind|parent|age` lines; prints `pid|CONN` in input order.
mark_superseded() {
    awk -F'|' -v late="$LAUNCHER_CHANGE_SECS" '
        { pid[NR] = $1; pp[NR] = $2; st[NR] = $3 + 0; kd[NR] = $4; par[NR] = $5; age[NR] = $6 + 0 }
        $4 != "mux" { row[$1] = NR }
        END {
            # A launcher is the codescout process above a launched server.
            for (i = 1; i <= NR; i++)
                if (kd[i] == "launched" && pp[i] in row) launcher[pp[i]] = 1
            # A session talks to its newest server or launcher. Of a launcher note its newest
            # server and the one before it.
            for (i = 1; i <= NR; i++) {
                if (kd[i] != "mux" && par[i] == "session" && (!(pp[i] in newest) || st[i] > newest[pp[i]]))
                    newest[pp[i]] = st[i]
                if (kd[i] == "launched" && pp[i] in launcher) {
                    p = pp[i]
                    if (!(p in young) || st[i] > st[young[p]]) {
                        if (p in young) before[p] = young[p]
                        young[p] = i
                    } else if (!(p in before) || st[i] > st[before[p]])
                        before[p] = i
                }
            }
            # Which one a launcher serves with: scripts/launcher-rule.sh has the rule.
            for (p in young)
                served[p] = (p in before) && age[young[p]] > late ? before[p] : young[p]
            for (i = 1; i <= NR; i++) {
                c = "-"
                if (kd[i] == "launched" && pp[i] in launcher) {
                    up = row[pp[i]]
                    if (par[up] == "session" && st[up] < newest[pp[up]]) c = "kept"
                    else if (st[i] < st[served[pp[i]]]) c = "kept"
                    else if (st[i] > st[served[pp[i]]]) c = "waiting"
                    else if (par[up] == "session") c = "launched"
                    else if (par[up] == "other") c = "launched-other"
                    else if (par[up] == "gone") c = "NO-PARENT"
                } else if (kd[i] != "mux") {
                    if (par[i] == "gone") c = "NO-PARENT"
                    else if (par[i] == "session" && st[i] < newest[pp[i]]) c = "SUPERSEDED"
                    else if (pid[i] in launcher) c = "launcher"
                    else if (par[i] == "session") c = "live"
                }
                print pid[i] "|" c
            }
        }'
}

# The per-session fleet report. Reads `pid|ppid|kind|flag|conn|cwd|self` lines: CONN is
# already computed (mark_superseded), ppid is the session (for a server under a launcher,
# the launcher's parent), cwd is the session's LAUNCH directory, and self is `self` on the
# caller's own session. A session is listed once, when the server it talks to is on the
# replaced binary: under /mcp, or as taking the release by itself. A superseded server does not list its session: /mcp cannot help it,
# and the session's own live server may be current.
sessions_report() {
    awk -F'|' -v sockdir="$SOCK_DIR" '
        $3 == "server" && $5 == "live" && $4 == "STALE" && !($2 in seen) {
            seen[$2] = 1; n++; sess[n] = $2; cwd[n] = $6; me[n] = $7
        }
        $3 == "server" && $5 == "launched" && $4 == "STALE" && !($2 in auto) {
            auto[$2] = 1; m++; asess[m] = $2; acwd[m] = $6; ame[m] = $7
        }
        $5 == "SUPERSEDED"                                        { sup++ }
        $3 == "server" && $5 == "launched-other" && $4 == "STALE" { other_launched++ }
        $3 == "server" && $5 == "-" && $4 == "STALE"              { other++ }
        $3 == "server" && $5 == "NO-PARENT"                       { orphan++ }
        END {
            if (n == 0 && m == 0) {
                print "FLEET: no Claude Code session talks to a server on a replaced binary."
            }
            if (n > 0) {
                printf "FLEET: %d Claude Code session(s) still talk to a server on the REPLACED binary,\n", n
                print "so they do not have this build yet. /mcp in each one picks it up, and only the"
                print "operator of that session can type it:"
                for (i = 1; i <= n; i++)
                    printf "    %-9s %s/%s.sock  launched in %s%s\n", sess[i], sockdir, sess[i], cwd[i],
                        (me[i] == "self" ? "   <-- you: /mcp here too" : "")
            }
            if (m > 0) {
                printf "FLEET: %d Claude Code session(s) on a replaced binary, each takes the release by itself, no /mcp,\n", m
                print "once the build is marked (scripts/rb.sh marks it; after another build: scripts/rb.sh --mark):"
                print "(held back by a job or another active project, and after two failed starts:"
                print "workspace(action=\"status\") shows blocked_by; if it stays, type /mcp)"
                for (i = 1; i <= m; i++)
                    printf "    %-9s %s/%s.sock  launched in %s%s\n", asess[i], sockdir, asess[i], acwd[i],
                        (ame[i] == "self" ? "   <-- you" : "")
            }
            if (sup)            printf "%d superseded server(s) will not be reaped by /mcp: scripts/stale-servers.sh lists them.\n", sup
            if (other_launched) printf "%d stale server(s) under a non-Claude launcher (Antigravity and Codex take the release by themselves once on a launcher with this change).\n", other_launched
            if (other)          printf "%d stale server(s) under a non-Claude parent without a launcher are beyond /mcp.\n", other
            if (orphan)         printf "%d server(s) have no parent process left.\n", orphan
        }'
}

# The caller's own session: the first ancestor of this shell that owns a socket in
# cc-socks. Not a `comm` test, since a version-pinned install has comm=2.1.258.
self_session() {
    local p=$$
    while [ -n "$p" ] && [ "$p" -gt 1 ] 2>/dev/null; do
        [ -S "$SOCK_DIR/$p.sock" ] && { echo "$p"; return; }
        p=$(sed -n 's/^PPid:[[:space:]]*//p' "/proc/$p/status" 2>/dev/null)
    done
}

# Split by addressee, because the two populations' correct next actions are opposite and a
# reader who follows the wrong one either hunts a session that does not exist or leaves a
# process running that will never recycle on its own. Each branch is emitted only when its
# own population is non-empty, so the message never names an action with nobody to perform
# it — the failure CLAUDE.md § Testing Discipline names as the untested half of a guard.
remedy() {
    local stale_servers="$1" stale_muxes="$2" superseded="${3:-0}" by_itself="${4:-0}"
    [ "$stale_servers" -eq 0 ] && [ "$stale_muxes" -eq 0 ] && [ "$superseded" -eq 0 ] &&
        [ "$by_itself" -eq 0 ] && return 0
    echo
    if [ "$stale_servers" -gt 0 ]; then
        echo "SERVERS: a stale server with no launcher serves the guides, prompt surfaces and guide"
        echo "routing of the build it started from, and never recycles: 'codescout start' takes no"
        echo "idle-timeout. Reconnect those sessions (/mcp) to pick up the current binary."
    fi
    if [ "$by_itself" -gt 0 ]; then
        echo "LAUNCHERS: a stale server under a launcher takes the release by itself (Claude Code,"
        echo "Antigravity, Codex), with no /mcp, once the build is marked (scripts/rb.sh marks it;"
        echo "after another build: scripts/rb.sh --mark). A job or another active project holds it"
        echo "back, and two failed starts end it: workspace(action=\"status\") shows blocked_by; if it stays, type /mcp"
        echo "(or restart the client)."
    fi
    if [ "$superseded" -gt 0 ]; then
        # Its own branch because the SERVERS remedy is wrong for it: /mcp is what left it.
        echo "SUPERSEDED: a newer server under the same session replaced this one on a /mcp, and"
        echo "nothing will send it a request again, whatever its STATUS says. /mcp does not reap"
        echo "it, because /mcp is what left it. Nor does SIGTERM (measured 2026-09-25); SIGKILL"
        echo "does, and the session's live server is unaffected. Killing one is the operator's"
        echo "call for that session. Before doing it, check that its stdin peer is still the"
        echo "session's claude process and that a newer server is live:"
        echo "docs/issues/archive/2026-09-25-mcp-reconnect-can-leave-the-replaced-server-connected.md."
    fi
    if [ "$stale_muxes" -gt 0 ]; then
        echo "MUXES: no action, and there is no session to reconnect. A mux is spawned by a"
        echo "server, keyed by project hash, shared across sessions, and exits by itself once"
        echo "idle past the --idle-timeout its own cmdline carries. Stale exactly while it is"
        echo "being queried; healthy the moment nobody cares."
    fi
}

# The table, its counts and the remedy. Reads `age|pid|ppid|kind|flag|conn|started` lines, in
# the order to print them: KIND is `server`, `launcher` or `mux`, CONN as mark_superseded gave it.
#
# A superseded server is counted out of the SERVERS remedy even when it is stale: telling
# its session to /mcp is the one instruction that cannot help it. A server under a launcher
# is counted out too, as is one that waits to take over, and one kept by a launcher is counted
# apart: it ends by itself.
table_report() {
    local e pid pp kd fl conn st stale note
    local superseded=0 stale_live=0 by_itself=0 kept=0
    local n_server=0 stale_server=0 n_mux=0 stale_mux=0 n_launcher=0 stale_launcher=0

    printf '%-10s %-9s %-9s %-8s %-8s %-14s %s\n' AGE_SEC PID PPID KIND STATUS CONN STARTED
    while IFS='|' read -r e pid pp kd fl conn st; do
        [ -n "${pid:-}" ] || continue
        stale=0
        [ "$fl" = STALE ] && stale=1
        note=""
        [ "$conn" = SUPERSEDED ] && superseded=$((superseded + 1))
        if [ "$kd" = mux ]; then
            n_mux=$((n_mux + 1)) stale_mux=$((stale_mux + stale))
        elif [ "$kd" = launcher ]; then
            n_launcher=$((n_launcher + 1)) stale_launcher=$((stale_launcher + stale))
            [ "$stale" -eq 0 ] || [ "$conn" = SUPERSEDED ] || note="launcher, no action"
        elif [ "$conn" = kept ]; then
            kept=$((kept + 1))
            fl=- note="old server, no action"
        else
            n_server=$((n_server + 1)) stale_server=$((stale_server + stale))
            if [ "$conn" = waiting ]; then
                note="waits for the change, no action"
            elif [ "$stale" -eq 1 ] && [ "$conn" = launched ]; then
                by_itself=$((by_itself + 1))
                note="takes the release by itself"
            elif [ "$stale" -eq 1 ] && [ "$conn" = launched-other ]; then
                by_itself=$((by_itself + 1))
                note="under a non-Claude launcher (Antigravity/Codex take the release by themselves once on a current launcher)"
            elif [ "$conn" != SUPERSEDED ] && [ "$conn" != NO-PARENT ]; then
                stale_live=$((stale_live + stale))
            fi
        fi
        printf '%-10s %-9s %-9s %-8s %-8s %-14s %s%s\n' "$e" "$pid" "$pp" "$kd" "$fl" "$conn" "$st" "${note:+  <- $note}"
    done

    echo
    # One line per population, and no combined figure. A `total=` here would be the exact
    # mixed unit this script was fixed to stop printing.
    printf 'servers=%-4s stale=%-4s current=%-4s superseded=%s\n' \
        "$n_server" "$stale_server" "$((n_server - stale_server))" "$superseded"
    printf 'muxes=%-6s stale=%-4s current=%s\n'   "$n_mux"    "$stale_mux"    "$((n_mux - stale_mux))"
    printf 'launchers=%-2s stale=%-4s current=%-4s old_servers_kept=%s\n' \
        "$n_launcher" "$stale_launcher" "$((n_launcher - stale_launcher))" "$kept"

    remedy "$stale_live" "$stale_mux" "$superseded" "$by_itself"
}

case "${1-}" in
    --classify)
        while IFS= read -r line; do kind_of_cmdline "$line"; done
        exit 0
        ;;
    --conn)
        mark_superseded
        exit 0
        ;;
    --remedy)
        remedy "${2-0}" "${3-0}" "${4-0}" "${5-0}"
        exit 0
        ;;
    --sessions-report)
        sessions_report
        exit 0
        ;;
    --table-report)
        table_report
        exit 0
        ;;
esac

mode=table
[ "${1-}" = "--sessions" ] && mode=sessions

rows=""
conn_in=""
declare -A PPID_OF LAUNCHED_UNDER IS_LAUNCHER

for p in $(pgrep -x codescout 2>/dev/null); do
    exe=$(readlink "/proc/$p/exe" 2>/dev/null) || continue
    cmdline=$(cmdline_of "$p")
    kind=$(kind_of_cmdline "$cmdline")
    case "$exe" in
        *" (deleted)") flag=STALE ;;
        *)             flag=current ;;
    esac
    # Sort key is etimes (elapsed SECONDS, numeric). Deliberately NOT `ps lstart`: that is
    # a "Wed Aug 20 …" string, and sorting it lexically orders by WEEKDAY NAME — which on
    # 2026-08-21 reported two-day-old processes as the newest on a machine whose newest
    # was 17 seconds old (reconnaissance-patterns:R-104).
    etimes=$(ps -o etimes= -p "$p" 2>/dev/null | tr -d ' ')
    ppid=$(ps -o ppid= -p "$p" 2>/dev/null | tr -d ' ')
    started=$(ps -o lstart= -p "$p" 2>/dev/null)
    rows="${rows}${etimes:-999999999}|${p}|${ppid}|${kind}|${flag}|${started}"$'\n'
    PPID_OF[$p]=${ppid:-0}
    conn_kind=$kind
    if [ "$kind" = server ] && is_launched "$cmdline"; then
        conn_kind=launched
        LAUNCHED_UNDER[${ppid:-0}]=1
    fi
    conn_in="${conn_in}${p}|${ppid}|$(start_ticks "$p")|${conn_kind}|$(parent_kind "${ppid:-0}")|${etimes:-0}"$'\n'
done

# A launcher is the codescout process above a launched server.
for p in "${!LAUNCHED_UNDER[@]}"; do
    [ -n "${PPID_OF[$p]:-}" ] && IS_LAUNCHER[$p]=1
done

declare -A CONN
while IFS='|' read -r cp cc; do
    [ -n "${cp:-}" ] && CONN[$cp]=$cc
done < <(printf '%s' "$conn_in" | mark_superseded)

if [ "$mode" = sessions ]; then
    me=$(self_session)
    while IFS='|' read -r _e pid pp kd fl _st; do
        [ -n "${pid:-}" ] || continue
        [ -z "${IS_LAUNCHER[$pid]:-}" ] || kd=launcher
        # A server under a launcher belongs to the client above the launcher.
        if [ "${CONN[$pid]:-}" = launched ] || [ "${CONN[$pid]:-}" = launched-other ]; then
            pp=${PPID_OF[$pp]}
        fi
        printf '%s|%s|%s|%s|%s|%s|%s\n' "$pid" "$pp" "$kd" "$fl" "${CONN[$pid]:-?}" \
            "$(readlink "/proc/$pp/cwd" 2>/dev/null || echo '?')" \
            "$([ -n "$me" ] && [ "$pp" = "$me" ] && echo self || echo -)"
    done <<< "$rows" | sessions_report
    exit 0
fi

while IFS='|' read -r e pid pp kd fl st; do
    [ -n "${pid:-}" ] || continue
    [ -z "${IS_LAUNCHER[$pid]:-}" ] || kd=launcher
    printf '%s|%s|%s|%s|%s|%s|%s\n' "$e" "$pid" "$pp" "$kd" "$fl" "${CONN[$pid]:-?}" "$st"
done < <(printf '%s' "$rows" | sort -n -t'|' -k1) | table_report
exit 0
