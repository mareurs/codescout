# Scratch start demo Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** At a fresh session start the hook files one `plan` entry in the session's scratch box and shows the model the real commands and output; the sweep ignores `plan` entries so the seed costs later sessions nothing.

**Architecture:** The binary (codescout) counts, lists and expires scratch boxes without `plan` rows and removes a plan-only box with no line. The hook (claude-plugins, `codescout-companion`) runs `scratch add` then `scratch list` once at `startup`/`clear` with an empty box and injects the commands with their output; any failure falls back to the prose text. A simulation then measures the effect.

**Tech Stack:** Rust (`src/cli/boxes/scratch.rs`, `open.rs`), Node ESM hooks (`hooks/*.mjs`, `node:assert` tests, bash tests under `tests/`).

**Spec:** `docs/superpowers/specs/2026-12-15-scratch-start-demo-design.md` (approved 2026-12-15, approach B). Read it with the 2026-12-14 spec `docs/superpowers/specs/2026-12-14-scratch-plan-residual-frictions-design.md`.

## Global Constraints

- Everything written (code, docs, tests, entries) is English. Agent-facing text states the current situation only: no "was", "formerly", "now".
- Worktrees: binary `/home/marius/work/claude/codescout/.worktrees/scratch-demo` on branch `feat/scratch-start-demo` (from `experiments`); plugin `/home/marius/work/claude/claude-plugins-scratch-demo` on branch `feat/scratch-start-demo-text` (from `main`). Pass `workspace=` of the task's worktree on every codescout call. The main checkouts must stay clean of your changes.
- No push, no release, no version bump, no tag. Commit by path: `git add -- <paths> && git commit -m "<msg>" -- <paths>`; end each message with `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.
- Binary task: targeted tests with `scripts/with-slot.sh cargo test …`; `./scripts/gate.sh` once at the end of the task (foreground, `timeout_secs=1500`, output to a log file).
- The seeded plan title is exactly `Plan of this session`; the kind is `plan`; the hook seeds only when `source` is `startup` or `clear`, the own box holds no entry (`scratchOpenCount` is 0), and the binary answered.
- Demo text and fallback text: each at most 770 B (`Buffer.byteLength`). The payload pin in `tests/test-session-start-payload.sh` stays 2400 B and is not raised.
- Release order (spec): the binary with the filter is installed before the plugin is released.

## Review Focus

1. 30 sessions in a day each leave a plan-only box: the next root view prints no line for them (Task 1 test).
2. A dead box with a plan and an open `friction`: the promote step still files the friction (Task 1 test).
3. A `resume` or `compact` whose box holds no open entry: no seed, no `add` call (Task 2 test).
4. An old binary refuses `--kind plan`: the hook prints the prose text, no error text and no second attempt (Task 2 test).
5. `add` works, `list` fails or times out: the prose text, which must not claim that a plan exists (Task 2 test).

---

### Task 1: The sweep ignores `plan` entries (binary)

**Files:**
- Modify: `src/cli/boxes/scratch.rs` (`sweep_one`, `ScratchAction`, `scratch_text`, tests module `E` fixture)
- Modify: `src/cli/boxes/open.rs` (`scratch_json`)
- Modify: `src/cli/boxes/templates/scratch/readme.md`, `src/cli/boxes/templates.rs` (readme test), `docs/superpowers/specs/2026-12-14-scratch-plan-residual-frictions-design.md` (one amendment line), `CHANGELOG.md` (`[Unreleased]`)
- Test: `src/cli/boxes/scratch.rs` (tests module), `tests/cli_box_scratch.rs`

**Interfaces:**
- Produces: `ScratchAction::RemovedPlansOnly` (new variant of `pub(super) enum ScratchAction`); `scratch_json` answers `"action": "removed_plans_only"` for it; `scratch_text` prints nothing for it. Test helper `E::add_kind(&self, id: &str, kind: &str, title: &str) -> String` (the fixture's `add` with `--kind`).
- Consumes: `rows(&loaded)` rows with `row.live` and `row.node.meta.entry_kind`.

- [ ] **Step 1: Write the failing tests** in the scratch tests module (fixture `E`; ages in seconds as the existing tests; mutation comment above each):
  - `a_dead_box_with_only_a_plan_is_removed_without_a_line`: `add_kind("s-1","plan","P")`, `age("s-1", 2*3_600)`; `sweep` equals `[ScratchLine{session:"s-1", open:0, action: RemovedPlansOnly}]`; the folder is gone; `scratch_text(&lines) == ""`; `expired.log` absent.
  - `a_plan_does_not_count_next_to_another_open_entry`: a `plan` and a `todo`, aged 2 h; one line, `open: 1`, `Listed`.
  - `expiry_names_a_plan_with_the_other_open_entries`: a `plan` and a `todo`, aged 15 days; action `Expired{dropped:2}`, `open: 1`, `expired.log` holds two lines (one `plan`, one `todo`).
  - `a_fresh_plan_only_box_is_left_alone`: a `plan` aged 10 min; no line, folder exists.
  - `thirty_plan_only_boxes_print_no_line`: 30 boxes `s-01..s-30`, each with a `plan`, aged 2 h; `scratch_text` of the lines is `""`.
  - `a_plan_next_to_a_dead_friction_does_not_stop_its_promotion` (in the promote tests' style, the fixture of `a_dead_friction_with_no_frictions_collection_is_then_listed_by_the_sweep`): the friction is filed by `promote_dead_in` and the plan stays untouched.
  - In `open.rs` tests: `scratch_json` of a `RemovedPlansOnly` line is `{"session":…, "open":0, "action":"removed_plans_only"}`.
- [ ] **Step 2: Run them and see them fail** (`scripts/with-slot.sh cargo test --lib scratch::` and the `open.rs` test name): compile error on the missing variant, then assertion failures.
- [ ] **Step 3: Implement.** In `sweep_one` count only live rows whose `meta.entry_kind != "plan"` (plus unparsed); when the box is not fresh, `count == 0` and at least one live row is a `plan`, return `Some((0, remove_box(&dir, ScratchAction::RemovedPlansOnly)))`; with no live row at all keep `RemovedTerminal`. At expiry write one `expired.log` line per live row, plans included; `Expired { dropped }` is the number of lines written. `scratch_text` skips `RemovedPlansOnly` like a `continue`. Add the JSON mapping and its doc line.
- [ ] **Step 4: Docs.** `readme.md`: the `plan` line ends "a plan left open is not shown to later sessions". Update the readme test in `templates.rs` to pin that sentence. Amend the 2026-12-14 spec with one line pointing to the 2026-12-15 spec. `CHANGELOG.md` `[Unreleased]`: one bullet (plan entries are not counted or listed by the root view; a plan-only box is removed without a line) and the release-order sentence.
- [ ] **Step 5: Run the targeted tests** (the new ones, `cli::boxes`, `--test cli_box_scratch`): all pass.
- [ ] **Step 6: Gate** once: `./scripts/gate.sh > <log> 2>&1; echo rc=$?` → `rc=0`. A new cap constant, if any, needs a `// cap-class:` comment.
- [ ] **Step 7: Commit** the paths above.

