#!/usr/bin/env bash
#
# Discrimination suite for `scripts/stale-servers.sh`'s server/mux partition and its
# split remedy.
#
# WHY THIS EXISTS
# ---------------
# The probe selects with `pgrep -x codescout`, which matches on the process NAME — and an
# LSP mux runs the same binary as an MCP server. Until 2026-09-14 it counted them together
# and printed one `total=` under a header that said "servers", closing with a remedy
# ("Reconnect those sessions (/mcp)") that a mux row cannot obey: a mux has no session, and
# exits by itself once idle past its --idle-timeout, where a server never recycles.
# docs/issues/archive/2026-09-14-the-stale-server-probe-counts-lsp-muxes-under-a-name-that-excludes-them.md
#
# WHY IT IS DRIVEN THROUGH FLAGS AND NOT THROUGH LIVE PROCESSES.
# A mux exists only while a language server is warm — within --idle-timeout (300s Kotlin,
# 180s Rust) of an LSP call. That is precisely why the defect was invisible on most runs:
# with no warm mux the old script's output was accidentally correct. A suite that waited
# for a live mux would inherit that same intermittency and would pass, silently, in CI
# where no mux ever exists. `--classify` and `--remedy` exist so the real classifier and
# the real remedy text are reachable with neither population present.
#
# THEY DRIVE PRODUCTION, NOT A COPY. `--classify` calls `kind_of_cmdline` and `--remedy`
# calls `remedy` — the same two functions the live loop calls. A second implementation
# living in this file would be indistinguishable from coverage right up until the shipped
# one broke (CLAUDE.md § Testing Discipline: mutate the PRODUCTION path).
#
# THE CASE THAT MATTERS IS `mux`. A stub that answered "server" unconditionally would pass
# every server case below and reproduce the exact defect this suite was written for, so the
# server cases are not the guard — they are the control that makes the mux ones mean
# something.
#
# Usage:
#   tests/stale-servers.sh          # non-zero exit on any failure
#
# Needs bash, coreutils and python3 (to make a session's socket). The last section spawns its own
# processes, under $TMPDIR, and ends only those. Never writes to this checkout, which matters
# because several sessions share it.

set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SRC="$ROOT/scripts/stale-servers.sh"
PASS=0
FAIL=0

ok()   { echo "  PASS  $1"; PASS=$((PASS + 1)); }
bad()  { echo "  FAIL  $1"; echo "          want=[$2] got=[$3]"; FAIL=$((FAIL + 1)); }
eq()   { [ "$2" = "$3" ] && ok "$1" || bad "$1" "$2" "$3"; }

classify() { printf '%s\n' "$1" | bash "$SRC" --classify; }
has()      { case "$2" in *"$1"*) echo yes ;; *) echo no ;; esac; }

# Shaped from /proc on 2026-09-14 05:45:48, with the --env pairs trimmed and the account
# name neutralised to `dev` — `no_tracked_script_hardcodes_a_personal_home_path`
# (tests/committed_paths.rs) refuses a machine-specific home in a tracked script, and it is
# right to: the home directory is not what either fixture is about. The load-bearing detail
# is the literal " mux --socket " run of characters: that substring, and not the word "mux"
# and not the path, is what the partition keys on. Shorten it and the suite still passes
# while testing nothing.
MUX_CMD='/home/dev/work/claude/codescout/target/release/codescout mux --socket /run/user/1000/codescout-kotlin-mux-7e868829c00fa9b2.sock --lock /run/user/1000/codescout-kotlin-mux-7e868829c00fa9b2.lock --cwd /home/dev/work/claude/codescout --idle-timeout 300 -- kotlin-lsp --stdio'
SRV_CMD='/home/dev/.cargo/bin/codescout start --debug '

echo "== the partition =="
eq "a server cmdline classifies as server"      "server" "$(classify "$SRV_CMD")"
eq "a mux cmdline classifies as mux"            "mux"    "$(classify "$MUX_CMD")"

# The equals form of the flag. `mux --socket=/path` still contains the substring, so this
# passes today for a reason worth pinning: a partition rewritten to split on whitespace
# fields and compare `$3` to "--socket" would break here and nowhere else above.
eq "the --socket=VALUE form is still a mux"     "mux" \
   "$(classify '/x/codescout mux --socket=/run/user/1000/y.sock --idle-timeout 180')"

