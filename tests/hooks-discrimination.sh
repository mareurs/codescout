#!/usr/bin/env bash
#
# Discrimination matrix for the shared-checkout git hooks.
#
# WHY THIS EXISTS
# ---------------
# `scripts/pre-commit-foreign-index.sh` and `scripts/post-index-change-stage-log.sh`
# guard against one session's commit capturing another's staged work. The guard failed
# in production within two hours of being installed
# (docs/issues/archive/2026-09-01-foreign-index-guard-passed-a-peers-staged-deletion.md),
# and nothing in the repo would have caught a recurrence: there is no shellcheck, no CI
# step for `scripts/`, and the sibling hook `pre-commit-unreviewed-content.sh` has no
# test at all. Its precedent was a hand-run matrix pasted into a commit message, which
# is evidence about one instant and cannot fail a later build.
#
# Every case below is a DISCRIMINATION: each asserts the hook is silent where it must be
# silent AND loud where it must be loud. A suite checking only the loud direction passes
# against a hook that refuses everything; one checking only silence passes against a hook
# that was deleted.
#
# Usage:
#   tests/hooks-discrimination.sh          # all suites; non-zero exit on any failure
#
# Runs entirely inside throwaway repos under $TMPDIR. It never touches this checkout,
# which matters because several sessions share it and a stray `git reset` here would
# destroy their uncommitted work.

set -uo pipefail

# Each case declares its own harness; never inherit an enclosing Codex/explicit context.
unset CODEX_SESSION_ID CODEX_THREAD_ID CODESCOUT_CONTEXT_FILE ANTIGRAVITY_CONVERSATION_ID ANTIGRAVITY_SOURCE_METADATA

SRC="$(cd "$(dirname "$0")/../scripts" && pwd)"
REAL_REPO="$(cd "$(dirname "$0")/.." && pwd)"
PASS=0
FAIL=0

ok() { echo "  PASS  $1"; PASS=$((PASS + 1)); }
no() {
    echo "  FAIL  $1"
    [ -n "${2:-}" ] && echo "        $2"
    FAIL=$((FAIL + 1))
}
eq() { [ "$2" = "$3" ] && ok "$1" || no "$1" "want '$3' got '$2'"; }
# `[[ == *needle* ]]`, NOT `printf | grep -qF`. Under `pipefail` that pipe is racy: bash's
# printf writes a 4.5 KB refusal in two chunks (4096 + rest, measured with strace), `grep -q`
# can find the needle in the first and exit, and the second write then dies of SIGPIPE (141).
# `has` then failed with the text present (2 of 6 runs under load, 2026-11-01), and `hasnt`
# PASSED with it present, which nothing would ever report.
# docs/issues/archive/2026-11-01-hooks-discrimination-narrowing-remedy-case-fails-when-two-suite-runs-overlap.md
has() { [[ "$2" == *"$3"* ]] && ok "$1" || no "$1" "missing: $3"; }
hasnt() { [[ "$2" == *"$3"* ]] && no "$1" "must NOT contain: $3" || ok "$1"; }

# Assert the stage log is THERE, before a case that reads it after deliberately removing
# it. Nothing here recreates that file directly: `post-index-change` fires on index
# WRITES, and `git status` rewrites the index only when it has stat information to
# refresh -- so the recreation is a side effect of an event no case can observe or force.
# When it does not fire, every downstream read is about an absent file, and the failures
# describe the SYMPTOM instead of the unmet PRECONDITION.
#
# Measured 2026-09-18: 4 failures in 45 clean runs (~9%), always the same three cases and
# always together, because they are ONE absent file observed at three points. Read at face
# value they said "your change broke three stage-log cases", which was false, and the
# natural next action was to go debug a working change
# (docs/issues/archive/2026-09-16-three-hooks-discrimination-cases-failed-once-and-did-not-reproduce.md).
#
# This does NOT make the suite deterministic -- the hook still fires or does not. It makes
# the first failure name the reason. It deliberately does not SKIP the cases below: a skip
# shrinks the reported case count on exactly the runs where something went wrong, which is
# a capped result presented as complete.
log_recreated() {
    [ -f .git/session-stage-log ] && ok "$1" || no "$1" \
        "post-index-change did not fire on the preceding git command, so .git/session-stage-log was never recreated. The cases below read an absent file; their failures are downstream of this one, not independent."
}

