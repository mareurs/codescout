#!/usr/bin/env bash
# Suite for scripts/rb.sh — the guard that stops `cargo rb` compiling a tree behind
# origin. Incident it exists for: embedder-stack-ops-session-log:F-6.
#
# THE POSITIVE CONTROL IS THE POINT OF THIS FILE, not a courtesy row. A guard exercised
# only on its refusals is indistinguishable from one that refuses everything, and
# "refuses everything" is the failure mode a build wrapper can actually ship — every
# refusal row would stay green while `cargo rb` became unusable for every session on the
# checkout. So every REFUSE row below is paired with an ALLOW row reached through the
# same code path, and the allow rows assert the build command RAN.
#
# Reaching the allow path needs a seam: rb.sh runs `cargo rb`, a multi-minute release
# build. `CODESCOUT_RB_BUILD_CMD` substitutes a marker script; nothing else in the repo sets
# it. After a successful build rb.sh also prints the per-session fleet report from
# `scripts/stale-servers.sh --sessions`, which reads this machine's live /proc, so
# `CODESCOUT_RB_FLEET_CMD` substitutes a SILENT marker for the same reason. Without it no
# allow row here could be hermetic, and the "completely silent" row below would fail on
# every workstation. The release step writes to this user's state folder and signals a live
# process, so `CODESCOUT_RB_RELEASE_CMD` substitutes a marker too, and `HOME` is a temp
# folder: no row reaches the installed codescout or the real state folder.

set -u

unset CODESCOUT_GATE_TURN   # this suite may run inside a gate that holds the turn
PASS=0; FAIL=0
ok()   { echo "  PASS  $1"; PASS=$((PASS + 1)); }
no()   { echo "  FAIL  $1"; echo "        $2"; FAIL=$((FAIL + 1)); }
eq()   { [ "$2" = "$3" ] && ok "$1" || no "$1" "expected $3, got $2"; }
has()  { printf '%s' "$2" | grep -qF -- "$3" && ok "$1" || no "$1" "expected to find: $3"; }
hasnt(){ printf '%s' "$2" | grep -qF -- "$3" && no "$1" "should NOT contain: $3" || ok "$1"; }

GUARD="$(cd "$(dirname "$0")/.." && pwd)/scripts/rb.sh"
[ -x "$GUARD" ] || [ -f "$GUARD" ] || { echo "no scripts/rb.sh at $GUARD"; exit 2; }

WORK="$(mktemp -d "${TMPDIR:-/tmp}/rb-guard-XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/home"
export HOME="$WORK/home"
# The first changes which file the build writes, the others whether a session takes it.
unset CARGO_TARGET_DIR CLAUDE_CODE_SESSION_ID ANTIGRAVITY_AGENT CODEX_THREAD_ID CODEX_SESSION_ID

# The marker: records that the build path was reached, and its argv. Its EXISTENCE is
# what the allow rows assert -- "no refusal printed" is monotone under the script dying
# early, so absence of a complaint proves nothing on its own.
BUILDMARK="$WORK/built"
# The pool log rb.sh reads for "the last green gate". Always a fixture path: the default is this machine's own log.
POOLLOG="$WORK/pool.log"
cat > "$WORK/fakebuild" <<EOF
#!/usr/bin/env bash
echo "ARGS:\$*" >> "$BUILDMARK"
exit 0
EOF
chmod +x "$WORK/fakebuild"

# The fleet marker: records that the post-build report ran. Silent on purpose (see above).
FLEETMARK="$WORK/fleet"
printf '#!/usr/bin/env bash\necho ran >> "%s"\nexit 0\n' "$FLEETMARK" > "$WORK/fakefleet"
chmod +x "$WORK/fakefleet"
printf '#!/usr/bin/env bash\nexit 7\n' > "$WORK/failbuild"
chmod +x "$WORK/failbuild"
printf '#!/usr/bin/env bash\necho ran >> "%s"\nexit 5\n' "$FLEETMARK" > "$WORK/failfleet"
chmod +x "$WORK/failfleet"
# The release marker: its argument per call. `RELEASE_FAILS=mark|take` makes that call fail with two lines.
RELEASEMARK="$WORK/release"
cat > "$WORK/fakerelease" <<EOF
#!/usr/bin/env bash
echo "\$1" >> "$RELEASEMARK"
if [ "\${RELEASE_FAILS:-}" = "\$1" ]; then printf 'Error: %s went wrong\\nsecond line\\n' "\$1" >&2; exit 1; fi
echo "did \$1"
EOF
chmod +x "$WORK/fakerelease"
export CODESCOUT_RB_RELEASE_CMD="$WORK/fakerelease"