# MUTANT-KILLER for a classifier narrowed to `*mux*`. A server binary living under a path
# containing "tmux" is a server; only the subcommand makes a mux. Delete the " --socket"
# from the production `case` pattern and this is the case that reds.
eq "a server under a path containing 'mux' is a server" "server" \
   "$(classify '/opt/tmux-tools/codescout start --debug')"

# MUTANT-KILLER for a classifier keyed on the repo path rather than the subcommand. The
# observed mux happens to run out of this checkout; that is an accident of where the binary
# lives, not a property of muxes.
eq "a mux outside this checkout is still a mux" "mux" \
   "$(classify '/usr/local/bin/codescout mux --socket /tmp/z.sock --idle-timeout 180')"

# Reads EVERY line, not just the first — kills a `--classify` that resolves one input and
# exits, which would leave the live loop's per-process call the only untested path.
eq "three cmdlines in, three verdicts out, in order" "server mux server" \
   "$(printf '%s\n%s\n%s\n' "$SRV_CMD" "$MUX_CMD" "$SRV_CMD" | bash "$SRC" --classify | tr '\n' ' ' | sed 's/ $//')"

echo
echo "== the remedy is split by addressee =="
# CLAUDE.md § Testing Discipline: a suite tests a guard's PREDICATE and never its REMEDY
# TEXT, so that half is untested by construction. These do not check the remedy is CORRECT
# — only that each branch reaches exactly the population that can act on it. That is the
# regression that actually happened: one sentence addressed to both.
SERVERS_ONLY="$(bash "$SRC" --remedy 3 0)"
MUXES_ONLY="$(bash "$SRC" --remedy 0 2)"
BOTH="$(bash "$SRC" --remedy 2 2)"

eq "stale servers are told to reconnect"        "yes" "$(has '/mcp' "$SERVERS_ONLY")"
eq "and are NOT told about an idle-timeout"     "no"  "$(has 'idle past' "$SERVERS_ONLY")"
eq "stale muxes are told to do nothing"         "yes" "$(has 'no action' "$MUXES_ONLY")"
eq "and are told what makes that safe"          "yes" "$(has 'idle past' "$MUXES_ONLY")"
# The one that matters: a mux row must never receive an instruction it cannot perform.
eq "and are NOT sent to /mcp"                   "no"  "$(has '/mcp' "$MUXES_ONLY")"
eq "both populations stale names both branches" "yes" \
   "$([ "$(has '/mcp' "$BOTH")" = yes ] && [ "$(has 'no action' "$BOTH")" = yes ] && echo yes || echo no)"
eq "neither stale says nothing at all"          "" "$(bash "$SRC" --remedy 0 0)"

echo
echo "== the second axis: CONN =="
# docs/issues/archive/2026-09-25-mcp-reconnect-can-leave-the-replaced-server-connected.md. A /mcp
# can leave the replaced server alive with its stdin open and nobody sending requests.
# STATUS is about the binary, so on a live binary it said `current`. Driven through
# `--conn`, which calls the same mark_superseded the live loop does. Input lines are
# `pid|ppid|start|kind|parent`, with start in clock ticks.
conn() { printf '%s\n' "$@" | bash "$SRC" --conn | tr '\n' ' ' | sed 's/ $//'; }

eq "under one session, the older server is SUPERSEDED and the newer live" \
   "10|SUPERSEDED 11|live" \
   "$(conn '10|500|100|server|session' '11|500|200|server|session')"
# Kills a rule that marks by input position ("all but the last row") rather than by start.
eq "and input order does not change which one" "11|live 10|SUPERSEDED" \
   "$(conn '11|500|200|server|session' '10|500|100|server|session')"
# The starts differ in DIGIT COUNT on purpose: the text "1000" sorts before "999", so a
# comparison that went lexical would call the newer one superseded. Give both starts the
# same number of digits and this case stops discriminating that, while still passing.
eq "starts compare as numbers, so 1000 is newer than 999" "20|SUPERSEDED 21|live" \
   "$(conn '20|600|999|server|session' '21|600|1000|server|session')"