# REFUSE TO RUN ANYWHERE BUT A THROWAWAY. Defence in depth, and not theoretical.
#
# This suite runs `git add -A` and `git commit`. On 2026-09-01 its first version defined
# `new_repo() { cd "$(mktemp -d)"; ...; }` and called it as `T="$(new_repo)"` — command
# substitution runs a SUBSHELL, so the `cd` never reached the parent and every one of
# those commands executed against the real shared checkout. A junk commit landed on
# `experiments`, and a `git reset --hard` in the same suite ran in a tree four other
# sessions were working in.
#
# The `cd` bug is fixed below. This check exists because fixing a bug is not the same as
# making its class impossible: any future edit that reintroduces a subshell gets a
# refusal instead of a live repo. `git reset --hard` is also gone from the suite outright
# — a plain `git reset` empties the index without touching the working tree, which is all
# any case here ever needed, so the destructive form has no reason to appear in a test.
assert_throwaway() {
    _at="$(pwd -P)"
    case "$_at" in
        "$REAL_REPO" | "$REAL_REPO"/*)
            echo "REFUSING: this suite is running inside the real checkout:" >&2
            echo "    $_at" >&2
            echo "It runs destructive git commands and must only run in a throwaway." >&2
            exit 1
            ;;
    esac
    [ -d "$_at/.git" ] || {
        echo "REFUSING: no .git at $_at — not running git commands here." >&2
        exit 1
    }
}

# Sets $T and cds into it. Call as `new_repo`, NEVER as `T="$(new_repo)"` — that is the
# subshell that caused the incident described above.
new_repo() {
    T="$(mktemp -d)"
    cd "$T" || exit 1
    git init -q .
    assert_throwaway
    git config user.email t@t
    git config user.name t
    mkdir -p .git/hooks
    cat > .git/hooks/post-index-change <<SHIM
#!/usr/bin/env bash
exec "$SRC/post-index-change-stage-log.sh" "\$@"
SHIM
    chmod +x .git/hooks/post-index-change
}

# The guard as a bare (index) commit sees it. GIT_INDEX_FILE must be UNSET rather than
# empty: an empty value makes git read a nonexistent index and report every dst blob as
# zeros, so nothing matches the log and the guard reads everything as ours — silence for
# entirely the wrong reason.
guard() {
    env -u GIT_INDEX_FILE CLAUDE_CODE_SESSION_ID="$1" \
        bash "$SRC/pre-commit-foreign-index.sh" 2>&1
    echo "EXIT=$?"
}
# An ABSENT log must not read like a log with no matching row. Both answered '' until
# 2026-09-18: `awk` fatalled to stderr while the function returned the same empty string a
# legitimate "no row for this path" produces, so the assertion could not tell them apart
# and reported `want '-' got ''`. The sentinel makes the two distinguishable AT THE
# ASSERTION, which is the only place a reader looks.
owner_of() {
    [ -f .git/session-stage-log ] || { printf 'NO-LOG'; return; }
    awk -F'\t' -v p="$1" '$3 == p { print $1; exit }' .git/session-stage-log
}

# Same absent-vs-empty guard as `owner_of`, for the same reason. § 7's cases reach this
# after a `git add`, which writes the index unconditionally, so the non-firing path that
# hit § 2b is not known to reach here: this guards the SHAPE, and is not evidence of a
# second observed failure.
route_of() {
    [ -f .git/session-stage-log ] || { printf 'NO-LOG'; return; }
    awk -F'\t' -v p="$1" '$3 == p { print $4; exit }' .git/session-stage-log
}
# The ABBREVIATED blob `git diff --raw` emits. A full 40-char sha never matches the log,
# so a legacy-row fixture built from `git hash-object` is silently re-derived rather than
# carried over — a case that passes while testing nothing. Cost this suite's author one
# wrong green.
blob_of() {
    git diff --cached --raw |
        awk -F'\t' -v p="$1" '$2 == p { split($1, x, " "); print x[4]; exit }'
}
# A usage.db with only the columns post-index-change-stage-log.sh's `foreign_writer` reads.
# The recorder takes the path from CODESCOUT_USAGE_DB, so no case here touches the real one.
mkdb() {
    rm -f "$1"
    sqlite3 "$1" "CREATE TABLE tool_calls (id INTEGER PRIMARY KEY AUTOINCREMENT, tool_name TEXT, called_at TEXT, outcome TEXT, cc_session_id TEXT, input_json TEXT, project_root TEXT);"
}
# The same table as an OLDER build wrote it, before `project_root` existed. `open_db` migrates the column
# in when a codescout opens the file, so a database nothing has opened since is real. Cases that name this
# are about the lookup surviving its absence; every other case runs against the current shape, where
# `wrote` leaves `project_root` NULL (a row from before the column was filled).
mkdb_old() {
    rm -f "$1"
    sqlite3 "$1" "CREATE TABLE tool_calls (id INTEGER PRIMARY KEY AUTOINCREMENT, tool_name TEXT, called_at TEXT, outcome TEXT, cc_session_id TEXT, input_json TEXT);"
}
# in_tree <db> <root>: the newest row was made by a call whose active project was <root>.
in_tree() {
    sqlite3 "$1" "UPDATE tool_calls SET project_root = '${2//\'/\'\'}' WHERE id = (SELECT max(id) FROM tool_calls);"
}
# wrote <db> <sid> <tool> <input_json> [outcome] [called_at]. `called_at` defaults to now,
# in the `YYYY-MM-DD HH:MM:SS.mmm` form the real table uses. No single quote may appear in
# the arguments.
wrote() {
    sqlite3 "$1" "INSERT INTO tool_calls(tool_name, called_at, outcome, cc_session_id, input_json) VALUES ('$3', COALESCE(NULLIF('${6:-}', ''), strftime('%Y-%m-%d %H:%M:%f', 'now')), '${5:-success}', '$2', '$4');"
}

A="aaaaaaaa-0000-0000-0000-aaaaaaaaaaaa"
B="bbbbbbbb-1111-1111-1111-bbbbbbbbbbbb"

# ---------------------------------------------------------------- 1. the index guard
echo "== index guard"
new_repo
echo base > a.txt
echo base > b.txt
git add -A > /dev/null 2>&1
git commit -qm base

echo mine > a.txt
CLAUDE_CODE_SESSION_ID="$A" git add a.txt
eq "records the staging session" "$(owner_of a.txt)" "$A"
has "own paths only -> silent" "$(guard "$A")" "EXIT=0"

echo theirs > b.txt
CLAUDE_CODE_SESSION_ID="$B" git add b.txt
out="$(guard "$A")"
has "foreign path -> refuse" "$out" "EXIT=1"
has "names the foreign path" "$out" "b.txt"
has "offers the pathspec remedy for mine" "$out" "git commit -- a.txt"

# An EMPTY temp index commits nothing, so there is nothing to capture and the guard must be
# silent. RENAMED 2026-09-14: this was "pathspec commit -> silent", which read as a claim
# about pathspec commits in general and was cited as one. It is not — it says nothing about
# a pathspec commit that NAMES a contested path, which is the case below.
has "empty pathspec index -> silent" \
    "$(CLAUDE_CODE_SESSION_ID="$A" GIT_INDEX_FILE=".git/next-index-1.lock" \
        bash "$SRC/pre-commit-foreign-index.sh" 2>&1; echo "EXIT=$?")" "EXIT=0"

# A pathspec commit DOES capture. It commits the named path's WORKING-TREE content, which
# is a peer's whenever a peer is editing that file. The guard exited 0 here until
# 2026-09-14 on the premise that it could not, and the case above is why that went
# unnoticed: an empty index passes whether the guard works or is deleted.
# docs/issues/archive/2026-09-02-a-pathspec-commit-does-capture-staged-content-and-both-guards-stand-down.md
cp .git/index .git/next-index-2.lock
pout="$(CLAUDE_CODE_SESSION_ID="$A" GIT_INDEX_FILE=".git/next-index-2.lock" \
    bash "$SRC/pre-commit-foreign-index.sh" 2>&1; echo "EXIT=$?")"
has "pathspec capturing a peer's path -> refuse" "$pout" "EXIT=1"
has "pathspec refusal names the captured path" "$pout" "b.txt"
# The REMEDY, not only the predicate. The bare form's remedy IS "commit by pathspec";
# printing that to someone whose pathspec commit just failed routes them back into the
# failure, and no assertion about who is refused would catch it.
has "pathspec refusal does not prescribe the refused form" "$pout" "cannot narrow further"
has "pathspec refusal warns against discarding their work" "$pout" "destroys it"
has "pathspec refusal names real provenance script" "$pout" "bundled/file-provenance.py"
has "pathspec refusal gives exact restage route" "$pout" "git reset -q -- <path> && git add -- <path>"
has "pathspec refusal names commit-mine.sh" "$pout" "scripts/commit-mine.sh"
has "pathspec refusal forbids resetting a peer's staged path" "$pout" "Never \`git reset\` a path a peer staged."

# DISCRIMINATION: the guard must not refuse every pathspec commit. A temp index holding
# only the committer's own path stays silent. Without this, the four assertions above pass
# against a guard that refuses unconditionally.
cp .git/index .git/next-index-3.lock
GIT_INDEX_FILE=".git/next-index-3.lock" git reset -q -- b.txt
has "pathspec naming only my own path -> silent" \
    "$(CLAUDE_CODE_SESSION_ID="$A" GIT_INDEX_FILE=".git/next-index-3.lock" \
        bash "$SRC/pre-commit-foreign-index.sh" 2>&1; echo "EXIT=$?")" "EXIT=0"

# The reset is A's own. An anonymous one now leaves A a LOST-STAGE note for `a.txt`, since a
# pair A staged left the index without reaching HEAD by a command that was not A's — the
# refusal § 13 asserts. This case is about an empty index, so the setup must not be that loss.
CLAUDE_CODE_SESSION_ID="$A" git reset -q
has "nothing staged -> silent" "$(guard "$A")" "EXIT=0"

echo x > a.txt
CLAUDE_CODE_SESSION_ID="$B" git add a.txt
has "no session id -> silent" \
    "$(env -u GIT_INDEX_FILE -u CLAUDE_CODE_SESSION_ID \
        bash "$SRC/pre-commit-foreign-index.sh" 2>&1; echo "EXIT=$?")" "EXIT=0"
rm -rf "$T"

# ------------------------------------------------ 2. the stager wins, not the observer
# The production failure. `post-index-change` fires on EVERY index write including
# `git status`, so "first observer wins" let a passer-by claim a peer's staged batch.
echo "== stager wins"
new_repo
echo base > s1.txt
echo gone > del.txt
git add -A > /dev/null 2>&1
git commit -qm base

echo mine > s1.txt
CLAUDE_CODE_SESSION_ID="$A" git add s1.txt
CLAUDE_CODE_SESSION_ID="$A" git rm -q --cached del.txt
eq "a staged DELETION is recorded" "$(owner_of del.txt)" "$A"

CLAUDE_CODE_SESSION_ID="$B" git status --short > /dev/null
eq "peer's git status does not steal an edit" "$(owner_of s1.txt)" "$A"
eq "peer's git status does not steal a deletion" "$(owner_of del.txt)" "$A"

rm -f .git/session-stage-log
# `git status` writes the index, which is what fires the recorder, only when an entry needs refreshing: a
# staged file whose stat data still matches its entry (the add and the status landing in one timestamp tick)
# gives it nothing to write, the hook never fires and the log stays absent. Measured 8 of 150 times with
# this setup alone, 0 of 150 with the file's mtime moved first, which makes the entry stale on purpose.
# The `log_recreated` assertion below stays as the guard that says the setup worked.
# docs/issues/archive/2026-10-01-the-stage-log-suites-cold-log-precondition-depends-on-git-status-rewriting-the-index.md
touch -d '2 hours ago' s1.txt
CLAUDE_CODE_SESSION_ID="$B" git status --short > /dev/null
log_recreated "precondition: peer status recreated the stage log"
eq "cold log + peer status -> unknown, not the passer-by" "$(owner_of s1.txt)" "-"
out="$(guard "$B")"
has "unknown reads as foreign -> refuse" "$out" "EXIT=1"
has "refusal names the staged deletion" "$out" "del.txt"

echo more > s1.txt
CLAUDE_CODE_SESSION_ID="$A" git add s1.txt
eq "a real add still claims normally" "$(owner_of s1.txt)" "$A"

# A staged RENAME must attribute its DESTINATION, not just its source.
#
# `git diff --cached --raw` collapses a rename into ONE row carrying TWO paths when
# detection is on -- git's default since 2.9 -- and the recorder's awk reads `$2`, the
# SOURCE. The pair recorded was then (destination blob, SOURCE path): a pair present
# nowhere in the index, while the destination path got no row at all. The guard looks up
# (blob, path), found no owner for the destination, and fell through to `mine`.
#
# ARCHIVING A BUG FILE IS A RENAME, and it is the commonest one in this repo, so the guard
# was blind at every archive move's destination. It captured one on 2026-09-08.
# docs/issues/archive/2026-09-08-the-stage-log-records-a-renames-source-path-and-drops-its-destination.md
#
# `git mv` and a filesystem move plus `git add -- <old> <new>` produce an IDENTICAL index,
# and the recorder reads the index -- the real capture came via the latter.
echo renameme > r1.txt
CLAUDE_CODE_SESSION_ID="$A" git add r1.txt
CLAUDE_CODE_SESSION_ID="$A" git commit -q -m seed
mkdir -p arch
CLAUDE_CODE_SESSION_ID="$A" git mv r1.txt arch/r1.txt
eq "a staged rename attributes its DESTINATION" "$(owner_of arch/r1.txt)" "$A"
eq "a staged rename attributes its source deletion" "$(owner_of r1.txt)" "$A"

# CONTROL, and it is not decoration: the first assertion above also passes against a
# recorder that emits a row for every field of every raw line. That change would write a
# garbage pair from a two-field line's empty `$3`, so assert the log stays clean for a path
# nobody staged. Without this, "emit more rows" is a passing fix.
eq "a path nobody staged has no row" "$(owner_of never-staged.txt)" ""

# And the LOUD direction. A peer committing over the rename must be refused, naming the
# DESTINATION -- the whole point of recording it. Silence here is the production failure.
out="$(guard "$B")"
has "peer is refused over a staged rename" "$out" "EXIT=1"
has "refusal names the rename DESTINATION" "$out" "arch/r1.txt"

# Invocation form must not change attribution. `staging_op` classifies the tokens after
# `git` in /proc/$PPID/cmdline, and git's global flags come in two shapes: `--git-dir=X`
# is ONE token, but `-C <path>` and `--git-dir <path>` put the value in its own argv slot.
# A parser that skips the flag and then classifies the next token reads a PATH as the
# subcommand. Every add below is the same operation by the same session as the one above.
# `git -C` matters most because it is the form a session reaches for in a multi-worktree
# checkout. It is NOT mandated for staging: an earlier version of this comment said the
# companion's worktree guard requires it, which was wrong and was retracted at the hook
# source (F-90) while this copy was missed. Probed directly 2026-09-01 against
# git-worktree-guard.mjs: it triggers only on the commit family
# (commit/push/reset --hard/rebase/merge/checkout -b), so a bare `git add` passes. The
# parse bug these cases guard is real regardless of the guard's scope.
echo formC > formC.txt
CLAUDE_CODE_SESSION_ID="$A" git -C "$PWD" add formC.txt
eq "-C <path> add is a staging op" "$(owner_of formC.txt)" "$A"

echo formJ > formJ.txt
CLAUDE_CODE_SESSION_ID="$A" git --git-dir="$PWD/.git" --work-tree="$PWD" add formJ.txt
eq "--git-dir=X joined add is a staging op" "$(owner_of formJ.txt)" "$A"

echo formS > formS.txt
CLAUDE_CODE_SESSION_ID="$A" git --git-dir "$PWD/.git" --work-tree "$PWD" add formS.txt
eq "--git-dir X separate add is a staging op" "$(owner_of formS.txt)" "$A"

echo formK > formK.txt
CLAUDE_CODE_SESSION_ID="$A" git -c user.name=t -C "$PWD" add formK.txt
eq "-c k=v then -C <path> add is a staging op" "$(owner_of formK.txt)" "$A"

# The other direction, and it is what stops "skip the value too" being over-applied: a
# NON-staging verb wearing the same flags must still fail to claim. A fix that swallows
# one token after every flag, or that returns 0 whenever it cannot classify, passes the
# four cases above and fails this one.
rm -f .git/session-stage-log
CLAUDE_CODE_SESSION_ID="$B" git -C "$PWD" status --short > /dev/null
eq "-C <path> status is NOT a staging op" "$(owner_of formC.txt)" "-"

rm -rf "$T"

# ------------------------------------- 2b. a cold log claims only what argv NAMED
# The cross-claim. `:135` used to be `[ -n "$owner" ] || owner="$claimant"`, so a pair with
# no surviving row went to whoever caused the CURRENT write -- one session staging one file
# became the recorded owner of every staged path, its peers' included, and the guard then
# saw nothing foreign and passed silently.
#
# The trigger needs no `rm -f`: ONE hook invocation that does not complete is enough, and an
# inherited CODESCOUT_STAGE_LOG_RUNNING is the cheapest way to reach it -- which is what the
# suppressed `git add` below simulates. Measured 2026-09-01.
echo "== cold log claims only what argv named"
new_repo
echo seed > seed.txt
git add -A > /dev/null 2>&1
git commit -qm base

# A stages with its hook suppressed, so the log never learns about peer.txt.
echo peer > peer.txt
CODESCOUT_STAGE_LOG_RUNNING=1 CLAUDE_CODE_SESSION_ID="$A" git add peer.txt
# B then stages ITS OWN file, normally. B named mine.txt and nothing else.
echo mine > mine.txt
CLAUDE_CODE_SESSION_ID="$B" git add mine.txt

eq "cold log: B claims the path B named" "$(owner_of mine.txt)" "$B"
eq "cold log: B does NOT claim A's staged path" "$(owner_of peer.txt)" "-"
out="$(guard "$B")"
has "an unowned peer path still refuses" "$out" "EXIT=1"
has "refusal names the unowned path" "$out" "peer.txt"

# A blanket form names no path, so it claims nothing -- including its own. This is the
# intended degradation, not a regression: `git add -A` followed by a BARE commit is exactly
# the capture this guard exists for, so making it loud is the point. The pathspec commit
# remedy is unaffected, because it never reads the shared index at all.
rm -f .git/session-stage-log
echo extra > extra.txt
CLAUDE_CODE_SESSION_ID="$B" git add -A
eq "git add -A names no path, so it claims nothing" "$(owner_of extra.txt)" "-"
has "and a bare commit after -A is refused" "$(guard "$B")" "EXIT=1"
rm -rf "$T"

# -------------------------------------------------------------- 3. owner resolution
echo "== owner resolution"
new_repo
LIVE="${CLAUDE_CODE_SESSION_ID:-}"
if [ -n "$LIVE" ]; then
    echo base > live.txt
    echo base > dead.txt
    git add -A > /dev/null 2>&1
    git commit -qm base
    echo x > live.txt
    echo x > dead.txt
    git add -A > /dev/null 2>&1
    git diff --cached --raw > raw.tmp
    : > .git/session-stage-log
    while IFS=$'\t' read -r blob path; do
        case "$path" in
            live.txt) o="$LIVE" ;;
            *) o="99999999-dead-dead-dead-999999999999" ;;
        esac
        printf '%s\t%s\t%s\n' "$o" "$blob" "$path" >> .git/session-stage-log
    done < <(awk -F'\t' '{ split($1, a, " "); print a[4] "\t" $2 }' raw.tmp)
    rm -f raw.tmp
    out="$(guard "00000000-1111-2222-3333-444444444444")"
    # Anchored: "NOT LIVE — " contains "LIVE — ", so the bare text passed for a dead owner too.
    has "a live owner resolves" "$out" "          LIVE — "
    has "a live owner gets an address" "$out" "cc-socks/"
    has "an absent owner is NOT LIVE" "$out" "NOT LIVE"
    has "and points at its transcript" "$out" ".jsonl"
else
    echo "  SKIP  owner resolution (no CLAUDE_CODE_SESSION_ID to resolve against)"
fi
rm -rf "$T"

# ---------------------------------- 3b. owner resolution under a version-pinned binary
# A version-pinned install names its binary after the version, so /proc/<pid>/comm reads
# `2.1.999`, not `claude`; the hook used to call such a live owner NOT LIVE. Deterministic: a
# process whose comm is a version, a registry file named by its pid, and a HOME that holds
# only those, so no case depends on the session this suite runs in. A pid whose comm is
# neither `claude` nor a version (a reused pid) must stay NOT LIVE.
echo "== owner resolution: a version-pinned binary"
new_repo
PIN="aaaaaaaa-1111-2222-3333-bbbbbbbbbbbb"
REUSED="cccccccc-4444-5555-6666-dddddddddddd"
FH="$T/home"
mkdir -p "$FH/.claude-pin/sessions" "$FH/bin"
ln -s "$(command -v sleep)" "$FH/bin/2.1.999"
"$FH/bin/2.1.999" 60 & PINPID=$!
sleep 60 & PLAINPID=$!
printf '{"sessionId":"%s","name":"pinned"}\n' "$PIN" > "$FH/.claude-pin/sessions/$PINPID.json"
printf '{"sessionId":"%s","name":"reused"}\n' "$REUSED" > "$FH/.claude-pin/sessions/$PLAINPID.json"
echo base > pin.txt; echo base > reused.txt
git add -A > /dev/null 2>&1; git commit -qm base
echo x > pin.txt; echo x > reused.txt
CLAUDE_CODE_SESSION_ID="$PIN" git add pin.txt > /dev/null 2>&1
CLAUDE_CODE_SESSION_ID="$REUSED" git add reused.txt > /dev/null 2>&1
out="$(HOME="$FH" guard "00000000-1111-2222-3333-444444444444")"
kill "$PINPID" "$PLAINPID" 2>/dev/null; wait "$PINPID" "$PLAINPID" 2>/dev/null
has   "a version-pinned owner resolves as LIVE" "$out" "          LIVE — pinned (pid $PINPID)"
has   "and gets its address" "$out" "cc-socks/$PINPID.sock"
has   "a reused pid (comm is neither claude nor a version) stays NOT LIVE" "$out" "          NOT LIVE — "
hasnt "and its address is not given" "$out" "cc-socks/$PLAINPID.sock"
rm -rf "$T"

# ---------------------------------- 4. the neighbouring hook still covers its own axis
# foreign-index covers CROSS-path capture; unreviewed-content covers INTRA-path, the
# working tree moving under a pathspec commit after you staged. Neither covers the
# other, so a change to one must never be read as covering both.
echo "== intra-path axis (pre-commit-unreviewed-content.sh)"
new_repo
echo base > f.txt
git add f.txt > /dev/null 2>&1
git commit -qm base
echo mine > f.txt
git add f.txt
echo "mine + THEIR LINE" > f.txt
cp .git/index .git/next-index-9.lock
GIT_INDEX_FILE=".git/next-index-9.lock" git add f.txt
out="$(GIT_INDEX_FILE=".git/next-index-9.lock" \
    bash "$SRC/pre-commit-unreviewed-content.sh" 2>&1; echo "EXIT=$?")"
has "working tree moved after staging -> refuse" "$out" "EXIT=1"
has "names the file" "$out" "f.txt"
head_before_paths="${out%%$'\n    f.txt'*}"
has "leads with a conditional staging remedy" "$head_before_paths" \
    'If the listed changes are yours, run `git add -- <paths>`'
has "shows a pathspec commit in the recovery steps" "$out" $'\n    git commit -- <paths>\n'
rm -rf "$T"

# ------------------------- 4b. `-a` / `-i` stage the working tree into index.lock
# git hands an `-a` / `-i` commit's hooks `.git/index.lock`, not `next-index-*`, and until
# 2026-09-25 this guard examined only the latter. So `git commit -a` swept a peer's
# unstaged edit past it with rc=0 (and past foreign-index too, since the stage log never
# records staging into index.lock):
# docs/issues/archive/2026-09-25-git-commit-a-sweeps-a-peers-edit-past-both-ownership-guards.md.
# These cases drive REAL commits through a pre-commit shim instead of handing the guard a
# hand-named index as section 4 does. The defect was the guard not recognising the name
# git actually uses, and a copied `index.lock` would pass whether or not git still used it.
echo "== -a / -i commits (index.lock)"
unreviewed_repo() {
    new_repo
    echo base > a.txt
    echo base > b.txt
    git add a.txt b.txt > /dev/null 2>&1
    git commit -qm base
    # Installed AFTER the base commit, so the base is never judged.
    cat > .git/hooks/pre-commit <<SHIM
#!/usr/bin/env bash
exec bash "$SRC/pre-commit-unreviewed-content.sh"
SHIM
    chmod +x .git/hooks/pre-commit
}

unreviewed_repo
echo mine > a.txt
# A peer's edit, never staged: the load-bearing detail. Staged, it would be foreign-index's case.
echo "THEIR LINE" > b.txt
out="$(git commit -a -qm sweep 2>&1; echo "EXIT=$?")"
has "-a sweeping a peer's unstaged file -> refuse" "$out" "EXIT=1"
has "-a refusal names the swept file" "$out" "    b.txt"
eq "-a refused: nothing reached HEAD" "$(git log -1 --format=%s)" "base"
# The pathspec branch prints `git add <the list>`; here that line would stage the peer's file.
hasnt "-a remedy does not tell you to stage the swept list" "$out" "git add a.txt b.txt"
has "-a remedy warns the list can hold a peer's files" "$out" "can include a PEER'S files"
rm -rf "$T"

# The over-refusal control. Every change is already staged, so index.lock and .git/index
# agree on every blob and there is nothing unreviewed. A guard that refused every
# index.lock commit would pass the case above and fail this one.
unreviewed_repo
echo mine > a.txt
git add a.txt
out="$(git commit -a -qm staged-first 2>&1; echo "EXIT=$?")"
has "-a over fully-staged changes -> allowed" "$out" "EXIT=0"
eq "-a over fully-staged changes: committed" "$(git log -1 --format=%s)" "staged-first"
rm -rf "$T"

# `-i <path>` takes the same index.lock route for the path it names.
unreviewed_repo
echo mine > a.txt
git add a.txt
echo "mine + THEIR LINE" > a.txt
out="$(git commit -i a.txt -qm include 2>&1; echo "EXIT=$?")"
has "-i over a file that moved after staging -> refuse" "$out" "EXIT=1"
has "-i refusal names the file" "$out" "    a.txt"
rm -rf "$T"

# The widening must stop at the two temporary indexes. Two cases, because they guard
# different things (measured 2026-09-25 by mutating `*) exit 0` to examine everything):
#  - A bare commit hands the hook `.git/index` ITSELF, and comparing an index with itself
#    finds nothing, so this case holds whatever the `*)` arm does. It guards BEHAVIOUR: a
#    peer's unstaged edit elsewhere is not in a bare commit and must not be refused as if
#    it were. It does NOT guard the arm. That mutation survives it.
#  - With GIT_INDEX_FILE UNSET (a direct call, and this suite's own model of a bare commit
#    for foreign-index), the `*)` arm is all that stands between the guard and an empty
#    index, where every tracked path reads as unreviewed. That mutation dies here only.
unreviewed_repo
echo mine > a.txt
git add a.txt
echo "THEIR LINE" > b.txt
out="$(git commit -qm bare 2>&1; echo "EXIT=$?")"
has "bare commit beside a peer's unstaged edit -> allowed" "$out" "EXIT=0"
eq "bare commit took only the index" "$(git show --name-only --format= HEAD)" "a.txt"
out="$(env -u GIT_INDEX_FILE bash "$SRC/pre-commit-unreviewed-content.sh" 2>&1; echo "EXIT=$?")"
has "no GIT_INDEX_FILE -> silent, not an empty-index refusal" "$out" "EXIT=0"
rm -rf "$T"

# ------------------------------- 5. the JOINT predicate and CODESCOUT_INDEX_ACK
# docs/issues/archive/2026-09-16-archiving-a-peers-bug-file-refuses-both-parties-from-opposite-sides.md
#
# BACKFILL. `b37b888a` shipped the `joint` predicate and the ack arm with NO coverage at
# all -- `grep -rn "CODESCOUT_INDEX_ACK\|joint" tests/` returned nothing -- and was reported
# as "101 passed", which was true of the suite and vacuous for the branch it added. These
# cases pin the behaviour AS IT SHIPPED, before any widening, so a later change to the
# admitting side has a baseline to red against rather than tests written alongside it.
#
# The fixture splits ONE rename across two sessions, which is the shape `joint` exists for
# and which `git mv` cannot produce on its own (it stages both halves under one id). B
# removes the source from the index; A adds the destination. `git diff --cached
# --name-status -M` still reports `R100 r1.txt arch/r1.txt`, so the pair is recoverable
# even though its halves have different owners -- which is exactly what the predicate reads.
echo "== joint archive + index ack"

# The ack arm needs an env var `guard()` does not pass, so this is its sibling rather than
# a change to it: same unset of GIT_INDEX_FILE, same stderr merge, same EXIT= marker.
guard_ack() {
    env -u GIT_INDEX_FILE CLAUDE_CODE_SESSION_ID="$1" CODESCOUT_INDEX_ACK="$2" \
        bash "$SRC/pre-commit-foreign-index.sh" 2>&1
    echo "EXIT=$?"
}

new_repo
echo r1 > r1.txt
git add r1.txt > /dev/null 2>&1
git commit -qm base
mkdir -p arch
CLAUDE_CODE_SESSION_ID="$B" git rm -q --cached r1.txt
mv r1.txt arch/r1.txt
CLAUDE_CODE_SESSION_ID="$A" git add arch/r1.txt

# The fixture's own premise, asserted before anything reads the guard. Without this a
# mis-built fixture makes every case below pass for the wrong reason -- § 7's rule.
eq "joint fixture: source is FOREIGN"     "$(owner_of r1.txt)"      "$B"
eq "joint fixture: destination is OURS"   "$(owner_of arch/r1.txt)" "$A"

jout="$(guard "$A")"
has "split rename -> refuses"                  "$jout" "EXIT=1"
has "refusal names the JOINT ARCHIVE shape"    "$jout" "JOINT ARCHIVE"
has "joint refusal names the foreign half"     "$jout" "r1.txt"
has "joint refusal prefills the ack"                "$jout" "CODESCOUT_INDEX_ACK"

# The pathspec arm is a DIFFERENT branch of the same refusal and carries the remedy
# correction that matters. Written as its own case because the bare fixture above cannot
# reach it: `guard()` unsets GIT_INDEX_FILE by design, so `pathspec` is 0 there and an
# assertion on this text passes or fails for reasons unrelated to `joint`. Found by
# asserting it against the bare case first and watching it red.
cp .git/index .git/next-index-5.lock
jpout="$(env -u CODESCOUT_INDEX_ACK CLAUDE_CODE_SESSION_ID="$A" \
    GIT_INDEX_FILE=".git/next-index-5.lock" \
    bash "$SRC/pre-commit-foreign-index.sh" 2>&1; echo "EXIT=$?")"
has "joint pathspec commit -> refuses"              "$jpout" "EXIT=1"
# The generic pathspec remedy is "ask the owner to commit theirs". For a joint archive that
# owner is refused by this same guard over the other half, so printing it unqualified sends
# the reader back into the refusal they arrived from. This is the remedy half a predicate
# assertion cannot reach.
has "joint refusal disowns the ask-the-owner route" "$jpout" "DOES NOT APPLY HERE"
hasnt "joint refusal omits the self-restored-from-history route" "$jpout" "If YOU restored this path yourself"
rm -f .git/next-index-5.lock

# The admitting side. Four inputs, one accepted -- and the three refusals are what make the
# acceptance mean anything.
has "ack naming the foreign owner -> passes"   "$(guard_ack "$A" "$B")" "EXIT=0"
has "accepted ack says so on stderr"           "$(guard_ack "$A" "$B")" "note: CODESCOUT_INDEX_ACK"
has "accepted ack prints the trailer to record" "$(guard_ack "$A" "$B")" "Co-Authored-Session-Id"
has "ack naming the WRONG sid still refuses"   "$(guard_ack "$A" "cccccccc-2222-2222-2222-cccccccccccc")" "EXIT=1"
has "an empty ack still refuses"               "$(guard_ack "$A" "")" "EXIT=1"
# There is deliberately no wildcard at this gate. The sibling pre-push guard HAS one, and
# its own history argues against it: an `all` form answers "is this sid authorised?" and
# accumulates nothing for "who is owed a notification?", so it publishes every foreign
# session's work and tells none of them. Pinned here so the absence is a decision rather
# than an omission somebody later "fixes".
has "the literal 'all' is NOT a wildcard here" "$(guard_ack "$A" "all")" "EXIT=1"
rm -rf "$T"

# Two foreign owners, one named. The ack loop requires EVERY foreign owner, so a partial
# list must refuse -- the case that separates "names an owner" from "names them all", and
# the one a short-circuit on first match would pass.
new_repo
echo r1 > r1.txt
echo r2 > r2.txt
git add r1.txt r2.txt > /dev/null 2>&1
git commit -qm base
mkdir -p arch
C2="cccccccc-2222-2222-2222-cccccccccccc"
CLAUDE_CODE_SESSION_ID="$B"  git rm -q --cached r1.txt
CLAUDE_CODE_SESSION_ID="$C2" git rm -q --cached r2.txt
mv r1.txt arch/r1.txt
mv r2.txt arch/r2.txt
CLAUDE_CODE_SESSION_ID="$A" git add arch/r1.txt arch/r2.txt
eq "two-owner fixture: first source is B"  "$(owner_of r1.txt)" "$B"
eq "two-owner fixture: second source is C" "$(owner_of r2.txt)" "$C2"
has "ack naming only ONE of two owners refuses" "$(guard_ack "$A" "$B")"       "EXIT=1"
has "ack naming BOTH owners passes"             "$(guard_ack "$A" "$B,$C2")"   "EXIT=0"
rm -rf "$T"

# Two renames, one source a named peer's and one unattributed: no ack can clear it, so none is
# printed, and the repair for the unattributed half is.
new_repo
echo r1 > r1.txt
echo r2 > r2.txt
git add -A > /dev/null 2>&1
git commit -qm base
mkdir -p arch
CLAUDE_CODE_SESSION_ID="$B" git rm -q --cached r1.txt
env -u CLAUDE_CODE_SESSION_ID git rm -q --cached r2.txt
mv r1.txt r2.txt arch/
CLAUDE_CODE_SESSION_ID="$A" git add arch/r1.txt arch/r2.txt
jdout="$(guard "$A")"
has "joint with an unattributed source is still a joint archive" "$jdout" "JOINT ARCHIVE"
hasnt "joint with an unattributed source prints no dead ack"     "$jdout" 'CODESCOUT_INDEX_ACK="'
has "joint with an unattributed source prints the repair"        "$jdout" "git reset -q -- <file>"
rm -rf "$T"

# `-` IS NOT A PARTY, and the ack must not accept it as one.
#
# post-index-change-stage-log.sh records `-` for a pair it could not attribute (:395, :401)
# -- four routes reach it, and its own header calls such a row "frequently a PEER's". The
# ack test is plain string membership on ",$index_ack," (:284), so `CODESCOUT_INDEX_ACK="-"`
# satisfies it: one character, naming nobody, covering an unbounded number of unattributable
# pairs. That is a functional wildcard over exactly the rows :278-279 refuses to give a
# wildcard to -- "Deliberately NO `all` form".
#
# Reproduced before this case was written: EXIT=1 with no ack, EXIT=0 with `-`.
new_repo
echo r1 > r1.txt
git add r1.txt > /dev/null 2>&1
git commit -qm base
mkdir -p arch
env -u CLAUDE_CODE_SESSION_ID git rm -q --cached r1.txt
mv r1.txt arch/r1.txt
CLAUDE_CODE_SESSION_ID="$A" git add arch/r1.txt
eq "dash fixture: the source is UNATTRIBUTED" "$(owner_of r1.txt)" "-"
has "an unattributed half refuses without an ack" "$(guard "$A")"        "EXIT=1"
has "ack of '-' does NOT clear an unattributed half" "$(guard_ack "$A" "-")" "EXIT=1"
# And the refusal has to say WHY, or the caller retries the same string. Asserted as an
# ALL-CAPS role token per tests/pre-push-foreign-session-guard.sh:156-157, so a rewrite of
# the surrounding prose does not red and a deletion of the explanation does.
has "refusal explains the UNATTRIBUTED half" "$(guard_ack "$A" "-")" "UNATTRIBUTED"
# The `-` remedy must say to UNSTAGE first: a repeat `git add` of identical content records
# nothing, so "stage again by exact file name" alone sends the caller back into the refusal.
has "a rename half is told to go with the other half" "$(guard "$A")" "both halves"
has "dash refusal says to unstage first" "$(guard_ack "$A" "-")" "git reset -q -- <file>"
has "dash refusal says a repeat add records nothing" "$(guard_ack "$A" "-")" "repeat add of identical content records nothing"
rm -rf "$T"

# ---- the ALL-CONTESTED route: every path YOU NAMED is someone else's ----
#
# This is the shape that deadlocked on 2026-09-16. `joint` cannot reach it: `joint` requires
# each contested path's partner to be in `mine`, and here `mine` is EMPTY, so the two
# predicates are provably disjoint rather than overlapping. That disjointness is why a green
# case is owed on BOTH sides of the `||` -- a suite green on only one side cannot tell `||`
# from `&&`, and `&&` would make the whole ack arm globally inert.
pguard_ack() {
    cp .git/index ".git/next-index-$3.lock"
    CLAUDE_CODE_SESSION_ID="$1" CODESCOUT_INDEX_ACK="$2" \
        GIT_INDEX_FILE=".git/next-index-$3.lock" \
        bash "$SRC/pre-commit-foreign-index.sh" 2>&1
    echo "EXIT=$?"
    rm -f ".git/next-index-$3.lock"
}

new_repo
echo base > a.txt
echo base > c.txt
git add -A > /dev/null 2>&1
git commit -qm base
echo theirs > a.txt
CLAUDE_CODE_SESSION_ID="$B" git add a.txt
eq "all-contested fixture: the named path is FOREIGN" "$(owner_of a.txt)" "$B"

has "pathspec naming only foreign paths + correct ack -> passes" \
    "$(pguard_ack "$A" "$B" 41)" "EXIT=0"
has "pathspec all-contested + NO ack still refuses" \
    "$(pguard_ack "$A" "" 42)" "EXIT=1"
has "pathspec all-contested + WRONG sid still refuses" \
    "$(pguard_ack "$A" "cccccccc-2222-2222-2222-cccccccccccc" 43)" "EXIT=1"
# The comma anchors in the membership test. Without them a sid that is a PREFIX of the
# real owner satisfies it, which is a silent widening no other case reaches.
has "a sid that is a PREFIX of the owner does not satisfy the ack" \
    "$(pguard_ack "$A" "bbbbbbbb" 44)" "EXIT=1"

# THE BARE FORM IS NOT WIDENED, and this is one of the two cases carrying the design.
# A bare commit takes the ENTIRE shared index rather than a set the committer named, so
# `mine` empty there means "every path any peer staged is foreign" -- the whole-index sweep
# this guard exists for, not a corner with no compliant route. Deleting the `pathspec`
# conjunct is the cheapest wrong simplification and this is its only killer.
has "BARE commit, all foreign, WITH an ack -> still refuses" "$(guard_ack "$A" "$B")" "EXIT=1"
rm -rf "$T"

# ---- UNATTRIBUTED ONLY: every contested path has owner `-`, so no other session is named ----
#
# 97 of 187 refusals in the transcripts of 2026-10-31 to 2026-12-25 were this shape, and each
# opened with "another session wrote" and an ack the guard itself rejects. The repair stood at
# line 66 of 128. These cases RUN the command that the refusal prints: a remedy nobody executes
# is prose.
new_repo
mkdir -p sub
echo base > sub/a.txt
echo base > sub/gone.txt
echo base > other.txt
git add -A > /dev/null 2>&1
git commit -qm base
echo mine > sub/a.txt
echo mine > "sub/new file.txt"
rm sub/gone.txt
CLAUDE_CODE_SESSION_ID="$A" git add -- sub
eq "unattributed fixture: a directory add records no owner" "$(owner_of sub/a.txt)" "-"
dout="$(pguard_ack "$A" "" 51)"
has "unattributed pathspec still refuses"                  "$dout" "EXIT=1"
has "unattributed refusal says no session is recorded"     "$dout" "no session is recorded"
hasnt "unattributed refusal blames no other session"       "$dout" "another session wrote"
hasnt "unattributed refusal does not prefill an ack"       "$dout" 'CODESCOUT_INDEX_ACK="'
hasnt "unattributed refusal has no trailer for nobody"     "$dout" "Co-Authored-Session-Id"
has "unattributed refusal keeps the logged cause"          "$dout" "blanket add"
has "an ack of '-' does not clear an unattributed pathspec" "$(pguard_ack "$A" "-" 52)" "EXIT=1"
restage="$(printf '%s\n' "$dout" | head -n 20 | sed -n 's/^    \(git reset -q -- .*\)$/\1/p')"
eq "the repair is in the first 20 lines" "$restage" "git reset -q -- <file> && git add -- <file>"
for f in sub/a.txt sub/gone.txt "sub/new file.txt"; do
    CLAUDE_CODE_SESSION_ID="$A" bash -c "${restage//<file>/\"$f\"}"
done
eq "the printed repair restages the edit"     "$(owner_of sub/a.txt)" "$A"
eq "the printed repair restages the deletion" "$(owner_of sub/gone.txt)" "$A"
has "after the printed repair the same pathspec commit passes" "$(pguard_ack "$A" "" 53)" "EXIT=0"
# What keeps the repair from being used on a peer's file.
has "unattributed refusal says whose paths not to record" "$dout" "Do NOT record a path you did not write"
has "unattributed refusal protects uncommitted work"      "$dout" "destroys it"
has "unattributed refusal says the add takes the whole file" "$dout" "whole file"
has "unattributed refusal says to ask"                    "$dout" "scripts/peer-sessions.sh"
has "unattributed refusal names --no-verify as wrong"     "$dout" "--no-verify"
has "unattributed refusal keeps the shared sequence"      "$dout" "This is one rule in a sequence"
rm -rf "$T"

# A DIRECTORY pathspec takes a peer's file in that directory too, so "a path in a pathspec commit
# is one the committer typed" is false. The refusal must not print a command that names either.
new_repo
mkdir -p sub
echo mine > sub/mine.txt
echo peer > sub/peer.txt
echo m > m.txt
CLAUDE_CODE_SESSION_ID="$A" git add -- sub
CLAUDE_CODE_SESSION_ID="$A" git add -- m.txt
pdout="$(pguard_ack "$A" "" 56)"
hasnt "a directory pathspec prefills no peer path in the add" "$pdout" "git add -- sub/"
has "a pathspec refusal offers the commit without the rest"   "$pdout" "git commit -- m.txt"
rm -rf "$T"

# The BARE form takes the whole shared index, so the unattributed paths can be a peer's: the
# refusal must not hand the reader a command that claims them.
new_repo
mkdir -p sub
echo b > sub/b.txt
echo c > c.txt
CLAUDE_CODE_SESSION_ID="$B" git add -- sub
CLAUDE_CODE_SESSION_ID="$A" git add -- c.txt
bout="$(guard "$A")"
has "unattributed bare commit still refuses"            "$bout" "EXIT=1"
has "unattributed bare refusal says none is recorded"   "$bout" "no session is recorded"
has "unattributed bare refusal lists the path"          "$bout" "sub/b.txt"
has "unattributed bare refusal still offers my paths"   "$bout" "git commit -- c.txt"
has "unattributed bare refusal keeps the file open"     "$bout" "git reset -q -- <file>"
has "unattributed bare refusal names commit-mine"       "$bout" "scripts/commit-mine.sh"
hasnt "unattributed bare refusal claims no path for me" "$bout" "git add -- sub/b.txt"
rm -rf "$T"

# MIXED: one named peer and one unattributed path. The peer keeps the ordinary refusal; the ack
# that names `-` is one the guard rejects, so it must not be printed.
new_repo
mkdir -p sub
echo b > b.txt
echo d > sub/d.txt
CLAUDE_CODE_SESSION_ID="$B" git add -- b.txt
CLAUDE_CODE_SESSION_ID="$A" git add -- sub
mout="$(pguard_ack "$A" "" 54)"
has "mixed owners still refuse as a capture"          "$mout" "another session wrote"
has "mixed owners name the peer"                      "$mout" "$B"
hasnt "mixed owners print no ack that the guard rejects" "$mout" 'CODESCOUT_INDEX_ACK="'
hasnt "mixed owners print no trailer for nobody"      "$mout" "Co-Authored-Session-Id: -"
has "mixed owners say how to record the other half"   "$mout" "git reset -q -- <file>"
has "an ack of the peer and '-' explains itself"      "$(pguard_ack "$A" "$B,-" 55)" "UNATTRIBUTED"
# The bare form with a path of mine beside both: the repair for the `-` half must be there too.
echo c > c.txt
CLAUDE_CODE_SESSION_ID="$A" git add -- c.txt
has "bare mixed owners say how to record the other half" "$(guard "$A")" "git reset -q -- <file>"
rm -rf "$T"

# The second design-carrying case. `mine` non-empty means a compliant route still exists --
# the guard prints `git commit -- <mine>` -- so the ack must not fire. Dropping the
# mine-empty test makes every acked commit pass, and nothing else here would notice.
new_repo
echo base > a.txt
echo base > c.txt
git add -A > /dev/null 2>&1
git commit -qm base
echo theirs > a.txt
echo mine > c.txt
CLAUDE_CODE_SESSION_ID="$B" git add a.txt
CLAUDE_CODE_SESSION_ID="$A" git add c.txt
eq "mixed fixture: a.txt is FOREIGN" "$(owner_of a.txt)" "$B"
eq "mixed fixture: c.txt is OURS"    "$(owner_of c.txt)" "$A"
mixout="$(pguard_ack "$A" "$B" 45)"
has "pathspec with one path of MINE + an ack -> still refuses" "$mixout" "EXIT=1"
has "and it still offers the narrowing remedy"                 "$mixout" "git commit -- c.txt"
rm -rf "$T"

# ------------------------------------------ 6. `git apply --cached` names paths in the PATCH
# docs/issues/archive/2026-09-01-git-apply-cached-stages-but-records-no-owner.md
#
# `apply` sits in staging_op()'s verb list, so the write is eligible to claim -- but
# argv_paths() emits the POSITIONAL, which for `apply` is the PATCH FILE and never a staged
# path. names_path() cannot match it, so every `apply --cached` records `-`, and
# pre-commit-foreign-index then refuses the stager's own commit while naming an owner who
# does not exist. That disables the one tool able to split a file holding two sessions'
# edits -- the documented remedy for the capture bug this whole suite exists after.
#
# The fix must not spend names_path()'s strictness to buy this. A patch's own `+++ b/<p>`
# and `--- a/<p>` headers are the same KIND of thing argv is for `add`: the set of paths
# this invocation intends to stage. Deriving from the index instead would drop the
# restriction altogether and re-open the false-claim failure it exists to prevent.
echo
echo "== apply --cached claims what the PATCH names"

new_repo
printf 'a\nb\n' > f.txt
git add f.txt > /dev/null 2>&1
git commit -qm base > /dev/null 2>&1
printf 'a\nX\nb\n' > f.txt
git diff f.txt > p1.patch
git checkout -- f.txt
CLAUDE_CODE_SESSION_ID="$A" git apply --cached p1.patch
eq "apply --cached claims the patch's path" "$(owner_of f.txt)" "$A"

# A path the patch does NOT name must stay unclaimed, though it sits in the very same
# `git diff --cached --raw` output the hook iterates. This is precisely what names_path()
# buys and the fix must leave it intact -- mutate the fix to claim every diffed path and
# this is the assertion that dies.
new_repo
printf 'a\n' > mine.txt
printf 'a\n' > theirs.txt
git add mine.txt theirs.txt > /dev/null 2>&1
git commit -qm base > /dev/null 2>&1
printf 'peer edit\n' > theirs.txt
CLAUDE_CODE_SESSION_ID="$B" git add theirs.txt
printf 'b\n' > mine.txt
git diff mine.txt > only-mine.patch
git checkout -- mine.txt
CLAUDE_CODE_SESSION_ID="$A" git apply --cached only-mine.patch
eq "the patch's own path goes to the applier" "$(owner_of mine.txt)" "$A"
eq "a co-staged path the patch never named stays with its stager" "$(owner_of theirs.txt)" "$B"

# New-file patch: the pre-image is /dev/null, so the path appears only on the +++ side.
new_repo
printf 'a\n' > base.txt
git add base.txt > /dev/null 2>&1
git commit -qm base > /dev/null 2>&1
printf 'brand new\n' > added.txt
git add -N added.txt > /dev/null 2>&1
git diff added.txt > new.patch
git rm -q --cached added.txt > /dev/null 2>&1
rm -f added.txt
CLAUDE_CODE_SESSION_ID="$A" git apply --cached new.patch
eq "a new-file patch (--- /dev/null) is claimed" "$(owner_of added.txt)" "$A"

# Deletion patch: the post-image is /dev/null, so the path appears only on the --- side.
new_repo
printf 'a\n' > doomed.txt
git add doomed.txt > /dev/null 2>&1
git commit -qm base > /dev/null 2>&1
git rm -q doomed.txt > /dev/null 2>&1
# The `--` is load-bearing: after `git rm` the path is gone from the working tree, so
# `git diff --cached doomed.txt` is ambiguous, errors, and writes an EMPTY patch. `apply`
# then fails with "No valid patches in input", nothing is staged, and the assertion below
# fails against a case that never ran -- which reads exactly like a defect in patch_paths.
git diff --cached -- doomed.txt > del.patch
git reset -q --hard > /dev/null 2>&1
CLAUDE_CODE_SESSION_ID="$A" git apply --cached del.patch
eq "a deletion patch (+++ /dev/null) is claimed" "$(owner_of doomed.txt)" "$A"

# Pure rename patch: a 100%-similarity rename has NO `---`/`+++` lines, only `rename from` and
# `rename to`, so the paths vanished from the claim and both rows went to `-` ("pre-staged"). The
# foreign-index guard then called the stager's own rename a peer's. Seen 2026-11-28 on the four
# renames of `cutover export`, applied with `git apply --index`.
new_repo
printf 'a\n' > old-name.txt
git add old-name.txt > /dev/null 2>&1
git commit -qm base > /dev/null 2>&1
git mv old-name.txt new-name.txt > /dev/null 2>&1
git diff --cached -M > ren.patch
git reset -q --hard > /dev/null 2>&1
CLAUDE_CODE_SESSION_ID="$A" git apply --cached ren.patch
eq "a pure rename claims its destination" "$(owner_of new-name.txt)" "$A"
eq "a pure rename claims its source" "$(owner_of old-name.txt)" "$A"

# Multi-file patch: every path it names, not merely the first.
new_repo
printf 'a\n' > m1.txt
printf 'a\n' > m2.txt
git add m1.txt m2.txt > /dev/null 2>&1
git commit -qm base > /dev/null 2>&1
printf 'b\n' > m1.txt
printf 'b\n' > m2.txt
git diff > multi.patch
git checkout -- m1.txt m2.txt
CLAUDE_CODE_SESSION_ID="$A" git apply --cached multi.patch
eq "multi-file patch claims the first path" "$(owner_of m1.txt)" "$A"
eq "multi-file patch claims the second path" "$(owner_of m2.txt)" "$A"

# -p0 changes what a +++ header means, so the header no longer names a repo-relative path.
# OVER-REFUSE rather than guess: names_path()'s asymmetry is the whole design, and a miss
# is recoverable where a false hit is not.
new_repo
printf 'a\n' > z.txt
git add z.txt > /dev/null 2>&1
git commit -qm base > /dev/null 2>&1
printf 'b\n' > z.txt
git diff --no-prefix z.txt > p0.patch
git checkout -- z.txt
CLAUDE_CODE_SESSION_ID="$A" git apply --cached -p0 p0.patch
eq "an unusual -p level over-refuses rather than guessing" "$(owner_of z.txt)" "-"

# A patch read from STDIN puts no filename in argv at all. Nothing to open, so nothing to
# claim -- and that must stay a `-` rather than becoming a claim on everything diffed.
new_repo
printf 'a\n' > s.txt
git add s.txt > /dev/null 2>&1
git commit -qm base > /dev/null 2>&1
printf 'b\n' > s.txt
git diff s.txt > s.patch
git checkout -- s.txt
CLAUDE_CODE_SESSION_ID="$A" git apply --cached < s.patch
eq "a patch on stdin over-refuses (no filename in argv)" "$(owner_of s.txt)" "-"

# ------------------------- 7. the guard stands down where git refuses its own remedy
# docs/issues/archive/2026-09-02-foreign-index-prescribes-a-remedy-git-refuses.md
#
# The refusal names exactly ONE escape — `git commit -- <path>` — and git rejects that
# form outright during a sequencer stop ("cannot do a partial commit during a
# cherry-pick"), while the bare form being refused is the only one it will accept. A
# guard may refuse; it may not refuse and then name a route git will reject, because the
# caller's only remaining move is `--no-verify`.
#
# Keyed on CHERRY_PICK_HEAD / MERGE_HEAD and NOT on "a rebase is running". Measured
# 2026-09-02: a rebase stopped with rebase-merge/ present and CHERRY_PICK_HEAD absent
# commits by pathspec fine, so the wider test would stand the guard down in a state where
# the prescribed remedy still works.
#
# EVERY case below asserts the path is FOREIGN before calling the guard. Without that the
# hook can exit 0 for entirely the wrong reason — an unmatched log key reads as "all mine"
# and passes silently, which is the false green that cost a probe upstream.
echo "== named route attributes a path by WRITE when the record shows a peer wrote it"
# docs/boxes/quality/bugs/2026-12-01-staging-a-path-by-name-records-the-stager-as-its-owner-so-a.md
# `git add <peer's untracked file>` used to record the stager as its owner (route `named`),
# and the guard then had nothing to refuse. The recorder now asks usage.db whether another
# session wrote the path through a codescout tool since its last commit, and if the stager
# did not, records THAT session with route `named-foreign`.
#
# Every "kept as named" case below is an input the legacy rule already handled, so each one
# passes on unchanged code. Their evidence is the mutations that make them fail, not this
# run; the cases that go RED on unchanged code are 1, 4b, 5a, 7, 10 and 15.
C="cccccccc-2222-2222-2222-cccccccccccc"
add_as() { CODESCOUT_USAGE_DB="$DB" CLAUDE_CODE_SESSION_ID="$1" git add -- "${@:2}"; }
DB="$(mktemp -u "${TMPDIR:-/tmp}/usage-XXXXXX.db")"

# 1. the reproduced bug, and the guard's side of it.
new_repo; mkdb "$DB"
echo "peer is mid-write" > f.txt
wrote "$DB" "$B" edit_file '{"action":"edit","path":"f.txt","new_string":"x"}'
add_as "$A" f.txt
eq "1: staging a path a peer wrote records the PEER as owner" "$(owner_of f.txt)" "$B"
eq "1: and says why" "$(route_of f.txt)" "named-foreign"
out="$(guard "$A")"
has "1: the stager's bare commit is refused" "$out" "EXIT=1"
has "1: the refusal names the writer" "$out" "$B"
has "1: and says the attribution is by write, not by staging" "$out" "ATTRIBUTED BY WRITE"
# What the refusal sends the stager to do, and what it says was examined: a stager whose staged diff is
# their own change has to be told the row can be stale and how to ask again, and a reader has to be told
# the window and the closing rule the lookup used, not left to assume "ever".
has "1: names what the lookup examined" "$out" "WHAT WAS EXAMINED"
has "1: and how a stale row is asked again" "$out" "asks the record again"
has "1: and that re-adding a pair still staged does not" "$out" "still staged"
has "1: the writer may commit it" "$(guard "$B")" "EXIT=0"
# 15. the row is a fact about the pair and survives an unrelated stage.
echo o > other.txt
add_as "$A" other.txt
eq "15: a later unrelated add leaves the foreign row's owner" "$(owner_of f.txt)" "$B"
eq "15: and its route" "$(route_of f.txt)" "named-foreign"
rm -rf "$T"

# 2. the stager wrote it too: a mixed file is not refused, which is the entry-grain case this
# lookup cannot separate and must not over-refuse.
new_repo; mkdb "$DB"
echo mixed > f.txt
wrote "$DB" "$B" edit_file '{"action":"edit","path":"f.txt"}'
wrote "$DB" "$A" edit_file '{"action":"edit","path":"f.txt"}'
add_as "$A" f.txt
eq "2: a path BOTH sessions wrote stays the stager's" "$(owner_of f.txt)" "$A"
eq "2: on the legacy route" "$(route_of f.txt)" "named"
rm -rf "$T"

# 3. control: no record at all is the old behaviour exactly.
new_repo; mkdb "$DB"
echo mine > f.txt
add_as "$A" f.txt
eq "3: no write on record keeps the legacy claim" "$(owner_of f.txt)" "$A"
eq "3: and the legacy route" "$(route_of f.txt)" "named"
rm -rf "$T"

# Codex stagers. The owner column is a cross-script contract: bare id for Claude, `codex:<id>`
# for Codex, `-` when identity is missing or conflicting. usage.db stores BARE ids for both hosts.
U="dddddddd-4444-4444-4444-dddddddddddd"
V="eeeeeeee-5555-5555-5555-eeeeeeeeeeee"
add_codex() { env -u CLAUDE_CODE_SESSION_ID CODESCOUT_USAGE_DB="$DB" CODEX_SESSION_ID="$U" git add -- "$@"; }

new_repo; mkdb "$DB"
echo mine > f.txt
add_codex f.txt
eq "codex_only_stager_is_recorded_qualified: owner" "$(owner_of f.txt)" "codex:$U"
eq "codex_only_stager_is_recorded_qualified: route" "$(route_of f.txt)" "named"
rm -rf "$T"

new_repo; mkdb "$DB"
echo mine > f.txt
wrote "$DB" "$U" edit_file '{"action":"edit","path":"f.txt"}'
add_codex f.txt
eq "codex_own_prior_write_is_not_a_peer: owner" "$(owner_of f.txt)" "codex:$U"
eq "codex_own_prior_write_is_not_a_peer: route" "$(route_of f.txt)" "named"
rm -rf "$T"

new_repo; mkdb "$DB"
echo mine > f.txt
wrote "$DB" "$V/agent1" edit_file '{"action":"edit","path":"f.txt"}'
add_as "$U" f.txt
eq "codex_child_write_attributes_to_root: owner" "$(owner_of f.txt)" "$V"
eq "codex_child_write_attributes_to_root: route" "$(route_of f.txt)" "named-foreign"
rm -rf "$T"

new_repo; mkdb "$DB"
echo mine > f.txt
_err="$(CODESCOUT_USAGE_DB="$DB" CLAUDE_CODE_SESSION_ID="$A" CODEX_SESSION_ID="$U" git add -- f.txt 2>&1 >/dev/null)"
eq "conflicting_identity_records_dash: git add prints nothing on stderr" "$_err" ""
eq "conflicting_identity_records_dash: owner" "$(owner_of f.txt)" "-"
eq "conflicting_identity_records_dash: route" "$(route_of f.txt)" "id-unset"
rm -rf "$T"

# Identity resolution runs python3 (~150 ms). Only a STAGING op reads it, so an index refresh must not
# pay for it. A fake python3 first on PATH counts invocations and forwards to the real one.
PYLOG="$(mktemp "${TMPDIR:-/tmp}/pylog-XXXXXX")"
FAKEBIN="$(mktemp -d "${TMPDIR:-/tmp}/fakebin-XXXXXX")"
REALPY=""  # a real interpreter, not a pyenv shim (a shim re-enters PATH and so would call the fake again)
for _p in /usr/bin/python3 /usr/local/bin/python3; do [ -x "$_p" ] && { REALPY="$_p"; break; }; done
printf '#!/bin/sh\necho call >> "%s"\nexec "%s" "$@"\n' "$PYLOG" "$REALPY" > "$FAKEBIN/python3"
chmod +x "$FAKEBIN/python3"
new_repo; mkdb "$DB"
echo base > f.txt; git add f.txt; git commit -qm base
echo new > g.txt
CODESCOUT_USAGE_DB="$DB" CLAUDE_CODE_SESSION_ID="$A" git add -- g.txt
: > "$PYLOG"; rm -f .git/session-stage-log
# `reset` is not a staging verb (staging_op: add rm mv restore apply update-index stash), yet it writes the index.
PATH="$FAKEBIN:$PATH" CODESCOUT_USAGE_DB="$DB" CLAUDE_CODE_SESSION_ID="$A" git reset -q -- g.txt
eq "non_staging_index_write_does_not_resolve_identity" "$(wc -l < "$PYLOG" | tr -d ' ')" "0"
[ -f .git/session-stage-log ] && ok "non_staging_index_write: the hook did fire" || no "non_staging_index_write: the hook did fire" "no stage log written"
: > "$PYLOG"
PATH="$FAKEBIN:$PATH" CODESCOUT_USAGE_DB="$DB" CLAUDE_CODE_SESSION_ID="$A" git add -- g.txt
[ "$(wc -l < "$PYLOG" | tr -d ' ')" -ge 1 ] && ok "staging_op_resolves_identity" || no "staging_op_resolves_identity" "python3 never ran"
eq "staging_op_resolves_identity: owner" "$(owner_of g.txt)" "$A"
rm -rf "$T" "$FAKEBIN" "$PYLOG"

# The foreign-index guard reads that owner column. It resolves `me` through publish_identity and
# compares with publish_principal_equal, so a Codex session classifies as a Claude one does, and a
# row written before the upgrade (a BARE owner) still matches the same id under Codex.
# `classify_as_codex` prints the raw `--classify` lines then `EXIT=<n>`; stderr is merged.
classify_as_codex() {
    env -u GIT_INDEX_FILE -u CLAUDE_CODE_SESSION_ID CODEX_SESSION_ID="$1" \
        bash "$SRC/pre-commit-foreign-index.sh" --classify 2>&1
    echo "EXIT=$?"
}

new_repo; mkdb "$DB"
echo mine > f.txt
add_codex f.txt
eq "codex_only_own_staged_is_mine" "$(classify_as_codex "$U")" "$(printf 'mine\tcodex:%s\tf.txt\nEXIT=0' "$U")"
rm -rf "$T"

new_repo; mkdb "$DB"
echo theirs > g.txt
add_as "$B" g.txt
eq "claude_peer_staged_is_theirs_with_bare_owner" "$(classify_as_codex "$U")" "$(printf 'theirs\t%s\tg.txt\nEXIT=0' "$B")"
rm -rf "$T"

# The raw Claude `--classify` line is the contract commit-mine parses: `mine<TAB><bare id><TAB><path>`.
new_repo; mkdb "$DB"
echo mine > f.txt
add_as "$A" f.txt
eq "claude_classify_raw_line_is_bare_id" \
    "$(env -u GIT_INDEX_FILE -u CODEX_SESSION_ID CLAUDE_CODE_SESSION_ID="$A" bash "$SRC/pre-commit-foreign-index.sh" --classify 2>&1; echo "EXIT=$?")" \
    "$(printf 'mine\t%s\tf.txt\nEXIT=0' "$A")"
# A warning on the resolver's stderr (a Python startup notice) must never be adopted as the identity.
NOISY="$(mktemp -d "${TMPDIR:-/tmp}/noisy-py-XXXXXX")"
printf '#!/bin/sh\n"%s" "$@"\nrc=$?\necho "python3: shutdown warning that is not an identity" >&2\nexit $rc\n' "$REALPY" > "$NOISY/python3"
chmod +x "$NOISY/python3"
eq "classify_ignores_resolver_stderr: owner is the id, not the warning" \
    "$(env -u GIT_INDEX_FILE -u CODEX_SESSION_ID PATH="$NOISY:$PATH" CLAUDE_CODE_SESSION_ID="$A" bash "$SRC/pre-commit-foreign-index.sh" --classify 2>/dev/null; echo "EXIT=$?")" \
    "$(printf 'mine\t%s\tf.txt\nEXIT=0' "$A")"
rm -rf "$NOISY"
rm -rf "$T"

# A missing helper in the hook: owner `-`, and the git command stays silent and succeeds.
NOHELP="$(mktemp -d "${TMPDIR:-/tmp}/nohelper-XXXXXX")"
cp "$SRC/post-index-change-stage-log.sh" "$NOHELP/post-index-change-stage-log.sh"
new_repo; mkdb "$DB"
printf '#!/usr/bin/env bash\nexec "%s/post-index-change-stage-log.sh" "$@"\n' "$NOHELP" > .git/hooks/post-index-change
echo mine > f.txt
_err="$(CODESCOUT_USAGE_DB="$DB" CLAUDE_CODE_SESSION_ID="$A" git add -- f.txt 2>&1 >/dev/null)"; _rc=$?
eq "missing_helper_hook: git add succeeds" "$_rc" "0"
eq "missing_helper_hook: nothing on stderr" "$_err" ""
eq "missing_helper_hook: owner is -" "$(owner_of f.txt)" "-"
rm -rf "$T" "$NOHELP"

new_repo; mkdb "$DB"
echo mine > f.txt
add_as "$U" f.txt
eq "pre_upgrade_bare_owner_row_matches_codex_self: row is bare" "$(owner_of f.txt)" "$U"
eq "pre_upgrade_bare_owner_row_matches_codex_self" "$(classify_as_codex "$U")" "$(printf 'mine\tcodex:%s\tf.txt\nEXIT=0' "$U")"
rm -rf "$T"

new_repo; mkdb "$DB"
echo theirs > g.txt
add_as "$B" g.txt
out="$(env -u GIT_INDEX_FILE CLAUDE_CODE_SESSION_ID="$A" CODEX_SESSION_ID="$U" \
    bash "$SRC/pre-commit-foreign-index.sh" 2>&1 >/dev/null; echo "EXIT=$?")"
has "conflicting_is_silent_with_stderr_note: exit 0" "$out" "EXIT=0"
has "conflicting_is_silent_with_stderr_note: names CLAUDE_CODE_SESSION_ID" "$out" "CLAUDE_CODE_SESSION_ID"
has "conflicting_is_silent_with_stderr_note: names CODEX_SESSION_ID" "$out" "CODEX_SESSION_ID"
eq "conflicting_is_silent_with_stderr_note: one stderr line" "$(printf '%s\n' "$out" | grep -vc '^EXIT=')" "1"
eq "conflicting_is_silent_with_stderr_note: stdout empty" \
    "$(env -u GIT_INDEX_FILE CLAUDE_CODE_SESSION_ID="$A" CODEX_SESSION_ID="$U" bash "$SRC/pre-commit-foreign-index.sh" 2>/dev/null)" ""
out="$(env -u GIT_INDEX_FILE CLAUDE_CODE_SESSION_ID="$A" CODEX_SESSION_ID="$U" \
    bash "$SRC/pre-commit-foreign-index.sh" --classify 2>&1 >/dev/null; echo "EXIT=$?")"
has "classify_conflicting_exits_2: exit 2" "$out" "EXIT=2"
has "classify_conflicting_exits_2: names CLAUDE_CODE_SESSION_ID" "$out" "CLAUDE_CODE_SESSION_ID"
has "classify_conflicting_exits_2: names CODEX_SESSION_ID" "$out" "CODEX_SESSION_ID"
eq "classify_conflicting_exits_2: one stderr line" "$(printf '%s\n' "$out" | grep -vc '^EXIT=')" "1"
rm -rf "$T"

# The guard's stderr line must name the REAL cause: a conflict, a single invalid id, and a missing or
# broken python3 are three different faults. Exactly one line each, in the form
#   pre-commit-foreign-index: identity not resolved (<resolver's first stderr line | resolver unavailable>), so treated as no identity
BADPY="$(mktemp -d "${TMPDIR:-/tmp}/badpy-XXXXXX")"
printf '#!/bin/sh\nexit 127\n' > "$BADPY/python3"
chmod +x "$BADPY/python3"
new_repo; mkdb "$DB"
echo theirs > g.txt
add_as "$B" g.txt
# $1 = case label, $2 = expected cause substring; remaining args = env assignments for the guard
guard_err() {
    local label="$1" want="$2"
    shift 2
    local err rc
    err="$(env -u GIT_INDEX_FILE -u CLAUDE_CODE_SESSION_ID -u CODEX_SESSION_ID "$@" bash "$SRC/pre-commit-foreign-index.sh" 2>&1 >/dev/null)"
    rc=$?
    eq "$label: exit 0 (a hook never fails the commit)" "$rc" "0"
    eq "$label: one stderr line" "$(printf '%s\n' "$err" | grep -c .)" "1"
    has "$label: says the identity was not resolved" "$err" "pre-commit-foreign-index: identity not resolved ("
    has "$label: names the real cause" "$err" "$want"
    has "$label: and the outcome" "$err" "), so treated as no identity"
}
guard_err "identity_conflict_message" "conflicting context" CLAUDE_CODE_SESSION_ID="$A" CODEX_SESSION_ID="$U"
guard_err "invalid_claude_id_message" "invalid session id a_b" CLAUDE_CODE_SESSION_ID="a_b"
guard_err "invalid_claude_id_message (bad id!)" "invalid session id bad id!" CLAUDE_CODE_SESSION_ID="bad id!"
guard_err "invalid_codex_id_message (a/b)" "invalid session id a/b" CODEX_SESSION_ID="a/b"
guard_err "broken_python3_message" "resolver unavailable" PATH="$BADPY:$PATH" CLAUDE_CODE_SESSION_ID="$A"
out="$(env -u GIT_INDEX_FILE -u CODEX_SESSION_ID CLAUDE_CODE_SESSION_ID="a_b" bash "$SRC/pre-commit-foreign-index.sh" --classify 2>&1 >/dev/null; echo "EXIT=$?")"
has "classify_invalid_id: exit 2" "$out" "EXIT=2"
has "classify_invalid_id: names the cause" "$out" "invalid session id a_b"
eq "classify_invalid_id: one stderr line" "$(printf '%s\n' "$out" | grep -vc '^EXIT=')" "1"
out="$(env -u GIT_INDEX_FILE -u CLAUDE_CODE_SESSION_ID -u CODEX_SESSION_ID -u CODESCOUT_CONTEXT_FILE \
    bash "$SRC/pre-commit-foreign-index.sh" --classify 2>&1 >/dev/null; echo "EXIT=$?")"
has "classify_missing_identity_names_context_file" "$out" "CODESCOUT_CONTEXT_FILE"
has "classify_missing_identity_names_both_variables: claude" "$out" "CLAUDE_CODE_SESSION_ID"
has "classify_missing_identity_names_both_variables: codex" "$out" "CODEX_SESSION_ID"
has "classify_missing_identity_names_the_agy_variable" "$out" "ANTIGRAVITY_CONVERSATION_ID"
rm -rf "$T"

# A Codex owner cannot be looked up: resolve_session reads only the Claude registry, so the refusal must
# not call a Codex peer a "dead incarnation" or send the reader to a `codex:<id>.jsonl` that cannot exist.
new_repo; mkdb "$DB"
echo theirs > g.txt
add_codex g.txt
out="$(guard "$A")"
has "codex_peer_owner_refusal: refused" "$out" "EXIT=1"
has "codex_peer_owner_refusal: names the owner qualified" "$out" "codex:$U"
has "codex_peer_owner_refusal: liveness not checked" "$out" "Codex session — liveness not checked (the registry is Claude-only)"
hasnt "codex_peer_owner_refusal: not called dead" "$out" "NOT LIVE"
hasnt "codex_peer_owner_refusal: no jsonl hint" "$out" ".jsonl"
rm -rf "$T"
new_repo; mkdb "$DB"
echo theirs > g.txt
add_as "$B" g.txt
out="$(guard "$A")"
has "claude_peer_owner_refusal_unchanged: NOT LIVE text" "$out" "NOT LIVE"
has "claude_peer_owner_refusal_unchanged: jsonl hint" "$out" "$B.jsonl"
rm -rf "$T" "$BADPY"

# 4. liveness: a write is live until its OWN writer commits the path after it. Rows carry
# explicit times so no case depends on two events landing in different seconds.
hrs() { date -u -d "$1" '+%Y-%m-%d %H:%M:%S.000'; }
giso() { date -u -d "$1" '+%Y-%m-%dT%H:%M:%SZ'; }
commit_as() { # commit_as <sid> <path> [committer date]: a commit whose Session-Id trailer names <sid>
    git add -- "$2" && env ${3:+"GIT_COMMITTER_DATE=$3"} git commit -q -m "touch $2" -m "Session-Id: $1"
}
new_repo; mkdb "$DB"
echo v1 > g.txt; git add g.txt; git commit -qm g
echo v2 > g.txt
wrote "$DB" "$B" edit_file '{"action":"edit","path":"g.txt"}' success "$(hrs '1 hour ago')"
commit_as "$B" g.txt
echo v3 > g.txt
add_as "$A" g.txt
eq "4a: a peer's write is not live once the PEER has committed the path since" "$(owner_of g.txt)" "$A"
git reset -q -- g.txt
wrote "$DB" "$B" edit_file '{"action":"edit","path":"g.txt"}' success "$(hrs '1 hour')"
add_as "$A" g.txt
eq "4b: the same peer writing AFTER that commit is live again" "$(owner_of g.txt)" "$B"
rm -rf "$T"

# 4d. A Codex writer's commit carries `Session-Id: codex:<id>` (prepare-commit-msg-session-id.sh) while
# usage.db stores the BARE id, so the closing lookup must strip the qualifier or a Codex writer's own
# commit never closes its write.
new_repo; mkdb "$DB"
echo base > f.txt; git add f.txt; git commit -qm base
wrote "$DB" "$U" edit_file '{"action":"edit","path":"f.txt","new_string":"codexline"}' success "$(hrs '2 hours ago')"
echo codexline > f.txt
commit_as "codex:$U" f.txt "$(giso '90 minutes ago')"
echo bline > f.txt
commit_as "$B" f.txt "$(giso '60 minutes ago')"
echo aline > f.txt
add_as "$A" f.txt
eq "codex_own_commit_closes_its_write: owner" "$(owner_of f.txt)" "$A"
eq "codex_own_commit_closes_its_write: route" "$(route_of f.txt)" "named"
rm -rf "$T"

# R7-5: a Codex stager whose own subagent wrote the path is not a peer (the child row names the parent).
new_repo; mkdb "$DB"
echo mine > f.txt
wrote "$DB" "$U/agent1" edit_file '{"action":"edit","path":"f.txt"}'
add_codex f.txt
eq "codex_stager_own_child_row_is_named: owner" "$(owner_of f.txt)" "codex:$U"
eq "codex_stager_own_child_row_is_named: route" "$(route_of f.txt)" "named"
rm -rf "$T"

# 4c. the case the old commit-time bound got wrong, from a measured tracker: B wrote, then a
# DIFFERENT session committed the file from a blob that predates B's write, so B's lines are
# still uncommitted. Someone else's commit must not clear B.
new_repo; mkdb "$DB"
echo v1 > g.txt; git add g.txt; git commit -qm g
echo v2 > g.txt
wrote "$DB" "$B" edit_file '{"action":"edit","path":"g.txt"}' success "$(hrs '1 hour ago')"
echo v1-and-more > g.txt
commit_as "$C" g.txt
echo v3 > g.txt
add_as "$A" g.txt
eq "4c: a third session's commit does not clear a peer's still-uncommitted write" "$(owner_of g.txt)" "$B"
rm -rf "$T"

# 4d. the stager's own earlier write, since committed, is no claim on the file: staging the
# path again because a PEER has since written it must name the peer.
new_repo; mkdb "$DB"
echo v1 > g.txt; git add g.txt; git commit -qm g
echo v2 > g.txt
wrote "$DB" "$A" edit_file '{"action":"edit","path":"g.txt"}' success "$(hrs '2 hours ago')"
commit_as "$A" g.txt
echo v3 > g.txt
wrote "$DB" "$B" edit_file '{"action":"edit","path":"g.txt"}' success "$(hrs '1 hour')"
add_as "$A" g.txt
eq "4d: the stager's own write, already committed by the stager, is not live" "$(owner_of g.txt)" "$B"
rm -rf "$T"

# 4e. the lookback: a write older than three days is out of reach, however uncommitted.
new_repo; mkdb "$DB"
echo f > f.txt
wrote "$DB" "$B" edit_file '{"action":"edit","path":"f.txt"}' success "$(hrs '4 days ago')"
add_as "$A" f.txt
eq "4e: a write older than the lookback is not seen" "$(owner_of f.txt)" "$A"
rm -rf "$T"

# 4f. a session that commits the path more than once is judged by its NEWEST commit: B commits,
# then writes, then commits again, so the write is cleared by the second commit, not kept live
# by the first.
new_repo; mkdb "$DB"
echo v1 > g.txt; git add g.txt; git commit -qm g
echo v2 > g.txt; commit_as "$B" g.txt "$(giso '3 hours ago')"
wrote "$DB" "$B" edit_file '{"action":"edit","path":"g.txt"}' success "$(hrs '2 hours ago')"
echo v3 > g.txt; commit_as "$B" g.txt "$(giso '1 hour ago')"
echo v4 > g.txt
add_as "$A" g.txt
eq "4f: a write is cleared by its writer's newest commit, not held live by an older one" "$(owner_of g.txt)" "$A"
rm -rf "$T"

# 4g. one commit may name several sessions, and each is taken as having committed.
new_repo; mkdb "$DB"
echo v1 > g.txt; git add g.txt; git commit -qm g
echo v2 > g.txt
wrote "$DB" "$B" edit_file '{"action":"edit","path":"g.txt"}' success "$(hrs '1 hour ago')"
git add g.txt && git commit -q -m "joint" --trailer "Session-Id: $C" --trailer "Session-Id: $B"
echo v3 > g.txt
add_as "$A" g.txt
eq "4g: a commit naming two sessions clears both" "$(owner_of g.txt)" "$A"

# 5. doc writes carry the artifact id (first 16 hex of sha256 of the absolute path).
new_repo; mkdb "$DB"
echo h > h.txt; echo i > i.txt
hid="$(printf '%s' "$(git rev-parse --show-toplevel)/h.txt" | sha256sum | cut -c1-16)"
iid="$(printf '%s' "$(git rev-parse --show-toplevel)/i.txt" | sha256sum | cut -c1-16)"
wrote "$DB" "$B" doc "{\"action\":\"update\",\"id\":\"$hid\",\"patch\":{}}"
wrote "$DB" "$B" doc "{\"action\":\"find\",\"id\":\"$iid\"}"
add_as "$A" h.txt i.txt
eq "5a: a doc update by id is a write to that path" "$(owner_of h.txt)" "$B"
eq "5b: a doc READ of an id is not" "$(owner_of i.txt)" "$A"
rm -rf "$T"

# 6. a refused or failed call wrote nothing.
new_repo; mkdb "$DB"
echo f > f.txt
wrote "$DB" "$B" edit_file '{"action":"edit","path":"f.txt"}' recoverable_error
add_as "$A" f.txt
eq "6: a write that did not succeed is ignored" "$(owner_of f.txt)" "$A"
rm -rf "$T"

# 7. two other writers: the most recent one is named.
new_repo; mkdb "$DB"
echo f > f.txt
wrote "$DB" "$B" edit_file '{"action":"edit","path":"f.txt"}'
wrote "$DB" "$C" edit_file '{"action":"edit","path":"f.txt"}'
add_as "$A" f.txt
eq "7: with two other writers the newest is the owner" "$(owner_of f.txt)" "$C"
rm -rf "$T"

# 8-9. the match is exact: `_` is not a wildcard and a longer path is not this one.
new_repo; mkdb "$DB"
echo a > axb.txt; echo k > k.txt
wrote "$DB" "$B" edit_file '{"action":"edit","path":"a_b.txt"}'
wrote "$DB" "$B" edit_file '{"action":"edit","path":"k.txt.bak"}'
add_as "$A" axb.txt k.txt
eq "8: a_b.txt (underscore) does not match axb.txt" "$(owner_of axb.txt)" "$A"
eq "9: k.txt.bak does not match k.txt" "$(owner_of k.txt)" "$A"
rm -rf "$T"

# 10. an absolute `path` argument names the same file.
new_repo; mkdb "$DB"
echo f > f.txt
wrote "$DB" "$B" edit_file "{\"action\":\"edit\",\"path\":\"$(git rev-parse --show-toplevel)/f.txt\"}"
add_as "$A" f.txt
eq "10: an absolute path argument matches" "$(owner_of f.txt)" "$B"
rm -rf "$T"

# 11. every failure to read the record falls back to the legacy claim.
new_repo
echo f > f.txt
CODESCOUT_USAGE_DB=/nonexistent/usage.db CLAUDE_CODE_SESSION_ID="$A" git add -- f.txt
eq "11a: an absent database keeps the legacy claim" "$(owner_of f.txt)" "$A"
git reset -q -- f.txt
echo "this is not a database" > "$DB"
add_as "$A" f.txt
eq "11b: an unreadable database keeps the legacy claim" "$(owner_of f.txt)" "$A"
rm -rf "$T"

# 12. a blanket add never consults the record: it names no path to ask about.
new_repo; mkdb "$DB"
echo f > f.txt
wrote "$DB" "$B" edit_file '{"action":"edit","path":"f.txt"}'
CODESCOUT_USAGE_DB="$DB" CLAUDE_CODE_SESSION_ID="$A" git add .
eq "12: a blanket add still records unnamed" "$(route_of f.txt)" "unnamed"
rm -rf "$T"

# 13. only writing tools count.
new_repo; mkdb "$DB"
echo f > f.txt
wrote "$DB" "$B" read_file '{"path":"f.txt"}'
add_as "$A" f.txt
eq "13: a peer's READ of the path is not a write" "$(owner_of f.txt)" "$A"
rm -rf "$T"

# 14. the lookback is bounded: a write more than 50000 calls ago is out of reach, so the
# lookup stays cheap on a table that only grows.
new_repo; mkdb "$DB"
echo f > f.txt
wrote "$DB" "$B" edit_file '{"action":"edit","path":"f.txt"}'
sqlite3 "$DB" "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<50001) INSERT INTO tool_calls(tool_name, called_at, outcome, cc_session_id, input_json) SELECT 'grep', strftime('%Y-%m-%d %H:%M:%f','now'), 'success', 'zz', '{}' FROM n;"
add_as "$A" f.txt
eq "14: a write older than the lookback window is not seen" "$(owner_of f.txt)" "$A"
rm -rf "$T" "$DB"

# 16-17. every writing tool counts, one case each: a tool dropped from the list is a hole the
# edit_file cases above cannot see.
new_repo; mkdb "$DB"
echo c > c.txt; echo d > d.txt
wrote "$DB" "$B" create_file '{"path":"c.txt","content":"x"}'
wrote "$DB" "$B" edit_code '{"action":"replace","path":"d.txt","symbol":"s","body":"x"}'
add_as "$A" c.txt d.txt
eq "16: a create_file by a peer is a write" "$(owner_of c.txt)" "$B"
eq "17: an edit_code by a peer is a write" "$(owner_of d.txt)" "$B"
rm -rf "$T" "$DB"

# 5c. every id-bearing doc action that writes, one case each (5a covers `update`).
new_repo; mkdb "$DB"
for act in append_entry update_entry move delete; do
    echo x > "doc-$act.txt"
    did="$(printf '%s' "$(git rev-parse --show-toplevel)/doc-$act.txt" | sha256sum | cut -c1-16)"
    wrote "$DB" "$B" doc "{\"action\":\"$act\",\"id\":\"$did\"}"
done
add_as "$A" doc-append_entry.txt doc-update_entry.txt doc-move.txt doc-delete.txt
for act in append_entry update_entry move delete; do
    eq "5c: doc $act by id is a write to that path" "$(owner_of "doc-$act.txt")" "$B"
done
rm -rf "$T" "$DB"

# 5d. the same actions through the door (`codescout call doc`) are writes too: the door records them as
# `call:doc` rows (residual 3389c40b). A door READ by the same id is not.
new_repo; mkdb "$DB"
for act in update append_entry update_entry move delete get; do
    echo x > "door-$act.txt"
    did="$(printf '%s' "$(git rev-parse --show-toplevel)/door-$act.txt" | sha256sum | cut -c1-16)"
    wrote "$DB" "$B" call:doc "{\"action\":\"$act\",\"id\":\"$did\"}"
done
add_as "$A" door-update.txt door-append_entry.txt door-update_entry.txt door-move.txt door-delete.txt door-get.txt
for act in update append_entry update_entry move delete; do
    eq "5d: door doc $act by id is a write to that path" "$(owner_of "door-$act.txt")" "$B"
done
eq "5d: a door get by id is not a write" "$(owner_of door-get.txt)" "$A"
rm -rf "$T" "$DB"

# 18. a database another process holds locked must not stall or fail the add: the answer is
# a refinement of `named`, so being unable to refine returns the old claim.
new_repo; mkdb "$DB"
echo f > f.txt
wrote "$DB" "$B" edit_file '{"action":"edit","path":"f.txt"}'
{ echo "BEGIN EXCLUSIVE;"; sleep 2; } | sqlite3 "$DB" >/dev/null 2>&1 &
sleep 0.5
_t0=$SECONDS
add_as "$A" f.txt
_took=$((SECONDS - _t0))
wait
eq "18: a locked database keeps the legacy claim" "$(owner_of f.txt)" "$A"
[ "$_took" -le 1 ] && ok "18: and the add did not wait on the lock" || no "18: and the add did not wait on the lock" "took ${_took}s"
rm -rf "$T" "$DB"

# 19. a path quoted inside an edit's TEXT is not a write to that path. The record is read as JSON by
# its top-level `path`, so a peer editing another file whose body mentions "path":"f.txt" (as a
# bug file about this lookup does) is not named as f.txt's writer.
new_repo; mkdb "$DB"
echo f > f.txt
wrote "$DB" "$B" edit_file '{"action":"edit","path":"other.txt","new_string":"{\"path\":\"f.txt\"}"}'
add_as "$A" f.txt
eq "19: a path quoted in another file's edit text is not a write to it" "$(owner_of f.txt)" "$A"
rm -rf "$T" "$DB"

# 19b. a bulk add reads the call log ONCE, not once per named path. Each lookup ran a query over the
# last 50000 rows, so 100 named paths took 24 s on a real log (a migration names 1226). A `sqlite3`
# shim counts the calls: the column check and the one batch query, and two more for the one path a
# peer wrote (`write_in_head` and `write_absent_from_index` each read the write's text): four, not
# 62 as one query per path ran.
# mutation: `foreign_writer` queries per path again (30 paths then run 30 or more queries), or the
# batch drops the `want` join (the writer's row is not found).
new_repo; mkdb "$DB"
for _i in $(seq 1 30); do echo "$_i" > "bulk$_i.txt"; done
wrote "$DB" "$B" edit_file '{"action":"edit","path":"bulk7.txt"}'
_shim="$(mktemp -d)"
_real_sqlite="$(command -v sqlite3)"
printf '#!/usr/bin/env bash\necho x >> "%s/calls"\nexec "%s" "$@"\n' "$_shim" "$_real_sqlite" > "$_shim/sqlite3"
chmod +x "$_shim/sqlite3"
PATH="$_shim:$PATH" add_as "$A" $(for _i in $(seq 1 30); do printf 'bulk%s.txt ' "$_i"; done)
_calls="$(wc -l < "$_shim/calls" 2>/dev/null || echo 0)"
[ "$_calls" -le 4 ] && ok "19b: 30 named paths read the call log in at most 4 sqlite3 runs" || no "19b: 30 named paths read the call log in at most 4 sqlite3 runs" "ran sqlite3 $_calls times"
eq "19b: the writer's row of one path of the batch is still found" "$(owner_of bulk7.txt)" "$B"
eq "19b: a path of the batch nobody else wrote is still the stager's" "$(owner_of bulk8.txt)" "$A"
rm -rf "$T" "$DB" "$_shim"

# 20. one malformed row must not blind the lookup to the valid ones: SQLite raises on the first
# malformed JSON it evaluates, which would fail the whole query and silently fall back to the
# legacy claim for every path. The malformed row is NEWER than the valid one on purpose: rows are
# read newest first, so the error arrives before any row has been printed. With the valid row
# newer the CLI prints it first and the error costs nothing, which is how this case once passed
# under the very mutation it exists to kill.
new_repo; mkdb "$DB"
echo f > f.txt
wrote "$DB" "$B" edit_file '{"action":"edit","path":"f.txt"}'
wrote "$DB" "$C" edit_file 'this is not json'
add_as "$A" f.txt
eq "20: a malformed row beside a valid one does not hide the valid one" "$(owner_of f.txt)" "$B"
rm -rf "$T" "$DB"

# 21. a doc move writes its DESTINATION, whose own id appears in no call: the id a move carries
# is the source's, so only `new_rel_path` names the file. A move to another path is not a write
# to this one.
new_repo; mkdb "$DB"
mkdir -p archive; echo moved > archive/m.txt; echo other > archive/n.txt
oid="$(printf '%s' "$(git rev-parse --show-toplevel)/m.txt" | sha256sum | cut -c1-16)"
wrote "$DB" "$B" doc "{\"action\":\"move\",\"id\":\"$oid\",\"new_rel_path\":\"archive/m.txt\"}"
add_as "$A" archive/m.txt archive/n.txt
eq "21a: a doc move's destination is attributed to the mover" "$(owner_of archive/m.txt)" "$B"
eq "21b: a path the move did not name is not" "$(owner_of archive/n.txt)" "$A"
rm -rf "$T" "$DB"

# 22. usage.db files a SUBAGENT's calls under `<parent session id>/<agent id>` (a third of the rows of
# a three-day window, measured 2026-10-01), while the stager's CLAUDE_CODE_SESSION_ID and every
# commit's Session-Id trailer name the PARENT alone. Read whole, the composite never equals the
# stager, so a session's own subagent's file was named as a PEER's (and its owner column held a
# string nobody can be asked), and never matched a trailer, so its writer's own commit could not
# clear it. The agent suffix is stripped on read; the parent is the only party that can answer or commit.
# Red on unchanged code: 22a's owner, 22b (both assertions), 22c, 22d. 22a's ROUTE assertion passes on
# unchanged code and rests on mutation.
AG="a0b1c2d3e4f5a6b7c"
new_repo; mkdb "$DB"
echo f > f.txt
wrote "$DB" "$B/$AG" edit_file '{"action":"edit","path":"f.txt"}'
add_as "$A" f.txt
eq "22a: a peer's SUBAGENT write names the peer's session, not the agent" "$(owner_of f.txt)" "$B"
eq "22a: on the by-write route" "$(route_of f.txt)" "named-foreign"
rm -rf "$T"

new_repo; mkdb "$DB"
echo f > f.txt
wrote "$DB" "$A/$AG" edit_file '{"action":"edit","path":"f.txt"}'
add_as "$A" f.txt
eq "22b: the stager's OWN subagent wrote it: the stager's, not a peer's" "$(owner_of f.txt)" "$A"
eq "22b: on the legacy route" "$(route_of f.txt)" "named"
rm -rf "$T"

# 22c. the parent's commit clears its subagent's write, as it clears its own: the trailer names
# the parent. Mirrors 4a with the writer filed the way the real table files it.
new_repo; mkdb "$DB"
echo v1 > g.txt; git add g.txt; git commit -qm g
echo v2 > g.txt
wrote "$DB" "$B/$AG" edit_file '{"action":"edit","path":"g.txt"}' success "$(hrs '1 hour ago')"
commit_as "$B" g.txt
echo v3 > g.txt
add_as "$A" g.txt
eq "22c: the parent's commit clears its subagent's earlier write" "$(owner_of g.txt)" "$A"
rm -rf "$T"

# 22d. a peer's parent and subagent both wrote it: one writer, named once and by its parent.
new_repo; mkdb "$DB"
echo f > f.txt
wrote "$DB" "$B" edit_file '{"action":"edit","path":"f.txt"}'
wrote "$DB" "$B/$AG" edit_file '{"action":"edit","path":"f.txt"}'
add_as "$A" f.txt
eq "22d: a peer and its subagent are one writer, named by the peer's session" "$(owner_of f.txt)" "$B"
rm -rf "$T" "$DB"

# 23. `doc(create)` writes a NEW file and addresses it by `rel_path`: the artifact has no id until the
# call returns, so the id clause cannot see it, and the bug files and trackers sessions file are
# mostly created this way. A `doc` READ may carry the same key (`find` takes `rel_path` as a
# shorthand), so only the `create` action counts. Red on unchanged code: 23a. 23b and 23c pass on
# unchanged code, so their evidence is the mutations that make them fail.
new_repo; mkdb "$DB"
echo c > c.txt; echo d > d.txt; echo e > e.txt
wrote "$DB" "$B" doc '{"action":"create","kind":"bug","rel_path":"c.txt","title":"t"}'
wrote "$DB" "$B" doc '{"action":"create","kind":"bug","rel_path":"elsewhere.txt","title":"t"}'
wrote "$DB" "$B" doc '{"action":"find","rel_path":"e.txt"}'
add_as "$A" c.txt d.txt e.txt
eq "23a: a doc create of this path is a write to it" "$(owner_of c.txt)" "$B"
eq "23b: a create of ANOTHER path is not" "$(owner_of d.txt)" "$A"
eq "23c: a doc READ carrying rel_path is not" "$(owner_of e.txt)" "$A"
rm -rf "$T" "$DB"

# 24. A write is closed when its TEXT is already committed, whoever committed it. The liveness rule of
# case 4 closes a write only when its own writer commits the path, which never happens when a DIFFERENT
# session's commit sweeps the writer's work (a session that ends before committing, a "commit all"):
# the write stayed live for the whole lookback and named a writer whose work was in HEAD. Measured on
# the live ledger 2026-10-01: four entries by one session, committed under another's trailer, named
# that session as the owner of the next stager's two-line change. The opposite direction is case 4c's:
# a commit by anyone is NOT proof the write was taken, since it can carry an older staged blob, so the
# test is the write's own new text, found in HEAD and not already in the version before the write.
LINE="a distinctive sentence the writer put in, longer than sixteen characters"
BUL="- **Status:** a bullet shaped line that begins with a dash and a star"
old() { giso '3 hours ago'; }
# swept_case <tool> <json> <swept|pending>: B wrote <json> an hour ago; in `swept` C then commits the file
# carrying B's text, in `pending` nobody has; then A edits and stages the path by name.
swept_case() {
    new_repo; mkdb "$DB"
    gid="$(printf '%s' "$(git rev-parse --show-toplevel)/g.txt" | sha256sum | cut -c1-16)"
    echo base > g.txt; git add g.txt; GIT_COMMITTER_DATE="$(old)" git commit -qm base
    printf '%s\n%s\n' "$LINE" "$BUL" >> g.txt
    wrote "$DB" "$B" "$1" "${2//GID/$gid}" success "$(hrs '1 hour ago')"
    [ "$3" = swept ] && commit_as "$C" g.txt
    echo mine >> g.txt
    add_as "$A" g.txt
}
# One swept/pending pair per place the writer's text can sit in a call. The `swept` half is the one that
# goes red when extraction is broken (no text found, so nothing closes); the `pending` half guards the
# other direction and passes on unchanged code, so its evidence is the mutation that always closes.
while IFS='|' read -r label tool json; do
    swept_case "$tool" "$json" swept
    eq "24 $label: a write whose text another session committed is closed" "$(owner_of g.txt)" "$A"
    rm -rf "$T"
    swept_case "$tool" "$json" pending
    eq "24 $label: a write whose text is still uncommitted stays live" "$(owner_of g.txt)" "$B"
    rm -rf "$T"
done <<EOF
edit_file new_string|edit_file|{"action":"edit","path":"g.txt","old_string":"base","new_string":"$LINE"}
edit_file edits[]|edit_file|{"path":"g.txt","edits":[{"old_string":"base","new_string":"$LINE"}]}
edit_file edits[] content|edit_file|{"path":"g.txt","edits":[{"heading":"## X","action":"replace","content":"$LINE"}]}
edit_file body|edit_file|{"path":"g.txt","heading":"## X","action":"replace","body":"$LINE"}
edit_file bullet line|edit_file|{"action":"edit","path":"g.txt","new_string":"$BUL"}
edit_code body|edit_code|{"action":"replace","path":"g.txt","symbol":"f","body":"$LINE"}
create_file content|create_file|{"path":"g.txt","content":"$LINE"}
doc append_entry title|doc|{"action":"append_entry","id":"GID","id_prefix":"F","title":"$LINE","body":"x"}
doc append_entry body|doc|{"action":"append_entry","id":"GID","id_prefix":"F","title":"t","body":"$LINE"}
doc update patch.body|doc|{"action":"update","id":"GID","patch":{"body":"$LINE"}}
doc update body_edits content|doc|{"action":"update","id":"GID","patch":{"body_edits":[{"heading":"## X","action":"replace","content":"$LINE"}]}}
doc update body_edits new_string|doc|{"action":"update","id":"GID","patch":{"body_edits":[{"heading":"## X","action":"edit","old_string":"base","new_string":"$LINE"}]}}
doc create body|doc|{"action":"create","kind":"bug","rel_path":"g.txt","body":"$LINE"}
EOF

# 24n. What must NOT close a write, each a way to read "committed" off too little.
# a. no distinctive line: nothing to find, so the lookup cannot say the write landed.
new_repo; mkdb "$DB"
echo base > g.txt; git add g.txt; GIT_COMMITTER_DATE="$(old)" git commit -qm base
echo ok >> g.txt
wrote "$DB" "$B" edit_file '{"action":"edit","path":"g.txt","new_string":"ok"}' success "$(hrs '1 hour ago')"
commit_as "$C" g.txt
echo mine >> g.txt
add_as "$A" g.txt
eq "24n-a: a write with no distinctive line stays live even when its text is in HEAD" "$(owner_of g.txt)" "$B"
rm -rf "$T"
# b. only part of the text landed: every line must.
new_repo; mkdb "$DB"
echo base > g.txt; git add g.txt; GIT_COMMITTER_DATE="$(old)" git commit -qm base
echo "$LINE" >> g.txt
commit_as "$C" g.txt
wrote "$DB" "$B" edit_file "{\"action\":\"edit\",\"path\":\"g.txt\",\"new_string\":\"$LINE\\nthis second line was written and never reached any commit\"}" success "$(hrs '1 hour ago')"
echo mine >> g.txt
add_as "$A" g.txt
eq "24n-b: a write only part of whose text is in HEAD stays live" "$(owner_of g.txt)" "$B"
rm -rf "$T"
# c. the text was ALREADY in the file before the write (a move, a reorder): its presence in HEAD says
# nothing about whether the write landed.
new_repo; mkdb "$DB"
printf 'base\n%s\n' "$LINE" > g.txt; git add g.txt; GIT_COMMITTER_DATE="$(old)" git commit -qm base
wrote "$DB" "$B" edit_file "{\"action\":\"edit\",\"path\":\"g.txt\",\"new_string\":\"$LINE\"}" success "$(hrs '1 hour ago')"
echo mine >> g.txt
add_as "$A" g.txt
eq "24n-c: text already in the version before the write is not evidence it landed" "$(owner_of g.txt)" "$B"
rm -rf "$T"
# d. a path HEAD does not hold has no committed text to find.
new_repo; mkdb "$DB"
echo "$LINE" > g.txt
wrote "$DB" "$B" create_file "{\"path\":\"g.txt\",\"content\":\"$LINE\"}" success "$(hrs '1 hour ago')"
add_as "$A" g.txt
eq "24n-d: a path HEAD does not hold stays the writer's" "$(owner_of g.txt)" "$B"
rm -rf "$T"
# e. the writer's own commit still closes a write whose text is NOT found (case 4a's rule, kept).
new_repo; mkdb "$DB"
echo base > g.txt; git add g.txt; GIT_COMMITTER_DATE="$(old)" git commit -qm base
echo "$LINE" >> g.txt
wrote "$DB" "$B" edit_file "{\"action\":\"edit\",\"path\":\"g.txt\",\"new_string\":\"$LINE\"}" success "$(hrs '1 hour ago')"
echo other > g.txt
commit_as "$B" g.txt
echo mine >> g.txt
add_as "$A" g.txt
eq "24n-e: the writer's own later commit still closes it, text found or not" "$(owner_of g.txt)" "$A"
rm -rf "$T"

# f. only the writer's NEWEST live write is asked, so a writer who kept working in one place and whose
# later edit rewrote the words of an earlier one is still closed once the newest is in HEAD. (Asking
# each row separately leaves this writer live: the first row's line is gone from HEAD.)
LINE2="a second distinctive sentence the same writer put in later on"
new_repo; mkdb "$DB"
echo base > g.txt; git add g.txt; GIT_COMMITTER_DATE="$(old)" git commit -qm base
wrote "$DB" "$B" edit_file "{\"action\":\"edit\",\"path\":\"g.txt\",\"new_string\":\"$LINE\"}" success "$(hrs '2 hours ago')"
wrote "$DB" "$B" edit_file "{\"action\":\"edit\",\"path\":\"g.txt\",\"new_string\":\"$LINE2\"}" success "$(hrs '1 hour ago')"
printf 'base\n%s\n' "$LINE2" > g.txt
commit_as "$C" g.txt
echo mine >> g.txt
add_as "$A" g.txt
eq "24n-f: a later write that rewrote an earlier one's words closes the writer once it is in HEAD" "$(owner_of g.txt)" "$A"
rm -rf "$T"
# g. and the other way: the older write is in HEAD, the NEWEST is not, so the writer is live.
new_repo; mkdb "$DB"
echo base > g.txt; git add g.txt; GIT_COMMITTER_DATE="$(old)" git commit -qm base
wrote "$DB" "$B" edit_file "{\"action\":\"edit\",\"path\":\"g.txt\",\"new_string\":\"$LINE\"}" success "$(hrs '2 hours ago')"
printf 'base\n%s\n' "$LINE" > g.txt
commit_as "$C" g.txt
wrote "$DB" "$B" edit_file "{\"action\":\"edit\",\"path\":\"g.txt\",\"new_string\":\"$LINE2\"}" success "$(hrs '1 hour ago')"
printf '%s\n' "$LINE2" >> g.txt
echo mine >> g.txt
add_as "$A" g.txt
eq "24n-g: an older write in HEAD does not close a writer whose NEWEST write is not" "$(owner_of g.txt)" "$B"
rm -rf "$T"

# h/i. THREE lines are asked, the longest three, and every one must be in HEAD.
H1="the longest of the four lines, which is a fairly long sentence indeed"
H2="the second line in length, a little shorter than the first"
H3="the third line, shorter again"
H4="the fourth short line"
for variant in lacks-fourth lacks-third; do
    new_repo; mkdb "$DB"
    echo base > g.txt; git add g.txt; GIT_COMMITTER_DATE="$(old)" git commit -qm base
    wrote "$DB" "$B" edit_file "{\"action\":\"edit\",\"path\":\"g.txt\",\"new_string\":\"$H1\\n$H2\\n$H3\\n$H4\"}" success "$(hrs '1 hour ago')"
    if [ "$variant" = lacks-fourth ]; then printf 'base\n%s\n%s\n%s\n' "$H1" "$H2" "$H3" > g.txt
    else printf 'base\n%s\n%s\n%s\n' "$H1" "$H2" "$H4" > g.txt; fi
    commit_as "$C" g.txt
    echo mine >> g.txt
    add_as "$A" g.txt
    if [ "$variant" = lacks-fourth ]; then
        eq "24n-h: the fourth-longest line is not asked, so a write whose longest three landed is closed" "$(owner_of g.txt)" "$A"
    else
        eq "24n-i: the third-longest line is asked, so a write missing it stays live" "$(owner_of g.txt)" "$B"
    fi
    rm -rf "$T"
done
# j. a line repeated in the text counts once, or three copies of it would stand in for lines never found.
new_repo; mkdb "$DB"
echo base > g.txt; git add g.txt; GIT_COMMITTER_DATE="$(old)" git commit -qm base
wrote "$DB" "$B" edit_file "{\"action\":\"edit\",\"path\":\"g.txt\",\"new_string\":\"$H1\\n$H1\\n$H1\\n$H2\"}" success "$(hrs '1 hour ago')"
printf 'base\n%s\n' "$H1" > g.txt
commit_as "$C" g.txt
echo mine >> g.txt
add_as "$A" g.txt
eq "24n-j: a repeated line is one line, so the shorter one still has to be found" "$(owner_of g.txt)" "$B"
rm -rf "$T"
# k. whitespace around a line is not part of it: an editor re-indents and strips trailing spaces.
new_repo; mkdb "$DB"
echo base > g.txt; git add g.txt; GIT_COMMITTER_DATE="$(old)" git commit -qm base
wrote "$DB" "$B" edit_file "{\"action\":\"edit\",\"path\":\"g.txt\",\"new_string\":\"    $LINE   \"}" success "$(hrs '1 hour ago')"
printf 'base\n%s\n' "$LINE" > g.txt
commit_as "$C" g.txt
echo mine >> g.txt
add_as "$A" g.txt
eq "24n-k: leading and trailing whitespace does not stop a line being found" "$(owner_of g.txt)" "$A"
rm -rf "$T"
# l. a file whose FIRST commit is the sweep has no earlier version to hold the text, and is closed.
new_repo; mkdb "$DB"
echo base > other.txt; git add other.txt; GIT_COMMITTER_DATE="$(old)" git commit -qm base
echo "$LINE" > g.txt
wrote "$DB" "$B" create_file "{\"path\":\"g.txt\",\"content\":\"$LINE\"}" success "$(hrs '1 hour ago')"
commit_as "$C" g.txt
echo mine >> g.txt
add_as "$A" g.txt
eq "24n-l: a path first committed by the sweeping commit is closed" "$(owner_of g.txt)" "$A"
rm -rf "$T"

# 24h. A stale foreign row heals when the pair is asked again. The recorder keeps a row for a pair that
# left the index ("retained") and drops it when a NAMED add puts the pair back, so the lookup runs again
# with the rule as it now stands. A pair that never left the index keeps its row: unstage it first.
# Built the way the measured one arose: A staged B's pending write (row B), unstaged it, and the text
# reached HEAD by someone else's commit while the working-tree blob stayed the same.
sweep_head() { # commit B's text to HEAD under C's trailer without touching the index or worktree
    bh="$(printf 'base\n%s\n' "$LINE" | git hash-object -w --stdin)"
    tre="$(printf '100644 blob %s\tg.txt\n' "$bh" | git mktree)"
    cm="$(GIT_COMMITTER_DATE="$(giso '30 minutes ago')" git commit-tree "$tre" -p HEAD -m sweep -m "Session-Id: $C")"
    git update-ref HEAD "$cm"
}
stale_repo() {
    new_repo; mkdb "$DB"
    echo base > g.txt; git add g.txt; GIT_COMMITTER_DATE="$(old)" git commit -qm base
    printf '%s\nmine\n' "$LINE" >> g.txt   # `mine` keeps the working-tree blob different from the swept one
    wrote "$DB" "$B" edit_file "{\"action\":\"edit\",\"path\":\"g.txt\",\"new_string\":\"$LINE\"}" success "$(hrs '1 hour ago')"
    add_as "$A" g.txt
}
stale_repo
eq "24h: precondition, B's write is pending so A staging it records B" "$(owner_of g.txt)" "$B"
git reset -q -- g.txt
sweep_head
add_as "$A" g.txt
eq "24h: a pair that left the index is asked again, and B's text is now in HEAD" "$(owner_of g.txt)" "$A"
rm -rf "$T"
stale_repo
sweep_head
add_as "$A" g.txt
eq "24i: a pair still staged keeps its row, which is why the refusal says to unstage first" "$(owner_of g.txt)" "$B"
git reset -q -- g.txt
add_as "$A" g.txt
eq "24i: and unstaging then re-adding by name asks again" "$(owner_of g.txt)" "$A"
rm -rf "$T" "$DB"

# 25. A relative path names a file in the tree the call RAN IN, and `usage.db` records that tree in
# `project_root` (already resolved through the call's own `workspace` pin: 4405 of 4405 rows that carried
# one agreed with it, measured 2026-10-01). A worktree session's edit of `src/x.rs` is a relative `src/x.rs`
# byte-identical to the main checkout's, so the lookup named it as the owner of the main checkout's path
# for three days: 4 of the 18 refusals the lookup would have made over those days named a writer whose rows
# were all in a worktree. Equality, not prefix: a worktree can sit UNDER the checkout's own directory.
# An absolute path and a doc id name this checkout unambiguously and match whatever tree the call ran in.
# A row with no recorded tree (NULL, empty), or a table with no such column, is read as it always was.
WT="/elsewhere/repo.worktrees/feature"
wrote_in() { # wrote_in <root> <sid> <tool> <json>
    wrote "$DB" "$2" "$3" "$4"; in_tree "$DB" "$1"
}
# Red on unchanged code: 25a, 25f-other, 25g-other, 25j, 25k. The rest pass there and rest on mutation.
new_repo; mkdb "$DB"; RT="$(git rev-parse --show-toplevel)"
echo f > f.txt
wrote_in "$WT" "$B" edit_file '{"action":"edit","path":"f.txt"}'
add_as "$A" f.txt
eq "25a: a relative path written in a worktree is not a write to this checkout's path" "$(owner_of f.txt)" "$A"
rm -rf "$T"

new_repo; mkdb "$DB"; RT="$(git rev-parse --show-toplevel)"
echo f > f.txt
wrote_in "$RT" "$B" edit_file '{"action":"edit","path":"f.txt"}'
add_as "$A" f.txt
eq "25b: the same row made in THIS checkout still is" "$(owner_of f.txt)" "$B"
rm -rf "$T"

new_repo; mkdb "$DB"; RT="$(git rev-parse --show-toplevel)"
echo f > f.txt; echo g > g.txt
wrote_in "" "$B" edit_file '{"action":"edit","path":"f.txt"}'
wrote "$DB" "$B" edit_file '{"action":"edit","path":"g.txt"}'
add_as "$A" f.txt g.txt
eq "25c: an empty project_root is read as this checkout" "$(owner_of f.txt)" "$B"
eq "25c: and so is a NULL one, the row of a build that did not fill it" "$(owner_of g.txt)" "$B"
rm -rf "$T"

# 25e. an ABSOLUTE path under this checkout is this checkout's whichever tree the call ran in, and so is
# a doc id (the sha256 of the absolute path).
new_repo; mkdb "$DB"; RT="$(git rev-parse --show-toplevel)"
echo f > f.txt; echo h > h.txt
hid="$(printf '%s' "$RT/h.txt" | sha256sum | cut -c1-16)"
wrote_in "$WT" "$B" edit_file "{\"action\":\"edit\",\"path\":\"$RT/f.txt\"}"
wrote_in "$WT" "$B" doc "{\"action\":\"update\",\"id\":\"$hid\",\"patch\":{}}"
add_as "$A" f.txt h.txt
eq "25e: an absolute path written from another tree is still a write here" "$(owner_of f.txt)" "$B"
eq "25e: and so is a doc id" "$(owner_of h.txt)" "$B"
rm -rf "$T"

# 25f/g. the other two relative spellings: a doc create's `rel_path` and a move's `new_rel_path`.
new_repo; mkdb "$DB"; RT="$(git rev-parse --show-toplevel)"
echo c1 > c1.txt; echo c2 > c2.txt; echo m1 > m1.txt; echo m2 > m2.txt
wrote_in "$WT" "$B" doc '{"action":"create","kind":"bug","rel_path":"c1.txt","title":"t"}'
wrote_in "$RT" "$B" doc '{"action":"create","kind":"bug","rel_path":"c2.txt","title":"t"}'
wrote_in "$WT" "$B" doc '{"action":"move","id":"0000000000000000","new_rel_path":"m1.txt"}'
wrote_in "$RT" "$B" doc '{"action":"move","id":"0000000000000000","new_rel_path":"m2.txt"}'
add_as "$A" c1.txt c2.txt m1.txt m2.txt
eq "25f-other: a doc create made in a worktree is not a write here" "$(owner_of c1.txt)" "$A"
eq "25f-this: one made in this checkout is" "$(owner_of c2.txt)" "$B"
eq "25g-other: a move into a path, made in a worktree, is not a write here" "$(owner_of m1.txt)" "$A"
eq "25g-this: one made in this checkout is" "$(owner_of m2.txt)" "$B"
rm -rf "$T"

# 25j. a tree UNDER this checkout's directory is another tree: equality, not a prefix.
new_repo; mkdb "$DB"; RT="$(git rev-parse --show-toplevel)"
echo f > f.txt
wrote_in "$RT/.worktrees/feature" "$B" edit_file '{"action":"edit","path":"f.txt"}'
add_as "$A" f.txt
eq "25j: a worktree nested under this checkout is another tree" "$(owner_of f.txt)" "$A"
rm -rf "$T"

# 25k. the stager's own write in a worktree is not a write here, so it must not clear a peer's real one
# (the recorder returns at once when the stager has a live row of its own).
new_repo; mkdb "$DB"; RT="$(git rev-parse --show-toplevel)"
echo f > f.txt
wrote_in "$WT" "$A" edit_file '{"action":"edit","path":"f.txt"}'
wrote_in "$RT" "$B" edit_file '{"action":"edit","path":"f.txt"}'
add_as "$A" f.txt
eq "25k: the stager's worktree write does not mask a peer's write in this checkout" "$(owner_of f.txt)" "$B"
rm -rf "$T"

# 25q. a checkout whose path holds an apostrophe: the root is quoted into the query as the path is, or the
# query is a syntax error, which prints nothing and reads as "nobody else wrote it".
QDIR="$(mktemp -d)"; mkdir -p "$QDIR/it's here"
TMPDIR="$QDIR/it's here" new_repo; mkdb "$DB"; RT="$(git rev-parse --show-toplevel)"
echo f > f.txt
wrote_in "$RT" "$B" edit_file '{"action":"edit","path":"f.txt"}'
add_as "$A" f.txt
eq "25q: a checkout path holding an apostrophe still matches its own rows" "$(owner_of f.txt)" "$B"
rm -rf "$T" "$QDIR"

# 25i. a database that predates the column. The lookup must read it as it did before the column existed,
# not stop working: a SQL error prints nothing, which reads as "nobody else wrote it", so a predicate on a
# missing column would switch the whole lookup off with every case that carries the column still green.
new_repo; mkdb_old "$DB"; RT="$(git rev-parse --show-toplevel)"
echo f > f.txt; echo h > h.txt
hid="$(printf '%s' "$RT/h.txt" | sha256sum | cut -c1-16)"
wrote "$DB" "$B" edit_file '{"action":"edit","path":"f.txt"}'
wrote "$DB" "$B" doc "{\"action\":\"update\",\"id\":\"$hid\",\"patch\":{}}"
add_as "$A" f.txt h.txt
eq "25i: on a table without project_root a relative path still names its writer" "$(owner_of f.txt)" "$B"
eq "25i: and a doc id" "$(owner_of h.txt)" "$B"
rm -rf "$T" "$DB"

# 26. The recorder run INSIDE a linked worktree. Codescout files a call made in a worktree in the MAIN
# checkout's `.codescout/usage.db`, tagged with the worktree's own `project_root` (`worktree_main_root`,
# src/usage/mod.rs), and a worktree carries no `usage.db` of its own, so the recorder's default of
# `<show-toplevel>/.codescout/usage.db` named a file that does not exist there: the open failed, printed
# nothing, and every staging in a worktree was the legacy claim. Every case in this suite until here handed
# the recorder its database through CODESCOUT_USAGE_DB, which cannot see that, so these cases do NOT set it
# (`env -u`) and build REAL linked worktrees. Measured 2026-10-02 over the 30 days of usage.db: 10 worktree
# roots, 165 (worktree, relative path) pairs written, 5 of them by two sessions (one worktree, shared).
# What a staging in worktree W means: `root`, `abs` and a doc id are W's own (the tree being staged); the
# database is the main checkout's; the `project_root` predicate compares against W.
# Red on unchanged code: 26a, 26c, 26d-in-tree (each layout). The rest pass there and rest on mutation.
mkwt() { # mkwt sibling|nested: a repo with a linked worktree; sets RT (main root), W (worktree root), MDB
    new_repo
    mkdir -p .codescout; MDB="$T/.codescout/usage.db"; mkdb "$MDB"
    echo base > f.txt; echo base > h.txt; git add f.txt h.txt; git commit -qm base
    RT="$(git rev-parse --show-toplevel)"
    if [ "$1" = nested ]; then W="$RT/.worktrees/n"; else W="$RT.worktrees/n"; fi
    git worktree add -q --detach "$W"
    W="$(cd "$W" && git rev-parse --show-toplevel)"
}
wt_add() { # wt_add <dir> <sid> <path>: stage by name in <dir>, with NO database override
    ( cd "$1" && env -u CODESCOUT_USAGE_DB CLAUDE_CODE_SESSION_ID="$2" git add -- "$3" )
}
wt_owner() { # wt_owner <dir> <path>: the recorded owner of <path> in <dir>'s own stage log
    awk -F'\t' -v p="$2" '$3 == p { print $1; exit }' "$(cd "$1" && git rev-parse --absolute-git-dir)/session-stage-log" 2>/dev/null
}
for layout in sibling nested; do
    # a. a peer wrote THIS worktree's f.txt (a relative path, in a call made in the worktree).
    mkwt "$layout"
    echo mine >> "$W/f.txt"
    wrote "$MDB" "$B" edit_file '{"action":"edit","path":"f.txt"}'; in_tree "$MDB" "$W"
    wt_add "$W" "$A" f.txt
    eq "26a ($layout): in a worktree, a peer's write of its relative path names the peer" "$(wt_owner "$W" f.txt)" "$B"
    eq "26a ($layout): by write, not by staging" "$(awk -F'\t' '$3 == "f.txt" { print $4; exit }' "$(cd "$W" && git rev-parse --absolute-git-dir)/session-stage-log")" "named-foreign"
    rm -rf "$T" "$T.worktrees"

    # b. a peer wrote f.txt in the MAIN checkout: a different file from the worktree's.
    mkwt "$layout"
    echo mine >> "$W/f.txt"
    wrote "$MDB" "$B" edit_file '{"action":"edit","path":"f.txt"}'; in_tree "$MDB" "$RT"
    wt_add "$W" "$A" f.txt
    eq "26b ($layout): a relative path written in the main checkout is not a write to the worktree's" "$(wt_owner "$W" f.txt)" "$A"
    rm -rf "$T" "$T.worktrees"

    # c. an ABSOLUTE path under the worktree, from a call made in the main checkout, names the worktree's file.
    mkwt "$layout"
    echo mine >> "$W/f.txt"
    wrote "$MDB" "$B" edit_file "{\"action\":\"edit\",\"path\":\"$W/f.txt\"}"; in_tree "$MDB" "$RT"
    wt_add "$W" "$A" f.txt
    eq "26c ($layout): an absolute path under the worktree names its writer" "$(wt_owner "$W" f.txt)" "$B"
    rm -rf "$T" "$T.worktrees"

    # d. a doc id is the sha256 of an absolute path: the worktree's file has the worktree's id, and the
    # main checkout's file, which a write from a worktree session can also reach, has another.
    mkwt "$layout"
    echo mine >> "$W/h.txt"; echo mine >> "$W/f.txt"
    wid="$(printf '%s' "$W/h.txt" | sha256sum | cut -c1-16)"
    mid="$(printf '%s' "$RT/f.txt" | sha256sum | cut -c1-16)"
    wrote "$MDB" "$B" doc "{\"action\":\"update\",\"id\":\"$wid\",\"patch\":{}}"; in_tree "$MDB" "$W"
    wrote "$MDB" "$B" doc "{\"action\":\"update\",\"id\":\"$mid\",\"patch\":{}}"; in_tree "$MDB" "$W"
    wt_add "$W" "$A" h.txt; wt_add "$W" "$A" f.txt
    eq "26d ($layout): the worktree file's own doc id names its writer" "$(wt_owner "$W" h.txt)" "$B"
    eq "26d ($layout): the main checkout file's doc id does not name the worktree's file" "$(wt_owner "$W" f.txt)" "$A"
    rm -rf "$T" "$T.worktrees"

    # e. the reverse direction: the stager is in the MAIN checkout, the peer wrote the same relative path in
    # the worktree. Another tree, so not this one's write (65d4e5dd), now with a real worktree and no override.
    mkwt "$layout"
    echo mine >> "$RT/f.txt"
    wrote "$MDB" "$B" edit_file '{"action":"edit","path":"f.txt"}'; in_tree "$MDB" "$W"
    wt_add "$RT" "$A" f.txt
    eq "26e ($layout): from the main checkout, a peer's write in a worktree is not this tree's" "$(wt_owner "$RT" f.txt)" "$A"
    rm -rf "$T" "$T.worktrees"
done

# f. the override still wins inside a worktree: a database named by CODESCOUT_USAGE_DB is read, not the main one.
mkwt sibling
echo mine >> "$W/f.txt"
ODB="$T/override.db"; mkdb "$ODB"
wrote "$ODB" "$B" edit_file '{"action":"edit","path":"f.txt"}'; in_tree "$ODB" "$W"
( cd "$W" && CODESCOUT_USAGE_DB="$ODB" CLAUDE_CODE_SESSION_ID="$A" git add -- f.txt )
eq "26f: CODESCOUT_USAGE_DB wins over the main checkout's database inside a worktree" "$(wt_owner "$W" f.txt)" "$B"
rm -rf "$T" "$T.worktrees"

# i. a RELATIVE pointer (`git worktree add --relative-paths`, git 2.48 and later) is not guessed at: the writer
# would resolve it against the server's working directory, so where its rows went is not knowable, and the
# staging stays the legacy claim as it was. Skipped, visibly and not counted, where git cannot make one.
mkwt sibling
rm -rf "$W"; git worktree prune
if git worktree add -q --relative-paths --detach "$RT.worktrees/rel" 2>/dev/null; then
    W="$(cd "$RT.worktrees/rel" && git rev-parse --show-toplevel)"
    echo mine >> "$W/f.txt"
    wrote "$MDB" "$B" edit_file '{"action":"edit","path":"f.txt"}'; in_tree "$MDB" "$W"
    wt_add "$W" "$A" f.txt
    eq "26i: a relative gitdir pointer is not guessed at, so the staging is the legacy claim" "$(wt_owner "$W" f.txt)" "$A"
else
    echo "  SKIP  26i: this git cannot make a --relative-paths worktree"
fi
rm -rf "$T" "$T.worktrees"

# g/h. fail open, exactly as before: a main database that is absent or is not a database is the legacy claim.
mkwt sibling
echo mine >> "$W/f.txt"
wrote "$MDB" "$B" edit_file '{"action":"edit","path":"f.txt"}'; in_tree "$MDB" "$W"
rm -f "$MDB"
wt_add "$W" "$A" f.txt
eq "26g: with no database in the main checkout the staging is the legacy claim" "$(wt_owner "$W" f.txt)" "$A"
rm -rf "$T" "$T.worktrees"
mkwt sibling
echo mine >> "$W/f.txt"
echo "this is not a database" > "$MDB"
wt_add "$W" "$A" f.txt
eq "26h: with an unreadable database the staging is the legacy claim" "$(wt_owner "$W" f.txt)" "$A"
rm -rf "$T" "$T.worktrees"

# 27. A live write names its writer only while the STAGED bytes carry that writer's text. The write record is
# kept per FILE: a peer's edit that was later reverted, or never reached the tree this stager edited, stays
# live for the whole lookback, and a stager whose staged blob holds none of the peer's lines was named as the
# peer's all the same (bug 581b05bbe41134f3: `output.rs`, a peer's edit a day old, a staged diff that was
# entirely the stager's). Re-adding the pair did not clear it, because the lookup is asked again and answers
# the same. The test reads the writer's own new text, as case 24 does, and asks whether the INDEX holds it.
# Every case below passes on unchanged code except 27a, whose evidence is the mutation that drops the test.
LINE="a distinctive sentence the writer put in, longer than sixteen characters"
LINE2="a second distinctive sentence the same writer put in later on"
# stale_peer_case <what the peer's new_string holds> <what the file holds>: base is committed, B's write is
# recorded an hour ago, then A edits the file by hand and stages it by name.
stale_peer_case() {
    new_repo; mkdb "$DB"
    echo base > g.txt; git add g.txt; GIT_COMMITTER_DATE="$(giso '3 hours ago')" git commit -qm base
    wrote "$DB" "$B" edit_file "{\"action\":\"edit\",\"path\":\"g.txt\",\"new_string\":\"$1\"}" success "$(hrs '1 hour ago')"
    printf 'base\n%b' "$2" > g.txt
    add_as "$A" g.txt
}
stale_peer_case "$LINE" "mine\n"
eq "27a: a peer's write whose text the staged blob does not hold is not the peer's" "$(owner_of g.txt)" "$A"
eq "27a: so the stager's own claim stands" "$(route_of g.txt)" "named"
rm -rf "$T"
stale_peer_case "$LINE" "$LINE\n"
eq "27b: the staged blob holds the peer's text: still the peer's" "$(owner_of g.txt)" "$B"
eq "27b: on the by-write route" "$(route_of g.txt)" "named-foreign"
rm -rf "$T"
stale_peer_case "$LINE\\n$LINE2" "$LINE2\n"
eq "27c: one of the peer's lines is in the blob: the peer's, as case 24n-b reads it" "$(owner_of g.txt)" "$B"
rm -rf "$T"
stale_peer_case "ok" "mine\n"
eq "27d: a write with no distinctive line cannot be told apart, so it stays the peer's" "$(owner_of g.txt)" "$B"
rm -rf "$T"
stale_peer_case "$LINE" "mine\n"
git reset -q -- g.txt
rm g.txt
add_as "$A" g.txt
eq "27e: a staged deletion has no blob to read, so the test does not apply" "$(owner_of g.txt)" "$B"
rm -rf "$T"

echo "== sequencer stand-down"

# Ownership lookup that survives a linked worktree, where `.git` is a file, not a dir.
owner_at() { awk -F'\t' -v p="$1" '$3 == p { print $1; exit }' \
    "$(git rev-parse --git-dir)/session-stage-log" 2>/dev/null; }

# Build master/topic tips that conflict on one path, then leave the repo on master.
conflicting_tips() {
    echo base > a.txt
    git add a.txt > /dev/null 2>&1
    git commit -qm base
    git branch -q topic
    echo master > a.txt && git commit -qam master
    git checkout -q topic
    echo topic > a.txt && git commit -qam topic
    git checkout -q master
}

new_repo
conflicting_tips
git cherry-pick topic > /dev/null 2>&1
echo resolved > a.txt
CLAUDE_CODE_SESSION_ID="$B" git add a.txt
eq "cherry-pick fixture stages a FOREIGN path" "$(owner_at a.txt)" "$B"
has "cherry-pick stop -> stand down" "$(guard "$A")" "EXIT=0"
rm -rf "$T"

# The control, and the only case that fails if the stand-down is written unconditionally
# — which is the cheapest wrong fix here. Identical fixture minus the sequencer state.
new_repo
echo base > a.txt
git add a.txt > /dev/null 2>&1
git commit -qm base
echo edited > a.txt
CLAUDE_CODE_SESSION_ID="$B" git add a.txt
eq "control fixture stages a FOREIGN path" "$(owner_at a.txt)" "$B"
has "no sequencer -> still refuses" "$(guard "$A")" "EXIT=1"
rm -rf "$T"

# MERGE_HEAD is a separate arm of the condition and needs its own case: deleting it leaves
# every cherry-pick case above green.
new_repo
conflicting_tips
git merge topic > /dev/null 2>&1
echo resolved > a.txt
CLAUDE_CODE_SESSION_ID="$B" git add a.txt
eq "merge fixture stages a FOREIGN path" "$(owner_at a.txt)" "$B"
has "merge stop -> stand down" "$(guard "$A")" "EXIT=0"
rm -rf "$T"

# The reported incident: a linked worktree, where sequencer state lives per-worktree under
# `$git_dir` rather than the common dir. A probe reading the common dir finds nothing here.
new_repo
conflicting_tips
WT="$(mktemp -d)"
git worktree add -q "$WT" topic > /dev/null 2>&1
# NOT a subshell: `eq`/`has` increment PASS/FAIL, and a subshell would discard both — the
# assertions would still print, and the suite's exit code would stop depending on them.
# Same trap this file's `new_repo` header records.
cd "$WT" || exit 1
git cherry-pick master > /dev/null 2>&1
echo resolved > a.txt
CLAUDE_CODE_SESSION_ID="$B" git add a.txt
eq "worktree fixture stages a FOREIGN path" "$(owner_at a.txt)" "$B"
has "worktree sequencer stop -> stand down" "$(guard "$A")" "EXIT=0"
cd "$T" || exit 1
git worktree remove --force "$WT" > /dev/null 2>&1
rm -rf "$WT" "$T"

# ----------------- 7b. the ABSENT-LOG stand-down, CHARACTERISED and not endorsed
#
# `pre-commit-foreign-index.sh`'s `[ -s "$log" ] || exit 0` stands the guard down whenever
# the stage log is missing or empty. Unlike every other stand-down in that file it carried
# no comment and no case: present since the guard's first commit (99d5acac, 2026-09-01),
# and a mutation deleting the line outright killed nothing, so neither direction was
# asserted by anything.
#
# THIS SECTION RECORDS WHAT THE BEHAVIOUR IS. IT DOES NOT RULE THAT IT IS RIGHT — and the
# measurement below narrowed what "it" even refers to, so read the split before citing this.
#
# THE STAND-DOWN DOES NOT DECIDE THE VERDICT. Measured 2026-09-20 by deleting the line from
# a copy and running an identical fixture: still exit 0, because with no log there are no
# foreign owners and `((${#theirs[@]})) || exit 0` downstream reaches the same answer. The
# fail-open is STRUCTURAL, not a choice made at that line — which dissolves the question
# this section was opened to settle. What the line buys is one thing only: it stops an
# unguarded `awk` from printing `awk: fatal: cannot open file` to the caller.
#
# That makes the earlier mutation result readable. Deleting the line killed nothing, and the
# natural reading — "untested" — was wrong. It is CLAUDE.md's third reading of a SURVIVED
# mutation: semantically inert for the verdict, because a sibling path already covers its
# domain. The assertions below are split accordingly, one per reason.
#
# On whether the fail-open itself is right, unresolved and left that way: `install-hooks.sh`'s
# seeding comment states this file's principle as "prefer the noisy wrong answer when the
# quiet one is unobservable", and an absent-log exit 0 is the quiet one. Against that,
# measured the same day, 12 of 13 `git_dir`s on this checkout carry a seeded log, and the
# one without is a linked worktree whose INDEX IS PRIVATE TO IT, so no peer's staged work
# exists there to capture. The exposure is a fresh clone or an un-hooked worktree, where
# this hook is not installed and does not run at all.
#
# The CONTROL is what makes the silence assertion mean anything. Identical fixture, one
# difference. Without it, `EXIT=0` is equally what "nothing foreign was staged" produces —
# which is § 7's own false-green warning, and the reason this is a pair rather than a case.
echo "== absent-log stand-down (characterisation)"

new_repo
echo base > a.txt
git add a.txt > /dev/null 2>&1
git commit -qm base
echo mine > a.txt
CLAUDE_CODE_SESSION_ID="$B" git add a.txt
eq "absent-log fixture stages a FOREIGN path" "$(owner_at a.txt)" "$B"
has "log PRESENT + foreign path -> refuse" "$(guard "$A")" "EXIT=1"
# No git command between the removal and the guard, so `post-index-change` cannot fire and
# recreate it — this is deterministic where § 2b's cases are not.
rm -f "$(git rev-parse --git-dir)/session-stage-log"
# OVER-DETERMINED, and labelled so nobody credits this green to the `[ -s "$log" ]` line:
# with no log there are no foreign owners either, so the downstream
# `((${#theirs[@]})) || exit 0` produces this same 0 on its own. Measured 2026-09-20 by
# deleting the stand-down from a copy and re-running this fixture — still exit 0. So this
# assertion pins the OUTCOME and not the line, which is the whole reason the next one exists.
has "log ABSENT -> guard is silent" "$(guard "$A")" "EXIT=0"
# THIS is what the stand-down actually buys, and it is the only assertion in this section
# that reds when the line is deleted: without it the unguarded `awk` below it opens a file
# that is not there and prints `awk: fatal: cannot open file ...` to the caller. Verified
# both ways on a modified copy — present: clean; deleted: fatal on stderr, exit still 0.
#
# Same unguarded-awk shape as this suite's own `owner_of`, fixed in aa831668. The
# difference is that `owner_of` was guarded at the read while this one is only MASKED by an
# early exit, so the fatal is one deleted line away rather than absent.
eq "log ABSENT -> no awk fatal reaches the caller" "$(guard "$A" | grep -c 'awk: fatal')" "0"
# THE STAND-DOWN IS NOW LOUD, and this is the assertion that pins it.
#
# The three above characterise a guard that returns EXIT=0 and says NOTHING — output
# byte-identical to "I checked and nothing foreign was staged". That is the unobservable
# silence `install-hooks.sh`'s seeding comment states this file's own principle against:
# "prefer the noisy wrong answer when the quiet one is unobservable". A reader cannot tell
# "the guard cleared you" from "the guard could not run", and both look like success.
#
# WHAT THE NOTICE DOES NOT CHANGE: the verdict. `log ABSENT -> guard is silent` above still
# asserts EXIT=0 and is deliberately left ABOVE this line, so a notice that ever started
# refusing reds there rather than here. P1 ("refuse whenever the log is cold") was measured
# and REJECTED on 2026-09-01 — it refuses your own routine commits, which is the version
# that gets the guard switched off — see the decision table in
# docs/issues/archive/2026-09-01-an-absent-stage-log-makes-the-foreign-index-guard-pass.md.
# This is not P1: it changes the OUTPUT on a path whose verdict is already settled, which is
# an axis that table never had a column for.
#
# Asserted on the ENTITY the notice must name, not on its prose. CLAUDE.md § Testing
# Discipline: pinning a sentence reds on every rewording and is rightly avoided, while
# asserting the message still names the thing it is about is cheap and reds exactly on the
# deletion. Reworded freely, this holds; deleted, it reds.
has "log ABSENT -> the guard names what it could not read" "$(guard "$A")" "session-stage-log"
rm -rf "$T"

# ---------------------------------------------------------------------------
# 8. THE ROUTE COLUMN — WHY `-` was recorded, not merely that it was.
#
# docs/issues/archive/2026-09-02-foreign-index-refusal-names-a-cause-no-route-produces.md: the
# guard asserted ONE cause ("staged before this guard was installed") for a state that
# four separate branches reach, and the sentence had frozen while the recorder grew two
# of them under it. Prose cannot be kept correct here by care — the enumeration proposed
# as the cheap fix was ALREADY short by one route on the day it was written (a patch
# whose headers carry no default prefix). So the recorder logs the branch it took and
# the guard reports that instead of listing candidates.
#
# ONE CASE PER BRANCH. A route is written at four sites; a kill at one says nothing
# about the other three.

S_A=route-sess-A
S_B=route-sess-B

new_repo
echo a > a.txt
CLAUDE_CODE_SESSION_ID="$S_A" git add -- a.txt
eq "explicit-path add records route=named" "$(route_of a.txt)" "named"
eq "explicit-path add still records the real owner" "$(owner_of a.txt)" "$S_A"
rm -rf "$T"

new_repo
mkdir -p sub
echo b > sub/b.txt
CLAUDE_CODE_SESSION_ID="$S_A" git add sub/
eq "directory add records route=unnamed" "$(route_of sub/b.txt)" "unnamed"
eq "directory add leaves the owner unrecorded" "$(owner_of sub/b.txt)" "-"
rm -rf "$T"

# `--pathspec-from-file` NAMES its paths: the list is explicit, one per line (or NUL separated
# with `--pathspec-file-nul`). Reading it as a blanket add made the guard blame the stager's own
# files on a peer (2026-11-28, 16 files of a tracker migration). A path the file does not list stays
# unclaimed, so the strict rule of names_path holds.
# mutation: drop the `--pathspec-from-file` arms of argv_paths (the add then records `unnamed`).
new_repo
echo a > a.txt
echo b > b.txt
echo c > c.txt
printf 'a.txt\n' > "$T/names-eq"
CLAUDE_CODE_SESSION_ID="$S_A" git add --pathspec-from-file="$T/names-eq"
eq "add --pathspec-from-file=<f> claims the path the file lists" "$(route_of a.txt)" "named"
eq "add --pathspec-from-file=<f> records the real owner" "$(owner_of a.txt)" "$S_A"
printf 'b.txt\n' > "$T/names-sp"
CLAUDE_CODE_SESSION_ID="$S_A" git add --pathspec-from-file "$T/names-sp"
eq "add --pathspec-from-file <f> (two words) claims the path the file lists" "$(route_of b.txt)" "named"
printf 'c.txt\0' > "$T/names-nul"
CLAUDE_CODE_SESSION_ID="$S_A" git add --pathspec-file-nul --pathspec-from-file="$T/names-nul"
eq "add --pathspec-file-nul claims the NUL separated path" "$(route_of c.txt)" "named"
rm -rf "$T"

# `names_path` matches a path by equality or by a `/`-suffix in either direction, through lookup
# sets built once (a bulk add named thousands of paths and the scan was quadratic in them).
# mutation: drop the lookup of the target's `/`-suffixes in `_NP_EXACT` (a token longer than the
# path, `./a.txt` or an absolute path, then misses), or the lookup of `_NP_SUFFIX` (a token shorter
# than the path misses).
new_repo
mkdir -p sub
echo a > a.txt
echo b > sub/b.txt
CLAUDE_CODE_SESSION_ID="$S_A" git add -- ./a.txt
eq "an add that names ./a.txt claims a.txt (the token is longer than the path)" "$(route_of a.txt)" "named"
CLAUDE_CODE_SESSION_ID="$S_A" git add -- "$T/sub/b.txt"
eq "an add that names an absolute path claims it" "$(route_of sub/b.txt)" "named"
echo c > sub/c.txt
(cd sub && CLAUDE_CODE_SESSION_ID="$S_A" git add -- c.txt)
eq "an add from a subfolder claims the path it names (the token is shorter than the path)" "$(route_of sub/c.txt)" "named"
rm -rf "$T"

new_repo
echo a > a.txt
env -u CLAUDE_CODE_SESSION_ID git add -- a.txt
eq "add with no session id records route=id-unset" "$(route_of a.txt)" "id-unset"
rm -rf "$T"

# An unreadable or unrecognised parent is route 2. Invoking the hook from a plain shell
# reproduces it exactly: $PPID is bash, not git, so staging_op() declines.
new_repo
echo a > a.txt
CLAUDE_CODE_SESSION_ID="$S_A" git add -- a.txt
rm -f .git/session-stage-log
CLAUDE_CODE_SESSION_ID="$S_A" bash -c '.git/hooks/post-index-change'
eq "index write from an unrecognised parent records route=not-staging" \
    "$(route_of a.txt)" "not-staging"
rm -rf "$T"

# Migration. Every log written before this change holds three columns, so this is the
# case that fires FIRST in a live checkout, not an edge case.
new_repo
echo a > a.txt
CLAUDE_CODE_SESSION_ID="$S_A" git add -- a.txt
printf 'SESS-OTHER\t%s\ta.txt\n' "$(blob_of a.txt)" > .git/session-stage-log
echo b > b.txt
CLAUDE_CODE_SESSION_ID="$S_A" git add -- b.txt
eq "a legacy three-column row keeps its owner" "$(owner_of a.txt)" "SESS-OTHER"
eq "a legacy three-column row is labelled pre-route, not blank" \
    "$(route_of a.txt)" "pre-route"
rm -rf "$T"

# The two guard-text cases below are a PAIR on purpose. `has` alone is monotone under
# widening (any prose containing the phrase satisfies it) and `hasnt` alone is monotone
# under deleting the whole block. Together they pin the replacement: the true cause is
# named AND the false one is gone.
new_repo
mkdir -p sub
echo b > sub/b.txt
CLAUDE_CODE_SESSION_ID="$S_A" git add sub/
route_out="$(guard other-session)"
has "guard names the blanket form for an unnamed row" "$route_out" "blanket add"
hasnt "guard no longer asserts the pre-guard cause" \
    "$route_out" "staged before this guard was installed"
rm -rf "$T"

new_repo
echo a > a.txt
CLAUDE_CODE_SESSION_ID="$S_A" git add -- a.txt
printf -- '-\t%s\ta.txt\n' "$(blob_of a.txt)" > .git/session-stage-log
legacy_out="$(guard "$S_A")"
has "guard reports an unknown route honestly for a legacy row" \
    "$legacy_out" "route not recorded"
hasnt "guard does not invent a blanket-add cause for a legacy row" \
    "$legacy_out" "blanket add"
rm -rf "$T"

# THE INVARIANT THAT MAKES THIS SAFE TO SHIP ON A SHARED CHECKOUT, and the reason the
# route is a diagnostic field rather than an input to the decision: the refusal keys on
# the OWNER column alone. A garbage route can therefore only produce a wrong
# explanation — never a wrong refusal, and never a capture. If a later edit makes a
# route value gate the decision, these two cases are what fail.
new_repo
echo a > a.txt
CLAUDE_CODE_SESSION_ID="$S_A" git add -- a.txt
printf 'SESS-OTHER\t%s\ta.txt\tgarbage-route-value\n' "$(blob_of a.txt)" \
    > .git/session-stage-log
has "an unrecognised route value still refuses on the owner" \
    "$(guard "$S_A")" "EXIT=1"
rm -rf "$T"

new_repo
echo a > a.txt
CLAUDE_CODE_SESSION_ID="$S_A" git add -- a.txt
has "my own named paths still pass a bare commit" "$(guard "$S_A")" "EXIT=0"
rm -rf "$T"

# `unnamed` vs `pre-staged` -- the fallback must not assert a cause it did not determine.
#
# Found by codescout-0a reviewing the fix: `route="${claim_route:-unnamed}"` made `unnamed`
# the catch-all, and `unnamed` is NOT neutral -- the guard renders it "blanket add ...
# PROBABLY YOUR OWN STAGING". A pair already in the index when a later command ran reaches
# the same branch, is frequently a PEER's, and was being handed that advice. Both arms now
# key on an observable (did argv name anything at all?) instead of an inferred cause.
new_repo
echo p > p.txt
echo q > q.txt
CLAUDE_CODE_SESSION_ID="$S_A" git add -- p.txt
rm -f .git/session-stage-log
# argv names q.txt; p.txt was already staged, so its row is rebuilt without a claim.
CLAUDE_CODE_SESSION_ID="$S_A" git add -- q.txt
eq "a pre-existing staged pair is pre-staged, NOT unnamed" "$(route_of p.txt)" "pre-staged"
eq "the path argv actually named is still claimed" "$(owner_of q.txt)" "$S_A"
prestaged_out="$(guard other-session)"
has "guard explains a pre-staged row as already-staged" \
    "$prestaged_out" "already staged when a later command ran"
# THE SAFETY-CRITICAL HALF. Telling a reader an unattributable pre-existing pair is
# "probably your own staging" invites exactly the capture this pair prevents.
hasnt "guard does NOT call a pre-staged row the reader's own staging" \
    "$prestaged_out" "PROBABLY YOUR OWN STAGING"
rm -rf "$T"

# The blanket case must still reach `unnamed` -- the split has to discriminate, not just
# rename. Without this, replacing `unnamed` with `pre-staged` everywhere would pass.
new_repo
mkdir -p sub
echo b > sub/b.txt
CLAUDE_CODE_SESSION_ID="$S_A" git add sub/
eq "a blanket add still records unnamed, not pre-staged" "$(route_of sub/b.txt)" "unnamed"
has "guard still names the blanket form for it" "$(guard other-session)" "blanket add"
rm -rf "$T"

# The remedy the `unnamed` refusal prints must be one that WORKS (0cbb244c). It used to say
# "Re-stage by explicit path and the bare commit passes", which is false for the common case:
# the refused session has just staged that content, so a re-add is not an index change and the
# recorder writes nothing. The first two assertions are the PREMISE, measured, so the text can
# change back only if the behaviour does. The next two are the step that works, and the last
# pair pins the text: it must say that step and no longer promise the one that fails.
new_repo
mkdir -p sub
echo b > sub/b.txt
CLAUDE_CODE_SESSION_ID="$S_A" git add sub/
remedy_out="$(guard "$S_A")"
CLAUDE_CODE_SESSION_ID="$S_A" git add -- sub/b.txt
eq "a plain re-add of already staged content does not re-claim it" \
    "$(owner_of sub/b.txt)" "-"
has "...so the bare commit is still refused" "$(guard "$S_A")" "EXIT=1"
CLAUDE_CODE_SESSION_ID="$S_A" git reset -q -- sub/b.txt
CLAUDE_CODE_SESSION_ID="$S_A" git add -- sub/b.txt
eq "unstaging first and then adding by explicit path claims it" \
    "$(owner_of sub/b.txt)" "$S_A"
has "...and the bare commit then passes" "$(guard "$S_A")" "EXIT=0"
has "the blanket-add remedy says why a plain re-add fails" "$remedy_out" "records nothing"
has "the blanket-add remedy limits the unstage to the reader's own paths" \
    "$remedy_out" "Do NOT record a path you did not write"
hasnt "the blanket-add remedy no longer promises a plain re-add works" \
    "$remedy_out" "Re-stage by explicit path"
rm -rf "$T"

# `--pathspec-from-file=-` reads the list from stdin, which the recorder cannot read, so it is a
# blanket form: the paths are not named on argv. The cause line must name it, or a reader whose
# staging used it cannot tell from the text that theirs was the cause. A list FILE is read and
# names its paths (see the case before section 8's directory case).
new_repo
mkdir -p sub
echo d > sub/d.txt
echo sub/d.txt | CLAUDE_CODE_SESSION_ID="$S_A" git add --pathspec-from-file=-
eq "--pathspec-from-file=- (stdin) is recorded as unnamed" "$(route_of sub/d.txt)" "unnamed"
has "the blanket-add cause names --pathspec-from-file" "$(guard "$S_A")" "pathspec-from-file"
rm -rf "$T"

# ---------------------------------------------------------------------------
# 9. OWNERSHIP SURVIVES A TRANSIENTLY EMPTY INDEX
#
# docs/issues/archive/2026-09-02-a-transiently-empty-index-destroys-stage-log-ownership.md
#
# The log was a projection of the CURRENT staged set: the write loop truncated and
# re-emitted one row per staged pair, so any operation that transiently empties the index
# (`git stash`, a reset, a failed pre-commit's stash cycle) wrote an empty log and the
# rows were gone for good. Carry-over could not help -- it reads the file the truncate
# already discarded. The author's own paths then read as `theirs:` under owner `-`.
#
# THE STASHER IS A DIFFERENT SESSION FROM THE STAGER, and that is the load-bearing detail
# of this fixture. With A doing both, a "fix" that simply let the restoring writer claim
# every staged pair would satisfy the owner assertion while destroying the claiming rule
# (§ 2b). Splitting the sessions makes that mutation RED here: it would report B.
S_R=retain-sess-A
S_R_PEER=retain-sess-B

new_repo
echo base > base.txt && git add base.txt && git commit -qm base
echo a > a.txt
echo b > b.txt
CLAUDE_CODE_SESSION_ID="$S_R" git add -- a.txt b.txt
eq "baseline: the stager owns both paths" "$(owner_of a.txt)" "$S_R"

# The empty-index moment itself, not merely the round trip. This is the root cause: if the
# rows do not survive WHILE the index is empty, there is nothing for the restore to find.
CLAUDE_CODE_SESSION_ID="$S_R_PEER" git stash -q --include-untracked
eq "ownership survives while the index is empty" "$(owner_of a.txt)" "$S_R"

CLAUDE_CODE_SESSION_ID="$S_R_PEER" git stash pop -q
eq "ownership survives a stash/pop cycle" "$(owner_of a.txt)" "$S_R"
eq "and for the second path too" "$(owner_of b.txt)" "$S_R"
# The route must survive with the owner. A retained row that came back as `not-staging`
# would still read as unattributable to the guard even with the owner restored.
eq "the route survives with the owner" "$(route_of a.txt)" "named"
has "the stager's own bare commit is not refused" "$(guard "$S_R")" "EXIT=0"
rm -rf "$T"

# Retention must not resurrect a claim the claiming rule refused. A pair that was never
# owned stays unowned across the cycle -- otherwise retention becomes a second, quieter
# route to the cross-claim § 2b exists to prevent.
new_repo
echo base > base.txt && git add base.txt && git commit -qm base
mkdir -p sub
echo c > sub/c.txt
CLAUDE_CODE_SESSION_ID="$S_R" git add sub/
eq "baseline: a blanket add is unowned" "$(owner_of sub/c.txt)" "-"
CLAUDE_CODE_SESSION_ID="$S_R_PEER" git stash -q --include-untracked
CLAUDE_CODE_SESSION_ID="$S_R_PEER" git stash pop -q
eq "retention does not invent an owner for an unowned pair" "$(owner_of sub/c.txt)" "-"
rm -rf "$T"

# Retention is bounded. The log self-limited by tracking only staged pairs; keeping
# unstaged rows removes that limit, so the prune is what replaces it -- and the prune must
# not be "drop what is not staged", which is the bug. Cap is env-overridable SO THAT this
# case can reach it; a test that cannot reach the bound cannot assert one.
new_repo
echo base > base.txt && git add base.txt && git commit -qm base
for i in 1 2 3 4 5 6; do
    echo "$i" > "r$i.txt"
    STAGE_LOG_MAX_RETAINED=3 CLAUDE_CODE_SESSION_ID="$S_R" git add -- "r$i.txt"
    STAGE_LOG_MAX_RETAINED=3 CLAUDE_CODE_SESSION_ID="$S_R" git rm -q --cached "r$i.txt"
done
retained_rows="$(wc -l < .git/session-stage-log)"
[ "$retained_rows" -le 4 ] && [ "$retained_rows" -ge 1 ] \
    && ok "retention honours the cap ($retained_rows rows)" \
    || no "retention honours the cap" "expected 1..4 rows, got $retained_rows"
# Newest-wins, not oldest-wins. A cap that kept the OLDEST retained rows would satisfy the
# bound above while evicting exactly the row a stash/pop is about to ask for.
eq "the cap evicts the oldest, keeping the newest" "$(owner_of r6.txt)" "$S_R"
rm -rf "$T"

# ---------------------------------------------------------------------------
# 10. A TEMPORARY INDEX IS NOT THE SHARED ONE
#
# docs/issues/archive/2026-09-02-a-refused-pathspec-commit-stamps-your-own-content-unowned.md
#
# `git commit -- <paths>` runs hooks with GIT_INDEX_FILE pointing at a temporary
# partial-commit index ($GIT_DIR/next-index-<pid>.lock) holding the pathspec content. Any
# index write inside a pre-commit hook -- which the pre-commit framework performs on every
# run -- fires the recorder, which inherits the variable. Without the guard it reads that
# temp index and writes rows about it into the DURABLE log, stamped `-` because the writer
# is not a staging command. The author is then refused on their own paths and cannot
# reclaim them, since re-adding identical content is not an index write.
#
# NOT keyed on the pre-commit framework: any index write inside any pre-commit hook during
# a pathspec commit reaches this. The hook below is a bare stash cycle for that reason.
S_T=tempidx-sess

new_repo
printf 'base\n' > t.txt
CLAUDE_CODE_SESSION_ID="$S_T" git add -- t.txt
git commit -qm base
cat > .git/hooks/pre-commit <<'PC'
#!/usr/bin/env bash
git stash push -q --keep-index -- . >/dev/null 2>&1
git stash pop -q >/dev/null 2>&1
exit 1
PC
chmod +x .git/hooks/pre-commit
printf 'base\nmine\n' > t.txt
# Cold, so there is no prior owned row for carry-over to preserve -- that is the case the
# damage needs. A pair already staged AND owned survives a refused commit either way.
rm -f .git/session-stage-log
CLAUDE_CODE_SESSION_ID="$S_T" git commit -m x -- t.txt > /dev/null 2>&1
eq "a temp partial-commit index writes no row" "$(owner_of t.txt)" ""
# THE PAIRED POSITIVE. The assertion above is an absence and therefore monotone under
# removal: a recorder deleted outright produces exactly the same silence. This is what
# distinguishes the guard from a dead hook, and it must run in the SAME repo.
CLAUDE_CODE_SESSION_ID="$S_T" git add -- t.txt
eq "and the recorder still claims on the real index" "$(owner_of t.txt)" "$S_T"
rm -rf "$T"

# ---------------------------------------------------------------------------
# 11. THE FMT CHECK READS THE COMMIT, NOT THE DISK
#
# scripts/pre-commit-cargo-fmt.sh replaces the `cargo-fmt` entry in
# .pre-commit-config.yaml, which passed FILENAMES to rustfmt and so read the working
# tree. That was correct only because the pre-commit framework stashes every unstaged
# change in the checkout first — the repo-wide stash this migration exists to remove
# (docs/issues/archive/2026-09-03-pre-commit-stash-window-feeds-peers-wrong-bytes-or-enoent.md).
#
# CASES 3 AND 4 ARE THE WHOLE POINT AND THEY POINT IN OPPOSITE DIRECTIONS. A stash-less
# filename hook fails 3 (refusing a good commit over an unstaged edit) and — worse —
# PASSES 4, shipping unformatted content because the disk happened to be tidy. Testing
# only one of them would be satisfied by a hook that reads either source: 1 and 2 alone
# pass against the old implementation.
#
# CASE 7 IS NOT DECORATION. The predicate is `exit != 0 OR stdout non-empty`, and reading
# the exit code ALONE yields a check that cannot fail: `rustfmt --check` on stdin reports
# formatting differences on stdout and still exits 0 (measured 2026-09-07, rustfmt
# 1.9.0-stable). Case 7 is the parse-error row, which is the half stdout cannot see — it
# reports on stderr with an empty stdout. Delete either arm of the predicate and exactly
# one of cases 1 and 7 reds.
FMT="$SRC/pre-commit-cargo-fmt.sh"
GOODRS='fn main() {
    let x = 1;
    println!("{x}");
}
'
BADRS='fn main() {
let x=1;
   println!("{x}");
  }
'

fmt_exit() { bash "$FMT" >/dev/null 2>&1; echo "$?"; }

new_repo
git commit -q --allow-empty -m base

printf '%s' "$BADRS" > a.rs; git add a.rs
eq "unformatted committed bytes are refused" "$(fmt_exit)" "1"

printf '%s' "$GOODRS" > a.rs; git add a.rs
eq "formatted committed bytes pass" "$(fmt_exit)" "0"

# 3. The old hook needed the stash for exactly this: an unstaged mess on disk over a
#    clean index must NOT refuse, because the mess is not what is being committed.
printf '%s' "$GOODRS" > a.rs; git add a.rs
printf '%s' "$BADRS"  > a.rs
eq "reads the index, not the working tree" "$(fmt_exit)" "0"

# 4. The inverse, and the expensive one: a tidy working tree must not launder an
#    unformatted blob into the commit. This is the silent false PASS.
printf '%s' "$BADRS"  > a.rs; git add a.rs
printf '%s' "$GOODRS" > a.rs
eq "cannot be fooled by a clean working tree" "$(fmt_exit)" "1"

# `-f` is required: case 4 leaves index and worktree disagreeing on purpose, and plain
# `git rm --cached` refuses that state. Without it a.rs stays staged carrying case 4's
# blob and case 5 silently re-measures case 4 — observed while writing this suite.
git rm -q --cached -f a.rs; rm -f a.rs
printf 'hello\n' > notes.md; git add notes.md
eq "a commit with no rust paths is a clean pass" "$(fmt_exit)" "0"

# 6. Given a FILENAME, rustfmt resolves the `mod` children of the file and errors with
#    "failed to resolve mod" when one is absent; given stdin it formats the buffer alone.
#    This asserts the recursion is GONE rather than merely unused — the old hook inherited
#    it, at a measured 1868 ms on a crate-root commit, and checked files not being
#    committed.
printf 'mod nowhere;\nfn main() {let y=2;}\n' > lib.rs; git add lib.rs
eq "a crate root whose mod child is absent is still checked" "$(fmt_exit)" "1"

# 6b. THE MOD-CHILD RECURSION LOSS, PINNED IN BOTH DIRECTIONS SO IT STAYS DELIBERATE.
#
#     Case 6 shows the recursion is gone; it cannot show that losing it is safe, because
#     an ABSENT child cannot distinguish "no recursion" from "nothing to recurse into".
#     These two do, and they must be read as a pair: the first alone would be satisfied by
#     a check that never looks at children at all, the second alone by one that recurses.
#
#     The behaviour: an unstaged misformatted child is NOT the commit's problem and must
#     not refuse it; the same child, once staged, gets its own pass through the loop and
#     must refuse. That is the index-vs-worktree correction again, seen from the module
#     graph instead of from one file.
git rm -q --cached -f lib.rs; rm -f lib.rs
printf 'mod child;\n\nfn main() {\n    child::go();\n}\n' > root.rs
printf 'pub fn go() {let z=3;println!("{z}");}\n' > child.rs
git add root.rs
eq "an unstaged misformatted mod child does not refuse the commit" "$(fmt_exit)" "0"
git add child.rs
eq "the same child, once staged, is checked on its own" "$(fmt_exit)" "1"
git rm -q --cached -f root.rs child.rs; rm -f root.rs child.rs

# 7. The parse-error row: stdout is EMPTY and the exit code is 1. Only the exit-code arm
#    of the predicate sees this, as case 1 is only seen by the stdout arm.
#
#    No `git rm lib.rs` here: case 6b now owns that cleanup, and a second copy printed a
#    live `fatal: pathspec 'lib.rs' did not match any files` into a suite that reported
#    91 passed / 0 failed. Harmless, and worth removing anyway — a stray fatal in green
#    output is how a reader learns that this suite's noise can be skimmed.
printf 'fn main( {\n  not rust\n' > broken.rs; git add broken.rs
eq "content that does not parse is refused" "$(fmt_exit)" "1"

# 8. The refusal reaches the shared sequence tail, like every other refusing hook.
#
# `broken.rs` MUST be unstaged first, and this line is load-bearing. Case 7 leaves it
# staged, and it refuses via the exit-code arm — so with it still in the index this case
# passes on a refusal it did not cause. Caught by mutation: dropping the stdout arm from
# the predicate reddened cases 1, 4 and 6 while THIS one stayed green, which is the
# signature of a case measuring its neighbour's fixture rather than its own.
git rm -q --cached -f broken.rs; rm -f broken.rs
printf '%s' "$BADRS" > c.rs; git add c.rs
has "the refusal emits the shared commit-sequence tail" \
    "$(bash "$FMT" 2>&1)" "This is one rule in a sequence"
rm -rf "$T"

# ==============================================================================
# 12. A MOVE THAT STRANDS A CITATION OUTSIDE THE COMMIT
# ==============================================================================
# scripts/pre-commit-orphaned-citations.sh. Measured at `215a5cad`: six archive renames
# landed while the tracker citing them stayed uncommitted, leaving HEAD with seven live
# `../issues/2026-09-13-...` citation lines against paths absent from that tree.
#
# THE DISCRIMINATION IS THE COMPLEMENT, not the rename. A commit that moves a file AND
# repoints its citer is the correct shape and must stay silent; one that moves it and
# leaves the citer behind must speak. A check that fired on every rename would be noise on
# every archive, which is how `--no-verify` gets learned.
echo "== orphaned citations (move vs complement)"

# Exit code and output must be captured SEPARATELY here. The warning path exits 0, so an
# `EXIT=` marker cannot discriminate "warned" from "did nothing" -- the two differ only in
# bytes printed.
orph() { OUT="$(bash "$SRC/pre-commit-orphaned-citations.sh" 2>&1)"; RC=$?; }

new_repo
mkdir -p docs/issues/archive docs/trackers
echo '# foo' > docs/issues/2026-09-13-foo.md
printf 'See [foo](../issues/2026-09-13-foo.md) for the detail.\n' > docs/trackers/t.md
git add -A > /dev/null 2>&1
git commit -qm base

# The citation is RELATIVE, which is the common form here and the reason the scan is keyed
# on the STEM rather than the full path -- a path-anchored grep matches none of these.
git mv docs/issues/2026-09-13-foo.md docs/issues/archive/2026-09-13-foo.md
orph
eq  "a stranded citation exits 0 (warn, never refuse)" "$RC" "0"
has "it names the moved source"                       "$OUT" "docs/issues/2026-09-13-foo.md"
has "it names the citer left behind"                  "$OUT" "docs/trackers/t.md"
has "it says it is not a refusal"                     "$OUT" "Not a refusal"

# THE SILENCE CONTROL, and it is the case that makes the one above mean anything. Repoint
# the citer in the SAME commit and the check must print NOTHING -- asserted in bytes,
# because exit 0 is true of both a silent pass and a warning.
sed -i 's|\.\./issues/2026-09-13-foo\.md|../issues/archive/2026-09-13-foo.md|' docs/trackers/t.md
git add docs/trackers/t.md
orph
eq "citer repointed in the same commit -> exits 0"   "$RC" "0"
eq "and prints nothing at all"                       "$(printf '%s' "$OUT" | wc -c)" "0"
rm -rf "$T"

# THE SAME SILENCE, WITH THE CITER ITSELF RENAMED -- and the control above cannot express
# this case, which is why it shipped broken. That one repoints the citer with `sed` + `git
# add`, so the citer is an `M` and its path is IDENTICAL in both of the hook's inputs. Here
# it is an `R`, and the two inputs disagree:
#
#   git diff --cached --name-only   -> the rename's DESTINATION only   (suppression set)
#   git grep -l -F "$stem" HEAD     -> the PRE-rename name             (citer list)
#
# A literal path match between those can never succeed, so the hook warns on the one shape
# its own header calls "the correct shape [that] must stay silent". Both bug files archived
# at 5a61efee hit it live.
#
# LOAD-BEARING: the citer must move to a directory at a DIFFERENT DEPTH, so its repointed
# link is `../../issues/archive/...` rather than `../issues/...`. A same-depth move would
# leave the two relative links textually equal and the case would pass for the wrong reason.
# LOAD-BEARING, AND THE REASON THE FIRST VERSION OF THIS CASE PASSED AGAINST THE BROKEN
# SCRIPT: the citer must be big enough that git DETECTS its rename. `--name-only` reports a
# detected rename as its DESTINATION ONLY, but reports an undetected one as a `D` plus an
# `A` -- which puts the old path back in the list and suppresses the warning for the wrong
# reason. A one-line citer whose only line is rewritten scores below git's 50% similarity
# cutoff, so the defect is invisible to it. Forty filler lines put this at R090; the two
# real archives that hit this live were R096 and R097.
#
# That is the `R`-is-a-similarity-verdict caveat from doc(action="move")'s stage_hint,
# reaching a test fixture: the same change is one row or two depending on content size.
new_repo
mkdir -p docs/issues/archive docs/trackers/archive
echo '# foo' > docs/issues/2026-09-13-foo.md
{ echo '# tracker'
  for i in $(seq 1 40); do echo "filler line $i"; done
  echo 'See [foo](../issues/2026-09-13-foo.md) for the detail.'
} > docs/trackers/t.md
git add -A > /dev/null 2>&1
git commit -qm base

git mv docs/issues/2026-09-13-foo.md docs/issues/archive/2026-09-13-foo.md
git mv docs/trackers/t.md docs/trackers/archive/t.md
sed -i 's|\.\./issues/2026-09-13-foo\.md|../../issues/archive/2026-09-13-foo.md|' \
    docs/trackers/archive/t.md
git add docs/trackers/archive/t.md
# The fixture's own precondition: if git stopped detecting this rename the case would pass
# vacuously, exactly as its first version did.
eq "fixture: the citer's rename IS detected" \
   "$(git diff --cached --name-status -M | awk '$1 ~ /^R/ && $2 == "docs/trackers/t.md" {print "yes"}')" "yes"
orph
eq "a citer RENAMED in the same commit -> exits 0"     "$RC" "0"
eq "a renamed citer is suppressed like a modified one" "$(printf '%s' "$OUT" | wc -c)" "0"
rm -rf "$T"

# Self-gating: a commit staging no rename must not pay for a scan, and must say nothing.
new_repo
echo a > a.md
git add a.md > /dev/null 2>&1
git commit -qm base
echo b > b.md
git add b.md
orph
eq "no rename staged -> exits 0"        "$RC" "0"
eq "no rename staged -> prints nothing" "$(printf '%s' "$OUT" | wc -c)" "0"
rm -rf "$T"

# A file whose own content mentions its own stem is its own subject, not a citer of itself.
# Without the self-exclusion every archive move warns about the file being moved, which is
# noise on the commonest operation this check sees.
new_repo
mkdir -p docs/issues/archive
printf '# 2026-09-13-solo\n\nThis file names 2026-09-13-solo in its own body.\n' \
    > docs/issues/2026-09-13-solo.md
git add -A > /dev/null 2>&1
git commit -qm base
git mv docs/issues/2026-09-13-solo.md docs/issues/archive/2026-09-13-solo.md
orph
eq "a self-mentioning file is not its own citer" "$(printf '%s' "$OUT" | wc -c)" "0"
rm -rf "$T"

# A moved ENTRY keeps its key, and a box cites an entry by `[[key]]`: the citation resolves after the
# move, so it is not stranded. Matching on the bare stem listed every such citer (55 KB for one
# `box mv`). A PATH citation of the same file (`<stem>.md`) is still stranded and still speaks.
# docs/boxes/quality/frictions/2026-12-13-the-moved-path-pre-commit-warning-counts-key-citations-and.md
new_repo
mkdir -p docs/boxes/knowledge/debug docs/boxes/system/debug docs/boxes/knowledge/adr
echo '# x' > docs/boxes/knowledge/debug/2026-11-22-build-path.md
printf 'The gate builds at one path, see [[2026-11-22-build-path]].\n' > docs/boxes/knowledge/adr/a.md
printf 'Also docs/boxes/knowledge/debug/2026-11-22-build-path.md by path.\n' > docs/boxes/knowledge/adr/b.md
git add -A > /dev/null 2>&1
git commit -qm base
git mv docs/boxes/knowledge/debug/2026-11-22-build-path.md docs/boxes/system/debug/2026-11-22-build-path.md
orph
has "a path citation of a moved entry still speaks"        "$OUT" "docs/boxes/knowledge/adr/b.md"
if [[ "$OUT" == *"docs/boxes/knowledge/adr/a.md"* ]]; then no "a [[key]] citation of a moved entry is not stranded" "a.md listed"; else ok "a [[key]] citation of a moved entry is not stranded"; fi
rm -rf "$T"

# A moved `readme.md` has no stem of its own: `readme` is every collection's. It is cited by the
# folder it lives in (`debug/readme.md`), and a citer that only says `readme.md` of something else
# is not stranded.
new_repo
mkdir -p docs/boxes/knowledge/debug docs/boxes/system docs/guides
echo '# debug' > docs/boxes/knowledge/debug/readme.md
printf 'Every box has a readme.md at its top.\n' > docs/guides/g.md
printf 'See docs/boxes/knowledge/debug/readme.md for the debug box.\n' > docs/guides/h.md
git add -A > /dev/null 2>&1
git commit -qm base
git mv docs/boxes/knowledge/debug docs/boxes/system/debug
orph
has "a path citation of a moved readme.md still speaks"     "$OUT" "docs/guides/h.md"
if [[ "$OUT" == *"docs/guides/g.md"* ]]; then no "a bare readme.md mention is not a citer" "g.md listed"; else ok "a bare readme.md mention is not a citer"; fi
rm -rf "$T"

# The listing is capped: a move that strands many citers names the first twenty and counts the rest,
# so the output stays bounded whatever the repository holds.
new_repo
mkdir -p docs/issues/archive docs/trackers
echo '# foo' > docs/issues/2026-09-13-foo.md
for i in $(seq 1 25); do printf 'See ../issues/2026-09-13-foo.md\n' > "docs/trackers/t$i.md"; done
git add -A > /dev/null 2>&1
git commit -qm base
git mv docs/issues/2026-09-13-foo.md docs/issues/archive/2026-09-13-foo.md
orph
eq  "many stranded citers exit 0"                          "$RC" "0"
eq  "only twenty citers are listed"                        "$(printf '%s\n' "$OUT" | grep -c 'still cited by:')" "20"
has "the rest are counted"                                 "$OUT" "and 5 more"
rm -rf "$T"

# ==============================================================================
# 12b. A MOVED FILE WHOSE OWN RELATIVE LINKS NO LONGER RESOLVE
# ==============================================================================
# scripts/pre-commit-moved-links.py. The check above reads the CITERS of a moved file and never
# the file, so a tracker moved from `docs/trackers/` to `docs/research/` with its links unchanged
# passed it with 11 dead links (`doc(move)` bug of 2026-12-18).
#
# THE DISCRIMINATION IS WHETHER THE MOVE BROKE THE LINK: a link whose target exists at HEAD from
# the old folder and is absent from the staged tree from the new one. A link that was dead
# before, a URL, an anchor, an absolute path and a link inside a code fence are not the move's.
# The output is read in BYTES, as above: the warning path exits 0.
echo "== moved file's relative links"

moved() { OUT="$(python3 "$SRC/pre-commit-moved-links.py" 2>&1)"; RC=$?; }
# A moved file that git DETECTS as a rename needs enough unchanged lines (see the citer case above).
filler() { for i in $(seq 1 40); do echo "filler line $i"; done; }

new_repo
mkdir -p docs/trackers/sub docs/research
echo '# other' > docs/trackers/other.md
echo '# y' > docs/trackers/sub/y.md
{
    echo '# tracker'
    filler
    echo 'See [a](other.md), [b](sub/y.md#frag), [c](https://example.com/z.md), [d](#top), [e](/abs.md),'
    echo '[f](gone.md) and a reference:'
    echo '[ref]: other.md'
    echo '```'
    echo 'in a fence [g](other.md)'
    echo '```'
} > docs/trackers/t.md
git add -A > /dev/null 2>&1
git commit -qm base

git mv docs/trackers/t.md docs/research/t.md
eq "fixture: the move IS detected as a rename" \
   "$(git diff --cached --name-status -M | awk '$1 ~ /^R/ && $3 == "docs/research/t.md" {print "yes"}')" "yes"
moved
eq  "a moved file with dead links exits 0 (warn, never refuse)" "$RC" "0"
has "it names the moved file"                                  "$OUT" "docs/research/t.md"
has "it names an inline link the move broke"                   "$OUT" "(other.md)"
has "it keeps the path of a link with a fragment"              "$OUT" "(sub/y.md#frag)"
has "it names a reference definition the move broke"           "$OUT" ":44: (other.md)"
has "it says it is not a refusal"                              "$OUT" "Not a refusal"
if [[ "$OUT" == *"example.com"* || "$OUT" == *"(#top)"* || "$OUT" == *"/abs.md"* ]]; then
    no "a URL, an anchor and an absolute path are no relative link" "listed"
else ok "a URL, an anchor and an absolute path are no relative link"; fi
if [[ "$OUT" == *"gone.md"* ]]; then no "a link dead before the move is not the move's" "listed"
else ok "a link dead before the move is not the move's"; fi
eq "a link inside a code fence is not read (three dead links, not four)" \
   "$(printf '%s\n' "$OUT" | grep -c '^  docs/research/t.md:')" "3"

# THE SILENCE CONTROL: repoint the links in the same commit and the check prints NOTHING.
sed -i 's|(other\.md)|(../trackers/other.md)|g; s|(sub/y\.md#frag)|(../trackers/sub/y.md#frag)|; s|^\[ref\]: other\.md|[ref]: ../trackers/other.md|' docs/research/t.md
git add docs/research/t.md
moved
eq "links repointed in the same commit -> exits 0"        "$RC" "0"
eq "and prints nothing at all"                            "$(printf '%s' "$OUT" | wc -c)" "0"
rm -rf "$T"

# A rename inside one folder breaks no relative link, and a commit with no rename pays for no scan.
new_repo
mkdir -p docs/trackers
echo '# other' > docs/trackers/other.md
{ echo '# tracker'; filler; echo 'See [a](other.md).'; } > docs/trackers/t.md
git add -A > /dev/null 2>&1
git commit -qm base
git mv docs/trackers/t.md docs/trackers/u.md
moved
eq "a rename within one folder prints nothing" "$(printf '%s' "$OUT" | wc -c)" "0"
git reset -q
echo b > b.md
git add b.md
moved
eq "no rename staged -> exits 0"        "$RC" "0"
eq "no rename staged -> prints nothing" "$(printf '%s' "$OUT" | wc -c)" "0"
rm -rf "$T"

# ---------------------------------------------------------------------------
# 13. A PAIR YOU STAGED THAT A PEER TOOK OUT OF THE INDEX
#
# docs/issues/archive/2026-09-02-staging-is-not-a-state-you-can-hold.md (8941001da3c21636), the
# LOSING half: a peer's `git restore --staged` or `git reset` drops your staged pair, and a
# bare commit or commit-mine then lands without it, silently. The recorder notes an owned
# pair that leaves the index without reaching HEAD, when the path is no longer staged at all
# and the git command that removed it is not the owner's; the guard refuses the owner's next
# index commit.
#
# THE TEST IS CONTENT, NOT THE VERB. Measured 2026-11-01: `git commit -- a` fires
# post-index-change twice with `a` still staged, and `a` leaves the staged set only at the
# NEXT write (a `git status`). So "did HEAD receive this blob" separates a commit from an
# unstage; the command line at observation time cannot. 13d is that case.
LOST_SAYS="TAKEN OUT OF THE INDEX"
lost_rows() {
    [ -f .git/session-lost-stage-log ] || { printf '0'; return; }
    awk -F'\t' -v p="$1" '$3 == p { n++ } END { print n + 0 }' .git/session-lost-stage-log
}
lost_repo() {
    new_repo
    printf 'a\n' > a.txt
    printf 'b\n' > b.txt
    git add -- a.txt b.txt
    git commit -qm base
    printf 'a2\n' > a.txt
    printf 'b2\n' > b.txt
    CLAUDE_CODE_SESSION_ID="$A" git add -- a.txt b.txt
}

# 13a. the reproduced loss: B restores A's staged path, and A's next index commit is refused.
lost_repo
CLAUDE_CODE_SESSION_ID="$B" git restore --staged b.txt
eq "a peer's restore --staged writes one note" "$(lost_rows b.txt)" "1"
# 13b. only the OWNER is refused for it, and a peer's guard run leaves the owner's note. B's
# commit is refused anyway (a.txt is A's), so the assertion is on the reason, not the exit code.
hasnt "the peer is not refused for the owner's loss" "$(guard "$B")" "$LOST_SAYS"
eq "and the peer's guard run keeps the owner's note" "$(lost_rows b.txt)" "1"
# 13c2. a pathspec commit's temporary index stands it down: that form commits the working
# tree and is refused loudly by the unreviewed-content hook when the path is unstaged.
OUT="$(GIT_INDEX_FILE="$T/.git/next-index-999.lock" CLAUDE_CODE_SESSION_ID="$A" \
    bash "$SRC/pre-commit-foreign-index.sh" 2>&1)"
hasnt "a pathspec commit is not refused for it" "$OUT" "$LOST_SAYS"
eq "and does not use the note up" "$(lost_rows b.txt)" "1"
OUT="$(guard "$A")"
has "the owner's index commit is refused"   "$OUT" "EXIT=1"
has "the refusal says what happened"         "$OUT" "$LOST_SAYS"
has "the refusal names the path"             "$OUT" "b.txt"
has "the refusal names the session that did it" "$OUT" "$B"
has "the refusal names the command"          "$OUT" "restore --staged b.txt"
# 13c. REFUSES ONCE (the owner's choice, 2026-11-01): the refusal drops the note, so the
# same commit run again passes. A note nothing could clear made every later commit fail.
eq "the refusal uses the note up" "$(lost_rows b.txt)" "0"
OUT="$(guard "$A")"
hasnt "so the second run is not refused for it" "$OUT" "$LOST_SAYS"
eq "and passes" "$(printf '%s' "$OUT" | tail -n 1)" "EXIT=0"
rm -rf "$T"

# 13c3. commit-mine's PRIVATE index is still judged against the SHARED one, because that is
# where the pair went missing.
lost_repo
CLAUDE_CODE_SESSION_ID="$B" git restore --staged b.txt
cp .git/index .git/commit-mine-index.999
OUT="$(GIT_INDEX_FILE="$T/.git/commit-mine-index.999" CLAUDE_CODE_SESSION_ID="$A" \
    bash "$SRC/pre-commit-foreign-index.sh" 2>&1)"
has "commit-mine's private-index commit is refused for it" "$OUT" "$LOST_SAYS"
rm -rf "$T"

# 13e. healing: the owner stages the pair again. The guard then finds the note settled,
# refuses nothing, and drops it.
lost_repo
CLAUDE_CODE_SESSION_ID="$B" git restore --staged b.txt
CLAUDE_CODE_SESSION_ID="$A" git add -- b.txt
OUT="$(guard "$A")"
hasnt "a re-staged pair is not refused" "$OUT" "$LOST_SAYS"
eq "and the commit passes" "$(printf '%s' "$OUT" | tail -n 1)" "EXIT=0"
eq "and the settled note is dropped" "$(lost_rows b.txt)" "0"
rm -rf "$T"

# 13k. the REVIEW's false refusal (reproduced 2026-11-01): A stages a.txt, edits it again,
# and commits by pathspec. The index and HEAD then agree on a blob that is not the one A
# staged, which is what an unstage leaves too. Content cannot tell them apart; the two gates
# can. k1: the next write is a peer's UNSTAGE, so only the HEAD gate stands between.
lost_repo
printf 'c\n' > c.txt
CLAUDE_CODE_SESSION_ID="$B" git add -- c.txt
printf 'a3\n' > a.txt
CLAUDE_CODE_SESSION_ID="$A" git commit -qm x -- a.txt
CLAUDE_CODE_SESSION_ID="$B" git restore --staged c.txt
eq "k1: a commit of a later edit, then a peer's unstage: no note" "$(lost_rows a.txt)" "0"
hasnt "k1: and the owner is not refused" "$(guard "$A")" "$LOST_SAYS"
rm -rf "$T"
# k2: the next write is a peer's ADD, which the verb gate keeps from judging anything.
lost_repo
printf 'a3\n' > a.txt
CLAUDE_CODE_SESSION_ID="$A" git commit -qm x -- a.txt
printf 'c\n' > c.txt
CLAUDE_CODE_SESSION_ID="$B" git add -- c.txt
eq "k2: a commit of a later edit, then a peer's add: no note" "$(lost_rows a.txt)" "0"
hasnt "k2: and the owner is not refused" "$(guard "$A")" "$LOST_SAYS"
rm -rf "$T"

# 13l. a `named-foreign` row's owner WROTE the file and did not stage it, so its unstage is
# no loss of theirs. B writes f.txt, A stages it (row: B, named-foreign), A backs off.
lost_repo
mkdb "$DB"
printf 'f\n' > f.txt
wrote "$DB" "$B" edit_file '{"action":"edit","path":"f.txt","new_string":"x"}'
add_as "$A" f.txt
eq "13l: the row is the writer's, by write" "$(route_of f.txt)" "named-foreign"
CLAUDE_CODE_SESSION_ID="$A" git restore --staged f.txt
eq "13l: the stager backing off writes no note for the writer" "$(lost_rows f.txt)" "0"
hasnt "13l: and the writer is not refused" "$(guard "$B")" "$LOST_SAYS"
rm -rf "$T"

# 13m. the RACE the review named: a peer's write observes the stage log BEFORE the unstager's
# own hook has replaced it, so it sees A's pair gone with its own command as the actor. Made
# deterministic by unstaging with hooks off, which leaves the log stale exactly as the race
# does. The verb gate is what keeps a peer's `git add` from judging anything; the HEAD gate
# cannot help, because HEAD did not move.
lost_repo
git -c core.hooksPath=/dev/null restore --staged b.txt
printf 'c\n' > c.txt
CLAUDE_CODE_SESSION_ID="$B" git add -- c.txt
eq "13m: the recorder ran for the peer's add" "$(owner_of c.txt)" "$B"
eq "13m: a peer's add over a stale log writes no note" "$(lost_rows b.txt)" "0"
rm -rf "$T"

# 13f. the owner's OWN unstage is not a loss. The positive twin is 13a.
lost_repo
CLAUDE_CODE_SESSION_ID="$A" git restore --staged b.txt
eq "the owner's own restore writes no note" "$(lost_rows b.txt)" "0"
hasnt "and refuses nothing" "$(guard "$A")" "$LOST_SAYS"
rm -rf "$T"

# 13g. `git reset` is not a staging verb to the recorder, so the actor must be resolved for
# it too: a peer's reset is a loss, the owner's own reset is not.
lost_repo
CLAUDE_CODE_SESSION_ID="$B" git reset -q -- b.txt
eq "a peer's reset writes a note" "$(lost_rows b.txt)" "1"
CLAUDE_CODE_SESSION_ID="$A" git reset -q -- a.txt
eq "the owner's own reset writes none" "$(lost_rows a.txt)" "0"
has "the owner is refused for the peer's reset" "$(guard "$A")" "$LOST_SAYS"
rm -rf "$T"

# 13h. `git rm --cached` and a peer's `git add -A` over your blob also remove your pair, but
# each leaves a pair of THEIRS at the path: a staged deletion, or their content. That is not
# silent, because the foreign-index guard refuses the bare commit and names them, so it gets
# no note. Measured 2026-11-01: noting it gave a refusal saying the commit "would land
# without" a path that was in the index, and a note that re-staging could not clear.
lost_repo
CLAUDE_CODE_SESSION_ID="$B" git rm -q --cached b.txt
eq "a peer's rm --cached writes no note" "$(lost_rows b.txt)" "0"
OUT="$(guard "$A")"
hasnt "and the refusal is not the lost-stage one" "$OUT" "$LOST_SAYS"
has "the foreign-index refusal covers it"          "$OUT" "EXIT=1"
has "and names the peer"                           "$OUT" "$B"
rm -rf "$T"
lost_repo
printf 'b3\n' > b.txt
CLAUDE_CODE_SESSION_ID="$B" git add -A
eq "a peer's add -A over your blob writes no note" "$(lost_rows b.txt)" "0"
OUT="$(guard "$A")"
hasnt "and the refusal is not the lost-stage one" "$OUT" "$LOST_SAYS"
# `add -A` names no path, so the recorder stamps the new pair `-`, not B: the refusal lists
# the path as unattributed, which is all the record knows.
has "the foreign-index refusal covers it"          "$OUT" "EXIT=1"
has "and lists the path as unattributed"           "$OUT" $'UNATTRIBUTED:\n      b.txt'
rm -rf "$T"

# 13i. a NEW file: after the unstage neither the index nor HEAD has the path, which is the
# "both absent" form of "no longer staged".
lost_repo
printf 'n\n' > n.txt
CLAUDE_CODE_SESSION_ID="$A" git add -- n.txt
CLAUDE_CODE_SESSION_ID="$B" git restore --staged n.txt
eq "a peer's unstage of a new file writes a note" "$(lost_rows n.txt)" "1"
has "and the owner is refused for it" "$(guard "$A")" "$LOST_SAYS"
rm -rf "$T"

# 13j. a STAGED DELETION, both ways. A peer undoing it is a loss; the owner committing it,
# then a peer's write observing that, is not.
lost_repo
CLAUDE_CODE_SESSION_ID="$A" git rm -qf a.txt
CLAUDE_CODE_SESSION_ID="$B" git restore --staged a.txt
eq "a peer undoing a staged deletion writes a note" "$(lost_rows a.txt)" "1"
rm -rf "$T"
lost_repo
# `-f` and not `--cached`: a pathspec commit takes the working tree, so the file must be gone
# from disk for the commit to carry the deletion.
CLAUDE_CODE_SESSION_ID="$A" git rm -qf a.txt
CLAUDE_CODE_SESSION_ID="$A" git commit -qm del -- a.txt
printf 'c\n' > c.txt
CLAUDE_CODE_SESSION_ID="$B" git add -- c.txt
eq "the recorder ran after the deletion commit" "$(owner_of c.txt)" "$B"
eq "a committed deletion writes no note" "$(lost_rows a.txt)" "0"
rm -rf "$T"

# 13d. a COMMIT is not a loss, however late it is observed. The pathspec commit fires the
# recorder with the pair still staged; it leaves at the following index write, which is a
# peer's here, which is exactly what would fool a verb test.
lost_repo
CLAUDE_CODE_SESSION_ID="$A" git commit -qm c -- b.txt
# Not `git status`: it writes the index only when it has stat data to refresh, so it might
# not fire at all and the case would pass while testing nothing. An add always writes.
printf 'c\n' > c.txt
CLAUDE_CODE_SESSION_ID="$B" git add -- c.txt
eq "the recorder ran after the commit" "$(owner_of c.txt)" "$B"
eq "a committed pair writes no note" "$(lost_rows b.txt)" "0"
hasnt "and refuses nothing" "$(guard "$A")" "$LOST_SAYS"
rm -rf "$T"

# U-61. A recorder run by an OBSERVER (its parent is not a staging verb) that lands between a
# stager's index write and the stager's own recorder run used to log the stager's blob `-` /
# `not-staging`, and the stager's run then kept that row: the guard refused the stager's own
# commit, and re-adding identical content did not repair it. Measured with the real recorder
# (docs/trackers/codescout-usage-frictions.md U-61): 58 of 60 adds, three observers in a loop.
#
# The shim holds the recorder of a `git add` until $T/go exists, which puts an observer between the
# write and the run on purpose; the observer itself (parent: bash) is not held.
u61_repo() {
    new_repo
    cat > .git/hooks/post-index-change <<SHIM
#!/usr/bin/env bash
case "\$(tr '\\0' ' ' < "/proc/\$PPID/cmdline")" in
    *" add "*) while [ ! -e "$T/go" ]; do sleep 0.02; done ;;
esac
exec "$SRC/post-index-change-stage-log.sh" "\$@"
SHIM
    chmod +x .git/hooks/post-index-change
}
# Start `git add -- f.txt` as $S_A, wait for its index write, run an observer, then release the add.
u61_race() {
    echo a > f.txt
    CLAUDE_CODE_SESSION_ID="$S_A" git add -- f.txt &
    _u61_pid=$!
    for _ in $(seq 1 300); do
        [ -n "$(git ls-files --stage -- f.txt)" ] && break
        sleep 0.02
    done
    CLAUDE_CODE_SESSION_ID="$S_B" bash -c '.git/hooks/post-index-change'
    "$@"
    touch "$T/go"
    wait "$_u61_pid"
}
u61_repo
u61_race true
eq "u61: an observer between the write and the run does not take the stager's row" \
    "$(owner_of f.txt)" "$S_A"
eq "u61: and the route is the stager's" "$(route_of f.txt)" "named"
has "u61: so the guard lets the stager commit" "$(guard "$S_A")" "EXIT=0"
rm -rf "$T"

# The observer's row is NOT replaced when it is older than the stager's write: an unseen actor
# staged f.txt (its recorder never ran), an observer logged it, and a LATER add by another session
# names f.txt without changing it. That session did not stage it, so the row must stay unowned.
new_repo
echo a > f.txt
git -c core.hooksPath=/nonexistent add -- f.txt
CLAUDE_CODE_SESSION_ID="$S_B" bash -c '.git/hooks/post-index-change'
sleep 0.1
echo b > g.txt
CLAUDE_CODE_SESSION_ID="$S_A" git add -- f.txt g.txt
eq "u61: a later add that names an unchanged path does not claim an unseen actor's pair" \
    "$(owner_of f.txt)" "-"
eq "u61: the older row keeps its route" "$(route_of f.txt)" "not-staging"
eq "u61: the path the add did change is the stager's" "$(owner_of g.txt)" "$S_A"
rm -rf "$T"

# A row written before rows carried a time has nothing to compare, so it is never replaced.
u61_strip_ts() {
    awk -F'\t' -v OFS='\t' '{ print $1, $2, $3, $4, $5 }' .git/session-stage-log > .git/stripped
    mv -f .git/stripped .git/session-stage-log
}
u61_repo
u61_race u61_strip_ts
eq "u61: an observer's row from before rows carried a time is kept" "$(owner_of f.txt)" "-"
eq "u61: with its route" "$(route_of f.txt)" "not-staging"
rm -rf "$T"

# Two recorder runs must not interleave their read-modify-write of the log: the later `mv` replaced the
# earlier run's rows with a file built from a log that did not have them yet (23 of 60 adds lost their
# `named` row with the rule above in place and no lock, 0 of 60 with the lock). Holding the lock from
# outside must keep a recorder run from writing; releasing it must let the run finish.
new_repo
echo a > f.txt
exec 8> .git/session-stage-log.lock
flock 8
CLAUDE_CODE_SESSION_ID="$S_A" git add -- f.txt &
_u61_lock_pid=$!
sleep 0.5
_u61_while_held="$(owner_of f.txt)"
flock -u 8
wait "$_u61_lock_pid"
exec 8>&-
eq "u61: a recorder run waits while the log's lock is held" "$_u61_while_held" "NO-LOG"
eq "u61: and records once it is released" "$(owner_of f.txt)" "$S_A"
rm -rf "$T"

# ------------------------------------------------ call:box written_paths attribution (I3)
echo "== call:box written_paths"

# 1. Own call:box write clears a peer's older edit_file write.
new_repo
mkdir -p docs/boxes/q
echo base > docs/boxes/q/e.md
git add -A > /dev/null 2>&1
git commit -qm base
DB="$T/.codescout/usage.db"
mkdir -p "$T/.codescout"
mkdb "$DB"
wrote "$DB" "$B" edit_file '{"path":"docs/boxes/q/e.md"}' success "$(date -u -d '-10 minutes' '+%Y-%m-%d %H:%M:%S.000')"
wrote "$DB" "$A" call:box '{"key":"q","verb":"edit","args":[],"written_paths":["docs/boxes/q/e.md"]}' success "$(date -u -d '-1 minutes' '+%Y-%m-%d %H:%M:%S.000')"
echo changed-by-a > docs/boxes/q/e.md
CODESCOUT_USAGE_DB="$DB" CLAUDE_CODE_SESSION_ID="$A" git add -- docs/boxes/q/e.md
eq "call:box own write clears peer's older edit_file (owner)" "$(owner_of docs/boxes/q/e.md)" "$A"
eq "call:box own write clears peer's older edit_file (route)" "$(route_of docs/boxes/q/e.md)" "named"
has "call:box own write lets guard pass" "$(guard "$A")" "EXIT=0"
rm -rf "$T"

# 2. Peer's call:box write triggers foreign-writer refusal.
new_repo
mkdir -p docs/boxes/q
echo base > docs/boxes/q/e.md
git add -A > /dev/null 2>&1
git commit -qm base
DB="$T/.codescout/usage.db"
mkdir -p "$T/.codescout"
mkdb "$DB"
wrote "$DB" "$B" call:box '{"key":"q","verb":"edit","args":[],"written_paths":["docs/boxes/q/e.md"]}' success
echo changed-by-b > docs/boxes/q/e.md
CODESCOUT_USAGE_DB="$DB" CLAUDE_CODE_SESSION_ID="$A" git add -- docs/boxes/q/e.md
eq "call:box peer write records peer as owner" "$(owner_of docs/boxes/q/e.md)" "$B"
eq "call:box peer write records named-foreign route" "$(route_of docs/boxes/q/e.md)" "named-foreign"
out="$(guard "$A")"
has "call:box peer write refuses guard" "$out" "EXIT=1"
has "call:box peer write names peer" "$out" "$B"
rm -rf "$T"

# 3. Partial call:box write (outcome=error with written_paths) still attributes;
#    refused call:box (outcome=error without written_paths) does not.
new_repo
mkdir -p docs/boxes/q
echo base > docs/boxes/q/e.md
echo base > docs/boxes/q/r.md
git add -A > /dev/null 2>&1
git commit -qm base
DB="$T/.codescout/usage.db"
mkdir -p "$T/.codescout"
mkdb "$DB"
wrote "$DB" "$B" call:box '{"key":"q","verb":"promote","args":[],"written_paths":["docs/boxes/q/e.md"]}' error
wrote "$DB" "$B" call:box '{"key":"q","verb":"edit","args":[]}' error
echo partial-b > docs/boxes/q/e.md
echo mine-a > docs/boxes/q/r.md
CODESCOUT_USAGE_DB="$DB" CLAUDE_CODE_SESSION_ID="$A" git add -- docs/boxes/q/e.md docs/boxes/q/r.md
eq "call:box partial exit-1 write still attributes peer" "$(owner_of docs/boxes/q/e.md)" "$B"
eq "call:box partial exit-1 write sets named-foreign" "$(route_of docs/boxes/q/e.md)" "named-foreign"
has "call:box partial exit-1 write refuses guard" "$(guard "$A")" "EXIT=1"
eq "call:box refused error without written_paths does not attribute" "$(owner_of docs/boxes/q/r.md)" "$A"
eq "call:box refused error keeps named route" "$(route_of docs/boxes/q/r.md)" "named"
rm -rf "$T"

# 4. Worktree project_root isolation for call:box written_paths.
new_repo
mkdir -p docs/boxes/q
echo base > docs/boxes/q/e.md
git add -A > /dev/null 2>&1
git commit -qm base
DB="$T/.codescout/usage.db"
mkdir -p "$T/.codescout"
mkdb "$DB"
wrote "$DB" "$B" call:box '{"key":"q","verb":"edit","args":[],"written_paths":["docs/boxes/q/e.md"]}' success
in_tree "$DB" "/some/other/worktree"
echo mine-here > docs/boxes/q/e.md
CODESCOUT_USAGE_DB="$DB" CLAUDE_CODE_SESSION_ID="$A" git add -- docs/boxes/q/e.md
eq "call:box write in another project_root does not match here" "$(owner_of docs/boxes/q/e.md)" "$A"
eq "call:box other project_root keeps named route" "$(route_of docs/boxes/q/e.md)" "named"
has "call:box other project_root lets guard pass" "$(guard "$A")" "EXIT=0"
rm -rf "$T"

echo
echo "passed=$PASS failed=$FAIL"
[ "$FAIL" = "0" ]
