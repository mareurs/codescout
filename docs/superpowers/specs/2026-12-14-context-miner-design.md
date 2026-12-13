# Context miner — design

Date: 2026-12-14. Status: draft for operator approval.

## Intent

`context-miner` is a Haiku subagent that gathers context for a main agent from what a codescout project already knows: memory topics, boxes, docs and code. The main agent sends a question and a depth. The miner returns a cited brief. The main agent checks only the citations it uses.

Why: a broad sweep of memories, boxes and code costs main-context and Opus tokens. Haiku does the sweep; the main agent receives the conclusion and the evidence.

The miner also learns. It files frictions, wins and lessons in its own collection, the way the reconnaissance skill does in `codescout/recon`. The operator and a main agent later mine that collection and promote lessons into the miner's guide or into rules.

Decisions taken with the operator:

- 2026-12-13: the miner returns a brief with citations (option A), not a bare pointer map.
- 2026-12-13: the miner works in any project that has codescout, not only in this repository.
- 2026-12-14: the miner writes its own frictions and lessons, recon-style.
- 2026-12-14: approach B (below).
- Task-shaped prompt variants come later, when the collection shows which tasks need them.

## Goals

1. One dispatchable agent type, `context-miner`, on Haiku, in every Claude Code profile that has `codescout-companion`.
2. Two depths, `fast` and `deep`, with call budgets.
3. A fixed brief contract (§ Brief contract): every claim carries a citation; every brief names the scope it examined and found empty.
4. The open lessons of the miner's collection reach the miner on every run, without depending on the model to fetch them.
5. The miner files frictions, wins and lessons in its own collection.

## Non-goals

- Task-type prompt variants (for example bug check, design context). They come later.
- Editing code, docs or any box other than the miner's own collection.
- Questions about another repository in v1 (operator, 2026-12-14). The hooks derive the project from the session's working folder and cannot see the dispatch prompt (`subagent-guidance.mjs:111`), and `explore-inject` would stack its own bootstrap on a foreign path. The miner answers such a question with `Not searched / empty: <repo> is outside this project` and stops. The collection's frictions will show how often this happens.
- Dispatch from Codex or OpenCode in v1. The guide lives in codescout, so a later harness can serve the same text.
- A hook or rule that pushes main agents to use the miner. The agent's `description` is the routing surface in v1.

## Anti-goals

These would make the miner a failure even if it runs:

- A claim without a citation the main agent can check. An uncited brief is worse than no brief.
- An empty result that does not say where it looked. The main agent would read silence as proof.
- The generic subagent protocol stacked on top of the miner guide: two methods for one job.
- A SubagentStart payload large enough for Claude Code to replace it with a preview (§ Constraints).
- A lesson list that grows until it costs more tokens than it saves.

## Constraints (verified 2026-12-14)

- `codescout-companion/hooks/subagent-guidance.mjs:30` exits only for agent types `Bash`, `statusline-setup` and `claude-code-guide`. Every other type, so a new `context-miner` too, receives STEP 1 (load the deferred codescout tools), STEP 2 (activate the project, or pin a linked worktree), STEP 3 (the tool routing) and a closing verify line.
- STEP 1 and STEP 2 are infrastructure the miner needs as well. Only STEP 3 and the verify line are the generic protocol that the miner guide replaces.
- The header of `subagent-guidance.mjs` records that Claude Code replaces a hook payload of about 10 KB or more with a ~2 KB preview and a file path: 536 of 1,959 payloads (27%) in the 10 days before 2026-11-23. The same header requires that output size must not depend on a file the user edits.
- The edit guard denies edit tools to read-only agent types but lets `run_command` through (`hooks/core/edit-guards.test.mjs:331-334`). A read-only miner can still run `codescout box ... add`.
- `lessons` is a collection-own verb: `docs/boxes/codescout/recon/scripts/lessons.py`. It prints one line per open lesson: `- <Applies when>: <Rule> [[<key>]]`, or `nothing to apply: no open lessons in <address>`.
- `codescout box new <template>` takes a built-in template or a folder `.codescout/box/templates/<name>/`, and copies the template's `scripts/` into the new collection. `.codescout/box/roles.toml` maps a role name to an address (`[roles] recon = "codescout/recon"`).
- Subagents do not receive codescout's `server_instructions` (claude-code#29655). The SubagentStart hook is the only channel that reaches a subagent before its first tool call.
- Adherence: in A-16 (`docs/boxes/codescout/prompt-hamsa/2026-11-25-a-16-…`), one Sonnet agent in three skipped the protocol's Phase 0 and re-reported a filed bug as new.
- Prompt-surface rules: `src/prompts/README.md`. Agent-facing text states the current situation only; a behaviour change updates its surfaces in the same change.