eq "a lone server under a session is live"     "30|live" "$(conn '30|700|100|server|session')"
# The rule is not applied where it was never shown to hold. A codex process has been seen
# running four servers at once, and nothing here says it uses only one.
eq "under a non-session parent, no server is judged" "40|- 41|-" \
   "$(conn '40|800|100|server|other' '41|800|200|server|other')"
# A mux started later must not supersede the server beside it. Muxes are children of
# servers in practice; sharing the ppid here isolates the kind filter from the parentage.
eq "a newer mux never supersedes a server"     "50|live 51|-" \
   "$(conn '50|900|100|server|session' '51|900|900|mux|session')"
eq "a server whose parent is gone is NO-PARENT" "60|NO-PARENT" "$(conn '60|999999|100|server|gone')"
eq "two sessions' servers never compete"       "70|live 71|live" \
   "$(conn '70|1001|100|server|session' '71|1002|900|server|session')"

# The remedy for a superseded server is its OWN branch. The SERVERS one sends its session
# to /mcp, which is the act that produced it.
SUPERSEDED_ONLY="$(bash "$SRC" --remedy 0 0 2)"
eq "superseded servers get their own remedy"   "yes" "$(has 'SUPERSEDED:' "$SUPERSEDED_ONLY")"
eq "which says /mcp does not reap them"        "yes" "$(has '/mcp does not reap' "$SUPERSEDED_ONLY")"
eq "and names who decides"                     "yes" "$(has "operator's" "$SUPERSEDED_ONLY")"
eq "and does NOT tell them to reconnect"       "no"  "$(has 'Reconnect those sessions' "$SUPERSEDED_ONLY")"

echo
echo "== the per-session fleet report (--sessions, run by rb.sh) =="
# docs/boxes/quality/bugs/2026-12-01-a-rebuild-reaches-the-rebuilding-session-only-every-other.md.
# Driven through `--sessions-report`, the same sessions_report the live `--sessions` pipes
# into. Lines are `pid|ppid|kind|flag|conn|cwd|self`, with CONN already computed.
fleet() { printf '%s\n' "$@" | bash "$SRC" --sessions-report; }

F2="$(fleet '10|500|server|STALE|live|/w/a|-' '11|501|server|STALE|live|/w/b|self')"
eq "two sessions on the replaced binary are counted" "yes" "$(has 'FLEET: 2 Claude Code session(s)' "$F2")"
eq "each is listed by its socket"               "yes" \
   "$([ "$(has 'cc-socks/500.sock' "$F2")" = yes ] && [ "$(has 'cc-socks/501.sock' "$F2")" = yes ] && echo yes || echo no)"
eq "the caller's own row is marked"             "yes" "$(has '501.sock  launched in /w/b   <-- you' "$F2")"
# Only the self row carries the marker. Checked on the OTHER row, since a marker printed on
# every row still satisfies the assertion above.
eq "and no other row is"                        "no"  "$(has '/w/a   <-- you' "$F2")"
# The remedy reaches a party who can act, by shape: /mcp, typed by an operator.
eq "names /mcp and who can type it"             "yes" \
   "$([ "$(has '/mcp' "$F2")" = yes ] && [ "$(has 'operator' "$F2")" = yes ] && echo yes || echo no)"

# A session whose LIVE server is current is not listed, whatever else sits under it. Its
# superseded sibling is counted apart, because /mcp would not reap it anyway.
F3="$(fleet '20|600|server|current|live|/w/c|-' '21|600|server|STALE|SUPERSEDED|/w/c|-')"
eq "a current live server lists nothing"        "yes" "$(has 'FLEET: no Claude Code session' "$F3")"
eq "and its superseded sibling is counted apart" "yes" "$(has '1 superseded server(s)' "$F3")"

# Stale servers beyond /mcp's reach are counted, never listed as sessions to reconnect.
F4="$(fleet '30|700|server|STALE|-|/w/d|-' '31|701|server|STALE|NO-PARENT|/w/e|-' '32|800|mux|STALE|-|/w/f|-')"
eq "a non-Claude parent's stale server is counted" "yes" "$(has '1 stale server(s) under a non-Claude parent' "$F4")"
eq "a parentless server is counted"             "yes" "$(has '1 server(s) have no parent process left' "$F4")"
eq "and neither is listed as a session"         "yes" "$(has 'FLEET: no Claude Code session' "$F4")"
# A STALE mux is not a server, so it is neither listed nor counted as beyond /mcp.
eq "a stale mux is not counted as a server"     "no"  "$(has '2 stale server(s)' "$F4")"

