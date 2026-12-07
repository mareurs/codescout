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
# Env: CPUS (default 8), MEM (default 24g), DATASET (default $DATA/datasets/swe-rebench-07-2026),
# INDEX_DIR (default $DATA/index). If $INDEX_DIR/embed.env exists, the build runs with it
# (docker --env-file): the embedder the index is built with, e.g. the CodeRankEmbed server through
# the host relay. cs-mcp sources the same file in the trial, so queries use the same model.
# Without it, the bundled local model (local:AllMiniLML6V2Q) runs on the CPU.
# A task whose index exists is skipped. Each build writes ${INDEX_DIR}-logs/<task>.log.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
DATA=${DATA:-$(dirname "$here")}
DATASET=${DATASET:-$DATA/datasets/swe-rebench-07-2026}
CPUS=${CPUS:-8}
MEM=${MEM:-24g}
INDEX_DIR=${INDEX_DIR:-$DATA/index}
envfile=()
[ -f "$INDEX_DIR/embed.env" ] && envfile=(--env-file "$INDEX_DIR/embed.env")
[ -x "$DATA/bundle/bin/cs-mcp" ] || { echo "no bundle: run scripts/build.sh" >&2; exit 2; }
mkdir -p "$INDEX_DIR" "${INDEX_DIR}-logs"
failed=0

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
  out="$INDEX_DIR/$head"
  if [ -f "$out/.complete" ]; then echo "$task: index exists ($head)"; continue; fi
  rm -rf "$out.tmp" && mkdir -p "$out.tmp"
  log="${INDEX_DIR}-logs/$task.log"
  start=$(date +%s)
  # .codescout is the host dir; the container's other writes (.gitignore) are discarded with it.
  # The image runs as root, so the files are handed back to the host user afterwards.
  # A failed build (an OOM kill, a crash) gets no .complete; the batch goes on to the next task.
  rc=0
  docker run --rm --cpus "$CPUS" --memory "$MEM" "${envfile[@]}" \
    -v "$DATA/bundle:/opt/cs:ro" -v "$out.tmp:$workdir/.codescout" \
    -w "$workdir" --entrypoint sh "$image" \
    -c "/opt/cs/bin/cs-mcp index -p '$workdir'; rc=\$?; chown -R $(id -u):$(id -g) '$workdir/.codescout'; exit \$rc" \
    > "$log" 2>&1 || rc=$?
  secs=$(( $(date +%s) - start ))
  if [ "$rc" != 0 ]; then
    echo "$task: index FAILED rc=$rc after ${secs}s, see $log" >&2; failed=$((failed + 1)); continue
  fi
  # `index` exits 0 when the embedder fails for some chunks: it skips them and records the count.
  # An index with holes is not the index the arm claims (a host suspend restarted the embedding
  # server mid-build and left 230 of codex-lb's chunks out), so it is refused, not completed.
  skipped=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("last_sync_skipped_count", -1))' \
    "$out.tmp/index-state.json" 2>/dev/null || echo -1)
  if [ "$skipped" != 0 ]; then
    echo "$task: index FAILED, $skipped chunk(s) skipped (-1: no index-state.json), see $log" >&2
    failed=$((failed + 1)); continue
  fi
  # The lock and the usage db belong to one run; the trial's server makes its own.
  rm -f "$out.tmp/write.lock" "$out.tmp/usage.db"
  printf '{"task":"%s","image":"%s","workdir":"%s","head":"%s","seconds":%d,"cpus":"%s","mem":"%s","codescout":"%s"}\n' \
    "$task" "$image" "$workdir" "$head" "$secs" "$CPUS" "$MEM" "$(cat "$DATA/bundle/codescout-commit.txt")" \
    > "$out.tmp/.complete"
  rm -rf "$out" && mv "$out.tmp" "$out"
  echo "$task: index $head in ${secs}s ($(du -sh "$out" | cut -f1))"
done
[ "$failed" = 0 ] || { echo "$failed task(s) failed" >&2; exit 1; }