# origin is a real bare repo; a clone gives a genuine upstream, so `@{upstream}` and
# `git fetch` exercise the real plumbing rather than a stub of it.
new_pair() {
    rm -rf "$WORK/origin" "$WORK/clone"; : > "$BUILDMARK"; : > "$FLEETMARK"; rm -f "$POOLLOG"
    git init -q --bare -b main "$WORK/origin"
    git init -q -b main "$WORK/seed"
    git -C "$WORK/seed" config user.email t@example.invalid
    git -C "$WORK/seed" config user.name Test
    git -C "$WORK/seed" config core.hooksPath /dev/null
    echo base > "$WORK/seed/f"; git -C "$WORK/seed" add f
    git -C "$WORK/seed" commit -qm base
    git -C "$WORK/seed" remote add origin "$WORK/origin"
    git -C "$WORK/seed" push -q origin main
    git clone -q "$WORK/origin" "$WORK/clone"
    git -C "$WORK/clone" config user.email t@example.invalid
    git -C "$WORK/clone" config user.name Test
    git -C "$WORK/clone" config core.hooksPath /dev/null
    rm -rf "$WORK/seed"
}

# Advance origin by N commits WITHOUT touching the clone, so the clone is behind and its
# remote-tracking ref is stale -- the state F-6 was built in.
advance_origin() {
    local n="$1" tmp="$WORK/adv"
    rm -rf "$tmp"; git clone -q "$WORK/origin" "$tmp"
    git -C "$tmp" config user.email t@example.invalid
    git -C "$tmp" config user.name Test
    for i in $(seq 1 "$n"); do
        echo "c$i" >> "$tmp/f"; git -C "$tmp" add f
        git -C "$tmp" commit -qm "origin commit $i"
    done
    git -C "$tmp" push -q origin main
    rm -rf "$tmp"
}

run() {   # run <dir> [env assignments...]
    local dir="$1"; shift
    OUT="$( cd "$dir" && env CODESCOUT_RB_BUILD_CMD="$WORK/fakebuild" CODESCOUT_RB_FLEET_CMD="$WORK/fakefleet" CODESCOUT_GATE_POOL_LOG="$POOLLOG" CODESCOUT_GATE_ONE_BUILD=0 "$@" bash "$GUARD" 2>&1 )"
    EC=$?
}

built() { [ -s "$BUILDMARK" ] && echo yes || echo no; }
# green_at <commit>: one result line of a full green gate run on a clean tree, written by the gate's own log writer.
green_at() {
    CODESCOUT_GATE_POOL_LOG="$POOLLOG" python3 -I "$(dirname "$GUARD")/gate_pool_log.py" event result who=gate.sh pid=1 \
        checkout=/x kind=main head="$1" dirty_tracked=0 check_only=0 exit_python=0 exit_fmt=0 exit_clippy=0 \
        exit_lean=0 exit_default=0 seconds_total=1
}
fleet() { [ -s "$FLEETMARK" ] && echo yes || echo no; }

echo
echo "== level with origin: BUILDS (positive control) =="
new_pair
run "$WORK/clone"
eq  "allowed"                          "$EC" 0
eq  "the build command actually ran"   "$(built)" yes
hasnt "and says nothing about being behind" "$OUT" "REFUSING"

