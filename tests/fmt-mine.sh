#!/usr/bin/env bash
# tests/fmt-mine.sh — cases for bundled/fmt-mine.sh
#
# WHAT THIS GUARDS, AND WHY THE MESSAGE ASSERTIONS ARE NOT DECORATION
#
# The first version of `fmt-mine.sh` partitioned the provenance scan with
# `sed -n 's|^\(SHARED\|PEER\|UNKNOWN\)  *\(.*\)$|\2|p'` — where `|` was BOTH the
# `s///` delimiter and the intended alternation. sed reads an escaped delimiter as
# a literal, so that pattern matched the string "SHARED|PEER|UNKNOWN" and never
# fired. `NOT_MINE` was always empty, every refusal fell through to the wrong
# branch, and the script reported "nothing attributable to this session needs
# formatting" for a file a live peer owned.
#
# **It still refused, and wrote nothing.** A suite asserting only on the exit code
# and on "was the file left alone" is GREEN against that defect — both are correct.
# What was broken was the half no exit code reaches: where the refusal sends you.
# `CLAUDE.md` § *Testing Discipline* — a suite tests a guard's PREDICATE and never
# its REMEDY TEXT, and the remedy is where the reader's next action comes from.
#
# So the cases below assert on the exit code, on the bytes, AND on the message
# naming the owner's sid and socket. Deleting the sid line from the refusal keeps
# every outcome assertion green and reds exactly one — which is the regression that
# actually happened.
#
# FIXTURE: a throwaway cargo project, not this repo. `cargo fmt` needs a real
# manifest, and a suite that de-formats files in the checkout it runs from would be
# rewriting other sessions' trees to test a script whose whole purpose is not doing
# that.
# This suite supplies Claude fixture identities; never inherit a caller's Codex/context identity.
set -u
unset CODEX_SESSION_ID CODEX_THREAD_ID CODESCOUT_CONTEXT_FILE ANTIGRAVITY_CONVERSATION_ID ANTIGRAVITY_SOURCE_METADATA

SRC="$(cd "$(dirname "$0")/../bundled" && pwd)"
TOOL="$SRC/fmt-mine.sh"
PASS=0
FAIL=0

has() { # has <label> <haystack> <needle>
    if printf '%s' "$2" | grep -qF -- "$3"; then
        PASS=$((PASS + 1)); echo "  ok   $1"
    else
        FAIL=$((FAIL + 1)); echo "  FAIL $1 -- expected to find: $3"
        printf '       got: %s\n' "$2" | head -12
    fi
}

hasnt() { # hasnt <label> <haystack> <needle>
    if printf '%s' "$2" | grep -qF -- "$3"; then
        FAIL=$((FAIL + 1)); echo "  FAIL $1 -- expected NOT to find: $3"
    else
        PASS=$((PASS + 1)); echo "  ok   $1"
    fi
}

eq() { # eq <label> <actual> <expected>
    if [ "$2" = "$3" ]; then
        PASS=$((PASS + 1)); echo "  ok   $1"
    else
        FAIL=$((FAIL + 1)); echo "  FAIL $1 -- expected '$3', got '$2'"
    fi
}

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