# mark_superseded calls BOTH servers live when they tie on start ticks, so one session can
# arrive twice. It is still one session to reconnect.
eq "a session with two live stale servers is listed once" "yes" \
   "$(has 'FLEET: 1 Claude Code session(s)' "$(fleet '40|900|server|STALE|live|/w/g|-' '41|900|server|STALE|live|/w/g|-')")"

eq "the live mode prints a FLEET line on any machine" "yes" "$(has 'FLEET:' "$(bash "$SRC" --sessions)")"

echo
echo "== the third kind: a launcher and the servers under it =="
# docs/superpowers/specs/2026-12-25-server-swaps-itself-design.md: `codescout start` is a small
# launcher that runs the server as its child, with `--launched-by`, and swaps it at a release.
# Lines are `pid|ppid|start|kind|parent`; kind `launched` is a server with `--launched-by`.
eq "a --launched-by cmdline is still a server"  "server" \
   "$(classify '/home/dev/.cargo/bin/codescout start --launched-by 500 --debug')"
eq "the parent of a launched server is the launcher, and the server is the one talked to" \
   "80|launcher 81|launched" \
   "$(conn '80|500|100|server|session' '81|80|110|launched|other')"
# For a while after a swap the old server is still a child of its launcher. It ends by itself.
eq "the older server under a launcher is kept, not superseded" \
   "80|launcher 81|kept 82|launched" \
   "$(conn '80|500|100|server|session' '81|80|110|launched|other' '82|80|900|launched|other')"
eq "under a non-Claude parent a launcher's served server is launched-other" \
   "80|launcher 81|kept 82|launched-other" \
   "$(conn '80|500|100|server|other' '81|80|110|launched|other' '82|80|900|launched|other')"
eq "a mux under a server makes no launcher"     "83|live 84|-" \
   "$(conn '83|500|100|server|session' '84|83|110|mux|other')"
eq "a server with no --launched-by child is no launcher" "85|live" \
   "$(conn '85|500|100|server|session')"
# A /mcp starts a second launcher beside the first. The first is replaced, like a server.
eq "an older launcher of the session is SUPERSEDED, the newer one is not" \
   "90|SUPERSEDED 91|kept 92|launcher 93|launched" \
   "$(conn '90|500|100|server|session' '91|90|110|launched|other' '92|500|300|server|session' '93|92|310|launched|other')"
eq "and a plain server beside a newer launcher is SUPERSEDED" \
   "94|SUPERSEDED 95|launcher 96|launched" \
   "$(conn '94|500|100|server|session' '95|500|300|server|session' '96|95|310|launched|other')"
eq "a launched server whose launcher is gone is NO-PARENT" "97|NO-PARENT" \
   "$(conn '97|999999|100|launched|gone')"
eq "a served server under an orphaned launcher is NO-PARENT" \
   "98|NO-PARENT 99|NO-PARENT" \
   "$(conn '98|999999|100|server|gone' '99|98|110|launched|other')"

# A new server that has not taken over waits with no time limit, and the older one answers. A
# launcher ends its old server 60 s after a change, so beside an older one a newest server of
# more than 90 s has not taken over. The sixth field is the age in seconds.
eq "an older server beside a newest one of 91 s is the one talked to" \
   "80|launcher 81|waiting 82|launched" \
   "$(conn '80|500|100|server|session|900' '81|80|200|launched|other|91' '82|80|110|launched|other|800')"
eq "at 90 s the newest one is still the one talked to" \
   "80|launcher 81|launched 82|kept" \
   "$(conn '80|500|100|server|session|900' '81|80|200|launched|other|90' '82|80|110|launched|other|800')"
eq "an old server with no older one beside it is the one talked to" "80|launcher 81|launched" \
   "$(conn '80|500|100|server|session|9000' '81|80|200|launched|other|8000')"
eq "of two older ones the newer is talked to" "80|launcher 83|kept 81|waiting 82|launched" \
   "$(conn '80|500|50|server|session|900' '83|80|100|launched|other|800' '81|80|300|launched|other|91' '82|80|200|launched|other|500')"
