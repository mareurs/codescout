# Companion Plugin: codescout-companion

codescout ships with a companion Claude Code plugin at
**`../claude-plugins/codescout-companion/`** that is **always active** when working
on codescout. `CLAUDE.md` carries only the one critical behavioral fact (native
file/shell tools on source are hard-denied — use codescout MCP tools); the full
hook inventory lives here. Sources of truth: the plugin's `hooks/hooks.json` (`hooks`: the session,
prompt, compaction and Stop hooks Claude Code runs as commands) and the mod it names under `modules`,
`hooks/register.ts`, which Claude Code runs in-engine for every tool hook. Codex reads
`hooks/codex-hooks.json` instead (companion `aa2379b0`).

## What it does (headline hooks)

- `SessionStart` hook (`hooks/session-start.mjs`) — injects tool guidance + memory hints into every session; also emits a tracker-hygiene nudge: sweep overdue (the greatest `next_sweep_due` in the hygiene box) or, between sweeps, the running collections that hold entries past their `stale_after` (rows cached once a day by `hooks/d16-refresh.mjs`)
- `SubagentStart` hook (`hooks/subagent-guidance.mjs`) — same for all subagents
- Tool hooks in the mod (`hooks/register.ts`, `tool.call` on `Grep|Glob|Read|Bash|Edit|Write`, guard group `core/pre-tool.mjs`) — **deny native Read/Grep/Glob/Edit/Write on source files and native Bash**, redirecting to codescout MCP tools. The mod also rewrites the native tools' descriptions to name the codescout tool (`tool.describe`), keeps the codescout tools out of ToolSearch's deferred list, and refuses `Monitor` where `run_command` can take its place. The mod runs in Claude Code's engine and needs no `node`; the `hooks` entries run `node`.

## Background-job continuation across harnesses

The Claude-style completion hook and an external host adapter are different mechanisms. The [[2026-10-29-background-wake-codex-copilot|2026-10-29 Codex/Copilot measurements]] establish real Codex continuation through the existing daemon and synthetic-provider Copilot SDK continuation, including deduplication and client-cleanup limits. They do not represent an installed companion feature.

## `[cs-hint]` advisories and other harnesses

Most `[cs-hint]` text comes from the `buddy` plugin's PostToolUse hook (`buddy/scripts/hook_helpers.py` `handle_cs_tool_use`, heuristics in `buddy/scripts/cs_heuristics.py`); a few come from companion hooks (`pre-edit-dirty-check.mjs`, `suspicious-zero-hint.mjs`). Claude Code runs a plugin's hooks as soon as it is installed.

Codex runs a plugin hook only after the user approves it, and the approval is bound to a hash of the whole plugin root: a new user's hooks do not run until approved (headless runs say nothing; the interactive TUI asks at its next start, "Hooks need review"), and any edit inside the installed plugin cancels the approval. For Codex install `cs-hint-codex` (`../claude-plugins/cs-hint-codex/`): one PostToolUse hook in a five-file root, byte copies of the buddy heuristics, one approval in Codex's hooks review. Do not install `buddy` beside it in Codex, the advisories would appear twice. Measurements and source facts: memory `research/hint-visibility-channels-20261109`; design: `claude-plugins:docs/superpowers/specs/2026-11-09-cs-hint-codex-bundle-design.md`.

## Full hook inventory (per `hooks/hooks.json`)

Re-derived from the installed `hooks/hooks.json` on 2026-08-18 at companion **1.16.9**, because
every row of the previous version of this table was wrong: it named all twelve hooks with `.sh`
extensions the 1.14.0 cross-platform port had replaced with `.mjs`, it gave `pre-task-hint`'s
matcher as `Task` where it is `Agent`, and it omitted five hooks and two whole events. Re-derive it
rather than trusting it:

```
python3 -c "
import json,re
d=json.load(open('<profile>/plugins/cache/sdd-misc-plugins/codescout-companion/<ver>/hooks/hooks.json'))
for ev,es in (d.get('hooks') or d).items():
    print('==',ev)
    for e in es:
        for h in e.get('hooks',[]):
            print('  ',e.get('matcher','-'),'->',','.join(re.findall(r'hooks/([\w.-]+)',json.dumps(h))))
"
```

**SessionStart:**
- `session-start.mjs` — injects tool guidance + memory hints into every session; also emits the tracker-hygiene nudge described above (the `hooks/d16-refresh.mjs` helper runs detector D16 detached, at most once a day).

**SubagentStart:**
- `subagent-guidance.mjs` — the same guidance for every subagent.

**UserPromptSubmit:**
- `constitution-brief.mjs` — buddy-constitution surface. Also the hook that resolves `/buddy:summon` before the slash command runs, spilling an oversized persona payload to a guard-exempt file under `.buddy/<sid>/` and injecting a pointer.

**PreCompact:**
- `constitution-epoch-bump.mjs` — bumps the constitution epoch across a compaction; observed firing in this session's `/compact`.

**PreToolUse (guards — hard `permissionDecision: deny`):** in Claude Code these checks run in the mod, as `tool.call` hooks of `hooks/register.ts` with the same groups (`core/pre-tool.mjs`, `core/edit-guards.mjs`); the `PreToolUse` entries below are the command form Codex runs from `hooks/codex-hooks.json`. Re-derive from `register.ts` (`grep -n "on('tool" hooks/register.ts`) and `codex-hooks.json`.
- `mcp__codescout__(edit_code|edit_file|edit_markdown|create_file)` → `worktree-write-guard.mjs` — blocks codescout write tools when in a git worktree until `workspace(activate)` has run (clears the `.cs-worktree-pending` marker).
- `Edit|Write|mcp__codescout__(edit_code|edit_file|create_file)` → `constitution-guard.mjs` — buddy-constitution write guard. Note the matcher is **not** the same set as `worktree-write-guard`'s: it adds native `Edit`/`Write` and omits `edit_file`.
- `Grep|Glob|Read|Bash|Edit|Write` → `pre-tool-guard.mjs` — **hard-denies native Read/Grep/Glob/Edit/Write on source files and all native Bash**, redirecting to codescout MCP tools.
- `Bash` → `git-worktree-guard.mjs` — denies worktree-ambiguous destructive git verbs from Bash; requires `git -C <path>` (single-worktree repos carved out).
- ~~`mcp__.*__read_file` → `il4-deny-hook.mjs`~~ — **RETIRED 2026-09-05, by deletion.** It hard-denied `read_file` on `.md` paths and redirected to `read_markdown`, which the 2026-09-02 fold retired — so the redirect named a tool the server no longer registers, while `read_file` *is* the heading-addressed markdown reader. Removed at the user's direction on the grounds that the pre-call gate was redundant all along: the server sizes markdown output **after** it arrives (159-byte file → full content inline; 57 KB file → heading map plus an `@file_*` handle; librarian-managed artifact → refused with a hint naming live tools). `il4-deny-hook.mjs`, `il4-deny-hook.test.sh` and the `hooks.json` matcher are gone from the serving copy.

  > ⚠ **This line previously carried a 2026-09-03 retirement claim that was false, and the correction it made was the error.** The struck text used to say the hook still fired *"(observed this session)"* — **that was true** — and it was replaced by a retirement citing `claude-plugins:bb24b7f`, patch-id `1175e6f8…`, shipped as `1.20.4`. Verified 2026-09-05: that commit object **does not exist** in the plugin repo, `il4-deny-hook.mjs`'s entire history is one commit (`c27ae1e`, 2026-07-13, never deleted), both files were tracked at `HEAD`, and all three profiles record **1.19.9**. The hook was live and denying until 2026-09-05, when a session hit the deadlock this inventory said could no longer happen.
  >
  > The mechanism is worth more than the correction: `sdd-misc-plugins` is a `"source": "directory"` marketplace whose `installLocation` is `/home/marius/work/claude/claude-plugins` **itself**, so the plugin is served from the working tree and the version-numbered `plugins/cache/…/1.19.x/` directories are inert leftovers. The 2026-09-03 verification inspected those caches and the install records — every upstream proxy agreed with the wrong answer. This is `reconnaissance-patterns:R-89` **inverted**: the law warns that the installed copy can be staler than source, and here the *consumer loads source* while the cache misleads. `known_marketplaces.json` is the one artifact that settles it, and nothing about a version-numbered cache suggests it is inert.

  History: `docs/issues/archive/2026-09-03-il4-deny-hook-will-deadlock-markdown-reads-after-the-fold.md` (artifact `13382b706c9c77b0`, now marked `zombie` and carrying the full correction) and `docs/issues/archive/2026-09-04-companion-tool-name-gate-skips-every-mjs-hook.md` (the gate blindness that let it sit unguarded). Class: `observer-blindness:OB-16`.

