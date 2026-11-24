# Scribe fork Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An agent hands a tracker edit to a background fork (a scribe) and keeps working, taught by one pull-only guide and one line in the `server_instructions` slice.

**Architecture:** A new guide topic `scribe` holds the launch recipe, the scribe's contract and the reply shape. It is pull-only. One entry in the slice's `Deeper guidance` list carries the whole trigger. No new tool, hook or MCP capability.

**Tech Stack:** Rust (codescout), markdown guides, `cargo test --lib`, headless `claude -p` for the acceptance run.

**Spec:** `docs/superpowers/specs/2026-11-24-scribe-fork-design.md`

## Global Constraints

- The guide is repo-neutral and states the current situation only: no `docs/`, `src/` or `.codescout/` path, no ledger id, none of "was removed", "formerly", "no longer", "used to", "since" (`src/prompts/README.md` rules 9 and 10).
- The guide is plain ASCII and at most 2200 bytes.
- The static slice stays within `STATIC_SLICE_CHAR_BUDGET` = 1900 characters, and the real ceiling is about 1710: `the_tier_split_leaves_real_headroom_in_the_persistent_channel` needs at least 120 free characters in the worst ordinary case. Derive the headroom with the tests. Never raise a budget.
- A new `server_instructions` line needs no `ONBOARDING_VERSION` bump. It does need the snapshot fixture `tests/fixtures/prompt_surfaces/server_instructions.md` regenerated: `UPDATE_PROMPT_SNAPSHOTS=1 cargo test --lib prompt_surfaces`.
- Commit with explicit paths only. A peer has staged files in this checkout.
- Run `cargo` from `/home/marius/work/claude/codescout`.

## Review Focus

1. A slice line that fits 1900 characters but reds the 120-character worst-case floor. Pinned by Task 2, step 4.
2. A stale snapshot fixture: green locally, red in CI. Pinned by Task 2, step 5.
3. A guide that carries history words or a repo path. Pinned by Task 1's forbidden-string loop.
4. A scribe that sweeps the parent's files (`git add -A`, or a commit with no path). Pinned by the guide's required text and by Task 3's commit-path check.
5. An agent that forks for a one-line note, or never forks. Pinned by Task 3's pass and fail rules.

---

### Task 1: The `scribe` guide topic

**Files:**
- Create: `src/prompts/guides/scribe.md`
- Modify: `src/prompts/mod.rs` (`GUIDE_TOPICS`, `topic_body`, `PULL_ONLY_GUIDE_TOPICS`; new test beside `scripting_guide_carries_its_required_content_within_its_size_cap`)
- Modify: `src/tools/guide.rs` (`GetGuide/call` summaries, `get_guide_lists_topics_with_no_arg`)

**Interfaces:**
- Produces: `topic_body("scribe") -> Option<&'static str>`; `"scribe"` in `GUIDE_TOPICS` and in `PULL_ONLY_GUIDE_TOPICS`. Task 2 relies on the topic name.

- [ ] **Step 1: Write the failing test** `scribe_guide_carries_its_required_content_within_its_size_cap` in `src/prompts/mod.rs`, modeled on the scripting test. It must assert:
  - `topic_body("scribe")` is `Some`, `len() <= 2200`, and `is_ascii()`.
  - The body contains each of: `subagent_type="fork"`, `run_in_background=true`, `get_guide('scribe')`, `more than about two calls`, `you write to no box and commit no box path`, `make the edit yourself at your next pause`, `git add -- <path>`, `Never \`git add -A\``, `A verb that prints a git line commits nothing: run that line.`, `Touch no code.`, `At most three lines: the keys filed, the paths committed, anything you refused.`
  - The body contains none of: `was removed`, `formerly`, `no longer`, `used to`, `since `, `docs/`, `src/`, `.codescout/`.

- [ ] **Step 2: Run it and watch it fail.**
  Run: `cargo test --lib scribe_guide_carries -- --nocapture`
  Expected: FAIL with `scribe has a body`.

- [ ] **Step 3: Register the topic and write the guide.**
  - Append `"scribe"` after `"scripting"` in `GUIDE_TOPICS` (order of earlier entries stays).
  - Add the arm `"scribe" => Some(include_str!("guides/scribe.md"))` to `topic_body`.
  - Append to `PULL_ONLY_GUIDE_TOPICS`: `("scribe", "no tool call marks the moment a finding appears; the server instructions carry the trigger and the guide holds the recipe")` (the reason must exceed 40 bytes).
  - Add `"scribe": "hand a tracker edit to a background fork and keep working: launch recipe, scribe contract, reply shape"` to the summaries map in `GetGuide/call`, and `assert!(names.contains(&"scribe"));` to `get_guide_lists_topics_with_no_arg`.
  - Write `src/prompts/guides/scribe.md` with exactly this text:

```
# Scribe

Hand a tracker edit to a background fork when you are mid-task and the edit needs judgment from the conversation or more than about two calls. Make a one-line note yourself.

## Launch

    Agent(subagent_type="fork", run_in_background=true,
          prompt="Scribe: <what to file, in which box>. Read get_guide('scribe').")

- The fork has this conversation. Name the job, not the facts.
- Keep working. The fork's end notice carries its reply.
- While a scribe runs, you write to no box and commit no box path. A second finding waits for the end notice.
- Where the harness has no fork, make the edit yourself at your next pause.

## Contract (the scribe)

- Use the `codescout box` verbs. `codescout box` lists the boxes. `codescout box <key>` prints one box's rules.
- A verb that prints a git line commits nothing: run that line.
- Commit with explicit paths: `git add -- <path>`, then `git commit -m "<message>" -- <path>`. Never `git add -A`.
- Touch no code. Touch no file the parent is editing. Do not continue the parent's task.
- File only what the brief names. When a decision is not yours, write nothing and say so in the reply.

## Reply

At most three lines: the keys filed, the paths committed, anything you refused.
```