# Stubs. Attribution is stubbed rather than driven by real transcripts because the
# thing under test is the PARTITION and the REFUSAL, not the scan — and a suite that
# needed this machine's live profiles would run nowhere else.
mkstub() { # mkstub <name> <verdict> [extra lines...]
    local f="$WORK/prov-$1.sh"
    local rc=0
    # EXIT CODE FIDELITY IS LOAD-BEARING. The real tool returns
    # `1 if unknown == len(paths) else 0` — an all-UNKNOWN scan exits 1 while having run
    # perfectly. A stub that exits 0 for UNKNOWN hides the branch where the caller reads
    # that 1 as failure, which is exactly the defect this suite failed to catch the first
    # time: the guard refused correctly and blamed the scan. Do not "simplify" this to a
    # uniform exit 0.
    [ "$2" = "UNKNOWN" ] && rc=1
    {
        echo '#!/usr/bin/env bash'
        # A FILE, not stderr. The first version echoed a marker to stderr, which
        # `fmt-mine.sh` captures into $PROV and parses — so the marker never reached
        # the script's own output and the "did the scan run?" control could only ever
        # fail. A control asserting on a channel the subject CONSUMES observes nothing.
        echo '[ -n "${FMT_MINE_TEST_MARKER:-}" ] && : > "$FMT_MINE_TEST_MARKER"'
        echo 'for f in "$@"; do'
        printf '  printf "%%-9s %%s\\n" "%s" "$f"\n' "$2"
        shift 2
        for line in "$@"; do printf '  printf "%%s\\n" %s\n' "$(printf '%q' "$line")"; done
        echo 'done'
        echo "exit $rc"
    } > "$f"
    chmod +x "$f"
    echo "$f"
}

PEER_STUB=$(mkstub peer PEER \
    "          written by 5399543d-22d6-4ed9-9ebb-876be459989f  [LIVE]" \
    '            ask it: SendMessage to="uds:/run/user/1000/cc-socks/1849060.sock"')
UNKNOWN_STUB=$(mkstub unknown UNKNOWN "          no record of any session writing this path in the window.")
SHARED_STUB=$(mkstub shared SHARED "          written by THIS session and 5399543d")
MINE_STUB=$(mkstub mine MINE "          written by THIS session")

# A per-PATH verdict, which `mkstub` cannot express: every stub above answers the SAME
# verdict for every file it is handed, so no case built from them can produce a scan that
# is MINE *and* not-mine at once. That is the only shape in which "$MINE is computed and
# then never read on the refusal path" is observable — which is why the defect at
# `docs/issues/archive/2026-09-12-fmt-mine-refuses-this-sessions-own-files-when-a-peer-file-also-needs-formatting.md`
# survived a suite that covers all four verdicts individually. A fifth homogeneous stub
# would not have helped; the missing axis is per-path, not per-verdict.
mkmixed() { # mkmixed -> stub answering PEER for */peer.rs and MINE for everything else
    local f="$WORK/prov-mixed.sh"
    cat > "$f" <<'STUB'
#!/usr/bin/env bash
[ -n "${FMT_MINE_TEST_MARKER:-}" ] && : > "$FMT_MINE_TEST_MARKER"
for f in "$@"; do
  case "$f" in
    *peer.rs)
      printf "%-9s %s\n" "PEER" "$f"
      printf "%s\n" "          written by 5399543d-22d6-4ed9-9ebb-876be459989f  [LIVE]"
      printf "%s\n" '            ask it: SendMessage to="uds:/run/user/1000/cc-socks/1849060.sock"' ;;
    *)
      printf "%-9s %s\n" "MINE" "$f"
      printf "%s\n" "          written by THIS session" ;;
  esac
done
exit 0
STUB
    chmod +x "$f"
    echo "$f"
}
MIXED_STUB=$(mkmixed)

# A project per case: `cargo fmt` rewrites in place, so cases must not share a tree.
newproj() {
    local d="$WORK/p$RANDOM$RANDOM"
    mkdir -p "$d/src"
    cat > "$d/Cargo.toml" <<'EOF'
[package]
name = "fixture"
version = "0.1.0"
edition = "2021"
EOF
    git -C "$d" init -q
    echo "$d"
}
deformed() { printf 'pub fn f(  ) -> u32     {\n    1\n}\n' > "$1/src/lib.rs"; }
formatted() { printf 'pub fn f() -> u32 {\n    1\n}\n' > "$1/src/lib.rs"; }

run() { # run <projdir> <stub|-> [env...] -> sets OUT and RC
    local d="$1" stub="$2"; shift 2
    local prov=()
    [ "$stub" != "-" ] && prov=(FMT_MINE_PROVENANCE="$stub")
    rm -f "$WORK/consulted"
    OUT=$(cd "$d" && env "${prov[@]}" CLAUDE_CODE_SESSION_ID=test-sid \
        FMT_MINE_TEST_MARKER="$WORK/consulted" "$@" "$TOOL" 2>&1)
    RC=$?
}

