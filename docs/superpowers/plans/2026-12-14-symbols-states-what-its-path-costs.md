# A `symbols` name search states what its path costs: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The `path` parameter of `symbols` states, as measured medians, what a name search costs on a file, on a directory and with no path.

**Architecture:** One sentence is appended to the `description` of the `path` property in `Symbols::input_schema`. A unit test fails when that sentence is trimmed. A falsifier entry in `runtime/residuals` and an edit of CAP-19 record the number and how to re-measure it.

**Tech Stack:** Rust (`serde_json::json!` schema), codescout box CLI, `codescout call doc` for the ledger.

**Spec:** `docs/superpowers/specs/2026-12-14-symbols-states-what-its-path-costs-design.md`

## Global Constraints

- Scope is `symbols` only. `references`, `librarian`, `get_guide` and `workspace` get no cost text.
- The text is fixed, not read from `usage.db`, and has no date and no history (prompt-surface rule).
- The tool-surface budget (`TOOL_SURFACE_CHAR_BUDGET` = 21000 in `src/server.rs`) is not raised. Headroom before the change is 505 characters.
- The new agent-facing text is pure ASCII.
- Repository text is English. Commits use the shared-checkout sequence: `git add -- <paths>`, read `git diff --cached --name-only`, then `git commit -m ... -- <paths>`. Run `rustfmt --edition 2021 <files>` before a commit.
- Do not run `./scripts/rb.sh`. The operator releases.

## Review Focus

- The budget test fails because the sentence is longer than the headroom: `tool_surface_under_budget` must stay green.
- A later byte trim removes the sentence without a red test: Task 1's test pins a unit in ms, a unit in s, `no path` and `unknown`.
- Another surface repeats the old `path` text and drifts: a search of `src`, `tests`, `scripts` and `.codescout` found it only in `src/tools/symbol/symbols.rs`.
- The ranges in the text are not what the recipe prints: Task 2 re-runs the recipe and compares before it files the entry.

---

### Task 1: The `path` text and its test

**Files:**
- Modify: `src/tools/symbol/symbols.rs` (`Symbols::input_schema`, the `path` property, line 178 at plan time)
- Test: `src/tools/symbol/tests.rs` (next to `the_library_scope_is_not_in_the_schema_of_symbols_or_references`, line 2004 at plan time)

**Interfaces:**
- Consumes: `Symbols.input_schema()` returns a `serde_json::Value` with `["properties"]["path"]["description"]`.
- Produces: nothing for later tasks. Task 2 cites the final text.

- [ ] **Step 1: Write the failing test** `the_path_parameter_of_symbols_states_what_a_name_search_costs` in `src/tools/symbol/tests.rs`. It reads `Symbols.input_schema()["properties"]["path"]["description"]` as `&str` and asserts it contains each of ` ms`, ` s `, `no path` and `unknown`, with a message that names the missing part.

- [ ] **Step 2: Run it and see it fail.**

Run: `scripts/with-slot.sh cargo test --lib -- the_path_parameter_of_symbols_states`
Expected: FAIL, the message names ` ms` as missing. This failure is the mutation proof: the test sees the sentence absent.

- [ ] **Step 3: Append the sentence in `Symbols::input_schema`.** The `path` description becomes exactly:
`File, directory, or glob. Without a name argument, returns an overview of that path. With a name, a search takes under 0.1 s on a file, under 1 s on a directory, 3 to 5 s with no path (medians); leave the path out only when the file is unknown.`
Edit the string literal only; use `edit_file` on that line, not a structural edit.

- [ ] **Step 4: Run the test and the budget gate.**

Run: `scripts/with-slot.sh cargo test --lib -- the_path_parameter_of_symbols_states tool_surface_under_budget tool_surface_report_lengths --nocapture`
Expected: all PASS; the report prints `headroom` of about 344 (505 minus the 161 characters of the sentence). A headroom below 340 means the text differs from the spec. If `tool_surface_under_budget` fails, shorten the sentence; do not raise the budget.

- [ ] **Step 5: Run the wider guards** that read tool schemas.

