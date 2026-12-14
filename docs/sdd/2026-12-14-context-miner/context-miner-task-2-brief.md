> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 2 section after the line of dashes.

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
#[test] fn box_points_to_box_help() {
    let o = evaluate("box");
    assert_eq!(o.code, 2);
    assert!(o.stdout.contains("codescout box help"));
}
```

- [ ] **Step 2: Run them to verify they fail**

Run: `scripts/with-slot.sh cargo test --lib cli::guide`
Expected: FAIL to compile (`evaluate` not defined).

- [ ] **Step 3: Implement** `evaluate`, `run` and the `Commands::Guide(codescout::cli::guide::GuideArgs)` variant. `box` is public but built per project: its refusal reads `NOT SHOWN — the box guide is built per project: run codescout box help`. `run` prints `stdout` and exits with `code`. The doc comment of the variant states the exit contract in the style of `HotView`.

- [ ] **Step 4: Run the tests and a live call**

Run: `scripts/with-slot.sh cargo test --lib cli::guide` then `cargo run -q -- guide context-miner | head -3`
Expected: PASS; the live call prints `# Context miner` within its first lines.

- [ ] **Step 5: Commit** (codescout)

```bash
git add -- src/cli/guide.rs src/cli/mod.rs src/main.rs
git commit -m "feat(cli): codescout guide <topic> prints a public guide" -- src/cli/guide.rs src/cli/mod.rs src/main.rs
```

---

