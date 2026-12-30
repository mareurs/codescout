# Workflow & Config Tools

These tools manage the agent's working context: which project is active, whether it has been set up, how to run build and test commands, and how to inspect or change configuration.

## `onboarding`

**Purpose:** Perform initial project discovery — detect languages, list the top-level directory structure, create a default config file, and write a startup memory entry. Not an MCP tool: run it as a shell command through `run_command`.

**Flags:**

| Flag | Description |
|------|-------------|
| `-p, --project <DIR>` | Project root (defaults to the working directory) |
| `--repo-name <NAME>` | Set the repo name (lowercase letters, digits, hyphens) and write `.codescout/repo.toml`; answers with the repo-name block alone |

**Example:**

```sh
codescout onboard
codescout onboard --repo-name my-repo
```

**Output:**

```json
{
  "languages": ["rust", "toml", "markdown"],
  "top_level": [
    ".codescout/",
    ".git/",
    "Cargo.lock",
    "Cargo.toml",
    "docs/",
    "src/",
    "tests/"
  ],
  "config_created": true,
  "hardware": {
    "ollama_available": true,
    "ollama_host": "http://localhost:11434",
    "gpu": { "vendor": "nvidia", "name": "RTX 3080", "vram_mb": 10240 },
    "ram_gb": 32,
    "cpu_cores": 16
  },
  "model_options": [
    { "id": "ollama:nomic-embed-text", "dims": 768, "context_tokens": 8192,
      "reason": "fast, good general baseline", "available": true, "recommended": true },
    { "id": "ollama:bge-m3", "dims": 1024, "context_tokens": 8192,
      "reason": "best quality, slower indexing (~1.2 GB)", "available": true, "recommended": false },
    { "id": "local:JinaEmbeddingsV2BaseCode", "dims": 768, "context_tokens": 8192,
      "reason": "code-specific, no Ollama needed (~300 MB)", "available": true, "recommended": false }
  ],
  "instructions": "..."
}
```

`config_created` is `true` when `.codescout/project.toml` did not exist and was created by this call.
The `hardware` field reports what was detected (Ollama, GPU, RAM, CPU cores). The `model_options`
array contains exactly 3 ranked choices; `recommended: true` marks the one written to `project.toml`.
The `instructions` field contains a prompt — including a **Phase 0.5** model selection menu — that
guides the LLM through confirming or changing the embedding model before indexing begins.

**Tips:** Run `codescout onboard` once per project, the first time you work on it. It writes a memory entry under the topic `"onboarding"` with a summary of what it found. On subsequent sessions it detects previous onboarding and returns existing memories without re-running discovery.

### Workspace-aware onboarding

For [multi-project workspaces](../concepts/multi-project-workspace.md),
onboarding automatically detects all projects registered in `workspace.toml`
and generates per-project Navigation Strategy sections in the system prompt.
It also writes per-project memories and cross-project semantic search guidance.

Each project gets its own onboarding pass with language detection, entry point
discovery, and memory writing scoped to that project.

---

## `run_command`

**Purpose:** Run a shell command in the active project root. Short output is returned inline; large output is stored in a session buffer and returned as a `@cmd_*` handle that you can query in follow-up calls.

**Parameters:**

| Name | Type | Required | Default | Description |
|------|------|----------|---------|-------------|
| `command` | string | yes | — | Shell command to execute. May reference output buffer handles with `@cmd_*` syntax (e.g. `grep FAILED @cmd_a1b2`). Never prefix with `cd /abs/path &&` — already in the project root. |
| `cwd` | string | no | — | Subdirectory relative to project root to run the command in. Validated to stay within the project. |
| `timeout_secs` | integer | no | `60` | Max execution time in seconds. Ignored when `run_in_background` is true. |
| `acknowledge_risk` | boolean | no | `false` | Bypass the dangerous-command check directly. Prefer the `@ack_*` handle protocol — see below. |
| `run_in_background` | boolean | no | `false` | Spawn the command detached and return immediately with a log path. Use for long-running processes or commands that background subprocesses with `&`. |

**Example (run a test suite):**

```json
{ "command": "cargo test", "timeout_secs": 120 }
```