consulted() { [ -f "$WORK/consulted" ] && echo yes || echo no; }

echo "== 1. clean tree: the fast path costs nothing and says nothing =="
P=$(newproj); formatted "$P"
run "$P" "$MINE_STUB"
eq "clean tree exits 0" "$RC" "0"
eq "clean tree is silent" "$OUT" ""
hasnt "clean tree never reaches the scan" "$(consulted)" "yes"

echo "== 2. MINE: formats, and the bytes actually change =="
P=$(newproj); deformed "$P"
run "$P" "$MINE_STUB"
eq "MINE exits 0" "$RC" "0"
has "MINE says what it did" "$OUT" "formatted"
has "MINE reached the scan" "$(consulted)" "yes"
eq "MINE rewrote the file" "$(grep -c 'pub fn f() -> u32 {' "$P/src/lib.rs")" "1"

echo "== 3. --check: reports without writing =="
P=$(newproj); deformed "$P"
run "$P" "$MINE_STUB" -- --check
# NOTE: --check is passed through `run`'s trailing args; the script reads \$1.
OUT=$(cd "$P" && FMT_MINE_PROVENANCE="$MINE_STUB" CLAUDE_CODE_SESSION_ID=test-sid "$TOOL" --check 2>&1); RC=$?
eq "--check reports differences with exit 1" "$RC" "1"
has "--check names the file" "$OUT" "src/lib.rs"
eq "--check wrote NOTHING" "$(grep -c 'pub fn f(  )' "$P/src/lib.rs")" "1"

echo "== 4. PEER: refuses, leaves the bytes, and NAMES WHO TO ASK =="
P=$(newproj); deformed "$P"
run "$P" "$PEER_STUB"
eq "PEER exits 1" "$RC" "1"
eq "PEER left the file unwritten" "$(grep -c 'pub fn f(  )' "$P/src/lib.rs")" "1"
has "PEER says REFUSED" "$OUT" "REFUSED"
# The five below are the remedy half. Each reds on a message regression that every
# assertion above stays green through -- which is the defect this suite was born from.
has "PEER names the owning sid" "$OUT" "5399543d-22d6-4ed9-9ebb-876be459989f"
has "PEER names the socket to reach them" "$OUT" "uds:/run/user/1000/cc-socks/1849060.sock"
has "PEER names the LIVE marker" "$OUT" "[LIVE]"
has "PEER says why there is no --force" "$OUT" "no --force"
has "PEER remedy does not overclaim the peer can perform it" "$OUT" "does not guarantee they hold anything to format"

