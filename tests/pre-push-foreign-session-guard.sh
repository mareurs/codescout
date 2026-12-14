#!/usr/bin/env bash
#
# Discrimination matrix for `scripts/pre-push-foreign-session-guard.sh`.
#
# WHY THIS EXISTS
# ---------------
# The guard refuses a push that would publish another session's commits
# (docs/trackers/observer-blindness.md OB-20), and it is the kind of guard that
# fails silently in the wrong direction: one that refuses everything looks exactly as
# safe as one that works, right up until someone disables it, and one that refuses
# nothing looks identical to a quiet week.
#
# So every case below is a DISCRIMINATION — each asserts silence where silence is
# required AND refusal where refusal is required. Same posture as
# `tests/hooks-discrimination.sh`, whose idiom this borrows.
#
# HERMETIC ON PURPOSE. Every case builds its own throwaway repo under $TMPDIR with
# commits whose `Session-Id` trailers this file controls. It never reads this checkout's
# history: the first version of these cases cited live SHAs from the unpushed pile, which
# made the suite a measurement of one instant — `experiments` is rebased after every ship,
# so those SHAs die and the test would have started failing for a reason having nothing to
# do with the guard.
#
# VERIFYING THE LIVE GUARD BY DISABLING IT IS A TRADE WITH A DIRECTION. To confirm the
# shim degrades open, this session parked `scripts/pre-push-foreign-session-guard.sh` and
# ran `--check` and a real `git push --dry-run` against the same state. That is the
# stronger evidence — both exits observed in one state, and reading a predicate cannot rule
# out an earlier line returning first — but for the seconds it runs, the guard is OFF on a
# tree four sessions share, which is precisely the window the guard exists to cover.
# Verifying a safety mechanism by disabling it creates the state it protects against.
#
# The cheaper alternative, which `codescout-7f` used to confirm the same claim: read the
# predicate (`install-hooks.sh`'s `[ ! -x "$PROJECT_ROOT/$target" ]` arm) and exercise the
# instrument in the HEALTHY state as a positive control. Weaker, and free.
#
# On a single-session checkout the disable costs nothing and you should always take it.
# Here it is not free, and neither party priced it at the time. Prefer the cases below —
# they disable nothing, because every one of them runs in a throwaway repo.
#
# Usage:
#   tests/pre-push-foreign-session-guard.sh     # non-zero exit on any failure

set -uo pipefail

# Each case declares its own harness; never inherit an enclosing Codex/explicit context.
unset CODEX_SESSION_ID CODEX_THREAD_ID CODESCOUT_CONTEXT_FILE ANTIGRAVITY_CONVERSATION_ID ANTIGRAVITY_SOURCE_METADATA

GUARD="$(cd "$(dirname "$0")/../scripts" && pwd)/pre-push-foreign-session-guard.sh"
ZERO="0000000000000000000000000000000000000000"

ALICE="aaaaaaaa-1111-2222-3333-444444444444"
BOB="bbbbbbbb-5555-6666-7777-888888888888"
CAROL="cccccccc-9999-0000-1111-222222222222"

PASS=0
FAIL=0
ok() { echo "  PASS  $1"; PASS=$((PASS + 1)); }
no() {
    echo "  FAIL  $1"
    [ -n "${2:-}" ] && echo "        $2"
    FAIL=$((FAIL + 1))
}
eq() { [ "$2" = "$3" ] && ok "$1" || no "$1" "want exit $3, got $2"; }
has() { [[ "$2" == *"$3"* ]] && ok "$1" || no "$1" "expected to find: $3"; }
hasnt() { [[ "$2" == *"$3"* ]] && no "$1" "should NOT contain: $3" || ok "$1"; }

# Just the per-commit rows of a refusal (`    <sha8>  <sid>  <subject>`). Asserting
# "your sid is absent from the OUTPUT" would be wrong: the message prints `Your session
# id: <you>` on purpose, so the scope of that claim is the report rows, not the page.
report_rows() { printf '%s' "$1" | grep -E '^    [0-9a-f]{8}  ' || true; }

[ -x "$GUARD" ] || { echo "FATAL: $GUARD is not executable"; exit 1; }

# EVERY SCRATCH DIR LIVES UNDER ONE ROOT, removed by one EXIT trap. Each `new_repo` call makes a
# directory and the suite used to remove none of them (about 50 per run). One root rather than a
# list of paths: a list cannot be appended to from inside a `$(...)` subshell, and a root also
# covers the sibling worktree dirs and any case added later, with nothing to keep in step.
# The recursive rm only ever names the directory this run created.
SUITE_TMP="$(mktemp -d "${TMPDIR:-/tmp}/prepush-guard-suite-XXXXXX")"
trap 'rm -rf "$SUITE_TMP"' EXIT

# ---------------------------------------------------------------- throwaway repo builder
# commit <sid|-> <subject>   — `-` means NO trailer, the plain-terminal case.
REPO=""
new_repo() {
    REPO="$(mktemp -d "$SUITE_TMP/XXXXXX")"
    git -C "$REPO" init -q -b main
    git -C "$REPO" config user.email t@example.invalid
    git -C "$REPO" config user.name  Test
    # No hooks: this suite tests the guard directly, not the stamping hook.
    git -C "$REPO" config core.hooksPath /dev/null
}
commit() {
    local sid="$1" subject="$2" msg
    echo "$RANDOM$RANDOM" >> "$REPO/f.txt"
    git -C "$REPO" add f.txt
    if [ "$sid" = "-" ]; then
        msg="$subject"
    else
        printf -v msg '%s\n\nCo-Authored-By: T <t@example.invalid>\nSession-Id: %s' "$subject" "$sid"
    fi
    git -C "$REPO" commit -q -m "$msg"
}
sha() { git -C "$REPO" rev-parse "${1:-HEAD}"; }

# run <pusher-sid|-> <ack|-> <stdin-line>  -> sets OUT, EC
OUT=""; EC=0
run() {
    local pusher="$1" ack="$2" line="$3"
    local -a env=()
    [ "$pusher" != "-" ] && env+=("CLAUDE_CODE_SESSION_ID=$pusher")
    [ "$ack" != "-" ] && env+=("CODESCOUT_PUSH_ACK=$ack")
    # Optional, set only by the publish-hold section: a throwaway HOME so resolve_sids never
    # reads this machine's session registry, and a directory prepended to PATH so a `git`
    # shim can fail one specific lookup. Both are unset everywhere else.
    [ -n "${RUN_HOME:-}" ] && env+=("HOME=$RUN_HOME")
    [ -n "${RUN_PATH_PREFIX:-}" ] && env+=("PATH=$RUN_PATH_PREFIX:$PATH")
    # `timeout` is load-bearing, not defensive tidiness. The guard's refusal banner is an
    # UNQUOTED heredoc, so a stray backtick in its prose becomes a command substitution that
    # bash runs while expanding it -- and if that command blocks, `cat` never completes and
    # this capture waits forever. Without the timeout a hang HANGS THE SUITE rather than
    # redding it, which is strictly worse than a failure: no assertion reports, no exit code
    # is produced, and CI shows a job that never finished instead of a test that failed.
    # Measured 2026-09-07, docs/issues/archive/2026-09-07-the-pre-push-guards-refusal-text-executes-its-own-example-commands.md.
    OUT="$(printf '%s\n' "$line" | (cd "$REPO" && timeout 20 env -u CLAUDE_CODE_SESSION_ID -u CODESCOUT_PUSH_ACK "${env[@]}" "$GUARD" "${RUN_REMOTE:-origin}" git@example.invalid:x) 2>&1)"
    EC=$?
}

echo
echo "== a push carrying only your own commits =="
new_repo
commit "$ALICE" "alice one"; BASE=$(sha)
commit "$ALICE" "alice two"; TIP=$(sha)
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $BASE"
eq  "allowed"                        "$EC" 0
eq  "and says nothing at all"        "$(printf '%s' "$OUT" | wc -c)" 0

echo
echo "== a push carrying another session's commit =="
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB"   "bob's withheld work"
commit "$ALICE" "alice on top"; TIP=$(sha)
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $BASE"
eq  "refused"                        "$EC" 1
has "names the foreign sid"          "$OUT" "$BOB"
has "names the offending subject"    "$OUT" "bob's withheld work"
hasnt "your own commits are not in the report" "$(report_rows "$OUT")" "$ALICE"
hasnt "nor is your own subject"       "$(report_rows "$OUT")" "alice on top"
has "offers the ack, prefilled"      "$OUT" "CODESCOUT_PUSH_ACK=\"$BOB\""
has "points at the class"            "$OUT" "OB-20"

# resolve_sids lives in scripts/resolve-sids.sh and the guard sources it. A guard copied
# ALONE (no sibling file) must still refuse and print the bare sid: the fallback degrades to
# `?`, never to a wrong "LIVE"/"gone". The positive assertions prove the copy ran at all, so
# the absence assertion cannot pass on a dead script.
echo
echo "== a guard without resolve-sids.sh beside it still refuses and prints the bare sid =="
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB"   "bob's withheld work"
commit "$ALICE" "alice on top"; TIP=$(sha)
GUARD_REAL="$GUARD"
LONE_DIR="$(mktemp -d "$SUITE_TMP/lone-XXXXXX")"
cp "$GUARD_REAL" "$LONE_DIR/pre-push-foreign-session-guard.sh"
cp "$(dirname "$GUARD_REAL")"/publish-identity.{sh,py} "$(dirname "$GUARD_REAL")/../bundled/session_context.py" "$LONE_DIR/"
GUARD="$LONE_DIR/pre-push-foreign-session-guard.sh"
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $BASE"
LONE_OUT="$OUT"; LONE_EC="$EC"
GUARD="$GUARD_REAL"
eq    "lone copy: refused"                   "$LONE_EC" 1
has   "lone copy: prints the bare sid"       "$LONE_OUT" "$BOB"
has   "lone copy: ran far enough to name the class" "$LONE_OUT" "OB-20"
hasnt "lone copy: never claims LIVE"         "$LONE_OUT" "LIVE"
# Only the fallback produces these two: its `?` state reaches the banner, and the function
# exists at all. With resolve_sids undefined the table is empty, the state prints as `[]`, and
# bash reports `command not found` -- yet the three assertions above would still pass.
has   "lone copy: fallback state reaches the banner as [?]" "$LONE_OUT" "[?]"
hasnt "lone copy: resolve_sids is defined"   "$LONE_OUT" "command not found"
rm -r "$LONE_DIR"
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $BASE"
eq    "original guard with its sibling: refused" "$EC" 1
has   "original guard: prints the bare sid"  "$OUT" "$BOB"

# THE REMEDY TEXT, ASSERTED AS SHAPE RATHER THAN AS PROSE.
#
# Every other assertion in this file is about the guard's PREDICATE -- who gets refused.
# None was about where the refusal SENDS you, and that is how the first version shipped
# saying only "ASK THE AUTHOR": a party who can report what they were told and cannot
# grant. Four sessions followed it and held eight hours while the pile went 2 -> 14, and a
# 54-assertion suite stayed green throughout, because the predicate was never wrong.
#
# Pinning the sentence would red on every rewording and is rightly avoided -- but pinning
# the SHAPE does not. These two lines survive a complete rewrite of the message and fail
# exactly when someone deletes the second step, which is the mutation that produced
# tonight. Deliberately weak, and say so rather than bank it: it cannot tell you the remedy
# is CORRECT, only that both addressees are still named. "The sideways-only form cannot
# silently return" is the whole claim.
#
# Proposed by sessionId 4a2f34f7-0669-487d-9ce9-39b77881642f, retracting their own "there
# may be no fix" -- which this file had already recorded as correct, and which was
# over-stated in the direction of giving up.
has "remedy names the AUTHOR step"   "$OUT" "AUTHOR"
has "remedy names the OPERATOR step" "$OUT" "OPERATOR"

# THE THIRD ADDRESSEE-SHAPED FAILURE, FOUND BY USING THE GUARD RATHER THAN BY READING IT.
#
# The two assertions above fixed a message that named ONE party. They cannot catch a
# message that names both parties and asks the WRONG QUESTION of the first. Shipped text
# read "ASK THE AUTHOR WHETHER IT IS WITHHELD", a binary -- and on the guard's first real
# refusal (2026-09-07) the author's true state was neither branch: not withheld, and not
# cleared either, because "push only when the user asks" is every session's standing
# instruction, so an author mid-task holds no authorisation to give. They replied "do not
# wait on me". A reader taking "not withheld" as clearance satisfies the guard and bypasses
# it in one step, and the old closing line -- "the author is the only one who can clear it"
# -- actively sent them to wait on that party.
#
# Same reasoning as above: the sentence is not pinned, the SHAPE is. This reds on deleting
# the third state and survives rewording it, and "not withheld is not cleared" is the whole
# claim. Note what made it findable: the predicate was correct, both addressees were named,
# and the suite was green -- it took a real author in the uncovered state to surface it.
# Reported by sessionId 8dba66b0-af4b-4cda-a333-54a0605b318e, who was that author.
has "remedy names the UNCLEARED third state" "$OUT" "UNCLEARED"

# THE RESOLUTION, WHICH THE GUARD WITHHELD WHILE CORRECTLY DESCRIBING THE PROBLEM.
#
# Every version up to now told you who to ask and never what the exit looks like. There is a
# mechanical one: an interleaved stack clears BY ITSELF, at any depth, because each commit
# becomes pushable by its own author as soon as the one below is published. Push yours, say
# "done", they push theirs. Nobody acks a foreign sid; nobody's operator is asked to authorise
# another session's work. Demonstrated 2026-09-07 on a six-deep stack across three sessions --
# two rungs in under a minute, after it had stood blocked with both parties correctly refusing.
#
# The eight-hour standoff in OB-20 was FOUR sessions failing to find this, and the guard written
# afterwards still did not name it: describing a blocker accurately is not the same as naming its
# exit, and a reader who has the diagnosis and no procedure waits. That is a distinct failure from
# the two above -- not a missing addressee, not an unanswerable question, but a correct message
# with no way out of it.
#
# Reds on deleting the ladder, survives rewording it. Property found by sessionId
# 8dba66b0-af4b-4cda-a333-54a0605b318e, by using the guard rather than reading it -- the second
# time that route beat review on this same file in one morning.
has "remedy names the LADDER resolution" "$OUT" "LADDER"

# THE LADDER'S TWO FAILURE MODES, BOTH FOUND ONE RUNG AFTER IT SHIPPED.
#
# The assertion above only checks the exit is named. It passed against text claiming the ladder
# "holds at any depth and any interleaving" -- an over-claim measured false within the hour.
#
# STALLS: the ladder needs every author CLEARED, not merely identified. An author in the
# not-withheld-but-UNCLEARED state cannot take their rung, and everything above it stalls. Then
# the ladder reverts to the original question, asked of YOUR operator. Found by being on the
# receiving end of it: sessionId 4eac25ba-b181-4dac-a5a1-ec88502a5bc5 declined to push their own
# rungs precisely because a peer cannot stand in for an operator -- the correct call, and the
# mirror of this guard's own rule.
#
# EXPIRES: a rung assignment is valid only at its derivation instant, and it decays SILENTLY
# TOWARD THE HARM. "I am last, blocking nobody" is true when formed; the natural next move for a
# session that believes it is last is to stop using refspecs, because being last is exactly when
# the branch name is safe. When the belief goes stale that push publishes everyone beneath. Argued
# by sessionId 8dba66b0-af4b-4cda-a333-54a0605b318e against my own "wait until it bites once",
# which was wrong here for a reason about the failure mode rather than about caution: waiting to
# observe it means the observation ARRIVES AS the incident. Same shape as the peer-count timestamp
# rule, which did not wait for one either. Corroborated the same morning by a five-commit ordering
# that re-ordered between being sent and being read.
#
# Two tokens, two deletions, two reds. Neither is pinned prose.
has "remedy names the STALLS precondition" "$OUT" "STALLS"
has "remedy names that a rung EXPIRES"    "$OUT" "EXPIRES"
# THE READER WITH NO RUNG, FOUND IN THE GUARD'S FIRST REAL ACK-USE.
#
# The three assertions above check that the exit is NAMED and BOUNDED. None checks that the reader
# is ROUTED to the right one of them. The ladder and the rev-list advice both assume the reader is
# AT a rung; a reader on TOP of a stack whose authors are all uncleared has neither a rung nor a
# refspec, and the text reaches the ladder first -- correct in general and a dead end here. In that
# configuration the ack is not the exception it reads as further down: it is the ONLY route, and it
# goes to their operator.
#
# This is a distinct failure from the three above, and the distinction is what earns a fourth
# assertion: not a missing addressee, not an unanswerable question, not an unnamed exit, but a
# correctly-named exit the reader is steered PAST. A message can hold every route and still route
# you wrongly.
#
# Observed rather than reasoned -- it is the exact shape of this guard's first real ack-use: three
# authors, one uncleared, the pusher on top of the stack. Reported by sessionId
# 8dba66b0-af4b-4cda-a333-54a0605b318e, who was that pusher.
has "remedy routes a reader with NO RUNG to the ack" "$OUT" "NO RUNG AND NO REFSPEC"
# THE AUTHORISATION ITSELF DECAYS, AND THE BRANCH NAME HIDES IT.
#
# Every assertion above is about the refusal: who is named, which exit, whether the reader is
# routed to it. None is about what happens AFTER an operator says yes. An authorisation names a
# SET of commits; `git push origin <branch>` sends a PREFIX; they coincide only if nothing lands
# in between. On a five-session tree that is the unusual case.
#
# The failure needs no error from anyone. Ordinary churn opens it, the branch name still reads as
# "the thing I was told to push", and it fails toward publishing work the operator never saw --
# silent, and toward the harm. Measured 2026-09-07 with a ninety-second window: a fourth commit
# from another session landed on top of an authorised three-commit stack while the operator was
# answering. Caught only by comparing the decided set against the live range before pushing.
#
# This is the FIFTH distinct defect in this remedy text and the first that is not about the
# refusal at all -- it is about the state the reader enters once the guard has been satisfied.
# A guard that is correct up to the moment it stops applying is still leaving a cliff there.
has "remedy warns that an authorisation NAMES A SET, not a prefix" "$OUT" "AN AUTHORISATION NAMES A SET"