**Example (run from a subdirectory):**

```json
{ "command": "npm test", "cwd": "frontend" }
```

---

### Output shapes

#### Short output (< ~50 lines) — inline

```json
{
  "stdout": "running 42 tests\ntest result: ok. 42 passed; 0 failed",
  "stderr": "",
  "exit_code": 0
}
```

#### Large output — buffered

When output exceeds the inline threshold, the full content is stored in a session buffer and a smart summary is returned alongside the handle:

```json
{
  "output_id": "@cmd_a1b2c3",
  "exit_code": 1,
  "passed": 39,
  "failed": 3,
  "failures": ["test_foo", "test_bar", "test_baz"]
}
```

A long read of source (`sed -n`, `cat`, `head` or `tail` on source files, with nothing beside it but searches and `echo`) shows its first page in place of a summary. `stdout_shown` and `stdout_total` count the lines, and `hint` holds the `read_file` call for the rest.

Query the buffer in a follow-up call:

```json
{ "command": "grep 'FAILED\\|error' @cmd_a1b2c3" }
```

The `output_id` handle stays valid for the session (LRU, max 50 entries). Buffer queries can also use `sed -n 'N,Mp' @cmd_a1b2c3` to page through output.

#### Dangerous command — pending acknowledgement

In the default mode the built-in dangerous patterns are off. Under `CODESCOUT_GUARDS=strict`, commands matching them (e.g. `rm -rf`, `git reset --hard`) return a `pending_ack` handle instead of executing:

```json
{
  "pending_ack": "@ack_d4e5f6",
  "message": "Dangerous command detected: rm -rf target/",
  "command": "rm -rf target/"
}
```

Re-run with just the handle to confirm:

```json
{ "command": "@ack_d4e5f6" }
```

Handles expire at end of session. Alternatively, pass `acknowledge_risk: true` on the original call to skip the confirmation step.

#### Background command

```json
{
  "output_id": "@bg_9f3a1c07",
  "hint": "Process running. Output captured in @bg_9f3a1c07 -- use run_command(\"tail -50 @bg_9f3a1c07\") or grep/cat as needed.",
  "stdout": "...partial output so far..."
}
```

Monitor with `run_command("tail -50 @bg_9f3a1c07")` (substitute the actual `output_id`).

---

### Security

> See [Security & Permissions](../concepts/security.md) for the full permission model, including write sandboxing and the built-in credential deny list.

Shell execution is **on by default** (`shell_command_mode = "warn"`). To turn it off, set the mode to `"disabled"` in `.codescout/project.toml`:

```toml
[security]
shell_command_mode = "disabled"
```

| Value | Behaviour |
|-------|-----------|
| `"warn"` | Commands execute normally. This is the default. |
| `"unrestricted"` | Commands execute normally (alias for `warn`, no functional difference). |
| `"disabled"` | `run_command` is hidden from `list_tools`; any call that still arrives returns an error. |

Commands run under a POSIX shell on every platform: `sh -c` on Unix, Git Bash
`bash -c` on Windows. That is what makes the buffer-query tips below (`grep`,
`tail`) work identically everywhere — under the previous `cmd /C` those
binaries did not exist on Windows, so the documented workflow was unrunnable
there.

Windows therefore requires Git for Windows. codescout resolves the shell from
`CODESCOUT_BASH`, then `CLAUDE_CODE_GIT_BASH_PATH`, then the standard Git
install locations, then `PATH` — deliberately skipping `%SystemRoot%\System32`,
because on a WSL-enabled machine the `bash.exe` there is the WSL launcher, not
Git Bash, and selecting it would silently run every command in a different
filesystem namespace.

