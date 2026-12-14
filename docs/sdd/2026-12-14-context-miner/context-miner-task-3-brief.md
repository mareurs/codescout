> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 3 section after the line of dashes.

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

### Task 3: The `miner-box` template in codescout-companion

**Files:**
- Create: `codescout-companion/box-templates/miner-box/readme.md`
- Create: `codescout-companion/box-templates/miner-box/scripts/lessons.py`, `check.py` (byte copies of `skills/reconnaissance/recon-box/scripts/`), and `scripts/tests/test_lessons.py`, `test_check.py` (copies of recon's tests, the box name changed where a test names it)
- Test: `codescout-companion/hooks/miner-box.test.mjs`

The template lives outside `agents/` so Claude Code never reads its readme as an agent definition.

**Interfaces:**
- Produces: a template folder that `codescout box new [--project <main>] <plugin root>/box-templates/miner-box --title "Context miner log"` turns into the collection `codescout/miner`, key `miner`, with the verbs `lessons` and `check`.

- [ ] **Step 1: Write the failing test** `miner-box.test.mjs`:
  - `the miner scripts are byte copies of the recon scripts`: `lessons.py` and `check.py` of both templates are equal.
  - `the miner box readme declares the miner collection`: the frontmatter holds `box: codescout`, `collection: miner`, `lifetime: stream`, `commit: new-entries`, entry kinds exactly `friction`, `win`, `lesson`, statuses `open`/`done`/`promoted`/`dropped`.
  - `box new makes a box whose lessons verb answers` (skipped when no `codescout` binary resolves): in a temp git repo, run `codescout box new --project <tmp> <template> --title "Context miner log"`, then `codescout box --project <tmp> miner lessons`; expect exit 0 and stdout starting `nothing to apply: no open lessons`.

- [ ] **Step 2: Run it to verify it fails**

Run: `node --test codescout-companion/hooks/miner-box.test.mjs`
Expected: FAIL, template files missing.

- [ ] **Step 3: Write the template.** The readme copies the frontmatter shape of `recon-box/readme.md` with `collection: miner`, `summary: the context miner's frictions, wins and the lessons the next miner run reads`, `entry_kinds: [friction, win, lesson]`, `exit_when: the repository stops using the context miner`. Its body has the sections of recon's readme (What goes here, Lessons, How an entry ends, Check, Entry template) with the miner bodies from the spec: friction and win use `**Searched:**`, `**Found in:**`, `**Worth keeping:**`; a lesson uses `**Rule:**`, `**Applies when:**`, `**Because:**`. It says that the operator or a main agent promotes or drops lessons, not the miner.

- [ ] **Step 4: Run the tests**

Run: `node --test codescout-companion/hooks/miner-box.test.mjs` and `python3 -m pytest codescout-companion/box-templates/miner-box/scripts/tests -q`
Expected: PASS.

- [ ] **Step 5: Commit** (claude-plugins)

```bash
git add -- codescout-companion/box-templates codescout-companion/hooks/miner-box.test.mjs
git commit -m "feat(companion): miner-box template for the context miner" -- codescout-companion/box-templates codescout-companion/hooks/miner-box.test.mjs
```

---

