# Scratch box: plan, friction and residual kinds, promoted by default target Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A session files `plan`, `friction` and `residual` entries in its scratch box; `promote` knows where a friction and a residual go; `codescout box` moves them out of the box of a session that is gone.

**Architecture:** The kinds are template data plus the `USAGE` text. `promote` gets a default target per kind (a bare collection name, overridable by a role of `.codescout/box/roles.toml`) and forwards the destination's fields. The sweep is a new async step of `box::run`, beside `skeleton::ensure` and `pending::sweep`, that calls the same promote code before the root view reads the scratch boxes. `sweep_one` stays as it is. The start text of the companion plugin is rewritten last.

**Tech Stack:** Rust (`src/cli/boxes/`), Markdown template, Node (`codescout-companion` hook, repository `/home/marius/work/claude/claude-plugins/codescout-companion`).

**Spec:** `docs/superpowers/specs/2026-12-14-scratch-plan-residual-frictions-design.md`

## Global Constraints

- Everything written is English; agent-facing text states the current situation only, no history ("was", "formerly").
- Kinds: `note`, `todo`, `question`, `ruling`, `plan`, `friction`, `residual` (seven, in this order in the readme).
- Default targets: `friction` → `frictions`, `residual` → `residuals`. A role of `.codescout/box/roles.toml` with that name wins over the bare name.
- `promote` commits nothing; the sweep records pending paths through `Recorder` as `write::add` does. The sweep never touches the box of the caller (`Session::id`) or of a live session (`Liveness::Live`).
- An entry that cannot be promoted stays open; the expiry rule of `sweep_one` (1 hour with no open entry, 14 days with one, `expired.log`) is unchanged.
- Worktree work: targeted tests with `scripts/with-slot.sh cargo test`; `./scripts/gate.sh` once at integration. Commit by path, Co-Authored-By trailer as the session instructs.

## Review Focus

- A dead session's `friction` with no `frictions` collection in the checkout: the entry stays open, the root view still answers, exit 0. (Task 3 test 3.)
- A `friction` whose destination requires `severity`: promote supplies it, or the add is refused and the entry stays open. (Task 2 test 3.)
- Two sessions run `codescout box` on the same dead box: the second promote is refused by the duplicate-title rule of `add`; the scratch entry stays as the first run left it, no second target entry. (Task 3 test 4.)
- `codescout box` run in a linked worktree writes the promoted entries to that worktree's checkout. (Task 3 test 5.)
- A live Codex thread counts as not live (`Liveness`), so its box is promoted while it runs; a later `scratch list` shows the entries as `promoted`. Accepted; no test beyond Task 3 test 2.

---

### Task 1: Three new kinds

**Files:**
- Modify: `src/cli/boxes/templates/scratch/readme.md`, `src/cli/boxes/scratch.rs` (`USAGE`, ~L66), `src/cli/boxes/templates.rs` (test ~L1350)
- Test: `src/cli/boxes/templates.rs` (renamed test), `tests/cli_box_scratch.rs`

**Interfaces:**
- Produces: `entry_kinds` of the template = `[note, todo, question, ruling, plan, friction, residual]`.

