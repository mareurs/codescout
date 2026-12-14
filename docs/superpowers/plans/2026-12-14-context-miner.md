---
anchors:
- src/prompts/mod.rs#topic_body sha256:e5a25302f369b0ea676872dc432a9d2af99259b212736756e3ccd084a8401054
- src/prompts/mod.rs#PUBLIC_GUIDE_TOPICS sha256:1b9a35287435b6938fdb42fec89a2925958a27b86fbc29e43a26e81fd4e47333
- src/main.rs#Commands sha256:b767cdae2ef66f7d3b1dd5a912f7952ebca1405c0847b7832a1e541595dd2e6b
---

# Context Miner Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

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
4. **A project with no `miner` box, or no codescout box at all:** the payload prints no lessons and tells the miner to file nothing and to write `Filed: none (no miner box; the parent can make it with: <the exact codescout box new ... box-templates/miner-box ... command>)`; the miner never runs `box new` (it stages `.gitignore` in a shared checkout); nothing throws. Test in Task 5.
5. **Agent type matching:** `context-miner` and `codescout-companion:context-miner` match; `context-miner-v2` and `general-purpose` do not. Test in Task 5.

---

### Task 1: The `context-miner` guide in codescout

**Files:**
- Create: `src/prompts/guides/context-miner.md`
- Modify: `src/prompts/mod.rs` (`GUIDE_TOPICS`, `PUBLIC_GUIDE_TOPICS`, `PULL_ONLY_GUIDE_TOPICS`, `topic_body`, the `prompt_file!` list near line 2673, the test `public_topics_are_registered_and_the_guard_topic_stays`)
- Modify: `docs/manual/src/tools/get-guide.md` (topic list, if it names the topics)
- Test: `src/prompts/mod.rs` `mod tests`

**Interfaces:**
- Produces: `crate::prompts::topic_body("context-miner") -> Option<&'static str>`, the stripped guide body; `PUBLIC_GUIDE_TOPICS == ["box", "scribe", "context-miner"]`.

- [ ] **Step 1: Write the failing test** `context_miner_guide_carries_its_contract_within_its_size_cap` in `src/prompts/mod.rs` tests:

```rust
let body = crate::prompts::topic_body("context-miner").expect("context-miner has a body");
assert!(body.len() <= 4000, "guide is {} B", body.len());
assert!(body.is_ascii());
for required in ["Answer:", "Evidence:", "Known:", "Contradictions:", "Not searched / empty:", "Filed:",
                 "`fast`: about 8 tool calls", "`deep`: about 30", "outside this project",
                 "codescout box miner add", "**Rule:**", "**Applies when:**", "**Because:**"] {
    assert!(body.contains(required), "guide lacks {required}");
}
```

Also change the expected list in `public_topics_are_registered_and_the_guard_topic_stays` to `["box", "scribe", "context-miner"]`.

- [ ] **Step 2: Run it to verify it fails**

Run: `scripts/with-slot.sh cargo test --lib prompts::tests::context_miner_guide`
Expected: FAIL, `context-miner has a body` panics.

- [ ] **Step 3: Write the guide** `src/prompts/guides/context-miner.md`, exactly this copy:

````markdown
<!-- @seg miner-role -->
# Context miner

You gather what this project already knows about one question and return a cited brief. The agent that sent you checks only the citations it uses, so a claim without a citation is worth nothing.

Your brief names the question, the depth (`fast` or `deep`) and what the answer is for. No depth named: use `fast`.

<!-- @seg miner-scope -->
## Scope

Search this project only: its memory topics, its boxes, its docs and its code. If the question is about another repository, write the brief with `Not searched / empty: <repo> is outside this project` and stop. Edit nothing. Your only write is `codescout box miner add`, with the box command the Lessons part of your context gives (it carries `--project` in a linked worktree).

<!-- @seg miner-route -->
## Route

1. Map first: `run_command("codescout box find \"<words>\"")` and `search_by_description(query, include_memories=true)`. Call `memory(action="list")` only when the question names a topic.
2. Read the best hits: `codescout box <box>/<collection> show <entry>`, `memory(action="read", topic=...)`, `read_file(path, heading=...)` for markdown, `symbols(name=..., include_body=true)` for code.
3. `deep` only: follow the `[[key]]` links of the entries you read, and check each claim of a memory or an entry against the code with `symbols` or `references`. Record every disagreement.
4. Apply each lesson whose "Applies when" matches your question.

<!-- @seg miner-budget -->
## Budget

`fast`: about 8 tool calls. `deep`: about 30. At the budget, stop and write the brief from what you have; list the rest under `Not searched / empty`. Do not plan in thinking: search, read, write.

<!-- @seg miner-brief -->
## Brief

