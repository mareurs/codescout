> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 1 section after the line of dashes.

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