echo
echo "== behind origin: REFUSES, and does not build =="
new_pair
advance_origin 3
run "$WORK/clone"
eq  "refused"                          "$EC" 1
eq  "the build command did NOT run"    "$(built)" no
eq  "and no fleet report ran"          "$(fleet)" no
has "names the count"                  "$OUT" "3 commit(s) behind"
has "names the incident"               "$OUT" "F-6"
# The remedy must reach a party who can act AND say what they can do -- CLAUDE.md
# § Testing Discipline, the guard-remedy ceiling. Both halves, by shape not wording.
has "remedy names the pull"            "$OUT" "git pull --rebase"
has "remedy names the shared-tree cost" "$OUT" "EVERY session"
has "remedy names the deliberate escape" "$OUT" "CODESCOUT_RB_ACK=behind"
# Naming what origin holds is what makes the refusal actionable rather than a verdict.
has "lists what origin has and you do not" "$OUT" "origin commit"

echo
echo "== behind origin + ack: BUILDS, and says it is deliberate =="
# The ALLOW twin of the row above, through the same branch. Without it, a guard that
# ignored the ack entirely would leave every assertion above green.
new_pair
advance_origin 2
run "$WORK/clone" CODESCOUT_RB_ACK=behind
eq  "allowed with ack"                 "$EC" 0
eq  "the build command ran"            "$(built)" yes
has "and records the decision"         "$OUT" "deliberately"
has "naming the distance"              "$OUT" "2 commit(s) behind origin"

echo
echo "== the STALE-REF trap: a fetch it cannot perform is not a pass =="
# This is the defect the guard would otherwise reproduce one layer up. `git rev-list
# --count HEAD..@{upstream}` reads a LOCAL ref; with origin unreachable and no fetch, it
# returns 0 for a checkout that is arbitrarily far behind. A zero there means NOT LOOKED
# AT, and must not read as NOT BEHIND.
new_pair
advance_origin 4
# Point origin at a path that does not exist: fetch fails, the stale ref still says 0.
git -C "$WORK/clone" remote set-url origin "$WORK/origin-gone"
STALE="$(git -C "$WORK/clone" rev-list --count HEAD..@{upstream} 2>/dev/null || echo ERR)"
eq  "fixture: the stale ref really does report 0" "$STALE" 0
run "$WORK/clone"
eq  "refused rather than trusting it"  "$EC" 2
eq  "the build command did NOT run"    "$(built)" no
has "names the fetch as the failure"   "$OUT" "fetch of origin"
has "says why a zero would be wrong"   "$OUT" "NOT LOOKED AT"

echo
echo "== fetch failure + ack: BUILDS, flagged as unverified =="
new_pair
git -C "$WORK/clone" remote set-url origin "$WORK/origin-gone"
run "$WORK/clone" CODESCOUT_RB_ACK=behind
eq  "allowed with ack"                 "$EC" 0
eq  "the build command ran"            "$(built)" yes
has "flagged as unverified"            "$OUT" "unverified tree"

echo
echo "== no upstream: BUILDS, but says the question has no answer =="
# Not a refusal: a detached HEAD or an untracked branch is legitimate. Asserted because
# an unremarked pass is byte-identical to a check that ran and succeeded.
new_pair
git -C "$WORK/clone" checkout -q --detach
run "$WORK/clone"
eq  "allowed"                          "$EC" 0
eq  "the build command ran"            "$(built)" yes
has "says the question has no answer"  "$OUT" "has no answer here"
hasnt "and does not call it a refusal" "$OUT" "REFUSING"

echo
echo "== not a git checkout at all: BUILDS, with nothing to say of origin =="
new_pair
mkdir -p "$WORK/plain"
run "$WORK/plain"
eq  "allowed"                          "$EC" 0
eq  "the build command ran"            "$(built)" yes
# This build leaves no file, so the release step says that nothing was marked, and no more.
eq  "one line only, about the mark"    "$(printf '%s\n' "$OUT" | grep . | grep -v 'rb.sh: not marked: no build at ')" ""
eq  "and that line is there"           "$(printf '%s\n' "$OUT" | grep -c 'rb.sh: not marked: no build at ')" 1

echo
echo "== arguments reach the build command =="
new_pair
OUT="$( cd "$WORK/clone" && env CODESCOUT_RB_BUILD_CMD="$WORK/fakebuild" CODESCOUT_RB_FLEET_CMD="$WORK/fakefleet" bash "$GUARD" --locked 2>&1 )"
has "argv forwarded"                   "$(cat "$BUILDMARK")" "ARGS:--locked"