Run: `scripts/with-slot.sh cargo test --lib -- server:: tools::symbol:: prompts::`
Expected: PASS. A red test that names `call_graph` in the companion plugin is a known failure of another session (`companion_surfaces_reference_only_real_tools`), not this change.

- [ ] **Step 6: Commit.**

```bash
rustfmt --edition 2021 src/tools/symbol/symbols.rs src/tools/symbol/tests.rs
git add -- src/tools/symbol/symbols.rs src/tools/symbol/tests.rs
git diff --cached --name-only
git commit -m "feat(symbols): the path parameter states what a name search costs (CAP-19 step 1)" -- src/tools/symbol/symbols.rs src/tools/symbol/tests.rs
```

### Task 2: The falsifier entry and the CAP-19 update

**Files:**
- Create (through the CLI): an entry in `runtime/residuals`
- Modify (through the librarian): the CAP-19 section of `docs/trackers/capability-proposals.md`

**Interfaces:**
- Consumes: the final text of Task 1; `docs/boxes/system/recipes/files/2026-12-13-what-does-each-codescout-tool-cost-in-time-and-in-context/tool-cost.py`.
- Produces: the entry key, cited in the CAP-19 edit.

- [ ] **Step 1: Re-run the recipe** and compare with the spec table.

Run: `python3 -I docs/boxes/system/recipes/files/2026-12-13-what-does-each-codescout-tool-cost-in-time-and-in-context/tool-cost.py > <scratchpad>/tool-cost.out`
Expected: the `symbols per mode` rows of name searches fall inside the ranges of the text (superseded: the first run mixed builds; the numbers of the text come from builds that carry the fix `373adb062`: see the spec). If one row left its range, stop and report; the text is wrong.

- [ ] **Step 2: File the falsifier.**

Run: `codescout box runtime/residuals add --title "CAP-19 step 1 falsifier: re-run the symbols cost recipe 30 days after the binary with the path text ships" --kind residual --direction box --source docs/superpowers/specs/2026-12-14-symbols-states-what-its-path-costs-design.md --text body -` with a body that holds: what is open (the text ships in the next release; whether agents choose a file path more often is not measured); what closes it (30 days after the release date, run the recipe with its defaults; the text stays if every median is inside its range; compare the baseline share 1344 of 12798 `symbols` calls, 10.5%, that search a directory or the whole workspace by name); the blind spot (the share moves for other reasons; the recipe cannot tell a cold from a warm language server). Run the git line the command prints.
Expected: the command prints the entry key.

- [ ] **Step 3: Update CAP-19 through the librarian.** Get the document key with `codescout call doc` (`find` on `rel_path` of the ledger), then one `update` with `body_edits` on the heading `## CAP-19 — A costly codescout tool states its cost next to its benefit, from measured numbers`: (a) in `**Status:**` after `proposed, 2026-12-13.` add `Step 1 (the `path` text of `symbols`) is designed and built on 2026-12-14, spec `docs/superpowers/specs/2026-12-14-symbols-states-what-its-path-costs-design.md`; it ships with the next release; the other tools stay open.`; (b) at the end of open question 3 add `Re-measured 2026-12-14: a directory name search has p50 490 ms with a body and 4991 ms without; no path has 8397 ms with a body and 3065 ms without; a file has 25 and 36 ms.`; (c) in the open questions, mark 1 and 2 answered for step 1: `Answered 2026-12-14 for step 1: symbols only, a fixed number in the path text, re-measured by the recipe (the falsifier entry <key>).`
Expected: the doc call answers ok. Do not touch the Index row: it changes when the release ships.

- [ ] **Step 4: Commit** the files the two commands name, by pathspec, as the printed git lines say.

### Task 3: The gate

**Files:** none.

- [ ] **Step 1: Run the gate once.**

Run: `./scripts/gate.sh` in the background; end the turn; read the result when the wake message arrives.
Expected: `GATE EXITS` all zero. A failure of `companion_surfaces_reference_only_real_tools` that names only `call_graph` is another session's (`feacd2c0e`); report it and do not fix it here. Any other red is this change's until proven otherwise: run the test alone at `HEAD`.

- [ ] **Step 2: Report** to the operator: the commits, the budget headroom after the change, the gate result, and that the release (`./scripts/rb.sh`) waits for their word.
