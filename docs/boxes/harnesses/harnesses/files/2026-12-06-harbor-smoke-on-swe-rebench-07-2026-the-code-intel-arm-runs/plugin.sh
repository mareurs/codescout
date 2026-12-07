#!/usr/bin/env bash
# Pin a copy of the codescout-companion plugin for the full arm (run_arm.sh full).
#
#   scripts/plugin.sh [<claude-plugins commit>]     default: HEAD of the claude-plugins checkout
#
# Writes $DATA/plugins/codescout-companion: `git archive` of the commit (never the live working
# tree: peers keep uncommitted files there), plus the checkout's node_modules (gitignored; the
# hooks import `ws` from it), plus plugin-commit.txt. run_arm.sh mounts it read-only at
# /opt/plugins/codescout-companion and names it in CLAUDE_CODE_PLUGIN_DIRS, which loads its
# hooks, its mod (hooks/register.ts: the tool guards) and its skills.
#
# Env: PLUGINS_REPO (default /home/marius/work/claude/claude-plugins).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
DATA=${DATA:-$(dirname "$here")}
REPO=${PLUGINS_REPO:-/home/marius/work/claude/claude-plugins}
sha=$(git -C "$REPO" rev-parse "${1:-HEAD}")
out="$DATA/plugins/codescout-companion"
tmp="$out.new"
rm -rf "$tmp" && mkdir -p "$tmp"
git -C "$REPO" archive "$sha" codescout-companion | tar -x -C "$tmp" --strip-components=1
if [ -d "$REPO/codescout-companion/node_modules" ]; then
  cp -a "$REPO/codescout-companion/node_modules" "$tmp/"
fi
echo "$sha" > "$tmp/plugin-commit.txt"
rm -rf "$out" && mv "$tmp" "$out"
echo "plugin: $out (claude-plugins $sha)"
