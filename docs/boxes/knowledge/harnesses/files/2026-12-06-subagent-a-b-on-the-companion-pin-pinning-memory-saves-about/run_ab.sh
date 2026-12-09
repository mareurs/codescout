#!/usr/bin/env bash
# Subagent A/B on the companion PIN list: arm "pin" (memory, tree pinned) vs "unpin".
# Each run: one headless main agent dispatches one general-purpose subagent with a task.
# Requests pass through the capture proxy on :8098, so the subagent's tool calls are recorded.
set -u
S=/home/marius/.cache/cc-tmp/claude-1000/s/012825479895/scratchpad/ab
N=${N:-5}
MEM='Read the codescout project memory topic research/harder-task-benchmarks-20261104 and report the heading of its first section, verbatim.'
TREE='How many .md files are directly inside the folder docs/boxes/harnesses/harnesses/ of this repository? Reply with the number only.'
mkdir -p "$S/runs"
cd /home/marius/work/claude/codescout || exit 1
for i in $(seq 1 "$N"); do
  for variant in ${VARIANTS:-brief verbatim}; do
  for task in mem tree; do
    if [ $((i % 2)) -eq 1 ]; then arms="pin unpin"; else arms="unpin pin"; fi
    for arm in $arms; do
      [ "$task" = mem ] && T=$MEM || T=$TREE
      out="$S/runs/$task-$arm-$variant-$i.json"
      if [ "$variant" = verbatim ]; then
        MAIN="Call the Agent tool exactly once with subagent_type general-purpose. Its prompt must be the text between <task> and </task>, copied exactly, character for character, with nothing added or removed: <task>$T</task> When it returns, reply with its answer verbatim and nothing else."
      else
        MAIN="Call the Agent tool exactly once with subagent_type general-purpose and this prompt: $T When it returns, reply with its answer verbatim and nothing else."
      fi
      CLAUDE_CONFIG_DIR=/home/marius/.claude-kat timeout 600 claude -p \
        "$MAIN" \
        --allowedTools Agent --output-format json --plugin-dir "$S/$arm" \
        --settings '{"enabledPlugins":{"codescout-companion@sdd-misc-plugins":false},"env":{"ANTHROPIC_BASE_URL":"http://localhost:8098"}}' \
        < /dev/null > "$out" 2> "$out.err"
      echo "$(date +%T) $variant $task $arm $i exit=$? $(jq -r '.[-1].session_id // "?"' "$out" 2>/dev/null)"
    done
  done
  done
done
echo ALL DONE
