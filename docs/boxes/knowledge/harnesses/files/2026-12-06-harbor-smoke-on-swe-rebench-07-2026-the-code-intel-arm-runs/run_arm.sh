#!/usr/bin/env bash
# Run one arm of the bare vs code-intel comparison with Harbor's claude-code agent.
#
#   scripts/run_arm.sh <bare|code-intel> <job-name> <task> [<task>...]
#
# <task> is a task directory name under $DATASET (globs allowed, Harbor -i).
#
# Env:
#   CLAUDE_TOKEN_FILE  file holding a Claude Code OAuth token (required; read here, never
#                      put on a command line)
#   MODEL              default anthropic/claude-sonnet-5-5
#   K                  samples per task, default 1
#   N_CONCURRENT       default 2
#   BUDGET_USD         per-trial --max-budget-usd, default 5
#   DATASET            default $DATA/datasets/swe-rebench-07-2026
#   INDEX_DIR          pre-built indexes for the code-intel arm, default $DATA/index
#                      ($DATA/index-coderank: CodeRankEmbed through the cs-embed-relay container)
#   EXTRA              extra harbor flags (word-split)
#
# Both arms: web tools off (the upstream fix is public), bypassPermissions (Harbor's default),
# no plugins, no hooks, and ENABLE_TOOL_SEARCH=false: unset, Claude Code 2.1.337 runs tool
# search ("tst") and defers every MCP tool but search_by_description behind ToolSearch, which
# costs a request at each first use (in a daily profile the companion pins them). "false" is its
# "standard" mode: every tool loads up front, in both arms alike.
# The code-intel arm adds only the bundle mount and the MCP config (7 tools). The full arm adds
# every codescout tool and the codescout-companion plugin (see the case below).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
DATA=${DATA:-$(dirname "$here")}
arm=${1:?arm}; job=${2:?job name}; shift 2
[ $# -ge 1 ] || { echo "name at least one task" >&2; exit 2; }
: "${CLAUDE_TOKEN_FILE:?set CLAUDE_TOKEN_FILE}"
MODEL=${MODEL:-anthropic/claude-sonnet-5-5}
K=${K:-1}
N_CONCURRENT=${N_CONCURRENT:-2}
BUDGET_USD=${BUDGET_USD:-5}
DATASET=${DATASET:-$DATA/datasets/swe-rebench-07-2026}
INDEX_DIR=${INDEX_DIR:-$DATA/index}

CLAUDE_CODE_OAUTH_TOKEN=$(tr -d '[:space:]' < "$CLAUDE_TOKEN_FILE")
export CLAUDE_CODE_OAUTH_TOKEN CLAUDE_FORCE_OAUTH=1
# Harbor forwards ANTHROPIC_BASE_URL into the container. On this host it names the local
# llm-proxy (http://localhost:8082), which the container cannot reach (smoke-bare-1: ECONNREFUSED)
# and which may strip tools. The arms talk to the API directly.
unset ANTHROPIC_BASE_URL ANTHROPIC_API_KEY ANTHROPIC_AUTH_TOKEN

args=(run -p "$DATASET" -a claude-code -m "$MODEL" -k "$K" -n "$N_CONCURRENT"
      -o "$DATA/jobs" --job-name "$job" -y
      --ak disable_web_search=true --ak "max_budget_usd=$BUDGET_USD"
      # Unpinned, Harbor installs the latest Claude Code: screen2-bare-1 ran on 2.1.339 while the
      # first screen and the three pair jobs ran on 2.1.337. Pin it; CLAUDE_VERSION overrides.
      --ak "version=${CLAUDE_VERSION:-2.1.337}"
      --ae ENABLE_TOOL_SEARCH=false
      # Agent setup (apt-get nodejs npm, the Claude Code download) took 124-342 s against Harbor's
      # 360 s limit, and 4 of 90 screen trials hit it on a loaded host. Setup is outside the
      # measured run (cost and tokens come from agent_result), so a longer limit biases nothing.
      --agent-setup-timeout-multiplier 3)
for t in "$@"; do args+=(-i "$t"); done

case "$arm" in
  bare) ;;
  code-intel|full)
    [ -x "$DATA/bundle/bin/cs-mcp" ] || { echo "no bundle: run scripts/build.sh" >&2; exit 2; }
    mounts="{\"type\":\"bind\",\"source\":\"$DATA/bundle\",\"target\":\"/opt/cs\",\"read_only\":true}"
    # Pre-built indexes (scripts/prebuild_index.sh); cs-mcp picks the one of the task's HEAD.
    [ -d "$INDEX_DIR" ] && mounts+=",{\"type\":\"bind\",\"source\":\"$INDEX_DIR\",\"target\":\"/opt/cs-index\",\"read_only\":true}"
    if [ "$arm" = code-intel ]; then
      args+=(--mounts-json "[$mounts]" --mcp-config "$here/mcp-code-intel.json")
    else
      # The product as used daily: every codescout tool, and the codescout-companion plugin (its
      # hooks, its mod with the tool guards and redirects, its skills), pinned by plugin.sh.
      plugin="$DATA/plugins/codescout-companion"
      [ -f "$plugin/plugin-commit.txt" ] || { echo "no plugin copy: run scripts/plugin.sh" >&2; exit 2; }
      [ -x "$DATA/bundle/hookbin/node" ] || { echo "bundle has no hookbin: run scripts/build.sh" >&2; exit 2; }
      mounts+=",{\"type\":\"bind\",\"source\":\"$plugin\",\"target\":\"/opt/plugins/codescout-companion\",\"read_only\":true}"
      # Harbor passes --ae as is, with no ${PATH} expansion, so this replaces the image's PATH: hookbin
      # (node and codescout for the hooks), then the union of the task images' own PATHs (Python:
      # /usr/local/bin first; Rust: the cargo directories first; read with docker run ... echo $PATH).
      args+=(--mounts-json "[$mounts]" --mcp-config "$here/mcp-full.json"
             --ae CLAUDE_CODE_PLUGIN_DIRS=/opt/plugins/codescout-companion
             --ae "PATH=${FULL_PATH:-/opt/cs/hookbin:/usr/local/cargo/bin:/root/.cargo/bin:/workspace/.cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin}")
    fi ;;
  *) echo "unknown arm: $arm (bare|code-intel|full)" >&2; exit 2 ;;
esac
# shellcheck disable=SC2086
exec harbor "${args[@]}" ${EXTRA:-}
