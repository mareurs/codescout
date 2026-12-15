> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 2 section after the line of dashes.

# Scratch start demo Implementation Plan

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

