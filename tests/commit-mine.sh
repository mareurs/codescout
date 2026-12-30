#!/usr/bin/env bash
# tests/commit-mine.sh — the empty intersection, and the commit form that leaves it.
#
# WHAT THIS GUARDS
#
# On a shared index, a session whose own staged change is COUPLED to a file a peer is
# also editing had no compliant commit
# (`docs/issues/archive/2026-09-01-two-correct-pre-commit-guards-have-an-empty-intersection.md`):
#
#   R1  bare `git commit`            -> foreign-index refuses: the index holds a peer's path
#   R2  `git commit -- <both files>` -> unreviewed-content refuses: a pathspec commit takes
#                                       the WHOLE working-tree file, peer's hunk included
#   R3  `git commit -- <bug file>`   -> ledger-counts refuses: the class gained a member and
#                                       the bug file has no `## Class fit` (until 2026-10-16 the
#                                       reason was: its `**Members:**` line did not change)
#
# R1-R3 assert that reproduction. They are the RED this suite was written from, kept as
# regression cases: if one of them stops refusing, the premise of `scripts/commit-mine.sh`
# has changed and this file should be re-read, not just re-greened.
#
# THE PREMISE CHANGED ON 2026-10-16, and R4 records it. CHECK 3 now reads the bug file's own
# `## Class fit`, so a bug file that carries one commits ALONE: the ledger half of the empty
# intersection is gone. The helper is still needed, because R1 and R2 are about the shared index,
# not about the ledger, and F1-F12 below still build their entangled state with an IC-1 edit that
# a peer also touches. What no longer exists is a RULE that forces the coupling.
#
# F1-F9 are the helper's contract. MEASURED with scripts/mutation-probe.sh, eight mutations,
# one per guarded site, all killed against a 37/0 baseline. Which assertion kills each is
# recorded because it is NOT the one the first draft of this header named:
#   - private index built from EVERY staged entry  -> killed by "F1 helper exits 0": the
#     foreign-index guard, judging the PRIVATE index, refuses the peer's path. That is the
#     design's defence in depth working, and it means "b.txt is not in HEAD" is a BACKSTOP
#     that kills nothing on its own while that guard runs.
#   - pathspec commit of my paths                   -> killed by "F1 helper exits 0" too:
#     unreviewed-content refuses first, so "HEAD's IC-1 lacks B's line" is likewise a backstop.
#   - an empty middle field in `--classify` output  -> killed by F1: `read` collapses the two
#     tabs, the path lands in the owner field, and nothing is classified as yours.
#   - rename-split check off -> F6 | no-log fail-open -> F8 | sequencer fail-open -> F9
#   - `--` not refused -> F7 | refusal's pointer to the helper deleted -> R1
# Both backstops stay: each is the only assertion that would see the wrong commit if a
# guard above it ever admitted the input. Inert-as-killer, not inert-as-check.
# F10-F12 (an unattributed `-` leftover, fe8affc7) were mutated the same way, one per site, and
# the probe's own verdict is INCONCLUSIVE for any non-cargo runner, so these are read off the
# suite's summary line against its 53/0 baseline:
#   - the `-` split deleted             -> F10 x5 + F11 x3 (45/8)
#   - the closing line's unattributed tail deleted -> F10 closing + F11 tail (51/2)
#   - the "for their owners" clause made unconditional -> F12 only (52/1): it is the one case
#     where nothing is left behind, and nothing else pins the ordinary closing line
#   - the remedy pointer to the conventions page deleted -> F10 pointer (52/1)
# F2 kills the hazard the design argument says cannot happen: that committing from a
# private index leaves the SHARED index stale, so the peer's next bare commit reverts mine.
#
# Fixtures are throwaway repos under `mktemp -d` — never this checkout, which several
# sessions share. The corpus is synthetic and minimal for the same reason as
# tests/pre-commit-ledger-divergence.sh, whose fixture rules (ELEVEN classes, LETTERED slugs,
# roster and per-class files kept apart) apply here unchanged and are not re-derived.
set -uo pipefail
# Each case declares its own identity; never inherit an enclosing Claude/Codex/explicit context.
unset CLAUDE_CODE_SESSION_ID CODEX_SESSION_ID CODEX_THREAD_ID CODESCOUT_CONTEXT_FILE ANTIGRAVITY_CONVERSATION_ID ANTIGRAVITY_SOURCE_METADATA