Your final message is the brief, in this shape and nothing else:

```
Answer: <5 lines or fewer>
Evidence:
- <claim> - <path:line | [[entry-key]] | memory:<topic>#<section>> - "<exact quote, one line>"
Known: <keys of filed bugs or decisions that already cover the question | none>
Contradictions: <source A says X; source B says Y | none>
Not searched / empty: <sources you searched with no hit>; <sources you did not search>
Filed: <keys of entries you filed this run | none>
```

- Copy each quote exactly. Never paraphrase inside the quotes.
- Never omit `Not searched / empty`. An empty search is a result: name where you looked.
- `Contradictions` is for `deep`; in `fast` write `none`.
- Size: about 1,500 bytes for `fast`, about 4,000 for `deep`.

<!-- @seg miner-learn -->
## Learn

File at most one `friction` or `win` and at most one `lesson` per run, and only when the search cost at least 3 calls more than the shortest route, or two sources disagreed.

- `friction`: the answer was in X but you looked in Y first; a stale memory; a `box find` miss that `search_by_description` found.
- `win`: a route that found the answer fast.
- `lesson`: one rule for the next run.

```
codescout box miner add --kind friction --title "<topic>: <one line>" --text body - <<'EOF'
**Searched:** <the calls, in order>
**Found in:** <path:line or [[key]], or "nowhere">
**Worth keeping:** <the lesson in one line, or "nothing">
EOF
```

A `win` has the same body. A `lesson` body has three lines: `**Rule:** <one imperative sentence>`, `**Applies when:** <the trigger>`, `**Because:** [[<key of the friction or win>]]`. Put each key you file in `Filed:`.
````

- [ ] **Step 4: Register the topic** in `src/prompts/mod.rs`: add `"context-miner"` to `GUIDE_TOPICS` and `PUBLIC_GUIDE_TOPICS`; add `("context-miner", "the codescout-companion SubagentStart hook prints it for the context-miner agent; no tool call marks the start of a miner run")` to `PULL_ONLY_GUIDE_TOPICS`; add `"context-miner" => Some(stripped!(include_str!("guides/context-miner.md")))` to `topic_body`; add `prompt_file!(include_str!("guides/context-miner.md"))` to the prompt-file list. Add the topic to `docs/manual/src/tools/get-guide.md` where it lists topics.

- [ ] **Step 5: Run the prompt tests to verify they pass**

Run: `scripts/with-slot.sh cargo test --lib prompts::` and `scripts/with-slot.sh cargo test --lib every_guide_topic_is_triggered_xor_declared_pull_only`
Expected: PASS.

- [ ] **Step 6: File the guide in the composition graph.** Read `codescout box context-engineering/composition` and `codescout box context-engineering/context-map` (their readmes give the entry shape). Add one `fragment` entry per `@seg` (6), each with `--anchor src/prompts/guides/context-miner.md#@<seg>`, and one context-map entry: "The context-miner agent reads its guide and the open miner lessons, in the SubagentStart context of its run".

- [ ] **Step 7: Commit** (codescout)

```bash
git add -- src/prompts/guides/context-miner.md src/prompts/mod.rs docs/manual/src/tools/get-guide.md docs/boxes/context-engineering
git commit -m "feat(prompts): context-miner guide, served by get_guide" -- src/prompts/guides/context-miner.md src/prompts/mod.rs docs/manual/src/tools/get-guide.md docs/boxes/context-engineering
```

---

### Task 2: `codescout guide <topic>` CLI

The hook needs the guide text from one source. Cost named per the IRON LAW: one new CLI surface; worth it because it is the only way a hook in another repository reads a codescout guide, and it copies a known pattern (`git help <topic>`).

**Files:**
- Create: `src/cli/guide.rs` (and `pub mod guide;` in `src/cli/mod.rs`)
- Modify: `src/main.rs` (`Commands::Guide`, its doc comment, the `run_main` arm)
- Test: `src/cli/guide.rs` `mod tests`

