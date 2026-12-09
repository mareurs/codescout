# Harbor kit: bare Claude Code against Claude Code + codescout (code-intel, full)

The runner is Harbor (`uv tool install harbor`; 0.28.0 on 2026-12-06), the harness that the
HarnessTax and Terminal-Bench studies use. Harbor runs Claude Code inside each task's own
container and grades the trial with the task's verifier. The arms differ only in flags and
read-only mounts:

- `bare`: Claude Code alone.
- `code-intel`: plus 7 codescout tools (`--only-tool`), with no plugin.
- `full`: plus every codescout tool and the codescout-companion plugin (hooks, mod, skills): the
  product as used daily. See "The full arm".

| File | What it does |
|---|---|
| `bundle.Dockerfile` | Builds a portable bundle: codescout (`--features local-embed`, built on Debian 12 with the `__isoc23_*` shim and an rpath to `lib/`), rust-analyzer, node, pyright, and their non-glibc libraries. |
| `build.sh [<commit>]` | Builds the bundle from a clean clone of a codescout commit into `$DATA/bundle`, then adds the default embedding model, `cs-mcp`, its link `bin/codescout-mcp`, and `hookbin/` (`node` and `codescout` for the full arm's hooks). About 3 minutes. |
| `cs-mcp` | The MCP command in the container. It sets `PATH` and a writable `FASTEMBED_CACHE_DIR`, because Harbor's MCP config drops `env`; copies the pre-built index of the repository's `HEAD`; sources `/opt/cs-index/embed.env` when the index store has one. |
| `mcp-code-intel.json` | The MCP config of the code-intel arm: `codescout start` with `--only-tool` for `read_file`, `symbols`, `references`, `symbol_at`, `call_graph`, `edit_code`, `search_by_description`. |
| `mcp-full.json` | The MCP config of the full arm: `codescout-mcp start`, every tool. |
| `plugin.sh [<commit>]` | Pins a copy of codescout-companion for the full arm: `git archive` of a claude-plugins commit (default `HEAD`) into `$DATA/plugins/codescout-companion`, plus its `node_modules` and `plugin-commit.txt`. |
| `run_arm.sh <bare\|code-intel\|full> <job> <task>...` | Runs one arm. Env: `CLAUDE_TOKEN_FILE` (required), `CLAUDE_VERSION` (default 2.1.337), `MODEL`, `K`, `N_CONCURRENT`, `BUDGET_USD`, `DATASET`, `INDEX_DIR`, `EXTRA`. |
| `prebuild_index.sh <task>...` | Builds each task's semantic index on the host, in the task's own image and path, into `$INDEX_DIR/<git HEAD>/` (default `$DATA/index`). Env: `CPUS` (8), `MEM` (24g), `INDEX_DIR`. A build that fails or skips any chunk is reported `FAILED` and gets no `.complete`. |
| `summarize.py <jobs dir>` | One JSON row per trial: reward (or `EXC:<type>`), cost, tokens, tool calls by name from Claude Code's own session log. |
| `analyze_pair.py <rows.jsonl>` | The verdict of the paired run by its plan: per-task cost ratios and pass-rate differences against bare, bootstrap over tasks (95%, seed 7), the kill / keep / inconclusive rule, and the per-arm table. Input: the `summarize.py` rows of the arm jobs. |

## Layout

`$DATA` is the parent of `scripts/` (here `/home/marius/work/claude/harbor-eval-data`):
`datasets/` (from `harbor datasets download <name>`), `bundle/`, `jobs/`, `build/`.

## Steps

```bash
cd $DATA/datasets && harbor datasets download ibragim-badertdinov/swe-rebench-07-2026
scripts/build.sh                       # bundle from codescout HEAD
# CodeRankEmbed on the GPU server (see "Embedder"); wrap every long job in a sleep inhibitor
INDEX_DIR=$DATA/index-coderank CPUS=8 MEM=20g systemd-inhibit --what=sleep:idle --mode=block \
  scripts/prebuild_index.sh agno-agi__agno-8148
CLAUDE_TOKEN_FILE=~/.config/s5/token scripts/run_arm.sh bare       smoke-bare agno-agi__agno-8148
CLAUDE_TOKEN_FILE=~/.config/s5/token INDEX_DIR=$DATA/index-coderank \
  scripts/run_arm.sh code-intel smoke-ci agno-agi__agno-8148
scripts/plugin.sh                      # the full arm only
CLAUDE_TOKEN_FILE=~/.config/s5/token INDEX_DIR=$DATA/index-coderank \
  scripts/run_arm.sh full smoke-full agno-agi__agno-8148
python3 -I scripts/summarize.py jobs
```

## What every arm shares (and why)

- `--ak disable_web_search=true`: the upstream fix of every task is public.
- `--ae ENABLE_TOOL_SEARCH=false`: unset, Claude Code 2.1.337 defers every MCP tool but
  `search_by_description` behind ToolSearch (mode "tst"), which costs a request at first use. In a
  daily profile the codescout-companion mod pins them. "false" loads every tool up front.
- `ANTHROPIC_BASE_URL` unset: Harbor forwards it, and on this host it names the local llm-proxy,
  which the container cannot reach.
- No plugins and no hooks in `bare` and `code-intel`: the companion's guards are off there.
- Harbor's default `--permission-mode=bypassPermissions`; `--max-budget-usd` from `BUDGET_USD`.

## The full arm

The full arm tests codescout as a user runs it: every tool, and codescout-companion with its
shell hooks (`hooks/hooks.json`: SessionStart, Stop and others), its mod (`hooks/register.ts`: the
guards that turn native Grep, Glob, Read, Bash, Edit and Write calls to codescout tools, and the
"IN THIS PROJECT call the codescout tool" advice on each native tool), and its skills.

- Harbor's `claude-code` agent has no `--plugin-dir` option, so `run_arm.sh` sets
  `CLAUDE_CODE_PLUGIN_DIRS=/opt/plugins/codescout-companion`. Claude Code 2.1.337 loads the
  hooks, the mod and the skills from it in `--print` mode.
- The plugin copy comes from `plugin.sh`, never from the live checkout, and is mounted read-only.
  Its commit is in `plugin-commit.txt`; quote it with any result.
- The hooks run `node` and `codescout`, and no task image has node. `PATH` starts with
  `/opt/cs/hookbin`, which holds only those two, so the agent's own tools resolve as in the other
  arms. Harbor passes `--ae` as is, with no `${PATH}` expansion, so `run_arm.sh` writes the whole
  `PATH` (`FULL_PATH` overrides it).
- The MCP command is `/opt/cs/bin/codescout-mcp`, a link to `cs-mcp`. The companion finds the
  codescout server by `/codescout/` on its command and args, not on its key; with `cs-mcp` its
  SessionStart guidance stays empty (smoke-full-1). Bug:
  `2026-12-07-companion-session-start-stays-silent-when-the-codescout-mcp` (quality/bugs).
- The SessionStart guidance is what a new user gets: it asks for `workspace(activate)` and
  `onboarding()` first. The arm keeps it as is. In smoke-full-2 the agent called neither.
- The index, the embedder, `ENABLE_TOOL_SEARCH=false` and the budget are the same as in the
  code-intel arm.

## Embedder

The index and the agent's queries must use the same model, so the model is a property of the
index store: `$INDEX_DIR/embed.env` goes to the build container (`--env-file`) and `cs-mcp`
sources it in the trial. No `embed.env`: the bundle's local model `local:AllMiniLML6V2Q` on the
CPU. `$DATA/index-coderank/embed.env` selects CodeRankEmbed (the daily setup of this host):

```
CODESCOUT_EMBEDDING_URL=http://172.17.0.1:48091
CODESCOUT_EMBEDDING_MODEL=CodeRankEmbed
CODESCOUT_EMBEDDER_MODEL_NAME=CodeRankEmbed-Q4_K_M.gguf
CODESCOUT_EMBEDDING_DIM=768
CODESCOUT_VECTOR_BACKEND=sqlite-vec
```

The server (`codescout-dense-amd`, llama.cpp on ROCm, `--parallel 16`) listens on `127.0.0.1:48081`
only, and ufw drops container-to-host traffic. The relay container reaches it through Docker's
NAT, which ufw does not filter, and listens only on the `docker0` address:

```bash
docker run -d --name cs-embed-relay --restart unless-stopped \
  --network codescout-retrieval_retrieval_net -p 172.17.0.1:48091:48091 \
  alpine/socat TCP-LISTEN:48091,fork,reuseaddr TCP:codescout-dense-amd:8080
```

The bundle needs no `local-embed` for this path: `remote-embed` is a default feature, and without
`server-stack` the vector backend is sqlite-vec.

## Known limits

- The host must stay awake. An idle suspend (KDE, 2026-12-06 19:55 to 07:32) froze every job:
  Harbor then saw 11.6 hours pass (`AgentTimeoutError` on two trials, a lost container on a third),
  and the GPU server restarted at the resume, so three index builds skipped about 230 chunks each
  and still exited 0. Run long jobs under `systemd-inhibit --what=sleep:idle --mode=block`, and
  re-run any trial whose time span crosses a suspend (`journalctl | grep 'PM: suspend'`).

- `search_by_description` needs an index, and the arm withholds the `index` tool. A build in the
  trial is not possible for a large repository (agno, 4,684 files: killed after 1,047 s at
  1 CPU / 4 GB; 1,273 s at 8 CPUs / 16 GB; 792 s at 16 CPUs / 24 GB). So `prebuild_index.sh`
  builds it on the host, `run_arm.sh` mounts `$DATA/index` at `/opt/cs-index`, and `cs-mcp`
  copies the index of the repository's `HEAD` into `.codescout` before the server starts. The
  arm's cost does not include the index build: say so in any write-up.
- A bundle older than codescout `792a4b672` appends 8 lines to the repository's tracked
  `.gitignore`, and the agent sees it (smoke-ci-2 spent 2 calls on `git diff` / `git checkout
  .gitignore`). Build the bundle at `792a4b672` or later (these lines go to `.git/info/exclude`).
- Task containers get 1 CPU and 4 GB (`task.toml`), so a language server is slow on a cold start
  (pyright `references`: 13 s on agno).
- The bundle needs glibc 2.36 or newer in the task image (Debian 12 base).