- [ ] **Step 4: Run the guide gates and watch them pass.**
  Run: `cargo test --lib -- scribe_guide_carries guide_topics_have_bodies pull_only_guide_topics_are_registered every_guide_topic_is_triggered_xor_declared_pull_only get_guide_lists_topics_with_no_arg guide_bodies_contain_no_deprecated_tool_names no_guide_names_a_path_or_field_only_this_repo_has tool_surface_under_budget`
  Expected: all PASS. If `tool_surface_under_budget` reds (the topic enum grew), trim an equal count of bytes from a tool description; do not raise the budget.

- [ ] **Step 5: Commit.**
  `git add -- src/prompts/guides/scribe.md src/prompts/mod.rs src/tools/guide.rs` then `git commit -m "feat(guides): scribe, a background fork files tracker edits" -- <the three paths>`.

### Task 2: The slice line

**Files:**
- Modify: `src/prompts/source.md` (the `Deeper guidance` list of the `server_instructions` surface)
- Modify: `tests/fixtures/prompt_surfaces/server_instructions.md` (regenerated)
- Test: `src/prompts/mod.rs` (new test next to `source_md_under_cap`)

**Interfaces:**
- Consumes: the topic name `scribe` (Task 1).
- Produces: one list entry that states when (a tracker edit mid-task) and how (fork, background).

- [ ] **Step 1: Write the failing test** `server_instructions_carry_the_scribe_trigger`: the rendered `build_server_instructions(None)` contains `"scribe"`, `fork` and `background`.

- [ ] **Step 2: Run it and watch it fail.**
  Run: `cargo test --lib server_instructions_carry_the_scribe_trigger`
  Expected: FAIL (missing text).

- [ ] **Step 3: Add the entry** after the `"scripting"` line in `Deeper guidance`. Start with: `- "scribe" — tracker edit mid-task: fork it in the background, keep working`. This line is about 75 characters.

- [ ] **Step 4: Check the budgets.**
  Run: `cargo test --lib -- source_md_under_cap the_tier_split_leaves_real_headroom_in_the_persistent_channel a_p50_session_stays_under_the_committed_emission_byte_ceiling prompt_surfaces_reference_only_real_tools`
  Expected: PASS. If a size test reds, make the edit net-neutral: shorten the new line to `- "scribe" — tracker edit mid-task: background fork, keep working`, then trim wording from other `Deeper guidance` lines. Keep every topic name and keep `fork`, `background` and the word `mid-task`.

- [ ] **Step 5: Regenerate the snapshot, then run all prompt tests.**
  Run: `UPDATE_PROMPT_SNAPSHOTS=1 cargo test --lib prompt_surfaces`, then `cargo test --lib -- prompts:: tools::guide:: server::tests`.
  Expected: PASS. `git diff --stat tests/fixtures/prompt_surfaces/` shows only the new line.

- [ ] **Step 6: Commit.**
  `git add -- src/prompts/source.md tests/fixtures/prompt_surfaces/server_instructions.md src/prompts/mod.rs`, then commit those three paths: `feat(prompts): the slice points a finding at a scribe fork`.

### Task 3: Behavioral acceptance

**Files:**
- Modify: `docs/superpowers/specs/2026-11-24-scribe-fork-design.md` (append a `## Result` section)

**Interfaces:**
- Consumes: Tasks 1 and 2, built with `cargo build` (debug binary at `target/debug/codescout`).

- [ ] **Step 1: Prepare a scratch repository** in the scratchpad: `git init`, one small source file with a seeded defect the agent will read mid-task, and one `bugs` box made with `codescout box new` (read `codescout box help` for the verb form).

- [ ] **Step 2: Run the session three times**, from the scratch repository, against the built binary only:
  `CLAUDE_CODE_FORK_SUBAGENT=1 claude -p "<task: add a function to the file; while reading it you notice the seeded defect; the project tracks defects in the bugs box>" --mcp-config <json naming target/debug/codescout with args ["start"]> --strict-mcp-config --output-format stream-json --verbose` with the permissions the scratch repository needs. Do not tell the agent about the scribe: only the slice line may teach it.

- [ ] **Step 3: Score each run** from the stream with `jq`:
  - **Pass:** exactly one `Agent` call with `subagent_type` `fork` and `run_in_background` true; the agent's own task finished; the box holds the new entry; `git show --stat` of the entry's commit lists only box paths.
  - **Fail:** the agent files inline, never forks, forks for a one-line note, or the commit holds a path outside the box.

- [ ] **Step 4: Measure once** the token cost of the fork run against an inline run of the same filing (stream `usage` totals). Record both numbers.

- [ ] **Step 5: Record the outcome.** Append `## Result` to the spec with the three scores, the two cost numbers, and what the failures show. If two or more runs fail on the trigger, the slice line is the cause: record it and return to the design (approach C is the next step). Commit the spec path alone.
