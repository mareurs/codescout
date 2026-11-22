# Box core part 1: residuals Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task by task. Steps use checkbox (`- [ ]`) syntax.

**Goal:** Close the residuals of box core part 1 that live in files no other session is editing: one wrong-section bug in `show`, the small output defects of `list` and `show`, the script guard in `names::script`, and four stale texts.

**Architecture:** No new module. Task 1 changes `src/cli/boxes/read.rs` (and, only if a helper is needed, `src/memory/intent/boxes.rs`). Task 2 changes `src/cli/boxes/names.rs`, `src/cli/boxes/core.rs` and `src/main.rs`.

**Spec:** `docs/superpowers/specs/2026-11-21-box-core-verbs-design.md`. The list of residuals: memory topic `research/box-core-part-1-deferred-20261121`. The first plan: `docs/superpowers/plans/2026-11-21-box-core-part-1-reads-and-card.md`.

## Global Constraints

- **Do not edit** `src/cli/boxes/mod.rs`, `src/cli/boxes/run_verb.rs`, `src/cli/boxes/commit.rs`, `src/cli/boxes/check.rs`, `tests/cli_box.rs`. Another session (frictions plan B) is editing them. If a step cannot be done without one of them, stop and report it as a concern. Do not work around it.
- **Reproduce first.** Each item below was read from the code or traced, not all were run. Write the failing test (or run the command) and see the failure before the fix. If an item is already fixed or is not real, report that and skip it. Do not invent a fix.
- Test first, one item at a time. Run targeted tests with `scripts/with-slot.sh cargo nextest run --no-default-features -E 'test(<name>)'`. Never run the whole gate: the controller runs it.
- Agent-facing text states the current situation only, with no history ("was", "formerly").
- Commit with the shared-checkout sequence in `docs/conventions/shared-checkout-commit-sequence.md`, only the paths of the task.

## File structure

| File | Task | Change |
|---|---|---|
| `src/cli/boxes/read.rs` | 1 | `show` Now lookup, `show --json` key, usage line, `list` no-hit note, module doc, tests |
| `src/memory/intent/boxes.rs` | 1 | only if a small `pub(crate)` helper next to `entry_section` is needed |
| `src/cli/boxes/names.rs` | 2 | `script` refuses names that never run a script |
| `src/cli/boxes/core.rs` | 2 | `help_text` comment; `box <key> help check` shows the `check.py` line |
| `src/main.rs` | 2 | doc of `Commands::Box` |

---

### Task 1: `read.rs` residuals

Bug file: `docs/issues/2026-11-21-box-show-prints-the-wrong-section-as-now-when-the-now-heading-is-spelled-in-another-case.md` (read it first; it has the trace and the proposed tests).

**Files:** `src/cli/boxes/read.rs`; `src/memory/intent/boxes.rs` only for a helper.

- [ ] **1a. `show` takes the Now heading the entry has.** Add `show_takes_the_now_heading_the_entry_has_not_the_first_that_starts_with_now`: an entry body `## Nowhere` / `elsewhere` / `## now` / `real` must print `real`. Add a second test: `## NOW` with a child `### Now` below it prints the top-level section. See both fail. Then pick the heading in `parse_all_headings(body)` with `entry_section`'s own predicate, and pass the reader that heading's raw text with the occurrence number of that raw text. Keep the guard for an entry with no Now heading (bare name is not asked of the reader).
- [ ] **1b. `show --json` has an `archived` key**, with the same name and type that `list --json` uses for an entry. Test: an archived entry shown with `--json` has `"archived": true`; a live one has `false`.
- [ ] **1c. The usage line of `show` names the real key.** It prints the literal `<key>`. Find where (the `usage` function and its callers), pass the key as `resolve` already does, and test one refusal of `show` with no entry named.
- [ ] **1d. The no-hit note of `list --status S` names every kind of hidden hit.** Today it says `--all searches the N archived ones too` and says nothing about hidden terminal entries, although `--status` of a terminal status finds only hidden ones. Reproduce with a fixture (a terminal status with entries, none live). The note must name each non-zero count (`hidden_terminal`, `hidden_archived`) and say what `--all` does. Keep the footer line unchanged. Add the fixture test that separates the terminal count from the archived count (a residual test gap).
- [ ] **1e. `clipped` and `clipped_to` test gaps.** Add: a multibyte title cut exactly at the clip boundary (no split inside a character, the ellipsis rule holds); U+2028 and U+2029 in a title. If they survive into the one-line output, make `clipped` treat them like a newline and add the test. If they do not, the test pins that.
- [ ] **1f. The module doc of `read.rs` says "`show` and `find` join it".** Make it state what the module holds now.
- [ ] **Run:** the tests added, then `scripts/with-slot.sh cargo nextest run --no-default-features -E 'test(read::)'`. Report the command and the last lines of the output.
- [ ] **Commit** `src/cli/boxes/read.rs` (and `boxes.rs` if touched).

---

### Task 2: the script guard and the stale texts

**Files:** `src/cli/boxes/names.rs`, `src/cli/boxes/core.rs`, `src/main.rs`.

- [ ] **2a. `names::script` does not return a script whose name never runs one.** Today `script(root, Some(key), "list")` returns `list.py`, and `run_verb_with` (public) runs what `script` returns, so a future caller would run `list.py`. Test first: a box with `list.py` and `check.py` — `script(..., "list")` is `None`, `script(..., "check")` is `Some`. Then make `script` return `None` when `core::never_runs_a_script(name)`. `scripts` (private, used by `shadowed`) keeps every file. Grep every caller of `script(` first and say in the report which ones this changes; `check` must still find `check.py`. Update the doc comments of `script` and `scripts`. Do not edit `run_verb.rs`.
- [ ] **2b. `box <key> help check` shows what `check.py` says.** Today it returns only the core usage. Reproduce with a box that has `check.py` with a docstring. If the fix needs a change in `mod.rs`, stop and report; if `core::help_text` (or the function it calls) can do it, do it there. Test: the text has the first docstring line of `check.py`, and a box with no `check.py` gets the core usage only.
- [ ] **2c. The doc of `Commands::Box` in `src/main.rs`** says the binary answers the core verbs "with no script and no Python". `check` then runs `check.py`. Say so, and complete the root-view clause. Run the tests that read this text (grep for tests that mention `box --help` or the doc), and report which.
- [ ] **2d. The `help_text` comment in `core.rs`** says `check.py` is no verb. The open view lists it under own verbs as "(runs after the core check)". Make the comment say what the code does.
- [ ] **Run:** the tests added; `scripts/with-slot.sh cargo nextest run --no-default-features -E 'test(boxes::)'`; `scripts/with-slot.sh cargo nextest run --no-default-features --test cli_box` (read-only for you: do not edit it, only run it). Report the commands and the last lines.
- [ ] **Commit** the three files.

---

## Not in this plan (and why)

- **A non-UTF-8 entry file makes four verbs refuse the box** (`docs/issues/2026-11-21-one-entry-file-that-is-not-utf-8-...`). It needs a decision (option A or B of the bug) and a change in `check.rs`, which another session is editing.
- **`mod.rs` items:** `box nope --help` exits 0 with the card; `l help show --help` records `["help","show"]`; two renderers of `box --help`; a collection named `help` cannot be opened; the four functions that re-classify one call.
- **Part-2 prerequisites** (open view prints `hot_cap`, `stale_after`, `commit`, `exit_when`; the card written through a `Write`).
- **Cosmetic find limits:** `to_lowercase` is not full case folding; the exact tokens `--all` and `--json` cannot be searched for.