**PreToolUse (advisory — `exit 0` + injected hint):**
- `Agent` → `pre-task-hint.mjs` — on the first subagent dispatch of a session, points at the `reconnaissance` skill. **The matcher is `Agent`, not `Task`** — this doc claimed `Task` for months, which is the tool name that no longer exists.
- `Agent` → `explore-inject.mjs` — second hook on the same matcher; ships with `explore-inject.fixtures.jsonl`.
- `mcp__codescout__edit_code` → `pre-edit-hint.mjs` — on the first shape-changing edit of a session, points at recon-for-shape-changes.
- `mcp__.*__run_command` → **no hook, since companion 1.16.9.** IL3 is enforced entirely server-side by codescout's `src/util/path_security.rs` and `src/tools/run_command/mod.rs` (`pipe_refusal`), which *blocks* an unbounded-LHS pipe whose capture cannot be spliced in (and every such pipe under `run_in_background`) and emits the `@cmd_*` recovery path; a foreground pipe ending in a terminal filter is allowed and returns `unfiltered_output`. The advisory `il3-warn-hook.mjs` was deleted in `claude-plugins:a989d73`, not corrected: as a `contextPreToolUse` hook it could never block, so it was redundant whenever the server refused and simply wrong whenever the server allowed — and its hand-copied regex listed `ls`/`cat`/`find`/`grep`/`git` as unbounded, the commands its own warning text called bounded, so it fired on every legal bounded pipe ([[codescout-usage-frictions-2026-q2:U-44]], `docs/issues/archive/2026-08-17-il3-warn-hook-flags-bounded-lhs-pipes.md`). `il3-deny-hook.sh` and its suite (58 cases as of 2026-08-27) remain on disk and unwired, kept for possible re-promotion; the matcher itself now carries nothing. **Do not "restore" an advisory mirror of a server-side predicate** — that duplication is what produced [[codescout-usage-frictions-2026-q2:U-22]] and [[codescout-usage-frictions-2026-q2:U-44]]. **Parked is not abandoned, though:** `bb85c55` and `5f6b336` both synced this file to server-side changes while it was already unwired, and `claude-plugins:88f1e29` synced it again to codescout `18f8f9d1` (field selectors, the collapse rule, single-line git plumbing). A dormant mirror that silently rots is worse than no mirror, because re-promotion then reintroduces measured false positives — 19 of 703 refusals, in `18f8f9d1`'s case. The file now carries a `STATUS: PARKED AND UNWIRED` header naming its one remaining known divergence (it does not split on `;`/`&&`, so `PRE_PIPE` is everything before the first pipe in the whole command), which a re-promotion must fix before wiring.

