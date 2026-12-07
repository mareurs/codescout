#!/usr/bin/env bash
#
# Discrimination matrix for `scripts/sync-session-bridge-hooks.sh` and the vendored copy in
# `scripts/session-bridge-git-hooks/`.
#
# WHAT THIS CAN AND CANNOT SHOW
# -----------------------------
# It shows that the vendored files match the hash recorded when they were copied, that the
# sync script copies and records what it says, and that `--check` fails when a file is edited
# by hand or a record is missing. It does NOT show that the copy is current: the upstream
# repository (claude-plugins) is not reachable from here. `SOURCE` names the commit that was
# copied.
#
# Every case that changes a file does so in a throwaway copy under one temp root. The real
# vendored directory is never written.
#
# Usage:
#   tests/session-bridge-vendored-core.sh     # non-zero exit on any failure

set -uo pipefail
# An agy (Antigravity CLI) shell sets ANTIGRAVITY_*: a native root that would conflict with the ids set below.
unset ANTIGRAVITY_CONVERSATION_ID ANTIGRAVITY_SOURCE_METADATA

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SYNC="$ROOT/scripts/sync-session-bridge-hooks.sh"
REAL="$ROOT/scripts/session-bridge-git-hooks"
PASS=0
FAIL=0
ok() { echo "  PASS  $1"; PASS=$((PASS + 1)); }
no() {
    echo "  FAIL  $1"
    [ -n "${2:-}" ] && echo "        $2"
    FAIL=$((FAIL + 1))
}
eq() { [ "$2" = "$3" ] && ok "$1" || no "$1" "want [$3], got [$2]"; }

[ -x "$SYNC" ] || { echo "FATAL: $SYNC is not executable"; exit 1; }
TMP="$(mktemp -d "${TMPDIR:-/tmp}/sbg-vendored-XXXXXX")"
trap 'rm -rf "$TMP"' EXIT

export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
export GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@example.invalid GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@example.invalid

echo "== the real vendored copy"
out="$("$SYNC" --check 2>&1)"; rc=$?
eq "--check passes on the committed copy" "$rc" 0
case "$out" in "ok: claude-plugins:"*) ok "--check names the upstream commit" ;; *) no "--check names the upstream commit" "$out" ;; esac
eq "the core hook is executable" "$([ -x "$REAL/prepare-commit-msg" ] && echo yes || echo no)" yes
eq "SOURCE has the claude-plugins:<sha> shape" "$(grep -cE '^claude-plugins:[0-9a-f]{7,}$' "$REAL/SOURCE")" 1

echo "== --check discriminates"
new_copy() { rm -rf "$TMP/v"; cp -r "$REAL" "$TMP/v"; }
new_copy
echo "# edited by hand" >> "$TMP/v/prepare-commit-msg"
SBG_VENDOR_DIR="$TMP/v" "$SYNC" --check >/dev/null 2>&1; rc=$?
eq "a hand-edited hook fails --check" "$rc" 1
new_copy
echo "# edited by hand" >> "$TMP/v/session-bridge-lib.sh"
SBG_VENDOR_DIR="$TMP/v" "$SYNC" --check >/dev/null 2>&1; rc=$?
eq "a hand-edited library fails --check" "$rc" 1
new_copy
rm "$TMP/v/MANIFEST.sha256"
SBG_VENDOR_DIR="$TMP/v" "$SYNC" --check >/dev/null 2>&1; rc=$?
eq "a missing manifest fails --check" "$rc" 1
new_copy
rm "$TMP/v/SOURCE"
SBG_VENDOR_DIR="$TMP/v" "$SYNC" --check >/dev/null 2>&1; rc=$?
eq "a missing SOURCE fails --check" "$rc" 1
new_copy
grep -v '  session-bridge-lib.sh$' "$REAL/MANIFEST.sha256" > "$TMP/v/MANIFEST.sha256"
SBG_VENDOR_DIR="$TMP/v" "$SYNC" --check >/dev/null 2>&1; rc=$?
eq "a manifest that omits a file fails --check" "$rc" 1
new_copy
rm "$TMP/v/prepare-commit-msg"
SBG_VENDOR_DIR="$TMP/v" "$SYNC" --check >/dev/null 2>&1; rc=$?
eq "a deleted file fails --check" "$rc" 1