echo
echo "== after a successful build, the fleet is reported =="
# docs/boxes/quality/bugs/2026-12-01-a-rebuild-reaches-the-rebuilding-session-only-every-other.md:
# every other session keeps the replaced binary until its operator types /mcp, and nothing
# told the builder who that was. rb.sh is the one place that knows a rebuild just happened.
new_pair
run "$WORK/clone"
eq  "the build ran"                    "$(built)" yes
eq  "and then the fleet report ran"    "$(fleet)" yes

echo
echo "== a failed build reports no fleet, and keeps its own exit code =="
# A failed build replaced nothing, so a report would describe a rebuild that did not
# happen. The code matters more: rb.sh no longer `exec`s the build, so passing its status
# through is now rb.sh's job, and a 0 here would be a failed build reading as a success.
new_pair
run "$WORK/clone" CODESCOUT_RB_BUILD_CMD="$WORK/failbuild"
eq  "the build's own exit code survives" "$EC" 7
eq  "and no fleet report ran"          "$(fleet)" no

echo
echo "== a failing fleet report never changes the build's exit status =="
new_pair
run "$WORK/clone" CODESCOUT_RB_FLEET_CMD="$WORK/failfleet"
eq  "still exits 0"                    "$EC" 0
eq  "the report did run"               "$(fleet)" yes

echo
echo "== the default fleet command is the real per-session report =="
# An empty override falls back to scripts/stale-servers.sh --sessions. This reads the live
# /proc, so it asserts only what holds on ANY machine: one FLEET line, whichever branch.
# It prints either "N session(s) ..." or "no Claude Code session ...".
new_pair
run "$WORK/clone" CODESCOUT_RB_FLEET_CMD=
eq  "allowed"                          "$EC" 0
has "the real report printed its FLEET line" "$OUT" "FLEET:"

echo
echo "== the sibling claude-plugins checkout is checked against the built binary, and cannot fail the build =="
new_pair
mkdir -p "$WORK/claude-plugins/scripts" "$WORK/clone/target/release"
printf 'import sys\nprint("FINDINGS for", *sys.argv[1:])\nsys.exit(1)\n' > "$WORK/claude-plugins/scripts/check-codescout-surface.py"
run "$WORK/clone"
eq  "no binary: still exits 0"         "$EC" 0
has "no binary: says it did not check" "$OUT" "NOT CHECKED"
printf '#!/bin/sh\n' > "$WORK/clone/target/release/codescout"; chmod +x "$WORK/clone/target/release/codescout"
run "$WORK/clone"
eq  "findings: still exits 0"          "$EC" 0
has "findings: printed, for the built binary" "$OUT" "FINDINGS for --bin $WORK/clone/target/release/codescout"
run "$WORK/clone" CODESCOUT_RB_BUILD_CMD="$WORK/failbuild"
hasnt "a failed build checks nothing"  "$OUT" "FINDINGS"
rm -rf "$WORK/claude-plugins"