echo "== 5. UNKNOWN is 'cannot tell', never 'nobody owns it' =="
P=$(newproj); deformed "$P"
printf '\nmod peer;\n' >> "$P/src/lib.rs"
printf 'pub fn sibling() -> u32 {\n    2\n}\n' > "$P/src/peer.rs"
run "$P" "$UNKNOWN_STUB"
eq "UNKNOWN exits 1" "$RC" "1"
eq "UNKNOWN left the file unwritten" "$(grep -c 'pub fn f(  )' "$P/src/lib.rs")" "1"
has "UNKNOWN refuses" "$OUT" "REFUSED"
has "UNKNOWN is framed as coverage" "$OUT" "COVERAGE"
# The coverage rows can run to dozens of lines; the one actionable line (the narrow rustfmt
# command) must come BEFORE them, not after. Compare first-match line numbers in the output.
CMD_LN=$(printf '%s\n' "$OUT" | grep -nF -- "rustfmt --edition 2021" | head -1 | cut -d: -f1)
ROW_LN=$(printf '%s\n' "$OUT" | grep -nF -- "no record of any session" | head -1 | cut -d: -f1)
[ -n "$CMD_LN" ] && [ -n "$ROW_LN" ] && [ "$CMD_LN" -lt "$ROW_LN" ] && ORDER=before || ORDER="after (cmd=$CMD_LN row=$ROW_LN)"
eq "UNKNOWN prints the narrow rustfmt command before the coverage rows" "$ORDER" "before"
# Follow the exact command from this isolated checkout, with a peer edit made after the refusal.
# Only lib.rs was named by the scan. A recursive remedy would silently rewrite peer.rs too.
REMEDY=$(printf '%s\n' "$OUT" | sed -n 's/^    \(rustfmt --edition 2021 .*\)$/\1/p')
printf 'pub fn sibling(  ) -> u32     {\n    2\n}\n' > "$WORK/peer-before.rs"
cp "$WORK/peer-before.rs" "$P/src/peer.rs"
(cd "$P" && bash -c "$REMEDY")
eq "UNKNOWN printed command exits 0" "$?" "0"
eq "UNKNOWN printed command formats the named file" "$(grep -c 'pub fn f() -> u32 {' "$P/src/lib.rs")" "1"
cmp -s "$WORK/peer-before.rs" "$P/src/peer.rs"
eq "UNKNOWN printed command leaves the unlisted module unchanged" "$?" "0"
# The real tool exits 1 on an all-UNKNOWN scan. Reading that as a failed scan is a
# DIFFERENT refusal with a different diagnosis, and it sends the reader to debug a scan
# that worked. Both refuse and both fail closed, so only the message separates them.
hasnt "UNKNOWN is not misreported as a broken scan" "$OUT" "could not RUN"
eq "UNKNOWN exits 1, not 2" "$RC" "1"

echo "== 6. SHARED is refused too -- a peer's bytes are still in there =="
# Without this case a partition handling only PEER and UNKNOWN passes everything above.
P=$(newproj); deformed "$P"
run "$P" "$SHARED_STUB"
eq "SHARED exits 1" "$RC" "1"
eq "SHARED left the file unwritten" "$(grep -c 'pub fn f(  )' "$P/src/lib.rs")" "1"
has "SHARED refuses" "$OUT" "REFUSED"

echo "== 7. no session id: fails CLOSED and says why =="
P=$(newproj); deformed "$P"
rm -f "$WORK/consulted"
OUT=$(cd "$P" && env -u CLAUDE_CODE_SESSION_ID FMT_MINE_PROVENANCE="$MINE_STUB" \
    FMT_MINE_TEST_MARKER="$WORK/consulted" "$TOOL" 2>&1); RC=$?
eq "no sid exits 2, not 1" "$RC" "2"
eq "no sid wrote nothing" "$(grep -c 'pub fn f(  )' "$P/src/lib.rs")" "1"
has "no sid says the referent is missing" "$OUT" "has no referent"
has "no sid names the fallback for a solo checkout" "$OUT" "cargo fmt"
hasnt "no sid never reached the scan" "$(consulted)" "yes"

