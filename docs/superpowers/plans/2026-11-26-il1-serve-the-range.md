# IL-1 Serves the Range Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A `read_file` line range of a source file returns the range whatever symbol it overlaps: no refusal, no note, no new key.

**Architecture:** Delete the IL-1 branch of `read_with_line_range` and the head-read exemption that only exists for it. Remove every prompt text that describes the refusal. Keep the usage classifier arm so history keeps its family. Task 1 is one commit (code, tests and prompt text together), because no surface may describe a refusal that no longer exists.

**Tech Stack:** Rust (codescout), prompt markdown in `src/prompts/`.

**Spec:** `docs/superpowers/specs/2026-11-26-il1-serve-the-range-design.md`

## Global Constraints

- `force=true` stays in the `read_file` input schema and does not fail a call that sends it. On a markdown path it keeps its meaning: raw lines, skip the heading route.
- No marker, key or note is added to a range answer.
- Do not re-add an overlap clause to Iron Law 1 text (hamsa [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]] refuted it).
- Agent-facing text states the current behavior only, with no history ("was removed", "formerly").
- Keep the arm `"il1_read_overlaps_symbol"` in `src/usage/db.rs` (line 1095 and the family list near line 1376), so old rows stay classified.
- Gate: `./scripts/gate.sh` before completing. In a linked worktree, run targeted tests per commit with `scripts/with-slot.sh cargo test`, and the gate once at integration.
- The shared checkout has peer sessions. Commit by pathspec after `git add -- <paths>` and `git diff --cached --name-only` (`docs/conventions/shared-checkout-commit-sequence.md`).

## Review Focus

- A markdown path with `force=true` and a range still returns raw lines (tests near `src/tools/read_file.rs` lines 5447 and 5499 must stay green).
- A continuation (`next`) of a long source range reads the same lines: the code near line 1547 adds `, force=true` for source only because the head-read exemption needed it; it must still name a call that works.
- A whole-file read of a large source file is still summarised, and the `force=true had no effect` note in `outline_hint` no longer names a refusal.
- `start_line=0` or `end_line < start_line` is still an `invalid line range` error.
- A range that overlaps several symbols, or none, returns the same bytes.

---

### Task 1: Serve the range, and remove the text that describes the refusal

**Files:**
- Modify: `src/tools/read_file.rs` (`read_with_line_range` near line 1374; `find_symbols_for_range` near line 2283; `outline_hint` near line 1626; the tool description near line 27; the `force` schema text at line 52; the continuation code near line 1547; the tests near lines 3245-3285 and 5599-5660)
- Modify: `src/prompts/source.md` (line 8)
- Modify: `src/prompts/guides/iron-laws-detail.md` (lines 18-30)
- Modify: `src/prompts/mod.rs` (`refusal_predicate` arm at line 743; test `il1_does_not_carry_the_refuted_overlap_clause` near line 4425)

**Interfaces:**
- Consumes: none from other tasks.
- Produces: `read_with_line_range` keeps its signature (`path, text, resolved, read_mtime, start, end, source_tag, ctx, force -> Result<Value>`). Its `force` argument keeps its meaning only for the continuation text.

- [ ] **Step 1: Write the failing tests** in `src/tools/read_file.rs`, in the test module that holds `head_read_fixture()`. Use that fixture and the `ctx_with_file` helper. Read the fixture first and pick one distinctive line inside lines 13-20.
  - `a_range_overlapping_a_symbol_is_served`: `{"path": "cfg.rs", "start_line": 13, "end_line": 20}` returns `Ok`, and `content` contains that distinctive line.
  - `force_does_not_change_a_source_range`: the same call with `"force": true` returns `content` equal to the call without it.
  - `a_range_starting_at_line_one_past_sixty_is_served`: `{"start_line": 1, "end_line": 61}` on `head_read_fixture()` plus 80 filler lines returns `Ok`.
  - `a_source_range_continuation_names_a_call_that_reads_on`: read a long source range that overflows its window, then call the `next` it names; the second answer starts at the line after the first answer's last shown line.

- [ ] **Step 2: Run them to see them fail.**
  Run: `scripts/with-slot.sh cargo test --lib read_file -- a_range_overlapping force_does_not_change a_range_starting a_source_range_continuation`
  Expected: the first three FAIL with `overlaps named symbol`; the fourth passes or fails by what the code does today (record which).

- [ ] **Step 3: Delete the refusal in `read_with_line_range`.** Remove `HEAD_END_MAX`, `is_head_read`, the `if !force && !is_head_read && …Source` block (the symbol match, `EXCESS_LINES_THAT_MATTER`, the hint and the `RecoverableError`), and `find_symbols_for_range` with any helper that only it uses. Keep the `invalid line range` check. Let `cargo clippy` find the dead items.