echo
echo "== uncommitted Rust or manifests in the tree: BUILDS, and says so =="
# docs/boxes/runtime/residuals/2026-11-19-door-rows-exist-only-in-builds-that-contain-the-door-and-the.md:
# `cargo rb` builds the WORKING TREE of the shared checkout, so a peer's uncommitted edit ships in the
# binary every session loads. Being level with origin says nothing about that. A warning, not a refusal:
# on a shared checkout the tree is rarely clean, and a refusal would make rebuilding impossible. The
# ALLOW rows come first so a script that warned about everything would fail them.
new_pair
mkdir -p "$WORK/clone/src"; echo 'fn a() {}' > "$WORK/clone/src/lib.rs"
git -C "$WORK/clone" add src/lib.rs; git -C "$WORK/clone" commit -qm src
run "$WORK/clone"
eq  "clean tree: allowed"              "$EC" 0
hasnt "clean tree: no warning"         "$OUT" "uncommitted"
echo 'fn b() {}' >> "$WORK/clone/src/lib.rs"
run "$WORK/clone"
eq  "modified Rust: still allowed"     "$EC" 0
eq  "modified Rust: the build ran"     "$(built)" yes
has "modified Rust: says uncommitted"  "$OUT" "uncommitted"
has "modified Rust: names the file"    "$OUT" "src/lib.rs"
has "modified Rust: names the cost"    "$OUT" "EVERY session"
has "modified Rust: names the remedy"  "$OUT" "clean worktree"
hasnt "modified Rust: it is not a refusal" "$OUT" "REFUSING"
echo x > "$WORK/clone/src/new.rs"
run "$WORK/clone"
has "an untracked Rust file is named too" "$OUT" "src/new.rs"
git -C "$WORK/clone" checkout -q src/lib.rs; rm "$WORK/clone/src/new.rs"
echo '[package]' > "$WORK/clone/Cargo.toml"
run "$WORK/clone"
has "a manifest counts"                "$OUT" "Cargo.toml"
rm "$WORK/clone/Cargo.toml"
mkdir -p "$WORK/clone/crates/x"; echo 'fn z() {}' > "$WORK/clone/crates/x/lib.rs"
run "$WORK/clone"
has "a crate source counts"            "$OUT" "crates/x/lib.rs"
rm -r "$WORK/clone/crates"
echo lock > "$WORK/clone/Cargo.lock"
run "$WORK/clone"
has "the lockfile counts"              "$OUT" "Cargo.lock"
rm "$WORK/clone/Cargo.lock"
echo d >> "$WORK/clone/f"
run "$WORK/clone"
eq  "a dirty file outside the watched paths: allowed" "$EC" 0
hasnt "and it is not warned about"     "$OUT" "uncommitted"
git -C "$WORK/clone" checkout -q f
echo 'fn c() {}' >> "$WORK/clone/src/lib.rs"
run "$WORK/clone" CODESCOUT_RB_BUILD_CMD="$WORK/failbuild"
eq  "the warning does not hide the build's exit code" "$EC" 7
git -C "$WORK/clone" checkout -q src/lib.rs

echo
echo "== Rust changed since the last green gate: BUILDS, and says so =="
# docs/RELEASE.md § The gate runs once per release. The record is the pool log's last green result line. A
# warning, not a refusal: a refusal would block a rebuild on a machine that cannot run the gate. The ALLOW
# rows come first so a script that warned about everything would fail them.
new_pair
mkdir -p "$WORK/clone/src"; echo 'fn a() {}' > "$WORK/clone/src/lib.rs"
git -C "$WORK/clone" add src/lib.rs; git -C "$WORK/clone" commit -qm src
run "$WORK/clone"
eq  "no green gate on record: allowed"      "$EC" 0
eq  "no green gate on record: the build ran" "$(built)" yes
has "no green gate on record: says so"     "$OUT" "no green gate run is on record"
green_at "$(git -C "$WORK/clone" rev-parse HEAD)"
run "$WORK/clone"
hasnt "Rust level with the green run: no ungated warning" "$OUT" "WARNING — Rust changed"
hasnt "Rust level with the green run: not 'no record' either" "$OUT" "no green gate run"
echo d >> "$WORK/clone/f"; git -C "$WORK/clone" commit -qam "not rust"
run "$WORK/clone"
hasnt "a commit outside the Rust paths: no warning" "$OUT" "WARNING — Rust changed"
echo 'fn b() {}' >> "$WORK/clone/src/lib.rs"; git -C "$WORK/clone" commit -qam "rust"
run "$WORK/clone"
eq  "a Rust commit after the green run: still allowed" "$EC" 0
eq  "a Rust commit after the green run: the build ran" "$(built)" yes
has "a Rust commit after the green run: says so"      "$OUT" "Rust changed since the last green gate"
has "a Rust commit after the green run: names the file" "$OUT" "src/lib.rs"
has "a Rust commit after the green run: counts it"    "$OUT" "1 file(s)"
has "a Rust commit after the green run: names the remedy" "$OUT" "./scripts/gate.sh"
green_at "$(git -C "$WORK/clone" rev-parse HEAD)"
run "$WORK/clone"
hasnt "a new green run on the new tip: silent again" "$OUT" "WARNING — Rust changed"
green_at 0000000000000000000000000000000000000000
run "$WORK/clone"
has "a green run on a commit this repository lacks: says so" "$OUT" "does not have"
run "$WORK/clone" CODESCOUT_RB_BUILD_CMD="$WORK/failbuild"
eq  "the warning does not hide the build's exit code (ungated)" "$EC" 7