## Approaches

- **A. Plugin agent with the whole prompt in its file.** One file, simplest. But the miner must fetch its lessons itself (an adherence risk, per A-16), every prompt change needs a plugin release to five profiles, and the prompt stays outside the `context-engineering/composition` graph.
- **B. Thin agent; guide and lessons injected by the SubagentStart hook.** Three pieces. The lessons reach the miner on every run. The guide lives in codescout as a prompt surface with segments, inside the composition graph and the gate. It replaces the generic protocol instead of adding to it.
- **C. A skill, like recon.** No new agent type, but the main agent pays the skill's tokens on every use and copies the brief by hand (Iron Law 6: a subagent sees only its brief), and the lessons still depend on adherence.

**Picked: B** (operator, 2026-12-14). The collection is worth something only if the miner reads its lessons, and only the hook guarantees that.

## Design

### Pieces

1. **Agent definition** — `codescout-companion/agents/context-miner.md` (repository `claude-plugins`). Frontmatter: `name: context-miner`, `model: haiku`, a `tools` list (the codescout read tools and `run_command`), and a `description`. The description is the routing surface: use it to gather what the project already knows about a question before you plan or edit; send the question, the depth (`fast` or `deep`) and what you will do with the answer; it returns a cited brief. The body is short: the guide arrives from the hook at start; if it did not arrive, call `get_guide("context-miner")` first.
2. **Hook branch** — in `subagent-guidance.mjs`, for the miner's agent type. Keep: STEP 0 (the scratch-box pointer, when the parent's scratch box has open entries), STEP 1, STEP 2, the bug-ledger line of STEP 3 (it is per project: a bugs box or `doc find kind=bug`, `subagent-guidance.mjs:51-54`; `Known` depends on it) and the project-rules pointer of STEP 4. Replace: the tool-routing bullets of STEP 3, the `box find` line of STEP 4 and the verify line, with the miner guide and the open lessons. (My call.)
3. **Guide** — `src/prompts/guides/context-miner.md` in codescout, with `@seg` segments. One source of the text: `get_guide("context-miner")` serves it, and the hook prints the same text. New fragment entries go in `context-engineering/composition`, and a new surface entry goes in `context-engineering/context-map`.
4. **Collection template** — a template folder `box-templates/miner-box` in the plugin, as recon keeps `skills/reconnaissance/recon-box`. It stays outside `agents/`, so Claude Code never reads its readme as an agent definition. The box key is the bare `miner`, as recon's is `recon`; no `roles.toml` line is needed (`codescout box recon lessons` works without one). Recon-shaped; its `scripts/` holds `lessons.py` and `check.py`, generalised from recon's. (My call, following the recon precedent.)

### Run order (what the guide tells the miner)

1. Read the question, the depth and the purpose from the brief. If the question is about another repository, write a brief that says so under `Not searched / empty`, and stop.
2. **Map first.** `codescout box find "<words>"` and `search_by_description(query, include_memories=true)`. Use `memory(action="list")` when the question names a topic, not every time.
3. Read the best sources: an entry with `codescout box <key> show <entry>`, a memory topic, a markdown section by heading, a symbol by `symbols(name=…, include_body=true)`.
4. `deep` only: follow `[[key]]` links from the entries read; check each claim of a memory or an entry against the code (`symbols`, `references`); record contradictions.
5. Write the brief (§ Brief contract).
6. File at most one friction or win and at most one lesson (§ Learning), then end.

### Depths (my call; tune from the collection)

| Depth | Budget | For |
|---|---|---|
| `fast` | about 8 tool calls | "where is X", "was Y already filed or decided" |
| `deep` | about 30 tool calls | "what do we know about X", with links followed and claims checked against code |