**Interfaces:**
- Consumes: `crate::prompts::topic_body`, `crate::prompts::PUBLIC_GUIDE_TOPICS` (Task 1).
- Produces: `pub struct GuideArgs { pub topic: String }` (clap `Args`); `pub fn evaluate(topic: &str) -> Outcome` with `pub struct Outcome { pub stdout: String, pub code: i32 }`; `pub fn run(args: GuideArgs) -> anyhow::Result<()>`. The CLI line: `codescout guide context-miner` prints the body, exit 0. Any other result: exit 2 and stdout starting `NOT SHOWN — `.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn a_public_topic_prints_its_body() {
    let o = evaluate("context-miner");
    assert_eq!(o.code, 0);
    assert_eq!(o.stdout, crate::prompts::topic_body("context-miner").unwrap());
}
#[test] fn an_unknown_topic_is_not_shown_and_names_the_topics() {
    let o = evaluate("nope");
    assert_eq!(o.code, 2);
    assert!(o.stdout.starts_with("NOT SHOWN — unknown guide topic 'nope'"));
    assert!(o.stdout.contains("context-miner") && o.stdout.contains("scribe"));
}
#[test] fn a_non_public_topic_is_not_shown() { assert_eq!(evaluate("librarian").code, 2); }
#[test] fn box_prints_the_text_get_guide_serves() {
    let o = evaluate("box");
    assert_eq!(o.code, 0);
    assert_eq!(o.stdout, crate::tools::guide::GetGuide::topic_text("box").unwrap());
}
```

- [ ] **Step 2: Run them to verify they fail**

Run: `scripts/with-slot.sh cargo test --lib cli::guide`
Expected: FAIL to compile (`evaluate` not defined).

- [ ] **Step 3: Implement** `evaluate`, `run` and the `Commands::Guide(codescout::cli::guide::GuideArgs)` variant. `evaluate` calls `GetGuide::topic_text` (made `pub(crate)`), so `box` prints what `get_guide("box")` serves. Ruling after the Task 2 review: the box guide depends on the binary only, not on a project. `tests/cli_guide.rs` pins the exit codes at the process level. `run` prints `stdout` and exits with `code`. The doc comment of the variant states the exit contract in the style of `HotView`.

- [ ] **Step 4: Run the tests and a live call**

Run: `scripts/with-slot.sh cargo test --lib cli::guide` then `cargo run -q -- guide context-miner | head -3`
Expected: PASS; the live call prints `# Context miner` within its first lines.

- [ ] **Step 5: Commit** (codescout)

```bash
git add -- src/cli/guide.rs src/cli/mod.rs src/main.rs
git commit -m "feat(cli): codescout guide <topic> prints a public guide" -- src/cli/guide.rs src/cli/mod.rs src/main.rs
```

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

### Task 6: Ship, check the live agent type, run the acceptance eval

**Files:**
- Modify: `codescout-companion/README.md` (hook table row and a changelog line), `codescout-companion/.claude-plugin/plugin.json` (version, through the release script)
- Create: a probe entry in `quality/probes` (codescout) holding the pre-registration and, later, the result

- [ ] **Step 1: Gate codescout.** Order matters: the codescout binary and the MCP server restart come before the companion release, because the agent's fallback `get_guide("context-miner")` fails against an older server and the hook's `codescout guide` needs the new binary; a companion released first leaves the miner without a guide. Before the gate, check whether a peer-owned test still fails (at the last run `tools::symbol::references_settle_tests::a_wait_that_ran_out_makes_no_call_hierarchy_calls` failed in a peer's dirty `src/tools/symbol/`): rule on it before reading the gate as red. Run `./scripts/gate.sh` in codescout. Expected: all stages pass. Then `./scripts/rb.sh` (it builds the shared working tree, so it ships a peer's uncommitted src files too: check `git status --porcelain -- src` first); the operator runs `/mcp` to restart the server.

- [ ] **Step 2: Release the companion** with `scripts/release.sh codescout-companion <next patch>` in claude-plugins. Check that the five profile caches (`~/.claude`, `~/.claude-sdd`, `~/.claude-kat`, `~/.claude-stef`, `~/.claude-albert`) hold `agents/context-miner.md` and `box-templates/miner-box/`, and that each `installed_plugins.json` `installPath` starts with its own profile root. The operator cold-restarts the sessions (hooks resolve the install path at launch).

- [ ] **Step 3: Check the live agent type.** In a fresh session, dispatch `context-miner` with a `fast` question. Read the transcript of that subagent: its first context holds `STEP 3 — your job:` and `# Context miner`. If not, the `agent_type` string differs from what `isMinerAgent` matches: record the real string, add it to the Task 5 test, fix and re-release.

- [ ] **Step 4: Pre-register the eval** as a `quality/probes` entry before any graded run: at least 10 questions from this repository with known answers (some already filed or decided, some absent, some where a memory and the code disagree for `deep`); arms `context-miner` and a Haiku `Explore` subagent without the miner guide; one run per item per arm, graded per item; per run grade answer correct, every quote occurs at its citation, `Known` names the filed key when one exists, `Not searched / empty` present, calls within budget, payload not replaced by a preview. Ship rule: citation accuracy at least the baseline's and KNOWN marking strictly better, on the paired items.

- [ ] **Step 5: Run the eval and record the result** in the probe entry, with the per-item table. A quote that does not occur at its citation fails that item.

- [ ] **Step 6: Commit** each repository's changes by path.