- [ ] **Step 1: Write the failing tests.** Rename `the_scratch_template_is_a_singleton_session_box_with_four_kinds` to `…_with_seven_kinds` and assert the seven kinds above in that order. In `tests/cli_box_scratch.rs` add `scratch_add_takes_plan_friction_and_residual`: three `scratch add --kind <k> --title t<k>` calls exit 0 and `scratch list` shows three open entries.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib cli::boxes::templates` and `… --test cli_box_scratch`. Expected: FAIL (kinds refused).
- [ ] **Step 3: Edit the template readme.** Add the three kinds to `entry_kinds`. In the body add: `plan` ("the steps of this session; close `done` or `dropped`"), `friction` ("a call cost you a turn or a codescout surface misled you; `promote` files it in `frictions`"), `residual` ("work you leave undone; `promote` files it in `residuals`"). Add one line: a `friction` or `residual` that is open when the session is gone is promoted by the next `codescout box`. Change `USAGE` to `--kind note|todo|question|ruling|plan|friction|residual`.
- [ ] **Step 4: Run both commands again.** Expected: PASS.
- [ ] **Step 5: Commit** the four paths.

### Task 2: `promote` knows the target of a kind and forwards the destination's fields

**Files:**
- Modify: `src/cli/boxes/scratch.rs` (`promote`, ~L638), `src/cli/boxes/write.rs` (only if `declared_fields` is private: `pub(super)`)
- Test: `src/cli/boxes/scratch.rs` (`tests` module; use `add_for_test` and its checkout helpers)

**Interfaces:**
- Produces, in `scratch.rs`:
  - `const PROMOTE_TARGETS: &[(&str, &str)] = &[("friction", "frictions"), ("residual", "residuals")];`
  - `const PROMOTE_FIELDS: &[(&str, &str, &str)] = &[("friction", "severity", "med")];` (kind, field, value; sent only when the destination declares the field and the call gave none)
  - `fn target_of(root: &Path, kind: &str, to: Option<&str>) -> Result<String, String>`: with `to`, a name with no `/` that a role of `roles::load(root)` has becomes the role's address, anything else is returned as given; with no `to`, the `PROMOTE_TARGETS` name of `kind` goes through the same role lookup; with neither, `Err` naming the kinds that have a default ("`note` has no default target; give --to <box>/<collection>; kinds with one: friction, residual").
  - `async fn promote_entry(&self, found: &Found, to: &str, kind: Option<&str>, fields: &[(String, String)], place: &Place<'_>) -> Result<Outcome, anyhow::Error>`: the body of `promote` after the entry is chosen, unchanged in behaviour, with `fields` appended to `add_args` as `--<field> <value>`.
- `promote` keeps its words; `--to` becomes optional and any other `--<field> <value>` pair is forwarded as `fields` (parity with the core `promote` verb).

- [ ] **Step 1: Write the failing tests** (names exact):
  1. `promote_with_no_to_files_a_residual_in_the_collection_named_residuals`: the checkout holds a collection `residuals` (kind `residual`); `promote <entry>` exits 0; the entry is `promoted`; the target holds one entry whose body ends with `**Promoted from:**`.
  2. `promote_with_no_to_files_a_friction_in_frictions_with_the_default_severity`: the destination declares `severity` (required enum); the filed entry has `severity: med`.
  3. `a_given_severity_wins_over_the_default`: `promote <entry> --severity high` files `high`.
  4. `a_role_of_roles_toml_names_the_target`: `.codescout/box/roles.toml` has `frictions = "<box>/<other>"`; the entry lands there.
  5. `a_kind_with_no_default_and_no_to_is_refused_and_the_entry_stays_open`: a `note` gives `NOT DONE` naming `friction, residual`.
  6. `a_missing_default_collection_leaves_the_entry_open`: no `frictions` collection: the call is refused with the target's own refusal; the entry is `open`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib cli::boxes::scratch::tests::promote`. Expected: FAIL.
- [ ] **Step 3: Extract `promote_entry` and add `target_of`** as specified. Default fields: read the destination's declared fields with `write::declared_fields` (as `add` does) and add a `PROMOTE_FIELDS` pair only when declared and not already in `fields`.
- [ ] **Step 4: Run the same filter plus `cli::boxes::scratch`.** Expected: PASS, no existing scratch test changes.
- [ ] **Step 5: Commit** `scratch.rs` and `write.rs` if touched.

### Task 3: The sweep step of `box::run`

**Files:**
- Modify: `src/cli/boxes/scratch.rs` (add `promote_dead`), `src/cli/boxes/mod.rs` (`run`, ~L1455, after `pending::sweep`)
- Test: `src/cli/boxes/scratch.rs` (`expiry_tests` fixtures: `Liveness::Dead` closure, temp boxes dir) and `tests/cli_box_scratch.rs`

**Interfaces:**
- Consumes: `promote_entry`, `target_of`, `PROMOTE_TARGETS` (Task 2); `resident::scratch_boxes_dir`, `liveness_from(crate::platform::home_dir())` as `open_root` uses them.
- Produces: `pub(super) async fn promote_dead(args: &BoxArgs, cwd: &Path, session: &Session) -> Vec<String>`. It acts only when the call is the root view (no key, no verb, no help). For each session box that is not the caller's and not `Liveness::Live`, it loads the collection and, for each open entry of kind `friction` or `residual`, calls `promote_entry` with `target_of(root, kind, None)`; it never errors out: a refusal becomes a line. Returns one line per box that had entries, `scratch: <session id>: promoted <n>, left open <m> (<first refusal, one line>)`.
- `run` attaches the lines with `pending::attach_lines(&args, &mut done.outcome, "scratch_promoted", &lines)`, the way it attaches `skeleton` lines.

- [ ] **Step 1: Write the failing tests** (names exact):
  1. `the_root_view_promotes_the_friction_and_residual_of_a_dead_session`: dead box holds a friction, a residual and a note; after `run` of the root view the friction and residual are `promoted`, the targets hold one entry each, the note is `open`, and the output has one `scratch: <id>: promoted 2, left open 0` line.
  2. `a_live_session_and_the_callers_own_box_are_not_touched`.
  3. `a_dead_friction_with_no_frictions_collection_stays_open_and_the_view_answers`: exit 0, line says `left open 1`, the box is then handled by `sweep_one` as before (listed, with its expiry date).
  4. `a_second_run_does_not_file_a_second_entry`: run twice; the target holds one entry; the second run's line names the duplicate refusal or finds nothing open.
  5. `a_linked_worktree_promotes_into_its_own_checkout`: root view run with `--project <worktree>`; the entry's file is under the worktree.
  6. `the_json_root_view_carries_scratch_promoted`: with `--json` the lines are in a `scratch_promoted` array.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib cli::boxes::scratch` and `--test cli_box_scratch`. Expected: FAIL.
- [ ] **Step 3: Implement `promote_dead`** as specified, and call it in `run` next to `pending::sweep`, before the call evaluates, so the view shows what is left. Run it only for the root view call; no other verb pays for it.
- [ ] **Step 4: Run the filters again, then** `scripts/with-slot.sh cargo test --lib cli::boxes`. Expected: PASS.
- [ ] **Step 5: Commit** both paths.

### Task 4: This repository's roles and the prompt surfaces

**Files:**
- Create: `.codescout/box/roles.toml`
- Modify: any file of `src/prompts/` or `.codescout/system-prompt.md` that names the scratch kinds (find with `grep -rn "scratch" src/prompts .codescout/system-prompt.md`); `docs/superpowers/specs/2026-12-14-scratch-plan-residual-frictions-design.md` (Status line: approved, plan linked; drop "Not verified" items this plan settled)

- [ ] **Step 1: Write `.codescout/box/roles.toml`** with `[roles]`, `frictions = "quality/frictions"`, `residuals = "runtime/residuals"`.
- [ ] **Step 2: Run** `codescout box frictions list` and `codescout box residuals list`. Expected: both still list their entries (a live box of that key wins over a role).
- [ ] **Step 3: Update each prompt surface the grep finds** in the same change, per `src/prompts/README.md`. If none names scratch, say so in the commit message.
- [ ] **Step 4: Run** `./scripts/gate.sh`. Expected: all green.
- [ ] **Step 5: Commit** the paths.

### Task 5: The start text (repository `codescout-companion`, after Tasks 1-4 ship)

**Files:**
- Modify: `/home/marius/work/claude/claude-plugins/codescout-companion/hooks/scratch-pointer.mjs` (`SCRATCH_SESSION_TEXT`), `hooks/scratch-pointer.test.mjs`, the plugin version and changelog by that repository's own convention (read its CLAUDE.md first)

**Interfaces:**
- Produces: `SCRATCH_SESSION_TEXT`, at most 900 bytes, containing these exact fragments: `codescout box scratch add --kind`, the seven kind names, `14 days after the session stops`, `friction` and `residual` "are promoted by the next `codescout box`", and the end-of-work duty: "When you have no work left, run `codescout box scratch list`: do, close or promote each open entry; when none is open, tell the operator the session can end and propose it."

- [ ] **Step 1: Write the failing test** in `scratch-pointer.test.mjs`: the text includes every fragment above and `Buffer.byteLength(SCRATCH_SESSION_TEXT) <= 900`.
- [ ] **Step 2: Run** the plugin's test command (find it in the repository; the hook tests are `*.test.mjs`). Expected: FAIL.
- [ ] **Step 3: Rewrite `SCRATCH_SESSION_TEXT`**: instructions tied to steps (file a `plan` when you plan, a `friction` when a call cost you a turn, a `residual` when you leave work undone), then the expiry sentence, then the end-of-work duty. Keep `scratchSessionText` and the other exports unchanged.
- [ ] **Step 4: Run the plugin's tests.** Expected: PASS.
- [ ] **Step 5: Commit** in that repository. Do not release it before the binary of Tasks 1-4 is installed: the text names kinds an older binary refuses.
- [ ] **Step 6: Measure.** Give three fresh sessions a task that ends with no work left; count the ones that run `codescout box scratch list` before they stop. Record the count as a `friction` or `win` in `quality/frictions`. If fewer than two of three do, file a `residual` to add a `Stop` hook (spec, Revisit).

---

## Self-review (run 2026-12-14)

- **Spec coverage:** Goal 1 → Task 1; Goal 2 → Tasks 2 and 4 (D2); Goal 3 → Task 3 (D3); Goal 4 and D4 → Task 5; D5 → Task 1 Step 3. Non-goals respected: no template, no hook, `sweep_one` untouched.
- **Spec change:** D3 said "`sweep_one` promotes". Reconnaissance shows `show` and `gather_root` are sync while `write::add` is async, and `run` already holds async steps before the view (`skeleton::ensure`, `pending::sweep`). The step lives in `run`; `sweep_one` runs after it and finds fewer open entries. Amend D3 in Task 4 Step 3's spec edit.
- **Risk settled:** `promote` needs a `Place` (root, `Recorder`); `run` has `cwd`, the session and `project_root`, so the step builds one as `scratch::run` does.
- **Still unverified, checked by the tests above:** that a bare name (`frictions`, `residuals`) resolves in `write::add` to the one collection of that name (Task 2 tests 1-2 fail if not); that a `commit: batched` target records the pending path from the sweep (Task 3 test 1 checks the pending record).

## Execution notes

Three changes to the text above, made while the tasks ran:

- Task 2: `target_of` skips a role when a live box has the name (as `roles::apply` does), and the `--to` flags go through `consume_field_flag`, so only declared fields are forwarded.
- Task 3: test 5 became `a_linked_worktree_promotes_nothing` (the step runs only in the main checkout). The step is bounded (one try of the write lock, `SCRATCH_PROMOTE_BUDGET`) and converges (a duplicate that carries the entry's `**Promoted from:**` line marks the source promoted). `promote_dead_in` takes `now`, not `today`.
- Tasks 3 and 5: a box waits one hour after its last write before the step promotes it (`SCRATCH_FRESH_GUARD_SECS`); D3 said "at once".