- [ ] **Step 4: Fix the continuation.** In the code that builds `force_arg` (near line 1547), carry `, force=true` only when the caller passed `force`. Delete the comment that explains the head-read exemption. Decide with the step-1 continuation test whether source still needs it; if the test passes without it, drop it.

- [ ] **Step 5: Rewrite the texts in `read_file.rs`.**
  - Tool description (line 27): replace the sentence "Source: a line range overlapping a symbol redirects to symbols(include_body=true); force=true bypasses." with one that says a line range returns exactly the lines asked, and `force=true` reads raw lines of a markdown file.
  - `force` schema description (line 52): must still contain the word `whole-file` (test `force_schema_says_what_a_whole_file_read_does`). Say: raw lines of a markdown file instead of the heading route; no effect on source; an oversized whole-file read is summarised either way.
  - `outline_hint` (near line 1626) and its doc comment: drop "bypasses the symbol-overlap refusal"; keep the forced note, the `start_line` advice, and the tests `outline_hint_*` green.
  - Rewrite the three tests at lines 5599-5660: `head_read_of_imports_is_allowed_though_symbols_overlap` stays; `non_head_read_overlapping_a_symbol_is_still_refused` and `head_read_past_the_window_is_still_refused` are deleted, because Step 1 tests replace them.

- [ ] **Step 6: Rewrite the prompt surfaces.**
  - `src/prompts/source.md` line 8: Iron Law 1 keeps "NEVER full-read source → symbols(path) overview, symbols(name=..., include_body=true) bodies" and "Line-range read_file is right for imports/glue", and drops "force=true overrides".
  - `src/prompts/guides/iron-laws-detail.md`: replace "Gate is overlap-based…" through the `force=true` paragraph with a paragraph that says a line range returns the lines asked, and `symbols` is the better tool for one definition's body. Keep the paragraph "The one anti-pattern". Line 219 (markdown `force=true`) stays.
  - `src/prompts/mod.rs`: delete the `"il1_read_overlaps_symbol"` arm of `refusal_predicate`. In test `il1_does_not_carry_the_refuted_overlap_clause`, keep the assertion that IL1 does not contain `overlaps a symbol`, and delete the assertion that IL1 contains `force=true`; update its doc comment to say the `force` mention left with the refusal.
  - Per `src/prompts/README.md`: `source.md` feeds the server-instructions slice, which never bumps `ONBOARDING_VERSION`. Bump it only if a change reaches the `onboarding_prompt` slice or `builders.rs`; check with `grep -rn "iron-laws-detail\|il1" src/prompts/builders.rs`.

- [ ] **Step 7: Run the targeted tests.**
  Run: `scripts/with-slot.sh cargo test --lib read_file` and `scripts/with-slot.sh cargo test --lib prompts` and `scripts/with-slot.sh cargo test --lib usage::db`
  Expected: all PASS, including the four new tests. `usage::db` tests that name `overlaps named symbol` (lines 4645, 5924) stay green because the classifier arm is kept.

- [ ] **Step 8: Run the gate.**
  Run: `./scripts/gate.sh`
  Expected: exit 0. Clippy with `-D warnings` is the check that Step 3 left no dead helper.

- [ ] **Step 9: Commit** the five files by pathspec, message `feat(read_file): a source range read returns the range; IL-1 no longer refuses`, citing the spec path.

### Task 2: Mark the change for the evaluation

**Files:**
- Modify: the T-36 entry `docs/boxes/codescout/tool-usage-patterns/2026-11-26-t-36-read-file-past-a-symbol-needs-force-true-and-agents.md`

**Interfaces:**
- Consumes: the merge date and SHA of Task 1.
- Produces: the dates the evaluation reads.

- [ ] **Step 1: Add one line to T-36** with `codescout box codescout/tool-usage-patterns edit <entry> --old '**Ideal.**' --new '**Change merged <date> (<sha>, patch-id <id>).** Evaluate on the 14 full days after that day with `files/<entry>/il1_baseline.py`; review thresholds are in the spec.\n\n**Ideal.**'`. Get the patch-id with `git show <sha> | git patch-id --stable`.
- [ ] **Step 2: Commit** the entry by pathspec.
- [ ] **Step 3 (after the 14 days): Run the evaluation.**
  Run: `python3 -I docs/boxes/codescout/tool-usage-patterns/files/<entry>/il1_baseline.py .codescout/usage.db <first day after the merge day>`
  Expected: per-day rows. Compare with the baseline file in the same folder against the review thresholds of the spec (median bytes per source range read above 4.8 KB, or `symbols` calls per session down by half). Record the result in T-36.

## Self-Review

- Spec coverage: serving the range, `force` accepted, no marker, texts changed, classifier kept, evaluation. Each is in Task 1 or 2.
- The spec names `src/prompts/mod.rs` lines 4427-4438 and the family text at line 743: both are in Step 6.
- Types: no new type or function. `read_with_line_range` keeps its signature.