echo "== 8. MIXED scan, DISJOINT trees: mine get written, theirs do not, refusal names only theirs =="
# The case the four stubs above cannot express. What it pins is the contract CLAUDE.md
# states for this script -- "formats what bundled/file-provenance.py attributes to you and
# REFUSES THE REST" -- which the code did not implement: $MINE was computed and then never
# read on the refusal path, so one peer holding one unformatted file blocked the gate's
# mandated step 1 for every other session in the checkout.
#
# LOAD-BEARING FIXTURE DETAIL: the peer's file is under tests/, NOT src/, and the two must
# stay in different module trees. `cargo fmt` covers tests/ (verified), so it is still one
# scan -- but `rustfmt src/lib.rs` cannot reach tests/peer.rs, which is what makes partial
# success legal here. Move it to src/ with a `mod` line and this case becomes case 9.
# It also mirrors the real observation: src/tools/symbol/symbols.rs against
# tests/doc_tool_refs.rs, two targets that share no module root.
P=$(newproj)
printf 'pub fn mine(  ) -> u32     {\n    1\n}\n' > "$P/src/lib.rs"
mkdir -p "$P/tests"
printf 'pub fn theirs(  ) -> u32     {\n    2\n}\n' > "$P/tests/peer.rs"
run "$P" "$MIXED_STUB"
eq "8 mixed still exits 1 -- the peer's file keeps the gate red" "$RC" "1"
eq "8 MY file was formatted" "$(grep -c 'pub fn mine() -> u32 {' "$P/src/lib.rs")" "1"
# The control. Without it, a "fix" that simply dropped the guard and ran the formatter over
# everything satisfies the assertion above -- and that is `1d32d341e4c7ada0`, the defect
# this whole script exists to close, re-admitted by its own regression test.
eq "8 THEIR file was left byte-untouched" "$(grep -c 'pub fn theirs(  )' "$P/tests/peer.rs")" "1"
hasnt "8 the refusal does not list a file it just formatted" "$OUT" "src/lib.rs"
has "8 the refusal still names who to ask" "$OUT" "uds:/run/user"
has "8 and offers the narrow per-file command, not only cargo fmt" "$OUT" "rustfmt --edition"

echo "== 9. MIXED scan whose module tree REACHES the peer's file: refuses wholesale, says why =="
# `rustfmt <file>` is not per-file -- it descends into every `mod` the file declares -- so
# case 8's partial success is illegal exactly when this session's file is the module ROOT
# of a peer's file. This is not hypothetical: the first draft of the case-8 fix had no such
# check, and THIS fixture is what caught it. src/lib.rs was formatted and src/peer.rs went
# with it, which is `1d32d341e4c7ada0` re-admitted through the regression test written to
# close a different bug.
#
# LOAD-BEARING FIXTURE DETAIL: the `pub mod peer;` line IS the test. Delete it and this
# case silently degenerates into a copy of case 8 -- still passing, no longer discriminating.
P=$(newproj)
printf 'pub mod peer;\npub fn mine(  ) -> u32     {\n    1\n}\n' > "$P/src/lib.rs"
printf 'pub fn theirs(  ) -> u32     {\n    2\n}\n' > "$P/src/peer.rs"
run "$P" "$MIXED_STUB"
eq "9 reaching scan exits 1" "$RC" "1"
eq "9 THEIR file was left byte-untouched" "$(grep -c 'pub fn theirs(  )' "$P/src/peer.rs")" "1"
# Mine is refused TOO, and that asymmetry with case 8 is the point: there is no way to
# format half a module tree, so the safe action is the whole refusal it used to give always.
eq "9 MINE was left unwritten too" "$(grep -c 'pub fn mine(  )' "$P/src/lib.rs")" "1"
has "9 names mod-descent as the reason, not just the refusal" "$OUT" "descends into every"
has "9 names the file it would have collaterally rewritten" "$OUT" "src/peer.rs"

echo "== 10. rustfmt NEEDS TWO PASSES: the script reaches the fixed point, not just one pass =="
# The construct is rustfmt 1.9.0-stable's non-idempotence, reproduced 2026-09-30: an
# over-long string literal in a returned `format!` inside a match arm, INSIDE a `mod`.
# docs/issues/archive/2026-09-27-fmt-mine-reports-formatted-after-one-rustfmt-pass-that-is-not-a-fixed-point.md
#
# LOAD-BEARING FIXTURE DETAIL: the `mod m { ... }` wrapper is part of the reproduction.
# The bare function, at column 0, formats to a fixed point in ONE pass — the bug file's own
# fenced snippet omitted the wrapper and does not reproduce without it. Unwrap this and the
# case still passes, and no longer discriminates single-pass from fixed-point.
#
# The assertion is on the BYTES (a fresh `rustfmt --check` on the result), not on the
# script's success line: the success line is exactly the thing that lied. Exit 0 plus the
# word "formatted" is what the single-pass script printed over a file still failing --check.
P=$(newproj)
cat > "$P/src/lib.rs" <<'RS'
mod m {
    fn check_prose(root: &Path, r: &Recipe) -> Option<String> {
        let fm = match read_fm(&root.join(&r.target)) {
            Ok(fm) => fm,
            Err(e) => {
                return Some(format!(
                    "{}: routes {}-N writes to `{}`, which {e} — archived or moved? Update the row.",
                    r.at(),
                    r.id_prefix,
                    r.target
                ))
            }
        };
        None
    }
}
RS
run "$P" "$MINE_STUB"
eq "10 exits 0" "$RC" "0"
has "10 says formatted" "$OUT" "formatted"
( cd "$P" && rustfmt --check --edition 2021 src/lib.rs >/dev/null 2>&1 ); CHK=$?
eq "10 the file is at a FIXED POINT: a fresh --check is clean" "$CHK" "0"