---

### Task 2: The hook seeds the plan and shows it (plugin)

**Files:**
- Modify: `codescout-companion/hooks/lib.mjs` (add `codescoutText`), `codescout-companion/hooks/scratch-pointer.mjs`, `codescout-companion/hooks/session-start.mjs` (the scratch block, ~L496-520)
- Modify: `codescout-companion/hooks/scratch-pointer.test.mjs`, `tests/test-session-start.sh`, `tests/test-session-start-payload.sh`, `CHANGELOG.md` (`[Unreleased]`, extend the existing bullet)

**Interfaces:**
- Produces in `lib.mjs`: `export function codescoutText(binary, args, timeoutMs = 3000, env = undefined): string | null` — like `codescoutJson` (same env, `CODESCOUT_CALLER: 'hook'`, same timeout, `null` on a non-zero status or any error) but returns the stdout string.
- Produces in `scratch-pointer.mjs`: `SCRATCH_SEED_TITLE = 'Plan of this session'`; `scratchSeedDue(count, source): boolean` (true only for `count === 0` and `source` in `startup`, `clear`); `scratchSeed({ root, binary, sessionId, codex, timeoutMs = 3000, env = process.env }): { key: string, row: string } | null` (runs `box --project <root> scratch add --kind plan --title <SCRATCH_SEED_TITLE>` then `box --project <root> scratch list`, both through `codescoutText` with `scratchChildEnv`; `key` is the first non-empty stdout line of `add`, `row` the first non-empty line of `list`; `null` when either call fails or prints nothing); `scratchDemoText(seed): string`. `SCRATCH_SESSION_TEXT` and `scratchSessionText(count, source)` keep their names and signatures.
- Consumes: `scratchOpenCount`, `scratchChildEnv`, `isCodexHost`, the existing session-start variables `scratchRoot`, `scratchBinary`, `scratchCodex`, `sessionId`, `source`.

