> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 4 section after the line of dashes.

---
anchors:
- src/prompts/mod.rs#topic_body sha256:e5a25302f369b0ea676872dc432a9d2af99259b212736756e3ccd084a8401054
- src/prompts/mod.rs#PUBLIC_GUIDE_TOPICS sha256:1b9a35287435b6938fdb42fec89a2925958a27b86fbc29e43a26e81fd4e47333
- src/main.rs#Commands sha256:b767cdae2ef66f7d3b1dd5a912f7952ebca1405c0847b7832a1e541595dd2e6b
---

# Context Miner Implementation Plan

**Goal:** A Haiku subagent `context-miner` that returns a cited brief from what a codescout project already knows, and files its own frictions and lessons in a `miner` box that the SubagentStart hook feeds back to it.

**Architecture:** codescout owns the guide text (`src/prompts/guides/context-miner.md`, served by `get_guide` and by a new `codescout guide <topic>` CLI). `codescout-companion` owns the agent definition, the `miner-box` template and a branch of the SubagentStart hook that, for the miner, keeps the bootstrap steps and replaces the generic routing with the guide plus the open lessons.

**Tech Stack:** Rust (codescout CLI and prompts), Node ESM hooks with `node:test`, Python box scripts with pytest.

**Spec:** `docs/superpowers/specs/2026-12-14-context-miner-design.md`

## Global Constraints

- Two repositories: codescout (`/home/marius/work/claude/codescout`) for Tasks 1-2; `claude-plugins` (`/home/marius/work/claude/claude-plugins`, package `codescout-companion/`) for Tasks 3-5. Commit each task in its own repository, by path.
- Agent type: `context-miner`. Box key: `miner` (template folder `box: codescout`, `collection: miner`).
- Depth budgets: `fast` about 8 tool calls, `deep` about 30. Brief size: `fast` about 1,500 bytes, `deep` about 4,000.
- Per run: at most one `friction` or `win` and at most one `lesson`, filed only when the search cost at least 3 calls more than the shortest route or two sources disagreed.
- Lessons in the hook payload: at most 2,000 bytes, then one line `N more: codescout box miner lessons`.
- The whole miner SubagentStart payload stays under 10,000 characters (Claude Code replaces a payload of about 10 KB with a preview).
- v1 searches the session's own project only. A question about another repository ends in `Not searched / empty: <repo> is outside this project`.
- The guide is ASCII and at most 4,000 bytes. Agent-facing text states the current situation only (`src/prompts/README.md`).
- Every box call in a linked worktree takes `--project <main>`, where `<main>` is the first path of `git worktree list --porcelain`.

## Review Focus

1. **An older codescout binary without `guide`** (exit 2, empty stdout): the miner payload is still valid and tells the miner to call `get_guide("context-miner")` first. Test in Task 5.
2. **A linked worktree:** lessons are read from `<main>`, and every box command printed to the miner carries `--project <main>`. Test in Task 5.
3. **Many or long lessons:** the lessons part is cut at 2,000 bytes on a line boundary and ends with the overflow line. Test in Task 5.
4. **A project with no `miner` box, or no codescout box at all:** the payload prints the exact `codescout box new ... box-templates/miner-box ...` command and no lessons; nothing throws. Test in Task 5.
5. **Agent type matching:** `context-miner` and `codescout-companion:context-miner` match; `context-miner-v2` and `general-purpose` do not. Test in Task 5.

---

### Task 4: The `context-miner` agent definition

**Files:**
- Create: `codescout-companion/agents/context-miner.md`
- Test: `codescout-companion/hooks/miner-agent.test.mjs`

**Interfaces:**
- Produces: an agent type `context-miner` on `model: haiku`.

- [ ] **Step 1: Write the failing test** `miner-agent.test.mjs`: parse the frontmatter of `agents/context-miner.md` and assert `name: context-miner`, `model: haiku`, and a `tools` list that holds exactly `ToolSearch` and `mcp__codescout__` + each of `symbols, references, read_file, grep, search_by_description, run_command, memory, workspace, get_guide` (no edit tool). Assert the body names `get_guide("context-miner")` and is at most 600 bytes.

- [ ] **Step 2: Run it to verify it fails**

Run: `node --test codescout-companion/hooks/miner-agent.test.mjs`
Expected: FAIL, file missing.

- [ ] **Step 3: Write the agent file.** `description` (the routing surface): "Gathers what this project already knows about one question (memory topics, boxes, docs, code) and returns a cited brief: the answer, an exact quote with path:line or entry key for each claim, the filed bugs or decisions that already cover it, and where it searched and found nothing. Use it before you plan or edit, or to check whether something was already filed or decided. Send the question, the depth (fast or deep) and what you will do with the answer. This project only." Body: "Your guide and the open lessons of the `miner` box arrive at start, in the context the codescout-companion hook gives you. If no `# Context miner` guide is in your context, call `get_guide(\"context-miner\")` first."

- [ ] **Step 4: Run the test**

Run: `node --test codescout-companion/hooks/miner-agent.test.mjs`
Expected: PASS.

- [ ] **Step 5: Commit** (claude-plugins)

```bash
git add -- codescout-companion/agents/context-miner.md codescout-companion/hooks/miner-agent.test.mjs
git commit -m "feat(companion): context-miner agent on haiku" -- codescout-companion/agents/context-miner.md codescout-companion/hooks/miner-agent.test.mjs
```

---

