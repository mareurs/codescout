> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 5 section after the line of dashes.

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

### Task 5: The miner branch of the SubagentStart hook

**Files:**
- Create: `codescout-companion/hooks/miner-guidance.mjs`
- Modify: `codescout-companion/hooks/subagent-guidance.mjs` (branch on the miner type)
- Modify: `codescout-companion/hooks/subagent-guidance.test.mjs` (`PUBLIC` becomes `['box', 'scribe', 'context-miner']`)
- Test: `codescout-companion/hooks/miner-guidance.test.mjs`

**Interfaces:**
- Consumes: `codescout guide context-miner` (Task 2), the `miner` box and its `lessons` verb (Task 3), `resolveCodescoutBinary`, `git` from `lib.mjs`.
- Produces, in `miner-guidance.mjs`:
  - `isMinerAgent(agentType: string): boolean`: true for `context-miner` and any `<plugin>:context-miner`.
  - `minerGuide(binary: string|null): string`: stdout of `<binary> guide context-miner` on exit 0, else the fallback line `Your guide did not load: call get_guide("context-miner") first.`
  - `minerLessons(main: string, binary: string|null, templateDir: string, pinned: boolean): string`: the Lessons part (below).
  - `MINER_LESSON_CAP = 2000`.

The Lessons part: a heading `## Lessons`, then a line `Box command: codescout box miner` (in a linked worktree: `codescout box --project <main> miner`). Then, when `<binary> box [--project <main>] miner lessons` exits 0: its stdout, cut at the last whole line within `MINER_LESSON_CAP` bytes, plus `N more: codescout box miner lessons` when lines were cut. When it does not exit 0: `No miner box yet. Before your first entry, run: codescout box new [--project <main>] <templateDir> --title "Context miner log"`, then the commit lines it prints.

In `subagent-guidance.mjs`, when `isMinerAgent(agentType)`: build STEP 0, STEP 1 and STEP 2 as today; then `STEP 3 — your job:` followed by `minerGuide(binary)`, the `bugLine`, the system-prompt pointer when `HAS_CS_SYSTEM_PROMPT`, and `minerLessons(...)`. Leave out the tool-routing bullets, the `box find` line and the closing verify line. `<main>` is the first `worktree` path of `git worktree list --porcelain`; `templateDir` is `fileURLToPath(new URL('../box-templates/miner-box', import.meta.url))`.

- [ ] **Step 1: Write the failing tests** in `miner-guidance.test.mjs`, with a fake binary in the style of `fakeBox` in `subagent-guidance.test.mjs` (it answers only the exact argument strings it is given):
  - `isMinerAgent matches the bare and the plugin-scoped type only`: true for `context-miner`, `codescout-companion:context-miner`; false for `context-miner-v2`, `general-purpose`, `''`.
  - `minerGuide returns the guide, or the fallback when guide is unknown`: exit 0 with `# Context miner\n...` returns that text; exit 2 with empty stdout returns the fallback line; `null` binary returns the fallback line.
  - `lessons are cut at the cap on a line boundary with an overflow line`: 60 lessons of 80 bytes; the part's lesson lines total at most 2,000 bytes, no line is cut, and it ends with `N more: codescout box miner lessons` with the right N.
  - `a project without the miner box gets the box new command`: lessons call exits 2; the part holds `codescout box new` and the template dir, and no lesson line.
  - `a linked worktree reads lessons from main and prints --project main`: the fake answers only `box --project <main> miner lessons`; the part holds `codescout box --project <main> miner`.
  - `the miner payload replaces the generic routing and stays under 10,000 characters`: run `subagent-guidance.mjs` with `agent_type: 'context-miner'`, a fake guide of 4,000 bytes and lessons at the cap; `additionalContext` holds `STEP 1`, `STEP 2`, `STEP 3 — your job:` and `## Lessons`; it does not hold `pick the tool by what you do` or `Verify at the bytes`; its length is under 10,000.
  - `a general-purpose subagent payload is unchanged`: the existing `subagent-guidance.test.mjs` tests stay green.

- [ ] **Step 2: Run them to verify they fail**

Run: `node --test codescout-companion/hooks/miner-guidance.test.mjs`
Expected: FAIL, module missing.

- [ ] **Step 3: Implement** `miner-guidance.mjs` and the branch in `subagent-guidance.mjs`. Each binary call uses the same timeout as `hasBugsBox` and fails open (fallback text, never a throw).

- [ ] **Step 4: Run the tests**

Run: `node --test codescout-companion/hooks/miner-guidance.test.mjs codescout-companion/hooks/subagent-guidance.test.mjs`
Expected: PASS.

- [ ] **Step 5: Commit** (claude-plugins)

```bash
git add -- codescout-companion/hooks/miner-guidance.mjs codescout-companion/hooks/miner-guidance.test.mjs codescout-companion/hooks/subagent-guidance.mjs codescout-companion/hooks/subagent-guidance.test.mjs
git commit -m "feat(companion): SubagentStart gives the context miner its guide and lessons" -- codescout-companion/hooks/miner-guidance.mjs codescout-companion/hooks/miner-guidance.test.mjs codescout-companion/hooks/subagent-guidance.mjs codescout-companion/hooks/subagent-guidance.test.mjs
```

---