SELF_ROOT=$(cd "$(dirname "$0")/.." && pwd)
PASS=0
FAIL=0

ok() { PASS=$((PASS + 1)); }
no() { FAIL=$((FAIL + 1)); echo "FAIL: $1"; [ -n "${2:-}" ] && printf '  %s\n' "$2"; }
eq() { [ "$2" = "$3" ] && ok || no "$1" "actual:   $2
  expected: $3"; }
has() { [[ "$2" == *"$3"* ]] && ok || no "$1" "missing: $3"; }
hasnt() { [[ "$2" == *"$3"* ]] && no "$1" "unexpected: $3" || ok; }

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

A=aaaaaaaa-0000-4000-8000-00000000000a
B=bbbbbbbb-0000-4000-8000-00000000000b
# The corpus writers and the three fixture traps (ELEVEN classes, LETTERED slugs, roster and
# per-class files kept apart) live in one place, shared with the divergence suite.
# shellcheck source=lib/ledger-corpus.sh
source "$SELF_ROOT/tests/lib/ledger-corpus.sh"
IC1=docs/trackers/issue-clusters/IC-1-demo-a.md
BUG=docs/issues/2026-09-24-new-bug.md
# 49 letters or digits, over the 40 the rule asks for; the content is not what the cases test.
FIT='the selector covers one of the two forms the population has'

# The corpus is committed BEFORE the hooks are installed, so the stage log starts absent and
# every row in it is written by a case below. F8 depends on that: it is the no-log case.
new_repo() {
    local p="$WORK/repo$RANDOM$RANDOM"
    mkdir -p "$p/docs/trackers/issue-clusters" "$p/docs/issues" "$p/scripts"
    git -C "$p" init -q
    git -C "$p" config user.email t@t
    git -C "$p" config user.name t
    ledger_write_roster "$p"
    ledger_write_classes "$p"
    echo "same content" > "$p/old.txt"
    for f in pre-commit-foreign-index.sh pre-commit-unreviewed-content.sh \
             pre-commit-ledger-counts.py post-index-change-stage-log.sh \
             commit-sequence-tail.txt commit-mine.sh publish-identity.sh publish-identity.py; do
        [ -f "$SELF_ROOT/scripts/$f" ] && cp "$SELF_ROOT/scripts/$f" "$p/scripts/"
    done
    mkdir -p "$p/bundled"
    cp "$SELF_ROOT/bundled/session_context.py" "$p/bundled/"
    git -C "$p" add -A >/dev/null
    git -C "$p" commit -qm corpus
    # The three guards that judge a commit's INDEX, in scripts/pre-commit-run.sh's order, and
    # like it they all run and any refusal fails the commit. rustfmt and orphaned-citations
    # are left out: none reads ownership, and each needs a repo this is not.
    cat > "$p/.git/hooks/pre-commit" <<'HOOK'
#!/usr/bin/env bash
rc=0
bash scripts/pre-commit-unreviewed-content.sh || rc=1
bash scripts/pre-commit-foreign-index.sh || rc=1
python3 scripts/pre-commit-ledger-counts.py || rc=1
exit $rc
HOOK
    cat > "$p/.git/hooks/post-index-change" <<'HOOK'
#!/usr/bin/env bash
exec bash scripts/post-index-change-stage-log.sh "$@"
HOOK
    chmod +x "$p/.git/hooks/pre-commit" "$p/.git/hooks/post-index-change"
    echo "$p"
}

as() { local sid="$1"; shift; env -u CODEX_SESSION_ID -u CODEX_THREAD_ID -u CODESCOUT_CONTEXT_FILE CLAUDE_CODE_SESSION_ID="$sid" "$@"; }
# A Codex-only caller: no Claude variable, CODEX_SESSION_ID set.
asx() { local sid="$1"; shift; env -u CLAUDE_CODE_SESSION_ID -u CODEX_THREAD_ID -u CODESCOUT_CONTEXT_FILE CODEX_SESSION_ID="$sid" "$@"; }

# The entangled state, built the way two sessions actually reach it:
#   A files a bug in class demo-a and names it on IC-1's Members line, staging both;
#   B stages an unrelated file, then edits IC-1 in the working tree WITHOUT staging.
# So IC-1's index entry is A's alone while the working-tree file holds both hunks.
entangle() {
    printf -- '---\nkind: bug\nstatus: open\ntags:\n- cluster/demo-a\n---\n\n# BUG: new\n' > "$BUG"
    # The IC-1 hunk is no longer REQUIRED by any rule. It stays so that A's staged set is still
    # coupled to a file B is also editing, which is what F1-F12 are about.
    sed -i 's/^\*\*Members:\*\* none yet\.$/**Members:** none yet. +1: `new-bug` — filed by A./' "$IC1"
    as "$A" git add -- "$BUG" "$IC1"
    echo theirs > b.txt
    as "$B" git add -- b.txt
    printf '\nA note B is still writing.\n' >> "$IC1"
}

head_of() { git rev-parse HEAD; }

# ------------------------------------------------------------ R1-R3: the reproduction
cd "$(new_repo)" || exit 1
entangle
h0=$(head_of)

out=$(as "$A" git commit -qm r1 2>&1); rc=$?
[ "$rc" -ne 0 ] && ok || no "R1 bare commit is refused"
eq "R1 refusal leaves HEAD alone" "$(head_of)" "$h0"
has "R1 refusal names the peer's path" "$out" "b.txt"
has "R1 refusal points at the helper, the one route this suite proves exists" "$out" "commit-mine.sh"

out=$(as "$A" git commit -qm r2 -- "$BUG" "$IC1" 2>&1); rc=$?
[ "$rc" -ne 0 ] && ok || no "R2 pathspec commit of both files is refused"
eq "R2 refusal leaves HEAD alone" "$(head_of)" "$h0"
has "R2 is refused for the peer's unstaged hunk" "$out" "content you never staged"

out=$(as "$A" git commit -qm r3 -- "$BUG" 2>&1); rc=$?
[ "$rc" -ne 0 ] && ok || no "R3 pathspec commit of the bug file alone is refused"
eq "R3 refusal leaves HEAD alone" "$(head_of)" "$h0"
has "R3 is refused by the ledger rule" "$out" "a class gained a member"
has "R3 says why: the bug file has no Class fit" "$out" 'has no `## Class fit` section'

# A does what the refusal says: writes the section into the bug file and restages it. From here
# on the commit is one the hook accepts, so F1 starts from a state a helper can finish.
printf '\n## Class fit\n%s\n' "$FIT" >> "$BUG"
as "$A" git add -- "$BUG"

# ------------------------------------------------------------ F1: the helper commits exactly A's
out=$(as "$A" bash scripts/commit-mine.sh -m fix 2>&1); rc=$?
eq "F1 helper exits 0" "$rc" "0"
[ "$rc" -eq 0 ] || printf '  output: %s\n' "$out"
eq "F1 exactly one new commit" "$(git rev-list --count "$h0"..HEAD 2>/dev/null)" "1"
eq "F1 commits exactly A's two paths" \
    "$(git show --name-only --format= HEAD | sort | tr '\n' ' ')" \
    "$(printf '%s\n' "$BUG" "$IC1" | sort | tr '\n' ' ')"
# Kills nothing alone (see header): the foreign-index guard refuses the over-inclusion first.
git cat-file -e HEAD:b.txt 2>/dev/null && no "F1 b.txt is not in HEAD" || ok
committed_ic1=$(git show "HEAD:$IC1" 2>/dev/null)
has "F1 HEAD's IC-1 carries A's Members line" "$committed_ic1" '+1: `new-bug`'
# Kills nothing alone (see header): unreviewed-content refuses a pathspec commit first.
hasnt "F1 HEAD's IC-1 lacks B's unstaged line" "$committed_ic1" "B is still writing"
eq "F1 the shared index still stages only B's path" "$(git diff --cached --name-only)" "b.txt"
has "F1 B's unstaged hunk is still in the working tree" "$(cat "$IC1")" "B is still writing"
has "F1 the helper names the staged path it left out" "$out" "b.txt"
has "F1 ...and whose it is" "$out" "$B"

# ------------------------------------------------------------ F2: the shared index is not stale
out=$(as "$B" git commit -qm b 2>&1); rc=$?
eq "F2 B's bare commit afterwards is accepted" "$rc" "0"
[ "$rc" -eq 0 ] || printf '  output: %s\n' "$out"
eq "F2 B's commit carries only b.txt" "$(git show --name-only --format= HEAD)" "b.txt"
has "F2 B's commit did not revert A's IC-1" "$(git show "HEAD:$IC1")" '+1: `new-bug`'

# ------------------------------------------------------------ R4: the ledger no longer couples
# A bug file that carries its own Class fit commits ALONE, with no IC-1 edit. This is the case that
# says the ledger half of the old empty intersection is gone; it fails if CHECK 3 asks for a
# `**Members:**` change again. B's staged path is there so a bare commit would still be refused.
cd "$(new_repo)" || exit 1
printf -- '---\nkind: bug\nstatus: open\ntags:\n- cluster/demo-a\n---\n\n# BUG: new\n\n## Class fit\n%s\n' "$FIT" > "$BUG"
as "$A" git add -- "$BUG"
echo theirs > b.txt
as "$B" git add -- b.txt
out=$(as "$A" git commit -qm r4 -- "$BUG" 2>&1); rc=$?
eq "R4 the bug file alone is accepted" "$rc" "0"
[ "$rc" -eq 0 ] || printf '  output: %s\n' "$out"
eq "R4 the commit carries only the bug file" "$(git show --name-only --format= HEAD)" "$BUG"
eq "R4 B's staged path is still staged" "$(git diff --cached --name-only)" "b.txt"

# ------------------------------------------------------------ F3: nothing staged is mine
cd "$(new_repo)" || exit 1
echo theirs > b.txt
as "$B" git add -- b.txt
h0=$(head_of)
out=$(as "$A" bash scripts/commit-mine.sh -m x 2>&1); rc=$?
eq "F3 nothing mine -> exit 1" "$rc" "1"
eq "F3 nothing mine -> HEAD unchanged" "$(head_of)" "$h0"
has "F3 says why" "$out" "nothing staged is yours"

# ------------------------------------------------------------ F5: no session id
out=$(env -u CLAUDE_CODE_SESSION_ID bash scripts/commit-mine.sh -m x 2>&1); rc=$?
eq "F5 no session id -> exit 2" "$rc" "2"
out=$(env -u CLAUDE_CODE_SESSION_ID -u CODEX_SESSION_ID -u CODEX_THREAD_ID -u CODESCOUT_CONTEXT_FILE bash scripts/commit-mine.sh -m x 2>&1); rc=$?
eq "F5 no identity at all -> exit 2" "$rc" "2"
has "F5 message names CLAUDE_CODE_SESSION_ID" "$out" "CLAUDE_CODE_SESSION_ID"
has "F5 message names CODEX_SESSION_ID" "$out" "CODEX_SESSION_ID"
has "F5 message says to run inside a session" "$out" "run this from inside a Claude Code, Codex"
has "F5 message names an agy session" "$out" "or agy (Antigravity CLI) session"
has "F5 message names the agy variable" "$out" "ANTIGRAVITY_CONVERSATION_ID"
hasnt "F5 message does not invite setting an identity by hand" "$out" "Set CLAUDE_CODE_SESSION_ID"
hasnt "F5 message does not send the caller to plain git commit" "$out" "plain \`git commit\`"

# ------------------------------------------------------------ F5c: Codex-only caller
cd "$(new_repo)" || exit 1
CX=cx-own-1; CP=peer-claude-1
echo mine > own.txt
asx "$CX" git add -- own.txt
echo theirs > peer.txt
as "$CP" git add -- peer.txt
out=$(asx "$CX" bash scripts/commit-mine.sh -m codex 2>&1); rc=$?
eq "F5c codex_only_commits_own_and_leaves_peer exits 0" "$rc" "0"
[ "$rc" -eq 0 ] || printf '  output: %s\n' "$out"
eq "F5c the commit carries only own.txt" "$(git show --name-only --format= HEAD)" "own.txt"
eq "F5c the peer's path is still staged" "$(git diff --cached --name-only)" "peer.txt"

# ------------------------------------------------------------ F5d: conflicting identity
echo more > own2.txt
asx "$CX" git add -- own2.txt
h0=$(head_of)
# own2.txt is staged by CX, and the Codex half of the conflict names CX too: a resolver that silently
# preferred Codex would resolve to the stager, commit own2.txt, and fail the two assertions below.
out=$(env CLAUDE_CODE_SESSION_ID=claude-one CODEX_SESSION_ID="$CX" bash scripts/commit-mine.sh -m x 2>&1); rc=$?
eq "F5d conflicting_identity_exits_2_with_reason" "$rc" "2"
has "F5d reason is the resolver's own" "$out" "conflicting context"
eq "F5d nothing is committed" "$(head_of)" "$h0"
out=$(env -u CODEX_SESSION_ID CLAUDE_CODE_SESSION_ID='bad id!' bash scripts/commit-mine.sh -m x 2>&1); rc=$?
eq "F5d invalid id -> exit 2" "$rc" "2"
has "F5d invalid reason shown" "$out" "invalid session id"
has "F5d invalid reason names the id" "$out" "bad id!"
eq "F5d invalid Claude id commits nothing" "$(head_of)" "$h0"
out=$(env -u CLAUDE_CODE_SESSION_ID CODEX_SESSION_ID='a/b' bash scripts/commit-mine.sh -m x 2>&1); rc=$?
eq "F5d invalid Codex id -> exit 2" "$rc" "2"
has "F5d invalid Codex reason shown" "$out" "invalid session id a/b"
eq "F5d invalid Codex id commits nothing" "$(head_of)" "$h0"

# ------------------------------------------------------------ F5e: the identity helper is missing
# A user-run script refuses clearly instead of falling back to "no identity".
mkdir -p "$WORK/nohelper"
cp scripts/commit-mine.sh "$WORK/nohelper/commit-mine.sh"
out=$(as "$A" bash "$WORK/nohelper/commit-mine.sh" -m x 2>&1); rc=$?
eq "F5e missing helper -> exit 2" "$rc" "2"
has "F5e missing helper says it cannot load it" "$out" "cannot load scripts/publish-identity.sh"
eq "F5e missing helper commits nothing" "$(head_of)" "$h0"

# ------------------------------------------------------------ F7: a pathspec defeats the helper
echo mine > a.txt
as "$A" git add -- a.txt
h0=$(head_of)
out=$(as "$A" bash scripts/commit-mine.sh -m x -- a.txt 2>&1); rc=$?
eq "F7 a pathspec argument is refused -> exit 2" "$rc" "2"
eq "F7 ...and nothing is committed" "$(head_of)" "$h0"
out=$(as "$A" bash scripts/commit-mine.sh -a -m x 2>&1); rc=$?
eq "F7 -a is refused -> exit 2" "$rc" "2"

# ------------------------------------------------------------ F9: mid-sequencer
# Re-read HEAD: F9 must not inherit F7's state, or an F7 break reads as an F9 one.
h0=$(head_of)
git rev-parse HEAD > .git/CHERRY_PICK_HEAD
out=$(as "$A" bash scripts/commit-mine.sh -m x 2>&1); rc=$?
eq "F9 a cherry-pick in progress -> exit 3" "$rc" "3"
eq "F9 ...and nothing is committed" "$(head_of)" "$h0"
rm -f .git/CHERRY_PICK_HEAD

# ------------------------------------------------------------ F6: a rename split across owners
cd "$(new_repo)" || exit 1
as "$B" git rm -q --cached old.txt
cp old.txt new.txt
as "$A" git add -- new.txt
h0=$(head_of)
out=$(as "$A" bash scripts/commit-mine.sh -m x 2>&1); rc=$?
eq "F6 a rename whose halves have different owners -> exit 1" "$rc" "1"
eq "F6 ...and nothing is committed (no half-rename becomes a copy)" "$(head_of)" "$h0"
has "F6 names the half it cannot take" "$out" "old.txt"

# ------------------------------------------------------------ F8: no stage log
cd "$(new_repo)" || exit 1
[ -e .git/session-stage-log ] && no "F8 fixture: the log must be absent" || ok
out=$(as "$A" bash scripts/commit-mine.sh -m x 2>&1); rc=$?
eq "F8 no stage log -> exit 3, never 'everything is mine'" "$rc" "3"

# ------------------------------------------------------------ F10: `-` is not a peer
# A hunk staged through a command the recorder does not treat as staging is stamped `-`, which
# is not anyone's: fe8affc7 measured this as the ordinary way to stage a hunk of a file a peer
# is also editing. The helper used to print it as "not yours (staged by -)" and close with
# "left 1 staged for their owners", both false for a path that may be the caller's own and is
# coupled to what it just committed.
cd "$(new_repo)" || exit 1
echo mine > a.txt
as "$A" git add -- a.txt
printf 'snapshot\n' > "$WORK/snap"
blob=$(git hash-object -w "$WORK/snap")
as "$A" git update-index --cacheinfo "100644,$blob,old.txt"
# The fixture must actually produce a `-` row, or every assertion below is about a path the
# recorder attributed after all (and would pass on the old script).
awk -F'\t' '$1 == "-" && $3 == "old.txt" { f = 1 } END { exit !f }' .git/session-stage-log \
    && ok || no "F10 fixture: old.txt must be recorded as \`-\`"
h0=$(head_of)
out=$(as "$A" bash scripts/commit-mine.sh -m x 2>&1); rc=$?
eq "F10 an unattributed leftover does not fail the commit" "$rc" "0"
eq "F10 commits exactly A's whole file" "$(git show --name-only --format= HEAD)" "a.txt"
has "F10 names the path it left" "$out" "old.txt"
has "F10 names it as unattributed, not as a peer's" "$out" "UNATTRIBUTED"
hasnt "F10 does not call it a peer's" "$out" "staged by -"
hasnt "F10 does not say its owner will take it" "$out" "for their owners"
has "F10 the closing line, the one a caller reads, carries it too" \
    "$(printf '%s\n' "$out" | tail -n 1)" "unattributed"
has "F10 names where a hunk of yours is made attributable" "$out" "shared-checkout-commit-sequence.md"

# ------------------------------------------------------------ F11: named and unattributed, apart
# One run holding both kinds: the closing line must count each under its own name, so a
# mutation that lumps them reads as a lost count, not as a reworded one.
cd "$(new_repo)" || exit 1
echo mine > a.txt
as "$A" git add -- a.txt
echo theirs > b.txt
as "$B" git add -- b.txt
printf 'snapshot\n' > "$WORK/snap"
blob=$(git hash-object -w "$WORK/snap")
as "$A" git update-index --cacheinfo "100644,$blob,old.txt"
out=$(as "$A" bash scripts/commit-mine.sh -m x 2>&1); rc=$?
eq "F11 exit 0" "$rc" "0"
has "F11 the named peer is still named, with its id" "$out" "b.txt    (staged by $B)"
has "F11 the unattributed path is listed apart" "$out" "UNATTRIBUTED"
closing=$(printf '%s\n' "$out" | tail -n 1)
has "F11 closing line counts the named path for its owner" "$closing" "left 1 staged for their owners"
has "F11 ...and the unattributed one separately" "$closing" "1 unattributed"

# ------------------------------------------------------------ F12: nothing left behind
# The ordinary closing line is unchanged by F10's rewording: a caller who left nothing behind
# still reads the same sentence, with no `unattributed` tail bolted on.
cd "$(new_repo)" || exit 1
echo mine > a.txt
as "$A" git add -- a.txt
out=$(as "$A" bash scripts/commit-mine.sh -m x 2>&1); rc=$?
eq "F12 exit 0" "$rc" "0"
eq "F12 the closing line is the unchanged ordinary one" \
    "$(printf '%s\n' "$out" | tail -n 1)" \
    "commit-mine: committed 1 path(s) of yours; left 0 staged for their owners."

# ------------------------------------------------------------ F13: the FIRST refusal names the recipe
# 53ed87262cfbdcbf: a hunk staged with `git update-index --cacheinfo` is stamped `-`, and the
# bare-commit refusal (the first one a session meets) said only "(unrecorded)" and pointed at
# commit-mine, which refuses in turn. The route to the page that holds the working recipe cost
# two refusals and a wrong repair (a re-add of identical content, which the page says does not
# claim the row). The refusal a session meets FIRST must name the section, and must not offer
# the re-add as the repair for this cause.
cd "$(new_repo)" || exit 1
printf 'snapshot\n' > "$WORK/snap13"
blob=$(git hash-object -w "$WORK/snap13")
as "$A" git update-index --cacheinfo "100644,$blob,old.txt"
awk -F'\t' '$1 == "-" && $3 == "old.txt" { f = 1 } END { exit !f }' .git/session-stage-log \
    && ok || no "F13 fixture: old.txt must be recorded as \`-\`"
h0=$(head_of)
out=$(as "$A" git commit -qm f13 2>&1); rc=$?
[ "$rc" -ne 0 ] && ok || no "F13 the bare commit is refused"
eq "F13 refusal leaves HEAD alone" "$(head_of)" "$h0"
has "F13 the first refusal names update-index / add -p as an unattributed route" "$out" "update-index"
has "F13 the first refusal names the page's section" "$out" "A hunk the recorder can attribute"
has "F13 the first refusal says the scratch-work-tree add is the repair" "$out" "scratch work tree"

# F14: commit-msg moves HEAD after git commit has read it. Git itself refuses the stale update.
for race in intact restaged overlap; do
    cd "$(new_repo)" || exit 1
    echo mine > a.txt
    as "$A" git add -- a.txt
    before=$(head_of)
    original=$(git rev-parse :a.txt)
    cat > .git/hooks/commit-msg <<'HOOK'
#!/usr/bin/env bash
set -e
before=$(git rev-parse HEAD)
tree=$(git rev-parse HEAD^{tree})
case "$COMMIT_MINE_RACE" in
    restaged)
        printf 'new staged bytes\n' > a.txt
        env -u GIT_INDEX_FILE git add -- a.txt
        ;;
    overlap)
        tree=$(git write-tree)
        ;;