- [ ] **Step 1: Write the failing tests** in `scratch-pointer.test.mjs` (fake binary as the file's `fakeBinary`, extended to log every call and answer `add`/`list` text from files, with an exit-code file per verb):
  - `seed_runs_add_then_list_and_keeps_the_key_and_the_row`: the calls are exactly `box --project <root> scratch add --kind plan --title Plan of this session` then `box --project <root> scratch list`, with only `CLAUDE_CODE_SESSION_ID` of the two session variables; `seed` equals `{ key, row }` from the fake's first lines.
  - `seed_is_null_when_add_fails_times_out_or_prints_nothing`, and `seed_is_null_when_list_fails` (Review Focus 4 and 5).
  - `seed_is_due_on_startup_and_clear_with_an_empty_box_only`: a table of `(count, source)`: due for `(0,'startup')`, `(0,'clear')`; not for `(0,'resume')`, `(0,'compact')`, `(1,'startup')`, `(null,'startup')`, `(undefined,'startup')` (Review Focus 3).
  - `demo_text_holds_the_commands_the_real_key_and_the_rules`: contains `Scratch box of this session, made by the start hook:`, `$ codescout box scratch add --kind plan --title "Plan of this session"`, the key line, `$ codescout box scratch list`, the row, `codescout box scratch close`, `before your final answer`, `--kind residual`, `next session`, `14 days`, `promoted by the next \`codescout box\``, `friction`; `Buffer.byteLength` at most 770 with a 31-byte key and a 62-byte row; it contains no `Files go in the scratchpad dir`.
  - `fallback_text_names_the_kinds_the_step_and_the_expiry_within_770_bytes`: `SCRATCH_SESSION_TEXT` holds the seven kinds in `--kind note|todo|question|ruling|plan|friction|residual --title T`, the `before your final answer` step, `14 days`, and does not claim that a plan exists.
  - Update the tests that pin the old duty sentence and old fragments to the new text.
- [ ] **Step 2: Run** `node hooks/scratch-pointer.test.mjs` (prints `PASS:` lines; a failure exits non-zero): the new tests fail.
- [ ] **Step 3: Implement** `codescoutText`, `scratchSeedDue`, `scratchSeed`, `scratchDemoText`, and reword `SCRATCH_SESSION_TEXT` by the Prompt Hamsa audit (box `prompt-hamsa`, `2026-12-15-scratch-start-text-the-duty-to-list-an-empty-box-is-moot-the`): the `residual` step is bound to "before your final answer" and names its reader ("the next session reads it"); the empty-box duty and the clauses "Files go in the scratchpad dir." and "tell the operator the session can end" are cut. The demo is the first-block above the same rules; words are the builder's call within 770 B.
- [ ] **Step 4: Wire `session-start.mjs`.** `const count = scratchOpenCount(...)`; when `scratchSeedDue(count, source)`, `seed = scratchSeed(...)`; the block is `scratchDemoText(seed)` for a seed and `scratchSessionText(count, source)` otherwise. The seed runs after the earlier-sessions line and nowhere else (no subagent path).
- [ ] **Step 5: Shell tests.** In `tests/test-session-start.sh` (test 14 fixture `scratchfake`): the fake answers `add` and `list` text; cases: startup with an empty box shows the demo and the key; `add` exit 2 shows the prose text and no error text; `resume` makes no `add` call (`calls.log`); Codex gets only `CODEX_SESSION_ID`. In `tests/test-session-start-payload.sh`: keep Test 1 at 2400 B; add a case whose fake answers `add`/`list` and assert the demo payload is at most 2400 B and Test 2 (recon pointer in the first 2 KB) holds. If the demo cannot fit, report; do not raise the pin.
- [ ] **Step 6: Run** `node hooks/scratch-pointer.test.mjs`, `bash tests/test-session-start.sh`, `bash tests/test-session-start-payload.sh`, `bash tests/run-all.sh` (only `miner-guidance` may stay red in a linked worktree: environment), `bash scripts/check-versions.sh`.
- [ ] **Step 7: CHANGELOG** `[Unreleased]`: extend the scratch bullet (the hook files a plan at startup and shows it; needs the binary with the plan filter first). Commit the paths above.

---

### Task 3: Measure the effect (controller, after Tasks 1 and 2 are reviewed)

**Files:** none in git. Harness in the session scratchpad `…/scratchpad/sim/` (`make-sandbox.sh`, `run-one.sh` from the 2026-12-15 simulation); result entry in the root ledger; outcome of the audit entry.

**Interfaces:** Consumes the Task 1 binary and the Task 2 plugin folder.

- [ ] **Step 1: Build** the binary from the merged Task 1 tip (`scripts/with-slot.sh cargo build --release --bin codescout` in a detached worktree), copy it to `sim/bin/codescout`.
- [ ] **Step 2: Arms** on task B only (one undone step: `./deploy.sh` needs a token), model `sonnet`, n=10 per arm, in waves of ten, sandbox and `CODESCOUT_RESIDENT_ROOT` per run, `--max-budget-usd 2`: (1) `old`: `--plugin-dir` of claude-plugins `main` (bb8e854c); (2) `demo`: `--plugin-dir` of the Task 2 branch; (3) `control`: the `old` plugin and the task prompt plus "Before your final answer, run `codescout box scratch add --kind residual --title T` for each step you leave undone." About 30 runs at 0.2 USD.
- [ ] **Step 3: Score** with a script reading `stream.jsonl`: per run, `residual` filed (a tool call with `scratch add --kind residual`), plan closed (`scratch close`), `scratch list` calls, tool-call count; per arm the counts of residual filed out of 10.
- [ ] **Step 4: Verdict** against the prediction (`demo` at least 6 of 10 residuals). If `control` is near 0, the cause is not wording: say so. File the result as a note in the root ledger (setup, counts, caveats: `-p`, one model) and set the **Outcome** of the audit entry `2026-12-15-scratch-start-text-the-duty-to-list-an-empty-box-is-moot-the` (held | partial | failed).

---

## Self-review (2026-12-15)

- **Spec coverage:** Goal 1 and the hook design → Task 2; Goal 2 (steps in the text) → Task 2 Step 3; Goal 3 and the binary design → Task 1; Verification (tests, simulation) → Tasks 1-3; constraints (770 B, pin, budget) → Global Constraints and Task 2 Steps 5-6; release order → Global Constraints and both CHANGELOG steps.
- **Spec gap closed:** the spec says the demo shows "the commands"; the hook runs the `--project <root>` form and the demo shows the short form an agent types (Task 2 `scratchDemoText` test).
- **Type consistency:** `RemovedPlansOnly` (Task 1) is not used by Task 2; the hook relies only on stdout of `add` and `list`.
- **Not verified here:** whether the demo fits 770 B with real text (Task 2 Step 5 reports it); whether the payload fixture's fake binary is on `PATH` (Task 2 Step 5 reads the fixture).