eq "under a non-Claude parent the newest one still waits while the older is launched-other" \
   "80|launcher 81|waiting 82|launched-other" \
   "$(conn '80|500|100|server|other|900' '81|80|200|launched|other|91' '82|80|110|launched|other|800')"

BY_ITSELF="$(bash "$SRC" --remedy 0 0 0 2)"
eq "stale servers under a launcher take the release by itself" "yes" "$(has 'takes the release by itself' "$BY_ITSELF")"
eq "and are not sent to reconnect"              "no"  "$(has 'Reconnect those sessions' "$BY_ITSELF")"
eq "they are told when it does not come"        "yes" "$(has 'shows blocked_by; if it stays, type /mcp' "$BY_ITSELF")"
eq "and the plain branch does not claim it"     "no"  "$(has 'takes the release by itself' "$SERVERS_ONLY")"

F5="$(fleet '50|500|server|STALE|launched|/w/a|-' '51|501|server|STALE|live|/w/b|-' '52|502|server|current|launched|/w/c|-')"
eq "only the session without a launcher is told to type /mcp" "yes" \
   "$(has 'FLEET: 1 Claude Code session(s) still talk' "$F5")"
eq "the other stale one takes the release by itself" "yes" \
   "$(has 'FLEET: 1 Claude Code session(s) on a replaced binary, each takes the release by itself' "$F5")"
eq "and the line says on what condition" "yes" \
   "$(has 'once the build is marked (scripts/rb.sh marks it; after another build: scripts/rb.sh --mark)' "$F5")"
eq "and what to do when it does not come" "yes" \
   "$(has 'shows blocked_by; if it stays, type /mcp' "$F5")"
eq "and is listed under that line, not under /mcp" "cc-socks/501.sock cc-socks/500.sock" \
   "$(printf '%s\n' "$F5" | grep -o 'cc-socks/50[0-9].sock' | tr '\n' ' ' | sed 's/ $//')"
eq "a current server under a launcher is not listed" "no" "$(has '502.sock' "$F5")"
F6="$(fleet '53|503|server|STALE|launched|/w/d|self' '54|503|server|STALE|kept|/w/d|self')"
eq "with only launchers nobody is told to type /mcp" "no" "$(has '/mcp in each' "$F6")"
eq "nor is the fleet said to be without stale servers" "no" "$(has 'FLEET: no Claude Code session' "$F6")"
eq "the caller's own row is marked there too"  "yes" "$(has '503.sock  launched in /w/d   <-- you' "$F6")"
eq "a kept old server alone lists nothing and counts nowhere" \
   "FLEET: no Claude Code session talks to a server on a replaced binary." \
   "$(fleet '55|504|server|STALE|kept|/w/e|-')"
F7="$(fleet '60|700|server|STALE|launched-other|/w/f|-' '61|701|server|STALE|-|/w/g|-')"
eq "a non-Claude launched server is reported distinctly from one without a launcher" "yes" \
   "$(has '1 stale server(s) under a non-Claude launcher (Antigravity and Codex take the release by themselves once on a launcher with this change).' "$F7")"
eq "and the non-launched non-Claude server stays beyond /mcp" "yes" \
   "$(has '1 stale server(s) under a non-Claude parent without a launcher are beyond /mcp.' "$F7")"
eq "and neither is listed as a Claude Code session" "yes" \
   "$(has 'FLEET: no Claude Code session' "$F7")"

echo
echo "== the table: what is counted, and who is told what =="
# Driven through `--table-report`, the same table_report the live table pipes into. Lines are
# `age|pid|ppid|kind|flag|conn|started`, with KIND and CONN already computed.
table()   { printf '%s\n' "$@" | bash "$SRC" --table-report; }
summary() { printf '%s\n' "$1" | grep -E '^(servers|muxes|launchers)=' | tr -s ' ' | tr '\n' ';'; }

T1="$(table '100|80|500|launcher|STALE|launcher|x' '90|81|80|server|STALE|launched|x' '95|82|80|server|STALE|kept|x')"
eq "a stale launcher, its stale server and a kept old one are counted apart" \
   "servers=1 stale=1 current=0 superseded=0;muxes=0 stale=0 current=0;launchers=1 stale=1 current=0 old_servers_kept=1;" \
   "$(summary "$T1")"