The guide states the budget as a number. A run that reaches its budget writes the brief from what it has and lists the rest under `Not searched`.

### Brief contract

```
Answer: <5 lines or fewer>
Evidence:
- <claim> — <path:line | [[entry-key]] | memory:<topic>#<section>> — "<exact quote, one line>"
Known: <keys of filed bugs or decisions that already cover the question | none>
Contradictions: <source A says X; source B says Y | none>      (deep only)
Not searched / empty: <sources examined with no hit>; <sources not examined>
Filed: <keys of entries filed this run | none>
```

- Size cap: `fast` about 1.5 KB, `deep` about 4 KB. The cap replaces a file envelope, so the miner needs no write tool. (My call.)
- A quote is copied, never paraphrased, so the main agent can check it with one grep.
- `Not searched / empty` is never omitted.

### Learning: the collection

Key `miner`, lifetime `stream`, `commit: new-entries` (the add commits the entry, as in recon; the operator asked for recon's behaviour, 2026-12-14). In a linked worktree every miner box call takes `--project <main>`, where `<main>` is the first line of `git worktree list`, as recon does (`skills/reconnaissance/SKILL.md`, Phase 3); the hook reads the lessons from `<main>` too.

Kinds:

- `friction` — a search that cost calls: the answer was in X but the miner looked in Y first; a stale memory; a `box find` miss that `search_by_description` found. Body: `**Searched:**`, `**Found in:**`, `**Worth keeping:**`.
- `win` — a search route that found the answer fast. Same body; `**Worth keeping:**` names the route.
- `lesson` — one rule for the next run. Body: `**Rule:**`, `**Applies when:**`, `**Because:** [[key]]`. The collection's `check` verb reports a lesson that lacks one of the three.

Statuses as in recon: `open`, then `done`, `promoted` (the rule moved into a guide segment or a rule; the entry names where) or `dropped`.

Limits (my calls):

- File at most one friction or win and one lesson per run, and only when the search cost at least three calls more than the shortest route, or two sources contradicted each other.
- The hook injects at most about 2 KB of open lessons, newest last, and adds one line `N more: codescout box miner lessons` when it cuts.
- Promotion and dropping are done by the operator or a main agent during mining, not by the miner.

If the collection does not exist, the hook prints no lessons and prints the exact command that makes it: `codescout box new [--project <main>] <plugin dir>/box-templates/miner-box --title "Context miner log"`. The hook knows its own plugin directory; the miner does not. The miner runs that command once, before its first entry, then the commit lines it prints. (My call.)

## Left to the builder

- The exact `agent_type` string that a plugin agent carries in the SubagentStart input (it may be namespaced, for example `codescout-companion:context-miner`). The hook branch must match it, and a test must pin it.
- How the hook obtains the guide text from codescout with one source of truth (a CLI that prints a guide, or another route).
- Whether a `tools` list in the agent frontmatter makes the MCP tools non-deferred. If it does, STEP 1 is moot for the miner and may be dropped from its payload.
- Where the built-in template lives in the codescout source, and how `lessons.py` and `check.py` are shared with recon or copied.
- The payload test: the miner's SubagentStart payload stays under the ~10 KB replacement threshold with the lesson cap at its limit.
- Release: codescout and `codescout-companion` both ship; the companion cache goes to all five profiles.

## Acceptance

Pre-register before the first run, as in A-16:

- A question set of at least 10 items with known answers from this repository: some already filed or decided (KNOWN expected), some absent (empty scope expected), some where a memory and the code disagree (`deep`).
- Per run, grade: the answer is correct; every quoted line occurs at its citation; `Known` names the filed key when one exists; `Not searched / empty` is present; tool calls stay within the budget; the payload was not replaced by a preview.
- Compare with a Haiku `Explore` subagent given the same questions without the miner guide. The comparison is paired: one run per item per arm, graded per item, not by raw pass counts (recon skill, L-15).
- Ship when citation accuracy is at least the baseline's and KNOWN marking is strictly better, on the paired items. A brief with a quote that does not occur at its citation counts as a failure for that item. (My call; the operator may set another margin.)