Paths in commands follow POSIX rules on both platforms: `\` is an escape
character, so write `C:/Users/...` (or quote it) rather than `C:\Users\...`.
Buffer refs (`@cmd_*`, `@file_*`, `@bg_*`) are substituted in the
forward-slash form automatically.

MSYS-form paths (`/c/Users/...`) also work on Windows, including as arguments
to native binaries such as `git.exe` — codescout leaves MSYS argument
conversion enabled and clears `MSYS_NO_PATHCONV` / `MSYS2_ARG_CONV_EXCL` from
the child environment so an exported value in the parent shell cannot change
how commands resolve.

---

**Tips:**

- **A pipe from an unbounded command into a filter is allowed in the foreground when its last stage is a terminal filter and no list follows its first pipe** (`grep`, `egrep`, `fgrep`, `rg`, `head`, `tail`, `sed`, `awk`, `cut`, `wc`, `sort`, `uniq`, `tr`), e.g. `cargo test 2>&1 | grep FAILED`. You get the filtered result plus `unfiltered_output`, a `@cmd_*` handle to the first command's stdout (up to 4 MiB; `unfiltered_truncated` marks a cut): query it with `grep FAILED @cmd_id` in a follow-up call. The `exit_code` is the filter's; `producer_exit_code` is the first command's own exit status, when it is a plain command and the run was not cut by a timeout (`cargo test 2>&1 | grep FAILED` returns `exit_code` 0 and `producer_exit_code` 101 for a failing run). With `CODESCOUT_GUARDS=strict`, other unbounded pipes are refused (`IL3 violation`) when the capture cannot be spliced in — for example a last stage that is not one of those filters, a `;`, `&&`, `||` or newline list, a comment or a heredoc after the first pipe (`cmd | tail -20; echo $?`, `cmd | grep X || true`), a nested or `|&` pipe, or a buffer ref. Then run the command bare and query the `@cmd_*` buffer. A pipe under `run_in_background` gets the same capture, up to where its filter stopped: its log holds the filter's output, the job's `jobs` entry and record name `unfiltered_output` once it ends, and the record also names `producer_exit_code`. A capture that the filter cut short (`grep -m1`, `head`) ends in the truncation marker. The default `permissive` skips this refusal: such a pipe runs untouched, with no `unfiltered_output`. On `timeout_secs` the process group is killed and, when the filter is provably pure, it is run on the partial capture and the result flagged `capture_incomplete`; otherwise `filter_not_run` says why. A timed-out filtered call can take up to `timeout_secs` + 5 s.
- For slow build steps (`cargo build`, full test suites), raise `timeout_secs` to at most 170, or use `run_in_background: true` for longer ones. Some clients cut a tool call after a fixed time (agy: 180 s, Codex: 300 s), and codescout refuses a foreground call from them that asks for more than 170 s or 250 s. Claude Code moves a long call to the background instead (Claude Code main agent: 120 s) and delivers the result when the call ends, so codescout does not refuse it. A call of its subagents stays in the foreground. The progress notifications that `run_command` sends every 3 s keep a long call alive in Claude Code, which aborts a call after 1800 s without progress.
- A command whose `cwd`, or whose opening `cd`, is a half-made git worktree is refused: a folder below `.worktrees/` or `.claude/worktrees/` with no working `.git` link, as a `git worktree add` cut by its timeout can leave. A command there can act on the main checkout above it. If the folder holds nobody's work, delete it and make the worktree again with `timeout_secs=170`, or pass `acknowledge_risk: true`.
- Use `cwd` to run commands in subdirectories rather than `cd subdir &&` prefixes.
- For commands that background subprocesses with `&`, use `run_in_background: true` — otherwise `run_command` will hang until timeout waiting for the shell to exit.

---

## `workspace`

Dispatched by `action`: `activate`, `status`, or `list_projects`.

**Purpose:** Switch the active project to a different directory. All subsequent tool calls operate relative to the new project root. Use `workspace(action: activate, path: ...)`.

**Parameters:**

| Name | Type | Required | Default | Description |
|------|------|----------|---------|-------------|
| `action` | string | yes | — | `"activate"` |
| `path` | string | yes | — | Path to the project root directory, or the id of a project of the current workspace |

**Example:**

```json
{ "action": "activate", "path": "/home/user/projects/my-service" }
```

**Output:** a short text, not JSON:

```text
activated my-service (rw) at /home/user/projects/my-service · moved: every caller
index: up_to_date
languages: rust
```

See [`workspace` Output](../concepts/activate-project-output-optimization.md) for each line.

The tool returns an error if the path does not exist or is not a directory.

**Writes:** An activated project is open for writing, whichever project it is. To look at another
project without moving there, pass `workspace: "<absolute path>"` on the call. See
[Compact Schemas & `workspace` Safety](../concepts/compact-schemas-and-activate-project-safety.md).

**Tips:** When working across multiple projects in a single session, call `workspace(action: activate)` to switch between them. After activating, run `codescout onboard` to see whether the new project has been set up. The server starts with no active project — you must call `workspace(action: activate)` (or have it activated via the `--project` CLI flag) before using any tool that requires a project context.

---
## `project_status`

Legacy alias for `workspace(action="status")`. The dedicated `project_status`
tool returns the same payload.

**Purpose:** Display the full state of the active project in one call: config, semantic index health, library registry, and memory staleness. Use `workspace(action: status)`. Its `index` block carries the index health that `codescout index --status` prints in full.

**Parameters:**

| Name | Type | Required | Default | Description |
|------|------|----------|---------|-------------|
| `action` | string | yes | — | `"status"` |
| `threshold` | number | no | — | When provided, includes drift data: minimum `avg_drift` to include (0.0–1.0) |
| `path` | string | no | — | SQL LIKE pattern to filter drift results by file path (e.g. `"src/tools/%"`) |
| `detail_level` | string | no | `"exploring"` | Drift output detail: `"full"` includes most-drifted chunk content |

**Example (basic):**

```json
{ "action": "status" }
```

**Example (with drift query):**

```json
{ "action": "status", "threshold": 0.2 }
```

**Output:**

```json
{
  "project_root": "/home/user/projects/my-service",
  "config": {
    "project": { "name": "my-service", "languages": ["rust", "toml"] },
    "embeddings": { "model": "ollama:mxbai-embed-large" }
  },
  "index": {
    "indexed": true,
    "files": 47,
    "chunks": 312,
    "model": "ollama:mxbai-embed-large",
    "last_updated": "2026-03-08T10:30:00Z",
    "git_sync": { "status": "up_to_date" }
  },
  "libraries": { "count": 2, "indexed": 1 },
  "memory_staleness": {
    "stale": ["architecture", "conventions/naming"],
    "fresh": ["onboarding", "gotchas"],
    "untracked": ["debugging/lsp-timeouts"]
  }
}
```

#### `memory_staleness` section

This section is always included. It categorises memory topics by anchor health:

| Key | Meaning |
|-----|---------|
| `stale` | Topics where anchored source files have changed since the memory was last written — the memory may be outdated |
| `fresh` | Topics whose anchored files match the stored hashes — memory is current |
| `untracked` | Topics with no anchor sidecars — staleness cannot be determined |

When topics appear in `stale`, review them and either change the memory (`action: "add"`, `"edit"` or `"write"`) or confirm it is still accurate and call `memory(action: "reviewed", topic: ...)` to clear the warning.

**Tips:**

- Use `workspace(action: status)` to verify which project is active and to check security settings before attempting shell commands or indexing.
- Pass `threshold: 0.1` after re-indexing to surface files that changed semantically — a whitespace reformat scores near `0.0`, a full function rewrite approaches `1.0`.
- If you need to change configuration, edit `.codescout/project.toml` directly — the config is re-read on each tool call, so changes take effect immediately without restarting the server.
- For full per-tool call stats with charts and time-window filtering, see the [Dashboard](../concepts/dashboard.md).

---

## Writing outside the project root

`edit_file`, `edit_code` and `create_file` reject paths outside the active project root by default. Such a call returns a `pending_ack` handle instead of an error; the content is kept on the server. Re-invoke the same tool with the handle as `path` to write the file and approve that directory until the project is next activated.

```json
{ "path": "@ack_a1b2c3" }
```

**Session scope.** The approval lasts for the current activation — any `workspace(action="activate", ...)` call, including to the same project, clears all approvals.

**Protected paths.** Sensitive locations such as `~/.ssh` and `~/.gnupg` are permanently blocked; no handle is minted for them.

**Overly broad paths are rejected.** A directory such as `/home/user` or `/` cannot be approved; the file must sit in a specific subdirectory.