eq "they are told that the release comes by itself" "yes" "$(has 'LAUNCHERS:' "$T1")"
eq "and nobody is told to reconnect"            "no"  "$(has 'Reconnect those sessions' "$T1")"
eq "nor that a server is superseded"            "no"  "$(has 'SUPERSEDED:' "$T1")"

T2="$(table '100|10|500|server|STALE|live|x' '90|11|501|server|current|live|x' '80|12|11|mux|STALE|-|x')"
eq "a plain stale server is counted"            \
   "servers=2 stale=1 current=1 superseded=0;muxes=1 stale=1 current=0;launchers=0 stale=0 current=0 old_servers_kept=0;" \
   "$(summary "$T2")"
eq "and its session is told to reconnect"       "yes" "$(has 'Reconnect those sessions' "$T2")"
eq "with no word of a launcher"                 "no"  "$(has 'LAUNCHERS:' "$T2")"

T3="$(table '100|80|500|launcher|current|launcher|x' '99|81|80|server|STALE|waiting|x' '200|82|80|server|current|launched|x')"
eq "a server that waits for the change is counted as a server" \
   "servers=2 stale=1 current=1 superseded=0;muxes=0 stale=0 current=0;launchers=1 stale=0 current=1 old_servers_kept=0;" \
   "$(summary "$T3")"
eq "and needs no action"                        "no no" "$(has 'SERVERS:' "$T3") $(has 'LAUNCHERS:' "$T3")"

T4="$(table '100|80|500|launcher|STALE|launcher|x' '90|81|80|server|STALE|launched-other|x')"
eq "a stale server under a non-Claude launcher counts as a server and launcher" \
   "servers=1 stale=1 current=0 superseded=0;muxes=0 stale=0 current=0;launchers=1 stale=1 current=0 old_servers_kept=0;" \
   "$(summary "$T4")"
eq "and gets the LAUNCHERS remedy, not SERVERS" "yes no" "$(has 'LAUNCHERS:' "$T4") $(has 'SERVERS:' "$T4")"
eq "and carries the non-Claude launcher note" "yes" \
   "$(has 'under a non-Claude launcher (Antigravity/Codex take the release by themselves once on a current launcher)' "$T4")"

T5="$(table '100|97|999999|server|STALE|NO-PARENT|x')"
eq "a stale parentless server is counted as a server" \
   "servers=1 stale=1 current=0 superseded=0;muxes=0 stale=0 current=0;launchers=0 stale=0 current=0 old_servers_kept=0;" \
   "$(summary "$T5")"
eq "and is NOT told to reconnect via /mcp" "no no" "$(has 'SERVERS:' "$T5") $(has 'Reconnect those sessions' "$T5")"

echo
echo "== the live loop, over a session with a launcher =="
# Real processes: a stand-in session (a subshell with a socket in a temp folder), its launcher (a
# copy of bash named codescout) and two servers under it, the older one kept from a swap. The
# copies are then removed, so all three run a replaced binary.
T="$(mktemp -d)"
cleanup() {
    for _f in launcher old new; do [ -s "$T/$_f" ] && kill -KILL "$(cat "$T/$_f")" 2>/dev/null; done
    [ -n "${SESSION:-}" ] && kill -KILL "$SESSION" 2>/dev/null
    rm -rf "$T"
}
trap cleanup EXIT
mkfifo "$T/hold"
mkdir "$T/l" "$T/s" "$T/socks"
cp "$(command -v bash)" "$T/l/codescout"
cp "$(command -v bash)" "$T/s/codescout"
printf 'read -t 300 <>"%s"\n' "$T/hold" > "$T/server.sh"
# The flag comes from the environment, so that the launcher's own command line does not hold it.
cat > "$T/launcher.sh" <<EOF
"$T/s/codescout" "$T/server.sh" "\$FLAG" "\$\$" & echo \$! > "$T/old"
sleep 0.05
"$T/s/codescout" "$T/server.sh" "\$FLAG" "\$\$" & echo \$! > "$T/new"
wait
EOF
( FLAG=--launched-by "$T/l/codescout" "$T/launcher.sh" start & echo $! > "$T/launcher"; wait ) >/dev/null 2>&1 &
SESSION=$!
for _ in $(seq 1 500); do
    [ -s "$T/new" ] && [[ "$(tr '\0' ' ' < "/proc/$(cat "$T/new")/cmdline" 2>/dev/null)" == *launched-by* ]] && break
    sleep 0.01