echo
echo "== a build of the installed file is marked, and this session takes it =="
# docs/superpowers/specs/2026-12-25-server-swaps-itself-design.md: the launcher of a session swaps its
# server to the build that the release marker names. The built file is this checkout's
# target/release/codescout; the installed one is what ~/.cargo/bin/codescout resolves to.
released() { tr '\n' ' ' < "$RELEASEMARK" 2>/dev/null | sed 's/ $//'; }
release_run() { : > "$RELEASEMARK"; : > "$FLEETMARK"; run "$WORK/clone" "$@"; }
new_pair
mkdir -p "$WORK/clone/target/release" "$HOME/.cargo/bin"
printf '#!/bin/sh\n' > "$WORK/clone/target/release/codescout"
chmod +x "$WORK/clone/target/release/codescout"
ln -sfn "$WORK/clone/target/release/codescout" "$HOME/.cargo/bin/codescout"

release_run
eq  "no session id: allowed"                 "$EC" 0
eq  "no session id: marked, nothing taken"   "$(released)" "mark"
has "no session id: the answer of the mark is shown" "$OUT" "rb.sh: did mark"
release_run CLAUDE_CODE_SESSION_ID=s1
eq  "with a session: marked, then taken"     "$(released)" "mark take"
has "with a session: the answer of the take is shown" "$OUT" "rb.sh: did take"
release_run ANTIGRAVITY_AGENT=1
eq  "in Antigravity: marked, then taken"     "$(released)" "mark take"
release_run ANTIGRAVITY_AGENT=0
eq  "ANTIGRAVITY_AGENT=0: marked, nothing taken" "$(released)" "mark"
release_run CODEX_THREAD_ID=t1
eq  "in Codex (CODEX_THREAD_ID): marked, then taken" "$(released)" "mark take"
release_run CODEX_SESSION_ID=c1
eq  "in Codex (CODEX_SESSION_ID): marked, then taken" "$(released)" "mark take"
printf '#!/usr/bin/env bash\necho fleet >> "%s"\n' "$RELEASEMARK" > "$WORK/orderfleet"
chmod +x "$WORK/orderfleet"
release_run CLAUDE_CODE_SESSION_ID=s1 CODESCOUT_RB_FLEET_CMD="$WORK/orderfleet"
eq  "both come before the fleet report"      "$(released)" "mark take fleet"
release_run CLAUDE_CODE_SESSION_ID=s1 CODESCOUT_RB_BUILD_CMD="$WORK/failbuild"
eq  "a failed build: its own exit code"      "$EC" 7
eq  "a failed build: nothing marked"         "$(released)" ""

release_run CLAUDE_CODE_SESSION_ID=s1 RELEASE_FAILS=mark
eq  "a failed mark: the exit code of the build" "$EC" 0
eq  "a failed mark: nothing is taken"        "$(released)" "mark"
eq  "a failed mark: one warning line with both lines of the error" \
    "$(printf '%s\n' "$OUT" | grep -F 'release mark')" \
    "rb.sh: WARNING — release mark failed: mark went wrong second line"
eq  "a failed mark: the fleet is still reported" "$(fleet)" yes
release_run CLAUDE_CODE_SESSION_ID=s1 RELEASE_FAILS=take
eq  "a failed take: the exit code of the build" "$EC" 0
eq  "a failed take: one warning line" "$(printf '%s\n' "$OUT" | grep -F 'release take')" \
    "rb.sh: WARNING — release take failed: take went wrong second line"

