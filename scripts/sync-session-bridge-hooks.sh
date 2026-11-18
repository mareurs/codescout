#!/usr/bin/env bash
# Vendor the session-bridge git-hook core into this repository, or check the vendored copy.
#
#   scripts/sync-session-bridge-hooks.sh <claude-plugins checkout>   copy the core, write SOURCE and MANIFEST.sha256
#   scripts/sync-session-bridge-hooks.sh --check                     verify the vendored files against MANIFEST.sha256
#
# The core lives in the claude-plugins repository (`session-bridge/git-hooks/`). This repository
# keeps a byte copy in `scripts/session-bridge-git-hooks/`, so a checkout works with no plugin
# installed. The pattern is the one claude-plugins uses for `scripts/sync-cs-hint-codex.sh`.
#
# What `--check` proves, and what it does not.
#   It proves that no vendored file was edited by hand: each file matches the hash recorded when
#   it was copied. It does NOT prove that the copy is current. The upstream repository is not
#   reachable from here, so a newer upstream version is invisible to it. SOURCE names the upstream
#   commit that was copied; compare it with `git log -1 -- session-bridge/git-hooks` there.
#
# Never edit a vendored file here. Change it upstream, then run the sync.
#
# SBG_VENDOR_DIR overrides the vendored directory (the test uses it).

set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIR="${SBG_VENDOR_DIR:-$ROOT/scripts/session-bridge-git-hooks}"
FILES="prepare-commit-msg session-bridge-lib.sh"
UPSTREAM_PATH="session-bridge/git-hooks"

if [ "${1:-}" = "--check" ]; then
    [ -f "$DIR/MANIFEST.sha256" ] || { echo "sync-session-bridge-hooks: no MANIFEST.sha256 in $DIR" >&2; exit 1; }
    [ -f "$DIR/SOURCE" ] || { echo "sync-session-bridge-hooks: no SOURCE in $DIR" >&2; exit 1; }
    for f in $FILES; do
        grep -q "  $f\$" "$DIR/MANIFEST.sha256" || { echo "sync-session-bridge-hooks: MANIFEST.sha256 does not list $f" >&2; exit 1; }
    done
    (cd "$DIR" && sha256sum -c --quiet MANIFEST.sha256) || {
        echo "sync-session-bridge-hooks: a vendored file differs from its recorded hash. Do not edit it here: change it upstream and run this script with the claude-plugins checkout." >&2
        exit 1
    }
    echo "ok: $(tr -d '\n' < "$DIR/SOURCE")"
    exit 0
fi

src="${1:-}"
[ -n "$src" ] || { echo "usage: $0 <claude-plugins checkout> | --check" >&2; exit 2; }
git -C "$src" rev-parse --git-dir >/dev/null 2>&1 || { echo "sync-session-bridge-hooks: $src is not a git checkout" >&2; exit 2; }
for f in $FILES; do
    [ -f "$src/$UPSTREAM_PATH/$f" ] || { echo "sync-session-bridge-hooks: $src/$UPSTREAM_PATH/$f is missing" >&2; exit 2; }
done
# Copy only what is committed upstream. A dirty file would record a SHA that does not hold the bytes.
if [ -n "$(git -C "$src" status --porcelain -- "$UPSTREAM_PATH" 2>/dev/null)" ]; then
    echo "sync-session-bridge-hooks: $src has uncommitted changes under $UPSTREAM_PATH. Commit them upstream first." >&2
    exit 1
fi
sha="$(git -C "$src" log -1 --format=%h -- "$UPSTREAM_PATH")"
[ -n "$sha" ] || { echo "sync-session-bridge-hooks: no commit touches $UPSTREAM_PATH in $src" >&2; exit 1; }

mkdir -p "$DIR"
for f in $FILES; do
    cp "$src/$UPSTREAM_PATH/$f" "$DIR/$f"
done
chmod 755 "$DIR/prepare-commit-msg"
chmod 644 "$DIR/session-bridge-lib.sh"
printf 'claude-plugins:%s\n' "$sha" > "$DIR/SOURCE"
(cd "$DIR" && sha256sum $FILES > MANIFEST.sha256)
echo "vendored $FILES from claude-plugins:$sha into $DIR"
