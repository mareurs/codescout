#!/usr/bin/env bash
# Build the portable codescout bundle into $DATA/bundle (mounted at /opt/cs by run_arm.sh).
#
#   scripts/build.sh [<codescout commit>]     default: HEAD of the codescout checkout
#
# Env: CODESCOUT_REPO (default /home/marius/work/claude/codescout),
#      DATA (default the parent of this script's directory).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
DATA=${DATA:-$(dirname "$here")}
REPO=${CODESCOUT_REPO:-/home/marius/work/claude/codescout}
REV=${1:-HEAD}
sha=$(git -C "$REPO" rev-parse "$REV")

# A clean clone of the commit (shares objects with the checkout), .git kept so the binary bakes
# the SHA. Never the live working tree: peers keep uncommitted files there.
src="$DATA/build/src-$sha"
if [ ! -d "$src" ]; then
  git clone --quiet --shared --no-checkout "$REPO" "$src"
  git -C "$src" checkout --quiet --detach "$sha"
fi

out="$DATA/bundle.new"
rm -rf "$out"
DOCKER_BUILDKIT=1 docker build -f "$here/bundle.Dockerfile" \
  --build-context src="$src" --target out \
  --output "type=local,dest=$out" "$here"
mv "$out/bundle" "$out.tmp" && rm -rf "$out" && mv "$out.tmp" "$out"

# The default embedding model, so search_by_description needs no download in the container.
cp -a "${FASTEMBED_SRC:-$HOME/.cache/codescout/fastembed}" "$out/fastembed"
rm -rf "$out/fastembed/.locks"
install -m 0755 "$here/cs-mcp" "$out/bin/cs-mcp"
# The full arm's PATH starts with hookbin: the companion's hooks run `node` and `codescout`, and no
# task image has node. Only these two, so the agent's own tools resolve as in the other arms. The
# bundle's node needs its libraries (libatomic), hence a script, not a link.
mkdir -p "$out/hookbin"
printf '#!/bin/sh\nLD_LIBRARY_PATH=/opt/cs/lib exec /opt/cs/bin/node "$@"\n' > "$out/hookbin/node"
printf '#!/bin/sh\nexec /opt/cs/bin/codescout "$@"\n' > "$out/hookbin/codescout"
chmod 0755 "$out/hookbin/node" "$out/hookbin/codescout"
# The full arm's MCP command. The companion's hooks find the codescout server by /codescout/ on its
# command or args (not on the server's key), so `cs-mcp` keeps the session-start guidance silent.
ln -sf cs-mcp "$out/bin/codescout-mcp"
echo "$sha" > "$out/codescout-commit.txt"

rm -rf "$DATA/bundle.old"
[ -d "$DATA/bundle" ] && mv "$DATA/bundle" "$DATA/bundle.old"
mv "$out" "$DATA/bundle"
cat "$DATA/bundle/versions.txt"
echo "bundle: $DATA/bundle (codescout $sha)"
