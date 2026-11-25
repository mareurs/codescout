# get_guide, box first — Step 1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. Work in a linked worktree made with superpowers:using-git-worktrees, branch `feat/get-guide-box-first-20261125` from `experiments`. Use the codescout tools (`symbols`, `read_file`, `grep`, `edit_code`, `edit_file`, `run_command`) for every read and edit.

**Goal:** `get_guide` lists only `box` and `scribe`; `get_guide("box")` shows the real `codescout box help` output plus the citation grammar; no advertising text points at a non-public topic.

**Architecture:** `GUIDE_TOPICS` stays the internal registry (guard, opener, delivery read it, unchanged). A new `PUBLIC_GUIDE_TOPICS` drives what `GetGuide` lists. `box` is composed at call time from `core::help_text` and the citation sections of `tracker-conventions.md`; a parent's fetch marks the box CLI's card as seen. An internal topic named exactly still returns its body (transition until step 2).

**Tech Stack:** Rust (codescout MCP server), Markdown prompt bodies, Node test runner (companion repo).

**Spec:** `docs/superpowers/specs/2026-11-25-get-guide-box-first-design.md` (approved 2026-11-25). Read it first.

## Global Constraints

- Public topics, exactly: `box`, `scribe`. Unknown-topic reply lists exactly those.
- `untrusted-content` appears nowhere after this plan; its file is deleted.
- `librarian` stays in `GUIDE_TOPICS` (the destructive-call guard reads its `serves:` sections).
- `server_instructions` static slice ≤ 1900 characters (`STATIC_SLICE_CHAR_BUDGET`). Do not bump `ONBOARDING_VERSION` (no change to the `onboarding_prompt` slice or `builders.rs`).
- `scribe` guide ≤ 2200 bytes, ASCII, no `docs/`, `src/`, `.codescout/`, no history words (existing test).
- `SUBAGENT_OPENING_BODY` ≤ 400 bytes.
- Agent-facing text states the current situation only (`src/prompts/README.md` rules 9, 10).
- Keep the `<!-- auto-injected` prefix of delivered blocks: the companion's `wake-on-job-end.mjs:59` cuts at it.
- In the worktree run targeted tests per commit (`scripts/with-slot.sh cargo test ...`); run `./scripts/gate.sh` once at integration. Commit path-scoped (`git commit -- <paths>`), message style `type(scope): sentence`, trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. **A client that validates the schema enum** rejects `get_guide("librarian")` before it reaches the server, so the B transition door is shut for that client. Expected: the door works from Claude Code. Pinned by the fresh-session probe in Task 6.
2. **A session with no id** (Codex, a script, an anonymous ledger) fetches `box`. Expected: the body arrives, nothing is stamped, nothing panics. Test in Task 3.
3. **A subagent fetches `box` first.** Expected: the parent's next `codescout box <key>` still prints the full card. Test in Task 3.
4. **An old pointer `get_guide("tracker-conventions")`** (other repositories' `CLAUDE.md`, older system prompts). Expected: it still returns its body. Test in Task 2.
5. **A second `get_guide("box")` in one session.** Expected: same body, the existing repeat note, the stamp stays idempotent. Test in Task 3.

---

### Task 1: Companion text names only public topics (repo `../claude-plugins`)

This lands and is released first. The release itself (version bump, cache refresh on the four profiles `~/.claude`, `~/.claude-sdd`, `~/.claude-kat`, `~/.claude-stef`) is the operator's gate; this task stops at the commit.

**Files:**
- Modify: `codescout-companion/hooks/subagent-guidance.mjs` (the `• Orientation:` line, about line 137)
- Modify: `codescout-companion/skills/tracker-hygiene/SKILL.md:465`
- Test: `codescout-companion/hooks/subagent-guidance.test.mjs`

**Interfaces:** none consumed or produced.

- [ ] **Step 1: Write the failing test** `agent-facing companion text names only public get_guide topics` in `subagent-guidance.test.mjs`: walk `hooks/*.mjs` (skip `*.test.*`) and `skills/**/*.md`; for each match of `/get_guide\(\s*\\?["']([a-z-]+)\\?["']\s*\)/g` assert the topic is in `['box', 'scribe']`; also assert the rendered subagent message contains none of `untrusted-content`, `project-activation-bootstrap`. Report `file:line` on failure.
- [ ] **Step 2: Run it** — `node --test hooks/subagent-guidance.test.mjs` in `codescout-companion/`. Expected: FAIL naming `subagent-guidance.mjs` and `SKILL.md:465`.
- [ ] **Step 3: Edit the text.** Replace the `• Orientation:` sentence up to `always returns the full body.` with: `• Tracking work (bugs, decisions, notes): run \`codescout box\` for the boxes of this project and \`codescout box find "<words>"\` before you file.` Keep the `Verify at the bytes` paragraph. In `SKILL.md:465` drop the parenthesised `get_guide("workspace-state")` pointer and keep the sentence.
- [ ] **Step 4: Run it** — same command. Expected: PASS; then run `node --test hooks/` and expect no new failure.
- [ ] **Step 5: Commit** in `../claude-plugins`: `git commit -- codescout-companion/hooks/subagent-guidance.mjs codescout-companion/hooks/subagent-guidance.test.mjs codescout-companion/skills/tracker-hygiene/SKILL.md` with `fix(companion): subagent text points at codescout box, not at internal get_guide topics`. Tell the operator the release is due before Task 6's probe.

### Task 2: Public topic list and the removal of `untrusted-content`

**Files:**
- Modify: `src/prompts/mod.rs` (`GUIDE_TOPICS`, `PULL_ONLY_GUIDE_TOPICS`, `topic_body`, new const)
- Modify: `src/tools/guide.rs` (`description`, `input_schema`, `call` listing and unknown-topic reply, tests)
- Delete: `src/prompts/guides/untrusted-content.md`

**Interfaces:**
- Produces: `pub const PUBLIC_GUIDE_TOPICS: &[&str] = &["box", "scribe"];` in `src/prompts/mod.rs`. `box` is public but not in `GUIDE_TOPICS` (its body is built at call time, Task 3); every other public topic is in `GUIDE_TOPICS`.

- [ ] **Step 1: Write the failing tests** in `src/tools/guide.rs` tests (replace `get_guide_lists_topics_with_no_arg`, `no_arg_summaries_cover_every_topic`, `schema_enum_matches_registered_topics` where they assert the old set):
  - `no_arg_lists_exactly_the_public_topics`: `call(json!({}))` → `topics == ["box", "scribe"]` (order of `PUBLIC_GUIDE_TOPICS`), `summaries` keys equal that set.
  - `schema_enum_is_the_public_set`: `input_schema()["properties"]["topic"]["enum"] == json!(["box", "scribe"])`.
  - `unknown_topic_lists_only_public_topics`: `call(json!({"topic":"nope"}))` is a `RecoverableError` whose hint is `available topics: box, scribe`.
  - `an_internal_topic_named_exactly_still_returns_its_body`: for `librarian` and `tracker-conventions`, `call` returns `body == topic_body(t).unwrap()`.
  - `untrusted_content_is_gone`: `topic_body("untrusted-content").is_none()`, and `call(json!({"topic":"untrusted-content"}))` is the unknown-topic error.
  - In `src/prompts/mod.rs` tests, `public_topics_are_registered_and_the_guard_topic_stays`: every `PUBLIC_GUIDE_TOPICS` entry except `box` is in `GUIDE_TOPICS`; `GUIDE_TOPICS` contains `librarian`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib tools::guide::tests` and `scripts/with-slot.sh cargo test --lib prompts::tests::public_topics`. Expected: FAIL (const missing, set mismatch).
- [ ] **Step 3: Implement.** Add `PUBLIC_GUIDE_TOPICS`. Remove `untrusted-content` from `GUIDE_TOPICS`, `PULL_ONLY_GUIDE_TOPICS`, `topic_body`, the summaries and the old test assertion; delete the file. `GetGuide` keeps `topics` (all registered bodies) for exact-name dispatch; the no-argument listing, the summaries, the schema enum and the unknown-topic hint read `PUBLIC_GUIDE_TOPICS`. Summaries: `box` → `"the box CLI card (codescout box help, live) and the citation grammar"`, `scribe` → its current summary. Description: `"Box workflows and conventions. Omit topic to list the guides: box (the box CLI card and citation grammar), scribe (hand tracker edits to a background fork)."` Until Task 3 lands, `call` for `box` may return the unknown-topic error; Task 3's tests own its body.
- [ ] **Step 4: Run** the commands of Step 2 plus `scripts/with-slot.sh cargo test --lib every_guide_topic_is_triggered_xor_declared_pull_only` and `scripts/with-slot.sh cargo test --lib tools::core::guide_emit`. Expected: PASS (the guard tests prove the guard still holds `doc.move`/`doc.delete`).
- [ ] **Step 5: Commit** `git commit -- src/prompts/mod.rs src/tools/guide.rs src/prompts/guides/untrusted-content.md` with `feat(guide): get_guide lists box and scribe; untrusted-content is gone`.

### Task 3: The `box` topic: live card, citation grammar, seen once

**Files:**
- Modify: `src/cli/boxes/core.rs` (new `mark_card_seen`)
- Modify: `src/tools/guide.rs` (`box` dispatch, two helpers, tests)

**Interfaces:**
- Consumes: `PUBLIC_GUIDE_TOPICS` (Task 2); `core::help_text(root: &Path, key: Option<&str>, verb: Option<&str>) -> Result<String>` (ignores `root` when `verb` is `None`); `core::first_box_call(&Session) -> bool`; `core::Session::new(Option<String>, Option<PathBuf>)`; `crate::cli::call::guide_hints_dir() -> Option<PathBuf>`; `GuideLedger::{key, caller_is_subagent}`.
- Produces:
  - `pub fn mark_card_seen(session: &Session) -> bool` in `src/cli/boxes/core.rs`: inserts `CARD_TOPIC` into the `box-<id>` ledger; `false` without an id; same ledger and topic as `first_box_call`.
  - `fn box_topic_body() -> String` in `src/tools/guide.rs`.
  - `fn stamp_box_card(ledger: &GuideLedger, hints_dir: Option<PathBuf>) -> bool` in `src/tools/guide.rs`: `false` for a subagent or an unkeyed ledger, else `mark_card_seen(&Session::new(ledger.key().map(String::from), hints_dir))`. **The id is the ledger's current key, never the process environment.** After `/clear` the server process keeps the old `CLAUDE_CODE_SESSION_ID` while the ledger is rekeyed to the new conversation (memory `claude-code-mcp-env`, lifecycle matrix). A stale id would stamp the wrong file, and the card would never print again: the unsafe direction. A mismatch with the CLI's id (an operator-set `CODESCOUT_SESSION_ID`) only costs a repeated card.

- [ ] **Step 1: Write the failing tests.**
  - core.rs: `mark_card_seen_makes_the_next_box_call_print_the_core_line_only` — tempdir; `mark_card_seen(&Session::new(Some("s1".into()), Some(dir)))` is `true`, then `first_box_call` on the same session is `false`; with `Session::none()` it returns `false`.
  - guide.rs: `box_body_is_the_live_help_then_the_citation_grammar` — `box_topic_body()` contains the line `` `codescout box help` prints: ``, contains `core::help_text(Path::new("."), None, None).unwrap()` byte for byte inside a ```` ```text ```` fence, contains `` `codescout box` lists the boxes of this project; `codescout box <key>` opens one. ``, contains `## Citing` and `**Rests on:**`, and does not contain `A file outside` (the layout paragraph is not copied).
  - guide.rs: `get_guide_box_returns_the_composed_body` — `call(json!({"topic":"box"}))` → `body == box_topic_body()`.
  - guide.rs: `a_parent_fetch_stamps_the_card_and_a_subagent_or_anonymous_one_does_not` — a ledger keyed `s1` stamps (`true`, then `first_box_call` for `s1` is `false`); a ledger keyed `s2` with `set_caller_is_subagent(true)` returns `false` and `first_box_call` for `s2` stays `true`; an unkeyed ledger returns `false`.
  - guide.rs: `a_second_box_fetch_keeps_the_body_and_the_stamp` — two calls return the same body; the second carries the existing repeat note.
  - guide.rs: `a_rekeyed_ledger_stamps_the_new_conversation` — a ledger keyed `old`, then `rekey("new")` (`GuideLedger::rekey(&mut self, session: &str)`), then `stamp_box_card`: `first_box_call` for `new` is `false` and for `old` is `true`. The test sets no environment variable.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib cli::boxes::core::tests::mark_card_seen` and `scripts/with-slot.sh cargo test --lib tools::guide::tests`. Expected: FAIL (functions missing).
- [ ] **Step 3: Implement.** Body layout, exact copy:

  ````
  # Boxes

  `codescout box` lists the boxes of this project; `codescout box <key>` opens one.

  `codescout box help` prints:

  ```text
  <help_text output, verbatim>
  ```

  <tracker-conventions.md from its `## Citing` heading to the end>
  ````

  Slice the citation part at the first line that is exactly `## Citing`; a missing heading is a build-time invariant (a test, not a runtime fallback). In `call`, `box` takes the same ledger path as a registered topic (insert `box`, first-fetch or repeat note), then `stamp_box_card(&ledger, guide_hints_dir())`. The session id for the stamp is the parent ledger's key; Task 6 checks that it equals `CLAUDE_CODE_SESSION_ID` in a live session.
- [ ] **Step 4: Run** the commands of Step 2 plus `scripts/with-slot.sh cargo test --lib guide_hint_tests`. Expected: PASS (`explicit_get_guide_first_does_not_suppress_the_opener` still holds for `box`).
- [ ] **Step 5: Commit** `git commit -- src/cli/boxes/core.rs src/tools/guide.rs` with `feat(guide): get_guide("box") shows the live box card and the citation grammar, and marks the card seen`.

### Task 4: Advertising texts point at boxes

**Files:**
- Modify: `src/prompts/source.md` (Iron Law 6, `## Deeper guidance`)
- Modify: `src/prompts/guides/project-activation-bootstrap.md`, `src/prompts/guides/project-activation-bootstrap-subagent.md`
- Modify: `src/prompts/memory-templates.md` (system-prompt section, next to the `scribe` pointer at line 271)
- Modify: `CLAUDE.md:35`, `CLAUDE.md:39`
- Modify: `src/prompts/mod.rs` tests (`subagent_opening_body_is_a_pointer_and_keeps_always_verify`, new scan test)
- Fixtures: re-render only the `tests/fixtures/prompt_surfaces/` files this change explains.

**Interfaces:** Consumes `PUBLIC_GUIDE_TOPICS` (Task 2).

- [ ] **Step 1: Write the failing tests** in `src/prompts/mod.rs` tests:
  - `no_advertising_text_names_a_non_public_guide`: read `src/prompts/source.md`, both bootstrap bodies, `guides/scribe.md`, `guides/tracker-conventions.md`, `memory-templates.md`, `workspace_onboarding_prompt.md`, `.codescout/system-prompt.md`, `.codescout/harness.md`, `CLAUDE.md`, and `GetGuide::new().description()`; for each `get_guide("X")` or `get_guide('X')` (regex `get_guide\(\s*["']([a-z-]+)["']\s*\)`) assert `X` is in `PUBLIC_GUIDE_TOPICS`; report `file:line`. This scope is the spec's advertising set narrowed to public and opener bodies: internal guide bodies and Rust hints still resolve under decision B and wait for step 2.
  - `the_openers_send_tracking_work_to_boxes`: the full bootstrap contains `codescout box find "<words>"` and none of `kind="bug"`, `untrusted-content`, `error-handling`; the subagent body contains `codescout box` and not `get_guide("project-activation-bootstrap")`.
  - Update `subagent_opening_body_is_a_pointer_and_keeps_always_verify`: keep `≤ 400`, `ALWAYS VERIFY`, `EXPLORATION PROTOCOL`; replace the `get_guide("project-activation-bootstrap")` assertion with the `codescout box` one above.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib prompts::tests`. Expected: FAIL naming `source.md`, the bootstrap, `CLAUDE.md:39`.
- [ ] **Step 3: Edit the texts.**
  - Iron Law 6: `6. Subagents see only your brief. Name prior results, paths, symbols — at every spawn. Re-discovery is your dispatch defect, not theirs.`
  - `## Deeper guidance` body: `Tracking work (bugs, decisions, notes) → get_guide("box"). A tracker job for a background fork → get_guide("scribe").`
  - Full bootstrap: replace the bug bullet with `- Bug or tracking work: \`codescout box\` lists this project's boxes; search with \`codescout box find "<words>"\` before you file, and do not file a known item again.`; delete the topic-list bullet; in "brief them", drop the sentence about naming a guide topic.
  - Subagent body: `Your orientation is the codescout EXPLORATION PROTOCOL you were given at start. For tracking work run \`codescout box\`.` then the `ALWAYS VERIFY` line.
  - `memory-templates.md` (system-prompt section): add, before the `scribe` line, `Tracking work goes to a box: run \`codescout box\`, and get_guide("box") for the card and the citation grammar.` (README rule 11: a pointer acts only from the system prompt; precedent, no `ONBOARDING_VERSION` bump.)
  - `CLAUDE.md:39`: `Trackers are boxes (\`codescout box\`); the box card and the citation grammar → \`get_guide("box")\`.` `CLAUDE.md:35`: keep, it names no topic.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --lib prompts::tests`, `scripts/with-slot.sh cargo test --lib prompt`, `scripts/with-slot.sh cargo test --lib guide_hint_tests`, `scripts/with-slot.sh cargo test --lib redesign_invariants`. Expected: PASS, including `source_md_under_cap`. Re-render a prompt-surface fixture only when its diff is this change; inspect the diff first.
- [ ] **Step 5: Commit** `git commit -- src/prompts/source.md src/prompts/guides/project-activation-bootstrap.md src/prompts/guides/project-activation-bootstrap-subagent.md src/prompts/memory-templates.md src/prompts/mod.rs CLAUDE.md <fixtures>` with `docs(prompts): the openers and the server slice send tracking work to codescout box`.

### Task 5: `scribe` writes in place and goes to main only on a refusal

**Files:**
- Modify: `src/prompts/guides/scribe.md:21`
- Test: `src/prompts/mod.rs` (`scribe_guide_carries_its_required_content_within_its_size_cap`)

- [ ] **Step 1: Update the test.** Replace the required `` "`--project <main>` right after `box`" `` with `"Only when the box refuses a linked worktree, put `--project <main>` right after `box`"`, and add `"Write in the current checkout."`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib scribe_guide_carries_its_required_content_within_its_size_cap`. Expected: FAIL.
- [ ] **Step 3: Edit line 21** to: `- Write in the current checkout. Only when the box refuses a linked worktree, put \`--project <main>\` right after \`box\`; \`<main>\` is the first line of \`git worktree list\`, and you commit those paths with \`git -C <main>\`.`
- [ ] **Step 4: Run** the Step 2 command. Expected: PASS, body ≤ 2200 bytes.
- [ ] **Step 5: Commit** `git commit -- src/prompts/guides/scribe.md src/prompts/mod.rs` with `fix(scribe): write in the current checkout; --project <main> only on a refusal`.

### Task 6: Prove it, integrate, probe live

- [ ] **Step 1: Mutation probes** with `./scripts/mutation-probe.sh` (`docs/PROBES.md`), one at a time, each restored after: (a) re-add `get_guide("librarian")` to `source.md` → `no_advertising_text_names_a_non_public_guide` fails; (b) drop `librarian` from `GUIDE_TOPICS` → `public_topics_are_registered_and_the_guard_topic_stays` and the `guide_emit` gate tests fail; (c) make `stamp_box_card` ignore `caller_is_subagent` → the Task 3 subagent test fails; (d) copy a fixed card string into `box_topic_body` and change one byte of `CARD` → `box_body_is_the_live_help_then_the_citation_grammar` fails. Record each observed pass/fail in the task report; a surviving mutation means the owning test is strengthened.
- [ ] **Step 2: Integrate.** Merge the branch into `experiments` per `docs/RELEASE.md`; run `./scripts/gate.sh` (or `--check` without identity) once. Expected: green. Record each commit as SHA + patch-id.
- [ ] **Step 3: Operator gates.** Ask the operator to release the companion (Task 1) on all four profiles, then run `./scripts/rb.sh` and `/mcp`.
- [ ] **Step 4: Fresh-session probe** (a new conversation; a reconnect keeps the old `initialize.instructions`): check `initialize.instructions` has the new `## Deeper guidance` line and Iron Law 6; `get_guide()` lists `box`, `scribe`; `get_guide("box")` shows the card; then `codescout box bugs` prints the `core:` line, not the card; `get_guide("librarian")` returns its body (Review Focus 1); `get_guide("untrusted-content")` is unknown; the first `doc.delete` through `codescout call doc` in an identified session is still held with `executed: false`.
- [ ] **Step 5: Notice and residuals.** `post_notice` the merged change (title names `get_guide` and `codescout box`; refs: the spec, this plan, the merge SHA). Run `codescout box check` and handle entries anchored on `src/prompts/source.md` or the bootstrap that the change marks suspect.