**PostToolUse (state sync):**
- `EnterWorktree` → `worktree-activate.mjs` — injects workspace guidance, drops the `.cs-worktree-pending` write-block marker, symlinks `.codescout/` into the worktree.
- `mcp__.*__workspace` → `cs-activate-project.mjs` — records the declared workspace (statusline) and removes `.cs-worktree-pending` (unblocks write tools).
- `Read|Edit|Write` (native, in the mod: `hooks/register.ts`, `core/post-tool.mjs` → `nativeDeliveryContext` in `core/native-delivery.mjs`) → `codescout box --json at <file> --kind read|write --tool <Tool> --principal <p>` — adds what rests on the file (box entries and specs anchored there, once per principal) to the call's context, under a 2 s timeout; a missing or old binary, a non-zero exit or unparsable output adds nothing. A Read the redirect answers never reaches it. No `codex-hooks.json` entry.

**Stop:**
- `goal-stop-hook.mjs` — queries codescout goal-tracker artifacts at turn end and surfaces refresh-staleness in the stop reason; fail-open; disable via `.claude/codescout-companion.json {"goal_stop_hook": false}`.

**Not hooks, despite living in `hooks/`:** `detect-tools.sh` and `detect.mjs` are sourced/imported libraries, `lib.mjs` is shared code, and every `*.test.sh` / `*.fixtures.jsonl` is a test. `hooks.json` is the only authority for what is wired.
## Critical implication for working on this codebase

The `PreToolUse` hook will **block** any attempt to use native `Read`, `Grep`, or `Glob` on source files (`.rs`, `.ts`, `.py`, etc) and **all native `Bash`**. You will see a `PreToolUse` hook deny. **Use codescout's MCP tools instead:**

- `symbols(path)` — all symbols in a file/dir
- `symbols(name=..., include_body=true)` — read a function body
- `grep(pattern)` — regex search
- `semantic_search(query)` — concept-level search
- `read_file(path)` — for non-source files (toml, json); `read_file(path)` for `.md`
- `run_command(command)` — shell, cwd sandboxed to the active project

## Cross-repo work (companion: hardened 2026-05-21)

The Bash branch of `pre-tool-guard.mjs` no longer allows a `cd`-escape. **All native `Bash` is hard-denied and redirected to `run_command`**, whose cwd is sandboxed to the active project. For a sibling repo's git, run from the project root via `run_command(command="git -C /abs/path <subcommand>")` — no `cd` needed. For non-git work in a sibling (or out-of-shape commands like `pushd` / `bash -c '...'`), switch the codescout workspace explicitly:

```
workspace(action="activate", path="/path/to/sibling")
# ...do the work...
workspace(action="activate", path="<absolute path of THIS repo>")
```

## Concurrent multi-workspace: one server, a root per subagent

The codescout MCP server holds one default project. A `workspace(activate)` by the top-level
session, or by a caller the server cannot identify, replaces it for every caller that follows
it, with no notice to a call already in flight.

- **Claude Code (with this plugin) and OpenCode:** a subagent may call
  `workspace(action="activate")`. It moves only that subagent, and its later calls need no
  `workspace=`. The response says `moved: this subagent`. A main agent always gets
  `moved: every caller`; in a subagent's response it means the server did not know the caller and
  the move affected everyone.
- A subagent cannot move focus to a member of the current workspace; it passes `project_id=` or
  `workspace=`.
- A subagent that never activates follows the main agent (in OpenCode, its parent).
- **Codex, and any client without identity:** pass `workspace=<absolute root>` on each call.

After any `workspace(activate, path=foreign)` issued by the top-level session itself,
restore the home project before finishing the turn. Full rules: `get_guide("workspace-state")`.


**Unpinned concurrent use is unsupported** (decided 2026-10-16, closing the open question in
`docs/plans/2026-05-30-per-request-workspace-pinning.md` § Risks). Concurrent callers that share
the default and need different roots must pin every call; unpinned calls race on the one
default and the server will not arbitrate. The server's two softer answers both depend on the
caller identity this plugin supplies (in Claude Code, the call record `agent_calls/<tool_use_id>`
written for a subagent's call, not `principal-stamp.mjs`): the activate response warns the
switcher, and the first unpinned call of any other principal after the default leaves home
carries a `_workspace_notice` naming the mover (`Agent::displaced_default_notice`). Without
this plugin both are silent, because a parent and its subagents then look like one caller.