echo
echo "== a build that is not the installed file is not marked =="
new_pair
mkdir -p "$WORK/clone/target/release" "$WORK/elsewhere"
printf '#!/bin/sh\n' > "$WORK/clone/target/release/codescout"
printf '#!/bin/sh\n' > "$WORK/elsewhere/codescout"
ln -sfn "$WORK/elsewhere/codescout" "$HOME/.cargo/bin/codescout"
release_run CLAUDE_CODE_SESSION_ID=s1
eq  "allowed"                                "$EC" 0
eq  "nothing marked, nothing taken"          "$(released)" ""
has "names the built file"                   "$OUT" "$WORK/clone/target/release/codescout is not the installed codescout"
has "names the command for after the copy"   "$OUT" "$(dirname "$GUARD")/rb.sh --mark"
# CARGO_TARGET_DIR moves the built file, so that one counts.
ln -sfn "$WORK/clone/target/release/codescout" "$HOME/.cargo/bin/codescout"
mkdir -p "$WORK/td/release"; printf '#!/bin/sh\n' > "$WORK/td/release/codescout"
release_run CARGO_TARGET_DIR="$WORK/td"
eq  "a build in another target folder is not marked" "$(released)" ""
rm "$WORK/clone/target/release/codescout"
release_run
eq  "no built file: nothing marked"          "$(released)" ""
eq  "and one line says so, with the command for after" \
    "$(printf '%s\n' "$OUT" | grep -F 'mark')" \
    "rb.sh: not marked: no build at $WORK/clone/target/release/codescout. When the new build is at $HOME/.cargo/bin/codescout, run: $(dirname "$GUARD")/rb.sh --mark"

echo
echo "== --mark only marks =="
new_pair
: > "$RELEASEMARK"
OUT="$( cd "$WORK/clone" && env CLAUDE_CODE_SESSION_ID=s1 CODESCOUT_RB_BUILD_CMD="$WORK/fakebuild" CODESCOUT_RB_FLEET_CMD="$WORK/fakefleet" bash "$GUARD" --mark 2>&1 )"; EC=$?
eq  "exit 0"                                 "$EC" 0
eq  "marked, nothing taken"                  "$(released)" "mark"
eq  "no build"                               "$(built)" no
eq  "no fleet report"                        "$(fleet)" no
OUT="$( cd "$WORK/clone" && env RELEASE_FAILS=mark CODESCOUT_RB_BUILD_CMD="$WORK/fakebuild" CODESCOUT_RB_FLEET_CMD="$WORK/fakefleet" bash "$GUARD" --mark 2>&1 )"; EC=$?
eq  "a failed mark has no build whose code to keep: exit 1" "$EC" 1
has "and warns"                              "$OUT" "WARNING — release mark failed"

echo
echo "== the server runs from another binary: the installed one marks, and finds itself on the PATH =="
# Inside a session, `codescout` on the PATH is a link to the server's own binary, and `release mark`
# refuses a binary that the PATH does not lead to. No seam here: this is the real command line.
new_pair
mkdir -p "$WORK/clone/target/release" "$WORK/selfbin"
printf '#!/bin/sh\necho "installed: $* path=$(readlink -f "$(command -v codescout)")" >> "%s"\n' "$RELEASEMARK" \
    > "$WORK/clone/target/release/codescout"
printf '#!/bin/sh\necho "other: $*" >> "%s"\n' "$RELEASEMARK" > "$WORK/selfbin/codescout"
chmod +x "$WORK/clone/target/release/codescout" "$WORK/selfbin/codescout"
ln -sfn "$WORK/clone/target/release/codescout" "$HOME/.cargo/bin/codescout"
release_run CODESCOUT_RB_RELEASE_CMD= CLAUDE_CODE_SESSION_ID=s1 PATH="$WORK/selfbin:$PATH"
B="$(readlink -f "$WORK/clone/target/release/codescout")"
eq  "the installed binary marks and takes, with itself on the PATH" "$(cat "$RELEASEMARK")" \
    "$(printf 'installed: release mark path=%s\ninstalled: release take path=%s' "$B" "$B")"
rm -f "$HOME/.cargo/bin/codescout"