echo
echo "== the ack is per-session, not a switch =="
run "$ALICE" "$BOB"   "refs/heads/main $TIP refs/heads/main $BASE"
eq  "acking the right sid allows"    "$EC" 0
run "$ALICE" "$CAROL" "refs/heads/main $TIP refs/heads/main $BASE"
eq  "acking a DIFFERENT sid still refuses" "$EC" 1
run "$ALICE" "all"    "refs/heads/main $TIP refs/heads/main $BASE"
eq  "ack=all allows"                 "$EC" 0

echo
echo "== two foreign sessions: the ack must name both =="
new_repo
commit "$ALICE" "base"; BASE=$(sha)
commit "$BOB"   "bob work"
commit "$CAROL" "carol work"; TIP=$(sha)
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $BASE"
eq  "refused"                        "$EC" 1
# Order is git-log order (newest first), not commit order, so assert MEMBERSHIP rather
# than a concatenation — pinning the string would test the traversal, not the guard.
ACKLINE="$(printf '%s' "$OUT" | grep -F 'CODESCOUT_PUSH_ACK=' || true)"
has "prefilled ack names bob"        "$ACKLINE" "$BOB"
has "prefilled ack names carol"      "$ACKLINE" "$CAROL"
run "$ALICE" "$BOB" "refs/heads/main $TIP refs/heads/main $BASE"
eq  "acking one of two still refuses" "$EC" 1
run "$ALICE" "$BOB,$CAROL" "refs/heads/main $TIP refs/heads/main $BASE"
eq  "acking both allows"             "$EC" 0

echo
echo "== a commit with NO trailer is reported, never attributed =="
# REGRESSION, and the reason this file exists at its current shape. With a TAB
# delimiter, `sha<TAB><TAB>subject` collapses (tab is IFS whitespace) and the SUBJECT
# lands in the sid field: every untrailered commit was refused as foreign, "authored by"
# its own subject line. Observed red before the fix. The guard now uses 0x1F.
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "-"      "a plain terminal commit"; TIP=$(sha)
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $BASE"
eq  "allowed, not refused"           "$EC" 0
has "but reported"                   "$OUT" "no Session-Id trailer"
has "and named"                      "$OUT" "a plain terminal commit"
hasnt "subject never read as a sid"  "$OUT" "CODESCOUT_PUSH_ACK=\"a plain terminal commit\""
hasnt "and no refusal banner"        "$OUT" "REFUSING"

echo
echo "== untrailered AND foreign: report the one, refuse for the other =="
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "-"      "terminal commit"
commit "$BOB"   "bob work"; TIP=$(sha)
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $BASE"
eq  "refused"                        "$EC" 1
has "still reports the untrailered"  "$OUT" "no Session-Id trailer"
has "refuses for the foreign one"    "$OUT" "$BOB"

echo
echo "== a partial refspec publishes a PREFIX, and the guard follows it =="
# The escape that matters: the author of a bottom commit can always publish it alone,
# and nobody else can publish it by pushing their own work on top.
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB"   "bob bottom"; BOB_C=$(sha)
commit "$ALICE" "alice above bob"; TIP=$(sha)
run "$BOB"   - "refs/heads/main $BOB_C refs/heads/main $BASE"
eq  "bob may publish bob's own commit"        "$EC" 0
run "$ALICE" - "refs/heads/main $BOB_C refs/heads/main $BASE"
eq  "alice may not publish it for him"        "$EC" 1
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $BASE"
eq  "nor by pushing her own work above it"    "$EC" 1

echo
echo "== cases the guard must stay out of =="
new_repo
commit "$ALICE" "base"; BASE=$(sha)
commit "$BOB"   "bob work"; TIP=$(sha)
run "-"      - "refs/heads/main $TIP refs/heads/main $BASE"
eq  "no session id (a human): allowed, silent" "$EC" 0
eq  "  and truly silent"             "$(printf '%s' "$OUT" | wc -c)" 0
run "$ALICE" - "refs/heads/main $ZERO refs/heads/main $BASE"
eq  "branch deletion: allowed"       "$EC" 0
run "$ALICE" - ""
eq  "empty stdin: allowed"           "$EC" 0

echo
echo "== a brand-new remote branch does not enumerate all of history =="
# remote_sha is all-zeros for a branch the remote has never seen. Without `--not
# --remotes` the range is the whole history and the guard refuses on the first ancestor
# it meets, which would make every new branch unpushable.
new_repo
commit "$BOB"   "ancient, already published"
git -C "$REPO" update-ref refs/remotes/origin/main HEAD
commit "$ALICE" "new work"; TIP=$(sha)
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $ZERO"
eq  "allowed: bob's published commit is not re-litigated" "$EC" 0

echo
echo "== the generated shim degrades OPEN when its target is missing =="
# WHY THIS IS HERE, AND WHY IT DOES NOT ASSERT AGAINST A HAND-WRITTEN SHIM.
#
# Everything above tests the guard SCRIPT. The shim in `.git/hooks/` is a separate
# member with, until this section, zero assertions — and the suite's own headline count
# concealed that: "34 passed" is an aggregate over the guard, and an aggregate reads as
# coverage for both members. That is this repo's population-vs-member law turned on its
# own test suite. Raised by sessionId ba061586-6581-4656-b0c5-acad83474de5, who ran the
# discrimination before saying so.
#
# What it guards: `exec` on a missing target exits 127, and git refuses on any non-zero
# hook exit, so losing the guard clause in `install_shim` would make EVERY push in the
# checkout fail with a bare "No such file or directory". The suite would have stayed
# green through that.
#
# It regenerates the shim from the REAL `scripts/install-hooks.sh`, copied byte-for-byte
# into a throwaway repo — `install_shim` is not sourceable, and the script cds to its own
# `$0/..`, so a copy is how you make it generate somewhere else. Asserting against a
# shim written here would be a second implementation checking itself; mutating
# `install_shim` must turn this red.
INSTALLER="$(cd "$(dirname "$0")/../scripts" && pwd)/install-hooks.sh"
new_repo
mkdir -p "$REPO/scripts" "$REPO/fakebin"
cp "$INSTALLER" "$REPO/scripts/install-hooks.sh"
chmod +x "$REPO/scripts/install-hooks.sh"
# A stub keeps `pre-commit install` from aborting the script in a repo with no config.
# The framework stage is not what this section is about.
printf '#!/bin/sh\nexit 0\n' > "$REPO/fakebin/pre-commit"
chmod +x "$REPO/fakebin/pre-commit"
git -C "$REPO" config --unset core.hooksPath 2>/dev/null || true
commit "$ALICE" "seed"

# The targets must EXIST at install time — `install_shim` refuses to wire a hook whose
# script is missing, which is a sound precondition and means the vanishing has to happen
# AFTER installation. That is the real hazard anyway: `git clean`, a branch switch, or a
# checkout predating the script, on a checkout where the hook is already wired.
for t in pre-push-foreign-session-guard post-index-change-stage-log; do
    printf '#!/usr/bin/env bash\necho "GUARD-RAN" >&2\nexit 1\n' > "$REPO/scripts/$t.sh"
    chmod +x "$REPO/scripts/$t.sh"
done
( cd "$REPO" && PATH="$REPO/fakebin:$PATH" bash scripts/install-hooks.sh ) > "$REPO/install.log" 2>&1

SHIM="$REPO/.git/hooks/pre-push"
TARGET="$REPO/scripts/pre-push-foreign-session-guard.sh"
# MUST run with cwd inside the throwaway. The shim resolves its repo at RUN time
# (`git rev-parse --show-toplevel`) — that is its documented feature, the one that makes
# it survive the checkout moving. Invoked from anywhere else it resolves to THIS repo and
# execs the live guard, so the assertions below silently measure the wrong repository:
# first written that way, and it reported exit 0 with empty output for every case.
fire() {
    # No pipe into the shim. The line is built FIRST and handed over as a here-string, so there is
    # no writer that can lose a race to a shim which exits without reading stdin: a pipe plus
    # `pipefail` turned that lost race into exit 141 (SIGPIPE) in place of the shim's own status.
    local line
    line="$(printf 'refs/heads/main %s refs/heads/main %s' "$(sha)" "$ZERO")"
    OUT="$(cd "$REPO" && CLAUDE_CODE_SESSION_ID="$ALICE" "$SHIM" origin git@example.invalid:x 2>&1 <<<"$line")"
    EC=$?
}
if [ ! -x "$SHIM" ]; then
    no "installer produced a pre-push shim" "see $REPO/install.log"
else
    ok "installer produced a pre-push shim"

    # Case B first: the shim really delegates. Without this, Case A cannot tell
    # degrade-open from a shim that exits 0 unconditionally.
    fire
    eq  "target present: shim delegates"      "$EC" 1
    has "target present: guard actually ran"  "$OUT" "GUARD-RAN"
    hasnt "no spurious warning"               "$OUT" "missing or not executable"

    # Case A: the target vanishes after install.
    mv "$TARGET" "$TARGET.parked"
    fire
    eq  "target vanished: does NOT block"     "$EC" 0
    has "target vanished: says so, loudly"    "$OUT" "missing or not executable"
    # Correctly PAIRED, not load-bearing: this is monotone under the drop-the-clause
    # mutation (a bare `exec` on a missing target prints nothing either), so it cannot
    # fire on its own. It is here to stop a degrade-open shim that silently succeeds
    # while still somehow invoking the target. Do not credit it with catching the
    # mutation; #5 and #6 do that. Noted by sessionId ba061586-6581-4656-b0c5-acad83474de5.
    hasnt "and does not silently run nothing" "$OUT" "GUARD-RAN"

    # THE FLAKE THIS PINS. fire() used to feed the shim through a pipe whose writer runs a
    # command substitution (`git rev-parse`) BEFORE it writes. This shim exits 0 without reading
    # stdin, so when the writer lost the race the late write hit a closed pipe (SIGPIPE) and
    # `pipefail` reported 141 instead of the shim's 0. Measured on the real fire(): 0 of 3000
    # fires on an idle machine, 53 of 3000 under CPU load (128 busy loops on 64 CPUs). Only an
    # exit-0 shim shows it: under pipefail the RIGHTMOST non-zero status wins, so an exit-1 shim
    # hides the SIGPIPE.
    # Pinned deterministically, not statistically: a `git` wrapper sleeps in exactly the writer's
    # `git -C <dir> rev-parse HEAD` and nowhere else (the shim's own rev-parse is untouched), so the
    # writer is reliably slower than the shim. The old pipe form then fails every time.
    SLOW_BIN="$(mktemp -d "$SUITE_TMP/slowgit-XXXXXX")"
    REAL_GIT="$(command -v git)"
    printf '%s\n' '#!/usr/bin/env bash' \
        'if [ "${1:-}" = "-C" ] && [ "${3:-}" = "rev-parse" ] && [ "${4:-}" = "HEAD" ]; then : > "$0.hit"; sleep 0.3; fi' \
        "exec \"$REAL_GIT\" \"\$@\"" > "$SLOW_BIN/git"
    chmod +x "$SLOW_BIN/git"
    PATH="$SLOW_BIN:$PATH" fire
    eq  "target vanished, writer slower than the shim: still exits 0 (no SIGPIPE)" "$EC" 0
    has "and it still said so"                "$OUT" "missing or not executable"
    # Positive control: the wrapper really sat in the writer, so the case above cannot pass vacuously.
    if [ -e "$SLOW_BIN/git.hit" ]; then ok "the slowed writer really ran"; else no "the slowed writer really ran" "wrapper never matched sha()'s git call"; fi

    # And it recovers rather than latching.
    mv "$TARGET.parked" "$TARGET"
    fire
    eq  "target restored: refuses again"      "$EC" 1
fi

echo
echo "== install-hooks.sh --check refuses a STALE shim, not just a missing one =="
# `--check` is the ONLY thing that ever inspects the installed artifact rather than the
# generator, and until 2026-09-06 its predicate was `grep -q "$target" "$dest"` -- "does
# the shim mention the target path". Every shim this repo has ever written mentions it,
# including the pre-degrade-open shape, so the predicate was monotone under exactly the
# drift that matters. A checkout wired before that clause and never re-installed keeps the
# `exec`-on-missing 127 trap while `--check` says ok. Measured by sessionId
# ba061586-6581-4656-b0c5-acad83474de5 in a throwaway before reporting it.
#
# This section is also `--check`'s FIRST caller. tests/hook_config.rs:263 records that
# nothing ran it -- "no CI job, no test, no task runner reference, only a line of prose" --
# so it was unreachable AND wrong in the same direction, and wiring up the caller without
# fixing the predicate would have wired up an instrument that answers ok.
#
# THE STUB LIST BELOW IS LOAD-BEARING AND GREW ON 2026-09-07. `install-hooks.sh` gained a
# pre-commit shim when the framework was retired (074b749e), so `--check` now resolves a THIRD
# target, `scripts/pre-commit-run.sh`. Omit it from this fixture and the aggregate exits 1 while
# the pre-push line still reports `shim matches generator` -- an unrelated hook`s failure wearing
# this section`s name, which is the exact confusion the paired assertion below exists to catch.
# It caught it. Add a stub here whenever install-hooks.sh learns a new target.
new_repo
mkdir -p "$REPO/scripts" "$REPO/fakebin"
cp "$INSTALLER" "$REPO/scripts/install-hooks.sh"
chmod +x "$REPO/scripts/install-hooks.sh"
# The stub must WRITE the framework's hook, not just exit 0. `--check`'s framework arm
# looks for `generated by pre-commit` in .git/hooks/pre-commit, so a stub that installs
# nothing makes the script's aggregate exit 1 for a reason unrelated to the shim -- which
# would have made every assertion below pass or fail on the wrong cause.
cat > "$REPO/fakebin/pre-commit" <<'PC'
#!/bin/sh
[ "${1:-}" = "install" ] || exit 0
d="$(git rev-parse --git-dir)/hooks"
mkdir -p "$d"
printf '#!/bin/sh\n# generated by pre-commit\nexit 0\n' > "$d/pre-commit"
chmod +x "$d/pre-commit"
PC
chmod +x "$REPO/fakebin/pre-commit"
# `prepare-commit-msg-session-id` joined this list on 2026-09-07: `--check`'s opt-in arm now
# routes through `install_shim`, so it resolves that target too. Without the stub it reports
# MISSING and fails the aggregate for a reason unrelated to whatever section is asserting.
for t in pre-push-foreign-session-guard post-index-change-stage-log pre-commit-run prepare-commit-msg-session-id; do
    printf '#!/usr/bin/env bash\nexit 0\n' > "$REPO/scripts/$t.sh"
    chmod +x "$REPO/scripts/$t.sh"
done
commit "$ALICE" "seed"
# new_repo sets core.hooksPath=/dev/null so throwaway commits run no hooks; install-hooks.sh
# correctly REFUSES while it is set (that is its documented hooksPath trap). Unset it after
# the seed commit, before installing. Omitting this makes every assertion below fail on the
# refusal banner rather than on anything to do with shims.
git -C "$REPO" config --unset core.hooksPath 2>/dev/null || true
( cd "$REPO" && PATH="$REPO/fakebin:$PATH" bash scripts/install-hooks.sh ) >/dev/null 2>&1

# Asserts BOTH the aggregate exit (what a real caller reads) and the pre-push line (the
# member this section is about). The aggregate alone would let an unrelated hook's failure
# masquerade as this one's -- which is the same population/member confusion that put this
# section here in the first place.
check() {
    OUT="$( cd "$REPO" && PATH="$REPO/fakebin:$PATH" bash scripts/install-hooks.sh --check 2>&1 )"
    EC=$?
}