echo "== the sync copies from an upstream checkout"
UP="$TMP/up"
mkdir -p "$UP/session-bridge/git-hooks"
git -C "$UP" init -q -b main
printf '#!/usr/bin/env bash\necho core\n' > "$UP/session-bridge/git-hooks/prepare-commit-msg"
printf '# lib\n' > "$UP/session-bridge/git-hooks/session-bridge-lib.sh"
git -C "$UP" add -A
git -C "$UP" commit -q -m "core"
UPSHA="$(git -C "$UP" log -1 --format=%h -- session-bridge/git-hooks)"

SBG_VENDOR_DIR="$TMP/out" "$SYNC" "$UP" >/dev/null 2>&1; rc=$?
eq "the sync succeeds on a clean upstream" "$rc" 0
eq "it copies the hook byte for byte" "$(cmp -s "$UP/session-bridge/git-hooks/prepare-commit-msg" "$TMP/out/prepare-commit-msg" && echo same || echo differ)" same
eq "it copies the library byte for byte" "$(cmp -s "$UP/session-bridge/git-hooks/session-bridge-lib.sh" "$TMP/out/session-bridge-lib.sh" && echo same || echo differ)" same
eq "SOURCE records the upstream commit" "$(cat "$TMP/out/SOURCE")" "claude-plugins:$UPSHA"
SBG_VENDOR_DIR="$TMP/out" "$SYNC" --check >/dev/null 2>&1; rc=$?
eq "the copy it wrote passes --check" "$rc" 0

echo "# dirty" >> "$UP/session-bridge/git-hooks/prepare-commit-msg"
SBG_VENDOR_DIR="$TMP/out2" "$SYNC" "$UP" >/dev/null 2>&1; rc=$?
eq "a dirty upstream is refused" "$rc" 1
eq "and nothing is written on that refusal" "$([ -e "$TMP/out2" ] && echo written || echo clean)" clean
git -C "$UP" checkout -q -- .

SBG_VENDOR_DIR="$TMP/out3" "$SYNC" "$TMP/not-a-repo" >/dev/null 2>&1; rc=$?
eq "a path that is not a git checkout is refused" "$rc" 2
SBG_VENDOR_DIR="$TMP/out3" "$SYNC" >/dev/null 2>&1; rc=$?
eq "no argument prints usage and exits 2" "$rc" 2

echo "== the codescout adapter degrades open"
# The adapter runs for every commit of every session. A missing core must not refuse the commit.
AD="$TMP/adapter"
mkdir -p "$AD"
for f in prepare-commit-msg-session-id.sh publish-identity.sh publish-identity.py; do
    cp "$ROOT/scripts/$f" "$AD/$f"
done
cp "$ROOT/bundled/session_context.py" "$AD/session_context.py"
git init -q -b main "$TMP/repo"
printf 'subject\n\nbody\n' > "$TMP/msg"
(cd "$TMP/repo" && env -u CODEX_SESSION_ID -u CODEX_THREAD_ID -u CODESCOUT_CONTEXT_FILE \
    CLAUDE_CODE_SESSION_ID=sess-a bash "$AD/prepare-commit-msg-session-id.sh" "$TMP/msg" 2> "$TMP/err"); rc=$?
eq "a missing core does not refuse the commit" "$rc" 0
case "$(cat "$TMP/err")" in *"is missing or unreadable"*) ok "…and says so on stderr" ;; *) no "…and says so on stderr" "stderr: $(cat "$TMP/err")" ;; esac
eq "…and no trailer is written" "$(grep -c '^Session-Id:' "$TMP/msg")" 0
mkdir "$AD/session-bridge-git-hooks"
cp "$REAL/prepare-commit-msg" "$REAL/session-bridge-lib.sh" "$AD/session-bridge-git-hooks/"
(cd "$TMP/repo" && env -u CODEX_SESSION_ID -u CODEX_THREAD_ID -u CODESCOUT_CONTEXT_FILE \
    CLAUDE_CODE_SESSION_ID=sess-a bash "$AD/prepare-commit-msg-session-id.sh" "$TMP/msg" 2> "$TMP/err"); rc=$?
eq "with the core present the adapter succeeds" "$rc" 0
eq "…and the core writes the trailer" "$(grep -c '^Session-Id: sess-a$' "$TMP/msg")" 1

echo
echo "passed=$PASS failed=$FAIL"
[ "$FAIL" = "0" ]
