> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 1 section after the line of dashes.

---
anchors:
- src/prompts/mod.rs#topic_body sha256:02c92eeca32a3d98583e66d3c41e87dcf607ee7579a5a24c7516a40c6d3e9d67
- src/prompts/mod.rs#PUBLIC_GUIDE_TOPICS sha256:c2da7e679af5ce243225bf939c26518d36ed34070b4807b6e01759030bfd70f1
- src/main.rs#Commands sha256:7e26427d4dbc2e6b93a368c52b8ac746dbec3e3e735f2184d7310db2c298f0e2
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