check
eq  "a freshly installed shim passes --check"   "$EC" 0
has "and says it matched the generator"         "$OUT" "shim matches generator"

# Plant the pre-2026-09-06 shape: mentions the target, has no degrade-open clause.
STALE_SHIM="$REPO/.git/hooks/pre-push"
cat > "$STALE_SHIM" <<'OLD'
#!/usr/bin/env bash
# Installed by scripts/install-hooks.sh. Thin shim: edit the tracked script, not this.
set -uo pipefail
root="$(git rev-parse --show-toplevel 2>/dev/null)" || exit 0
exec "$root/scripts/pre-push-foreign-session-guard.sh" "$@"
OLD
chmod +x "$STALE_SHIM"

# THE DISCRIMINATION. First establish that the OLD predicate is satisfied by this file --
# otherwise the new check passing proves nothing about being stronger.
if grep -q "scripts/pre-push-foreign-session-guard.sh" "$STALE_SHIM"; then
    ok "the stale shim satisfies the OLD grep predicate"
else
    no "the stale shim satisfies the OLD grep predicate" "fixture no longer reproduces the bug"
fi
check
eq  "but --check now REFUSES it"                "$EC" 1
has "and names it stale, not missing"           "$OUT" "STALE"
has "and says it is not inert"                  "$OUT" "NOT inert"
# The FOOTER is the line a skimmer reads, and it collapsed stale into missing after the
# per-hook lines stopped doing so — erring toward the reassuring reading, since "not
# installed" implies inert while the truth is "running the older shape". This run has ZERO
# missing hooks, so the footer has no honest way to say "NOT installed".
hasnt "footer does not call a stale hook missing" "$OUT" "hooks are NOT installed"
has  "footer names the stale state instead"       "$OUT" "hooks are STALE"

# A missing shim must stay distinguishable from a stale one: different remedy, different
# danger, and collapsing them is how the old predicate was reassuring about the worse case.
rm -f "$STALE_SHIM"
check
eq  "a missing shim also refuses"               "$EC" 1
has "but is reported as MISSING"                "$OUT" "MISSING pre-push"
hasnt "not as stale"                            "$OUT" "STALE   pre-push"

# And it recovers: re-installing makes --check pass again.
( cd "$REPO" && PATH="$REPO/fakebin:$PATH" bash scripts/install-hooks.sh ) >/dev/null 2>&1
check
eq  "re-installing clears it"                   "$EC" 0

echo
echo "== --check byte-compares the OPT-IN hook too, not just the unconditional ones =="
# `prepare-commit-msg` is opt-in (`--with-session-id`), so `--check` reports it from a SEPARATE
# `elif` arm rather than through `install_shim`. That arm asked `[ -x "$dest" ]` -- presence --
# while every other hook had moved to a byte-comparison against `render_shim` on 2026-09-06. The
# fix did not reach it because it is not an `install_shim` call site, which is the whole shape of
# the defect: a law implemented at N sites, repaired at N-1.
#
# Measured 2026-09-07 on a real checkout, seconds apart, same shim:
#     scripts/install-hooks.sh --check                     -> ok      prepare-commit-msg
#     scripts/install-hooks.sh --check --with-session-id   -> STALE   prepare-commit-msg
# and `grep -c 'DEGRADE OPEN' .git/hooks/prepare-commit-msg` returned 0 -- the installed shim
# genuinely predated the clause and carried the exec-on-missing-target 127 trap. The reassuring
# word was on the worse state, and the footer stayed silent because `fail` never set.
#
# The two assertions below are the discrimination: the flagged form was ALREADY correct, so
# asserting only on it would prove nothing. It is the unflagged form that regressed, and both
# must now agree.
STALE_PCM="$REPO/.git/hooks/prepare-commit-msg"
cat > "$STALE_PCM" <<'OLD'
#!/usr/bin/env bash
# Installed by scripts/install-hooks.sh. Thin shim: edit the tracked script, not this.
set -uo pipefail
root="$(git rev-parse --show-toplevel 2>/dev/null)" || exit 0
exec "$root/scripts/prepare-commit-msg-session-id.sh" "$@"
OLD
chmod +x "$STALE_PCM"

# Establish the OLD predicate is satisfied, or "the new check refuses it" proves nothing about
# being stronger -- same reasoning as the pre-push section above.
if [ -x "$STALE_PCM" ]; then
    ok "the stale opt-in shim satisfies the OLD -x predicate"
else
    no "the stale opt-in shim satisfies the OLD -x predicate" "fixture no longer reproduces"
fi

check
eq  "--check WITHOUT the flag refuses it"        "$EC" 1
has "and names prepare-commit-msg stale"         "$OUT" "STALE   prepare-commit-msg"

OUT="$( cd "$REPO" && PATH="$REPO/fakebin:$PATH" bash scripts/install-hooks.sh --check --with-session-id 2>&1 )"
has "and the flagged form agrees with it"        "$OUT" "STALE   prepare-commit-msg"

# Absent must stay distinguishable from stale, and must NOT fail the run: this stage is opt-in,
# so a checkout that never asked for it is healthy. Reporting MISSING here would make the
# fix louder than the defect.
rm -f "$STALE_PCM"
check
has "an absent opt-in hook reports off"          "$OUT" "off     prepare-commit-msg"
hasnt "not as missing"                           "$OUT" "MISSING prepare-commit-msg"
eq  "and does not fail the run"                  "$EC" 0

echo
echo "== the refusal banner is TEXT, never a program =="
# REGRESSION. `cat >&2 <<EOF` is unquoted -- deliberately, because the banner interpolates
# $foreign_report, $me, $branch and $foreign_sids -- so a backtick in its PROSE is not
# formatting, it is a command substitution bash runs while expanding the message. Shipped
# 2026-09-07 at 41377049 as markdown habit around an inline example: `git push origin
# $branch`. On the real repo that executed a push, which re-fired pre-push, which re-expanded
# the banner: 45 processes and no banner ever printed, so the authorisation question OB-20
# exists to force was silently never asked.
#
# WHY THE 69-ASSERTION SUITE WAS GREEN THROUGHOUT, which is the part worth keeping: the
# throwaway repo has NO `origin` remote, so the injected `git push origin main` failed
# instantly and its stderr vanished into the substitution. The bug needs a reachable remote
# to recurse, and this harness structurally cannot have one -- cluster/repro-env-diverges-
# from-gate-env. So "assert the banner is present" is NOT the test: it passes under the bug,
# because a failed substitution still lets `cat` finish. What discriminates is asserting the
# example survives as LITERAL TEXT -- under the bug it is replaced by the substitution's
# (empty) output, which is exactly the mutation a future prose edit would reintroduce.
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB"   "bob's commit"; TIP=$(sha)
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $BASE"
eq  "refused"                                    "$EC" 1
has "and the banner actually printed"            "$OUT" "REFUSING THE PUSH"
# The discriminating assertion. Single-quoted so THIS file does not substitute it either.
has "inline example survived as literal text"    "$OUT" '`git push origin main`'