echo
echo "one build at a time on this machine (CODESCOUT_GATE_ONE_BUILD)"
new_pair; mkdir -p "$WORK/pool"
TURN=(CODESCOUT_GATE_ONE_BUILD=1 CODESCOUT_GATE_POOL="$WORK/pool" CODESCOUT_GATE_POOL_WAIT_S=0)
exec {HELD}>"$WORK/pool/turn.lock"; flock -n "$HELD"
run "$WORK/clone" "${TURN[@]}"
eq  "a held turn: refused with exit 2"          "$EC" 2
eq  "a held turn: nothing was built"            "$(built)" no
has "a held turn: says so"                      "$OUT" "nothing was run"
exec {HELD}>&-
# The build looks at the lock itself: held while it runs (exit 1 from flock), by rb.sh and not by a copy of its own.
cat > "$WORK/turnbuild" <<EOF
#!/usr/bin/env bash
flock -n "$WORK/pool/turn.lock" true; echo "HELD:\$?" >> "$BUILDMARK"
for f in /proc/self/fd/*; do [ "\$(readlink "\$f")" = "$WORK/pool/turn.lock" ] && echo INHERITED >> "$BUILDMARK"; done
exit 0
EOF
chmod +x "$WORK/turnbuild"
run "$WORK/clone" "${TURN[@]}" CODESCOUT_RB_BUILD_CMD="$WORK/turnbuild"
eq  "a free turn: the build ran"                "$EC" 0
has "a free turn: held during the build"        "$(cat "$BUILDMARK")" "HELD:1"
hasnt "a free turn: the build does not inherit the lock" "$(cat "$BUILDMARK")" "INHERITED"

# A release is built by the compiler as it ships, also with the parallel frontend of a with-slot.sh lease exported.
cat > "$WORK/threadbuild" <<EOF
#!/usr/bin/env bash
echo "THREADS:\${CODESCOUT_RUSTC_THREADS-unset}" >> "$BUILDMARK"
EOF
chmod +x "$WORK/threadbuild"
run "$WORK/clone" "${TURN[@]}" CODESCOUT_RUSTC_THREADS=8 CODESCOUT_RB_BUILD_CMD="$WORK/threadbuild"
has "the parallel frontend of the caller is off in the build" "$(cat "$BUILDMARK")" "THREADS:0"

# The turn is for the build alone: the release step and the fleet report run with it free. Each of
# them looks at the lock, and `flock -n` exits 0 when nothing holds it.
mkdir -p "$WORK/clone/target/release" "$HOME/.cargo/bin"
printf '#!/bin/sh\n' > "$WORK/clone/target/release/codescout"
ln -sfn "$WORK/clone/target/release/codescout" "$HOME/.cargo/bin/codescout"
cat > "$WORK/turnlook" <<EOF
#!/usr/bin/env bash
flock -n "$WORK/pool/turn.lock" true; echo "\${1:-fleet}:\$?" >> "$RELEASEMARK"
EOF
chmod +x "$WORK/turnlook"
release_run "${TURN[@]}" CLAUDE_CODE_SESSION_ID=s1 CODESCOUT_RB_RELEASE_CMD="$WORK/turnlook" CODESCOUT_RB_FLEET_CMD="$WORK/turnlook"
eq  "the turn is free for mark, take and the fleet report" "$(released)" "mark:0 take:0 fleet:0"

exec {HELD}>"$WORK/pool/turn.lock"; flock -n "$HELD"
release_run "${TURN[@]}" CLAUDE_CODE_SESSION_ID=s1
eq  "a run that gave up waiting: exit 2"        "$EC" 2
eq  "it marks and takes nothing"                "$(released)" ""
eq  "and reports no fleet"                      "$(fleet)" no
# --mark builds nothing, so it takes no turn.
: > "$RELEASEMARK"
OUT="$( cd "$WORK/clone" && env "${TURN[@]}" bash "$GUARD" --mark 2>&1 )"; EC=$?
eq  "a held turn: --mark does not wait"         "$EC" 0
eq  "and marks"                                 "$(released)" "mark"
exec {HELD}>&-
rm -f "$HOME/.cargo/bin/codescout"

echo
echo "-------------------------------------------"
echo "  $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]
