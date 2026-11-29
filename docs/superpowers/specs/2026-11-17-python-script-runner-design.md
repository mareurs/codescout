---
id: b2b59212e0646e0b
kind: spec
status: active
title: 'Python script runner (`codescout py`): design'
tags:
- scripting
- cli
- tool-surface
- ledgers
topic: python script runner
anchors:
- src/cli/py/run.rs#run_script sha256:d3a8f749a1fee397793a6e19f85b86af377067afb9fbd04d532f0b1a71dec16c
- src/cli/py/env.rs#expected_stamp sha256:d8466465bf5b4411a8bd65af9d1faf32272a2557e4bb0aa5563a75269bf936ee
- src/cli/py/env.rs#project_key sha256:4ba2fe7912614add934f5763043661a28ef9d22b7392f41e8fbcbc57af1859e3
- src/cli/call.rs#run_tool sha256:63114232ebf3fae37093c75fd4eb5013d9d1b9e5506b5c98f1f9392d99c2e5b9
- src/tools/invocation_context.rs#apply_to_shell sha256:eadf4dba01b054ba5a28fb13c13827856110130d1abe71506da96d8e2cbcd355
---

# Python script runner (`codescout py`): design

**Status:** built on branch `feat/script-runner-20261117` (2026-11-18), not yet merged into `experiments`. The design below is the approved one; the last section, "Amendments from the build and its reviews", records where the built system differs from it, and it wins where they disagree.
**Date:** 2026-11-17.
**Source of the idea:** a video transcript on "code mode" (operator's file `DRNbxPk9Ab8.txt`, outside the repo). Its numbers (30% cost saving, Terminal Bench scores) are the author's claims. This design does not depend on them.

## Intent

An agent composes codescout operations in code. Intermediate results stay in the script and do not enter the context window. Only what the script prints comes back.

The first consumer is ledger work: lifecycle collections, entries, the document catalog. Today the agent reaches these through many separate `doc` and `librarian` actions, one call per step.

The operator's words (2026-11-17): simplify the tool surface, and give the agent the freedom to do this work "more easily, more efficiently and without friction". It must work in Codex and without the Claude Code code mode. codescout should bring "a sort of sandbox: not really a sandbox, but a Python venv in `.codescout` where it can install dependencies itself", and "an easy way to execute scripts, through codescout, with the setup done once".

## Two projects, in this order

1. **This design:** the runner, the environment and the helper module.
2. **Later, not designed here:** remove ledger actions from the MCP surface. It starts only after a measurement shows that agents use the script path. It needs its own design.

## Goals

- **G1.** One command runs a Python script in a ready environment. The first run does the setup. A later run does no setup work beyond one cheap check.
- **G2.** The agent adds a dependency with one command. A committed file records it. Another worktree or machine rebuilds an environment with the same declared dependencies from that file. A version is fixed only when the agent writes it (`polars==1.2.0`); the design adds no lock file.
- **G3.** A helper module named `codescout` gives every action of the MCP `doc` tool as a Python function that returns parsed JSON.
- **G4.** It works in Claude Code (with or without code mode) and in Codex. It needs a shell and the `codescout` binary, nothing else from the harness.
- **G5.** It adds no new MCP tool. Any byte it adds to `tools/list` is measured and funded (see § Teaching surface).
- **G6.** Every write goes through the existing CLI write path and the project write lock.

## Non-goals

- Isolation. This is not a security sandbox. A script has the user's full rights.
- A persistent Python session whose variables live between calls (approach C below).
- Removing any MCP action (project 2).
- Code intelligence as functions (`symbols`, `references`, `call_graph`). The CLI does not have these verbs. The module wraps only what the CLI has.
- Languages other than Python.
- Changing the existing `codescout doc <verb>` commands. They stay for people and for hooks. Their missing audit-verb stamp is a separate bug (see § References).

## Anti-goals

These make the work a failure even if it runs.

- A second write path: a module function that writes a catalogued file itself.
- A module that can disagree with the binary that runs it.
- Setup work, or a network call, on every run.
- A venv that git reports as untracked, or that makes `git worktree remove` refuse.
- A gate test that needs the network.

## Constraints (each one read or run on 2026-11-17)

- **`codescout` is not on `PATH` inside `run_command`.** `codescout doc --help` through `run_command` returned exit 127, `sh: line 1: codescout: command not found`. `~/.cargo/bin/codescout` is a symlink to `target/release/codescout`, and `~/.cargo/bin` is not in that `PATH`. The companion hooks solve the same problem with `resolveCodescoutBinary` (`../claude-plugins/codescout-companion/hooks/lib.mjs`).
- **`.codescout/` has no blanket ignore rule.** Each generated file has its own rule in `.gitignore`. The test `every_root_codescout_ignore_rule_has_its_crates_twin` (`tests/hook_config.rs`) requires a `crates/*/` twin for each root rule.
- **The CLI has some of the verbs, not the ledger ones.** `codescout doc` has `find`, `get`, `graph`, `state-at`, `create`, `update`, `move`, `link`, `event`, `augment`, `refresh` (`src/cli/doc.rs`). `CommonOpts` gives every verb `--project`, `--json` and `--no-color` (`src/cli/mod.rs`). `hot-view`, `trackers` and `doctor` are separate subcommands. The MCP `doc` tool also has `append_entry`, `update_entry`, `delete`, `graft` and `rekey_prefix`, and its `create` takes `collection` (`Artifact::call`, `src/librarian/tools/artifact.rs:537`). The CLI has none of these: a grep for `collection|append_entry|update_entry` in `src/cli/doc.rs` finds nothing. *(Corrected after the builder check: the first draft said the CLI had the ledger verbs.)*
- **A CLI verb skips three guards of the MCP tool.** `run_create` calls `librarian::tools::create::call` directly (`src/cli/doc.rs:497`). `Artifact::call` does three things before and after that dispatch: `refuse_dry_run`, the `doc.<action>` audit-verb stamp, and `name_the_target`.
- **`--json` output is an envelope, and only on success.** `doc find --json` prints an object with `count`, `items`, `scope` and `hints`. An item has `id`, `kind`, `status`, `title`, `abs_path` and `updated_at`, and no `tags` (run today). The default `--limit` is 50; a cut shows only as `hints.more_in_scope`. On failure a `doc` verb exits 1 with empty stdout, and stderr mixes the `Error:` line with tracing lines (builder check, run on `doc get` with an unknown id; I did not repeat that run). `hot-view` differs: exit 2 with a JSON object on stdout.
- **Three resolvers answer "which root?" differently.** The librarian's `CurrentProject` takes the cwd or `--project` as given. The write lock takes the nearest directory with `.codescout/project.toml`, up to the git root (`lock_root_for`, `src/cli/write_lock.rs:32`). `hot-view` takes the git root. (The first and third are from the builder check; I read only the second.)
- **The formatter path sanitises the child environment.** `trusted_formatter::verify` refuses a `PATH` entry inside the checkout, and `apply_environment` rebuilds `PATH` from the server's own environment (`src/tools/trusted_formatter.rs`; from the builder check, not read by me).
- **The CLI takes the write lock itself.** `write_lock::take` waits up to `security.write_lock_timeout_secs` for `<root>/.codescout/write.lock`, and a refusal names the holder (`src/cli/write_lock.rs`). The `run_command` schema says its `effect` argument is "Telemetry only; takes no lock". So a CLI child of `run_command` should be able to write. **Not run:** I did not execute a write from a script.
- **One command per CLI process.** `open_ctx` sets an environment variable and its comment says a long-running context "must change" this (`src/cli/mod.rs`). This supports a short-lived runner and counts against approach C.
- **`run_command` has a default timeout of 30 seconds.** A first run that installs packages can pass it.
- **The tool surface is full.** `TOOL_SURFACE_CHAR_BUDGET` is 57,664 (`src/server.rs`). Memory `tracker-lifecycle-parked-items` reports 65 characters of headroom on 2026-11-14. Not measured again today.
- **This machine has `uv 0.9.18` and Python 3.14.10.** No other machine was checked. Windows was not checked.

## Approaches

**A. Thin runner.** `codescout py` makes the venv and runs the script. The script calls the CLI with `subprocess` itself. Least code. Each script repeats the same subprocess and JSON code, so the agent pays tokens for it every time.

**B. Runner plus an embedded helper module. PICKED by the operator on 2026-11-17.** Approach A, plus a small Python module that the binary carries and writes into the venv. The module turns CLI verbs into functions. It gives the "tools as functions" shape without a process to keep alive. Cost: one module to maintain, and one test that keeps it in step with the CLI verbs.

**C. Persistent session.** One Python process lives for the whole agent session, and variables survive between calls. Most powerful. It needs a process lifecycle: start, stop, state after a compaction, cleanup when the session dies. Memory `research/managed-agents-interfaces-20261115` calls such state a "pet". Rejected for now. Approach B does not block it: a later session would reuse the venv and the module.

## The design

### 1. Commands

| Command | Effect |
|---|---|
| `codescout py <script.py> [args…]` | Run a script file. |
| `codescout py -` | Run the script that arrives on stdin. |
| `codescout py add <package>…` | Install packages and record them in the manifest. |
| `codescout py sync` | Rebuild the environment so that it matches the manifest. |
| `codescout py status [--json]` | Report the venv path, the Python version, the installer in use and whether the environment matches the manifest. |

Every form accepts `--project <dir>`, with the same meaning as on the other subcommands. Running a script is the default and needs no keyword. The exact `clap` shape is the builder's choice.

Example of one call from an agent:

```
codescout py - <<'EOF'
from codescout import doc
bugs = list(doc.find_iter(kind="bug", status="open"))
print(len(bugs), "open bugs;", sum(1 for b in bugs if "lifecycle" in b["title"]), "name lifecycle in the title")
EOF
```

Only the printed line returns to the context.

### 2. Layout under `.codescout/`

| Path | Committed? | Content |
|---|---|---|
| `.codescout/venv/` | no (it ignores itself, see below) | The virtual environment, the helper module and a stamp file. |
| `.codescout/py/requirements.txt` | yes | The manifest: the declared dependencies, one per line. |
| `.codescout/scripts/` | yes | Scripts worth keeping. A one-off script arrives on stdin and is not stored. |

- **Which `.codescout/`:** the one of the write-lock root (`lock_root_for`): the nearest directory with `.codescout/project.toml`, up to the git root. The environment and the write lock then belong to the same project. A git worktree is its own git root, so each worktree has its own venv. *(My call.)*
- **Ignoring:** setup writes a `.gitignore` that holds `*` inside `.codescout/venv/`, and keeps the setup lock file inside that directory. The feature then works in any repository that codescout serves, with no rule in that repository's `.gitignore` and no twin rule here. The codebase has this pattern already (`write_self_ignore`, named by the builder check; the plan must read it).
- **Known gap, not fixed here:** a server activated at a crate that has its own `.codescout/` but no `project.toml` locks a different file from the CLI (`src/cli/write_lock.rs:8-14` documents it). The lock test of this design covers the root layout only.

### 3. Setup, done lazily and once

- A run compares a **stamp** inside the venv with a hash of three things: the manifest content, the text of the embedded helper module, and the Python version. The binary's version is not used: `CARGO_PKG_VERSION` stays `0.15.0` across builds, so it would not notice a changed module. Equal means run now. This check reads local files only.
- Not equal, or no venv, means: create the venv, install the manifest, write the helper module, then write the stamp **last**. A setup that fails leaves no stamp, so the next run repeats it.
- Setup progress goes to stderr. Stdout belongs to the script.
- Two processes can start a first run together (two sessions share a checkout here). Setup therefore holds a lock of its own. It must not be the project write lock: a slow package install must not block ledger writes.
- **Installer:** `uv` when it is on `PATH`, otherwise `python3 -m venv` with `pip`. `codescout py status` says which one is in use. *(My call. Confidence medium: it gives two paths to test. The alternative is to require `uv`.)*

### 4. Running the script

- The runner starts the venv's interpreter with the script, and passes stdin, stdout, stderr, the arguments and the working directory through unchanged.
- It sets two variables for the helper module: `CODESCOUT_BIN` (the absolute path of the runner's own executable; when the file was rebuilt in place, the path without the ` (deleted)` suffix, as `resolve_mux_binary` in `src/lsp/manager.rs` already does) and `CODESCOUT_PROJECT` (the resolved project root).
- The script's exit code is the command's exit code. When the runner itself fails (no Python, setup failed, lock timeout), it uses one documented exit code that a script is unlikely to use, and prefixes the stderr line with `codescout py:`. The number is the builder's choice.

### 5. The generic door `codescout call`, and the helper module

**Decided by the operator on 2026-11-17**, after the builder check showed that the CLI has no entry or collection verbs.

#### The door

```
codescout call doc '{"action":"append_entry","id":"…","title":"…"}'
codescout call doc -            # the JSON object arrives on stdin
codescout call doc @args.json   # or from a file
codescout call doc --schema     # print the tool's input schema
```

- It takes the same JSON object as the MCP tool and passes it to the tool's own `call` (`Artifact::call`, `src/librarian/tools/artifact.rs:537`). A script therefore has all 18 `doc` actions, with the guards of the MCP path: `refuse_dry_run`, the `doc.<action>` audit-verb stamp and `name_the_target`.
- **Which tools:** `doc` only in this version, through an allow-list of one name. Another tool joins by one more name, after someone has checked that it runs on the context that `open_ctx` builds.
- **Write lock:** the door takes the project write lock when `Tool::is_write(input)` is true. It is the same predicate the server uses (`CodeScoutServer::is_write_call`, `src/server.rs:619`), so the two paths cannot disagree about what a write is.
- **Output:** one JSON value on stdout. Success prints the tool's result unchanged and exits 0. Failure prints one JSON object with `ok: false`, `error` and, for a recoverable error, `hint`, and exits 1. Tracing stays on stderr. This gives a script a structured error, which the `doc <verb>` commands do not give.
- `--schema` exists for project 2: when the MCP action is gone from `tools/list`, an agent still needs a place to read the arguments.
- `--project` has the same meaning as on the other subcommands.

#### The module

- Standard library only. It is a file inside the binary (`include_str!`), written into the venv during setup. It is not installed from a package index. The stamp includes the module's text, so a binary with a changed module rewrites it.
- One function per advertised `doc` action, for example `doc.find(**args)`, `doc.get(**args)`, `doc.create(**args)`, `doc.append_entry(**args)`, `doc.update_entry(**args)`. Each one sends `{"action": <name>, **args}` through `codescout call doc -`. The arguments are the MCP tool's arguments, passed through unchanged, so a function cannot drift from its action.
- `hot_view(key)` calls `codescout hot-view <key> --json`. `run(*argv)` calls any other subcommand and returns parsed JSON.
- **Return contract:** a function returns the tool's JSON unchanged, envelope included. Nothing is unwrapped, so a script sees `hints` and can tell a capped result. One helper, `doc.find_iter(**filters)`, pages with `offset` until no row is left and yields the items.
- **Failure contract:** a failed call raises `CodescoutError` with `exit_code`, `error`, `hint` and the raw `stderr`.
- **Step-lock:** a Rust test fails when `advertised_actions()` names an action and the module has no function for it. The mechanism is the builder's choice.
- The module writes no file. Every write is a `codescout call`, so it takes the write lock and passes the same guards as an MCP call (G6).

### 6. Making `codescout` reachable in `run_command`

Requirement: inside `run_command`, the word `codescout` resolves to the file at the path the server was started from. After a rebuild in place, that is the new build; the release flow here already ends with `/mcp`. Today the word resolves to nothing.

- Candidate mechanism: `run_command` puts a directory that holds only a link to its own executable at the front of the child's `PATH`.
- Do not put the executable's own directory on `PATH`: that is `target/release/` here, and it would expose every other binary built there.
- The link directory is outside the checkout (a user cache directory). A directory under `.codescout/` is the "tool inside the checkout" case that `trusted_formatter::verify` refuses.
- The `PATH` change happens before the formatter sanitiser runs, so the sanitised formatter environment stays as `native_formatter_sanitizes_the_actual_shell_environment` pins it.
- Spawn sites to cover (from the builder check): foreground, background, the filter replay and interactive, in `src/tools/run_command/inner.rs` and `interactive.rs`.
- Outside `run_command` (a harness's own shell, a hook), the caller must have the binary on `PATH` or use an absolute path. The documentation says so.

*(My call. It changes what a `run_command` child sees, so the plan must list the tests that pin the child environment.)*

### 7. Teaching surface

An agent must learn that the path exists, with almost no bytes in `tools/list`.

- `codescout py --help` and the module's docstrings carry the reference (`help(codescout)` from a script).
- One `get_guide` topic teaches the pattern and gives two short examples. A new topic adds one enum value to the `get_guide` schema. The builder measures it with `tool_surface_report_lengths` and funds it by a trim elsewhere if the budget is exceeded. The topic also needs a trigger, or a place in `PULL_ONLY_GUIDE_TOPICS`, or `every_guide_topic_is_triggered_xor_declared_pull_only` fails.
- One line in the server instructions points to that topic. That surface has its own cap (`src/prompts/README.md`).
- Agent-facing text states the current situation only, with no history (`CLAUDE.md` § Prompt Surface Consistency).

### 8. Safety, stated plainly

- This is not isolation. The operator said so.
- The dangerous-command check of `run_command` sees the launcher line, not the script body.
- `codescout py add` runs package install code. Every added package is in the committed manifest, so it shows in the diff.
- An agent can already run `pip install` through `run_command`. This design makes that path easier. It does not add a capability.

### 9. Platforms

Linux and macOS first. The interpreter path inside a venv differs on Windows (`Scripts\python.exe`), so one function owns that path. Windows is not tested in this version. *(My call.)*

## Decision record

- **Decision:** a short-lived CLI runner (`codescout py`) with a per-project venv under `.codescout/`, a committed manifest, one generic CLI door (`codescout call`) that runs an MCP tool's own `call`, and a helper module that the binary carries and that only calls the CLI.
- **Context:** the tool surface has no room; the CLI already has the ledger verbs with `--json`; the feature must work in harnesses that have a shell and no code mode.
- **Alternatives considered:** thin runner without a module (repeated boilerplate in every script); persistent session (process lifecycle, state after compaction); a new MCP tool (no budget; fails G4 for a harness without the MCP server); server-side `execute` with its own small language (a sandbox and a language to maintain; moves codescout toward a harness); new CLI verbs one at a time for entries and collections (each verb translates its arguments by hand, parity with MCP becomes permanent work, and the verbs still skip the guards of `Artifact::call`).
- **Now easier:** multi-step ledger work in one call; adding a verb to the script path (the CLI verb plus one function); project 2.
- **Now harder:** a Python environment to support per project and per worktree; a second teaching surface; debugging a script failure instead of one tool call.
- **Change scenarios absorbed:** a CLI verb changes its flags (one module function changes, no script does); the installer changes (the setup function only); a persistent session is added (it reuses the venv and the module); MCP ledger actions are removed (scripts do not notice, they use the CLI).
- **Revisit when:** code mode becomes available in every harness the operator uses; setup time or disk use per worktree becomes a complaint; the audience grows beyond the operator's team (then run `buddy:security-ibex` on § Safety first).
- **Confidence:** medium. Not run: a write from inside a script; setup timing with `pip`; anything on Windows or on a second machine.

## Testing requirements

- No gate test uses the network. A venv with an empty manifest needs none. A test that installs a package uses a local wheel, or stays out of the gate.
- Tests follow `docs/conventions/test-env-isolation.md`.
- Behaviours that need a test: first run creates the venv and the stamp; second run does no setup; a changed manifest triggers one sync; a failed setup leaves no stamp; two first runs at once give one good venv; the script's exit code and stdout pass through; a runner failure uses the documented code and prefix; the module raises `CodescoutError` on a CLI failure; a module write is refused, with the holder's name, while another process holds the write lock; the step-lock test of § 5; the ignore rules and their twins.
- Behaviours of the door that need a test: a read action returns the same JSON as the tool; a write action takes the write lock and a read action does not; a failure prints the `ok: false` object and exits 1; an unknown tool name is refused with the allow-list; a write through the door records the `doc.<action>` audit verb.
- One end-to-end check that is not a unit test: from a real session, a script run through `run_command` creates one entry in a lifecycle collection and reads it back.

## Left to the builder

The `clap` shape; the stamp format; the setup lock; the runner's failure exit code; the mechanism of the step-lock test; the mechanism that makes `codescout` reachable in `run_command`; the name of the `get_guide` topic.

## To verify when the plan is written

- **First of all:** that `Artifact::call` runs every action on the `ToolContext` that `open_ctx` builds. `doc_augment.rs` and the `doc <verb>` commands show it for some actions; nobody has run `append_entry`, `update_entry` or `create` with `collection` from the CLI. If one action needs server state, the door's design changes.
- Which audit actor a CLI write records, and whether a script should pass the session's identity (the MCP actor is `codescout:<session-id>`).
- The exact JSON shape the MCP server returns for a recoverable error, so that the door's failure object matches it.
- That `usage.db` records the `run_command` command text, so that `codescout py` runs can be counted for project 2. Not checked.
- That no package named `codescout` on a package index can shadow the helper module when an agent adds dependencies. Not checked.
- The server-instructions cap and the current tool-surface headroom, measured, not taken from memory.
- `classify_slow_command` (`src/tools/run_command/inner.rs`) already matches `uv run python`. Read it before choosing how the first, slow run reports itself.

## The calls I made (the operator can reject any of them)

1. Lazy setup, with no separate install step.
2. Dependencies recorded in a committed `.codescout/py/requirements.txt`.
3. `uv` when present, otherwise `venv` plus `pip`.
4. One-off scripts on stdin; kept scripts committed under `.codescout/scripts/`.
5. `run_command` makes `codescout` reachable for its child.
6. Linux and macOS first.
7. Project 2 waits for a usage measurement.
8. The venv belongs to the write-lock root, one per worktree, and ignores itself.
9. Module functions return the CLI's JSON unchanged; `find_iter` is the one paging helper.
10. No lock file for dependencies: a version is fixed only when the agent writes it.
11. `codescout` in `run_command` means the file at the server's path, not the build in memory.
12. The door reaches `doc` only, through an allow-list.
13. The door has `--schema`, for project 2.

## Operator decisions (2026-11-17)

| # | Question | Decision |
|---|---|---|
| 1 | Where does the agent's code run? | Through the CLI, in any harness with a shell. It must work in Codex and without code mode. |
| 2 | What environment? | A Python venv in `.codescout/`, where the agent installs dependencies itself. Not a sandbox. |
| 3 | Which approach? | B: runner plus embedded helper module. |
| 4 | How does a script reach the ledger actions the CLI lacks? | One generic door that runs the MCP tool's own `call`. |

## References

- Builder check, 2026-11-17 (an Opus subagent, read-only): it found that the CLI has no entry or collection verbs, that `doc find --json` returns an envelope, that the stamp could not rest on the binary's version, and the constraints of § 6.
- Bug: `docs/issues/2026-11-17-cli-doc-verbs-skip-the-audit-verb-stamp-that-the-mcp-doc-tool-sets.md`.
- Memories: `research/managed-agents-interfaces-20261115`, `tracker-lifecycle-parked-items`.

## Amendments from plan reconnaissance (2026-11-17)

Read in code while the plan was written. Where a line here differs from a section above, this line is the current design.

- **The door has the guards of `Artifact::call`, not all the guards of the MCP path.** `LibrarianAdapter::call` (`src/librarian/adapter.rs:335`) also runs `guard_worktree_write`, which needs the server's agent state. The door cannot run it. The plan tests what a write from a linked worktree does, and stops for a decision if the write lands in the wrong place.
- **The door applies the `doc` parameter aliases** (`query` and `q` mean `semantic`). Without them `find` drops `query` and returns unfiltered rows.
- **Layout.** `.codescout/venv/` is a container that ignores itself. The virtual environment is `.codescout/venv/env/`. The stamp and the setup lock are beside it.
- **The helper module is not in `site-packages`.** It is `.codescout/venv/lib/codescout.py`, and the runner puts that directory first on `PYTHONPATH`. A package named `codescout` from an index can then never shadow it.
- **The stamp has no Python version.** It hashes the manifest and the module text. A version check would start an interpreter on every run, against G1. A broken interpreter shows as a runner failure (exit 70) that names `codescout py sync`.
- **`pip` path:** the venv is made with `--without-pip`; `ensurepip` runs before each pip-path install (it is idempotent and offline); an empty manifest installs nothing and needs no network.
- **The installer is detected only when the environment is not current.** The runner (not `env.rs`) reads `CODESCOUT_PY_INSTALLER` and `PATH`; a current environment runs with no `uv` or `python3` on `PATH`. An invalid `CODESCOUT_PY_INSTALLER` value is refused (exit 70) before any work.
- **`PyEnv::resolve` canonicalizes its start path** (it falls back to the literal path when canonicalize fails), so a relative `.` works and the venv root and the write-lock root share one spelling.
- **The setup-lock timeout message** says that a setup is running and names `setup.lock`. It never advises deleting the file: the lock is a flock and the OS releases it.
- **`find_iter`** continues while `hints.more_in_scope` is positive, advances `offset` by `page`, accepts `page` from 1 to 500, raises `CodescoutError` past offset 100000, and refuses `semantic`, `query` and `q` filters (the hint is not reliable on the chunk-level semantic path).
- **The server's `find` excludes a worktree's shadowed main twins in SQL**, before `limit` and `offset` (bug [[2026-11-17-find-more-in-scope-undercounts-by-the-main-twins-before-the-offset-in-a-worktree-session]]), so `more_in_scope` is exact in a worktree session. Two related bugs are open: [[2026-11-17-find-orders-by-updated-at-alone-so-offset-paging-can-repeat-or-skip-rows-that-share-a-timestamp]] (no ordering tie-breaker) and [[2026-11-17-find-hints-hidden-archived-more-in-repo-and-more-in-umbrella-still-count-main-twins-in-a-worktree-session]] (other hints still count twins).
- **The `codescout py:` prefix** marks setup progress and failures alike. Exit code 70 is the failure signal.
- **Script arguments never reach codescout's own flag parsing.** `--debug`, `--diagnostic` and `--project` after the script path belong to the script.
- **`CODESCOUT_PY_INSTALLER`** (`uv` or `pip`) overrides the installer choice.
- **The guide topic is pull-only**, named in the server instructions.
- **`usage.db` has `tool_calls.input_json`.** The plan's last task checks that `run_command` fills it.
- Plan: `docs/superpowers/plans/2026-11-17-python-script-runner.md`.

## Amendments from the build and its reviews (2026-11-18)

Read in code and run with a built binary during the final review, three re-reviews and the live check. Where a line here differs from a section above, this line is the current design.

- **The environment is outside the checkout (supersedes "2. Layout").** The container is `<state dir>/codescout/venvs/<project key>/` and holds `env/`, `lib/codescout.py`, `stamp` and `setup.lock`. `<state dir>` is `dirs::state_dir()` (`$XDG_STATE_HOME` if absolute, else `~/.local/state`), else `dirs::data_local_dir()`; with neither the run exits 70. `<project key>` is the first 16 hex characters of the SHA-256 of the canonical project root. Example: `/home/marius/work/claude/codescout` gives `~/.local/state/codescout/venvs/dc6a871595179329/`. Reason: a checkout can carry any file under `.codescout/`, so an environment inside it could be planted by a `git pull` (final review [[reconnaissance-patterns:R-1]]). Only the manifest `.codescout/py/requirements.txt` stays in the repository. A `.codescout/venv/` left by an earlier build is never read, run or removed; `py status` reports it as `legacy_venv`.
- **Trust chain.** `<state dir>` is resolved once with `canonicalize` on unix (a dotfile manager may link `~/.local`); on Windows it is used as given. `<state dir>/codescout` must be a real directory owned by the user (the MCP server shares it, so its mode is not checked). `venvs` and everything below it are made with mode 0700 and refused when they are links, not owned by the user, or writable by group or other. A user who can write above `venvs` can still swap it after the check; that is a denial of service plus a window while a script runs, and the controller accepted it by ruling (see the ledger).
- **The stamp is keyed.** The stamp is the hex SHA-256 over a per-user secret, a format tag, the manifest bytes and the module text, each length-prefixed. The secret is at `<cache dir>/codescout/py-stamp/key` (a 0700 directory of its own), so a stamp committed to a checkout can never match. A key that cannot be read or made gives exit 70, with no fallback.
- **Setup runs outside the project (supersedes the installer lines of "3. Setup").** Every installer child runs with its current directory set to the container. uv runs with `--no-config` and `--no-project`, and the variables that choose a project or an interpreter (`UV_PYTHON`, `UV_PROJECT*`, `UV_CONFIG_FILE`, `UV_PYTHON_PREFERENCE`, `UV_WORKING_DIRECTORY`, `UV_WORKING_DIR`) are removed from its environment, so a cloned repository's `.python-version`, `uv.toml` or `pyproject.toml [tool.uv]` is never read (re-review N-1). The setup Pythons run with `-I`. The manifest is passed by absolute path. A relative local path inside the manifest (`-e .`, `./pkg`) resolves in the container and fails. A manifest cannot include files: a line with an `-r`/`--requirement` or `-c`/`--constraint` option, in every spelling pip 26.2.2 or uv 0.9.18 reads (attached, `=`, a long-option prefix, after other options, across a `\` join, under a byte order mark, after any line boundary Python's `splitlines` knows), is refused with exit 70 and named by its line, wherever the manifest is read (`run`, `add` and `sync` refuse before anything is made; `status` reports it as `refused`), and so is a manifest that declares an encoding other than UTF-8, ASCII or Latin-1. The lines are judged in every text an installer can read: pip's (by a byte order mark, else by the PEP 263 declaration, so Latin-1's `0x85` is a line break and `0xA0` whitespace) and uv's (UTF-8). A manifest with no byte order mark that is neither UTF-8 nor valid in the encoding it declares is refused, because pip would decode it by the locale's encoding, which the runner cannot know (re-review [[test-escape-hardening:I-1]]). The stamp covers only the manifest's bytes, so an included file that changed would never rebuild the environment, and its path could lead outside `.codescout/py/` (operator decision, 2026-11-18). The manifest is code that the user runs: no consent prompt exists, by the operator's decision, and the guide and `--help` say so.
- **No script directory on `sys.path` (supersedes "4. Running the script").** The script's Python starts with the flag `-P` on Python 3.11 and later, read from the environment's `pyvenv.cfg`. The runner sets no `PYTHONSAFEPATH`: an environment variable is inherited by every process the script starts, and the repository's git hooks (`python3 scripts/<x>.py`, importing a sibling module) failed under it (live check, 2026-11-18). A `pyvenv.cfg` with no version gives exit 70 and names `codescout py sync`. Python 3.10 and older run without `-P`, and a module beside the script can shadow the helper there; `--help` says so. The Python floor is 3.11.
- **Commands.** `codescout py [--project <dir>] ...`: `--project` goes before the subcommand. `sync` always rebuilds. `clean` removes this project's container only (it takes the setup lock and refuses a link or a path outside the state directory). `status [--json]` names the container, the installer, the Python and whether the environment is current, plus `legacy_venv` and `refused` when they apply.
- **`add`** removes the stamp before it installs and writes it after, so a killed or failed `add` leaves the environment not current and the next run rebuilds it.
- **Signals (M-8, operator decision 2026-11-18).** On unix, while the runner waits for the script or an installer step, SIGINT, SIGTERM and SIGHUP that a process sends to it (`kill`, `si_code` `SI_USER`) are sent on to that child (a second one too), and the runner waits for the child. A signal the kernel sent to the whole process group (`SI_KERNEL` on Linux: a terminal's Ctrl-C, or the SIGHUP the kernel sends the foreground group when the session leader exits) already reached the child and is not sent again, so Ctrl-C reaches the script once, as before (re-review [[test-escape-hardening:I-2]]). A hangup's SIGHUP goes from the kernel to the session leader alone, so when the runner leads its session (`sh -c` and `bash -c` exec one command: `ssh -t host codescout py x.py`, `xterm -e`) it sends that SIGHUP on (re-review 2 [[test-escape-hardening:I-1]]). While a handler runs, all three signals are blocked, so two signals that arrive together are both sent on (re-review m-1). A script ended by the signal gives exit `128 + n` and the stderr line `codescout py: stopped by signal <n>`; a script that handles it and exits gives its own code. A setup step that such a signal reaches ends the setup when the step ends, with that line and `128 + n`, and no stamp is written. A signal the runner was started ignoring stays ignored. The child stays in the runner's process group, so a terminal's Ctrl-C still reaches it directly.
- **`find_iter`** reads every page before it yields, so a loop that updates rows visits each row once, and it raises `CodescoutError` when a page has no `items`. It holds all rows in memory. The door refuses a top-level `workspace` key and names `--project`.
- **The guide names `help(doc)`, not `help(codescout)`** (supersedes the line in "7. Teaching surface"). The first line of the server instructions is `codescout MCP — code intelligence.`; `tools/setup-ab-eval/live_control.py` follows it. Its hash pins in the registration files of finished campaigns stay as they are, by the operator's decision (2026-11-18): those files are frozen records, and a new campaign freezes its files again when it starts.
- **`run_command` and the link directory.** The one-entry link directory is first on `PATH` for every `run_command` child on unix. The live check of this part could not be made in the build session, because the installed binary is built from the main checkout and a build in a worktree does not replace it; the unit tests and the CLI runs cover it. After the merge, run it once with the rebuilt binary.
- **Live check (2026-11-18, release build of the branch, scratch repository).** `py --project <p> status --json` named the container. A script on stdin created a lifecycle entry with `doc.create`, read it with `doc.get` and printed its title: exit 0, setup text on stderr only. A script ran `git add` and `git commit` in a worktree of this repository: both succeeded, the commit carried the `Session-Id` trailer, and the index hold check accepted a bare `git commit`. `usage.db` stored `input_json` for every `run_command` row in the window (144 of 144). A counter that searches for the text `codescout py` misses calls made through a shell variable, so project 2 must count by the resolved command, not by that text.
- **Known limits.** The runner forwards SIGINT, SIGTERM and SIGHUP only on unix, only to its direct child (the script or the installer step; their own children get what that child sends them), and never escalates to SIGKILL: a child that ignores the signal is waited for. A `killpg` of the runner's group from another process is `SI_USER`, so the child gets that signal twice (once from the group signal, once from the runner). Outside Linux `SI_KERNEL` is not relied on: every caught signal is sent on, and a terminal's Ctrl-C reaches the child twice there. A signal that arrives after the child has ended and before the runner restores the signal dispositions (microseconds) is recorded nowhere, so a setup goes on to its next step (re-review m-2). Windows builds and its unit tests run under Wine, but a live run there was not made. A caller whose `HOME` or `XDG_STATE_HOME` points into a checkout puts the container there: the caller's environment is trusted. A manifest line pip reads after expanding a `${VAR}` that the caller's environment sets to `-r` is not refused, for the same reason.