echo
echo "== no unescaped backtick survives in any unquoted heredoc body =="
# The site-specific assertion above cannot see the NEXT inline example someone adds. This is
# the class-level guard: scan every unquoted heredoc body for a backtick that is not
# backslash-escaped.
#
# THE SCANNER IS DELIMITER-AGNOSTIC, and that is a fix rather than a flourish. It used to pin
# the literal `<<EOF`, so a second banner opened as `<<WARN` was silently never scanned while
# the old non-vacuity control still passed on the strength of the first body. Subtraction was
# caught, addition was not. See docs/issues/2026-09-09-the-heredoc-scanner-sees-one-delimiter
# -and-its-control-is-blind-to-an-added-opener.md.
#
# Defined as a function so the POSITIVE CONTROL below exercises this exact code rather than a
# re-implementation of it — a second copy asserting about itself is indistinguishable from
# coverage until you break the one that ships.
scan_heredoc_bodies() {   # $1 = file
    awk '
        !inb && /<<[A-Za-z_][A-Za-z_0-9]*$/ { d = $0; sub(/^.*<</, "", d); inb = 1; next }
        inb && $0 == d                     { inb = 0; next }
        inb                                { print }
    ' "$1"
}
HEREDOC_BODY="$(scan_heredoc_bodies "$GUARD")"
LIVE_TICKS="$(printf '%s\n' "$HEREDOC_BODY" | grep -nE '(^|[^\\])`' || true)"
is_empty() { [ -z "$2" ] && ok "$1" || no "$1" "unescaped backtick(s) in a heredoc body:
$2"; }
is_empty "no heredoc body has a live backtick"   "$LIVE_TICKS"

# CONTROL 1 — COVERAGE, not size. The floor this replaces was `BODY_LINES >= 100` against a
# 114-line banner, which encodes "the banner is long" and not "the scanner is live"; the two
# coincided by 14 lines. It reddened on an ordinary prose trim and stayed green on an added
# opener, and its failure text named a cause ("the selector is stale") it had not measured.
#
# Counted with a DELIBERATELY DIFFERENT expression from the scanner's own regex, so this is
# not the scanner agreeing with itself. The broad form admits the `<<-` indented variant and
# a trailing space; the scanner's does not. Quoted openers (`<<'EOF'`) are excluded from both
# on purpose — they do not interpolate, so they cannot substitute, and counting them would
# red on a construct that is safe by definition.
UNQUOTED_OPENERS="$(grep -cE '<<-?[A-Za-z_][A-Za-z_0-9]*[[:space:]]*$' "$GUARD" || true)"
SCANNED_OPENERS="$(awk '!inb && /<<[A-Za-z_][A-Za-z_0-9]*$/{n++; inb=1; d=$0; sub(/^.*<</,"",d); next} inb && $0==d{inb=0} END{print n+0}' "$GUARD")"
[ "${SCANNED_OPENERS:-0}" -eq "${UNQUOTED_OPENERS:-0}" ] \
    && ok "the scanner reaches every unquoted heredoc ($SCANNED_OPENERS of $UNQUOTED_OPENERS)" \
    || no "the scanner reaches every unquoted heredoc" "scanned $SCANNED_OPENERS of $UNQUOTED_OPENERS unquoted heredoc opener(s) — one is outside the selector, so its body was never checked above"

# CONTROL 2 — POSITIVE, by mutating the production scanner's INPUT. "Never selects the wrong
# one" and "never selects one at all" are the same assertion until something pins the
# accepting case (box knowledge/reference, entry `test-design-discipline-1-of-2-one-test-per-branch-both-sides`; closed, `show <key> --full --all`). So inject one live backtick
# into every body of a COPY and require the scanner to find one hit per body. Invariant to
# banner length and to rewording; red exactly when the selector goes stale or an opener form
# appears that it cannot see.
MUT="$(mktemp "$SUITE_TMP/mut-XXXXXX")"
awk '
    !inb && /<<[A-Za-z_][A-Za-z_0-9]*$/ { d = $0; sub(/^.*<</, "", d); print; print "  injected `probe` line"; inb = 1; next }
    inb && $0 == d                     { inb = 0 }
    { print }
' "$GUARD" > "$MUT"
MUT_HITS="$(scan_heredoc_bodies "$MUT" | grep -cE '(^|[^\\])`' || true)"
[ "${MUT_HITS:-0}" -eq "${UNQUOTED_OPENERS:-0}" ] \
    && ok "and it detects an injected backtick in every body ($MUT_HITS of $UNQUOTED_OPENERS)" \
    || no "and it detects an injected backtick in every body" "found $MUT_HITS of $UNQUOTED_OPENERS injected ticks — the scanner is not reading the bodies it appears to"
rm -f "$MUT"

echo
echo "== install-hooks.sh writes into the hooks dir git READS, from a linked worktree =="
# WHY THIS EXISTS. Until 2026-09-09 `install_shim` wrote to "$git_dir/hooks/$hook_name". In
# a linked worktree --git-dir is .git/worktrees/<name>, which has no hooks/ directory at
# all, while git READS hooks from the common dir. Every write failed -- and because
# install-hooks.sh runs `set -uo pipefail` with no `-e`, the unconditional
# `echo "ok ... shim installed"` still printed three times and the script exited 0. No hook
# anywhere, reported as installed. `--check` from the same cwd then said MISSING and its
# printed remedy is the run that prints ok, so the two halves formed a loop with no exit and
# each half was locally correct.
#
# THE LINKED WORKTREE IS THE LOAD-BEARING DETAIL OF THIS FIXTURE. Every other installer
# section in this file uses a plain `git init` repo, where --git-dir and --git-path hooks
# COINCIDE -- so the divergence cannot arise there and no assertion added there can ever
# reach this, however many are written. Delete the `git worktree add` below and this whole
# section still passes while testing nothing.
#
# ITS OBSERVED RED: restore `dest="$git_dir/hooks/$hook_name"` in scripts/install-hooks.sh
# and the three PRESENT assertions plus the record-vs-reality pairing below all fail.
# Observed 2026-09-09 against the production script before this section shipped.

# ABSOLUTE, ALWAYS. `git rev-parse --git-path hooks` returns a RELATIVE `.git/hooks` from a
# main checkout and an ABSOLUTE path from a worktree, so the bare value means different
# things depending on who reads it and from where. Measured 2026-09-09: a verification
# script for this very fix took the relative form and ran `rm -f "$hooks/pre-push"` from
# another directory, deleting three live hooks out of the real checkout. Resolve once, here.
hooks_dir_of() {
    local d
    d="$(git -C "$1" rev-parse --git-path hooks)"
    case "$d" in /*) printf '%s\n' "$d" ;; *) printf '%s\n' "$1/$d" ;; esac
}

# No fakebin/pre-commit stub here, unlike the sections above: install-hooks.sh retired the
# framework and now names `pre-commit` only inside an error string, so that stub is inert.
installer_fixture() {  # -> $REPO, seeded and committed, with all three targets executable
    new_repo
    mkdir -p "$REPO/scripts"
    cp "$INSTALLER" "$REPO/scripts/install-hooks.sh"
    chmod +x "$REPO/scripts/install-hooks.sh"
    for t in pre-commit-run post-index-change-stage-log pre-push-foreign-session-guard; do
        printf '#!/usr/bin/env bash\nexit 0\n' > "$REPO/scripts/$t.sh"
        chmod +x "$REPO/scripts/$t.sh"
    done
    git -C "$REPO" config --unset core.hooksPath 2>/dev/null || true
    git -C "$REPO" add -A
    git -C "$REPO" commit -q -m "seed with scripts"
}

installer_fixture
WT="$REPO.wt"
git -C "$REPO" worktree add -q -b wt "$WT" 2>/dev/null
WT_GITDIR="$(git -C "$WT" rev-parse --git-dir 2>/dev/null)"
WT_HOOKS="$(hooks_dir_of "$WT" 2>/dev/null)"

# THE FIXTURE ASSERTS ITS OWN DISCRIMINATING PROPERTY FIRST. If these two ever coincide the
# section below is vacuous -- it would pass identically against the broken script -- and
# nothing else here would say so. Red on a `worktree add` that silently did not happen.
if [ -n "$WT_GITDIR" ] && [ "$WT_GITDIR/hooks" != "$WT_HOOKS" ]; then
    ok "fixture: a linked worktree's --git-dir diverges from --git-path hooks"
else
    no "fixture: a linked worktree's --git-dir diverges from --git-path hooks" \
       "git-dir=$WT_GITDIR hooks=$WT_HOOKS -- the fixture cannot express the defect"
fi

( cd "$WT" && bash scripts/install-hooks.sh ) > "$WT.log" 2>&1
WT_EC=$?
eq "worktree install exits 0" "$WT_EC" 0

WT_PRESENT=0
for h in pre-commit post-index-change pre-push; do
    if [ -x "$WT_HOOKS/$h" ]; then
        ok "worktree install: $h landed where git reads hooks"
        WT_PRESENT=$((WT_PRESENT + 1))
    else
        no "worktree install: $h landed where git reads hooks" \
           "absent from $WT_HOOKS -- see $WT.log"
    fi
done

# PAIRED, and not load-bearing on its own: it is monotone under removal, since an installer
# that writes nothing anywhere also leaves this directory absent. It is here to catch the
# other repair someone reaches for -- `mkdir -p "$git_dir/hooks"` -- which makes the three
# assertions above red and this one the only witness that a hook git never reads was written.
if [ ! -d "$WT_GITDIR/hooks" ]; then
    ok "worktree install: nothing written into the worktree's private gitdir"
else
    no "worktree install: nothing written into the worktree's private gitdir" \
       "$WT_GITDIR/hooks exists -- git does not read hooks from there"
fi

# RECORD VS REALITY. This is the assertion the defect was actually about: the script printed
# three `ok ... shim installed` lines with zero shims behind them. Equality alone is
# satisfied by 0 == 0, so the count is pinned too -- one of each, in both directions.
WT_OK="$(grep -c 'shim installed' "$WT.log" || true)"
if [ "${WT_OK:-0}" -eq 3 ] && [ "$WT_PRESENT" -eq 3 ]; then
    ok "every 'shim installed' line has a shim behind it ($WT_OK claimed, $WT_PRESENT present)"
else
    no "every 'shim installed' line has a shim behind it" \
       "$WT_OK claimed installed, $WT_PRESENT actually present -- see $WT.log"
fi

# And the loop closes: --check from the same cwd must now agree with the install that
# preceded it. Before the fix this printed MISSING for all three and exited 1.
( cd "$WT" && bash scripts/install-hooks.sh --check ) > "$WT.check.log" 2>&1
eq "worktree --check agrees with the install that just ran" "$?" 0

echo
echo "== a failed write does not print ok, and does not exit 0 =="
# INDEPENDENT OF THE PATH. Fixing only the destination leaves the defect underneath it: the
# success line was never conditional on the write. `set -uo pipefail` omits `-e`, so a failed
# `cat >` neither stops install_shim nor sets `fail`. This case removes write permission
# instead of moving the path, so it stays meaningful even if the hooks dir is resolved some
# third way later.
installer_fixture
FAIL_HOOKS="$(hooks_dir_of "$REPO")"
chmod a-w "$FAIL_HOOKS"
if [ "$(id -u)" = "0" ] || ( : > "$FAIL_HOOKS/.probe" ) 2>/dev/null; then
    # Root ignores the mode bits, so the fixture cannot express a failed write. Say so out
    # loud rather than passing: a silent skip is indistinguishable from a green assertion.
    rm -f "$FAIL_HOOKS/.probe" 2>/dev/null
    no "unwritable hooks dir: install reports FAILED, not ok" \
       "SKIPPED -- $FAIL_HOOKS is still writable (running as uid $(id -u)); this case needs a non-root user"
else
    ( cd "$REPO" && bash scripts/install-hooks.sh ) > "$REPO/fail.log" 2>&1
    FAIL_EC=$?
    FAIL_OK="$(grep -c 'shim installed' "$REPO/fail.log" || true)"
    FAIL_LOUD="$(grep -c '^FAILED' "$REPO/fail.log" || true)"
    [ "${FAIL_OK:-1}" -eq 0 ] \
        && ok "unwritable hooks dir: prints no 'shim installed'" \
        || no "unwritable hooks dir: prints no 'shim installed'" \
              "$FAIL_OK ok-line(s) with nothing written -- see $REPO/fail.log"
    [ "${FAIL_LOUD:-0}" -ge 1 ] \
        && ok "unwritable hooks dir: says FAILED and names the path" \
        || no "unwritable hooks dir: says FAILED and names the path" "see $REPO/fail.log"
    eq "unwritable hooks dir: exits non-zero" "$FAIL_EC" 1
fi
chmod u+w "$FAIL_HOOKS" 2>/dev/null || true

echo
echo "== the seeded stage-log count is one number, not two =="
# `grep -c` reports its count on STDOUT and a different fact -- "did anything match" --
# through its EXIT STATUS. The former `seeded="$(grep -c . "$seed_log" || echo 0)"` read the
# status as failure, so an EMPTY seed log (a correct 0, exit 1) fired the fallback and
# appended a second zero: `$seeded` became "0\n0" and the summary wrapped across two lines.
#
# TWO-SIDED ON PURPOSE. The wrap assertion is monotone under the seeding branch never running
# at all -- an installer that prints no summary line satisfies "no line begins with a bare
# count" perfectly. The paired positive pins that the branch DID run and rendered exactly one
# summary line. The non-empty case is the CONTROL: without it every assertion here is equally
# satisfied by a `seeded` hard-wired to 0.

# --- empty index: the case that wrapped ---
installer_fixture
( cd "$REPO" && bash scripts/install-hooks.sh ) > "$REPO/seed.log" 2>&1
SEED_LINES="$(grep -c 'inherited pair(s) marked unknown' "$REPO/seed.log" || true)"
SEED_WRAP="$(grep -cE '^[0-9]+ inherited pair\(s\)' "$REPO/seed.log" || true)"
eq "empty seed log: exactly one summary line" "${SEED_LINES:-0}" 1
eq "empty seed log: no line begins with a bare wrapped count" "${SEED_WRAP:-0}" 0
if grep -q 'seeded, 0 inherited pair(s) marked unknown' "$REPO/seed.log"; then
    ok "empty seed log: renders a single 0"
else
    no "empty seed log: renders a single 0" "see $REPO/seed.log"
fi

# --- non-empty index: THE CONTROL ---
# Two staged paths must render as 2, on one line. This is what makes the zero above a
# measurement rather than a constant.
installer_fixture
printf 'a\n' > "$REPO/one.txt"
printf 'b\n' > "$REPO/two.txt"
git -C "$REPO" add -- one.txt two.txt
( cd "$REPO" && bash scripts/install-hooks.sh ) > "$REPO/seed2.log" 2>&1
if grep -q 'seeded, 2 inherited pair(s) marked unknown' "$REPO/seed2.log"; then
    ok "non-empty seed log: counts the staged pairs (control)"
else
    no "non-empty seed log: counts the staged pairs (control)" "see $REPO/seed2.log"
fi

echo
echo "== which FIELD names the branch depends on the push form =="
# git's pre-push stdin is `<local-ref> <local-sha> <remote-ref> <remote-sha>`. Field 1 is
# `refs/heads/<branch>` for `git push <remote> <branch>` and a BARE SHA for a refspec push
# from a raw sha, because git then has no local ref to name. The guard filtered on field 1
# alone, so the refspec form skipped the whole scan: exit 0, empty output, every foreign
# commit published in silence.
#
# WHY IT WENT UNSEEN FOR SO LONG, AND WHY THIS BLOCK IS HERE RATHER THAN A WIDER SUITE:
# this file's other ~90 assertions are all about the guard's PREDICATE -- who is refused.
# None was about its REMEDY TEXT, and the remedy text recommends the bypassing form in so
# many words ("use a refspec at EVERY rung"). So no mutation could reach it: following the
# refusal correctly disarmed the guard that printed it. Measured 2026-09-09, 29 commits
# from seven sessions published with the guard silent.
# docs/issues/archive/2026-09-09-a-sha-refspec-push-bypasses-the-foreign-session-guard-which-its-own-remedy-recommends.md
new_repo
commit "$ALICE" "alice base"
FIELD_BASE="$(sha)"
commit "$BOB" "bob foreign"
FIELD_TIP="$(sha)"

# Row 1 -- refname form. THE POSITIVE CONTROL, and load-bearing: without it every row
# below is satisfied by a guard that refuses nothing, and row 2 passing would say nothing
# about the fix. It also proves the fixture's foreign set is non-empty.
run "$ALICE" - "refs/heads/main $FIELD_TIP refs/heads/main $FIELD_BASE"
eq  "refname form: refuses a foreign commit"  "$EC" 1
has "refname form: names the foreign sid"     "$OUT" "$BOB"

# Row 2 -- sha refspec form. Identical range, identical repo; only field 1 differs. Historically
# THE DEFECT (before the field-3 fallback: exit 0, 0 bytes). Since 2026-10-16 it is NOT a
# witness for that fallback any more: the foreign scan runs for every ref, so this row is
# refused whether or not field 3 is consulted (measured: removing the fallback leaves it green).
# What the fallback gates now is the branch-only ENTRY-ID COLLISION scan; its witness is
# "a sha-refspec push of a duplicate-id merge" in the entry-id collision section below.
run "$ALICE" - "$FIELD_TIP $FIELD_TIP refs/heads/main $FIELD_BASE"
eq  "sha refspec form: refuses too"           "$EC" 1
has "sha refspec form: names the foreign sid" "$OUT" "$BOB"

# Row 3 -- a tag carrying a foreign commit is refused. Under the old rule this row said "tag push:
# still skipped" and, with row 2, bracketed the field-3 fallback from both sides (2026-09-09:
# reverting the filter reds row 2; widening it reds row 3). That bracket is GONE with the skip
# (CHANGED 2026-10-16, docs/issues/2026-10-06-the-foreign-session-check-skips-non-branch-refs-...):
# a tag publishes its commits exactly as a branch push does. The tag discriminations now live in
# "the FOREIGN check covers every non-deletion ref" below, which pairs each refusal with a
# silent twin; the peel of an annotated tag or tag-of-tree is witnessed there and in the hold
# section ("a tag of a tree carrying a held commit").
run "$ALICE" - "refs/tags/v1 $FIELD_TIP refs/tags/v1 $FIELD_BASE"
eq  "tag push carrying a foreign commit: refused (no longer skipped)" "$EC" 1
has "tag push: names the foreign sid"         "$OUT" "$BOB"

# Row 4 IS INERT -- ANNOTATED AS SUCH SO NOBODY CREDITS IT WITH COVERAGE IT DOES NOT HAVE.
# It discriminates none of the three mutations tried: the one-field revert, the widened
# fallback, AND removal of the `$ZERO` deletion check above all leave it green (96/0 under
# the third). The reason is worth carrying, because it is not laziness in the assertion --
# with the deletion check gone, a deletion row falls through and the range becomes
# `<base>..0000000`, which names no valid object, so `git log` yields nothing, commit_rows
# stays empty and the guard exits 0 ANYWAY. The row gets the right answer by a route that
# has nothing to do with what it appears to test. Kept as a documentation pin of the
# intended contract, NOT as a regression guard. If you need the deletion check itself
# guarded, the assertion has to observe something a degenerate range cannot produce.
run "$ALICE" - "refs/heads/main $ZERO refs/heads/main $FIELD_BASE"
eq  "branch deletion: still skipped (INERT -- see comment)" "$EC" 0

# ROW 5 -- THE REMEDY BRANCHES ON THE READER, not only on the range. A pusher who owns ZERO
# commits in the range has no sha to name, so "use a refspec at every rung" is not merely
# disarming (row 2) but INAPPLICABLE -- and the reader's next move is the branch form the same
# text warns against. Register 2 of three in the parent bug; contributed by sessionId
# 26cb9b5b-2c9c-489e-97d9-3a907c8b2941 from being in that state on a live push.
#
# ONE FIXTURE, ONE VARIABLE: rows 5a and 5b push the IDENTICAL range and differ only in who is
# pushing. That is what makes the pair discriminating rather than two separate observations --
# nothing about the commits, the ladder or the rung moves between them, so any difference in
# the banner is attributable to $me alone.
#
# 5a IS THE PAIRED CONTROL AND IS NOT OPTIONAL. `hasnt <your-sha>:` on its own is monotone
# under deleting the refspec advice for EVERYBODY, which is the fix the bug file explicitly
# rejects (at mine_n >= 1 the advice prevents a real hazard). Only the pair reds in both
# directions.
#
# MEASURED, both directions, 2026-09-10, on a COPY of the guard so the live one was never
# briefly wrong on a tree four sessions share: forcing the branch always-true (the pre-fix
# behaviour) reds 5b's three assertions and leaves 5a green; forcing it always-false reds 5a's
# two and leaves 5b green. Each direction has its own witness.
new_repo
commit "$ALICE" "alice base"
R5_BASE="$(sha)"
commit "$BOB" "bob foreign"
commit "$ALICE" "alice on top"
R5_TIP="$(sha)"

# Row 5a -- pusher owns 1 of the 2. The refspec sentence must survive.
run "$ALICE" - "refs/heads/main $R5_TIP refs/heads/main $R5_BASE"
eq    "owns a rung: refused"                      "$EC" 1
has   "owns a rung: refspec advice kept"          "$OUT" "git push origin <your-sha>:main"
hasnt "owns a rung: not told they own nothing"    "$OUT" "YOU AUTHOR 0 OF"

# Row 5b -- same range, a pusher who authored none of it.
run "$CAROL" - "refs/heads/main $R5_TIP refs/heads/main $R5_BASE"
eq    "owns nothing: refused"                     "$EC" 1
hasnt "owns nothing: names no refspec to form"    "$OUT" "<your-sha>:"
has   "owns nothing: says so, with the unit"      "$OUT" "0 OF THE 2 COMMIT(S)"
has   "owns nothing: routes to the rung's author" "$OUT" "ASK THAT AUTHOR TO PUSH IT THEMSELVES"
# ANSWERABILITY, not merely arrival (OB-20's measured ceiling): the party named must be asked
# a question whose answers their state can actually occupy, so the three-state enumeration has
# to reach this branch too. "Ask them" without it reproduces the unanswerable binary exactly.
# THIS ONE IS INERT UNDER BOTH BRANCH MUTATIONS ABOVE -- ANNOTATED SO NOBODY CREDITS IT WITH
# COVERING THE BRANCH. The three-state block is emitted unconditionally, outside $remedy, so it
# survives either polarity. What it does guard is a future edit that moves the enumeration
# INTO the mine_n >= 1 branch, or drops it -- the regression the ceiling predicts, and the one
# no assertion in this block would otherwise see.
has   "owns nothing: and the three states reach it" "$OUT" "not withheld, UNCLEARED"

# ---------------------------------------------------------------------------- Row 6
# The three CODESCOUT_PUSH_ACK residuals of
# docs/issues/archive/2026-09-10-the-inert-ack-note-and-the-missing-mirror-on-what-an-ack-grants.md,
# plus a fourth raised by five authors independently on 2026-09-10 after a real ack push.
#
# 6a/6b are BEHAVIOURAL and carry each other's control. 6c-6e are SHAPE assertions on the
# banner's prose and cannot tell you the remedy is correct -- only that the step still
# exists. That is the documented ceiling for remedy text (CLAUDE.md § Testing Discipline:
# arrival, never answerability), and it is worth the three lines because deletion is the
# regression that actually happens.

# Row 6a -- an ack that matched nothing BECAUSE THERE WAS NO FOREIGN POPULATION. Alice
# authors both commits, so foreign_report is empty and the guard allows; the ack names Bob.
# "Bob authored no commit in this push" is true and useless -- nobody did, and the pusher
# needs to hear that the ack applied to an empty set rather than to a wrong sid.
new_repo
commit "$ALICE" "alice base"
R6_BASE="$(sha)"
commit "$ALICE" "alice again"
R6_TIP="$(sha)"
run "$ALICE" "$BOB" "refs/heads/main $R6_TIP refs/heads/main $R6_BASE"
eq    "empty population: allowed"                 "$EC" 0
has   "empty population: says the set was empty"  "$OUT" "no commits by another session"
# DISCRIMINATION for row 6g: nothing was authorised here, so nobody is owed a notification.
# A notify block printed unconditionally would satisfy 6g and be worse than none — it would
# send a pusher to message sessions whose work was not in the range.
hasnt "empty population: owes nobody a notification" "$OUT" "have NOT been told"

# Row 6b -- THE POSITIVE CONTROL, and 6a is vacuous without it. Same ack, but a foreign
# population EXISTS and Bob is simply not in it. Here the old wording is the correct one, so
# a fix that merely deleted it would pass 6a and red here. Carol's commit is the load-bearing
# detail: remove it and this row collapses into 6a.
new_repo
commit "$ALICE" "alice base"
R6B_BASE="$(sha)"
commit "$CAROL" "carol foreign"
R6B_TIP="$(sha)"
run "$ALICE" "$BOB" "refs/heads/main $R6B_TIP refs/heads/main $R6B_BASE"
has   "wrong sid named: still says authored no commit" "$OUT" "authored no commit in"
hasnt "wrong sid named: does not claim an empty set"   "$OUT" "no commits by another session"
# DISCRIMINATION for row 6g, the harder of the two: a foreign population EXISTS here and the
# push is refused, so `ack_matched` is non-empty-ish territory while nothing was authorised.
# The notify block must stay silent — telling a refused pusher to go notify sessions whose
# work did NOT go out is the same defect pointed the other way.
hasnt "wrong sid named: owes nobody a notification"    "$OUT" "have NOT been told"

# Rows 6c-6e -- the banner. Needs a refusal, so: a foreign commit and no ack.
new_repo
commit "$ALICE" "alice base"
R6C_BASE="$(sha)"
commit "$BOB" "bob foreign"
R6C_TIP="$(sha)"
run "$ALICE" - "refs/heads/main $R6C_TIP refs/heads/main $R6C_BASE"
eq    "ack semantics: refused"                    "$EC" 1

# 6c -- the MIRROR of "a peer CANNOT grant", which the banner has stated in one direction
# only. An ack is one operator's decision; it does not make the named authors' operators
# parties to it.
has   "ack semantics: ack does not speak for the named authors" "$OUT" "does not speak for"

# 6d -- residual 3. The banner hands over a ready-made sid list, which reads as though the
# guard had checked those sids against what the operator was told. It cannot: the decision is
# formed in prose and the ack carries sids. Do not read this as closing that gap -- it
# removes a false assurance and the bug file records why no binding is reachable.
has   "ack semantics: the sid list is not a witnessed binding" "$OUT" "did not witness"

# 6e -- the fourth state. Raised independently by 3 of 5 authors polled after the 2026-09-10
# ack push (sids 26cb9b5b, 343d53e1, 59112612), the sharpest being "never resolved, only
# overtaken". The three-state table enumerates what an AUTHOR can hold; an operator ack is
# not an author state, so a push taken that way leaves every author UNCLEARED and the table
# unable to describe the outcome. A reader who follows the guard correctly ends somewhere its
# own vocabulary has no word for.
#
# Asserts the full emphasis phrase rather than the bare word "overtakes": the word alone also
# matches the closing attribution sentence, so this row would stay green if the load-bearing
# claim were deleted and only the provenance note left behind.
has   "ack semantics: says the ack overtakes rather than resolves" \
      "$OUT" "OVERTAKES THE THREE-STATE QUESTION RATHER THAN ANSWERING IT"

# Row 6f -- THE STATE ROWS 6a AND 6b BOTH MISSED, and the one that fires the wrong branch.
#
# 6a and 6b are each "the ack matched NOTHING", in two flavours: empty foreign population,
# and a non-empty one the acked sid is absent from. Neither reaches "the ack matched
# EVERYTHING" -- and that is the case the note gets backwards, because `acked "$sid" &&
# continue` runs BEFORE the $foreign_report append, so a fully-matching ack leaves that
# variable empty and the empty-population branch fires. The note then reports that there
# was no foreign population and that the push was allowed "not on the ack", when there was
# one and the ack is the entire reason it was allowed.
#
# WORSE THAN A WRONG SENTENCE: it argues against the behaviour the guard wants. A pusher who
# names every sid rather than using `all` is told the careful form bought nothing, and the
# natural response is to drop the ack or reach for `all` -- which this file's own header says
# exists to be avoided so the guard cannot be switched off by habit.
#
# Found in production by sessionId c86ebb51 on a 52-commit push naming 6 foreign sids, all
# acked; reported as a60bdb57. Not by reading -- two sessions had enumerated that population
# minutes earlier, which is what made the note's claim visibly false.
new_repo
commit "$ALICE" "alice base"
R6F_BASE="$(sha)"
commit "$BOB" "bob foreign"
commit "$CAROL" "carol foreign"
R6F_TIP="$(sha)"
# Both foreign sids acked, so the push is ALLOWED -- and allowed BY THE ACK. Dropping either
# sid from this list turns the row into 6b (a partial ack refuses) and it stops covering the
# branch: the ack must match EVERY foreign author for $foreign_report to end up empty.
run "$ALICE" "$BOB,$CAROL" "refs/heads/main $R6F_TIP refs/heads/main $R6F_BASE"
eq    "fully acked: allowed"                      "$EC" 0
hasnt "fully acked: does NOT claim an empty set"  "$OUT" "no commits by another session"
hasnt "fully acked: does NOT deny the ack's role" "$OUT" "not on the ack"
has   "fully acked: names the population it authorised" "$OUT" "2 commit(s) by another session"

# Row 6g -- THE NOTE NAMES WHO, AND WHAT IS OWED THEM.
#
# 6f pins that the note reports the right COUNT. That is not enough to act on: until
# 2026-09-15 the branch printed `24` and stopped, stating in its last sentence that every
# author remains UNCLEARED while naming no party, no action, and no way to reach one.
# `ack_matched` had held those sids since `:103` and was discarded at the print.
#
# Measured, and the author of this row is the instance: push 56f33bd2 carried 33 commits
# across four sessions, the note printed 24 correctly, THREE sessions had work published and
# ZERO were told. It surfaced three hours later when one of them noticed origin had moved,
# reconstructed the range by hand, and undercounted their own commits 5 against 12.
# `docs/issues/archive/2026-09-15-the-ack-note-states-a-residual-obligation-and-names-no-one-to-discharge-it.md`
#
# Asserts the SIDS THEMSELVES, not the surrounding prose: a rewrite that keeps the sentence
# and drops the loop is exactly the regression this row exists for, and prose assertions go
# green on it. Both sids, because printing only the first is a plausible loop bug.
has   "fully acked: names the first acked sid"  "$OUT" "$BOB"
has   "fully acked: names the second acked sid" "$OUT" "$CAROL"
has   "fully acked: says they have not been told" "$OUT" "have NOT been told"
# The REMEDY half, by shape rather than wording. A guard that names a party and no procedure
# leaves the reader to invent one, and the sid->session route is the part that decays --
# CLAUDE.md § Reaching a Peer Session, re-derive at use and never cache.
has   "fully acked: names a procedure that resolves a sid" \
      "$OUT" "reaching-peer-sessions"
# And the reason it is owed, which is the half that makes a busy reader act: the other
# session's standing instruction is the same as the pusher's, so this is an outward-facing
# action on their work that their operator did not sanction.
has   "fully acked: says why it is owed, not merely that it is" \
      "$OUT" "their operator did not sanction"

# -- 6h: ack=all OWES THE SAME NOTIFICATION, and used to print none ------------------
# THE HIGHEST-BLAST-RADIUS ACK PATH HAD COVERAGE OF ITS VERDICT AND NONE OF ITS OUTPUT.
# `:268` asserts `ack=all allows` on the exit code alone, which is green whether the note
# prints or is absent -- so `all` was silent here while every row above tests the named
# path's notification carefully. Two independent defects produced that, and either alone
# was sufficient: `acked()` returned on the wildcard BEFORE the per-sid accumulation, so
# `ack_matched` held the literal string `all` and no sids; and this block was gated on
# `[ "$ack_matched" != "all" ]`, so it never ran. Removing only the gate would have
# reached a branch with nothing to name.
#
# WHY THE SIDS AND NOT THE PROSE, same reasoning as 6f one level up: an assertion that
# the block printed SOMETHING is monotone under printing the wrong sids, and the wildcard
# arm's whole failure was that it had the right sentence and an empty list.
#
# WHY `all` IS NOT SIMPLY DISCOURAGED INSTEAD: the party this note protects -- the
# foreign sessions -- receives nothing when it does not fire, and receiving nothing is
# byte-identical to nobody having pushed. They cannot audit a message never sent, so no
# amount of attention on their side substitutes for the print. The script's header already
# discourages `all`; that is precisely the state this defect was found in.
# docs/issues/archive/2026-09-15-push-ack-all-publishes-every-foreign-sessions-work-and-tells-none-of-them.md
run "$ALICE" "all" "refs/heads/main $R6F_TIP refs/heads/main $R6F_BASE"
eq    "ack=all: allowed"                          "$EC" 0
has   "ack=all: names the population it authorised" "$OUT" "2 commit(s) by another session"
has   "ack=all: names the first foreign sid"      "$OUT" "$BOB"
has   "ack=all: names the second foreign sid"     "$OUT" "$CAROL"
has   "ack=all: says they have not been told"     "$OUT" "have NOT been told"
has   "ack=all: names a procedure that resolves a sid" \
      "$OUT" "reaching-peer-sessions"
# The literal string `all` must never reach the sid list. Before the fix `ack_matched`
# WAS that string, so a loop over it would have printed `all` as though it were a session
# to go and notify -- a plausible-looking line naming a party that does not exist.
hasnt "ack=all: never prints the literal token as a sid" "$OUT" "      all"

echo
echo "== entry-id collision scan (Fix Part 1, 9c7c5bc9168404be) =="
#
# Two clones each allocate the SAME next id from a common base before either sees the
# other's commit; the merge that reconciles them combines both definitions instead of
# resolving them. This is the collision `append_entry`'s removed allocate-time refusal
# never actually prevented -- codescout:docs/issues/archive/2026-09-10-append-entry-
# refuses-on-unpushed-commits-with-a-remedy-no-session-may-perform.md.
ledger_base() {  # writes ledger.md at HEAD with high-water N and one heading R-N
    printf -- '---\nentry_prefix: R\n---\n\n# L\n\n## R-%s -- a\n' "$1" > "$REPO/ledger.md"
    printf -- 'entry_high_water_R: %s\n' "$1" >> "$REPO/ledger.md"
    git -C "$REPO" add ledger.md
    git -C "$REPO" commit -q -m "base at R-$1"
}
ledger_append() {  # <title-suffix> -- appends the NEXT numbered heading + bumps the mark
    n=$(($(grep -oE '^## R-[0-9]+' "$REPO/ledger.md" | tail -1 | grep -oE '[0-9]+$') + 1))
    printf -- '## R-%s -- from %s\n' "$n" "$1" >> "$REPO/ledger.md"
    sed -i -E "s/^entry_high_water_R: [0-9]+/entry_high_water_R: $n/" "$REPO/ledger.md"
    git -C "$REPO" add ledger.md
    git -C "$REPO" commit -q -m "allocate R-$n from $1"
}

new_repo
ledger_base 1
COLLISION_BASE="$(sha)"
git -C "$REPO" branch -q other
ledger_append A                                    # main:   R-2 "from A"
git -C "$REPO" checkout -q other
ledger_append B                                     # other:  R-2 "from B", same base
git -C "$REPO" checkout -q main
git -C "$REPO" merge -q --no-edit other >/dev/null 2>&1 || {
    # Genuinely conflicting hunks (git's merge algorithm is not guaranteed to auto-
    # combine two same-anchor appends): resolve by keeping BOTH headings, unresolved --
    # exactly what a human "keeping both without renumbering" produces, and exactly the
    # silent case this scan exists to catch.
    {
        printf -- '---\nentry_prefix: R\n---\n\n# L\n\n## R-1 -- a\n'
        printf -- '## R-2 -- from A\n## R-2 -- from B\n'
        printf -- 'entry_high_water_R: 2\n'
    } > "$REPO/ledger.md"
    git -C "$REPO" add ledger.md
    git -C "$REPO" commit -q -m "merge other into main"
}
COLLISION_TIP="$(sha)"
run "$ALICE" - "refs/heads/main $COLLISION_TIP refs/heads/main $COLLISION_BASE"
eq  "genuine duplicate: refused"                  "$EC" 1
has "genuine duplicate: names the token"          "$OUT" "R-2"
has "genuine duplicate: names the file"           "$OUT" "ledger.md"
has  "genuine duplicate: explains the mechanism"   "$OUT" "before either saw the"
# THE WITNESS FOR THE FIELD-3 `is_branch` FALLBACK. A sha-refspec push (`<sha>:main`) sends the BARE
# SHA in field 1, so only field 3 says this is a branch; without the fallback the branch-only
# collision scan is skipped and this push passes. (The commits carry no Session-Id, so the foreign
# scan has nothing to refuse: the collision scan is the only thing that can.)
run "$ALICE" - "$COLLISION_TIP $COLLISION_TIP refs/heads/main $COLLISION_BASE"
eq  "sha refspec form, duplicate-id merge: refused"            "$EC" 1
has "sha refspec form, duplicate-id merge: names the token"    "$OUT" "R-2"
has "sha refspec form, duplicate-id merge: it is the collision scan" "$OUT" "before either saw the"
# and the scan is branch-only by decision: the same merge under a TAG is not refused by it
run "$ALICE" - "refs/tags/dup $COLLISION_TIP refs/tags/dup $ZERO"
eq  "branch-only: a tag over the duplicate-id merge is not refused" "$EC" 0
hasnt "branch-only: and the collision scan did not run" "$OUT" "before either saw the"

# CONTROL: the identical shape, but the merge RESOLVED the duplicate (one side
# renumbered before merging) -- must NOT refuse. Proves the scan reads the merge's
# actual tree rather than just "both parents advanced the same prefix".
new_repo
ledger_base 1
RESOLVED_BASE="$(sha)"
git -C "$REPO" branch -q other
ledger_append A
git -C "$REPO" checkout -q other
ledger_append B
git -C "$REPO" checkout -q main
git -C "$REPO" merge -q --no-edit other >/dev/null 2>&1 || true
{
    printf -- '---\nentry_prefix: R\n---\n\n# L\n\n## R-1 -- a\n'
    printf -- '## R-2 -- from A\n## R-3 -- from B (renumbered)\n'
    printf -- 'entry_high_water_R: 3\n'
} > "$REPO/ledger.md"
git -C "$REPO" add ledger.md
git -C "$REPO" commit -q -m "merge other into main, resolved" --allow-empty 2>/dev/null || true
RESOLVED_TIP="$(sha)"
run "$ALICE" - "refs/heads/main $RESOLVED_TIP refs/heads/main $RESOLVED_BASE"
eq  "already-resolved duplicate: allowed"         "$EC" 0

# CONTROL: an ordinary non-merge push over the same kind of ledger content must be
# completely unaffected -- proves the scan is merge-gated, not a blanket ledger scan.
new_repo
ledger_base 1
NONMERGE_BASE="$(sha)"
ledger_append A
NONMERGE_TIP="$(sha)"
run "$ALICE" - "refs/heads/main $NONMERGE_TIP refs/heads/main $NONMERGE_BASE"
eq  "non-merge push: allowed"                     "$EC" 0

echo
echo "== a publish hold =="
# A hold is refs/holds/<sid> -> a blob (reason / set-at / head). The guard refuses any commit
# whose Session-Id trailer is a held sid, and an ack does NOT clear it: the ack is the
# PUSHER's authority over someone else's work, the hold is the AUTHOR saying "not yet".
#
# Holds are built by hand rather than by scripts/hold-publish.sh so this section tests the
# guard alone. Every run uses a throwaway HOME, so resolve_sids never reads the real session
# registry of whoever runs the suite.
HOLD_HOME="$(mktemp -d "$SUITE_TMP/home-XXXXXX")"
RUN_HOME="$HOLD_HOME"
mkhold() {  # <sid> <reason> [set-at]
    local blob
    blob="$(printf 'reason: %s\nset-at: %s\nhead: x\n' "$2" "${3:-2026-10-06T00:00:00Z}" \
        | git -C "$REPO" hash-object -w --stdin)"
    git -C "$REPO" update-ref "refs/holds/$1" "$blob"
}

# --- the core: a held commit is refused even where an ack would let it through
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB"   "bob's held work"
commit "$ALICE" "alice on top"; TIP=$(sha)
LINE="refs/heads/main $TIP refs/heads/main $BASE"
run "$ALICE" all "$LINE"
eq    "no hold, ack=all: the push passes (positive control)" "$EC" 0
mkhold "$BOB" "waiting"
run "$ALICE" all "$LINE"
eq    "a held session's commit is refused under ack=all" "$EC" 1
has   "ack=all refusal carries the PUBLISH HOLD marker" "$OUT" "PUBLISH HOLD"
has   "ack=all refusal names the held sid" "$OUT" "$BOB"
has   "ack=all refusal quotes the reason" "$OUT" "waiting"
has   "the refusal names the release command" "$OUT" "hold-publish.sh release $BOB"
has   "the refusal says an ack does not clear a hold" "$OUT" "does not clear a hold"
has   "the held commit's subject is listed" "$OUT" "bob's held work"
hasnt "your own commit is not listed as held" "$(report_rows "$OUT")" "alice on top"
run "$ALICE" - "$LINE"
eq    "a held session's commit is refused with no ack at all" "$EC" 1
has   "no-ack refusal carries PUBLISH HOLD" "$OUT" "PUBLISH HOLD"
hasnt "no ack was given, so no ack sentence" "$OUT" "does not clear a hold"
run "$ALICE" "$BOB" "$LINE"
eq    "an ack naming the held sid is refused too" "$EC" 1
has   "ack naming a held sid: PUBLISH HOLD" "$OUT" "PUBLISH HOLD"
has   "ack naming a held sid: says a hold is not cleared" "$OUT" "does not clear a hold"
run "$ALICE" "  $(printf '%s' "$BOB" | tr '[:lower:]' '[:upper:]') " "$LINE"
has   "the ack comparison is case- and space-insensitive" "$OUT" "does not clear a hold"
git -C "$REPO" update-ref -d "refs/holds/$BOB"
run "$ALICE" all "$LINE"
eq    "releasing the hold lets the same push through again" "$EC" 0

# --- age, and the three-valued state
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB"   "bob's held work"; TIP=$(sha)
LINE="refs/heads/main $TIP refs/heads/main $BASE"
mkhold "$BOB" "mid-flight" "$(date -u -d '3 hours ago' +%Y-%m-%dT%H:%M:%SZ)"
run "$ALICE" - "$LINE"
eq    "age case: refused" "$EC" 1
has   "a hold set 3 hours ago shows its age in hours" "$OUT" "held for 3h"
has   "an unresolvable session prints state [?], never LIVE" "$OUT" "[?]"
has   "(the [?] sits in a hold refusal, not the ordinary banner)" "$OUT" "PUBLISH HOLD"
hasnt "an unresolvable session is not called LIVE" "$OUT" "LIVE"
mkhold "$BOB" "old" "2026-09-01T00:00:00Z"
run "$ALICE" - "$LINE"
OLD_DAYS="$(( ( $(date +%s) - $(date -u -d 2026-09-01T00:00:00Z +%s) ) / 86400 ))"
has   "an old hold shows its age in days" "$OUT" "held for ${OLD_DAYS}d"
has   "an old hold still names its reason" "$OUT" "reason: old"
if command -v python3 >/dev/null 2>&1; then
    mkdir -p "$HOLD_HOME/.claude/sessions"
    printf '{"sessionId": "%s", "pid": 999999999, "messagingSocketPath": "/nonexistent/sock", "procStart": "1"}\n' \
        "$BOB" > "$HOLD_HOME/.claude/sessions/bob.json"
    run "$ALICE" - "$LINE"
    has   "a registry row whose process is dead prints [gone]" "$OUT" "[gone]"
    has   "(the [gone] sits in a hold refusal, not the ordinary banner)" "$OUT" "PUBLISH HOLD"
    rm -r "$HOLD_HOME/.claude"
fi

# --- other sessions are unaffected by someone else's hold
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB"   "bob's ordinary work"
commit "$ALICE" "alice on top"; TIP=$(sha)
mkhold "$CAROL" "carol is holding"
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $BASE"
eq    "a hold on another session: BOB's commit follows the ordinary path" "$EC" 1
has   "that ordinary refusal still ran (names the foreign sid)" "$OUT" "$BOB"
has   "that ordinary refusal still ran (names the class)" "$OUT" "OB-20"
hasnt "and it is not a hold refusal" "$OUT" "PUBLISH HOLD"
run "$ALICE" all "refs/heads/main $TIP refs/heads/main $BASE"
eq    "the ordinary ack=all path still works beside an unrelated hold" "$EC" 0
# A hold with no commit of that session in the range stays silent.
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$ALICE" "alice two"; TIP=$(sha)
mkhold "$BOB" "bob holds, but has nothing here"
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $BASE"
eq    "a hold with no commit of that session in range: allowed" "$EC" 0
eq    "and says nothing at all" "$(printf '%s' "$OUT" | wc -c)" 0

# --- the pusher's own held commit
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$ALICE" "alice's own held work"; TIP=$(sha)
mkhold "$ALICE" "i said not yet"
run "$ALICE" all "refs/heads/main $TIP refs/heads/main $BASE"
eq    "the pusher's own held commit is refused, even under ack=all" "$EC" 1
has   "own-hold refusal carries PUBLISH HOLD" "$OUT" "PUBLISH HOLD"
has   "own-hold refusal tells the pusher to release first" "$OUT" "release your own hold first"
has   "own-hold refusal names the command" "$OUT" "hold-publish.sh release $ALICE"
hasnt "own-hold, no prefix: does not advise a prefix that does not exist" "$OUT" "or push only the prefix"
has   "(and that case really is the no-prefix one)" "$OUT" "nothing below the held commit is unpublished"
# own held commit WITH a pushable prefix below it: the advice is offered
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$CAROL" "carol pushable"; LOW=$(sha)
commit "$ALICE" "alice own held, with a prefix"; TIP=$(sha)
mkhold "$ALICE" "i said not yet"
run "$ALICE" all "refs/heads/main $TIP refs/heads/main $BASE"
eq    "own held commit with a prefix: refused" "$EC" 1
has   "own-hold, with a prefix: the prefix advice is offered" "$OUT" "or push only the prefix named above"
has   "own-hold, with a prefix: the prefix push line is there" "$OUT" "git push origin $LOW:main"

# --- a commit carrying two Session-Id values: the SECOND one is held
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
echo "$RANDOM" >> "$REPO/f.txt"; git -C "$REPO" add f.txt
git -C "$REPO" commit -q -m "two owners" -m "Session-Id: $ALICE
Session-Id: $BOB"
TIP=$(sha)
CSV="$(git -C "$REPO" log -1 --format='%(trailers:key=Session-Id,valueonly,separator=%x2C)')"
has   "fixture: the trailer list holds both sids" "$CSV" "$ALICE,$BOB"
mkhold "$BOB" "second token held"
run "$CAROL" all "refs/heads/main $TIP refs/heads/main $BASE"
eq    "a commit whose SECOND Session-Id is held is refused" "$EC" 1
has   "two-value refusal carries PUBLISH HOLD" "$OUT" "PUBLISH HOLD"
has   "two-value refusal names the held (second) sid" "$OUT" "hold-publish.sh release $BOB"
git -C "$REPO" update-ref -d "refs/holds/$BOB"
mkhold "$ALICE" "first token held"
run "$CAROL" all "refs/heads/main $TIP refs/heads/main $BASE"
eq    "and when the FIRST Session-Id is the held one" "$EC" 1
has   "first-token refusal names the first sid" "$OUT" "hold-publish.sh release $ALICE"

# --- the not-held CACHE must never hide a held token of a later multi-sid commit (fail-open
# if a cache hit on a not-held token ends the whole scan of that commit). The multi-sid commit
# is OLDER than a commit of its own first-token sid, so that sid is already cached not-held
# when the multi-sid commit is read (the loop is newest-first).
commit2() {  # <sid1> <sid2> <subject>: one commit carrying two Session-Id values
    echo "$RANDOM$RANDOM" >> "$REPO/f.txt"; git -C "$REPO" add f.txt
    git -C "$REPO" commit -q -m "$3" -m "Session-Id: $1
Session-Id: $2"
}
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit2 "$ALICE" "$BOB" "two owners, second held"
commit "$ALICE" "alice newer, same first sid"; TIP=$(sha)
mkhold "$BOB" "second token held, first cached not-held"
run "$CAROL" all "refs/heads/main $TIP refs/heads/main $BASE"
eq    "a multi-sid commit whose first token is cached not-held still has its second checked" "$EC" 1
has   "cache case: PUBLISH HOLD" "$OUT" "PUBLISH HOLD"
has   "cache case: the multi-sid commit is listed as held" "$OUT" "two owners, second held"
hasnt "cache case: the unheld newer commit is not listed" "$(report_rows "$OUT")" "alice newer"
# the mirror: held token FIRST, with a held-sid cache hit on the way (two held commits of one sid)
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB" "bob older, not held"
commit2 "$ALICE" "$BOB" "two owners, first held"
commit "$ALICE" "alice newest, held"; TIP=$(sha)
mkhold "$ALICE" "first token held"
run "$CAROL" all "refs/heads/main $TIP refs/heads/main $BASE"
eq    "mirror: refused" "$EC" 1
has   "mirror: the newest held commit is listed" "$(report_rows "$OUT")" "alice newest, held"
has   "mirror: the multi-sid commit (a cache hit on a HELD sid) is listed" "$(report_rows "$OUT")" "two owners, first held"
hasnt "mirror: the not-held older commit is not listed" "$(report_rows "$OUT")" "bob older"

# --- the unpublished prefix below the oldest held commit
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$ALICE" "alice first"; A1=$(sha)
commit "$BOB"   "bob held";    B1=$(sha)
commit "$ALICE" "alice second"; A2=$(sha)
mkhold "$BOB" "mid-stack"
run "$ALICE" all "refs/heads/main $A2 refs/heads/main $BASE"
eq    "stack with a held middle commit: refused" "$EC" 1
has   "the prefix below the oldest held commit is named as a push" "$OUT" "git push origin $A1:main"
hasnt "the sentence for an empty prefix is absent when there is a prefix" "$OUT" "nothing below the held commit"
has   "the prefix advice says the ordinary foreign-session check still applies" "$OUT" "still subject to the ordinary foreign-session check"
run "$ALICE" all "refs/heads/main $A1 refs/heads/main $BASE"
eq    "pushing exactly that prefix is allowed" "$EC" 0
run "$ALICE" - "$A1 $A1 refs/heads/main $BASE"
eq    "and so is the bare-sha refspec form of it" "$EC" 0
# a brand-new remote branch: the zero sha, so the prefix is everything below the held commit
run "$ALICE" all "refs/heads/main $A2 refs/heads/feature $ZERO"
eq    "a new remote branch carrying a held commit is refused" "$EC" 1
has   "its prefix push targets the branch being created" "$OUT" ":feature"
# held commit directly on top of the remote tip: nothing below it
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB"   "bob held"; B1=$(sha)
mkhold "$BOB" "right on top"
run "$ALICE" all "refs/heads/main $B1 refs/heads/main $BASE"
eq    "held commit right above the remote tip: refused" "$EC" 1
has   "says nothing below the held commit is unpublished" "$OUT" "nothing below the held commit is unpublished"
hasnt "and prints no prefix push line" "$OUT" "git push origin"

# --- SEVERAL held commits: the prefix is below the OLDEST, and every held commit is listed.
# (Also the spec row: a session that holds, then commits more, has all of them held.)
# Newest-first scan, so "oldest" is the LAST held commit met; taking the first (the newest)
# would advise a prefix that contains a held commit.
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB"   "bob one"
commit "$ALICE" "alice between"; MID=$(sha)
commit "$BOB"   "bob two"; TIP=$(sha)
mkhold "$BOB" "holds then commits more"
run "$ALICE" all "refs/heads/main $TIP refs/heads/main $BASE"
eq    "two held commits around an unheld one: refused" "$EC" 1
has   "the newer held commit is listed" "$(report_rows "$OUT")" "bob two"
has   "the older held commit is listed too" "$(report_rows "$OUT")" "bob one"
hasnt "the unheld commit between them is not listed as held" "$(report_rows "$OUT")" "alice between"
has   "nothing is below the OLDEST held commit" "$OUT" "nothing below the held commit is unpublished"
hasnt "no push line points above the oldest held commit" "$OUT" "git push origin"
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$ALICE" "alice low"; LOW=$(sha)
commit "$BOB"   "bob one"
commit "$ALICE" "alice between"; MID=$(sha)
commit "$BOB"   "bob two"; TIP=$(sha)
mkhold "$BOB" "holds then commits more"
run "$ALICE" all "refs/heads/main $TIP refs/heads/main $BASE"
eq    "with a pushable commit below the oldest held one: refused" "$EC" 1
has   "both held commits are listed" "$(report_rows "$OUT")" "bob one"
has   "(second)" "$(report_rows "$OUT")" "bob two"
has   "the prefix line is exactly the commit below the OLDEST held one" "$OUT" "git push origin $LOW:main"
hasnt "and nothing above the oldest held commit is advised" "$OUT" "git push origin $MID"

# --- a hold blob with no set-at line: age is unknown, not today's midnight
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB"   "bob held"; TIP=$(sha)
git -C "$REPO" update-ref "refs/holds/$BOB" "$(printf 'reason: no clock\nhead: x\n' | git -C "$REPO" hash-object -w --stdin)"
run "$ALICE" all "refs/heads/main $TIP refs/heads/main $BASE"
eq    "a hold blob without set-at is still refused" "$EC" 1
has   "a missing set-at prints an unknown age, not a made-up one" "$OUT" "held for unknown time"
has   "(and the reason is still read)" "$OUT" "reason: no clock"

# --- a PACKED ref is still a hold
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB"   "bob held"; TIP=$(sha)
mkhold "$BOB" "packed"
git -C "$REPO" pack-refs --all
eq    "fixture: the loose hold ref is gone after pack-refs" \
      "$(test -e "$REPO/.git/refs/holds/$BOB" && echo loose || echo packed)" packed
run "$ALICE" all "refs/heads/main $TIP refs/heads/main $BASE"
eq    "a packed hold still refuses" "$EC" 1
has   "packed hold: PUBLISH HOLD and the reason" "$OUT" "reason: packed"

# --- the hold is a ref in the COMMON dir: a linked worktree sees it
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB"   "bob held"; TIP=$(sha)
mkhold "$BOB" "seen from a worktree"
WT="$REPO-wt"
git -C "$REPO" worktree add -q "$WT" -b wt-branch
REPO_MAIN="$REPO"; REPO="$WT"
run "$ALICE" all "refs/heads/main $TIP refs/heads/main $BASE"
REPO="$REPO_MAIN"
eq    "run from a linked worktree: still refused" "$EC" 1
has   "worktree refusal carries PUBLISH HOLD" "$OUT" "PUBLISH HOLD"
git -C "$REPO" worktree remove --force "$WT"

# --- the trailer, and so the hold, survives amend and rebase
PREPARE="$(cd "$(dirname "$0")/../scripts" && pwd)/prepare-commit-msg-session-id.sh"
HOOKS_DIR="$(mktemp -d "$SUITE_TMP/hooks-XXXXXX")"
printf '#!/usr/bin/env bash\nexec "%s" "$@"\n' "$PREPARE" > "$HOOKS_DIR/prepare-commit-msg"
chmod +x "$HOOKS_DIR/prepare-commit-msg"
hcommit() {  # <sid> <subject>: a real commit through the stamping hook, in its own file
    echo "$RANDOM$RANDOM" > "$REPO/$RANDOM$RANDOM.txt"
    git -C "$REPO" add -A
    CLAUDE_CODE_SESSION_ID="$1" git -C "$REPO" commit -q -m "$2"
}
trailer_of() { git -C "$REPO" log -1 --format='%(trailers:key=Session-Id,valueonly)' "${1:-HEAD}" | tr -d '\n'; }

new_repo
git -C "$REPO" config core.hooksPath "$HOOKS_DIR"
hcommit "$ALICE" "alice base"; BASE=$(sha)
hcommit "$ALICE" "alice held via the hook"
eq    "fixture: the stamping hook wrote the trailer" "$(trailer_of)" "$ALICE"
mkhold "$ALICE" "survives amend"
CLAUDE_CODE_SESSION_ID="$BOB" git -C "$REPO" commit -q --amend --no-edit
TIP=$(sha)
eq    "git commit --amend by another session keeps the trailer" "$(trailer_of)" "$ALICE"
run "$BOB" all "refs/heads/main $TIP refs/heads/main $BASE"
eq    "the hold survives git commit --amend" "$EC" 1
has   "amend case: refusal is a hold refusal" "$OUT" "PUBLISH HOLD"

new_repo
git -C "$REPO" config core.hooksPath "$HOOKS_DIR"
hcommit "$ALICE" "alice base"
git -C "$REPO" checkout -q -b topic
hcommit "$ALICE" "alice held, to be rebased"
mkhold "$ALICE" "survives rebase"
git -C "$REPO" checkout -q main
hcommit "$ALICE" "main moves on"; MAIN_TIP=$(sha)
git -C "$REPO" checkout -q topic
CLAUDE_CODE_SESSION_ID="$BOB" GIT_EDITOR=true git -C "$REPO" rebase -q main
NEWH=$(sha)
eq    "the rebase really rewrote the commit onto the new base" \
      "$(git -C "$REPO" rev-parse "$NEWH^")" "$MAIN_TIP"
eq    "git rebase by another session keeps the trailer" "$(trailer_of)" "$ALICE"
run "$BOB" all "refs/heads/topic $NEWH refs/heads/topic $MAIN_TIP"
eq    "the hold survives a git rebase of the held commit" "$EC" 1
has   "rebase case: refusal is a hold refusal" "$OUT" "PUBLISH HOLD"
rm -r "$HOOKS_DIR"

# --- refs/holds is not sent by an ordinary push
new_repo
commit "$ALICE" "alice base"
commit "$BOB"   "bob held"
mkhold "$BOB" "stays local"
REMOTE="$(mktemp -d "$SUITE_TMP/remote-XXXXXX")"
git init -q --bare "$REMOTE"
git -C "$REPO" remote add rem "$REMOTE"
git -C "$REPO" push -q rem main 2>/dev/null
git -C "$REPO" push -q rem --all 2>/dev/null
eq    "fixture: the pushes really happened" \
      "$(git -C "$REMOTE" rev-parse refs/heads/main)" "$(sha)"
eq    "a plain push and push --all do not send refs/holds" \
      "$(git -C "$REMOTE" for-each-ref refs/holds | wc -c)" 0
eq    "(and the hold is still there locally)" \
      "$(git -C "$REPO" for-each-ref refs/holds | grep -c "refs/holds/$BOB")" 1
rm -r "$REMOTE"

# --- an unreadable hold store degrades, loudly once, and never claims a hold
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB"   "bob's work"
commit "$CAROL" "carol's work"; TIP=$(sha)
LINE="refs/heads/main $TIP refs/heads/main $BASE"
mkhold "$BOB" "held but unreadable"
mkhold "$CAROL" "also held but unreadable"
run "$ALICE" all "$LINE"
eq    "fixture: with a readable store both holds refuse" "$EC" 1
REAL_GIT="$(command -v git)"
SHIM_DIR="$(mktemp -d "$SUITE_TMP/shim-XXXXXX")"
printf '#!/usr/bin/env bash\nif [ "${1:-}" = rev-parse ] && [ "${2:-}" = -q ] && [ "${3:-}" = --verify ] && [[ "${4:-}" == refs/holds/* ]]; then exit 128; fi\nexec "%s" "$@"\n' "$REAL_GIT" > "$SHIM_DIR/git"
chmod +x "$SHIM_DIR/git"
RUN_PATH_PREFIX="$SHIM_DIR"
run "$ALICE" all "$LINE"
SHIM_ALL_OUT="$OUT"; SHIM_ALL_EC="$EC"
run "$ALICE" - "$LINE"
SHIM_NOACK_OUT="$OUT"; SHIM_NOACK_EC="$EC"
RUN_PATH_PREFIX=""
eq    "unreadable store, ack=all: the push passes, as with no hold" "$SHIM_ALL_EC" 0
hasnt "unreadable store, ack=all: no hold is claimed" "$SHIM_ALL_OUT" "PUBLISH HOLD"
eq    "unreadable store: exactly one warning line (two sids, two failed lookups)" \
      "$(printf '%s\n' "$SHIM_ALL_OUT" | grep -cF 'could not read refs/holds')" 1
eq    "unreadable store, no ack: the ordinary refusal, as with no hold" "$SHIM_NOACK_EC" 1
has   "unreadable store, no ack: the ordinary refusal ran" "$SHIM_NOACK_OUT" "OB-20"
hasnt "unreadable store, no ack: no hold is claimed" "$SHIM_NOACK_OUT" "PUBLISH HOLD"
eq    "unreadable store, no ack: still exactly one warning line" \
      "$(printf '%s\n' "$SHIM_NOACK_OUT" | grep -cF 'could not read refs/holds')" 1
rm -r "$SHIM_DIR"

# --- a push to a NON-BRANCH ref publishes a commit exactly as a branch push does
# The foreign check skips tags and refs/wip/*; the hold scan must not. Reachable from the
# documented release flow: `git push` and then, separately, `git push --tags`.
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB"   "bob held, tagged"; TIP=$(sha)
mkhold "$BOB" "tag case"
git -C "$REPO" tag v0 "$BASE"
git -C "$REPO" tag v1 "$TIP"
git -C "$REPO" tag -a -m annotated v2 "$TIP"; TAGOBJ=$(git -C "$REPO" rev-parse v2)
eq    "fixture: the annotated tag is a tag object, not the commit" \
      "$(git -C "$REPO" cat-file -t "$TAGOBJ")" tag
run "$ALICE" all "refs/tags/v1 $TIP refs/tags/v1 $ZERO"
eq    "a lightweight tag on a held commit is refused under ack=all" "$EC" 1
has   "lightweight tag: PUBLISH HOLD" "$OUT" "PUBLISH HOLD"
has   "lightweight tag: the held commit is listed" "$(report_rows "$OUT")" "bob held, tagged"
hasnt "lightweight tag: no branch prefix advice (it is a tag)" "$OUT" "git push origin"
run "$ALICE" all "refs/tags/v2 $TAGOBJ refs/tags/v2 $ZERO"
eq    "an annotated tag on a held commit is refused (the tag object is peeled)" "$EC" 1
has   "annotated tag: PUBLISH HOLD" "$OUT" "PUBLISH HOLD"
run "$ALICE" all "HEAD $TIP refs/tags/x $ZERO"
eq    "HEAD:refs/tags/x carrying a held commit is refused" "$EC" 1
has   "HEAD:refs/tags/x: PUBLISH HOLD" "$OUT" "PUBLISH HOLD"
run "$ALICE" all "HEAD $TIP refs/wip/x $ZERO"
eq    "HEAD:refs/wip/x carrying a held commit is refused" "$EC" 1
has   "HEAD:refs/wip/x: PUBLISH HOLD" "$OUT" "PUBLISH HOLD"
# controls, each with the hold STILL in place unless stated
run "$ALICE" - "refs/tags/v0 $BASE refs/tags/v0 $ZERO"
eq    "a tag on an unheld commit passes while the hold exists" "$EC" 0
eq    "(and says nothing)" "$(printf '%s' "$OUT" | wc -c)" 0
TREE=$(git -C "$REPO" rev-parse "$TIP^{tree}")
git -C "$REPO" tag tt "$TREE"
run "$ALICE" - "refs/tags/tt $TREE refs/tags/tt $ZERO"
eq    "a tag of a tree cannot carry a held commit: skipped" "$EC" 0
eq    "(and says nothing)" "$(printf '%s' "$OUT" | wc -c)" 0
run "$ALICE" all "(delete) $ZERO refs/tags/v1 $TIP"
eq    "deleting a tag is not a publish: skipped" "$EC" 0
git -C "$REPO" update-ref -d "refs/holds/$BOB"
run "$ALICE" all "refs/tags/v1 $TIP refs/tags/v1 $ZERO"
eq    "with the hold released the same tag push passes (positive control)" "$EC" 0
run "$ALICE" all "HEAD $TIP refs/wip/x $ZERO"
eq    "and so does the refs/wip push" "$EC" 0

# --- a range that cannot be listed must not publish a held commit
# (the pre-existing foreign check still fails open on this input; that is a separate bug)
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB"   "bob held, remote tip unknown"; TIP=$(sha)
mkhold "$BOB" "unknown tip"
UNKNOWN="$(printf 'a sha this store has never seen' | git -C "$REPO" hash-object --stdin)"
eq    "fixture: the remote tip is not in the local object store" \
      "$(git -C "$REPO" cat-file -e "$UNKNOWN" 2>/dev/null && echo present || echo absent)" absent
run "$ALICE" all "refs/heads/main $TIP refs/heads/main $UNKNOWN"
eq    "a force push over an unfetched remote tip is refused while a hold exists" "$EC" 1
has   "unknown tip: PUBLISH HOLD" "$OUT" "PUBLISH HOLD"
has   "unknown tip: the held commit is listed" "$(report_rows "$OUT")" "bob held, remote tip unknown"
git -C "$REPO" update-ref -d "refs/holds/$BOB"
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $UNKNOWN"
# CHANGED 2026-10-16: this used to pass in silence (the foreign scan's range was unlistable and
# failed open). The foreign scan now falls back to `<tip> --not --remotes`, so bob's commit is
# seen and refused as an ordinary foreign commit -- NOT as a hold (the hold is gone).
eq    "the same push with no hold: refused as an ordinary foreign commit" "$EC" 1
has   "(it names the foreign sid)" "$OUT" "$BOB"
hasnt "(and it is not a hold)" "$OUT" "PUBLISH HOLD"
# a failing `git log` -- with a hold anywhere, refuse; with none, behave as before
REAL_GIT="$(command -v git)"
SHIM_DIR="$(mktemp -d "$SUITE_TMP/shim-XXXXXX")"
printf '#!/usr/bin/env bash\nif [ "${1:-}" = log ]; then exit 128; fi\nexec "%s" "$@"\n' "$REAL_GIT" > "$SHIM_DIR/git"
chmod +x "$SHIM_DIR/git"
LINE="refs/heads/main $TIP refs/heads/main $BASE"
RUN_PATH_PREFIX="$SHIM_DIR"
run "$ALICE" all "$LINE"
NOHOLD_EC="$EC"; NOHOLD_OUT="$OUT"
mkhold "$BOB" "unlistable"
run "$ALICE" all "$LINE"
HOLD_EC="$EC"; HOLD_OUT="$OUT"
RUN_PATH_PREFIX=""
eq    "a range that cannot be listed, no hold anywhere: behaves as before (passes)" "$NOHOLD_EC" 0
hasnt "unlistable, no hold: no hold is claimed" "$NOHOLD_OUT" "PUBLISH HOLD"
eq    "a range that cannot be listed, a hold present: refused" "$HOLD_EC" 1
has   "unlistable with a hold: PUBLISH HOLD" "$HOLD_OUT" "PUBLISH HOLD"
has   "unlistable with a hold: says the range could not be listed" "$HOLD_OUT" "could not be listed while holds exist"
rm -r "$SHIM_DIR"

# --- the FOREIGN check covers every non-deletion ref and an unfetched remote tip
# docs/issues/archive/2026-10-06-the-foreign-session-check-skips-non-branch-refs-and-fails-open-on-an-unlistable-range.md
# Policy (operator decision 2026-10-16, option D): scan tags and refs/wip/* with the hold check's range
# (`<tip> --not --remotes` whenever the remote tip is not a local commit); an unlistable range with
# no hold present STAYS fail-open. Every refusal below has a silent twin on the same history.
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB"   "bob foreign, tagged"
commit "$ALICE" "alice on top"; TIP=$(sha)
UNKNOWN="$(printf 'a sha the foreign scan has never seen' | git -C "$REPO" hash-object --stdin)"
eq    "fixture: the remote tip is not in the local object store" \
      "$(git -C "$REPO" cat-file -e "$UNKNOWN" 2>/dev/null && echo present || echo absent)" absent
git -C "$REPO" tag -a -m annotated v2 "$TIP"; TAGOBJ=$(git -C "$REPO" rev-parse v2)
# controls first: the branch forms were always refused
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $BASE"
eq    "control (a): branch push over a known tip is refused" "$EC" 1
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $ZERO"
eq    "control (d2): a new branch is refused" "$EC" 1
# the defects
run "$ALICE" - "refs/tags/x $TIP refs/tags/x $ZERO"
eq    "(b) a lightweight tag carrying a foreign commit is refused" "$EC" 1
has   "(b) it names the foreign sid" "$OUT" "$BOB"
has   "(b) it lists the foreign commit" "$OUT" "bob foreign, tagged"
hasnt "(b) it is not a hold" "$OUT" "PUBLISH HOLD"
run "$ALICE" - "refs/tags/v2 $TAGOBJ refs/tags/v2 $ZERO"
eq    "(b) an annotated tag is peeled and refused too" "$EC" 1
has   "(b) annotated: names the foreign sid" "$OUT" "$BOB"
run "$ALICE" - "HEAD $TIP refs/wip/x $ZERO"
eq    "(c) a refs/wip/* push carrying a foreign commit is refused" "$EC" 1
has   "(c) it names the foreign sid" "$OUT" "$BOB"
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $UNKNOWN"
eq    "(d) a branch push over an unfetched remote tip is refused" "$EC" 1
has   "(d) it names the foreign sid" "$OUT" "$BOB"
run "$ALICE" - "refs/tags/x $TIP refs/tags/x $UNKNOWN"
eq    "(d) a tag push over an unfetched remote tag tip is refused" "$EC" 1
# --- the remedy for a tag / refs/wip/* refusal names THAT ref, not HEAD's branch
run "$ALICE" - "refs/tags/v9 $TIP refs/tags/v9 $ZERO"
eq    "remedy (tag): refused" "$EC" 1
has   "remedy (tag): says the refused ref is not a branch" "$OUT" "THE REFUSED REF IS NOT A BRANCH"
has   "remedy (tag): names the tag" "$OUT" "    refs/tags/v9  (at ${TIP:0:8})"
has   "remedy (tag): the ack line names the tag" "$OUT" 'git push origin refs/tags/v9'
hasnt "remedy (tag): no <your-sha> refspec onto HEAD's branch" "$OUT" "<your-sha>"
hasnt "remedy (tag): the closing advice does not name HEAD's branch" "$OUT" 'git push origin main`'
run "$ALICE" - "HEAD $TIP refs/wip/x $ZERO"
has   "remedy (wip): names refs/wip/x" "$OUT" "    refs/wip/x  (at ${TIP:0:8})"
hasnt "remedy (wip): no <your-sha> refspec" "$OUT" "<your-sha>"
run "$CAROL" - "refs/tags/v9 $TIP refs/tags/v9 $ZERO"
has   "remedy (tag, pusher owns nothing): names the tag" "$OUT" "    refs/tags/v9  (at ${TIP:0:8})"
has   "remedy (tag, pusher owns nothing): still the zero-ownership text" "$OUT" "YOU AUTHOR 0 OF THE"
# the annotated tag's row shows the PEELED commit, not the tag object: the witness for the peel
# (a tag of a tree behaves identically with or without it -- both fail open -- so it cannot be one)
run "$ALICE" - "refs/tags/v2 $TAGOBJ refs/tags/v2 $ZERO"
has   "remedy (annotated tag): the row shows the peeled commit" "$OUT" "    refs/tags/v2  (at ${TIP:0:8})"
hasnt "remedy (annotated tag): not the tag object's sha" "$OUT" "(at ${TAGOBJ:0:8})"
# controls: a branch refusal keeps its branch remedy and does not claim the ref is not a branch
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $BASE"
has   "remedy (branch): keeps the refspec advice" "$OUT" "<your-sha>:"
hasnt "remedy (branch): does not say the ref is not a branch" "$OUT" "THE REFUSED REF IS NOT A BRANCH"
# a push of both: each remedy is present
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $BASE"$'\n'"refs/tags/v9 $TIP refs/tags/v9 $ZERO"
has   "remedy (branch + tag): the branch refspec advice" "$OUT" "<your-sha>:"
has   "remedy (branch + tag): and the tag's" "$OUT" "    refs/tags/v9  (at ${TIP:0:8})"
# the silent twins -- the same shapes with nothing foreign to publish
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$ALICE" "alice two"; TIP=$(sha)
UNKNOWN="$(printf 'a sha the foreign scan has never seen' | git -C "$REPO" hash-object --stdin)"
git -C "$REPO" tag -a -m annotated v2 "$TIP"; TAGOBJ=$(git -C "$REPO" rev-parse v2)
for form in "refs/tags/x $TIP refs/tags/x $ZERO" "refs/tags/v2 $TAGOBJ refs/tags/v2 $ZERO" \
            "HEAD $TIP refs/wip/x $ZERO" "refs/heads/main $TIP refs/heads/main $UNKNOWN" \
            "refs/tags/x $TIP refs/tags/x $UNKNOWN"; do
    run "$ALICE" - "$form"
    eq  "own commits only, silent twin: $(printf '%s' "$form" | cut -d' ' -f3), remote tip $(printf '%s' "$form" | cut -d' ' -f4 | cut -c1-8)" "$EC" 0
    eq  "  and says nothing" "$(printf '%s' "$OUT" | wc -c)" 0
done
# a foreign commit that is ALREADY published is not re-litigated on a tag (range is `--not --remotes`)
new_repo
commit "$BOB"   "bob already published"
git -C "$REPO" update-ref refs/remotes/origin/main HEAD
commit "$ALICE" "alice new"; TIP=$(sha)
git -C "$REPO" tag rel "$TIP"
run "$ALICE" - "refs/tags/rel $TIP refs/tags/rel $ZERO"
eq    "a tag over an already-published foreign commit: allowed" "$EC" 0
eq    "  and says nothing" "$(printf '%s' "$OUT" | wc -c)" 0
# a tag whose target is not a commit, a deletion, and no pusher sid: all still skipped
new_repo
commit "$ALICE" "alice base"
commit "$BOB"   "bob foreign"; TIP=$(sha)
TREE=$(git -C "$REPO" rev-parse "$TIP^{tree}")
git -C "$REPO" tag tt "$TREE"
run "$ALICE" - "refs/tags/tt $TREE refs/tags/tt $ZERO"
eq    "a tag of a tree carries no commit: skipped" "$EC" 0
run "$ALICE" - "(delete) $ZERO refs/tags/v1 $TIP"
eq    "deleting a tag is not a publish: skipped" "$EC" 0
run "-" - "refs/tags/x $TIP refs/tags/x $ZERO"
eq    "no pusher session id (a human running the release flow): tag push allowed" "$EC" 0
eq    "  and says nothing" "$(printf '%s' "$OUT" | wc -c)" 0
# the ack covers a tag exactly as it covers a branch
run "$ALICE" "$BOB" "refs/tags/x $TIP refs/tags/x $ZERO"
eq    "an ack naming the foreign author lets the tag through" "$EC" 0
run "$ALICE" "$CAROL" "refs/tags/x $TIP refs/tags/x $ZERO"
eq    "an ack naming someone else does not" "$EC" 1
# an unlistable range with NO hold stays fail-open (option D); the hold check owns the fail-closed case
REAL_GIT="$(command -v git)"
SHIM_DIR="$(mktemp -d "$SUITE_TMP/shim-XXXXXX")"
printf '#!/usr/bin/env bash\nif [ "${1:-}" = log ]; then exit 128; fi\nexec "%s" "$@"\n' "$REAL_GIT" > "$SHIM_DIR/git"
chmod +x "$SHIM_DIR/git"
RUN_PATH_PREFIX="$SHIM_DIR"
run "$ALICE" - "refs/tags/x $TIP refs/tags/x $ZERO"
RUN_PATH_PREFIX=""
eq    "an unlistable range, no hold anywhere: stays fail-open (policy D)" "$EC" 0
rm -r "$SHIM_DIR"

# --- the prefix advice names the remote the hook was given, not a hard-coded origin
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$ALICE" "alice first"; A1=$(sha)
commit "$BOB"   "bob held"
commit "$ALICE" "alice second"; A2=$(sha)
mkhold "$BOB" "remote name"
RUN_REMOTE=upstream
run "$ALICE" all "refs/heads/main $A2 refs/heads/main $BASE"
RUN_REMOTE=
eq    "remote-name case: refused" "$EC" 1
has   "the prefix advice uses the remote the hook was given" "$OUT" "git push upstream $A1:main"
hasnt "and does not hard-code origin" "$OUT" "git push origin"

# --- G1: a remote tip this store has never seen must not produce the false "no prefix" sentence.
# origin/main is BASE, local is A1 (pusher's) -> B1 (held) -> U1, and git hands the hook a remote
# sha that is not in the object store. An unpublished prefix (A1) exists, so "nothing below the held
# commit is unpublished" would be false; the guard cannot count it and must say THAT.
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$ALICE" "alice pusher's own"; A1=$(sha)
commit "$BOB"   "bob held, unknown tip"; B1=$(sha)
commit "$ALICE" "alice on top"; U1=$(sha)
git -C "$REPO" update-ref refs/remotes/origin/main "$BASE"
mkhold "$BOB" "unknown tip advice"
UNKNOWN="$(printf 'another sha this store has never seen' | git -C "$REPO" hash-object --stdin)"
eq    "G1 fixture: the remote tip is not in the local object store" \
      "$(git -C "$REPO" cat-file -e "$UNKNOWN" 2>/dev/null && echo present || echo absent)" absent
run "$ALICE" all "refs/heads/main $U1 refs/heads/main $UNKNOWN"
eq    "G1: a hold over an unknown remote tip is refused" "$EC" 1
has   "G1: the hold refusal ran and lists the held commit" "$(report_rows "$OUT")" "bob held, unknown tip"
hasnt "G1: it does not claim there is no prefix to push" "$OUT" "There is no prefix to push"
hasnt "G1: nor that nothing below the held commit is unpublished" "$OUT" "nothing below the held commit is unpublished"
has   "G1: it says the prefix cannot be computed, and why" "$OUT" "No prefix can be computed: the remote tip ${UNKNOWN:0:8} is not in the local object store"
has   "G1: it tells the reader to fetch first" "$OUT" "Run git fetch, then push again."

# --- G2: an UNRELATED hold must not refuse a force push of the pusher's own commit over an unknown
# remote tip. The hold scan falls back to "everything not on a remote" for such a tip; without that
# fallback the range cannot be listed and the guard refuses on a hold that has nothing to do with it.
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$ALICE" "alice own, force pushed"; TIP=$(sha)
git -C "$REPO" update-ref refs/remotes/origin/main "$BASE"
mkhold "$CAROL" "unrelated hold"
UNKNOWN="$(printf 'yet another sha this store has never seen' | git -C "$REPO" hash-object --stdin)"
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $UNKNOWN"
eq    "G2: an unrelated hold + a force push of your own commit over an unknown tip passes" "$EC" 0
eq    "G2: (and says nothing)" "$(printf '%s' "$OUT" | wc -c)" 0
mkhold "$ALICE" "now it is hers"
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $UNKNOWN"
eq    "G2: the same push is refused once the pusher's own commit is held (the guard ran)" "$EC" 1
has   "G2: (as a hold refusal)" "$OUT" "PUBLISH HOLD"

# --- G3: one age scheme -- Ns / Nm / Nh / Nd -- shared with `hold-publish.sh list` (scripts/hold-age.sh)
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB"   "bob's held work"; TIP=$(sha)
LINE="refs/heads/main $TIP refs/heads/main $BASE"
mkhold "$BOB" "half an hour" "$(date -u -d '30 minutes ago' +%Y-%m-%dT%H:%M:%SZ)"
run "$ALICE" - "$LINE"
eq    "G3: refused (30 minute hold)" "$EC" 1
has   "G3: a hold set 30 minutes ago shows minutes" "$OUT" "held for 30m"
hasnt "G3: and not the old 0h" "$OUT" "held for 0h"
mkhold "$BOB" "seconds" "$(date -u -d '10 seconds ago' +%Y-%m-%dT%H:%M:%SZ)"
run "$ALICE" - "$LINE"
has   "G3: (the hold refusal ran)" "$OUT" "PUBLISH HOLD"
case "$(printf '%s\n' "$OUT" | grep -oE 'held for [0-9]+[smhd]( |$)')" in
    "held for "[0-9]*"s"*) ok "G3: a hold set 10 seconds ago shows seconds" ;;
    *) no "G3: a hold set 10 seconds ago shows seconds" "got: $(printf '%s\n' "$OUT" | grep -F 'held for')" ;;
esac
mkhold "$BOB" "two days" "$(date -u -d '49 hours ago' +%Y-%m-%dT%H:%M:%SZ)"
run "$ALICE" - "$LINE"
has   "G3: 49 hours is 2 days, not 49h" "$OUT" "held for 2d"

# --- G5: the prefix advice is PER PUSHED REF. main: ALICE A1 then BOB's held B1 (a prefix exists);
# other: a branch whose held commit sits right on its remote tip (no prefix). Two refs, one stdin.
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
git -C "$REPO" branch other "$BASE"
commit "$ALICE" "alice pushable"; A1=$(sha)
commit "$BOB"   "bob held on main"; B1=$(sha)
git -C "$REPO" checkout -q other
commit "$BOB"   "bob held at the base of other"; B2=$(sha)
git -C "$REPO" checkout -q main
mkhold "$BOB" "two refs"
TWO="refs/heads/main $B1 refs/heads/main $BASE"$'\n'"refs/heads/other $B2 refs/heads/other $BASE"
run "$ALICE" all "$TWO"
eq    "G5: a push of two refs, each carrying a held commit, is refused" "$EC" 1
has   "G5: both held commits are listed" "$(report_rows "$OUT")" "bob held on main"
has   "G5: (second)" "$(report_rows "$OUT")" "bob held at the base of other"
has   "G5: main's pushable prefix is named" "$OUT" "git push origin $A1:main"
MAIN_LINES="$(printf '%s\n' "$OUT" | grep -F '[main]' || true)"
OTHER_LINES="$(printf '%s\n' "$OUT" | grep -F '[other]' || true)"
hasnt "G5: main's lines never say there is no prefix" "$MAIN_LINES" "no prefix"
has   "G5: the other ref says there is no prefix to push" "$OTHER_LINES" "There is no prefix to push"
hasnt "G5: no prefix push is advised for the other ref" "$OUT" ":other"
# and with the refs in the opposite order, so "the last ref wins" cannot pass by luck
TWO_REV="refs/heads/other $B2 refs/heads/other $BASE"$'\n'"refs/heads/main $B1 refs/heads/main $BASE"
run "$ALICE" all "$TWO_REV"
has   "G5 (reversed order): main's pushable prefix is still named" "$OUT" "git push origin $A1:main"
has   "G5 (reversed order): the other ref still says there is no prefix" "$(printf '%s\n' "$OUT" | grep -F '[other]' || true)" "There is no prefix to push"

# --- G6: a NEW remote branch (zero sha): the prefix is only what is not already on some remote
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$ALICE" "alice first"; A1=$(sha)
commit "$BOB"   "bob held"; B1=$(sha)
mkhold "$BOB" "new branch"
git -C "$REPO" update-ref refs/remotes/origin/main "$A1"
run "$ALICE" all "refs/heads/main $B1 refs/heads/feature $ZERO"
eq    "G6: a new branch whose parent is already on a remote: refused" "$EC" 1
has   "G6: (the hold refusal ran and lists the held commit)" "$(report_rows "$OUT")" "bob held"
has   "G6: it says there is no prefix to push" "$OUT" "There is no prefix to push"
hasnt "G6: and advises no push of the already-published parent" "$OUT" "git push origin"
git -C "$REPO" update-ref refs/remotes/origin/main "$BASE"
run "$ALICE" all "refs/heads/main $B1 refs/heads/feature $ZERO"
eq    "G6: the parent is not on any remote any more: still refused" "$EC" 1
has   "G6: now the prefix is advised, to the new branch" "$OUT" "git push origin $A1:feature"
hasnt "G6: and the no-prefix sentence is gone" "$OUT" "There is no prefix to push"

# --- G7: resolve-sids.sh / hold-age.sh are sourced ONCE, near the top, outside the hold block
eq    "G7: the guard sources resolve-sids.sh exactly once" \
      "$(grep -cE '^[[:space:]]*\. "[^"]*resolve-sids\.sh"' "$GUARD")" 1
eq    "G7: and defines its resolve_sids fallback stub exactly once" \
      "$(grep -cE 'resolve_sids\(\) \{' "$GUARD")" 1
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB"   "bob's ordinary work"
commit "$ALICE" "alice on top"; TIP=$(sha)
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $BASE"
eq    "G7: the ordinary (foreign) refusal still runs" "$EC" 1
has   "G7: it resolved the session with the sourced function" "$OUT" "[?]"
hasnt "G7: no 'command not found'" "$OUT" "command not found"
run - - "refs/heads/main $TIP refs/heads/main $BASE"
eq    "G7: with no CLAUDE_CODE_SESSION_ID the guard still exits 0" "$EC" 0
eq    "G7: and says nothing" "$(printf '%s' "$OUT" | wc -c)" 0
# a guard alone, without hold-age.sh or resolve-sids.sh beside it: the hold refusal still runs,
# and the age degrades to "unknown time", never a wrong number
mkhold "$BOB" "lone guard"
G7_REAL="$GUARD"
G7_DIR="$(mktemp -d "$SUITE_TMP/prepush-guard-lone-hold-XXXXXX")"
cp "$G7_REAL" "$G7_DIR/pre-push-foreign-session-guard.sh"
cp "$(dirname "$G7_REAL")"/publish-identity.{sh,py} "$(dirname "$G7_REAL")/../bundled/session_context.py" "$G7_DIR/"
GUARD="$G7_DIR/pre-push-foreign-session-guard.sh"
run "$ALICE" - "refs/heads/main $TIP refs/heads/main $BASE"
GUARD="$G7_REAL"
eq    "G7: a lone guard still refuses a held commit" "$EC" 1
has   "G7: (as a hold refusal)" "$OUT" "PUBLISH HOLD"
has   "G7: its age degrades to unknown time" "$OUT" "held for unknown time"
hasnt "G7: and nothing is 'command not found'" "$OUT" "command not found"

# --- G5b: the per-ref state must be RESET between refs. main carries a held commit, `clean` carries
# none. The clean ref must get no advice line of its own, whichever order git lists them in, and
# when main has a pushable prefix that push line must be labelled `main` only.
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
git -C "$REPO" branch clean "$BASE"
commit "$ALICE" "alice pushable on main"; A1=$(sha)
commit "$BOB"   "bob held on main"; B1=$(sha)
git -C "$REPO" checkout -q clean
commit "$ALICE" "alice unheld on clean"; C1=$(sha)
git -C "$REPO" checkout -q main
mkhold "$BOB" "reset between refs"
HELD_FIRST="refs/heads/main $B1 refs/heads/main $BASE"$'\n'"refs/heads/clean $C1 refs/heads/clean $BASE"
CLEAN_FIRST="refs/heads/clean $C1 refs/heads/clean $BASE"$'\n'"refs/heads/main $B1 refs/heads/main $BASE"
for ORDER in HELD_FIRST CLEAN_FIRST; do
    run "$ALICE" all "${!ORDER}"
    eq    "G5b ($ORDER): refused" "$EC" 1
    has   "G5b ($ORDER): main's pushable prefix is printed (the hold refusal ran)" "$OUT" "git push origin $A1:main"
    has   "G5b ($ORDER): main's line carries its own label" "$OUT" "[main] The commits below the oldest held one are not held"
    hasnt "G5b ($ORDER): the unheld ref gets no advice line of its own" "$OUT" "[clean]"
    hasnt "G5b ($ORDER): and no push line is labelled with the unheld branch" "$OUT" ":clean"
done
# the same with no prefix on main: its no-prefix line is printed, the clean ref still gets nothing
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
git -C "$REPO" branch clean "$BASE"
commit "$BOB"   "bob held right on the tip"; B1=$(sha)
git -C "$REPO" checkout -q clean
commit "$ALICE" "alice unheld on clean"; C1=$(sha)
git -C "$REPO" checkout -q main
mkhold "$BOB" "reset between refs, no prefix"
run "$ALICE" all "refs/heads/main $B1 refs/heads/main $BASE"$'\n'"refs/heads/clean $C1 refs/heads/clean $BASE"
eq    "G5b (no prefix): refused" "$EC" 1
has   "G5b (no prefix): main says there is no prefix to push" "$OUT" "[main] There is no prefix to push"
hasnt "G5b (no prefix): the unheld ref is not given an invented no-prefix line" "$OUT" "[clean]"

# --- G2b/G6b: a held commit that is ALREADY on a remote-tracking ref is published, so a NEW branch
# (zero sha) or a force push over an UNKNOWN tip above it must pass. Each is paired with the same
# push where the held commit is on no remote, which must be refused (so neither can pass vacuously).
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB"   "bob held, already published"; B1=$(sha)
commit "$ALICE" "alice on top"; U1=$(sha)
mkhold "$BOB" "published already"
UNKNOWN="$(printf 'a made-up remote tip for the published case' | git -C "$REPO" hash-object --stdin)"
git -C "$REPO" update-ref refs/remotes/origin/main "$BASE"
run "$ALICE" all "refs/heads/main $U1 refs/heads/feature $ZERO"
eq    "G6b control: held commit on no remote, new branch: refused" "$EC" 1
has   "G6b control: (as a hold refusal listing it)" "$(report_rows "$OUT")" "bob held, already published"
run "$ALICE" all "refs/heads/main $U1 refs/heads/main $UNKNOWN"
eq    "G2b control: held commit on no remote, unknown tip: refused" "$EC" 1
has   "G2b control: (as a hold refusal listing it)" "$(report_rows "$OUT")" "bob held, already published"
git -C "$REPO" update-ref refs/remotes/origin/main "$B1"
run "$ALICE" - "refs/heads/main $U1 refs/heads/feature $ZERO"
eq    "G6b: the held commit is already on a remote-tracking ref: a new branch above it passes" "$EC" 0
eq    "G6b: (and says nothing)" "$(printf '%s' "$OUT" | wc -c)" 0
run "$ALICE" - "refs/heads/main $U1 refs/heads/main $UNKNOWN"
eq    "G2b: the same over an unknown remote tip passes" "$EC" 0
eq    "G2b: (and says nothing)" "$(printf '%s' "$OUT" | wc -c)" 0

# --- NEGATIVE CONTROL: the hold logic deleted from a copy lets the held push through.
# The marker count is asserted first: without it a sed that matched nothing would copy the
# guard unchanged and the "control" would be a second run of the real thing.
NC_COUNT_OK=1
for m in "# BEGIN PUBLISH HOLD" "# END PUBLISH HOLD" \
         "# BEGIN PUBLISH HOLD (helper)" "# END PUBLISH HOLD (helper)" \
         "# BEGIN PUBLISH HOLD (refusal)" "# END PUBLISH HOLD (refusal)"; do
    [ "$(grep -cxF -- "$m" "$GUARD")" -eq 1 ] || { NC_COUNT_OK=0; no "marker appears exactly once: $m"; }
done
[ "$NC_COUNT_OK" -eq 1 ] && ok "every PUBLISH HOLD marker appears exactly once, on its own line"
NC_DIR="$(mktemp -d "$SUITE_TMP/nc-XXXXXX")"
cp "$(dirname "$GUARD")"/publish-identity.{sh,py} "$(dirname "$GUARD")/../bundled/session_context.py" "$NC_DIR/"
sed '/^# BEGIN PUBLISH HOLD/,/^# END PUBLISH HOLD/d' "$GUARD" > "$NC_DIR/pre-push-foreign-session-guard.sh"
chmod +x "$NC_DIR/pre-push-foreign-session-guard.sh"
eq    "the stripped copy is a different file" \
      "$(cmp -s "$GUARD" "$NC_DIR/pre-push-foreign-session-guard.sh" && echo same || echo different)" different
eq    "the stripped copy is still valid bash" \
      "$(bash -n "$NC_DIR/pre-push-foreign-session-guard.sh" 2>/dev/null && echo valid || echo broken)" valid
new_repo
commit "$ALICE" "alice base"; BASE=$(sha)
commit "$BOB"   "bob's held work"
commit "$ALICE" "alice on top"; TIP=$(sha)
mkhold "$BOB" "waiting"
LINE="refs/heads/main $TIP refs/heads/main $BASE"
GUARD_REAL="$GUARD"
GUARD="$NC_DIR/pre-push-foreign-session-guard.sh"
run "$ALICE" all "$LINE"
NC_EC="$EC"; NC_OUT="$OUT"
run "$ALICE" - "$LINE"
NC_PLAIN_EC="$EC"; NC_PLAIN_OUT="$OUT"
GUARD="$GUARD_REAL"
eq    "negative control: with the block deleted, the held push passes under ack=all" "$NC_EC" 0
hasnt "negative control: and no hold is claimed" "$NC_OUT" "PUBLISH HOLD"
eq    "negative control: the stripped guard still runs (ordinary refusal without an ack)" "$NC_PLAIN_EC" 1
has   "negative control: ...and it names the class, so it is not a dead script" "$NC_PLAIN_OUT" "OB-20"
run "$ALICE" all "$LINE"
eq    "the real guard refuses the same push (the control differs only by the block)" "$EC" 1
rm -r "$NC_DIR"
RUN_HOME=""
rm -r "$HOLD_HOME"

echo
echo "-------------------------------------------"
echo "  $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ] || exit 1