done
(cd "$T/socks" && python3 -I -c 'import socket, sys; socket.socket(socket.AF_UNIX).bind(sys.argv[1])' "$SESSION.sock")
rm "$T/l/codescout" "$T/s/codescout"
LAUNCHER=$(cat "$T/launcher"); OLD=$(cat "$T/old"); NEW=$(cat "$T/new")

TABLE="$(CODESCOUT_CC_SOCKS_DIR="$T/socks" bash "$SRC")"
# row PID: that process's row as `KIND STATUS CONN`, and what follows the start time.
row()  { printf '%s\n' "$TABLE" | awk -v p="$1" '$2 == p { print $4, $5, $6 }'; }
note() { printf '%s\n' "$TABLE" | awk -v p="$1" '$2 == p' | sed -n 's/^.*  <- //p'; }
eq "the launcher is its own kind"               "launcher STALE launcher" "$(row "$LAUNCHER")"
eq "and needs no action"                        "launcher, no action"     "$(note "$LAUNCHER")"
eq "its newest server is the one talked to"     "server STALE launched"   "$(row "$NEW")"
eq "and takes the release by itself"            "takes the release by itself" "$(note "$NEW")"
eq "the older one is not stale, superseded or to be killed" "server - kept" "$(row "$OLD")"
eq "and needs no action either"                 "old server, no action"   "$(note "$OLD")"

# The same processes, with the limit set below their age: the live loop passes each age on.
sleep 2
TABLE="$(CODESCOUT_CC_SOCKS_DIR="$T/socks" CODESCOUT_LAUNCHER_CHANGE_SECS=0 bash "$SRC")"
eq "past the limit the older server is the one talked to" "server STALE launched" "$(row "$OLD")"
eq "and the newer one waits"                    "server STALE waiting" "$(row "$NEW")"
eq "and needs no action"                        "waits for the change, no action" "$(note "$NEW")"

SESSIONS="$(CODESCOUT_CC_SOCKS_DIR="$T/socks" bash "$SRC" --sessions)"
eq "the fleet names the session, not the launcher, as taking it" "yes" \
   "$([ "$(has 'takes the release by itself' "$SESSIONS")" = yes ] && [ "$(has "$T/socks/$SESSION.sock" "$SESSIONS")" = yes ] && echo yes || echo no)"
eq "and tells no operator to type /mcp"         "no" "$(has '/mcp in each' "$SESSIONS")"

echo
echo "== the summary names its population =="
# Population-independent: on a runner with no codescout process at all the rows are empty
# and both counters print zero, so these hold in CI and on a loaded workstation alike.
LIVE="$(bash "$SRC")"
eq "the table carries a KIND column"            "yes" "$(has 'KIND' "$LIVE")"
eq "and a CONN column"                          "yes" "$(has 'CONN' "$LIVE")"
eq "superseded servers are counted"             "yes" "$(has 'superseded=' "$LIVE")"
eq "servers are counted under their own name"   "yes" "$(has 'servers=' "$LIVE")"
eq "muxes are counted under theirs"             "yes" "$(has 'muxes=' "$LIVE")"
# ABSENCE ASSERTION, monotone under removal — deleting the whole summary satisfies it. The
# two presence cases immediately above are its pair: together they say the counts exist AND
# that no combined one does. Neither is worth anything without the other.
eq "and no combined total is printed"           "no"  "$(has 'total=' "$LIVE")"
eq "it reports and never gates"                 "0"   "$(bash "$SRC" >/dev/null 2>&1; echo $?)"

echo
echo "== called through a link from another folder =="
mkdir "$T/elsewhere"
ln -s "$SRC" "$T/elsewhere/stale-servers"
eq "the script finds the file that it sources" "server" \
   "$(printf '%s\n' "$SRV_CMD" | bash "$T/elsewhere/stale-servers" --classify 2>&1)"

echo
echo "passed=$PASS failed=$FAIL"
[ "$FAIL" = "0" ]