esac
peer=$(git commit-tree "$tree" -p "$before" -m 'peer moved HEAD')
git update-ref HEAD "$peer" "$before"
HOOK
    chmod +x .git/hooks/commit-msg
    out=$(as "$A" env COMMIT_MINE_RACE="$race" bash scripts/commit-mine.sh -m mine 2>&1); rc=$?
    eq "F14 $race: git commit reports a fatal failure" "$rc" "128"
    has "F14 $race: the Git ref-update refusal is visible" "$out" "cannot lock ref"
    eq "F14 $race: the peer commit remains at HEAD" "$(git log -1 --format=%s)" "peer moved HEAD"
    eq "F14 $race: the peer moved from the original HEAD" "$(git rev-parse HEAD^)" "$before"
    case "$race" in
        intact)
            eq "F14 intact: the staged blob survived" "$(git rev-parse :a.txt)" "$original"
            has "F14 intact: the helper explains how to retry" "$out" 'rerun the same `commit-mine.sh` command'
            rm -f .git/hooks/commit-msg
            out=$(as "$A" bash scripts/commit-mine.sh -m mine 2>&1); rc=$?
            eq "F14 intact: retry commits the staged file" "$rc" "0"
            eq "F14 intact: retry commits the original staged blob" "$(git rev-parse HEAD:a.txt)" "$original"
            ;;
        restaged)
            eq "F14 restaged: the shared index now has different bytes" "$(git show :a.txt)" "new staged bytes"
            hasnt "F14 restaged: the helper does not advise a retry" "$out" "rerun the same"
            ;;
        overlap)
            eq "F14 overlap: the peer changed a path the caller meant to commit" "$(git rev-parse HEAD:a.txt)" "$original"
            hasnt "F14 overlap: the helper does not advise a retry" "$out" "rerun the same"
            ;;
    esac
done

# F15: a directory add records `-`, and the leftover block says how to stage by name.
# `git add <dir>` (and `.`, `-A`, `git rm --cached -r`) names no file, so the recorder stamps `-`.
# The refusal said only `git add -p` / `update-index`; a session that staged a folder read no cause.
cd "$(new_repo)" || exit 1
echo mine > a.txt
as "$A" git add -- a.txt
mkdir sub
echo folder > sub/x.txt
as "$A" git add sub
awk -F'\t' '$1 == "-" && $3 == "sub/x.txt" { f = 1 } END { exit !f }' .git/session-stage-log \
    && ok || no "F15 fixture: sub/x.txt must be recorded as \`-\`"
out=$(as "$A" bash scripts/commit-mine.sh -m x 2>&1); rc=$?
eq "F15 exit 0" "$rc" "0"
has "F15 names the path it left" "$out" "sub/x.txt"
has "F15 names the directory form as a cause" "$out" "git rm --cached -r"
has "F15 says to stage by exact file name" "$out" "exact file name"
has "F15 names the unstage command" "$out" "git reset -q -- <file>"

echo
echo "passed=$PASS failed=$FAIL"
[ "$FAIL" -eq 0 ]
