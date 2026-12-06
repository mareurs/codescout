#!/usr/bin/env bash
# Pre-build codescout's semantic index for Harbor tasks, outside the trial.
#
#   scripts/prebuild_index.sh <task> [<task>...]
#
# Why: the code-intel arm withholds the `index` tool, and a build inside the trial (1 CPU, 4 GB)
# is not possible for a large repository (agno: killed after 17 min at 4 GB; 21 min and a 16.8 GB
# cgroup peak at 8 CPUs / 16 GB). So the index is built here, in the task's own image at the
# repository's own path, and stored as $DATA/index/<git HEAD of the task repo>/. run_arm.sh mounts
# $DATA/index read-only at /opt/cs-index; cs-mcp copies the matching index into .codescout before
# the server starts.
#
# Env: CPUS (default 8), MEM (default 24g), DATASET (default $DATA/datasets/swe-rebench-07-2026).
# A task whose index exists is skipped. Each build writes $DATA/index-logs/<task>.log.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
DATA=${DATA:-$(dirname "$here")}
DATASET=${DATASET:-$DATA/datasets/swe-rebench-07-2026}
CPUS=${CPUS:-8}
MEM=${MEM:-24g}
[ -x "$DATA/bundle/bin/cs-mcp" ] || { echo "no bundle: run scripts/build.sh" >&2; exit 2; }
mkdir -p "$DATA/index" "$DATA/index-logs"

for task in "$@"; do
  dockerfile="$DATASET/$task/environment/Dockerfile"
  [ -f "$dockerfile" ] || { echo "$task: no $dockerfile" >&2; exit 2; }
  # The task image must be the Dockerfile's only content line, so the index matches the trial.
  if [ "$(grep -v -c -E '^\s*(#|$)' "$dockerfile")" != 1 ]; then
    echo "$task: Dockerfile is more than a FROM line; build the image first" >&2; exit 2
  fi
  image=$(awk '/^FROM /{print $2; exit}' "$dockerfile")
  docker pull -q "$image" >/dev/null
  workdir=$(docker image inspect --format '{{.Config.WorkingDir}}' "$image")
  [ -n "$workdir" ] || { echo "$task: image has no WorkingDir" >&2; exit 2; }
  head=$(docker run --rm --entrypoint git -w "$workdir" "$image" rev-parse HEAD)
  out="$DATA/index/$head"
  if [ -f "$out/.complete" ]; then echo "$task: index exists ($head)"; continue; fi
  rm -rf "$out.tmp" && mkdir -p "$out.tmp"
  log="$DATA/index-logs/$task.log"
  start=$(date +%s)
  # .codescout is the host dir; the container's other writes (.gitignore) are discarded with it.
  # The image runs as root, so the files are handed back to the host user afterwards.
  docker run --rm --cpus "$CPUS" --memory "$MEM" \
    -v "$DATA/bundle:/opt/cs:ro" -v "$out.tmp:$workdir/.codescout" \
    -w "$workdir" --entrypoint sh "$image" \
    -c "/opt/cs/bin/cs-mcp index -p '$workdir'; rc=\$?; chown -R $(id -u):$(id -g) '$workdir/.codescout'; exit \$rc" \
    > "$log" 2>&1
  secs=$(( $(date +%s) - start ))
  # The lock and the usage db belong to one run; the trial's server makes its own.
  rm -f "$out.tmp/write.lock" "$out.tmp/usage.db"
  printf '{"task":"%s","image":"%s","workdir":"%s","head":"%s","seconds":%d,"cpus":"%s","mem":"%s","codescout":"%s"}\n' \
    "$task" "$image" "$workdir" "$head" "$secs" "$CPUS" "$MEM" "$(cat "$DATA/bundle/codescout-commit.txt")" \
    > "$out.tmp/.complete"
  rm -rf "$out" && mv "$out.tmp" "$out"
  echo "$task: index $head in ${secs}s ($(du -sh "$out" | cut -f1))"
done