echo "== 11. rustfmt that never settles: no 'formatted', exit 1, the file is named =="
# A stand-in rustfmt that changes nothing on write and reports a diff on --check, forever
# — the oscillation the pass bound exists for. Without this case the bound is unreachable
# from any real input, so "gave up after N passes and said so" would be untested code.
# `--version` is delegated because cargo-fmt probes it. Reached through PATH because the
# script calls a bare `rustfmt`; an absolute-path override would need a new seam in the
# script for the sake of one test.
REAL_RUSTFMT=$(command -v rustfmt)
mkdir -p "$WORK/fakebin"
cat > "$WORK/fakebin/rustfmt" <<FAKE
#!/usr/bin/env bash
for a in "\$@"; do
    [ "\$a" = "--version" ] && exec "$REAL_RUSTFMT" --version
    [ "\$a" = "--emit" ] && exec "$REAL_RUSTFMT" "\$@"
done
for a in "\$@"; do
    if [ "\$a" = "--check" ]; then
        echo "Diff in \$(git rev-parse --show-toplevel)/src/lib.rs:1:"
        exit 1
    fi
done
exit 0
FAKE
chmod +x "$WORK/fakebin/rustfmt"
P=$(newproj); deformed "$P"
run "$P" "$MINE_STUB" env PATH="$WORK/fakebin:$PATH"
eq "11 exits 1" "$RC" "1"
has "11 says it is not a fixed point" "$OUT" "NOT a fixed point"
has "11 names the file that will not settle" "$OUT" "src/lib.rs"
hasnt "11 never claims 'formatted N file(s)'" "$OUT" "file(s) written by this session"

echo "== 12. CLEAN: git holds no uncommitted bytes, so nothing is at risk and it is formatted =="
# `CLEAN` is the provenance scan's verdict for a path a peer wrote but git reports clean
# (docs/issues/archive/2026-09-13-file-provenance-conflates-touched-once-with-bytes-at-risk.md). It was
# SHARED/PEER, a hard stop over a file nobody holds bytes in. A token the partition does not
# name lands in NEITHER list, so the file would stay unformatted with no word said -- which is
# what the first assertion pair pins. Its twins are cases 4 and 6: a PEER or SHARED row must
# STILL refuse, so "format everything" cannot pass this case.
CLEAN_STUB=$(mkstub clean CLEAN "          the worktree is CLEAN for this path")
P=$(newproj); deformed "$P"
run "$P" "$CLEAN_STUB"
eq   "12 CLEAN exits 0" "$RC" "0"
eq   "12 CLEAN rewrote the file" "$(grep -c 'pub fn f() -> u32 {' "$P/src/lib.rs")" "1"
has  "12 CLEAN says it formatted" "$OUT" "formatted"
has  "12 CLEAN names why it was allowed" "$OUT" "CLEAN"
hasnt "12 CLEAN is not reported as a refusal" "$OUT" "REFUSED"
hasnt "12 CLEAN is not misreported as nothing-to-do" "$OUT" "nothing attributable"

echo
echo "fmt-mine: $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ] || exit 1
